use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;

use crate::contracts::CommandError;

/// Starts helper programs without flashing a console window in packaged Windows builds.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
}

/// Stops a helper and everything it started. Package runners such as npx launch child processes.
pub fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    let _ = command("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    #[cfg(unix)]
    let _ = command("kill")
        .args(["-9", "--", &format!("-{}", child.id())])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

pub struct ProcessSpec {
    pub executable: String,
    pub arguments: Vec<String>,
    pub cwd: PathBuf,
    pub environment: Vec<(String, String)>,
    pub log_path: PathBuf,
    pub stdin: Option<Vec<u8>>,
    pub redactions: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ProcessNotice {
    Output { bytes: Vec<u8>, cursor: u64 },
    Exited { success: bool, exit_code: u32 },
}

struct Terminal {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
}

struct Handle {
    terminal: Option<Terminal>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    process_id: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsage {
    pub active: bool,
    pub process_id: Option<u32>,
    pub cpu_percent: Option<f32>,
    pub resident_bytes: Option<u64>,
}

#[derive(Clone, Default)]
pub struct ProcessSupervisor {
    handles: Arc<Mutex<HashMap<String, Handle>>>,
}

impl ProcessSupervisor {
    pub fn identity_is_active(identity: &str) -> bool {
        let Ok(process_id) = identity.parse::<u32>() else {
            return false;
        };
        if process_id == std::process::id() {
            return true;
        }
        #[cfg(unix)]
        {
            command("kill")
                .args(["-0", &process_id.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        }
        #[cfg(windows)]
        {
            command("tasklist")
                .args(["/FI", &format!("PID eq {process_id}"), "/NH"])
                .output()
                .is_ok_and(|output| {
                    output.status.success()
                        && String::from_utf8_lossy(&output.stdout)
                            .split_whitespace()
                            .any(|field| field == process_id.to_string())
                })
        }
    }

    pub fn usage(&self, run_id: &str) -> ProcessUsage {
        let process_id = self
            .handles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(run_id)
            .and_then(|handle| handle.process_id);
        let Some(process_id) = process_id else {
            return ProcessUsage {
                active: false,
                process_id: None,
                cpu_percent: None,
                resident_bytes: None,
            };
        };
        let (cpu_percent, resident_bytes) = measure(process_id);
        ProcessUsage {
            active: true,
            process_id: Some(process_id),
            cpu_percent,
            resident_bytes,
        }
    }

    pub fn is_active(&self, run_id: &str) -> bool {
        self.handles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(run_id)
    }

    pub fn launch(
        &self,
        run_id: String,
        spec: ProcessSpec,
        sink: Arc<dyn Fn(ProcessNotice) + Send + Sync>,
    ) -> Result<Option<u32>, CommandError> {
        self.launch_mode(run_id, spec, sink, false)
    }

    pub fn is_background(&self, id: &str) -> bool {
        self.handles
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(id)
            .is_some_and(|handle| handle.terminal.is_none())
    }

    pub fn launch_mode(
        &self,
        run_id: String,
        spec: ProcessSpec,
        sink: Arc<dyn Fn(ProcessNotice) + Send + Sync>,
        background: bool,
    ) -> Result<Option<u32>, CommandError> {
        if let Some(parent) = spec.log_path.parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }
        let log_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&spec.log_path)
            .map_err(io_error)?;
        let initial_cursor = log_file.metadata().map_err(io_error)?.len();
        let log = Arc::new(Mutex::new(log_file));
        let mut child: Box<dyn portable_pty::Child + Send + Sync>;
        let mut reader: Box<dyn Read + Send>;
        let terminal;
        let mut input_thread = None;
        if background {
            // One pipe preserves ordering and the same streaming redaction as terminal runs.
            let (output, write) = std::io::pipe().map_err(io_error)?;
            let mut command = command(&spec.executable);
            command
                .args(&spec.arguments)
                .current_dir(&spec.cwd)
                .env_clear()
                .envs(spec.environment)
                .stdin(std::process::Stdio::piped())
                .stdout(write.try_clone().map_err(io_error)?)
                .stderr(write);
            let mut process = command.spawn().map_err(io_error)?;
            let mut stdin = process.stdin.take().expect("piped stdin");
            // Drain output concurrently with potentially large contexts. EOF starts the turn.
            input_thread = Some(thread::spawn(move || {
                stdin.write_all(&spec.stdin.unwrap_or_default())
            }));
            child = Box::new(process);
            reader = Box::new(output);
            terminal = None;
        } else {
            let pair = native_pty_system()
                .openpty(PtySize {
                    rows: 24,
                    cols: 80,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(process_error)?;
            let mut command = CommandBuilder::new(&spec.executable);
            command.args(&spec.arguments);
            command.cwd(&spec.cwd);
            command.env_clear();
            for (key, value) in &spec.environment {
                command.env(key, value);
            }
            child = pair.slave.spawn_command(command).map_err(process_error)?;
            drop(pair.slave);
            reader = pair.master.try_clone_reader().map_err(process_error)?;
            let mut writer = pair.master.take_writer().map_err(process_error)?;
            // portable-pty requests an initial cursor position even without an attached terminal.
            #[cfg(windows)]
            writer.write_all(b"\x1b[1;1R").map_err(io_error)?;
            if let Some(input) = spec.stdin {
                writer.write_all(&input).map_err(io_error)?;
                writer.flush().map_err(io_error)?;
            }
            terminal = Some(Terminal {
                master: pair.master,
                writer,
            });
        }
        let process_id = child.process_id();
        let killer = child.clone_killer();
        self.handles
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                run_id.clone(),
                Handle {
                    terminal,
                    killer,
                    process_id,
                },
            );
        let cursor = Arc::new(AtomicU64::new(initial_cursor));
        let read_sink = sink.clone();
        let read_log = log.clone();
        let read_cursor = cursor.clone();
        let mut redactor = Redactor::new(spec.redactions);
        let reader_thread = thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 {
                    break;
                }
                let bytes = redactor.push(&buffer[..count], false);
                if bytes.is_empty() {
                    continue;
                }
                if let Ok(mut file) = read_log.lock() {
                    let _ = file.write_all(&bytes);
                    let _ = file.flush();
                }
                let end = read_cursor.fetch_add(bytes.len() as u64, Ordering::SeqCst)
                    + bytes.len() as u64;
                read_sink(ProcessNotice::Output { bytes, cursor: end });
            }
            let bytes = redactor.push(&[], true);
            if !bytes.is_empty() {
                if let Ok(mut file) = read_log.lock() {
                    let _ = file.write_all(&bytes);
                    let _ = file.flush();
                }
                let end = read_cursor.fetch_add(bytes.len() as u64, Ordering::SeqCst)
                    + bytes.len() as u64;
                read_sink(ProcessNotice::Output { bytes, cursor: end });
            }
        });
        let handles = self.handles.clone();
        thread::spawn(move || {
            let status = child.wait();
            // ConPTY signals EOF only after its master is closed.
            let handle = handles
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&run_id);
            drop(handle);
            let _ = reader_thread.join();
            let sent = input_thread.is_none_or(|t| matches!(t.join(), Ok(Ok(()))));
            match status {
                Ok(status) => sink(ProcessNotice::Exited {
                    success: sent && status.success(),
                    exit_code: status.exit_code(),
                }),
                Err(_) => sink(ProcessNotice::Exited {
                    success: false,
                    exit_code: 1,
                }),
            }
        });
        Ok(process_id)
    }
    pub fn write_input(&self, run_id: &str, bytes: &[u8]) -> Result<(), CommandError> {
        let mut handles = self.handles.lock().unwrap_or_else(|p| p.into_inner());
        let handle = handles
            .get_mut(run_id)
            .ok_or_else(|| CommandError::new("run_not_active", "Run is no longer active"))?;
        let handle = handle
            .terminal
            .as_mut()
            .ok_or_else(|| process_error("Background runs have no terminal input"))?;
        handle.writer.write_all(bytes).map_err(io_error)?;
        handle.writer.flush().map_err(io_error)
    }
    pub fn resize(&self, run_id: &str, rows: u16, cols: u16) -> Result<(), CommandError> {
        let handles = self.handles.lock().unwrap_or_else(|p| p.into_inner());
        let handle = handles
            .get(run_id)
            .ok_or_else(|| CommandError::new("run_not_active", "Run is no longer active"))?;
        let Some(handle) = &handle.terminal else {
            return Ok(());
        };
        handle
            .master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(process_error)
    }
    pub fn stop(&self, run_id: &str) -> Result<(), CommandError> {
        let mut handles = self.handles.lock().unwrap_or_else(|p| p.into_inner());
        let handle = handles
            .get_mut(run_id)
            .ok_or_else(|| CommandError::new("run_not_active", "Run is no longer active"))?;
        let result = handle.killer.kill().map_err(io_error);
        // portable-pty 0.9's cloned Windows killer inverts TerminateProcess's return value.
        #[cfg(windows)]
        {
            drop(handles);
            for _ in 0..50 {
                if !self.is_active(run_id) {
                    return Ok(());
                }
                thread::sleep(std::time::Duration::from_millis(20));
            }
            result.and_then(|_| Err(process_error("Agent is still running")))
        }
        #[cfg(not(windows))]
        result
    }
}

#[cfg(unix)]
fn measure(process_id: u32) -> (Option<f32>, Option<u64>) {
    command("ps")
        .args(["-o", "%cpu=,rss=", "-p", &process_id.to_string()])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or((None, None), |output| {
            let mut fields = output.split_whitespace();
            let cpu = fields.next().and_then(|value| value.parse().ok());
            let memory = fields.next().and_then(|value| value.parse::<u64>().ok());
            (cpu, memory.map(|value| value * 1024))
        })
}

// Windows has no inexpensive one-shot CPU sample, so only memory is reported there.
#[cfg(windows)]
fn measure(process_id: u32) -> (Option<f32>, Option<u64>) {
    let memory = command("tasklist")
        .args(["/FI", &format!("PID eq {process_id}"), "/FO", "CSV", "/NH"])
        .output()
        .ok()
        .and_then(|output| tasklist_memory(&String::from_utf8_lossy(&output.stdout)));
    (None, memory)
}

#[cfg(any(windows, test))]
fn tasklist_memory(output: &str) -> Option<u64> {
    let field = output.trim().strip_suffix('"')?.rsplit("\",\"").next()?;
    let digits: String = field.chars().filter(char::is_ascii_digit).collect();
    digits.parse::<u64>().ok().map(|value| value * 1024)
}

#[cfg(test)]
#[test]
fn reads_memory_from_a_localized_tasklist_row() {
    assert_eq!(
        tasklist_memory("\"node.exe\",\"42\",\"Console\",\"1\",\"12,345 K\"\r\n"),
        Some(12_345 * 1024)
    );
    assert_eq!(tasklist_memory("INFO: No tasks are running"), None);
}

struct Redactor {
    patterns: Vec<Vec<u8>>,
    pending: Vec<u8>,
}

impl Redactor {
    fn new(patterns: Vec<Vec<u8>>) -> Self {
        Self {
            patterns: patterns
                .into_iter()
                .filter(|value| !value.is_empty())
                .collect(),
            pending: Vec::new(),
        }
    }

    fn push(&mut self, bytes: &[u8], finish: bool) -> Vec<u8> {
        if self.patterns.is_empty() {
            return bytes.to_vec();
        }
        self.pending.extend_from_slice(bytes);
        let mut output = Vec::new();
        let mut index = 0;
        while index < self.pending.len() {
            if let Some(pattern) = self
                .patterns
                .iter()
                .find(|pattern| self.pending[index..].starts_with(pattern))
            {
                output.extend_from_slice(b"[REDACTED]");
                index += pattern.len();
                continue;
            }
            if !finish
                && self.patterns.iter().any(|pattern| {
                    pattern.starts_with(&self.pending[index..])
                        && self.pending.len() - index < pattern.len()
                })
            {
                break;
            }
            output.push(self.pending[index]);
            index += 1;
        }
        self.pending.drain(..index);
        output
    }
}

pub fn read_log(
    path: &std::path::Path,
    cursor: u64,
    limit: usize,
) -> Result<(Vec<u8>, u64), CommandError> {
    use std::io::{Seek, SeekFrom};
    let mut file = OpenOptions::new().read(true).open(path).map_err(io_error)?;
    file.seek(SeekFrom::Start(cursor)).map_err(io_error)?;
    let mut bytes = vec![0; limit.min(64 * 1024)];
    let count = file.read(&mut bytes).map_err(io_error)?;
    bytes.truncate(count);
    Ok((bytes, cursor + count as u64))
}

pub fn read_log_tail(path: &std::path::Path, limit: usize) -> Result<(Vec<u8>, u64), CommandError> {
    let length = fs::metadata(path).map_err(io_error)?.len();
    read_log(
        path,
        length.saturating_sub(limit.min(64 * 1024) as u64),
        limit,
    )
}
fn process_error(error: impl std::fmt::Display) -> CommandError {
    CommandError::new("process_error", error.to_string())
}
fn io_error(error: std::io::Error) -> CommandError {
    CommandError::new("process_error", error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};
    use tempfile::tempdir;
    #[test]
    fn reads_only_the_latest_log_bytes_for_terminal_restore() {
        let dir = tempdir().unwrap();
        let log = dir.path().join("out.log");
        fs::write(&log, b"0123456789").unwrap();
        let (bytes, cursor) = read_log_tail(&log, 4).unwrap();
        assert_eq!(bytes, b"6789");
        assert_eq!(cursor, 10);
    }

    #[test]
    fn recognizes_the_current_process_identity() {
        assert!(ProcessSupervisor::identity_is_active(
            &std::process::id().to_string()
        ));
        assert!(!ProcessSupervisor::identity_is_active("not-a-pid"));
    }

    #[test]
    fn background_run_closes_stdin_and_redacts_output_without_a_terminal() {
        let dir = tempdir().unwrap();
        let (program, args) = if cfg!(windows) {
            (
                "powershell.exe",
                vec![
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "[Console]::Write([Console]::In.ReadToEnd()); [Console]::Error.Write('done')",
                ],
            )
        } else {
            ("sh", vec!["-c", "cat; printf done >&2"])
        };
        let log = dir.path().join("agent.log");
        let (tx, rx) = mpsc::channel();
        let supervisor = ProcessSupervisor::default();
        supervisor
            .launch_mode(
                "background".into(),
                ProcessSpec {
                    executable: program.into(),
                    arguments: args.into_iter().map(String::from).collect(),
                    cwd: dir.path().into(),
                    environment: std::env::vars()
                        .filter(|(k, _)| {
                            matches!(
                                k.to_ascii_uppercase().as_str(),
                                "PATH" | "SYSTEMROOT" | "WINDIR" | "TEMP" | "TMP"
                            )
                        })
                        .collect(),
                    log_path: log.clone(),
                    stdin: Some(format!("{}secret-marker\n", "x".repeat(80000)).into_bytes()),
                    redactions: vec![b"secret-marker".to_vec()],
                },
                Arc::new(move |notice| {
                    if let ProcessNotice::Exited { success, .. } = notice {
                        tx.send(success).unwrap();
                    }
                }),
                true,
            )
            .unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(15)).unwrap());
        let output = fs::read_to_string(log).unwrap();
        assert!(output.starts_with(&"x".repeat(80000)));
        assert!(!output.contains("secret-marker"));
        assert!(output.ends_with("done"));
        assert!(!supervisor.is_active("background"));
    }

    #[test]
    fn streams_logs_and_reaps_a_stand_in() {
        let dir = tempdir().unwrap();
        let (program, args) = if cfg!(windows) {
            ("cmd.exe", vec!["/d", "/c", "echo second"])
        } else {
            ("sh", vec!["-c", "echo second"])
        };
        let log = dir.path().join("out.log");
        let supervisor = ProcessSupervisor::default();
        let (tx, rx) = mpsc::channel();
        supervisor
            .launch(
                "r".into(),
                ProcessSpec {
                    executable: program.into(),
                    arguments: args.iter().map(|a| a.to_string()).collect(),
                    cwd: dir.path().into(),
                    environment: vec![("PATH".into(), std::env::var("PATH").unwrap())],
                    log_path: log.clone(),
                    stdin: None,
                    redactions: vec![],
                },
                Arc::new(move |event| {
                    tx.send(event).unwrap();
                }),
            )
            .unwrap();
        loop {
            if let ProcessNotice::Exited { success, .. } =
                rx.recv_timeout(Duration::from_secs(5)).unwrap()
            {
                assert!(success);
                break;
            }
        }
        assert!(
            String::from_utf8(fs::read(log).unwrap())
                .unwrap()
                .contains("second")
        );
    }

    #[test]
    fn appends_output_when_a_session_is_resumed() {
        let dir = tempdir().unwrap();
        let (program, args) = if cfg!(windows) {
            ("cmd.exe", vec!["/d", "/c", "echo turn"])
        } else {
            ("sh", vec!["-c", "echo turn"])
        };
        let log = dir.path().join("out.log");
        let supervisor = ProcessSupervisor::default();
        for _ in 0..2 {
            let (tx, rx) = mpsc::channel();
            supervisor
                .launch(
                    "r".into(),
                    ProcessSpec {
                        executable: program.into(),
                        arguments: args.iter().map(|a| a.to_string()).collect(),
                        cwd: dir.path().into(),
                        environment: vec![("PATH".into(), std::env::var("PATH").unwrap())],
                        log_path: log.clone(),
                        stdin: None,
                        redactions: vec![],
                    },
                    Arc::new(move |event| {
                        tx.send(event).unwrap();
                    }),
                )
                .unwrap();
            while !matches!(
                rx.recv_timeout(Duration::from_secs(2)).unwrap(),
                ProcessNotice::Exited { .. }
            ) {}
        }
        assert_eq!(fs::read_to_string(log).unwrap().matches("turn").count(), 2);
    }

    #[test]
    fn redacts_secrets_split_across_output_chunks() {
        let mut redactor = Redactor::new(vec![b"secret-marker".to_vec()]);
        assert_eq!(redactor.push(b"before secret-", false), b"before ");
        assert_eq!(redactor.push(b"marker after", false), b"[REDACTED] after");
        assert!(redactor.push(&[], true).is_empty());
    }
}
