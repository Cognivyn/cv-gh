use anyhow::Result;
use clap::{Args, Subcommand};
use std::ffi::OsString;

use crate::commands;
use crate::config::ResolvedProfile;
use crate::router;

#[derive(Args, Debug)]
pub struct GitArgs {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
    pub args: Vec<OsString>,
}

#[derive(Args, Debug)]
pub struct CredentialHelperArgs {
    /// Git credential operation: get, store, or erase
    pub operation: String,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    Init(commands::init::InitArgs),
    Pr(commands::pr::PrArgs),
    Release(commands::release::ReleaseArgs),
    Profile(commands::profile::ProfileArgs),
    Repo(commands::repo::RepoArgs),
    Runner(commands::runner::RunnerArgs),
    Worktree(commands::worktree::WorktreeArgs),
    /// Run `git` with per-profile SSH/HTTPS routing
    Git(GitArgs),
    /// Git credential helper for seamless multi-account HTTPS auth
    #[command(name = "credential-helper")]
    CredentialHelper(CredentialHelperArgs),
    Doctor,
    Status,
    /// Passthrough any `gh` subcommand with stateless profile token injection
    #[command(external_subcommand)]
    External(Vec<OsString>),
}

pub async fn run(command: Commands, resolved: Option<&ResolvedProfile>, json: bool) -> Result<i32> {
    match command {
        Commands::Init(args) => {
            commands::init::execute(args).await?;
            Ok(0)
        }
        Commands::Pr(args) => {
            commands::pr::execute(args, resolved, json).await?;
            Ok(0)
        }
        Commands::Release(args) => {
            commands::release::execute(args, resolved).await?;
            Ok(0)
        }
        Commands::Profile(args) => {
            commands::profile::execute(args, resolved, json).await?;
            Ok(0)
        }
        Commands::Repo(args) => commands::repo::execute(args, resolved, json).await,
        Commands::Runner(args) => commands::runner::execute(args, resolved, json).await,
        Commands::Worktree(args) => {
            commands::worktree::execute(args, json).await?;
            Ok(0)
        }
        Commands::Git(args) => router::exec_git_passthrough(&args.args, resolved),
        Commands::CredentialHelper(args) => {
            router::exec_credential_helper(&args.operation, resolved)?;
            Ok(0)
        }
        Commands::Doctor => {
            commands::doctor::execute(resolved, json).await?;
            Ok(0)
        }
        Commands::Status => {
            commands::status::execute(json).await?;
            Ok(0)
        }
        Commands::External(args) => router::exec_gh_passthrough(&args, resolved),
    }
}
