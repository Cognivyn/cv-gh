use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use std::fs;

use crate::config::{load_profiles_config, profiles_config_path, ResolvedProfile};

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

pub async fn execute(args: ProfileArgs, resolved: Option<&ResolvedProfile>) -> Result<()> {
    match args.action {
        ProfileAction::List => {
            let path = profiles_config_path()?;
            let cfg = load_profiles_config()?;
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
        ProfileAction::Which => match resolved {
            Some(res) => {
                println!(
                    "profile={} provider={} user={} (via {})",
                    res.name, res.profile.provider, res.profile.user, res.source
                );
            }
            None => {
                println!("No cv-gh profile resolved; `gh` default active account will be used.");
            }
        },
        ProfileAction::Init => {
            let path = profiles_config_path()?;
            if path.exists() {
                println!("{} already exists", path.display());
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
            println!("Created {}", path.display());
        }
    }
    Ok(())
}
