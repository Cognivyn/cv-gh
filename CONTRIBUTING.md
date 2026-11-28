# Contributing to `cv-gh`

Thank you for contributing to `cv-gh` (open-sourced by **Cognivyn Infrasys LLP** under the MIT License)!

## Local Checks

Before opening a pull request, please ensure all Rust and Node checks pass:

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cd packages/node-wrapper && npm install --ignore-scripts --no-package-lock && npm test
```

## Design Principles

1. **Stateless Auth:** Never call `gh auth switch` or mutate global user credentials. Always inject `GH_TOKEN` / `GIT_SSH_COMMAND` only on spawned child processes.
2. **Zero Secret Leakage:** Never print tokens or credentials in stdout, stderr, logs, or `--json` payloads (outside the `git credential` `get` protocol).
3. **Agent-Native:** Keep native commands `--json`-capable and deterministic.
