# cv-gh

[![CI](https://github.com/Cognivyn/cv-gh/actions/workflows/ci.yml/badge.svg)](https://github.com/Cognivyn/cv-gh/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

> **Open-sourced by [Cognivyn Infrasys LLP](https://github.com/Cognivyn)** — an agent-native, stateless multi-account router and workflow CLI for GitHub (`gh`) and `git`.

`cv-gh` acts like an **OpenRouter for Git providers**: it resolves the right account profile from `--as`, `.cv-gh.toml`, or `git remote`, and injects `GH_TOKEN` / `GIT_SSH_COMMAND` strictly into the child process — never mutating global `gh auth` state.

## Install

With Rust:

```sh
cargo install --path packages/rust-core
```

With npm / Bun after a release is published:

```sh
npm install -g @cognivyn/cv-gh
# or
bun add -g @cognivyn/cv-gh
```

See the [usage guide](docs/usage.md) for installation choices, GitHub authentication, daily workflows, and troubleshooting.

## Commands

- `cv-gh profile init|list|which` — manage and inspect multi-account profiles (`~/.config/cv-gh/profiles.toml`).
- `cv-gh --as <profile> <any gh args...>` — stateless passthrough to `gh` with per-process `GH_TOKEN` injection.
- `cv-gh git <args...>` / `cv-gh credential-helper` — per-profile SSH key (`GIT_SSH_COMMAND`) and HTTPS credential routing.
- `cv-gh --json <command>` — machine-readable JSON output for AI agents (`profile`, `doctor`, `status`).
- `cv-gh init` — creates a `.cv-gh.toml` project config.
- `cv-gh status` — prints Git status.
- `cv-gh doctor` — checks local Git, `gh`, and profile configuration without printing secrets.
- `cv-gh pr` / `cv-gh pr evidence` / `cv-gh pr verify` — profile-aware PR creation, evidence tables, and pre-flight secret/test verification.
- `cv-gh repo catalog|export` — paginated multi-account repository discovery and Markdown/JSON inventory export.
- `cv-gh worktree spawn|list|merge|prune` — isolated git worktree coordinator for parallel agent swarms.
- `cv-gh runner switch|list|status|targets` — switch the Actions runner by updating a repo variable (`CI_RUNNER` by default), single repo or org-wide.
- `cv-gh release <tag>` — profile-aware release creation.

Run `cv-gh --help` or `cv-gh <command> --help` for all options.

## Development

```sh
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cd packages/node-wrapper && npm install --ignore-scripts --no-package-lock && npm test
```

## Contributing & Security

- See [CONTRIBUTING.md](CONTRIBUTING.md) for development setup and PR guidelines.
- See [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

---

Built & open-sourced under the [MIT License](LICENSE) by **Cognivyn Infrasys LLP**.
