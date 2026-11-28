# CLAUDE.md

See [AGENTS.md](./AGENTS.md) for architecture rules, build/test commands, and key files.

## Quick Reminders
- Always run `cargo fmt --all` and `cargo clippy --workspace --all-targets --all-features -- -D warnings` after editing Rust files.
- Keep `cv-gh` stateless: never mutate global `gh auth` state or print secret tokens.
