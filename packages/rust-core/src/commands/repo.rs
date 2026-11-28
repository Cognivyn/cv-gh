use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::config::{Provider, ResolvedProfile};
use crate::router;

#[derive(Args, Debug)]
pub struct RepoArgs {
    #[command(subcommand)]
    pub action: RepoAction,
}

#[derive(Subcommand, Debug)]
pub enum RepoAction {
    /// Fetch paginated repository catalog for an org or user
    Catalog(RepoQueryArgs),
    /// Export repository inventory as Markdown or JSON
    Export(RepoExportArgs),
    /// Passthrough any other `gh repo` subcommand
    #[command(external_subcommand)]
    External(Vec<OsString>),
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Json,
}

#[derive(Args, Debug, Clone)]
pub struct RepoQueryArgs {
    /// GitHub organization or user login (defaults to active profile user)
    #[arg(long)]
    pub org: Option<String>,
    /// Include only private repositories
    #[arg(long)]
    pub private: bool,
    /// Include only public repositories
    #[arg(long)]
    pub public: bool,
    /// Include only forked repositories
    #[arg(long)]
    pub forks: bool,
    /// Include only archived repositories
    #[arg(long)]
    pub archived: bool,
    /// Maximum repositories to fetch per query
    #[arg(long, default_value_t = 200)]
    pub limit: u32,
    /// Output format
    #[arg(long, value_enum, default_value_t = ExportFormat::Markdown)]
    pub format: ExportFormat,
}

#[derive(Args, Debug, Clone)]
pub struct RepoExportArgs {
    #[command(flatten)]
    pub query: RepoQueryArgs,
    /// Optional output file path (prints to stdout if omitted)
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoRecord {
    pub name: String,
    pub name_with_owner: String,
    pub is_private: bool,
    pub is_fork: bool,
    pub is_archived: bool,
    pub pushed_at: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub default_branch_ref: Option<BranchRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BranchRef {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitInfo {
    pub limit: u64,
    pub remaining: u64,
    pub reset: u64,
}

pub async fn execute(
    args: RepoArgs,
    resolved: Option<&ResolvedProfile>,
    global_json: bool,
) -> Result<i32> {
    match args.action {
        RepoAction::Catalog(query) => {
            run_catalog(&query, None, resolved, global_json)?;
            Ok(0)
        }
        RepoAction::Export(export) => {
            run_catalog(&export.query, export.out.as_ref(), resolved, global_json)?;
            Ok(0)
        }
        RepoAction::External(rest) => {
            let mut full: Vec<OsString> = Vec::with_capacity(rest.len() + 1);
            full.push("repo".into());
            full.extend(rest);
            router::exec_gh_passthrough(&full, resolved)
        }
    }
}

fn run_catalog(
    query: &RepoQueryArgs,
    out_path: Option<&PathBuf>,
    resolved: Option<&ResolvedProfile>,
    global_json: bool,
) -> Result<()> {
    let mut gh_args = vec!["repo".to_string(), "list".to_string()];
    if let Some(org) = &query.org {
        gh_args.push(org.clone());
    }
    gh_args.extend([
        "--limit".to_string(),
        query.limit.to_string(),
        "--json".to_string(),
        "name,nameWithOwner,isPrivate,isFork,isArchived,pushedAt,description,defaultBranchRef"
            .to_string(),
    ]);

    let raw = run_gh_capture(&gh_args, resolved)?;
    let repos: Vec<RepoRecord> =
        serde_json::from_str(&raw).context("failed to parse `gh repo list` JSON output")?;
    let filtered = filter_repos(&repos, query);
    let rate = fetch_rate_limit(resolved).ok();

    let use_json = global_json || query.format == ExportFormat::Json;
    let rendered = if use_json {
        serde_json::to_string_pretty(&serde_json::json!({
            "count": filtered.len(),
            "rate_limit": rate,
            "repositories": filtered,
        }))?
    } else {
        render_markdown_table(&filtered, rate.as_ref())
    };

    if let Some(path) = out_path {
        fs::write(path, &rendered)
            .with_context(|| format!("failed to write {}", path.display()))?;
        println!(
            "Exported {} repositories to {}",
            filtered.len(),
            path.display()
        );
    } else {
        println!("{rendered}");
    }

    Ok(())
}

fn run_gh_capture(args: &[String], resolved: Option<&ResolvedProfile>) -> Result<String> {
    let mut cmd = Command::new("gh");
    cmd.args(args);
    if let Some(res) = resolved {
        if res.profile.provider != Provider::Github {
            bail!(
                "profile '{}' uses provider '{}', which is not supported by `cv-gh repo`",
                res.name,
                res.profile.provider
            );
        }
        let token = router::resolve_gh_token(&res.profile.user)?;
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

fn fetch_rate_limit(resolved: Option<&ResolvedProfile>) -> Result<RateLimitInfo> {
    let raw = run_gh_capture(
        &[
            "api".to_string(),
            "rate_limit".to_string(),
            "--jq".to_string(),
            ".rate".to_string(),
        ],
        resolved,
    )?;
    serde_json::from_str(&raw).context("failed to parse rate_limit JSON")
}

pub fn filter_repos(repos: &[RepoRecord], query: &RepoQueryArgs) -> Vec<RepoRecord> {
    repos
        .iter()
        .filter(|r| {
            if query.private && !r.is_private {
                return false;
            }
            if query.public && r.is_private {
                return false;
            }
            if query.forks && !r.is_fork {
                return false;
            }
            if query.archived && !r.is_archived {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

pub fn render_markdown_table(repos: &[RepoRecord], rate: Option<&RateLimitInfo>) -> String {
    let mut out = String::new();
    out.push_str(
        "| Repository | Visibility | Default Branch | Last Pushed | Archived | Description |\n",
    );
    out.push_str("| :--- | :--- | :--- | :--- | :--- | :--- |\n");
    for r in repos {
        let vis = if r.is_private { "Private" } else { "Public" };
        let branch = r
            .default_branch_ref
            .as_ref()
            .map(|b| b.name.as_str())
            .unwrap_or("-");
        let pushed = r
            .pushed_at
            .as_deref()
            .map(|s| s.get(..10).unwrap_or(s))
            .unwrap_or("-");
        let archived = if r.is_archived { "Yes" } else { "No" };
        let desc = r
            .description
            .as_deref()
            .unwrap_or("")
            .replace('|', "\\|")
            .replace('\n', " ");
        out.push_str(&format!(
            "| `{}` | {} | `{}` | {} | {} | {} |\n",
            r.name_with_owner, vis, branch, pushed, archived, desc
        ));
    }
    if let Some(rl) = rate {
        out.push_str(&format!(
            "\n_Total: {} repositories | GitHub API rate limit: {}/{} remaining_\n",
            repos.len(),
            rl.remaining,
            rl.limit
        ));
    } else {
        out.push_str(&format!("\n_Total: {} repositories_\n", repos.len()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_repos() -> Vec<RepoRecord> {
        vec![
            RepoRecord {
                name: "cv-gh".to_string(),
                name_with_owner: "Cognivyn/cv-gh".to_string(),
                is_private: false,
                is_fork: false,
                is_archived: false,
                pushed_at: Some("2026-11-28T08:00:00Z".to_string()),
                description: Some("Agent-native CLI".to_string()),
                default_branch_ref: Some(BranchRef {
                    name: "main".to_string(),
                }),
            },
            RepoRecord {
                name: "legacy".to_string(),
                name_with_owner: "atssj/legacy".to_string(),
                is_private: true,
                is_fork: true,
                is_archived: true,
                pushed_at: Some("2023-01-15T00:00:00Z".to_string()),
                description: None,
                default_branch_ref: None,
            },
        ]
    }

    #[test]
    fn filters_by_visibility_fork_and_archived() {
        let repos = sample_repos();
        let priv_q = RepoQueryArgs {
            org: None,
            private: true,
            public: false,
            forks: false,
            archived: false,
            limit: 100,
            format: ExportFormat::Markdown,
        };
        let filtered = filter_repos(&repos, &priv_q);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "legacy");
    }

    #[test]
    fn renders_markdown_table_with_rate_limit() {
        let repos = sample_repos();
        let rl = RateLimitInfo {
            limit: 5000,
            remaining: 4990,
            reset: 0,
        };
        let md = render_markdown_table(&repos, Some(&rl));
        assert!(md.contains("| `Cognivyn/cv-gh` | Public | `main` | 2026-11-28 | No |"));
        assert!(md.contains("4990/5000 remaining"));
    }
}
