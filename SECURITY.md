# Security Policy

## Reporting a Vulnerability

`cv-gh` is maintained by **Cognivyn Infrasys LLP**. If you discover a security issue (especially any potential credential or token leakage), please **do not** open a public GitHub issue.

Instead, report it privately via GitHub Security Advisories on [`Cognivyn/cv-gh`](https://github.com/Cognivyn/cv-gh/security/advisories) or email `oss@cognivyn.com`.

## Scope & Guarantees

- `cv-gh` retrieves tokens from the local `gh` keyring (`gh auth token -u <user>`) in memory and passes `GH_TOKEN` only to the spawned child process.
- Tokens are never persisted to `.cv-gh.toml`, `profiles.toml`, or printed in `doctor` / `--json` diagnostics.
- The npm installer (`packages/node-wrapper/install.js`) enforces HTTPS-only redirects when fetching release archives.
