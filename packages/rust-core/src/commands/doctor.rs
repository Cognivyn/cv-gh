use anyhow::Result;

use crate::config::{load_profiles_config, profiles_config_path, ResolvedProfile};

pub async fn execute(resolved: Option<&ResolvedProfile>) -> Result<()> {
    println!("cv-gh doctor");
    println!("- Rust CLI: available");
    println!("- Git: {}", command_available("git"));
    println!("- GitHub CLI (gh): {}", command_available("gh"));
    println!(
        "- GitHub token env: {}",
        if std::env::var_os("GITHUB_TOKEN").is_some() || std::env::var_os("GH_TOKEN").is_some() {
            "configured"
        } else {
            "not configured"
        }
    );

    if let Ok(path) = profiles_config_path() {
        let count = load_profiles_config()
            .map(|c| c.profiles.len())
            .unwrap_or(0);
        println!("- Profiles ({}): {} configured", path.display(), count);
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
