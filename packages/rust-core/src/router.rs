use anyhow::{bail, Context, Result};
use std::ffi::OsString;
use std::io::{self, Read};
use std::process::Command;

use crate::config::{Provider, ResolvedProfile};

/// Retrieves the OAuth/PAT token for `user` from the local `gh` keyring without printing it.
pub fn resolve_gh_token(user: &str) -> Result<String> {
    let output = Command::new("gh")
        .args(["auth", "token", "-u", user])
        .output()
        .context("failed to execute `gh auth token`; is GitHub CLI (gh) installed?")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "failed to resolve gh token for user '{}': {}",
            user,
            stderr.trim()
        );
    }
    let token = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if token.is_empty() {
        bail!("`gh auth token -u {}` returned an empty token", user);
    }
    Ok(token)
}

/// Executes `gh <args...>` as a child process with `GH_TOKEN` scoped strictly to that process.
pub fn exec_gh_passthrough(args: &[OsString], resolved: Option<&ResolvedProfile>) -> Result<i32> {
    let mut command = Command::new("gh");
    command.args(args);

    if let Some(res) = resolved {
        if res.profile.provider != Provider::Github {
            bail!(
                "profile '{}' uses provider '{}', which is not supported by `gh` passthrough",
                res.name,
                res.profile.provider
            );
        }
        let token = resolve_gh_token(&res.profile.user)?;
        command.env("GH_TOKEN", token);
    }

    let status = command
        .status()
        .context("GitHub CLI (gh) is required for passthrough commands")?;
    Ok(status.code().unwrap_or(1))
}

/// Runs `gh <args...>` capturing stdout; injects `GH_TOKEN` for the resolved profile.
pub fn capture_gh(args: &[String], resolved: Option<&ResolvedProfile>) -> Result<String> {
    let mut cmd = Command::new("gh");
    cmd.args(args);
    if let Some(res) = resolved {
        if res.profile.provider != Provider::Github {
            bail!(
                "profile '{}' uses provider '{}', which is not supported by `gh`",
                res.name,
                res.profile.provider
            );
        }
        let token = resolve_gh_token(&res.profile.user)?;
        cmd.env("GH_TOKEN", token);
    }
    let output = cmd.output().context("failed to execute `gh`")?;
    if !output.status.success() {
        bail!(
            "gh {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Executes `git <args...>` with per-profile SSH key (`GIT_SSH_COMMAND`) or HTTPS token routing.
pub fn exec_git_passthrough(args: &[OsString], resolved: Option<&ResolvedProfile>) -> Result<i32> {
    let mut command = Command::new("git");
    command.args(args);

    if let Some(res) = resolved {
        if let Some(ssh_key) = &res.profile.ssh_key {
            let escaped = ssh_key.replace('\'', "'\\''");
            let ssh_cmd = format!("ssh -i '{}' -o IdentitiesOnly=yes", escaped);
            command.env("GIT_SSH_COMMAND", ssh_cmd);
        } else if res.profile.provider == Provider::Github {
            // Expose the resolved profile so `cv-gh credential-helper` (if configured) picks it up.
            command.env("CV_GH_PROFILE", &res.name);
        }
    }

    let status = command
        .status()
        .context("failed to execute `git`; ensure Git is installed")?;
    Ok(status.code().unwrap_or(1))
}

/// Implements `git credential` helper protocol (`get` / `store` / `erase`) for seamless HTTPS auth.
pub fn exec_credential_helper(op: &str, resolved: Option<&ResolvedProfile>) -> Result<()> {
    if op != "get" {
        return Ok(());
    }

    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .context("failed to read credential query from stdin")?;

    let mut protocol = None;
    let mut host = None;
    for line in input.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "protocol" => protocol = Some(v.trim().to_string()),
                "host" => host = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }

    if protocol.as_deref() != Some("https") || host.as_deref() != Some("github.com") {
        return Ok(());
    }

    if let Some(res) = resolved {
        if res.profile.provider == Provider::Github {
            let token = resolve_gh_token(&res.profile.user)?;
            println!("protocol=https");
            println!("host=github.com");
            println!("username={}", res.profile.user);
            println!("password={}", token);
        }
    }

    Ok(())
}
