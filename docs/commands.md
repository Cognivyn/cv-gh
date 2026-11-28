# Commands

## `init [--path PATH]`
Creates `.cv-gh.toml` in the current directory, or in `PATH` when supplied. Existing configuration is preserved; the target directory must already exist.

## `status`
Runs `git status --short --branch` in the current directory and returns Git's exit status.

## `doctor`
Reports whether Git is available and whether `GITHUB_TOKEN` is configured. It does not print token values. GitHub API commands currently use the GitHub CLI's authentication state rather than reading this token.

## `pr [--title TITLE] [--body BODY] [--draft]`
Runs `gh pr create` with the supplied options. Run `gh auth login` before using it.

## `release TAG [--title TITLE] [--notes NOTES]`
Runs `gh release create TAG` with the supplied options. The tag must exist and the GitHub CLI must be authenticated.

## `runner targets [--json]`
Prints the built-in runner presets (preset name → `runs-on` label value). Any value not matching a preset is accepted verbatim as custom `runs-on` labels.

## `runner status|list [--repo owner/repo | --org OWNER] [--variable NAME] [--limit N] [--json]`
Shows the current value of the Actions variable (`CI_RUNNER` by default) for the resolved repositories. `--repo` defaults to the current git remote's `owner/repo`; `--org` enumerates every active repo the org owns.

## `runner switch <TARGET> [--repo owner/repo | --org OWNER] [--variable NAME] [--limit N] [--dry-run] [--yes] [--json]`
Sets the runner variable to `<TARGET>` — a preset name (`blacksmith`, `blacksmith-2404`, `ubuntu-latest`, `self-hosted`, …) or custom `runs-on` labels — via `gh variable set`. Bulk (`--org`) mode asks for confirmation unless `--yes` is passed, reports per-repo results, and exits non-zero if any repo fails. `--dry-run` prints intended changes without applying them.

For the switch to take effect, workflows must reference the variable, e.g. `runs-on: ${{ vars.CI_RUNNER }}`.
