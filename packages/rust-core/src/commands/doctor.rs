use anyhow::Result;
use serde::Serialize;

use crate::config::{load_profiles_config, profiles_config_path, Provider, ResolvedProfile};

#[derive(Serialize)]
struct DoctorOutput {
    rust_cli: &'static str,
    git: &'static str,
    gh: &'static str,
    token_env_configured: bool,
    profiles_path: Option<String>,
    profiles_count: usize,
    active_profile: Option<ActiveProfileSummary>,
}

#[derive(Serialize)]
struct ActiveProfileSummary {
    name: String,
    provider: Provider,
    user: String,
    source: String,
}

pub async fn execute(resolved: Option<&ResolvedProfile>, json: bool) -> Result<()> {
    let git_status = command_available("git");
    let gh_status = command_available("gh");
    let token_env =
        std::env::var_os("GITHUB_TOKEN").is_some() || std::env::var_os("GH_TOKEN").is_some();
    let profiles_path = profiles_config_path().ok();
    let profiles_count = load_profiles_config()
        .map(|c| c.profiles.len())
        .unwrap_or(0);

    if json {
        let payload = DoctorOutput {
            rust_cli: "available",
            git: git_status,
            gh: gh_status,
            token_env_configured: token_env,
            profiles_path: profiles_path.map(|p| p.display().to_string()),
            profiles_count,
            active_profile: resolved.map(|res| ActiveProfileSummary {
                name: res.name.clone(),
                provider: res.profile.provider,
                user: res.profile.user.clone(),
                source: res.source.to_string(),
            }),
        };
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!("cv-gh doctor");
    println!("- Rust CLI: available");
    println!("- Git: {}", git_status);
    println!("- GitHub CLI (gh): {}", gh_status);
    println!(
        "- GitHub token env: {}",
        if token_env {
            "configured"
        } else {
            "not configured"
        }
    );

    if let Some(path) = profiles_path {
        println!(
            "- Profiles ({}): {} configured",
            path.display(),
            profiles_count
        );
    }

    match resolved {
        Some(res) => println!(
            "- Active profile: {} ({}:{}, via {})",
            res.name, res.profile.provider, res.profile.user, res.source
        ),
        None => println!("- Active profile: none (using global gh default)"),
    }

    Ok(())
}

fn command_available(command: &str) -> &'static str {
    if std::process::Command::new(command)
        .arg("--version")
        .output()
        .is_ok()
    {
        "available"
    } else {
        "not available"
    }
}
