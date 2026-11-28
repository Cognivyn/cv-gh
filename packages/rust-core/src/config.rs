use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Supported Git hosting providers.
/// Only `Github` is executed via `gh` in v1; `Gitlab` and `Gitea` reserve schema compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Github,
    Gitlab,
    Gitea,
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Github => write!(f, "github"),
            Self::Gitlab => write!(f, "gitlab"),
            Self::Gitea => write!(f, "gitea"),
        }
    }
}

/// A single named account/provider profile in `~/.config/cv-gh/profiles.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub provider: Provider,
    /// Account username passed to `gh auth token -u <user>`.
    pub user: String,
    /// Repository owners/orgs that automatically route to this profile.
    #[serde(default)]
    pub match_owners: Vec<String>,
    /// Optional SSH private key path used by `cv-gh git` via `GIT_SSH_COMMAND`.
    #[serde(default)]
    pub ssh_key: Option<String>,
}

/// Global profile registry stored at `~/.config/cv-gh/profiles.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfilesConfig {
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

/// Per-repository configuration stored in `.cv-gh.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RepoConfig {
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub provider: Option<Provider>,
}

/// Indicates which rule selected the active profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionSource {
    Flag,
    RepoConfig,
    GitRemote,
    Default,
}

impl fmt::Display for ResolutionSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flag => write!(f, "--as flag"),
            Self::RepoConfig => write!(f, ".cv-gh.toml"),
            Self::GitRemote => write!(f, "git remote"),
            Self::Default => write!(f, "default profile"),
        }
    }
}

/// Resolved profile along with its name and resolution source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedProfile {
    pub name: String,
    pub profile: Profile,
    pub source: ResolutionSource,
}

/// Returns the global profiles file path (`~/.config/cv-gh/profiles.toml`).
pub fn profiles_config_path() -> Result<PathBuf> {
    let base = dirs::config_dir().context("could not determine user config directory")?;
    Ok(base.join("cv-gh").join("profiles.toml"))
}

/// Loads `~/.config/cv-gh/profiles.toml` if present, returning an empty config if missing.
pub fn load_profiles_config() -> Result<ProfilesConfig> {
    let path = profiles_config_path()?;
    if !path.exists() {
        return Ok(ProfilesConfig::default());
    }
    let raw =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    toml::from_str(&raw).with_context(|| format!("failed to parse {}", path.display()))
}

/// Walks up from `start_dir` to find `.cv-gh.toml` and parses it if present.
pub fn load_repo_config(start_dir: &Path) -> Result<Option<RepoConfig>> {
    let mut current = Some(start_dir);
    while let Some(dir) = current {
        let candidate = dir.join(".cv-gh.toml");
        if candidate.is_file() {
            let raw = fs::read_to_string(&candidate)
                .with_context(|| format!("failed to read {}", candidate.display()))?;
            let cfg: RepoConfig = toml::from_str(&raw)
                .with_context(|| format!("failed to parse {}", candidate.display()))?;
            return Ok(Some(cfg));
        }
        current = dir.parent();
    }
    Ok(None)
}

/// Extracts the repository owner/org from an SSH or HTTPS Git remote URL.
pub fn parse_remote_owner(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Handle `ssh://git@host/owner/repo.git` or `https://host/owner/repo.git`
    if let Some(after_scheme) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("ssh://"))
    {
        let mut parts = after_scheme.split('/');
        let _host = parts.next()?;
        let owner = parts.next()?.trim();
        return if owner.is_empty() {
            None
        } else {
            Some(owner.to_string())
        };
    }

    // Handle SCP-like SSH syntax: `git@github.com:owner/repo.git`
    if let Some((_, path)) = trimmed.split_once(':') {
        let owner = path.split('/').next()?.trim();
        return if owner.is_empty() {
            None
        } else {
            Some(owner.to_string())
        };
    }

    None
}

/// Extracts the `(owner, repo)` pair from an SSH or HTTPS Git remote URL.
pub fn parse_remote_repo(url: &str) -> Option<(String, String)> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }

    let path = if let Some(after_scheme) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("ssh://"))
    {
        let mut parts = after_scheme.split('/');
        let _host = parts.next()?;
        format!("{}/{}", parts.next()?, parts.next()?)
    } else if let Some((_, path)) = trimmed.split_once(':') {
        path.to_string()
    } else {
        return None;
    };

    let mut segments = path.split('/');
    let owner = segments.next()?.trim();
    let repo = segments
        .next()?
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .trim_end_matches('/');
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

/// Reads `git remote get-url origin` in the current directory, returning `None` outside a repo.
pub fn detect_origin_owner() -> Option<String> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&output.stdout);
    parse_remote_owner(&url)
}

/// Reads `git remote get-url origin` and returns `(owner, repo)`, or `None` outside a repo.
pub fn detect_origin_repo() -> Option<(String, String)> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&output.stdout);
    parse_remote_repo(&url)
}

/// Pure profile resolution used by both runtime execution and unit tests.
pub fn resolve_profile_from_inputs(
    configs: &ProfilesConfig,
    explicit: Option<&str>,
    repo_cfg: Option<&RepoConfig>,
    remote_owner: Option<&str>,
) -> Result<Option<ResolvedProfile>> {
    if let Some(name) = explicit {
        let profile = configs
            .profiles
            .get(name)
            .cloned()
            .with_context(|| format!("profile '{name}' not found in profiles.toml"))?;
        return Ok(Some(ResolvedProfile {
            name: name.to_string(),
            profile,
            source: ResolutionSource::Flag,
        }));
    }

    if let Some(name) = repo_cfg.and_then(|c| c.profile.as_deref()) {
        let profile = configs.profiles.get(name).cloned().with_context(|| {
            format!("profile '{name}' referenced by .cv-gh.toml not found in profiles.toml")
        })?;
        return Ok(Some(ResolvedProfile {
            name: name.to_string(),
            profile,
            source: ResolutionSource::RepoConfig,
        }));
    }

    if let Some(owner) = remote_owner {
        for (name, profile) in &configs.profiles {
            if profile
                .match_owners
                .iter()
                .any(|m| m.eq_ignore_ascii_case(owner))
            {
                return Ok(Some(ResolvedProfile {
                    name: name.clone(),
                    profile: profile.clone(),
                    source: ResolutionSource::GitRemote,
                }));
            }
        }
    }

    if let Some(name) = configs.default.as_deref() {
        let profile = configs
            .profiles
            .get(name)
            .cloned()
            .with_context(|| format!("default profile '{name}' not found in profiles.toml"))?;
        return Ok(Some(ResolvedProfile {
            name: name.to_string(),
            profile,
            source: ResolutionSource::Default,
        }));
    }

    if configs.profiles.is_empty() {
        return Ok(None);
    }

    bail!("multiple profiles configured in profiles.toml, but none matched and no default is set");
}

/// Resolves the active profile from `--as`, `.cv-gh.toml`, `git remote`, or `default`.
pub fn resolve_profile(explicit: Option<&str>) -> Result<Option<ResolvedProfile>> {
    let configs = load_profiles_config()?;
    if configs.profiles.is_empty() {
        if let Some(name) = explicit {
            bail!("profile '{name}' requested, but no profiles.toml was found");
        }
        return Ok(None);
    }
    let cwd = std::env::current_dir().context("failed to read current working directory")?;
    let repo_cfg = load_repo_config(&cwd)?;
    let remote_owner = detect_origin_owner();
    resolve_profile_from_inputs(
        &configs,
        explicit,
        repo_cfg.as_ref(),
        remote_owner.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_configs() -> ProfilesConfig {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            "cognivyn".to_string(),
            Profile {
                provider: Provider::Github,
                user: "atssj".to_string(),
                match_owners: vec!["Cognivyn".to_string(), "atssj".to_string()],
                ssh_key: None,
            },
        );
        profiles.insert(
            "client".to_string(),
            Profile {
                provider: Provider::Github,
                user: "client-bot".to_string(),
                match_owners: vec!["ClientOrg".to_string()],
                ssh_key: Some("~/.ssh/id_client".to_string()),
            },
        );
        ProfilesConfig {
            default: Some("cognivyn".to_string()),
            profiles,
        }
    }

    #[test]
    fn parses_ssh_and_https_remotes() {
        assert_eq!(
            parse_remote_owner("git@github.com:Cognivyn/cv-gh.git").as_deref(),
            Some("Cognivyn")
        );
        assert_eq!(
            parse_remote_owner("https://github.com/atssj/prj-building-mart.git").as_deref(),
            Some("atssj")
        );
        assert_eq!(
            parse_remote_owner("ssh://git@github.com/ClientOrg/portal.git").as_deref(),
            Some("ClientOrg")
        );
        assert_eq!(parse_remote_owner(""), None);
    }

    #[test]
    fn parses_owner_repo_pairs() {
        assert_eq!(
            parse_remote_repo("git@github.com:Cognivyn/cv-gh.git"),
            Some(("Cognivyn".to_string(), "cv-gh".to_string()))
        );
        assert_eq!(
            parse_remote_repo("https://github.com/atssj/prj-building-mart.git"),
            Some(("atssj".to_string(), "prj-building-mart".to_string()))
        );
        assert_eq!(
            parse_remote_repo("ssh://git@github.com/ClientOrg/portal.git"),
            Some(("ClientOrg".to_string(), "portal".to_string()))
        );
        assert_eq!(parse_remote_repo(""), None);
        assert_eq!(parse_remote_repo("not a url"), None);
    }

    #[test]
    fn priority_order_flag_beats_repo_beats_remote_beats_default() {
        let cfg = sample_configs();
        let repo = RepoConfig {
            profile: Some("client".to_string()),
            provider: None,
        };

        let by_flag =
            resolve_profile_from_inputs(&cfg, Some("cognivyn"), Some(&repo), Some("ClientOrg"))
                .unwrap()
                .unwrap();
        assert_eq!(by_flag.name, "cognivyn");
        assert_eq!(by_flag.source, ResolutionSource::Flag);

        let by_repo = resolve_profile_from_inputs(&cfg, None, Some(&repo), Some("Cognivyn"))
            .unwrap()
            .unwrap();
        assert_eq!(by_repo.name, "client");
        assert_eq!(by_repo.source, ResolutionSource::RepoConfig);

        let by_remote = resolve_profile_from_inputs(&cfg, None, None, Some("clientorg"))
            .unwrap()
            .unwrap();
        assert_eq!(by_remote.name, "client");
        assert_eq!(by_remote.source, ResolutionSource::GitRemote);

        let by_default = resolve_profile_from_inputs(&cfg, None, None, Some("UnknownOrg"))
            .unwrap()
            .unwrap();
        assert_eq!(by_default.name, "cognivyn");
        assert_eq!(by_default.source, ResolutionSource::Default);
    }

    #[test]
    fn errors_on_unknown_explicit_profile() {
        let cfg = sample_configs();
        let err = resolve_profile_from_inputs(&cfg, Some("missing"), None, None).unwrap_err();
        assert!(err.to_string().contains("missing"));
    }
}
