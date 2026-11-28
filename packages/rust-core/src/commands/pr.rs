use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use std::ffi::OsString;
use std::process::Command;

use crate::config::ResolvedProfile;
use crate::router;

#[derive(Args, Debug)]
pub struct PrArgs {
    #[command(subcommand)]
    pub action: Option<PrAction>,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub body: Option<String>,
    #[arg(long)]
    pub draft: bool,
}

#[derive(Subcommand, Debug)]
pub enum PrAction {
    /// Generate a GFM Markdown Evidence Table from the current branch diff
    Evidence(EvidenceArgs),
    /// Run pre-flight verification (secret scan + optional test command) before opening/merging a PR
    Verify(VerifyArgs),
}

#[derive(Args, Debug)]
pub struct EvidenceArgs {
    /// Base branch to diff against
    #[arg(long, default_value = "origin/main")]
    pub base: String,
}

#[derive(Args, Debug)]
pub struct VerifyArgs {
    /// Base branch to diff against
    #[arg(long, default_value = "origin/main")]
    pub base: String,
    /// Optional verification command (e.g. "cargo test --workspace")
    #[arg(long)]
    pub cmd: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EvidenceSummary {
    pub base: String,
    pub changed_files: Vec<String>,
    pub secret_findings: Vec<String>,
    pub clean: bool,
}

pub async fn execute(
    args: PrArgs,
    resolved: Option<&ResolvedProfile>,
    json: bool,
) -> Result<()> {
    if let Some(action) = args.action {
        return match action {
            PrAction::Evidence(ev) => run_evidence(&ev.base, json),
            PrAction::Verify(ver) => run_verify(&ver.base, ver.cmd.as_deref(), json),
        };
    }

    let mut gh_args: Vec<OsString> = vec!["pr".into(), "create".into()];
    if let Some(title) = args.title {
        gh_args.push("--title".into());
        gh_args.push(title.into());
    }
    if let Some(body) = args.body {
        gh_args.push("--body".into());
        gh_args.push(body.into());
    }
    if args.draft {
        gh_args.push("--draft".into());
    }

    let code = router::exec_gh_passthrough(&gh_args, resolved)?;
    if code != 0 {
        bail!("gh pr create failed with exit code {}", code);
    }
    Ok(())
}

fn git_diff_name_status(base: &str) -> Result<Vec<String>> {
    let range = format!("{base}...HEAD");
    let out = Command::new("git")
        .args(["diff", "--name-status", &range])
        .output()
        .context("failed to run git diff")?;
    if !out.status.success() {
        // Fallback to HEAD~1..HEAD for single-branch repos without origin/main
        let fallback = Command::new("git")
            .args(["diff", "--name-status", "HEAD~1..HEAD"])
            .output()
            .context("failed to run fallback git diff")?;
        return Ok(String::from_utf8_lossy(&fallback.stdout)
            .lines()
            .map(|s| s.to_string())
            .collect());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect())
}

fn git_diff_patch(base: &str) -> String {
    let range = format!("{base}...HEAD");
    Command::new("git")
        .args(["diff", &range])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

pub fn scan_diff_for_secrets(diff: &str) -> Vec<String> {
    let markers = [
        ("ghp_", "GitHub Personal Access Token prefix (`ghp_`)"),
        ("gho_", "GitHub OAuth Token prefix (`gho_`)"),
        ("AKIA", "AWS Access Key prefix (`AKIA`)"),
        ("-----BEGIN PRIVATE KEY-----", "Private key header"),
    ];
    let mut findings = Vec::new();
    for line in diff.lines() {
        if !line.starts_with('+') || line.starts_with("+++") {
            continue;
        }
        for (needle, label) in markers {
            if line.contains(needle) {
                findings.push(label.to_string());
            }
        }
    }
    findings
}

pub fn render_evidence_table(files: &[String], findings: &[String]) -> String {
    let mut out = String::new();
    out.push_str("## PR Evidence Table\n\n");
    out.push_str("| Gate / Artifact | Status | Details |\n");
    out.push_str("| :--- | :--- | :--- |\n");
    out.push_str(&format!(
        "| Changed Files | INFO | {} file(s) modified |\n",
        files.len()
    ));
    if findings.is_empty() {
        out.push_str("| Secret & Token Scan | PASS | No raw token/key patterns detected |\n");
    } else {
        out.push_str(&format!(
            "| Secret & Token Scan | FAIL | {} |\n",
            findings.join(", ")
        ));
    }
    if !files.is_empty() {
        out.push_str("\n### Changed Paths\n\n");
        for f in files {
            out.push_str(&format!("- `{f}`\n"));
        }
    }
    out
}

fn run_evidence(base: &str, json: bool) -> Result<()> {
    let files = git_diff_name_status(base)?;
    let patch = git_diff_patch(base);
    let findings = scan_diff_for_secrets(&patch);

    if json {
        let summary = EvidenceSummary {
            base: base.to_string(),
            changed_files: files,
            clean: findings.is_empty(),
            secret_findings: findings,
        };
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        println!("{}", render_evidence_table(&files, &findings));
    }
    Ok(())
}

fn run_verify(base: &str, cmd: Option<&str>, json: bool) -> Result<()> {
    let files = git_diff_name_status(base)?;
    let patch = git_diff_patch(base);
    let findings = scan_diff_for_secrets(&patch);
    if !findings.is_empty() {
        bail!(
            "secret scan failed: detected {}",
            findings.join(", ")
        );
    }
    if let Some(command_str) = cmd {
        let status = if cfg!(windows) {
            Command::new("pwsh")
                .args(["-NoProfile", "-Command", command_str])
                .status()
        } else {
            Command::new("sh").args(["-c", command_str]).status()
        }
        .context("failed to execute verification command")?;
        if !status.success() {
            bail!("verification command failed with {}", status);
        }
    }
    if json {
        println!(
            "{}",
            serde_json::json!({
                "verified": true,
                "changed_files": files.len(),
                "secret_findings": 0,
            })
        );
    } else {
        println!(
            "PR verify passed ({} changed file(s), 0 secret findings).",
            files.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_raw_tokens_in_added_diff_lines() {
        let diff = "+const TOKEN = \"ghp_1234567890\";\n-const OLD = \"ghp_ignored\";\n";
        let findings = scan_diff_for_secrets(diff);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].contains("ghp_"));
    }

    #[test]
    fn renders_clean_evidence_table() {
        let files = vec!["M\tsrc/main.rs".to_string()];
        let md = render_evidence_table(&files, &[]);
        assert!(md.contains("| Secret & Token Scan | PASS |"));
        assert!(md.contains("`M\tsrc/main.rs`"));
    }
}
