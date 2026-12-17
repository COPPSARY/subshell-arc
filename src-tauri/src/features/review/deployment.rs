use super::*;
use crate::features::providers::find_executable;
use crate::platform::process::command;
use std::process::Stdio;

fn linked_ids(path: &Path) -> Result<(String, String), CommandError> {
    let missing = || {
        CommandError::new(
            "vercel_unlinked",
            "Run vercel link in this project before deploying a preview",
        )
    };
    let config = fs::read(path.join(".vercel/project.json")).map_err(|_| missing())?;
    let link: serde_json::Value = serde_json::from_slice(&config).map_err(|_| missing())?;
    let id = |key: &str| {
        link[key]
            .as_str()
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            .map(str::to_owned)
            .ok_or_else(missing)
    };
    Ok((id("orgId")?, id("projectId")?))
}

fn deploy(
    input: MergeInput,
    db: &Database,
    paths: &RuntimePaths,
    git: &GitService,
) -> Result<String, CommandError> {
    let VerifiedReview {
        review,
        project_path,
    } = verified_review(&input.attempt_id, &input.fingerprint, db)?;
    let unverified = || {
        CommandError::new(
            "deployment_blocked",
            "Merge a review with passing checks before deployment",
        )
    };
    let revision = review.merged_revision.as_ref().ok_or_else(unverified)?;
    let report = review
        .reports
        .iter()
        .find(|r| r.attempt_id == review.id && r.phase == "merge")
        .ok_or_else(unverified)?;
    verification::require_pass(&report.checks)?;
    if review.decision != "approved" || review.validation_commands.is_empty() {
        return Err(unverified());
    }
    let (org, project) = linked_ids(&project_path)?;
    let cli = find_executable("vercel").ok_or_else(|| {
        CommandError::new("cli_missing", "Install and sign in to the Vercel CLI first")
    })?;
    let checkout = paths
        .data_dir
        .join("deployments")
        .join(Uuid::new_v4().to_string());
    fs::create_dir_all(checkout.parent().unwrap()).map_err(io_error)?;
    git.create_worktree(&project_path, revision, &checkout)?;
    let output = command(cli)
        .args(["deploy", "--target=preview"])
        .current_dir(&checkout)
        .env("VERCEL_ORG_ID", org)
        .env("VERCEL_PROJECT_ID", project)
        .stdin(Stdio::null())
        .output()
        .map_err(io_error)?;
    let url = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() || !url.starts_with("https://") || url.contains(char::is_whitespace)
    {
        return Err(CommandError::new(
            "deploy_unconfirmed",
            format!(
                "No confirmed preview URL. Check Vercel access and deployment history. Checkout preserved at {}",
                checkout.display()
            ),
        ));
    }
    let _ = git.remove_worktree(&project_path, &checkout);
    Ok(url)
}

#[tauri::command]
pub async fn review_deploy_preview(
    input: MergeInput,
    database: State<'_, Database>,
    paths: State<'_, RuntimePaths>,
    git: State<'_, GitService>,
) -> Result<String, CommandError> {
    let (db, paths, git) = (
        database.inner().clone(),
        paths.inner().clone(),
        git.inner().clone(),
    );
    tauri::async_runtime::spawn_blocking(move || deploy(input, &db, &paths, &git))
        .await
        .map_err(|e| CommandError::new("deployment_error", e.to_string()))?
}

#[test]
fn requires_explicit_vercel_link() {
    let root = tempfile::tempdir().unwrap();
    assert!(linked_ids(root.path()).is_err());
    fs::create_dir(root.path().join(".vercel")).unwrap();
    fs::write(
        root.path().join(".vercel/project.json"),
        r#"{"orgId":"team_a","projectId":"prj_b"}"#,
    )
    .unwrap();
    assert_eq!(
        linked_ids(root.path()).unwrap(),
        ("team_a".into(), "prj_b".into())
    );
}
