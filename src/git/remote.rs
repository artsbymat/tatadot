use anyhow::{Result, bail};

use crate::git::GitRunner;

pub fn has_origin(runner: &GitRunner) -> bool {
    runner
        .run_bare_raw(&["remote", "get-url", "origin"])
        .map(|o| o.success() && !o.stdout.trim().is_empty())
        .unwrap_or(false)
}

pub fn origin_name(runner: &GitRunner) -> Option<String> {
    if has_origin(runner) {
        Some("origin".to_string())
    } else {
        let out = runner.run_bare_raw(&["remote"]).ok()?;
        out.stdout
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(ToString::to_string)
    }
}

pub fn add_origin(runner: &GitRunner, url: &str) -> Result<()> {
    let url = url.trim();
    if url.is_empty() {
        bail!("Remote URL cannot be empty.");
    }
    if has_origin(runner) {
        runner.run(&["remote", "set-url", "origin", url])?;
    } else {
        runner.run(&["remote", "add", "origin", url])?;
    }
    runner.run(&[
        "config",
        "--local",
        "remote.origin.fetch",
        "+refs/heads/*:refs/remotes/origin/*",
    ])?;
    Ok(())
}

pub fn fetch_all(runner: &GitRunner) -> Result<String> {
    if origin_name(runner).is_none() {
        bail!("No remote configured. Press 'P' to add remote 'origin' or run with `-u <url>`.");
    }
    let out = runner.run_non_interactive(&["fetch", "--all", "--prune"])?;
    if !out.success() {
        bail!("{}", format_remote_error("git fetch failed", &out.combined_error()));
    }
    Ok("Fetched all remotes".to_string())
}

pub fn pull(runner: &GitRunner) -> Result<String> {
    if origin_name(runner).is_none() {
        bail!("No remote configured. Press 'P' to add remote 'origin' first.");
    }
    let has_pull_strategy = ["pull.rebase", "pull.ff"].iter().any(|key| {
        runner
            .run_bare_raw(&["config", "--get", key])
            .map(|o| o.success() && !o.stdout.trim().is_empty())
            .unwrap_or(false)
    });
    let args: &[&str] = if has_pull_strategy {
        &["pull", "--no-edit"]
    } else {
        // Default to merge pull when the user hasn't set pull.rebase / pull.ff
        // so divergent branches reconcile cleanly instead of failing with git's hint.
        &["pull", "--no-rebase", "--no-edit"]
    };
    let out = runner.run_non_interactive(args)?;
    if !out.success() {
        bail!("{}", format_remote_error("git pull failed", &out.combined_error()));
    }
    let summary = out
        .stdout
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Pulled latest changes")
        .trim()
        .to_string();
    Ok(summary)
}

pub fn push(runner: &GitRunner) -> Result<String> {
    let (branch, is_unborn) = runner.current_branch();
    if is_unborn {
        bail!("Cannot push an unborn branch with 0 commits. Make an initial commit first.");
    }
    let has_upstream = runner
        .run_bare_raw(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])
        .map(|o| o.success())
        .unwrap_or(false);

    let out = if has_upstream {
        runner.run_non_interactive(&["push"])?
    } else {
        runner.run_non_interactive(&["push", "-u", "origin", &branch])?
    };

    if !out.success() {
        bail!("{}", format_remote_error("git push failed", &out.combined_error()));
    }
    Ok(format!("Pushed to origin/{branch}"))
}

fn format_remote_error(prefix: &str, err: &str) -> String {
    let lower = err.to_lowercase();
    if lower.contains("permission denied")
        || lower.contains("authentication failed")
        || lower.contains("could not read username")
        || lower.contains("terminal prompts disabled")
    {
        format!(
            "{prefix}: {err}\n\nHint: Background remote operations cannot prompt in the terminal.\nSet `SSH_ASKPASS`, run `ssh-add`, or configure your git credential helper."
        )
    } else {
        format!("{prefix}: {err}")
    }
}
