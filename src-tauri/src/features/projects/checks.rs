use std::{fs, path::Path};

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedCheck {
    pub command: String,
    pub source: &'static str,
}

const SCRIPTS: [&str; 8] = [
    "typecheck",
    "type-check",
    "check",
    "lint",
    "test",
    "build:web",
    "build",
    "test:e2e",
];

pub(super) fn detect(root: &Path) -> Vec<SuggestedCheck> {
    let mut checks = Vec::new();
    let has = |name: &str| root.join(name).is_file();
    let mut add = |command: String, source| checks.push(SuggestedCheck { command, source });
    if let Some(package) = fs::read(root.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    {
        let (install, run) = if has("pnpm-lock.yaml") {
            ("pnpm install --frozen-lockfile", "pnpm run")
        } else if has("yarn.lock") {
            ("yarn install --frozen-lockfile", "yarn run")
        } else if has("bun.lock") || has("bun.lockb") {
            ("bun install --frozen-lockfile", "bun run")
        } else if has("package-lock.json") {
            ("npm ci", "npm run")
        } else {
            ("npm install", "npm run")
        };
        let scripts: Vec<_> = SCRIPTS
            .into_iter()
            .filter(|name| {
                package["scripts"][name]
                    .as_str()
                    .is_some_and(|script| !script.contains("no test specified"))
            })
            .collect();
        let needs_install = ["dependencies", "devDependencies"]
            .iter()
            .any(|key| package[key].as_object().is_some_and(|map| !map.is_empty()));
        if !scripts.is_empty() && needs_install {
            // Every verification worktree starts without installed packages.
            add(install.into(), "package.json");
        }
        for name in scripts {
            add(format!("{run} {name}"), "package.json");
        }
    }
    for (manifest, argument) in [
        ("Cargo.toml", ""),
        (
            "src-tauri/Cargo.toml",
            " --manifest-path src-tauri/Cargo.toml",
        ),
    ] {
        if has(manifest) {
            add(format!("cargo test{argument}"), "Cargo.toml");
        }
    }
    if has("go.mod") {
        add("go test ./...".into(), "go.mod");
    }
    if has("pytest.ini") || has("conftest.py") || has("tests/conftest.py") {
        add("python -m pytest".into(), "pytest");
    }
    if has("gradlew") {
        let command = if cfg!(windows) {
            "gradlew.bat test"
        } else {
            "./gradlew test"
        };
        add(command.into(), "Gradle");
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_only_checks_the_repository_defines() {
        let root = tempfile::tempdir().unwrap();
        assert!(detect(root.path()).is_empty());
        fs::write(root.path().join("pnpm-lock.yaml"), "").unwrap();
        fs::write(root.path().join("package.json"), r#"{"devDependencies":{"vite":"1"},"scripts":{"test":"echo \"Error: no test specified\" && exit 1","lint":"eslint .","deploy":"ship"}}"#).unwrap();
        fs::create_dir(root.path().join("src-tauri")).unwrap();
        fs::write(root.path().join("src-tauri/Cargo.toml"), "").unwrap();
        let commands: Vec<_> = detect(root.path())
            .into_iter()
            .map(|check| check.command)
            .collect();
        assert_eq!(
            commands,
            [
                "pnpm install --frozen-lockfile",
                "pnpm run lint",
                "cargo test --manifest-path src-tauri/Cargo.toml"
            ]
        );
    }
}
