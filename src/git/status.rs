use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::git::GitRunner;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingFile {
    pub path: String,
    pub index: char,
    pub worktree: char,
    pub additions: usize,
    pub deletions: usize,
}

impl WorkingFile {
    pub fn is_staged(&self) -> bool {
        self.index != ' ' && self.index != '?'
    }

    pub fn has_unstaged(&self) -> bool {
        self.worktree != ' '
    }
}

#[derive(Debug, Clone, Default)]
pub struct TrackedIndex {
    pub files: HashSet<String>,
    pub dirs: HashSet<String>,
}

impl TrackedIndex {
    pub fn contains_file(&self, rel: &str) -> bool {
        self.files.contains(rel)
    }

    pub fn contains_dir(&self, rel: &str) -> bool {
        self.dirs.contains(rel)
    }
}

/// Parse `git status --porcelain=v1 --untracked-files=no -z` and enrich with diff numstat.
pub fn status_files(runner: &GitRunner) -> Result<Vec<WorkingFile>> {
    let out = runner.run_raw(&["status", "--porcelain=v1", "--untracked-files=no", "-z"])?;
    if !out.success() {
        return Ok(Vec::new());
    }

    let mut files = parse_porcelain_z(&out.stdout);
    if files.is_empty() {
        return Ok(files);
    }

    let mut stats: HashMap<String, (usize, usize)> = HashMap::new();
    if files.iter().any(|f| f.has_unstaged())
        && let Ok(unstaged) = runner.run_raw(&["diff", "--numstat"])
        && unstaged.success()
    {
        merge_numstat(&unstaged.stdout, &mut stats);
    }
    if files.iter().any(|f| f.is_staged())
        && let Ok(staged) = runner.run_raw(&["diff", "--cached", "--numstat"])
        && staged.success()
    {
        merge_numstat(&staged.stdout, &mut stats);
    }

    for f in &mut files {
        if let Some((add, del)) = stats.get(&f.path) {
            f.additions = *add;
            f.deletions = *del;
        }
    }

    Ok(files)
}

pub fn parse_porcelain_z(raw: &str) -> Vec<WorkingFile> {
    let mut entries = Vec::new();
    let mut parts = raw.split('\0').peekable();

    while let Some(part) = parts.next() {
        if part.len() < 4 {
            continue;
        }
        let mut chars = part.chars();
        let index = chars.next().unwrap_or(' ');
        let worktree = chars.next().unwrap_or(' ');
        let _space = chars.next();
        let path = chars.as_str().to_string();

        // For rename/copy entries in -z mode, the next NUL token is the original path.
        if index == 'R' || index == 'C' || worktree == 'R' || worktree == 'C' {
            let _orig = parts.next();
        }

        if index == '?' && worktree == '?' {
            continue;
        }

        entries.push(WorkingFile {
            path,
            index,
            worktree,
            additions: 0,
            deletions: 0,
        });
    }

    entries
}

fn merge_numstat(raw: &str, map: &mut HashMap<String, (usize, usize)>) {
    for line in raw.lines() {
        let mut cols = line.splitn(3, '\t');
        let add = cols.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let del = cols.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        if let Some(path) = cols.next() {
            let entry = map.entry(path.to_string()).or_insert((0, 0));
            entry.0 += add;
            entry.1 += del;
        }
    }
}

/// Build an O(1) lookup set of tracked files and their ancestor directories via `git ls-files -z`.
pub fn tracked_index(runner: &GitRunner) -> Result<TrackedIndex> {
    let out = runner.run_raw(&["ls-files", "-z"])?;
    let mut idx = TrackedIndex::default();
    if !out.success() {
        return Ok(idx);
    }

    for entry in out.stdout.split('\0') {
        if entry.is_empty() {
            continue;
        }
        idx.files.insert(entry.to_string());
        let mut current = Path::new(entry);
        while let Some(parent) = current.parent() {
            let p = parent.to_string_lossy();
            if p.is_empty() {
                break;
            }
            if !idx.dirs.insert(p.into_owned()) {
                break;
            }
            current = parent;
        }
    }

    Ok(idx)
}

/// Check which of the given work-tree-relative paths are ignored by git (including info/exclude).
pub fn ignored_paths(runner: &GitRunner, rel_paths: &[String]) -> HashSet<String> {
    let mut ignored = HashSet::new();
    if rel_paths.is_empty() {
        return ignored;
    }

    let mut child = match Command::new("git")
        .arg("--git-dir")
        .arg(&runner.bare_repo)
        .arg("--work-tree")
        .arg(&runner.work_tree)
        .args(["check-ignore", "--stdin", "-z"])
        .current_dir(&runner.work_tree)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return ignored,
    };

    if let Some(mut stdin) = child.stdin.take() {
        for p in rel_paths {
            let _ = stdin.write_all(p.as_bytes());
            let _ = stdin.write_all(b"\0");
        }
    }

    if let Ok(out) = child.wait_with_output() {
        for item in String::from_utf8_lossy(&out.stdout).split('\0') {
            if !item.is_empty() {
                ignored.insert(item.trim_end_matches('/').to_string());
            }
        }
    }

    ignored
}

pub fn stage_file(runner: &GitRunner, rel_path: &str) -> Result<()> {
    runner
        .run(&["add", "--", rel_path])
        .with_context(|| format!("Failed to stage '{rel_path}'"))?;
    Ok(())
}

/// Unstage a file; automatically falls back to `git rm --cached` on an unborn HEAD (0 commits).
pub fn unstage_file(runner: &GitRunner, rel_path: &str) -> Result<()> {
    if runner.has_commits() {
        runner
            .run(&["restore", "--staged", "--", rel_path])
            .with_context(|| format!("Failed to unstage '{rel_path}'"))?;
    } else {
        runner
            .run(&["rm", "--cached", "--", rel_path])
            .with_context(|| format!("Failed to unstage '{rel_path}' on unborn branch"))?;
    }
    Ok(())
}

pub fn toggle_stage(runner: &GitRunner, file: &WorkingFile) -> Result<()> {
    if file.has_unstaged() || !file.is_staged() {
        stage_file(runner, &file.path)
    } else {
        unstage_file(runner, &file.path)
    }
}

pub fn stage_all_tracked(runner: &GitRunner) -> Result<()> {
    runner.run(&["add", "-u"])?;
    Ok(())
}

pub fn unstage_all(runner: &GitRunner) -> Result<()> {
    if runner.has_commits() {
        runner.run(&["reset", "HEAD", "--"])?;
    } else {
        runner.run(&["rm", "--cached", "-r", "--ignore-unmatch", "."])?;
    }
    Ok(())
}

pub fn discard_file(runner: &GitRunner, file: &WorkingFile) -> Result<()> {
    if !runner.has_commits() {
        // Only staged files exist before initial commit
        return unstage_file(runner, &file.path);
    }
    if file.is_staged() && file.index == 'A' {
        // Newly added file not in HEAD: unstage only, never delete from disk
        unstage_file(runner, &file.path)
    } else {
        runner
            .run(&["checkout", "--", &file.path])
            .with_context(|| format!("Failed to discard changes in '{}'", file.path))?;
        Ok(())
    }
}

pub fn track_path(runner: &GitRunner, rel_path: &str) -> Result<()> {
    runner
        .run(&["add", "--", rel_path])
        .with_context(|| format!("Failed to track '{rel_path}'"))?;
    Ok(())
}

/// Untrack a file or directory using `git rm --cached` (NEVER deletes files on disk).
pub fn untrack_path(runner: &GitRunner, rel_path: &str, is_dir: bool) -> Result<()> {
    if is_dir {
        runner
            .run(&["rm", "--cached", "-r", "--", rel_path])
            .with_context(|| format!("Failed to untrack directory '{rel_path}'"))?;
    } else {
        runner
            .run(&["rm", "--cached", "--", rel_path])
            .with_context(|| format!("Failed to untrack file '{rel_path}'"))?;
    }
    Ok(())
}

/// Soft-guard check for sensitive credential paths in $HOME dotfiles.
pub fn is_sensitive_path(rel_path: &str) -> bool {
    let norm = rel_path.trim_start_matches("./").to_ascii_lowercase();
    let file_name = Path::new(&norm)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    if norm == ".ssh"
        || norm.starts_with(".ssh/id_")
        || norm.contains("/.ssh/id_")
        || norm == ".gnupg"
        || norm.starts_with(".gnupg/")
        || norm == ".aws"
        || norm.starts_with(".aws/credentials")
        || norm.ends_with("/credentials")
        || norm == ".netrc"
        || norm == ".npmrc"
        || norm == ".pypirc"
    {
        return true;
    }

    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || file_name == "id_rsa"
        || file_name == "id_ed25519"
        || file_name == "id_ecdsa"
        || file_name == "id_dsa"
    {
        return true;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_z_entries() {
        let raw = " M .zshrc\0MM .config/nvim/init.lua\0A  .config/ghostty/config\0 D .bashrc.bak\0?? untracked.txt\0";
        let files = parse_porcelain_z(raw);
        assert_eq!(files.len(), 4);
        assert_eq!(files[0].path, ".zshrc");
        assert_eq!(files[0].index, ' ');
        assert_eq!(files[0].worktree, 'M');
        assert_eq!(files[1].index, 'M');
        assert_eq!(files[1].worktree, 'M');
        assert_eq!(files[2].index, 'A');
        assert!(files[2].is_staged());
        assert_eq!(files[3].worktree, 'D');
    }

    #[test]
    fn detects_sensitive_paths() {
        assert!(is_sensitive_path(".ssh/id_ed25519"));
        assert!(is_sensitive_path(".gnupg/private-keys-v1.d"));
        assert!(is_sensitive_path(".aws/credentials"));
        assert!(is_sensitive_path(".env"));
        assert!(is_sensitive_path("certs/server.pem"));
        assert!(is_sensitive_path("secrets/api.key"));
        assert!(!is_sensitive_path(".zshrc"));
        assert!(!is_sensitive_path(".config/nvim/init.lua"));
        assert!(!is_sensitive_path(".ssh/config"));
    }
}
