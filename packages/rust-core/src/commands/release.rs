use anyhow::{bail, Result};
use clap::Args;
use std::ffi::OsString;

use crate::config::ResolvedProfile;
use crate::router;

#[derive(Args, Debug)]
pub struct ReleaseArgs {
    pub tag: String,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub notes: Option<String>,
}

pub async fn execute(args: ReleaseArgs, resolved: Option<&ResolvedProfile>) -> Result<()> {
    let mut gh_args: Vec<OsString> = vec!["release".into(), "create".into(), args.tag.into()];
    if let Some(title) = args.title {
        gh_args.push("--title".into());
        gh_args.push(title.into());
    }
    if let Some(notes) = args.notes {
        gh_args.push("--notes".into());
        gh_args.push(notes.into());
    }

    let code = router::exec_gh_passthrough(&gh_args, resolved)?;
    if code != 0 {
        bail!("gh release create failed with exit code {}", code);
    }
    Ok(())
}
