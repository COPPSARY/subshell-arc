//! Turns a rough idea into an editable specification with one read-only CLI turn.
use std::{sync::mpsc, time::Instant};

use super::*;

const DRAFT_TIMEOUT: Duration = Duration::from_secs(240);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftInput {
    pub request_id: String,
    pub project_id: String,
    pub provider_id: String,
    pub goal: String,
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelInput {
    pub request_id: String,
}

#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Specification {
    pub requirements: Vec<String>,
    pub criteria: Vec<String>,
    pub behavior: Vec<String>,
    pub constraints: Vec<String>,
    pub scenarios: Vec<String>,
}

#[tauri::command]
pub async fn intent_draft(
    input: DraftInput,
    service: State<'_, RunService>,
) -> Result<Specification, CommandError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.draft_specification(&input))
        .await
        .map_err(|error| CommandError::new("draft_failed", error.to_string()))?
}

#[tauri::command]
pub fn intent_cancel(input: CancelInput, service: State<RunService>) -> Result<(), CommandError> {
    service.processes.stop(&process_id(&input.request_id))
}

fn process_id(request_id: &str) -> String {
    format!("intent-{request_id}")
}

impl RunService {
    fn draft_specification(&self, input: &DraftInput) -> Result<Specification, CommandError> {
        let goal = input.goal.trim();
        if goal.is_empty() || goal.len() > 32 * 1024 {
            return Err(CommandError::new(
                "invalid_goal",
                "Describe the idea in up to 32 KiB of text",
            ));
        }
        validate_images(&input.images)?;
        let request = Uuid::parse_str(&input.request_id)
            .map_err(|_| CommandError::new("invalid_request", "Start the draft again"))?
            .to_string();
        let project: String = self.database.connect()?.query_row(
            "SELECT path FROM projects WHERE id=?1",
            [&input.project_id],
            |row| row.get(0),
        )?;
        let provider = providers::resolve(&self.database, &input.provider_id)?;
        let session = provider.new_session_id();
        // Only these CLIs offer an enforced read-only mode for the opened checkout.
        let mut arguments = (provider.is_claude() || provider.is_codex())
            .then(|| provider.background_arguments("planner", session.as_deref()))
            .flatten()
            .ok_or_else(|| {
                CommandError::new(
                    "draft_unsupported",
                    "Choose a standard Claude Code or Codex account to draft a specification",
                )
            })?;
        let id = process_id(&request);
        let directory = self.paths.data_dir.join("runs").join(&id);
        let mut images = Vec::new();
        for (index, image) in input.images.iter().enumerate() {
            let source = Path::new(image);
            let folder = directory.join("images");
            fs::create_dir_all(&folder).map_err(io_error)?;
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let copy = folder.join(format!("reference-{}.{extension}", index + 1));
            fs::copy(source, &copy).map_err(io_error)?;
            images.push(copy.to_string_lossy().into_owned());
        }
        if !images.is_empty() {
            if provider.is_claude() {
                // Grant access to the copies only, not to the folder they came from.
                arguments.insert(
                    0,
                    format!("--add-dir={}", directory.join("images").to_string_lossy()),
                );
            } else {
                let stdin = arguments.len() - 1;
                arguments.splice(
                    stdin..stdin,
                    images.iter().map(|image| format!("--image={image}")),
                );
            }
        }
        let config_root = provider.runtime_config_root(directory.join("config"));
        fs::create_dir_all(&config_root).map_err(io_error)?;
        let (environment, redactions) = self.provider_environment(&provider, &config_root, 0)?;
        let log = directory.join("output.log");
        let (sender, receiver) = mpsc::channel();
        self.processes.launch_mode(
            id.clone(),
            ProcessSpec {
                executable: provider.executable().into(),
                arguments,
                cwd: PathBuf::from(project),
                environment,
                log_path: log.clone(),
                stdin: Some(prompt(goal, &images).into_bytes()),
                redactions,
            },
            Arc::new(move |notice| {
                if let ProcessNotice::Exited { success, .. } = notice {
                    let _ = sender.send(success);
                }
            }),
            true,
        )?;
        let started = Instant::now();
        let success = loop {
            match receiver.recv_timeout(Duration::from_millis(500)) {
                Ok(success) => break success,
                Err(mpsc::RecvTimeoutError::Timeout) if started.elapsed() < DRAFT_TIMEOUT => {}
                Err(_) => {
                    let _ = self.processes.stop(&id);
                    return Err(CommandError::new(
                        "draft_timeout",
                        "The CLI did not finish within four minutes. Try a shorter brief.",
                    ));
                }
            }
        };
        let output = fs::read(&log).unwrap_or_default();
        if !success {
            return Err(if provider.parse_output(&output).auth_required {
                CommandError::new("login_required", "Sign in again in Providers, then retry")
            } else {
                CommandError::new(
                    "draft_failed",
                    format!("No draft was produced. The CLI log is at {}", log.display()),
                )
            });
        }
        let specification = parse(&output)?;
        let _ = fs::remove_dir_all(&directory);
        Ok(specification)
    }
}

fn parse(output: &[u8]) -> Result<Specification, CommandError> {
    let message = final_message(output);
    let mut specification: Specification =
        serde_json::from_str(json_body(&message)).map_err(|_| {
            CommandError::new(
                "invalid_draft",
                "The CLI did not return a specification. Your text is unchanged, so you can retry.",
            )
        })?;
    for list in [
        &mut specification.requirements,
        &mut specification.criteria,
        &mut specification.behavior,
        &mut specification.constraints,
        &mut specification.scenarios,
    ] {
        // Each entry becomes one editable line.
        *list = list
            .iter()
            .map(|item| item.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|item| !item.is_empty())
            .take(12)
            .collect();
    }
    if specification.criteria.is_empty() {
        return Err(CommandError::new(
            "invalid_draft",
            "The draft had no acceptance criteria. Add more detail and retry.",
        ));
    }
    Ok(specification)
}

fn prompt(goal: &str, images: &[String]) -> String {
    let images = if images.is_empty() {
        String::new()
    } else {
        format!(
            "\nReference images are attached or readable here. Describe only what they show: {}\n",
            serde_json::json!(images)
        )
    };
    format!(
        r#"Write an engineering specification for the idea below. Inspect this repository read-only so the result fits its actual stack and conventions. Do not edit files, run builds or start the work.
{images}
Return only one JSON object, with no prose around it:
{{"requirements":[],"criteria":[],"behavior":[],"constraints":[],"scenarios":[]}}

- requirements: what must be possible, one capability per entry.
- criteria: observable results that another person could check and mark passed or failed. Give 3 to 7.
- behavior: how it responds, including loading, empty and error states when relevant.
- constraints: repository conventions, compatibility or limits that apply.
- scenarios: concrete test cases, including at least one failure case.
Use one short sentence per entry. Do not invent business facts. If something important is ambiguous, add a constraint that starts with "Assumption:".

Idea:
{goal}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::keychain::MemorySecretStore;

    #[test]
    fn reads_a_draft_from_each_cli_format() {
        let body = r#"{"criteria":["Works  offline\nalways"," "],"scenarios":["Lose network"]}"#;
        let claude = serde_json::json!({"type":"result","is_error":false,"result":format!("Here it is:\n```json\n{body}\n```")}).to_string();
        let codex = format!(
            "{}\n{}",
            serde_json::json!({"type":"item.completed","item":{"type":"agent_message","text":"Reading files"}}),
            serde_json::json!({"type":"item.completed","item":{"type":"agent_message","text":body}})
        );
        for output in [claude, codex] {
            let draft = parse(output.as_bytes()).unwrap();
            assert_eq!(draft.criteria, ["Works offline always"]);
            assert_eq!(draft.scenarios, ["Lose network"]);
        }
        assert!(parse(br#"{"type":"result","is_error":false,"result":"{}"}"#).is_err());
        assert!(parse(b"plain text").is_err());
    }

    #[test]
    fn drafts_through_a_stand_in_cli_without_touching_the_checkout() {
        let root = tempfile::tempdir().unwrap();
        let database = Database::initialize(&root.path().join("db")).unwrap();
        let checkout = root.path().join("project");
        fs::create_dir(&checkout).unwrap();
        database
            .connect()
            .unwrap()
            .execute(
                "INSERT INTO projects(id,name,path,created_at,updated_at) VALUES('p','P',?1,'now','now')",
                [checkout.to_string_lossy()],
            )
            .unwrap();
        let answer = root.path().join("answer.json");
        fs::write(
            &answer,
            r#"{"type":"result","is_error":false,"result":"{\"criteria\":[\"It loads\"]}"}"#,
        )
        .unwrap();
        let cli = root
            .path()
            .join(if cfg!(windows) { "cli.cmd" } else { "cli" });
        let script = if cfg!(windows) {
            format!(
                "@echo off\r\nmore > nul\r\ntype \"{}\"\r\n",
                answer.display()
            )
        } else {
            format!("#!/bin/sh\ncat > /dev/null\ncat \"{}\"\n", answer.display())
        };
        fs::write(&cli, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let paths = RuntimePaths {
            data_dir: root.path().join("data"),
        };
        let adapter = providers::adapters::by_key("claude").unwrap();
        let strings = |values: &[&str]| {
            values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        };
        let provider_id = Uuid::new_v4().to_string();
        providers::save(
            &providers::GenericProfile {
                id: provider_id.clone(),
                display_name: "Stand-in".into(),
                provider_type: "claude".into(),
                status: "active".into(),
                executable_path: cli.to_string_lossy().into(),
                arguments: strings(adapter.launch_arguments()),
                resume_arguments: strings(adapter.resume_arguments()),
                prompt_mode: "argument".into(),
                config_root_env_var: Some("CLAUDE_CONFIG_DIR".into()),
                config_source_path: None,
                inherit_user_home: true,
            },
            &database,
            &paths,
        )
        .unwrap();
        let service = RunService::new(
            database,
            paths,
            GitService::default(),
            ContextDrafts::default(),
            ProcessSupervisor::default(),
            PortLeases::default(),
            Arc::new(MemorySecretStore::default()),
        );
        let draft = service
            .draft_specification(&DraftInput {
                request_id: Uuid::new_v4().to_string(),
                project_id: "p".into(),
                provider_id,
                goal: "Show a dashboard".into(),
                images: vec![],
            })
            .unwrap();
        assert_eq!(draft.criteria, ["It loads"]);
        assert_eq!(fs::read_dir(&checkout).unwrap().count(), 0);
    }
}
