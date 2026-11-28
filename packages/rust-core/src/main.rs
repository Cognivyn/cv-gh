use clap::Parser;
use std::process::ExitCode;

mod cli;
mod commands;
mod config;
mod router;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Account/provider profile from ~/.config/cv-gh/profiles.toml
    #[arg(long = "as", global = true, value_name = "PROFILE")]
    profile: Option<String>,

    /// Emit machine-readable JSON output for native cv-gh commands
    #[arg(long = "json", global = true)]
    json: bool,

    #[command(subcommand)]
    command: cli::Commands,
}

#[tokio::main]
async fn main() -> ExitCode {
    let parsed = Cli::parse();
    let env_profile = std::env::var("CV_GH_PROFILE").ok();
    let explicit = parsed.profile.as_deref().or(env_profile.as_deref());

    let resolved = match config::resolve_profile(explicit) {
        Ok(r) => r,
        Err(err) => {
            if parsed.json {
                eprintln!("{}", serde_json::json!({ "error": format!("{err:#}") }));
            } else {
                eprintln!("cv-gh: {err:#}");
            }
            return ExitCode::from(1);
        }
    };

    match cli::run(parsed.command, resolved.as_ref(), parsed.json).await {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(err) => {
            if parsed.json {
                eprintln!("{}", serde_json::json!({ "error": format!("{err:#}") }));
            } else {
                eprintln!("cv-gh: {err:#}");
            }
            ExitCode::from(1)
        }
    }
}
