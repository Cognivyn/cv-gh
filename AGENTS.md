# AGENTS.md — `Cognivyn/cv-gh`

## Purpose
`cv-gh` is an agent-native, stateless multi-account router and passthrough CLI for `gh` and `git` (written in Rust under `packages/rust-core`, with an npm wrapper under `packages/node-wrapper`).

## Build & Verification
Run all checks before pushing:
```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo build --release -p cv-gh
cd packages/node-wrapper && npm install --ignore-scripts --no-package-lock && npm test
```

## Architecture Rules
- **Stateless Auth Only:** Never invoke `gh auth switch` or mutate global `gh` / `git` auth state. Resolve tokens in memory via `gh auth token -u <user>` and inject `GH_TOKEN` / `GIT_SSH_COMMAND` / `CV_GH_PROFILE` strictly into child process environments.
- **Zero Secret Leakage:** Never print, log, or serialize tokens (`GH_TOKEN`, `GITHUB_TOKEN`, `password=`) to stdout, stderr, or `--json` output (except the `git credential` `get` protocol on `credential-helper`).
- **Agent-Native Output:** Native `cv-gh` commands (`profile`, `doctor`, `status`) must support `--json` for deterministic machine parsing.
- **Passthrough Preservation:** Unrecognized subcommands must forward verbatim via `#[command(external_subcommand)]` to `gh` with exit codes and stdio preserved.

## Key Files
- `packages/rust-core/src/main.rs` — Global `--as` and `--json` flags, profile resolution, exit code propagation.
- `packages/rust-core/src/cli.rs` — Subcommand routing & `External` `gh` passthrough.
- `packages/rust-core/src/config.rs` — `Provider`, `ProfilesConfig` (`~/.config/cv-gh/profiles.toml`), `.cv-gh.toml`, remote owner parsing.
- `packages/rust-core/src/router.rs` — Child-process token injection for `gh`, `git`, and `credential-helper`.
