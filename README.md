<div align="center">

# SubShell

**Plan a change, run coding agents in isolated worktrees, and verify their combined result.**

![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=111827)
![TypeScript](https://img.shields.io/badge/TypeScript-5-3178C6?logo=typescript&logoColor=white)
![SQLite](https://img.shields.io/badge/SQLite-3-003B57?logo=sqlite&logoColor=white)

</div>

## What is SubShell?

AI coding CLIs can work in separate Git worktrees and still duplicate effort, contradict decisions, or produce incompatible changes. SubShell is **the workspace that coordinates your AI agents**, sitting beside your IDE and organizing those tools around a single unit: the **Task**.

It is more than a terminal multiplexer: SubShell isolates each run, packages focused context, routes your attention to blocked work, and brings every agent's exact changes into one human-controlled review and merge flow.

```text
Plan → Assign → Build → Verify → Repair → Approve → Merge
```

## Install

Download the newest packages from [GitHub Releases](https://github.com/COPPSARY/subshell/releases/latest). The first release supports Linux x86_64 and Windows x64.

### Linux

Install the latest AppImage for your user:

```sh
curl -fsSL https://raw.githubusercontent.com/COPPSARY/subshell/main/install.sh | sh
```

This installs `subshell` in `~/.local/bin` by default. Set `SUBSHELL_INSTALL_DIR` to choose another directory. The release also includes a `.deb` package for manual installation:

```sh
sudo apt install ./SubShell_*_amd64.deb
```

### Windows

Run PowerShell and download and launch the latest `.exe` installer:

```powershell
irm https://raw.githubusercontent.com/COPPSARY/subshell/main/install.ps1 | iex
```

An `.msi` installer is also available on the latest release page. The first unsigned release may display a Windows SmartScreen warning; verify that the download came from `github.com/COPPSARY/subshell` before continuing.

Both terminal installers resolve GitHub's latest release when they run; they do not pin `v0.0.1`. Unsupported operating systems and processor architectures stop with an explanatory error.

## Development Setup

Install Node.js 20+, Rust, and the [Tauri system prerequisites](https://v2.tauri.app/start/prerequisites/), then run:

```sh
npm install
npm run tauri dev
```

For concurrent worktrees, isolate local state:

```sh
SUBSHELL_DATA_DIR=/tmp/subshell-my-feature npm run tauri dev
```

## Core Workflow

1. Open **Providers** and select **Connect** to reuse an installed CLI’s existing login and home settings. Claude Code, Codex and Kiro use status probes. Gemini’s version probe cannot verify login. You can also configure a custom CLI.
2. Open a Git repository in **Projects**. Enter a goal and choose a planner. **Specification** opens editable fields and splits multiline briefs with headings such as “Acceptance criteria” and “Test scenarios”. Enter trusted shell checks separately, one per line. Include dependency setup for fresh worktrees. Pasted prose never becomes executable commands automatically.
3. **Start agent** launches the planner. Inspect the plan, worker boundaries and dependencies. Choose accounts per assignment or leave **Automatic** to rotate through active accounts starting with the planner. Approve the plan to start the workers. Each gets its own worktree. Dependencies control order. Workers must inspect sibling results for upstream changes.
4. Inspect the agent patches in **Review**. **Run checks** assembles the patches in a detached worktree and runs the configured commands there. These are real local processes with access to the machine. Inspect changes before running them. Each check has a five-minute time limit. Keep sensitive data out of commands and output.
5. Opt in to **Auto-repair** for up to two attempts per request. A failed check routes to the only writer or the writer whose changed file appears in the output. Ambiguous ownership, blocked checks, missing tests and unchanged repairs stop automatic retries. Interactive CLIs may need a response or a manual finish. Review the new diff before approval.
6. Approve the immutable snapshot and merge locally. Configured checks must pass before approval and run again before publication. Tasks without checks can be approved manually and are recorded as untested. A zero exit code describes a command result. It does not establish coverage of every acceptance criterion. Browser evidence requires your own browser checks.
7. After a checked merge, **Deploy Vercel preview** uses an installed, authenticated Vercel CLI and the checkout’s existing project link. Confirm the upload of the exact merged revision to a preview environment. No production release is triggered by SubShell.

## Accounts and tools

- **Claude Code** can use an existing login. Add separate named profiles for Anthropic API keys or subscription tokens from [Claude’s setup-token flow](https://code.claude.com/docs/en/authentication). Each isolated profile has its own keychain entry. **Codex** supports existing logins and separate browser, device-code or API-key sign-in using the CLI keyring.
- SubShell stores entered credentials in the OS keychain. Existing logins continue to use the CLI’s own storage. Additional provider accounts may incur separate charges. Stable shared prompt prefixes and on-demand worker file reads limit duplicated context. Actual token usage depends on provider reporting.
- Reference PNG, JPEG and WebP images are passed to Codex as attachments. Claude Code receives image paths to read subject to permissions. Dictation appears only when the host exposes speech recognition. Video input is unavailable.
- **MCP tools** lists hosted and local servers from a bundled marketplace. Add your own by address, by command or by pasting a README's JSON block. **Test** performs a real MCP handshake. "Connected" appears only after the server answers. Pick servers per goal or mark them on for new goals. Claude Code and Codex are supported. Credentials stay in the OS keychain and reach the CLI through its environment. Servers that use browser sign-in are authorized in the CLI. **Share with worker agents** and **Use without asking** are off by default. The second lets agents call every tool on that server, including tools that change data.
- Verification history and MCP servers are stored locally by migrations 0013 and 0014. Back up the data directory before upgrading. Restore that backup if reverting to a build that supports only earlier schemas.

## Keyboard and Recovery

- Press `Ctrl+K` or `Cmd+K` to open the command palette. Arrow keys select, `Enter` runs a command, and `Escape` closes and restores focus.
- All task, approval, review, and merge controls are normal keyboard-focusable controls. A skip link appears when focus enters the window.
- Closing SubShell with active runs asks whether to keep the app supervising them in the background, stop them safely, or cancel. After a controlled restart, a dead process with a supported provider session resumes in the same Run and appends to the same log. A still-live process is never duplicated, and unrecoverable process loss keeps its log and worktree for inspection.

## Preview and Troubleshooting

The Review screen combines completed run worktrees in merge order without changing the opened checkout. **Preview** shows the exact command before first execution, allocates a unique localhost port, and provides logs plus Restart and Stop controls. Plain HTML/CSS/JavaScript repositories use the built-in static server; detected package or Cargo projects use their normal development command. A conflict blocks only the combined preview and identifies the conflicting files; individual run previews remain available.

When an action fails, follow the preserved-state and next-step text in the error panel. Common recovery paths are:

- **Backend unavailable:** restart the desktop app; repository files are untouched.
- **Provider missing or unauthenticated:** install/configure it in Providers, then retry or resume.
- **Target branch drifted or validation failed:** inspect the review evidence, restore a clean target, and create a fresh review snapshot.
- **Preview failed:** inspect Server logs, correct the project command, and Restart. Closing Preview stops its process and removes only SubShell's temporary preview files.

Run checks before opening a pull request:

```sh
npm test
npm run build:web
npm run build
npm run build:bundle
cargo test --manifest-path src-tauri/Cargo.toml
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
```

`npm run build` compiles the desktop executable without packaging. `npm run build:bundle` produces the host platform's distributable packages under `src-tauri/target/release/bundle/`.

## Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and keep pull requests small, feature-focused, independently tested, and easy to revert. Security issues should follow [SECURITY.md](SECURITY.md), not public issue reports.

## License

SubShell is available under the [Apache 2.0 License](LICENSE).
