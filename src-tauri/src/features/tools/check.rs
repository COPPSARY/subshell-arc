//! Performs a real MCP handshake so "Connected" always reflects an answer from the server.
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    process::Stdio,
    sync::mpsc,
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Server, portable_command};
use crate::platform::process;

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
// The first run of an npx server may download its package.
const STDIO_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_RESPONSE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    /// connected, needs_auth or failed
    pub status: String,
    pub message: String,
    pub tools: Vec<String>,
    pub checked_at: u64,
}

enum Failure {
    Auth,
    Other(String),
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Other(error.to_string())
    }
}

pub(super) fn run(server: &Server, secrets: &BTreeMap<String, String>) -> CheckResult {
    let outcome = if server.transport == "http" {
        http(server.url.as_deref().unwrap_or_default(), secrets)
    } else {
        stdio(server, secrets)
    };
    let (status, message, tools) = match outcome {
        Ok(tools) => (
            "connected",
            format!(
                "{} tool{} available",
                tools.len(),
                if tools.len() == 1 { "" } else { "s" }
            ),
            tools,
        ),
        Err(Failure::Auth) if secrets.is_empty() => (
            "needs_auth",
            "Reachable. The server asks you to sign in.".into(),
            vec![],
        ),
        Err(Failure::Auth) => (
            "needs_auth",
            "The server rejected the saved credential.".into(),
            vec![],
        ),
        Err(Failure::Other(message)) => ("failed", redact(message, secrets), vec![]),
    };
    CheckResult {
        status: status.into(),
        message,
        tools,
        checked_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs()),
    }
}

fn redact(mut message: String, secrets: &BTreeMap<String, String>) -> String {
    for value in secrets.values() {
        message = message.replace(value.as_str(), "[REDACTED]");
        if let Some(token) = value.strip_prefix("Bearer ") {
            message = message.replace(token, "[REDACTED]");
        }
    }
    let characters = message.chars().count();
    if characters > 600 {
        message = message.chars().skip(characters - 600).collect();
    }
    message
}

fn initialize() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"SubShell","version":env!("CARGO_PKG_VERSION")}}})
}
fn initialized() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/initialized"})
}
fn list_tools() -> Value {
    json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
}

fn answer(value: Value) -> Result<Value, Failure> {
    if let Some(error) = value.get("error") {
        return Err(Failure::Other(
            error["message"]
                .as_str()
                .unwrap_or("The server returned an error")
                .into(),
        ));
    }
    Ok(value["result"].clone())
}

fn tool_names(result: &Value) -> Vec<String> {
    result["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str().map(String::from))
        .collect()
}

/// Streams may stay open after the answer, so stop reading as soon as it arrives.
fn read_answer(reader: impl Read, id: u64, event_stream: bool) -> Result<Value, Failure> {
    let mut reader = BufReader::new(reader.take(MAX_RESPONSE));
    if !event_stream {
        let mut body = String::new();
        reader.read_to_string(&mut body)?;
        return serde_json::from_str(&body)
            .map_err(|_| Failure::Other("The address did not answer with MCP messages.".into()));
    }
    let mut data = String::new();
    loop {
        let mut line = String::new();
        let count = reader.read_line(&mut line)?;
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(part) = line.strip_prefix("data:") {
            data.push_str(part.trim_start());
        }
        if line.is_empty() || count == 0 {
            if let Ok(value) = serde_json::from_str::<Value>(&data)
                && value["id"] == id
            {
                return Ok(value);
            }
            data.clear();
        }
        if count == 0 {
            return Err(Failure::Other(
                "The server closed the connection before answering.".into(),
            ));
        }
    }
}

fn http(url: &str, secrets: &BTreeMap<String, String>) -> Result<Vec<String>, Failure> {
    // Redirects are refused because they could carry credential headers to another host.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .into();
    let mut session: Option<String> = None;
    let mut version = String::from("2025-06-18");
    let mut send = |message: Value, id: Option<u64>| -> Result<Value, Failure> {
        let mut request = agent
            .post(url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        for (name, value) in secrets {
            request = request.header(name, value);
        }
        if let Some(session) = &session {
            request = request.header("Mcp-Session-Id", session);
        }
        if id != Some(1) {
            request = request.header("MCP-Protocol-Version", &version);
        }
        let mut response = request
            .send(message.to_string())
            .map_err(|error| Failure::Other(format!("Could not reach the server: {error}")))?;
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return Err(Failure::Auth);
        }
        if !(200..300).contains(&status) {
            return Err(Failure::Other(format!(
                "The server answered with HTTP {status}."
            )));
        }
        if let Some(value) = response.headers().get("mcp-session-id") {
            session = value.to_str().ok().map(String::from);
        }
        let Some(id) = id else {
            return Ok(Value::Null);
        };
        let event_stream = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/event-stream"));
        let result = answer(read_answer(
            response.body_mut().as_reader(),
            id,
            event_stream,
        )?)?;
        if let Some(negotiated) = result["protocolVersion"].as_str() {
            version = negotiated.into();
        }
        Ok(result)
    };
    send(initialize(), Some(1))?;
    send(initialized(), None)?;
    Ok(tool_names(&send(list_tools(), Some(2))?))
}

fn stdio(server: &Server, secrets: &BTreeMap<String, String>) -> Result<Vec<String>, Failure> {
    let (program, arguments) = portable_command(
        server.command.as_deref().unwrap_or_default(),
        &server.arguments,
    );
    let mut command = process::command(&program);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .args(arguments)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in [
        "PATH",
        "PATHEXT",
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "SYSTEMROOT",
        "WINDIR",
        "COMSPEC",
        "TEMP",
        "TMP",
        "PROGRAMFILES",
        "PROGRAMDATA",
        "LANG",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.envs(secrets);
    let mut child = command.spawn().map_err(|error| {
        Failure::Other(if error.kind() == std::io::ErrorKind::NotFound {
            format!("“{program}” is not installed or not on PATH.")
        } else {
            error.to_string()
        })
    })?;
    let stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let (finished, outcome) = mpsc::channel();
    thread::spawn(move || {
        let _ = finished.send(handshake(stdin, stdout));
    });
    let (logged, log) = mpsc::channel();
    thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.take(64 * 1024).read_to_end(&mut text);
        let _ = logged.send(String::from_utf8_lossy(&text).trim().to_owned());
    });
    let result = outcome.recv_timeout(STDIO_TIMEOUT);
    process::kill_tree(&mut child);
    match result {
        Ok(Err(Failure::Other(message))) => {
            let log = log.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
            Err(Failure::Other(format!("{message}\n{log}").trim().into()))
        }
        Ok(result) => result,
        Err(_) => Err(Failure::Other(
            "The server did not answer within 90 seconds.".into(),
        )),
    }
}

fn handshake(mut writer: impl Write, reader: impl Read) -> Result<Vec<String>, Failure> {
    let mut lines = BufReader::new(reader.take(MAX_RESPONSE));
    let mut wait = |id: u64| -> Result<Value, Failure> {
        loop {
            let mut line = String::new();
            if lines.read_line(&mut line)? == 0 {
                return Err(Failure::Other(
                    "The server stopped before answering.".into(),
                ));
            }
            // Servers sometimes print a banner. Ignore anything that is not our answer.
            if let Ok(value) = serde_json::from_str::<Value>(line.trim())
                && value["id"] == id
                && value.get("method").is_none()
            {
                return answer(value);
            }
        }
    };
    let mut send = |message: Value| -> std::io::Result<()> {
        writeln!(writer, "{message}")?;
        writer.flush()
    };
    send(initialize())?;
    wait(1)?;
    send(initialized())?;
    send(list_tools())?;
    Ok(tool_names(&wait(2)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn local_handshake_ignores_banners_and_lists_tools() {
        let output = "Server ready\n{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{\"name\":\"open\"}]}}\n";
        let mut sent = Vec::new();
        let tools = handshake(&mut sent, output.as_bytes()).ok().unwrap();
        assert_eq!(tools, ["open"]);
        assert_eq!(String::from_utf8(sent).unwrap().lines().count(), 3);
        assert!(handshake(Vec::new(), &b"crashed\n"[..]).is_err());
    }

    #[test]
    fn reads_an_answer_from_an_open_event_stream() {
        let stream = "event: message\ndata: {\"id\":9}\n\ndata: {\"id\":1,\"result\":{}}\n\n";
        assert!(read_answer(stream.as_bytes(), 1, true).is_ok());
        assert!(read_answer(&b"<html>"[..], 1, false).is_err());
    }

    fn serve(responses: Vec<&'static str>) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            responses
                .into_iter()
                .map(|response| {
                    let (mut socket, _) = listener.accept().unwrap();
                    let mut reader = BufReader::new(socket.try_clone().unwrap());
                    let (mut head, mut length) = (String::new(), 0);
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if line.trim().is_empty() {
                            break;
                        }
                        if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap();
                        }
                        head.push_str(&line);
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    socket.write_all(response.as_bytes()).unwrap();
                    head.to_lowercase()
                })
                .collect()
        });
        (url, handle)
    }

    fn server(url: String) -> Server {
        Server {
            id: "fixture".into(),
            name: "Fixture".into(),
            transport: "http".into(),
            url: Some(url),
            command: None,
            arguments: vec![],
            secret_names: vec![],
            default_on: false,
            share_with_workers: false,
            auto_approve: false,
            last_check: None,
        }
    }

    #[test]
    fn hosted_check_keeps_the_session_and_reports_real_tools() {
        let (url, requests) = serve(vec![
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nMcp-Session-Id: abc\r\nConnection: close\r\nContent-Length: 36\r\n\r\n{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}",
            "HTTP/1.1 202 Accepted\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"id\":2,\"result\":{\"tools\":[{\"name\":\"search\"}]}}\n\n",
        ]);
        let secrets = BTreeMap::from([("X-Key".to_string(), "marker".to_string())]);
        let result = run(&server(url), &secrets);
        assert_eq!(
            (result.status.as_str(), result.tools.as_slice()),
            ("connected", ["search".to_string()].as_slice()),
            "{}",
            result.message
        );
        let requests = requests.join().unwrap();
        assert!(requests.iter().all(|head| head.contains("x-key: marker")));
        assert!(requests[2].contains("mcp-session-id: abc"));
    }

    #[test]
    fn sign_in_and_failure_are_not_reported_as_connected() {
        let (url, _requests) = serve(vec![
            "HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        ]);
        assert_eq!(run(&server(url), &BTreeMap::new()).status, "needs_auth");
        let (url, _requests) = serve(vec![
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        ]);
        assert_eq!(run(&server(url), &BTreeMap::new()).status, "failed");
        let mut local = server(String::new());
        local.transport = "stdio".into();
        local.command = Some("subshell-missing-server".into());
        let result = run(&local, &BTreeMap::new());
        assert!(
            result.message.contains("not installed"),
            "{}",
            result.message
        );
    }

    /// Contacts real servers: cargo test live_catalog -- --ignored --nocapture
    #[test]
    #[ignore = "needs network access and npx"]
    fn live_catalog_servers_answer() {
        let catalog: Vec<Value> =
            serde_json::from_str(include_str!("../../../resources/mcp-catalog.json")).unwrap();
        let mut broken = Vec::new();
        for entry in catalog {
            let text = |key: &str| entry[key].as_str().map(String::from);
            let mut fixture = server(String::new());
            fixture.transport = text("transport").unwrap();
            fixture.url = text("url");
            fixture.command = text("command");
            fixture.arguments =
                serde_json::from_value(entry["arguments"].clone()).unwrap_or_default();
            let result = run(&fixture, &BTreeMap::new());
            println!("{}: {} - {}", entry["id"], result.status, result.message);
            let expected = if entry["auth"] == "none" {
                result.status == "connected"
            } else {
                // A local server may start before it needs its connection string.
                result.status == "needs_auth" || fixture.transport == "stdio"
            };
            if !expected {
                broken.push(entry["id"].to_string());
            }
        }
        assert!(broken.is_empty(), "{broken:?}");
    }
}
