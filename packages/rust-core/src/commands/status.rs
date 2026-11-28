use anyhow::{Context, Result};
use std::process::Command;

pub async fn execute(json: bool) -> Result<()> {
    let args = if json {
        vec!["status", "--porcelain=v2", "--branch"]
    } else {
        vec!["status", "--short", "--branch"]
    };
    let output = Command::new("git")
        .args(&args)
        .output()
        .context("failed to execute git; install Git and run this command inside a repository")?;
    if !output.status.success() {
        anyhow::bail!(
            "git status failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    if json {
        let lines: Vec<&str> = stdout.lines().collect();
        println!("{}", serde_json::json!({ "status": lines }));
    } else {
        print!("{}", stdout);
    }
    Ok(())
}
