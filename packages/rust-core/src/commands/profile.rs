use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use std::fs;

use crate::config::{load_profiles_config, profiles_config_path, Provider, ResolvedProfile};

#[derive(Args, Debug)]
pub struct ProfileArgs {
    #[command(subcommand)]
    pub action: ProfileAction,
}

#[derive(Subcommand, Debug)]
pub enum ProfileAction {
    /// List configured profiles in ~/.config/cv-gh/profiles.toml
    List,
    /// Show which profile resolves in the current directory
    Which,
    /// Create a starter ~/.config/cv-gh/profiles.toml if none exists
    Init,
}

#[derive(Serialize)]
struct ProfileListItem<'a> {
    name: &'a str,
    provider: Provider,
    user: &'a str,
    match_owners: &'a [String],
    default: bool,
}

#[derive(Serialize)]
struct ProfileWhichOutput<'a> {
    resolved: bool,
    profile: Option<&'a str>,
    provider: Option<Provider>,
    user: Option<&'a str>,
    source: Option<String>,
}

pub async fn execute(
    args: ProfileArgs,
    resolved: Option<&ResolvedProfile>,
    json: bool,
) -> Result<()> {
    match args.action {
        ProfileAction::List => {
            let path = profiles_config_path()?;
            let cfg = load_profiles_config()?;
            if json {
                let items: Vec<ProfileListItem<'_>> = cfg
                    .profiles
                    .iter()
                    .map(|(name, prof)| ProfileListItem {
                        name: name.as_str(),
                        provider: prof.provider,
                        user: prof.user.as_str(),
                        match_owners: &prof.match_owners,
                        default: cfg.default.as_deref() == Some(name.as_str()),
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if cfg.profiles.is_empty() {
                println!(
                    "No profiles configured ({}). Run `cv-gh profile init` to create a starter file.",
                    path.display()
                );
                return Ok(());
            }
            for (name, prof) in &cfg.profiles {
                let is_default = cfg.default.as_deref() == Some(name.as_str());
                let marker = if is_default { " (default)" } else { "" };
                println!(
                    "- {}{}: provider={}, user={}, match_owners={:?}",
                    name, marker, prof.provider, prof.user, prof.match_owners
                );
            }
        }
        ProfileAction::Which => {
            if json {
                let payload = match resolved {
                    Some(res) => ProfileWhichOutput {
                        resolved: true,
                        profile: Some(res.name.as_str()),
                        provider: Some(res.profile.provider),
                        user: Some(res.profile.user.as_str()),
                        source: Some(res.source.to_string()),
                    },
                    None => ProfileWhichOutput {
                        resolved: false,
                        profile: None,
                        provider: None,
                        user: None,
                        source: None,
                    },
                };
                println!("{}", serde_json::to_string_pretty(&payload)?);
                return Ok(());
            }
            match resolved {
                Some(res) => {
                    println!(
                        "profile={} provider={} user={} (via {})",
                        res.name, res.profile.provider, res.profile.user, res.source
                    );
                }
                None => {
                    println!(
                        "No cv-gh profile resolved; `gh` default active account will be used."
                    );
                }
            }
        }
        ProfileAction::Init => {
            let path = profiles_config_path()?;
            if path.exists() {
                if json {
                    println!(
                        "{}",
                        serde_json::json!({ "created": false, "path": path.display().to_string() })
                    );
                } else {
                    println!("{} already exists", path.display());
                }
                return Ok(());
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            let template = r#"# cv-gh multi-account provider profiles
default = "personal"

[profiles.personal]
provider = "github"
user = "your-gh-username"
match_owners = ["your-gh-username"]
# ssh_key = "~/.ssh/id_ed25519"
"#;
            fs::write(&path, template)
                .with_context(|| format!("failed to write {}", path.display()))?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "created": true, "path": path.display().to_string() })
                );
            } else {
                println!("Created {}", path.display());
            }
        }
    }
    Ok(())
}
