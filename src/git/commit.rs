use std::collections::HashSet;

use anyhow::{Context, Result, bail};

use crate::git::GitRunner;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphSegment {
    pub text: &'static str,
    pub color_idx: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitEntry {
    pub graph: Vec<GraphSegment>,
    pub hash: String,
    pub short_hash: String,
    pub author_initials: String,
    pub subject: String,
    pub is_pushed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    pub reference: String,
    pub message: String,
}

#[derive(Debug, Clone)]
struct RawCommit {
    hash: String,
    short_hash: String,
    parents: Vec<String>,
    author: String,
    subject: String,
}

#[derive(Debug, Clone)]
struct Lane {
    expected_hash: String,
    color_idx: usize,
}

pub fn list_commits(runner: &GitRunner, limit: usize) -> Result<Vec<CommitEntry>> {
    list_commits_with_state(runner, limit, !runner.has_commits())
}

pub(crate) fn list_commits_with_state(
    runner: &GitRunner,
    limit: usize,
    is_unborn: bool,
) -> Result<Vec<CommitEntry>> {
    if is_unborn {
        return Ok(Vec::new());
    }

    let limit_str = limit.to_string();
    let out = runner.run_bare_raw(&[
        "log",
        "--topo-order",
        "--abbrev-commit",
        "-n",
        &limit_str,
        "--format=%H%x1f%h%x1f%P%x1f%an%x1f%s",
    ])?;

    if !out.success() {
        return Ok(Vec::new());
    }

    let mut entries = build_lazygit_graph(&out.stdout);
    if let Some(unpushed) = unpushed_commit_hashes(runner, &limit_str) {
        for entry in &mut entries {
            entry.is_pushed = !unpushed.contains(&entry.hash);
        }
    }
    Ok(entries)
}

fn unpushed_commit_hashes(runner: &GitRunner, limit_str: &str) -> Option<HashSet<String>> {
    // Prefer the current branch's upstream (@{u}); fall back to commits not on any remote branch.
    let out = runner
        .run_bare_raw(&["rev-list", "--topo-order", "-n", limit_str, "@{u}..HEAD"])
        .ok()
        .filter(|o| o.success())
        .or_else(|| {
            runner
                .run_bare_raw(&[
                    "rev-list",
                    "--topo-order",
                    "-n",
                    limit_str,
                    "HEAD",
                    "--not",
                    "--remotes",
                ])
                .ok()
                .filter(|o| o.success())
        })?;

    Some(
        out.stdout
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect(),
    )
}

/// Build a compact 1-line-per-commit colored Unicode graph similar to Lazygit (`○`, `○─┐`, `│ ○`, `├─┘`).
pub fn build_lazygit_graph(raw: &str) -> Vec<CommitEntry> {
    let mut raw_commits = Vec::new();
    for line in raw.lines() {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\x1f').collect();
        if fields.len() < 5 {
            continue;
        }
        let parents: Vec<String> = fields[2]
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        raw_commits.push(RawCommit {
            hash: fields[0].to_string(),
            short_hash: fields[1].to_string(),
            parents,
            author: fields[3].to_string(),
            subject: fields[4].to_string(),
        });
    }

    let mut lanes: Vec<Option<Lane>> = Vec::new();
    let mut next_color: usize = 0;
    let mut entries = Vec::with_capacity(raw_commits.len());

    for rc in raw_commits {
        let matching_cols: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                l.as_ref()
                    .filter(|lane| lane.expected_hash == rc.hash)
                    .map(|_| i)
            })
            .collect();

        let (col, commit_color) = if let Some(&first_col) = matching_cols.first() {
            let color = lanes[first_col]
                .as_ref()
                .map(|l| l.color_idx)
                .unwrap_or(0);
            (first_col, color)
        } else {
            let color = next_color;
            next_color = next_color.wrapping_add(1);
            let idx = allocate_lane(&mut lanes, Lane {
                expected_hash: rc.hash.clone(),
                color_idx: color,
            });
            (idx, color)
        };

        let mut converge_right: Option<usize> = None;
        let mut matching_cols_converge: Vec<(usize, usize)> = Vec::new();
        for &dup_col in matching_cols.iter().skip(1) {
            let dup_color = lanes[dup_col]
                .as_ref()
                .map(|l| l.color_idx)
                .unwrap_or(commit_color);
            lanes[dup_col] = None;
            converge_right = Some(converge_right.map_or(dup_col, |m| m.max(dup_col)));
            matching_cols_converge.push((dup_col, dup_color));
        }

        let mut branch_targets: Vec<(usize, usize, bool)> = Vec::new();

        if rc.parents.is_empty() {
            lanes[col] = None;
        } else {
            // Keep first parent in the leftmost lane so the main line never drifts right.
            let first_parent = &rc.parents[0];
            if let Some(existing) = find_lane(&lanes, first_parent, Some(col)) {
                let target_color = lanes[existing]
                    .as_ref()
                    .map(|l| l.color_idx)
                    .unwrap_or(commit_color);
                if col < existing {
                    lanes[col] = Some(Lane {
                        expected_hash: first_parent.clone(),
                        color_idx: commit_color,
                    });
                    lanes[existing] = None;
                    converge_right = Some(converge_right.map_or(existing, |m| m.max(existing)));
                    matching_cols_converge.push((existing, target_color));
                } else {
                    lanes[col] = None;
                    branch_targets.push((existing, target_color, false));
                }
            } else {
                lanes[col] = Some(Lane {
                    expected_hash: first_parent.clone(),
                    color_idx: commit_color,
                });
            }

            for sec_parent in rc.parents.iter().skip(1) {
                if let Some(existing) = find_lane(&lanes, sec_parent, None) {
                    let c = lanes[existing]
                        .as_ref()
                        .map(|l| l.color_idx)
                        .unwrap_or(commit_color);
                    branch_targets.push((existing, c, false));
                } else {
                    let c = next_color;
                    next_color = next_color.wrapping_add(1);
                    let new_col = allocate_lane(
                        &mut lanes,
                        Lane {
                            expected_hash: sec_parent.clone(),
                            color_idx: c,
                        },
                    );
                    branch_targets.push((new_col, c, true));
                }
            }
        }

        let mut max_col = col;
        for (i, l) in lanes.iter().enumerate() {
            if l.is_some() {
                max_col = max_col.max(i);
            }
        }
        if let Some(r) = converge_right {
            max_col = max_col.max(r);
        }
        for &(t, _, _) in &branch_targets {
            max_col = max_col.max(t);
        }

        let mut row_segments: Vec<GraphSegment> = Vec::with_capacity((max_col + 1) * 2);

        let right_fork_max = branch_targets
            .iter()
            .filter(|(t, _, _)| *t > col)
            .map(|(t, _, _)| *t)
            .max();
        let left_fork_min = branch_targets
            .iter()
            .filter(|(t, _, _)| *t < col)
            .map(|(t, _, _)| *t)
            .min();
        let right_span_max = match (right_fork_max, converge_right) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let horiz_color = branch_targets
            .first()
            .map(|(_, c, _)| *c)
            .or_else(|| matching_cols_converge.first().map(|(_, c)| *c))
            .unwrap_or(commit_color);

        for c_idx in 0..=max_col {
            let is_active_lane = lanes.get(c_idx).and_then(|l| l.as_ref()).is_some();
            let lane_color = lanes
                .get(c_idx)
                .and_then(|l| l.as_ref())
                .map(|l| l.color_idx)
                .unwrap_or(commit_color);

            let fork_here = branch_targets.iter().find(|(t, _, _)| *t == c_idx);
            let converge_here = matching_cols_converge.iter().find(|(d, _)| *d == c_idx);

            let (glyph, g_color) = if c_idx == col {
                ("○", commit_color)
            } else if let Some(&(_, fc, is_new)) = fork_here {
                if c_idx > col {
                    let sym = if is_new {
                        if right_span_max == Some(c_idx) {
                            "┐"
                        } else {
                            "┬"
                        }
                    } else if right_span_max == Some(c_idx) {
                        "┤"
                    } else {
                        "┼"
                    };
                    (sym, fc)
                } else {
                    let sym = if is_new { "┌" } else { "├" };
                    (sym, fc)
                }
            } else if let Some(&(_, cc)) = converge_here {
                let sym = if right_span_max == Some(c_idx) {
                    "┘"
                } else {
                    "┴"
                };
                (sym, cc)
            } else if is_active_lane {
                ("│", lane_color)
            } else if left_fork_min.is_some_and(|l| c_idx > l && c_idx < col)
                || right_span_max.is_some_and(|r| c_idx > col && c_idx < r)
            {
                ("─", horiz_color)
            } else {
                (" ", 0)
            };

            row_segments.push(GraphSegment {
                text: glyph,
                color_idx: g_color,
            });

            if c_idx < max_col {
                let draw_horiz = left_fork_min.is_some_and(|l| c_idx >= l && c_idx < col)
                    || right_span_max.is_some_and(|r| c_idx >= col && c_idx < r);
                row_segments.push(if draw_horiz {
                    GraphSegment {
                        text: "─",
                        color_idx: horiz_color,
                    }
                } else {
                    GraphSegment {
                        text: " ",
                        color_idx: 0,
                    }
                });
            }
        }

        while lanes.last().is_some_and(|l| l.is_none()) {
            lanes.pop();
        }

        entries.push(CommitEntry {
            graph: row_segments,
            hash: rc.hash,
            short_hash: rc.short_hash,
            author_initials: author_to_initials(&rc.author),
            subject: rc.subject,
            is_pushed: false,
        });
    }

    entries
}

fn find_lane(lanes: &[Option<Lane>], hash: &str, exclude: Option<usize>) -> Option<usize> {
    lanes.iter().enumerate().find_map(|(i, l)| {
        if exclude == Some(i) {
            return None;
        }
        l.as_ref()
            .filter(|lane| lane.expected_hash == hash)
            .map(|_| i)
    })
}

fn allocate_lane(lanes: &mut Vec<Option<Lane>>, lane: Lane) -> usize {
    if let Some(slot) = lanes.iter().position(|l| l.is_none()) {
        lanes[slot] = Some(lane);
        slot
    } else {
        lanes.push(Some(lane));
        lanes.len() - 1
    }
}

pub fn author_to_initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words.len() {
        0 => "??".to_string(),
        1 => words[0]
            .chars()
            .take(2)
            .collect::<String>()
            .to_ascii_uppercase(),
        _ => {
            let first = words[0].chars().next().unwrap_or('?');
            let last = words[words.len() - 1].chars().next().unwrap_or('?');
            format!("{first}{last}").to_ascii_uppercase()
        }
    }
}

pub fn commit_message(runner: &GitRunner, summary: &str, description: &str) -> Result<String> {
    let summary = summary.trim();
    if summary.is_empty() {
        bail!("Commit summary cannot be empty.");
    }
    let desc = description.trim();
    let out = if desc.is_empty() {
        runner.run(&["commit", "-m", summary])?
    } else {
        runner.run(&["commit", "-m", summary, "-m", desc])?
    };
    Ok(out.lines().next().unwrap_or("Committed").trim().to_string())
}

pub fn amend_no_edit(runner: &GitRunner) -> Result<String> {
    let out = runner.run(&["commit", "--amend", "--no-edit"])?;
    Ok(out
        .lines()
        .next()
        .unwrap_or("Amended last commit")
        .trim()
        .to_string())
}

pub fn checkout_commit(runner: &GitRunner, hash: &str) -> Result<()> {
    runner
        .run(&["checkout", hash])
        .with_context(|| format!("Failed to checkout commit '{hash}'"))?;
    Ok(())
}

pub fn revert_commit(runner: &GitRunner, hash: &str) -> Result<String> {
    let out = runner
        .run(&["revert", "--no-edit", hash])
        .with_context(|| format!("Failed to revert commit '{hash}'"))?;
    Ok(out
        .lines()
        .next()
        .unwrap_or("Reverted commit")
        .trim()
        .to_string())
}

pub fn commit_first_parent(runner: &GitRunner, hash: &str) -> Option<String> {
    let out = runner
        .run_bare_raw(&["rev-list", "--parents", "-n", "1", hash])
        .ok()?;
    if !out.success() {
        return None;
    }
    out.stdout
        .split_whitespace()
        .nth(1)
        .map(ToString::to_string)
}

/// Drop a non-root commit via `git rebase --onto <parent> <hash>`.
/// Automatically aborts the rebase if a merge conflict occurs so the work-tree stays clean.
pub fn drop_commit(runner: &GitRunner, hash: &str) -> Result<()> {
    let Some(parent) = commit_first_parent(runner, hash) else {
        bail!("Cannot drop the initial (root) commit.");
    };

    let out = runner.run_raw(&["rebase", "--onto", &parent, hash])?;
    if !out.success() {
        if runner.bare_repo.join("rebase-merge").exists()
            || runner.bare_repo.join("rebase-apply").exists()
        {
            let _ = runner.run_raw(&["rebase", "--abort"]);
            bail!(
                "Merge conflict while dropping commit — rebase was aborted cleanly.\n\n{}",
                out.combined_error()
            );
        }
        bail!("{}", out.combined_error());
    }
    Ok(())
}

/// Apply one or more commits onto HEAD via `git cherry-pick`.
/// Automatically aborts on conflict so the work-tree stays clean.
pub fn cherry_pick_commits(runner: &GitRunner, hashes: &[String]) -> Result<String> {
    if hashes.is_empty() {
        bail!("No commits selected for cherry-pick.");
    }
    let mut args = vec!["cherry-pick"];
    args.extend(hashes.iter().map(String::as_str));
    let out = runner.run_raw(&args)?;
    if !out.success() {
        if runner.bare_repo.join("CHERRY_PICK_HEAD").exists()
            || runner.bare_repo.join("sequencer").exists()
        {
            let _ = runner.run_raw(&["cherry-pick", "--abort"]);
            bail!(
                "Merge conflict while cherry-picking — cherry-pick was aborted cleanly.\n\n{}",
                out.combined_error()
            );
        }
        bail!("{}", out.combined_error());
    }
    Ok(if hashes.len() == 1 {
        "Cherry-picked 1 commit".to_string()
    } else {
        format!("Cherry-picked {} commits", hashes.len())
    })
}

pub fn list_stashes(runner: &GitRunner) -> Result<Vec<StashEntry>> {
    let out = runner.run_raw(&["stash", "list", "--format=%gd%x1f%gs"])?;
    if !out.success() {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    for line in out.stdout.lines() {
        if let Some((reference, message)) = line.split_once('\x1f') {
            list.push(StashEntry {
                reference: reference.to_string(),
                message: message.to_string(),
            });
        }
    }
    Ok(list)
}

pub fn stash_push(runner: &GitRunner, message: Option<&str>) -> Result<String> {
    let out = match message.map(str::trim).filter(|s| !s.is_empty()) {
        Some(msg) => runner.run(&["stash", "push", "-m", msg])?,
        None => runner.run(&["stash", "push"])?,
    };
    Ok(out.trim().to_string())
}

pub fn stash_apply(runner: &GitRunner, reference: &str) -> Result<()> {
    runner
        .run(&["stash", "apply", reference])
        .with_context(|| format!("Failed to apply {reference}"))?;
    Ok(())
}

pub fn stash_pop(runner: &GitRunner, reference: &str) -> Result<()> {
    runner
        .run(&["stash", "pop", reference])
        .with_context(|| format!("Failed to pop {reference}"))?;
    Ok(())
}

pub fn stash_drop(runner: &GitRunner, reference: &str) -> Result<()> {
    runner
        .run(&["stash", "drop", reference])
        .with_context(|| format!("Failed to drop {reference}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph_text(entry: &CommitEntry) -> String {
        entry.graph.iter().map(|s| s.text).collect()
    }

    #[test]
    fn builds_compact_one_line_lazygit_graph_with_merge() {
        let sample = "\
c1\x1fc1\x1fc2 c3\x1fRahmat Maulana\x1fmerge feature
c3\x1fc3\x1fc4\x1fRahmat\x1ffeat: waybar
c2\x1fc2\x1fc4\x1fRahmat\x1fchore: zsh
c4\x1fc4\x1f\x1fRahmat\x1finit
";
        let entries = build_lazygit_graph(sample);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].author_initials, "RM");
        assert_eq!(graph_text(&entries[0]), "○─┐");
        assert_eq!(graph_text(&entries[1]), "│ ○");
        assert_eq!(graph_text(&entries[2]), "○─┘");
        assert_eq!(graph_text(&entries[3]), "○");
    }
}
