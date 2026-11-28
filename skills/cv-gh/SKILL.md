---
name: cv-gh
description: Use cv-gh as a stateless multi-account GitHub and Git passthrough CLI ("OpenRouter for Git providers"). Activate when working across multiple GitHub accounts or orgs without mutating global gh auth state.
---

# `cv-gh` Agent Skill

## Core Rule for Agents
**Never run `gh auth switch` globally** when multiple agents or terminals share the machine. Use `cv-gh` so every `gh` and `git` invocation resolves its own account token in-memory for that child process only.

## Quick Commands

### Inspect active profile (JSON)
```sh
cv-gh --json profile which
cv-gh --json profile list
cv-gh --json doctor
```

### Run any `gh` command with automatic or explicit profile routing
```sh
# Auto-resolved from .cv-gh.toml or git remote origin
cv-gh repo view
cv-gh issue list --state open
cv-gh project list --owner Cognivyn

# Explicit profile override
cv-gh --as cognivyn api user --jq .login
cv-gh --as client-ops pr create --title "feat: ..."
```

### Run `git` with per-profile SSH/HTTPS routing
```sh
cv-gh --as client-ops git push origin main
```

## Profile Resolution Priority
1. `--as <profile>` flag (or `CV_GH_PROFILE` env var)
2. `.cv-gh.toml` (`profile = "..."`)
3. `git remote get-url origin` owner matched against `match_owners` in `~/.config/cv-gh/profiles.toml`
4. `default` profile in `~/.config/cv-gh/profiles.toml`
