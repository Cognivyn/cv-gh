use anyhow::{bail, Result};
use clap::Args;
use std::ffi::OsString;

use crate::config::ResolvedProfile;
use crate::router;

#[derive(Args, Debug)]
pub struct PrArgs {
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub body: Option<String>,
    #[arg(long)]
    pub draft: bool,
}

pub async fn execute(args: PrArgs, resolved: Option<&ResolvedProfile>) -> Result<()> {
    let mut gh_args: Vec<OsString> = vec!["pr".into(), "create".into()];
    if let Some(title) = args.title {
        gh_args.push("--title".into());
        gh_args.push(title.into());
    }
    if let Some(body) = args.body {
        gh_args.push("--body".into());
        gh_args.push(body.into());
    }
    if args.draft {
        gh_args.push("--draft".into());
    }

    let code = router::exec_gh_passthrough(&gh_args, resolved)?;
    if code != 0 {
        bail!("gh pr create failed with exit code {}", code);
    }
    Ok(())
}
