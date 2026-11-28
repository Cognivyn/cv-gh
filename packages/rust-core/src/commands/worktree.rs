use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Args, Debug)]
pub struct WorktreeArgs {
    #[command(subcommand)]
    pub action: WorktreeAction,
}

#[derive(Subcommand, Debug)]
pub enum WorktreeAction {
    /// Spawn an isolated git worktree for an agent task
    Spawn(SpawnArgs),
    /// List active git worktrees and their dirty/clean status
    List,
    /// Verify tests in a task worktree, then merge it into the current branch
    Merge(MergeArgs),
    /// Remove a task worktree and prune stale git worktree metadata
    Prune(PruneArgs),
}

#[derive(Args, Debug)]
pub struct SpawnArgs {
    /// Branch name to create or check out in the worktree
    #[arg(long)]
    pub branch: String,
    /// Task identifier used to name the worktree directory
    #[arg(long)]
    pub task: String,
    /// Optional base ref (defaults to HEAD)
    #[arg(long)]
    pub base: Option<String>,
}

#[derive(Args, Debug)]
pub struct MergeArgs {
    /// Task identifier of the worktree to merge
    #[arg(long)]
    pub task: String,
    /// Optional shell command to run inside the worktree before merging
    #[arg(long)]
    pub test: Option<String>,
}

#[derive(Args, Debug)]
pub struct PruneArgs {
    /// Optional task identifier to remove before pruning
    #[arg(long)]
    pub task: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WorktreeEntry {
    pub path: String,
    pub head: String,
    pub branch: Option<String>,
    pub dirty: bool,
}

pub async fn execute(args: WorktreeArgs, json: bool) -> Result<()> {
    match args.action {
        WorktreeAction::Spawn(s) => {
            let wt_dir = worktree_dir_for_task(&s.task)?;
            if let Some(parent) = wt_dir.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut cmd_args = vec![
                "worktree".to_string(),
                "add".to_string(),
                "-b".to_string(),
                s.branch.clone(),
                wt_dir.display().to_string(),
            ];
            if let Some(base) = s.base {
                cmd_args.push(base);
            }
            run_git(&cmd_args, None)?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "task": s.task,
                        "branch": s.branch,
                        "path": wt_dir.display().to_string(),
                    })
                );
            } else {
                println!(
                    "Spawned worktree for task '{}' on branch '{}' at {}",
                    s.task,
                    s.branch,
                    wt_dir.display()
                );
            }
        }
        WorktreeAction::List => {
            let out = run_git_capture(&["worktree", "list", "--porcelain"], None)?;
            let mut entries = parse_worktree_porcelain(&out);
            for entry in &mut entries {
                let status =
                    run_git_capture(&["status", "--porcelain"], Some(Path::new(&entry.path)))
                        .unwrap_or_default();
                entry.dirty = !status.trim().is_empty();
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else if entries.is_empty() {
                println!("No worktrees found.");
            } else {
                for e in &entries {
                    let br = e.branch.as_deref().unwrap_or("detached");
                    let state = if e.dirty { "dirty" } else { "clean" };
                    println!("- {} [{}] ({}) -> {}", br, state, e.head, e.path);
                }
            }
        }
        WorktreeAction::Merge(m) => {
            let wt_dir = worktree_dir_for_task(&m.task)?;
            if !wt_dir.exists() {
                bail!(
                    "worktree for task '{}' not found at {}",
                    m.task,
                    wt_dir.display()
                );
            }
            if let Some(test_cmd) = &m.test {
                let status = if cfg!(windows) {
                    Command::new("pwsh")
                        .args(["-NoProfile", "-Command", test_cmd])
                        .current_dir(&wt_dir)
                        .status()
                } else {
                    Command::new("sh")
                        .args(["-c", test_cmd])
                        .current_dir(&wt_dir)
                        .status()
                }
                .context("failed to run verification command in worktree")?;
                if !status.success() {
                    bail!("verification command failed in worktree '{}'", m.task);
                }
            }
            let branch = run_git_capture(&["rev-parse", "--abbrev-ref", "HEAD"], Some(&wt_dir))?
                .trim()
                .to_string();
            run_git(
                &[
                    "merge".to_string(),
                    "--no-ff".to_string(),
                    branch.clone(),
                    "-m".to_string(),
                    format!("merge: integrate task {} ({})", m.task, branch),
                ],
                None,
            )?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "merged": true, "task": m.task, "branch": branch })
                );
            } else {
                println!("Merged task '{}' ({}) into current branch.", m.task, branch);
            }
        }
        WorktreeAction::Prune(p) => {
            if let Some(task) = &p.task {
                let wt_dir = worktree_dir_for_task(task)?;
                if wt_dir.exists() {
                    run_git(
                        &[
                            "worktree".to_string(),
                            "remove".to_string(),
                            wt_dir.display().to_string(),
                        ],
                        None,
                    )?;
                }
            }
            run_git(&["worktree".to_string(), "prune".to_string()], None)?;
            if json {
                println!("{}", serde_json::json!({ "pruned": true, "task": p.task }));
            } else {
                println!("Pruned worktrees.");
            }
        }
    }
    Ok(())
}

fn worktree_dir_for_task(task: &str) -> Result<PathBuf> {
    let top = run_git_capture(&["rev-parse", "--show-toplevel"], None)?;
    let repo_root = PathBuf::from(top.trim());
    let parent = repo_root
        .parent()
        .context("cannot determine parent directory of repository")?;
    let safe_task: String = task
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    Ok(parent.join(".cv-gh-worktrees").join(safe_task))
}

fn run_git(args: &[String], cwd: Option<&Path>) -> Result<()> {
    let mut cmd = Command::new("git");
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let status = cmd.status().context("failed to execute git")?;
    if !status.success() {
        bail!("git {} failed with {}", args.join(" "), status);
    }
    Ok(())
}

fn run_git_capture(args: &[&str], cwd: Option<&Path>) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let output = cmd.output().context("failed to execute git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn parse_worktree_porcelain(raw: &str) -> Vec<WorktreeEntry> {
    let mut entries = Vec::new();
    let mut path: Option<String> = None;
    let mut head = String::new();
    let mut branch: Option<String> = None;

    for line in raw.lines() {
        if line.is_empty() {
            if let Some(p) = path.take() {
                entries.push(WorktreeEntry {
                    path: p,
                    head: std::mem::take(&mut head),
                    branch: branch.take(),
                    dirty: false,
                });
            }
            continue;
        }
        if let Some(val) = line.strip_prefix("worktree ") {
            path = Some(val.to_string());
        } else if let Some(val) = line.strip_prefix("HEAD ") {
            head = val.chars().take(8).collect();
        } else if let Some(val) = line.strip_prefix("branch ") {
            branch = Some(val.strip_prefix("refs/heads/").unwrap_or(val).to_string());
        }
    }
    if let Some(p) = path {
        entries.push(WorktreeEntry {
            path: p,
            head,
            branch,
            dirty: false,
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_worktree_porcelain() {
        let sample = "worktree /repo/main\nHEAD 1234567890abcdef\nbranch refs/heads/main\n\nworktree /repo/.cv-gh-worktrees/t1\nHEAD abcdef1234567890\nbranch refs/heads/feat/t1\n";
        let parsed = parse_worktree_porcelain(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].branch.as_deref(), Some("main"));
        assert_eq!(parsed[0].head, "12345678");
        assert_eq!(parsed[1].branch.as_deref(), Some("feat/t1"));
    }
}
