use super::*;
use crate::platform::process;
use std::{
    io::Read,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    command: String,
    status: String,
    exit_code: Option<i32>,
    output: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub(super) attempt_id: String,
    attempt_number: u32,
    pub(super) phase: String,
    created_at: String,
    feedback: Option<String>,
    pub(super) checks: Vec<Check>,
}

pub(super) fn history(db: &Database, task: &str) -> Result<Vec<Report>, CommandError> {
    let conn = db.connect()?;
    let mut query=conn.prepare("SELECT v.attempt_id,a.attempt_number,v.phase,v.created_at,v.checks_json,a.feedback FROM verification_reports v JOIN review_attempts a ON a.id=v.attempt_id JOIN review_records r ON r.id=a.review_record_id WHERE r.task_id=?1 ORDER BY v.id DESC")?;
    let mut rows = query.query([task])?;
    let mut reports = vec![];
    while let Some(row) = rows.next()? {
        reports.push(Report {
            feedback: row.get(5)?,
            attempt_id: row.get(0)?,
            attempt_number: row.get(1)?,
            phase: row.get(2)?,
            created_at: row.get(3)?,
            checks: serde_json::from_str(&row.get::<_, String>(4)?).map_err(json_error)?,
        });
    }
    Ok(reports)
}

pub(super) fn record(
    db: &Database,
    review: &Review,
    phase: &str,
    checks: &[Check],
) -> Result<(), CommandError> {
    db.connect()?.execute(
        "INSERT INTO verification_reports(attempt_id,phase,checks_json) VALUES(?1,?2,?3)",
        params![review.id, phase, json(&checks)?],
    )?;
    Ok(())
}

pub(super) fn require_pass(checks: &[Check]) -> Result<(), CommandError> {
    if !checks.is_empty() && checks.iter().all(|c| c.status == "passed") {
        return Ok(());
    }
    Err(CommandError::new(
        "validation_failed",
        "Independent checks did not pass. Inspect the verification report.",
    ))
}

fn drain(mut stream: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut tail = Vec::new();
        let mut buffer = [0; 4096];
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            tail.extend_from_slice(&buffer[..n]);
            if tail.len() > 4096 {
                tail.drain(..tail.len() - 4096);
            }
        }
        let _ = tx.send(String::from_utf8_lossy(&tail).into_owned());
    });
    rx
}

fn run(directory: &Path, command: &str) -> std::io::Result<Check> {
    #[cfg(windows)]
    let mut shell = process::command("cmd.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // cmd.exe has its own quoting rules. /s removes only the outer pair of quotes.
        shell.raw_arg(format!("/d /s /c \"{command}\""));
    }
    #[cfg(not(windows))]
    let mut shell = process::command("/bin/sh");
    #[cfg(not(windows))]
    shell.args(["-c", command]);
    shell.env_clear();
    for key in [
        "PATH",
        "HOME",
        "USERPROFILE",
        "SYSTEMROOT",
        "COMSPEC",
        "PATHEXT",
        "TEMP",
        "TMP",
        "APPDATA",
        "LOCALAPPDATA",
        "LANG",
        "CARGO_HOME",
        "RUSTUP_HOME",
    ] {
        if let Some(value) = std::env::var_os(key) {
            shell.env(key, value);
        }
    }
    let mut child = shell
        .env("CI", "1")
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = drain(child.stdout.take().unwrap());
    let stderr = drain(child.stderr.take().unwrap());
    let start = Instant::now();
    let exit = loop {
        if let Some(exit) = child.try_wait()? {
            break Some(exit);
        }
        if start.elapsed() > Duration::from_secs(300) {
            process::kill_tree(&mut child);
            break None;
        }
        thread::sleep(Duration::from_millis(80));
    };
    let mut output = String::new();
    for stream in [stdout, stderr] {
        let text = stream
            .recv_timeout(Duration::from_secs(1))
            .unwrap_or_else(|_| "Output stream still open".into());
        for line in text.lines() {
            let lower = line.to_ascii_lowercase();
            if [
                "token",
                "password",
                "secret",
                "authorization",
                "api_key",
                "api-key",
                "sk-",
                "bearer ",
            ]
            .iter()
            .any(|k| lower.contains(k))
            {
                output.push_str("[redacted]\n");
            } else {
                output.push_str(line);
                output.push('\n');
            }
        }
    }
    let lower = output.to_lowercase();
    let status = if exit.is_none() {
        output.push_str("Timed out after 5 minutes");
        "blocked"
    } else if [
        "no tests found",
        "no tests to run",
        "collected 0 items",
        "no test specified",
        "no test files",
        "no tests ran",
        "0 tests collected",
        "no tests were found",
    ]
    .iter()
    .any(|s| lower.contains(s))
        || lower
            .lines()
            .any(|line| line.trim_start().starts_with("0 passing"))
        || lower.contains("running 0 tests")
            && !lower.lines().any(|line| {
                line.split_once(" passed")
                    .and_then(|(start, _)| start.split_whitespace().last())
                    .and_then(|count| count.parse::<usize>().ok())
                    .is_some_and(|n| n > 0)
            })
    {
        "not_tested"
    } else if matches!(exit.and_then(|e| e.code()), Some(126 | 127 | 9009))
        || lower.contains("is not recognized as an internal")
        || lower.contains("missing script:")
    {
        "blocked"
    } else if exit.is_some_and(|e| e.success()) {
        "passed"
    } else {
        "failed"
    };
    Ok(Check {
        command: command.into(),
        status: status.into(),
        exit_code: exit.and_then(|e| e.code()),
        output,
    })
}

pub(super) fn execute(directory: &Path, commands: &[String]) -> Vec<Check> {
    let mut checks = Vec::new();
    for command in commands.iter().filter(|c| !c.trim().is_empty()) {
        checks.push(run(directory, command).unwrap_or_else(|e| Check {
            command: command.clone(),
            status: "blocked".into(),
            exit_code: None,
            output: e.to_string(),
        }));
    }
    if checks.is_empty() {
        checks.push(Check {
            command: "No checks configured".into(),
            status: "not_tested".into(),
            exit_code: None,
            output: String::new(),
        })
    }
    checks
}

fn verify(
    input: MergeInput,
    db: &Database,
    paths: &RuntimePaths,
    git: &GitService,
) -> Result<Review, CommandError> {
    let VerifiedReview {
        review,
        project_path,
    } = verified_review(&input.attempt_id, &input.fingerprint, db)?;
    if review.decision != "pending"
        || get_or_create(&review.task_id, db, paths, git)?.id != review.id
    {
        return Err(CommandError::new(
            "review_stale",
            "Refresh the review before running checks",
        ));
    }
    let root = paths
        .data_dir
        .join("verification")
        .join(Uuid::new_v4().to_string());
    fs::create_dir_all(&root).map_err(io_error)?;
    let combined = root.join("combined");
    let prepare = || -> Result<(), CommandError> {
        let mut commits = vec![];
        for (i, run) in review.runs.iter().enumerate() {
            let patch = fs::read(&run.patch_path).map_err(io_error)?;
            if sha256(&patch) != run.patch_sha256 {
                return Err(CommandError::new("review_corrupt", "Patch changed"));
            }
            if !patch.is_empty() {
                commits.push(git.snapshot_commit(
                    &project_path,
                    &review.base_revision,
                    &root.join(i.to_string()),
                    &patch,
                    &run.title,
                )?);
            }
        }
        git.prepare_integration(&project_path, &review.base_revision, &commits, &combined)?;
        Ok(())
    };
    let checks = match prepare() {
        Ok(()) => execute(&combined, &review.validation_commands),
        Err(e) => vec![Check {
            command: "Combine worker patches".into(),
            status: "blocked".into(),
            exit_code: None,
            output: format!("{} {}", e.message, e.details.unwrap_or_default()),
        }],
    };
    record(db, &review, "review", &checks)?;
    if require_pass(&checks).is_ok() {
        let _ = git.remove_worktree(&project_path, &combined);
    }
    review_by_id(db, &review.id)
}

#[tauri::command]
pub async fn review_verify(
    input: MergeInput,
    database: State<'_, Database>,
    paths: State<'_, RuntimePaths>,
    git: State<'_, GitService>,
) -> Result<Review, CommandError> {
    let (db, paths, git) = (
        database.inner().clone(),
        paths.inner().clone(),
        git.inner().clone(),
    );
    tauri::async_runtime::spawn_blocking(move || verify(input, &db, &paths, &git))
        .await
        .map_err(|e| CommandError::new("verification_error", e.to_string()))?
}

use crate::features::runs::RunService;

fn repair_owner<'a>(review: &'a Review, failure: &Check) -> Option<&'a RunSnapshot> {
    let writers = review
        .runs
        .iter()
        .filter(|r| !r.files.is_empty())
        .collect::<Vec<_>>();
    if writers.len() == 1 {
        return Some(writers[0]);
    }
    let text = failure.output.replace('\\', "/");
    let mut matches = writers
        .into_iter()
        .filter(|r| r.files.iter().any(|f| text.contains(f)));
    let owner = matches.next()?;
    matches.next().is_none().then_some(owner)
}

fn repair_loop(
    mut current: Review,
    db: &Database,
    paths: &RuntimePaths,
    git: &GitService,
    runs: &RunService,
) -> Result<Review, CommandError> {
    for _ in 0..2 {
        let Some(report) = current
            .reports
            .first()
            .filter(|r| r.attempt_id == current.id)
        else {
            break;
        };
        if report
            .checks
            .iter()
            .any(|c| matches!(c.status.as_str(), "blocked" | "not_tested"))
        {
            break;
        }
        let Some(failure) = report.checks.iter().find(|c| c.status == "failed") else {
            break;
        };
        let Some(owner) = repair_owner(&current, failure) else {
            break;
        };
        let finding = format!(
            "Worker {}\nReproduce with {}\nExpected exit 0, observed {:?}\n{}",
            owner.title,
            failure.command,
            failure.exit_code,
            failure.output.chars().take(2400).collect::<String>()
        );
        decide(
            ReviewDecisionInput {
                attempt_id: current.id.clone(),
                fingerprint: current.fingerprint.clone(),
                feedback: finding.clone(),
            },
            "sent_back",
            db,
            git,
        )?;
        let mut worker = runs.repair(&owner.run_id, &finding)?;
        let start = Instant::now();
        while matches!(worker.status.as_str(), "preparing" | "running")
            && start.elapsed() < Duration::from_secs(600)
        {
            thread::sleep(Duration::from_millis(750));
            worker = runs.get(&owner.run_id)?.ok_or_else(|| {
                CommandError::new("missing_worker", "Repair worker is unavailable")
            })?;
        }
        if worker.status != "succeeded" {
            return Err(CommandError::new(
                "repair_paused",
                "Automatic checks paused. Inspect the worker session.",
            ));
        }
        let next = get_or_create(&current.task_id, db, paths, git)?;
        let unchanged = next
            .runs
            .iter()
            .any(|r| r.run_id == owner.run_id && r.patch_sha256 == owner.patch_sha256);
        current = verify(
            MergeInput {
                attempt_id: next.id,
                fingerprint: next.fingerprint,
            },
            db,
            paths,
            git,
        )?;
        if unchanged {
            break;
        }
    }
    Ok(current)
}

#[tauri::command]
pub async fn review_repair(
    input: MergeInput,
    database: State<'_, Database>,
    paths: State<'_, RuntimePaths>,
    git: State<'_, GitService>,
    service: State<'_, RunService>,
) -> Result<Review, CommandError> {
    let (db, paths, git, runs) = (
        database.inner().clone(),
        paths.inner().clone(),
        git.inner().clone(),
        service.inner().clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let current = verified_review(&input.attempt_id, &input.fingerprint, &db)?.review;
        if current.decision != "pending"
            || get_or_create(&current.task_id, &db, &paths, &git)?.id != current.id
        {
            return Err(CommandError::new(
                "review_stale",
                "Refresh the review first",
            ));
        }
        repair_loop(current, &db, &paths, &git, &runs)
    })
    .await
    .map_err(|e| CommandError::new("repair_failed", e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_tests_and_failures_never_count_as_passes() {
        let dir = tempfile::tempdir().unwrap();
        assert!(require_pass(&execute(dir.path(), &[])).is_err());
        let checks = execute(
            dir.path(),
            &[
                "echo success".into(),
                "echo No tests found".into(),
                "exit 4".into(),
                "subshell_missing_tool_548".into(),
                "echo API_KEY=sensitive".into(),
            ],
        );
        assert_eq!(
            checks.iter().map(|c| c.status.as_str()).collect::<Vec<_>>(),
            ["passed", "not_tested", "failed", "blocked", "passed"]
        );
        assert!(!checks[4].output.contains("sensitive"));
        assert!(require_pass(&checks).is_err());
    }
}

#[cfg(windows)]
#[test]
fn windows_checks_keep_inner_quotes_and_chained_commands() {
    let directory = tempfile::tempdir().unwrap();
    let check = run(directory.path(), "echo \"a b\" && echo second").unwrap();
    assert_eq!(check.status, "passed");
    assert_eq!(
        check.output.split_whitespace().collect::<Vec<_>>(),
        ["\"a", "b\"", "second"]
    );
}
