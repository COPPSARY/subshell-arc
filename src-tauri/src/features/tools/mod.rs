mod check;

use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::{
    contracts::{CommandError, Page},
    platform::{
        database::Database,
        keychain::{SecretStore, SystemSecretStore},
    },
};

pub use check::CheckResult;

const MAX_PER_GOAL: usize = 8;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub arguments: Vec<String>,
    pub secret_names: Vec<String>,
    pub default_on: bool,
    pub share_with_workers: bool,
    pub auto_approve: bool,
    pub last_check: Option<CheckResult>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    pub id: Option<String>,
    pub name: String,
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    #[serde(default)]
    pub arguments: Vec<String>,
    /// A value replaces the stored secret. An empty value removes it. Omitted names are kept.
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    #[serde(default)]
    pub default_on: bool,
    #[serde(default)]
    pub share_with_workers: bool,
    #[serde(default)]
    pub auto_approve: bool,
    #[serde(default)]
    pub create: bool,
}

#[derive(Debug, Deserialize)]
pub struct ServerId {
    pub id: String,
}

#[tauri::command]
pub fn tools_list(database: State<Database>) -> Result<Page<Server>, CommandError> {
    Ok(Page::first(list(&database)?))
}

#[tauri::command]
pub fn tools_save(
    input: SaveInput,
    database: State<Database>,
    secrets: State<SystemSecretStore>,
) -> Result<Server, CommandError> {
    save(input, &database, &*secrets)
}

#[tauri::command]
pub fn tools_remove(
    input: ServerId,
    database: State<Database>,
    secrets: State<SystemSecretStore>,
) -> Result<(), CommandError> {
    remove(&input.id, &database, &*secrets)
}

#[tauri::command]
pub async fn tools_check(
    input: ServerId,
    database: State<'_, Database>,
    secrets: State<'_, SystemSecretStore>,
) -> Result<Server, CommandError> {
    let (database, secrets) = (database.inner().clone(), secrets.inner().clone());
    tauri::async_runtime::spawn_blocking(move || {
        let server = get(&database, &input.id)?;
        let values = secret_values(&server, &secrets)?;
        let result = check::run(&server, &values);
        database.connect()?.execute(
            "UPDATE mcp_servers SET last_check_json=?1 WHERE id=?2",
            params![
                serde_json::to_string(&result)
                    .map_err(|error| CommandError::new("check_failed", error.to_string()))?,
                server.id
            ],
        )?;
        get(&database, &server.id)
    })
    .await
    .map_err(|error| CommandError::new("check_failed", error.to_string()))?
}

const COLUMNS: &str = "id,name,transport,url,command,arguments_json,environment_names_json,default_on,share_with_workers,auto_approve,last_check_json";

pub(crate) fn list(database: &Database) -> Result<Vec<Server>, CommandError> {
    let connection = database.connect()?;
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM mcp_servers ORDER BY name COLLATE NOCASE"
    ))?;
    statement
        .query_map([], from_row)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
}

fn get(database: &Database, id: &str) -> Result<Server, CommandError> {
    database
        .connect()?
        .query_row(
            &format!("SELECT {COLUMNS} FROM mcp_servers WHERE id=?1"),
            [id],
            from_row,
        )
        .optional()?
        .ok_or_else(|| {
            CommandError::new(
                "tool_not_installed",
                format!("The MCP server “{id}” is not installed. Add it under Tools."),
            )
        })
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<Server> {
    Ok(Server {
        id: row.get(0)?,
        name: row.get(1)?,
        transport: row.get(2)?,
        url: row.get(3)?,
        command: row.get(4)?,
        arguments: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
        secret_names: serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or_default(),
        default_on: row.get(7)?,
        share_with_workers: row.get(8)?,
        auto_approve: row.get(9)?,
        last_check: row
            .get::<_, Option<String>>(10)?
            .and_then(|value| serde_json::from_str(&value).ok()),
    })
}

pub(crate) fn save(
    input: SaveInput,
    database: &Database,
    secrets: &dyn SecretStore,
) -> Result<Server, CommandError> {
    validate(&input)?;
    let id = input.id.clone().unwrap_or_else(|| slug(&input.name));
    if id.is_empty() || id.len() > 48 || slug(&id) != id {
        return Err(invalid("Use letters or numbers in the server name."));
    }
    let existing = get(database, &id).ok();
    if input.create && existing.is_some() {
        return Err(CommandError::new(
            "tool_exists",
            "A server with this name is already installed.",
        ));
    }
    let mut values = match &existing {
        Some(server) => secret_values(server, secrets)?,
        None => BTreeMap::new(),
    };
    let moved = existing.as_ref().is_some_and(|server| {
        server.transport != input.transport
            || server.url != input.url
            || server.command != input.command
            || server.arguments != input.arguments
    });
    if moved {
        // Never forward a saved credential to a destination it was not entered for.
        values.clear();
    }
    for (name, value) in &input.secrets {
        if value.trim().is_empty() {
            values.remove(name);
        } else {
            values.insert(name.clone(), value.trim().into());
        }
    }
    let key = keychain_id(&id);
    if values.is_empty() {
        if existing.is_some() {
            secrets.delete(&key)?;
        }
    } else {
        secrets.set(&key, &serde_json::to_vec(&values).unwrap())?;
    }
    let names: Vec<_> = values.keys().collect();
    let http = input.transport == "http";
    database.connect()?.execute(
        "INSERT INTO mcp_servers(id,name,transport,url,command,arguments_json,environment_names_json,default_on,share_with_workers,auto_approve) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(id) DO UPDATE SET name=excluded.name,transport=excluded.transport,url=excluded.url,command=excluded.command,arguments_json=excluded.arguments_json,environment_names_json=excluded.environment_names_json,default_on=excluded.default_on,share_with_workers=excluded.share_with_workers,auto_approve=excluded.auto_approve,last_check_json=CASE WHEN ?11 THEN NULL ELSE last_check_json END,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![
            id,
            input.name.trim(),
            input.transport,
            input.url.as_deref().map(str::trim).filter(|_| http),
            input.command.as_deref().map(str::trim).filter(|_| !http),
            serde_json::to_string(if http { &[][..] } else { input.arguments.as_slice() }).unwrap(),
            serde_json::to_string(&names).unwrap(),
            input.default_on,
            input.share_with_workers,
            input.auto_approve,
            moved || !input.secrets.is_empty(),
        ],
    )?;
    get(database, &id)
}

fn remove(id: &str, database: &Database, secrets: &dyn SecretStore) -> Result<(), CommandError> {
    get(database, id)?;
    secrets.delete(&keychain_id(id))?;
    database
        .connect()?
        .execute("DELETE FROM mcp_servers WHERE id=?1", [id])?;
    Ok(())
}

fn keychain_id(id: &str) -> String {
    format!("mcp:{id}")
}

fn secret_values(
    server: &Server,
    secrets: &dyn SecretStore,
) -> Result<BTreeMap<String, String>, CommandError> {
    if server.secret_names.is_empty() {
        return Ok(BTreeMap::new());
    }
    secrets
        .get(&keychain_id(&server.id))?
        .and_then(|value| serde_json::from_slice(&value).ok())
        .ok_or_else(|| {
            CommandError::new(
                "tool_secret_missing",
                format!(
                    "The saved credential for {} is missing. Enter it again under Tools.",
                    server.name
                ),
            )
        })
}

fn slug(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn invalid(message: &str) -> CommandError {
    CommandError::new("invalid_tool", message)
}

fn validate(input: &SaveInput) -> Result<(), CommandError> {
    let printable = |value: &str| !value.chars().any(char::is_control) && value.len() <= 2048;
    if input.name.trim().is_empty() || input.name.len() > 60 || !printable(&input.name) {
        return Err(invalid("Give the server a name of up to 60 characters."));
    }
    let http = match input.transport.as_str() {
        "http" => true,
        "stdio" => false,
        _ => return Err(invalid("Choose a hosted or a local server.")),
    };
    if http {
        let url = input.url.as_deref().unwrap_or_default().trim();
        let (scheme, rest) = url.split_once("://").unwrap_or_default();
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = if authority.starts_with('[') {
            authority.split_inclusive(']').next().unwrap_or_default()
        } else {
            authority.split(':').next().unwrap_or_default()
        };
        let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
        if !printable(url)
            || url.contains(char::is_whitespace)
            || host.is_empty()
            || authority.contains('@')
            || !(scheme == "https" || (scheme == "http" && local))
        {
            return Err(invalid(
                "Enter an https:// address. Plain http:// works only for localhost.",
            ));
        }
    } else {
        let command = input.command.as_deref().unwrap_or_default().trim();
        if command.is_empty() || !printable(command) {
            return Err(invalid("Enter the command that starts the server."));
        }
        if input.arguments.len() > 40 || input.arguments.iter().any(|value| !printable(value)) {
            return Err(invalid("Check the server arguments."));
        }
    }
    for (name, value) in &input.secrets {
        let shape = !name.is_empty()
            && name.len() <= 100
            && name.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || (http && character == '-')
            })
            && !(name.starts_with(|character: char| character.is_ascii_digit()) && !http);
        if !shape {
            return Err(invalid(&format!(
                "“{name}” is not a valid {} name.",
                if http { "header" } else { "variable" }
            )));
        }
        if !http && reserved(name) {
            return Err(invalid(&format!(
                "“{name}” would change how the agent itself runs. Choose another variable."
            )));
        }
        if value.trim().chars().any(char::is_control) || value.len() > 8192 {
            return Err(invalid("Credentials must be a single line."));
        }
    }
    Ok(())
}

/// Servers share the agent's process environment, so they cannot replace its own settings.
fn reserved(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    matches!(
        name.as_str(),
        "PATH"
            | "PATHEXT"
            | "HOME"
            | "USERPROFILE"
            | "APPDATA"
            | "LOCALAPPDATA"
            | "SYSTEMROOT"
            | "WINDIR"
            | "COMSPEC"
            | "SHELL"
            | "TERM"
            | "NODE_OPTIONS"
            | "LD_PRELOAD"
    ) || [
        "SUBSHELL_",
        "CLAUDE_",
        "ANTHROPIC_",
        "OPENAI_",
        "CODEX_",
        "DYLD_",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// Package runners are batch files on Windows and need cmd.exe. Native executables do not.
fn portable_command(command: &str, arguments: &[String]) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let batch = crate::features::providers::find_executable(command).is_some_and(|path| {
            path.extension().is_some_and(|extension| {
                extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
            })
        });
        if batch {
            let mut wrapped = vec!["/d".into(), "/c".into(), command.into()];
            wrapped.extend_from_slice(arguments);
            return ("cmd.exe".into(), wrapped);
        }
    }
    (command.into(), arguments.to_vec())
}

#[derive(Debug, Default)]
pub struct LaunchTools {
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub redactions: Vec<Vec<u8>>,
    /// Every selected server may run without a permission prompt or a sign-in.
    pub unattended: bool,
}

pub(crate) fn ensure_installed(database: &Database, ids: &[String]) -> Result<(), CommandError> {
    if ids.len() > MAX_PER_GOAL {
        return Err(CommandError::new(
            "input_limit",
            format!("Select up to {MAX_PER_GOAL} tools"),
        ));
    }
    for id in ids {
        get(database, id)?;
    }
    Ok(())
}

pub(crate) fn shared_with_workers(
    database: &Database,
    ids: &[String],
) -> Result<Vec<String>, CommandError> {
    Ok(list(database)?
        .into_iter()
        .filter(|server| server.share_with_workers && ids.contains(&server.id))
        .map(|server| server.id)
        .collect())
}

/// Builds CLI configuration. Credentials travel only in the process environment.
pub(crate) fn launch(
    database: &Database,
    secrets: &Arc<dyn SecretStore>,
    ids: &[String],
    claude: bool,
    directory: &Path,
) -> Result<LaunchTools, CommandError> {
    ensure_installed(database, ids)?;
    let mut tools = LaunchTools {
        unattended: true,
        ..Default::default()
    };
    let mut config = serde_json::Map::new();
    let mut allowed = Vec::new();
    for (position, id) in ids.iter().enumerate() {
        let server = get(database, id)?;
        let values = secret_values(&server, &**secrets)?;
        let signed_in = server
            .last_check
            .as_ref()
            .is_some_and(|check| check.status == "connected");
        tools.unattended &= server.auto_approve && signed_in;
        let mut variables = BTreeMap::new();
        for (index, (name, value)) in values.into_iter().enumerate() {
            let variable = if server.transport == "http" {
                format!("SUBSHELL_MCP_{position}_{index}")
            } else {
                name.clone()
            };
            if let Some((_, current)) = tools.environment.iter().find(|(key, _)| *key == variable) {
                if *current != value {
                    return Err(CommandError::new(
                        "tool_conflict",
                        format!("Two selected servers use different values for {variable}."),
                    ));
                }
            } else {
                tools.redactions.push(value.clone().into_bytes());
                // Logs may echo the token without its scheme.
                if let Some(token) = value.strip_prefix("Bearer ") {
                    tools.redactions.push(token.into());
                }
                tools.environment.push((variable.clone(), value));
            }
            variables.insert(name, variable);
        }
        let process = server
            .command
            .as_deref()
            .map(|command| portable_command(command, &server.arguments));
        if claude {
            let references: BTreeMap<_, _> = variables
                .iter()
                .map(|(name, variable)| (name, format!("${{{variable}}}")))
                .collect();
            config.insert(
                id.clone(),
                match process {
                    Some((command, arguments)) => serde_json::json!({
                        "type": "stdio", "command": command, "args": arguments, "env": references
                    }),
                    None => serde_json::json!({
                        "type": "http", "url": server.url, "headers": references
                    }),
                },
            );
            if server.auto_approve {
                allowed.push(format!("mcp__{id}"));
            }
        } else {
            // JSON strings and string arrays are also valid TOML values.
            let mut set = |key: &str, value: String| {
                tools
                    .arguments
                    .extend(["-c".into(), format!("mcp_servers.{id}.{key}={value}")]);
            };
            match process {
                Some((command, arguments)) => {
                    set("command", serde_json::json!(command).to_string());
                    set("args", serde_json::json!(arguments).to_string());
                    if !variables.is_empty() {
                        set(
                            "env_vars",
                            serde_json::json!(variables.keys().collect::<Vec<_>>()).to_string(),
                        );
                    }
                }
                None => {
                    set("url", serde_json::json!(server.url).to_string());
                    if !variables.is_empty() {
                        let pairs = variables
                            .iter()
                            .map(|(name, variable)| format!("\"{name}\"=\"{variable}\""))
                            .collect::<Vec<_>>();
                        set("env_http_headers", format!("{{{}}}", pairs.join(",")));
                    }
                }
            }
            if server.auto_approve {
                set("default_tools_approval_mode", "\"approve\"".into());
            }
        }
    }
    if claude && !config.is_empty() {
        let path = directory.join("mcp.json");
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(directory)?;
            fs::write(&path, serde_json::json!({"mcpServers": config}).to_string())
        };
        write().map_err(|error| CommandError::new("filesystem_error", error.to_string()))?;
        // The `=` form stops these list options from swallowing the prompt that follows.
        tools
            .arguments
            .push(format!("--mcp-config={}", path.to_string_lossy()));
        if !allowed.is_empty() {
            tools
                .arguments
                .push(format!("--allowedTools={}", allowed.join(",")));
        }
    }
    Ok(tools)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::keychain::MemorySecretStore;

    fn hosted(name: &str, url: &str) -> SaveInput {
        SaveInput {
            id: None,
            name: name.into(),
            transport: "http".into(),
            url: Some(url.into()),
            command: None,
            arguments: vec![],
            secrets: BTreeMap::new(),
            default_on: false,
            share_with_workers: false,
            auto_approve: false,
            create: false,
        }
    }

    fn setup() -> (tempfile::TempDir, Database, MemorySecretStore) {
        let root = tempfile::tempdir().unwrap();
        let database = Database::initialize(&root.path().join("db")).unwrap();
        (root, database, MemorySecretStore::default())
    }

    #[test]
    fn credentials_reach_the_cli_only_through_its_environment() {
        let (root, database, secrets) = setup();
        let mut input = hosted("Git Hub", "https://example.test/mcp");
        input
            .secrets
            .insert("Authorization".into(), "Bearer marker-secret".into());
        let server = save(input, &database, &secrets).unwrap();
        assert_eq!(server.id, "git-hub");
        assert!(
            !serde_json::to_string(&server)
                .unwrap()
                .contains("marker-secret")
        );
        let store: Arc<dyn SecretStore> = Arc::new(secrets);
        for claude in [true, false] {
            let tools = launch(
                &database,
                &store,
                &["git-hub".into()],
                claude,
                &root.path().join("run"),
            )
            .unwrap();
            assert!(!tools.arguments.join(" ").contains("marker-secret"));
            assert_eq!(tools.environment[0].0, "SUBSHELL_MCP_0_0");
            assert_eq!(tools.environment[0].1, "Bearer marker-secret");
            assert!(tools.redactions.contains(&b"marker-secret".to_vec()));
            assert!(!tools.unattended);
        }
        let file = fs::read_to_string(root.path().join("run/mcp.json")).unwrap();
        assert!(file.contains("${SUBSHELL_MCP_0_0}") && !file.contains("marker-secret"));
        let database_bytes = fs::read(root.path().join("db")).unwrap();
        assert!(
            !database_bytes
                .windows(13)
                .any(|window| window == b"marker-secret")
        );
    }

    #[test]
    fn changing_the_address_forgets_the_old_credential() {
        let (_root, database, secrets) = setup();
        let mut input = hosted("Docs", "https://one.test/mcp");
        input.secrets.insert("X-Key".into(), "marker".into());
        save(input, &database, &secrets).unwrap();
        let same = save(hosted("Docs", "https://one.test/mcp"), &database, &secrets).unwrap();
        assert_eq!(same.secret_names, ["X-Key"]);
        let moved = save(hosted("Docs", "https://two.test/mcp"), &database, &secrets).unwrap();
        assert!(moved.secret_names.is_empty());
        assert_eq!(secrets.get("mcp:docs").unwrap(), None);
    }

    #[test]
    fn rejects_unsafe_addresses_and_reserved_variables() {
        let (_root, database, secrets) = setup();
        for url in [
            "http://example.test/mcp",
            "https://user:pass@example.test",
            "http://localhost.evil.test",
            "https://",
            "file:///etc/passwd",
        ] {
            assert!(
                save(hosted("Bad", url), &database, &secrets).is_err(),
                "{url}"
            );
        }
        for url in ["http://localhost:3000/mcp", "http://[::1]:3000/mcp"] {
            assert!(
                save(hosted("Local", url), &database, &secrets).is_ok(),
                "{url}"
            );
        }
        let mut input = hosted("Local tool", "");
        input.transport = "stdio".into();
        input.command = Some("server".into());
        input
            .secrets
            .insert("ANTHROPIC_API_KEY".into(), "value".into());
        assert!(save(input, &database, &secrets).is_err());
    }

    #[test]
    fn local_servers_keep_each_argument_separate_for_both_clis() {
        let (root, database, secrets) = setup();
        let mut input = hosted("Files", "");
        input.transport = "stdio".into();
        input.command = Some("native-server".into());
        input.arguments = vec!["--root".into(), "C:\\My \"files\"".into()];
        input.auto_approve = true;
        save(input, &database, &secrets).unwrap();
        let store: Arc<dyn SecretStore> = Arc::new(secrets);
        let ids = ["files".to_string()];
        let codex = launch(&database, &store, &ids, false, root.path()).unwrap();
        assert!(
            codex
                .arguments
                .contains(&r#"mcp_servers.files.args=["--root","C:\\My \"files\""]"#.to_string())
        );
        let claude = launch(&database, &store, &ids, true, root.path()).unwrap();
        assert_eq!(claude.arguments[1], "--allowedTools=mcp__files");
        assert!(launch(&database, &store, &["missing".into()], true, root.path()).is_err());
    }

    #[test]
    fn every_catalog_entry_can_be_installed() {
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            name: String,
            transport: String,
            url: Option<String>,
            command: Option<String>,
            #[serde(default)]
            arguments: Vec<String>,
        }
        let (_root, database, secrets) = setup();
        let catalog: Vec<Entry> =
            serde_json::from_str(include_str!("../../../resources/mcp-catalog.json")).unwrap();
        for entry in &catalog {
            let mut input = hosted(&entry.name, "");
            input.id = Some(entry.id.clone());
            input.transport = entry.transport.clone();
            input.url = entry.url.clone();
            input.command = entry.command.clone();
            input.arguments = entry.arguments.clone();
            input.create = true;
            save(input, &database, &secrets).unwrap();
        }
        assert_eq!(list(&database).unwrap().len(), catalog.len());
    }
}
