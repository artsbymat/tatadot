use anyhow::{Context, Result, bail};

use crate::git::GitRunner;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    pub name: String,
    pub is_current: bool,
    pub is_unborn: bool,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
}

impl BranchInfo {
    pub fn sync_indicator(&self) -> String {
        if self.is_unborn {
            return "(unborn)".to_string();
        }
        if self.upstream.is_none() {
            return String::new();
        }
        match (self.ahead, self.behind) {
            (0, 0) => "✓".to_string(),
            (a, 0) => format!("↑{a}"),
            (0, b) => format!("↓{b}"),
            (a, b) => format!("↑{a} ↓{b}"),
        }
    }
}

pub fn list_branches(runner: &GitRunner) -> Result<Vec<BranchInfo>> {
    let (name, is_unborn) = runner.current_branch();
    list_branches_with_state(runner, &name, is_unborn)
}

pub(crate) fn list_branches_with_state(
    runner: &GitRunner,
    current_branch: &str,
    is_unborn: bool,
) -> Result<Vec<BranchInfo>> {
    if is_unborn {
        return Ok(vec![BranchInfo {
            name: current_branch.to_string(),
            is_current: true,
            is_unborn: true,
            upstream: None,
            ahead: 0,
            behind: 0,
        }]);
    }

    let out = runner.run_bare_raw(&[
        "for-each-ref",
        "--sort=-HEAD",
        "--format=%(HEAD)%00%(refname:short)%00%(upstream:short)%00%(upstream:track)",
        "refs/heads",
    ])?;

    if !out.success() {
        return Ok(Vec::new());
    }

    let mut branches = Vec::new();
    for line in out.stdout.lines() {
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\0').collect();
        if parts.len() < 4 {
            continue;
        }
        let is_current = parts[0].trim() == "*";
        let name = parts[1].trim().to_string();
        let upstream = {
            let u = parts[2].trim();
            if u.is_empty() {
                None
            } else {
                Some(u.to_string())
            }
        };
        let (ahead, behind) = parse_track(parts[3]);

        branches.push(BranchInfo {
            name,
            is_current,
            is_unborn: false,
            upstream,
            ahead,
            behind,
        });
    }

    branches.sort_by(|a, b| b.is_current.cmp(&a.is_current).then(a.name.cmp(&b.name)));
    Ok(branches)
}

fn parse_track(track: &str) -> (usize, usize) {
    let inner = track.trim().trim_start_matches('[').trim_end_matches(']');
    let mut ahead = 0;
    let mut behind = 0;
    for part in inner.split(',') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("ahead ") {
            ahead = rest.trim().parse().unwrap_or(0);
        } else if let Some(rest) = p.strip_prefix("behind ") {
            behind = rest.trim().parse().unwrap_or(0);
        }
    }
    (ahead, behind)
}

pub fn checkout_branch(runner: &GitRunner, branch: &str) -> Result<()> {
    runner
        .run(&["checkout", branch])
        .with_context(|| format!("Failed to checkout branch '{branch}'"))?;
    Ok(())
}

pub fn create_branch(runner: &GitRunner, name: &str) -> Result<()> {
    runner
        .run(&["checkout", "-b", name])
        .with_context(|| format!("Failed to create branch '{name}'"))?;
    Ok(())
}

pub fn rename_branch(runner: &GitRunner, old: &str, new_name: &str) -> Result<()> {
    runner
        .run(&["branch", "-m", old, new_name])
        .with_context(|| format!("Failed to rename branch '{old}' to '{new_name}'"))?;
    Ok(())
}

pub fn delete_branch(runner: &GitRunner, name: &str, force: bool) -> Result<()> {
    let flag = if force { "-D" } else { "-d" };
    runner
        .run(&["branch", flag, name])
        .with_context(|| format!("Failed to delete branch '{name}'"))?;
    Ok(())
}

pub fn merge_branch(runner: &GitRunner, name: &str) -> Result<String> {
    runner
        .run(&["merge", "--no-edit", name])
        .with_context(|| format!("Failed to merge branch '{name}'"))
}

/// Rebase the current branch onto `target` via `git rebase <target>`.
/// Automatically aborts on conflict so the work-tree stays clean.
pub fn rebase_branch(runner: &GitRunner, target: &str) -> Result<String> {
    let out = runner.run_raw(&["rebase", target])?;
    if !out.success() {
        if runner.bare_repo.join("rebase-merge").exists()
            || runner.bare_repo.join("rebase-apply").exists()
        {
            let _ = runner.run_raw(&["rebase", "--abort"]);
            bail!(
                "Merge conflict while rebasing onto '{target}' — rebase was aborted cleanly.\n\n{}",
                out.combined_error()
            );
        }
        bail!("{}", out.combined_error());
    }
    Ok(format!("Rebased onto '{target}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ahead_behind_track_strings() {
        assert_eq!(parse_track("[ahead 2]"), (2, 0));
        assert_eq!(parse_track("[behind 3]"), (0, 3));
        assert_eq!(parse_track("[ahead 4, behind 1]"), (4, 1));
        assert_eq!(parse_track(""), (0, 0));
    }
}
