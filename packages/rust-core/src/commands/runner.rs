use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use std::io::{self, Write};

use crate::config::{self, ResolvedProfile};
use crate::router;

pub const DEFAULT_VARIABLE: &str = "CI_RUNNER";

/// Built-in runner presets: name -> `runs-on` label value.
const PRESETS: &[(&str, &str)] = &[
    ("blacksmith", "blacksmith-4vcpu-ubuntu-2604"),
    ("blacksmith-2604", "blacksmith-4vcpu-ubuntu-2604"),
    ("blacksmith-2404", "blacksmith-4vcpu-ubuntu-2404"),
    ("ubuntu-latest", "ubuntu-latest"),
    ("ubuntu-24.04", "ubuntu-24.04"),
    ("ubuntu-22.04", "ubuntu-22.04"),
    ("self-hosted", "self-hosted"),
];

#[derive(Args, Debug)]
pub struct RunnerArgs {
    #[command(subcommand)]
    pub action: RunnerAction,
}

#[derive(Subcommand, Debug)]
pub enum RunnerAction {
    /// Set the runner variable on one repo or across an org
    Switch(SwitchArgs),
    /// List repos and their current runner variable value
    List(TargetArgs),
    /// Show the current runner variable value for the resolved repo(s)
    Status(TargetArgs),
    /// Print built-in runner presets
    Targets,
}

#[derive(Args, Debug, Clone)]
pub struct TargetArgs {
    /// Repository as owner/repo (defaults to the current git remote)
    #[arg(long, conflicts_with = "org")]
    pub repo: Option<String>,
    /// GitHub org/user to target: applies to every repo it owns (bulk mode)
    #[arg(long)]
    pub org: Option<String>,
    /// Name of the Actions variable to read/write
    #[arg(long, default_value = DEFAULT_VARIABLE)]
    pub variable: String,
    /// Maximum repositories to process in --org mode
    #[arg(long, default_value_t = 200)]
    pub limit: u32,
}

#[derive(Args, Debug)]
pub struct SwitchArgs {
    /// Runner preset name or custom `runs-on` label(s)
    pub runner: String,
    #[command(flatten)]
    pub target: TargetArgs,
    /// Print intended changes without applying them
    #[arg(long)]
    pub dry_run: bool,
    /// Skip the bulk-mode confirmation prompt
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchResult {
    pub repo: String,
    pub previous: Option<String>,
    pub value: String,
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoValue {
    pub repo: String,
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct VariableRow {
    name: String,
    value: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoRow {
    name_with_owner: String,
    #[serde(default)]
    is_archived: bool,
}

/// Resolves a preset name (case-insensitive) to its `runs-on` value, or passes custom input through.
pub fn resolve_target(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("runner target must not be empty");
    }
    if let Some((_, value)) = PRESETS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(trimmed))
    {
        return Ok((*value).to_string());
    }
    Ok(trimmed.to_string())
}

pub fn preset_table() -> &'static [(&'static str, &'static str)] {
    PRESETS
}

/// Resolves the list of `owner/repo` targets from --repo, --org, or the git remote.
fn resolve_repos(target: &TargetArgs, resolved: Option<&ResolvedProfile>) -> Result<Vec<String>> {
    if let Some(org) = &target.org {
        let raw = router::capture_gh(
            &[
                "repo".to_string(),
                "list".to_string(),
                org.clone(),
                "--limit".to_string(),
                target.limit.to_string(),
                "--json".to_string(),
                "nameWithOwner,isArchived".to_string(),
            ],
            resolved,
        )?;
        let rows: Vec<RepoRow> =
            serde_json::from_str(&raw).context("failed to parse `gh repo list` output")?;
        let repos: Vec<String> = rows
            .into_iter()
            .filter(|r| !r.is_archived)
            .map(|r| r.name_with_owner)
            .collect();
        if repos.is_empty() {
            bail!("no active repositories found for '{org}'");
        }
        return Ok(repos);
    }

    if let Some(repo) = &target.repo {
        if !repo.contains('/') {
            bail!("--repo must be in owner/repo form, got '{repo}'");
        }
        return Ok(vec![repo.clone()]);
    }

    if let Some((owner, name)) = config::detect_origin_repo() {
        return Ok(vec![format!("{owner}/{name}")]);
    }

    bail!(
        "no --repo given and could not detect owner/repo from git remote 'origin'; \
         pass --repo owner/repo or --org OWNER"
    )
}

fn list_variables(repo: &str, resolved: Option<&ResolvedProfile>) -> Result<Vec<VariableRow>> {
    let raw = router::capture_gh(
        &[
            "variable".to_string(),
            "list".to_string(),
            "--repo".to_string(),
            repo.to_string(),
            "--json".to_string(),
            "name,value".to_string(),
        ],
        resolved,
    )?;
    serde_json::from_str(&raw).context("failed to parse `gh variable list` output")
}

fn current_value(
    repo: &str,
    variable: &str,
    resolved: Option<&ResolvedProfile>,
) -> Result<Option<String>> {
    Ok(list_variables(repo, resolved)?
        .into_iter()
        .find(|v| v.name == variable)
        .map(|v| v.value))
}

fn set_value(
    repo: &str,
    variable: &str,
    value: &str,
    resolved: Option<&ResolvedProfile>,
) -> Result<()> {
    router::capture_gh(
        &[
            "variable".to_string(),
            "set".to_string(),
            variable.to_string(),
            "--repo".to_string(),
            repo.to_string(),
            "--body".to_string(),
            value.to_string(),
        ],
        resolved,
    )?;
    Ok(())
}

fn collect_values(
    target: &TargetArgs,
    resolved: Option<&ResolvedProfile>,
) -> Result<Vec<RepoValue>> {
    let repos = resolve_repos(target, resolved)?;
    let mut out = Vec::with_capacity(repos.len());
    for repo in repos {
        match current_value(&repo, &target.variable, resolved) {
            Ok(value) => out.push(RepoValue {
                repo,
                value,
                error: None,
            }),
            Err(err) => out.push(RepoValue {
                repo,
                value: None,
                error: Some(format!("{err:#}")),
            }),
        }
    }
    Ok(out)
}

fn run_status(target: &TargetArgs, resolved: Option<&ResolvedProfile>, json: bool) -> Result<()> {
    let values = collect_values(target, resolved)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "variable": target.variable,
                "repos": values,
            }))?
        );
        return Ok(());
    }
    for entry in &values {
        match (&entry.value, &entry.error) {
            (Some(v), _) => println!("{}: {}={}", entry.repo, target.variable, v),
            (None, Some(e)) => println!("{}: {}=<error: {}>", entry.repo, target.variable, e),
            (None, None) => println!("{}: {}=<unset>", entry.repo, target.variable),
        }
    }
    Ok(())
}

fn run_list(target: &TargetArgs, resolved: Option<&ResolvedProfile>, json: bool) -> Result<()> {
    let values = collect_values(target, resolved)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "variable": target.variable,
                "repos": values,
            }))?
        );
        return Ok(());
    }
    println!("{:<40} {}", "REPOSITORY", target.variable);
    println!("{:-<40} {:-<30}", "", "");
    for entry in &values {
        let cell = match (&entry.value, &entry.error) {
            (Some(v), _) => v.clone(),
            (None, Some(e)) => format!("<error: {e}>"),
            (None, None) => "<unset>".to_string(),
        };
        println!("{:<40} {}", entry.repo, cell);
    }
    Ok(())
}

fn confirm_bulk(count: usize, variable: &str, value: &str) -> Result<bool> {
    eprint!("Set {variable}={value} on {count} repositories? [y/N] ");
    io::stderr().flush().ok();
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .context("failed to read confirmation")?;
    Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
}

fn run_switch(args: &SwitchArgs, resolved: Option<&ResolvedProfile>, json: bool) -> Result<i32> {
    let value = resolve_target(&args.runner)?;
    let repos = resolve_repos(&args.target, resolved)?;
    let bulk = args.target.org.is_some() || repos.len() > 1;

    if bulk
        && !args.dry_run
        && !args.yes
        && !confirm_bulk(repos.len(), &args.target.variable, &value)?
    {
        if !json {
            println!("Aborted; no changes made.");
        }
        return Ok(0);
    }

    let mut results = Vec::with_capacity(repos.len());
    for repo in &repos {
        let previous = match current_value(repo, &args.target.variable, resolved) {
            Ok(v) => v,
            Err(err) => {
                results.push(SwitchResult {
                    repo: repo.clone(),
                    previous: None,
                    value: value.clone(),
                    changed: false,
                    error: Some(format!("{err:#}")),
                });
                continue;
            }
        };
        let changed = previous.as_deref() != Some(value.as_str());
        let mut error = None;
        if changed && !args.dry_run {
            if let Err(err) = set_value(repo, &args.target.variable, &value, resolved) {
                error = Some(format!("{err:#}"));
            }
        }
        results.push(SwitchResult {
            repo: repo.clone(),
            previous,
            value: value.clone(),
            changed,
            error,
        });
    }

    let failures = results.iter().filter(|r| r.error.is_some()).count();

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "variable": args.target.variable,
                "value": value,
                "dryRun": args.dry_run,
                "results": results,
            }))?
        );
    } else {
        for r in &results {
            match &r.error {
                Some(e) => println!("FAIL {}: {}", r.repo, e),
                None if !r.changed => println!(
                    "ok   {}: {} already = {}",
                    r.repo, args.target.variable, r.value
                ),
                None if args.dry_run => {
                    println!(
                        "DRY  {}: {} {} -> {}",
                        r.repo,
                        args.target.variable,
                        r.previous.as_deref().unwrap_or("<unset>"),
                        r.value
                    )
                }
                None => {
                    println!(
                        "ok   {}: {} {} -> {}",
                        r.repo,
                        args.target.variable,
                        r.previous.as_deref().unwrap_or("<unset>"),
                        r.value
                    )
                }
            }
        }
        let verb = if args.dry_run {
            "would change"
        } else {
            "changed"
        };
        println!(
            "{verb} {} of {} repo(s){}",
            results
                .iter()
                .filter(|r| r.changed && r.error.is_none())
                .count(),
            results.len(),
            if failures > 0 {
                format!(", {failures} failed")
            } else {
                String::new()
            }
        );
    }

    Ok(if failures > 0 { 1 } else { 0 })
}

fn run_targets(json: bool) -> Result<()> {
    if json {
        let presets: Vec<serde_json::Value> = preset_table()
            .iter()
            .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "presets": presets }))?
        );
        return Ok(());
    }
    println!("{:<18} RUNS-ON", "PRESET");
    println!("{:-<18} {:-<45}", "", "");
    for (name, value) in preset_table() {
        println!("{name:<18} {value}");
    }
    println!("\nAny other value is accepted verbatim as custom `runs-on` labels.");
    Ok(())
}

pub async fn execute(
    args: RunnerArgs,
    resolved: Option<&ResolvedProfile>,
    json: bool,
) -> Result<i32> {
    match args.action {
        RunnerAction::Switch(s) => run_switch(&s, resolved, json),
        RunnerAction::List(t) => {
            run_list(&t, resolved, json)?;
            Ok(0)
        }
        RunnerAction::Status(t) => {
            run_status(&t, resolved, json)?;
            Ok(0)
        }
        RunnerAction::Targets => {
            run_targets(json)?;
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_presets_case_insensitively() {
        assert_eq!(
            resolve_target("BLACKSMITH-2604").unwrap(),
            "blacksmith-4vcpu-ubuntu-2604"
        );
        assert_eq!(resolve_target("self-hosted").unwrap(), "self-hosted");
        assert_eq!(resolve_target("ubuntu-latest").unwrap(), "ubuntu-latest");
    }

    #[test]
    fn passes_custom_targets_through() {
        assert_eq!(
            resolve_target("[self-hosted, linux, x64]").unwrap(),
            "[self-hosted, linux, x64]"
        );
        assert_eq!(
            resolve_target("blacksmith-8vcpu-ubuntu-2404").unwrap(),
            "blacksmith-8vcpu-ubuntu-2404"
        );
    }

    #[test]
    fn rejects_empty_target() {
        assert!(resolve_target("").is_err());
        assert!(resolve_target("   ").is_err());
    }

    #[test]
    fn serializes_switch_result() {
        let r = SwitchResult {
            repo: "Cognivyn/cv-gh".to_string(),
            previous: Some("ubuntu-latest".to_string()),
            value: "self-hosted".to_string(),
            changed: true,
            error: None,
        };
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["repo"], "Cognivyn/cv-gh");
        assert_eq!(json["previous"], "ubuntu-latest");
        assert_eq!(json["value"], "self-hosted");
        assert_eq!(json["changed"], true);
        assert!(json.get("error").is_none());
    }
}
