use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use crate::config::{Config, RepoEntry, canonicalize_path, resolve_path_against};
use crate::git::GitRunner;

#[derive(Debug, Clone)]
pub struct GitIdentity {
    pub name: String,
    pub email: String,
    pub name_from_override: bool,
    pub email_from_override: bool,
}

#[derive(Debug, Clone)]
pub struct InitOptions {
    pub repo: PathBuf,
    pub work_tree: PathBuf,
    pub branch: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub remote: Option<String>,
    pub project: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InitSummary {
    pub entry: RepoEntry,
    pub branch: String,
    pub branch_auto_detected: bool,
    pub identity: GitIdentity,
    pub remote_added: Option<String>,
    pub exclude_updated: bool,
}

#[derive(Debug, Clone)]
pub struct CloneOptions {
    pub url: String,
    pub repo: PathBuf,
    pub work_tree: PathBuf,
    pub branch: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub project: Option<String>,
    pub backup_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct CloneSummary {
    pub entry: RepoEntry,
    pub branch: String,
    pub created_from_branch: Option<String>,
    pub available_branches: Vec<String>,
    pub identity: GitIdentity,
    pub backed_up_files: Vec<PathBuf>,
    pub backup_dir: Option<PathBuf>,
}

/// Detect a device-based default branch name like `<os>-<hostname>` (never `main`/`master`).
pub fn detect_device_branch_name() -> String {
    let os_id = read_os_release_id();
    let hostname = read_hostname();

    let combined = match (os_id, hostname) {
        (Some(os), Some(host)) => format!("{os}-{host}"),
        (None, Some(host)) => host,
        (Some(os), None) => format!("{os}-device"),
        (None, None) => "local-device".to_string(),
    };

    normalize_branch_slug(&combined)
}

pub fn normalize_branch_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let cleaned = slug.trim_matches(|c| c == '-' || c == '.').to_string();
    if cleaned.is_empty() || cleaned == "main" || cleaned == "master" {
        "local-device".to_string()
    } else {
        cleaned
    }
}

fn read_os_release_id() -> Option<String> {
    let content = fs::read_to_string("/etc/os-release").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("ID=") {
            let val = rest.trim().trim_matches('"').trim_matches('\'');
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn read_hostname() -> Option<String> {
    if let Ok(h) = fs::read_to_string("/etc/hostname") {
        let trimmed = h.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Ok(out) = Command::new("hostname").stdin(Stdio::null()).output()
        && out.status.success() {
            let h = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !h.is_empty() {
                return Some(h);
            }
        }
    None
}

fn read_global_git_config(key: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["config", "--get", key])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if val.is_empty() { None } else { Some(val) }
}

pub fn resolve_git_identity(
    name_override: Option<&str>,
    email_override: Option<&str>,
) -> Result<GitIdentity> {
    let (name, name_from_override) = match name_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => (n.to_string(), true),
        None => match read_global_git_config("user.name") {
            Some(n) => (n, false),
            None => bail!(
                "Git user.name is not configured.\nProvide it with `-n \"Your Name\"` or configure globally:\n  git config --global user.name \"Your Name\""
            ),
        },
    };

    let (email, email_from_override) =
        match email_override.map(str::trim).filter(|s| !s.is_empty()) {
            Some(e) => (e.to_string(), true),
            None => match read_global_git_config("user.email") {
                Some(e) => (e, false),
                None => bail!(
                    "Git user.email is not configured.\nProvide it with `-e \"you@example.com\"` or configure globally:\n  git config --global user.email \"you@example.com\""
                ),
            },
        };

    Ok(GitIdentity {
        name,
        email,
        name_from_override,
        email_from_override,
    })
}

/// Write relative bare repo path (when inside work-tree) and `.dotfiles-backup` to `<bare_repo>/info/exclude`.
pub fn ensure_info_exclude(bare_repo: &Path, work_tree: &Path) -> Result<bool> {
    let info_dir = bare_repo.join("info");
    fs::create_dir_all(&info_dir)
        .with_context(|| format!("Failed to create {}", info_dir.display()))?;
    let exclude_file = info_dir.join("exclude");

    let existing = fs::read_to_string(&exclude_file).unwrap_or_default();
    let existing_lines: Vec<&str> = existing.lines().map(str::trim).collect();

    let mut to_add: Vec<String> = Vec::new();
    if let Ok(rel) = bare_repo.strip_prefix(work_tree) {
        let normalized = rel.to_string_lossy().replace('\\', "/");
        let plain = normalized.trim_matches('/').to_string();
        let entry = format!("/{plain}");
        if !plain.is_empty()
            && !existing_lines.contains(&entry.as_str())
            && !existing_lines.contains(&plain.as_str())
        {
            to_add.push(entry);
        }
    }

    let backup_entry = "/.dotfiles-backup";
    if !existing_lines.contains(&backup_entry) && !existing_lines.contains(&".dotfiles-backup") {
        to_add.push(backup_entry.to_string());
    }

    if to_add.is_empty() {
        return Ok(false);
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&exclude_file)
        .with_context(|| format!("Failed to open {}", exclude_file.display()))?;

    if !existing.is_empty() && !existing.ends_with('\n') {
        writeln!(file)?;
    }
    for line in &to_add {
        writeln!(file, "{line}")?;
    }
    Ok(true)
}

pub fn init_bare_repo(opts: InitOptions, config: &mut Config) -> Result<InitSummary> {
    let identity = resolve_git_identity(opts.name.as_deref(), opts.email.as_deref())?;

    let work_tree = canonicalize_path(&opts.work_tree).with_context(|| {
        format!(
            "Work-tree directory '{}' does not exist",
            opts.work_tree.display()
        )
    })?;
    if !work_tree.is_dir() {
        bail!("Work-tree '{}' is not a directory.", work_tree.display());
    }

    let bare_repo = resolve_path_against(&work_tree, &opts.repo);
    if bare_repo.exists() {
        bail!(
            "Target bare repository path '{}' already exists. Remove it or launch TUI with `tatadot -r {} {}`.",
            bare_repo.display(),
            bare_repo.display(),
            work_tree.display()
        );
    }

    let (branch, branch_auto_detected) = match opts.branch.as_deref().map(str::trim) {
        Some(b) if !b.is_empty() => (b.to_string(), false),
        _ => (detect_device_branch_name(), true),
    };

    if let Some(parent) = bare_repo.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create parent directory {}", parent.display()))?;
    }

    let init_out = Command::new("git")
        .args(["init", "--bare", "--initial-branch", &branch])
        .arg(&bare_repo)
        .stdin(Stdio::null())
        .output()
        .context("Failed to run `git init --bare`")?;
    if !init_out.status.success() {
        bail!(
            "git init --bare failed: {}",
            String::from_utf8_lossy(&init_out.stderr).trim()
        );
    }

    let bare_canonical = canonicalize_path(&bare_repo).unwrap_or(bare_repo);
    let runner = GitRunner::new(bare_canonical.clone(), work_tree.clone());

    // Required local config: hide untracked files
    runner.run(&["config", "--local", "status.showUntrackedFiles", "no"])?;

    if identity.name_from_override {
        runner.run(&["config", "--local", "user.name", &identity.name])?;
    }
    if identity.email_from_override {
        runner.run(&["config", "--local", "user.email", &identity.email])?;
    }

    let exclude_updated = ensure_info_exclude(&bare_canonical, &work_tree)?;

    let mut remote_added = None;
    if let Some(url) = opts.remote.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        runner.run(&["remote", "add", "origin", url])?;
        runner.run(&[
            "config",
            "--local",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ])?;
        remote_added = Some(url.to_string());
    }

    let project_name = match opts.project.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => config.derive_project_name(&work_tree, &bare_canonical),
    };

    let entry = config.upsert_repo(RepoEntry {
        name: project_name,
        work_tree,
        bare_repo: bare_canonical,
        default_branch: Some(branch.clone()),
        branch_hooks: Default::default(),
    });
    config.save()?;

    Ok(InitSummary {
        entry,
        branch,
        branch_auto_detected,
        identity,
        remote_added,
        exclude_updated,
    })
}

pub fn clone_bare_repo(opts: CloneOptions, config: &mut Config) -> Result<CloneSummary> {
    let identity = resolve_git_identity(opts.name.as_deref(), opts.email.as_deref())?;

    if !opts.work_tree.exists() {
        fs::create_dir_all(&opts.work_tree).with_context(|| {
            format!(
                "Failed to create work-tree directory {}",
                opts.work_tree.display()
            )
        })?;
    }
    let work_tree = canonicalize_path(&opts.work_tree).with_context(|| {
        format!(
            "Work-tree directory '{}' could not be resolved",
            opts.work_tree.display()
        )
    })?;
    let bare_repo = resolve_path_against(&work_tree, &opts.repo);
    if bare_repo.exists() {
        bail!(
            "Destination bare repository '{}' already exists.",
            bare_repo.display()
        );
    }

    if let Some(parent) = bare_repo.parent() {
        fs::create_dir_all(parent)?;
    }

    // Stream git clone progress directly to the terminal and allow interactive auth prompts.
    let status = Command::new("git")
        .args(["clone", "--bare", "--progress", &opts.url])
        .arg(&bare_repo)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .context("Failed to execute `git clone --bare`")?;
    if !status.success() {
        bail!(
            "git clone --bare failed ({})",
            status.code().map_or_else(
                || "terminated by signal".to_string(),
                |code| format!("exit code {code}")
            )
        );
    }

    let bare_canonical = canonicalize_path(&bare_repo).unwrap_or(bare_repo);
    let runner = GitRunner::new(bare_canonical.clone(), work_tree.clone());

    // Required config + remote tracking refspec so origin/* and ahead/behind work on bare repo
    runner.run(&["config", "--local", "status.showUntrackedFiles", "no"])?;
    runner.run(&[
        "config",
        "--local",
        "remote.origin.fetch",
        "+refs/heads/*:refs/remotes/origin/*",
    ])?;

    if identity.name_from_override {
        runner.run(&["config", "--local", "user.name", &identity.name])?;
    }
    if identity.email_from_override {
        runner.run(&["config", "--local", "user.email", &identity.email])?;
    }

    let _ = runner.run_raw(&["fetch", "origin"]);
    ensure_info_exclude(&bare_canonical, &work_tree)?;

    let available_branches = list_local_head_names(&runner);
    let (default_branch, is_unborn) = runner.current_branch();

    let requested_branch = opts
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    // Decide checkout strategy:
    // 1. Existing local branch -> `git checkout -f <branch>`
    // 2. Existing origin/<branch> -> `git checkout -f -b <branch> --track origin/<branch>`
    // 3. New device branch not yet on remote -> `git checkout -f -b <branch> <default_branch>`
    // 4. No `-b` passed -> `git checkout -f <default_branch>` (explicitly populates bare index + work-tree!)
    enum CheckoutPlan {
        EmptyRepo(String),
        ExistingLocal(String),
        TrackRemote(String),
        NewFromDefault { new_branch: String, base: String },
    }

    let plan = if is_unborn {
        let target = requested_branch.unwrap_or_else(|| default_branch.clone());
        CheckoutPlan::EmptyRepo(target)
    } else if let Some(req) = requested_branch {
        let local_ref = format!("refs/heads/{req}");
        let remote_ref = format!("refs/remotes/origin/{req}");
        if ref_exists(&runner, &local_ref) {
            CheckoutPlan::ExistingLocal(req)
        } else if ref_exists(&runner, &remote_ref) {
            CheckoutPlan::TrackRemote(req)
        } else {
            CheckoutPlan::NewFromDefault {
                new_branch: req,
                base: default_branch.clone(),
            }
        }
    } else {
        CheckoutPlan::ExistingLocal(default_branch.clone())
    };

    let mut backed_up_files = Vec::new();
    let mut used_backup_dir = None;
    let mut created_from_branch = None;

    if let CheckoutPlan::EmptyRepo(target) = &plan {
        let _ = runner.run_bare_raw(&["symbolic-ref", "HEAD", &format!("refs/heads/{target}")]);
    } else {
        let (tree_ref, checkout_args, ctx_msg) = match &plan {
            CheckoutPlan::ExistingLocal(br) => (
                br.clone(),
                vec!["checkout".into(), "-f".into(), br.clone()],
                format!("git checkout failed for branch '{br}'"),
            ),
            CheckoutPlan::TrackRemote(br) => {
                let remote_ref = format!("origin/{br}");
                (
                    remote_ref.clone(),
                    vec![
                        "checkout".into(),
                        "-f".into(),
                        "-b".into(),
                        br.clone(),
                        "--track".into(),
                        remote_ref.clone(),
                    ],
                    format!("git checkout failed for remote branch '{remote_ref}'"),
                )
            }
            CheckoutPlan::NewFromDefault { new_branch, base } => {
                created_from_branch = Some(base.clone());
                (
                    base.clone(),
                    vec![
                        "checkout".into(),
                        "-f".into(),
                        "-b".into(),
                        new_branch.clone(),
                        base.clone(),
                    ],
                    format!("git checkout failed creating branch '{new_branch}' from '{base}'"),
                )
            }
            CheckoutPlan::EmptyRepo(_) => unreachable!(),
        };

        back_up_tree_conflicts(
            &runner,
            &tree_ref,
            &work_tree,
            opts.backup_dir.as_deref(),
            &mut backed_up_files,
            &mut used_backup_dir,
        )?;
        let arg_refs: Vec<&str> = checkout_args.iter().map(String::as_str).collect();
        runner.run(&arg_refs).with_context(|| ctx_msg)?;
    }

    let (active_branch, _) = runner.current_branch();

    // Ensure upstream tracking is set if origin/<branch> exists
    let origin_ref = format!("refs/remotes/origin/{active_branch}");
    if ref_exists(&runner, &origin_ref) {
        let _ = runner.run_bare_raw(&[
            "branch",
            "--set-upstream-to",
            &format!("origin/{active_branch}"),
            &active_branch,
        ]);
    }

    let project_name = match opts.project.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => config.derive_project_name(&work_tree, &bare_canonical),
    };

    let entry = config.upsert_repo(RepoEntry {
        name: project_name,
        work_tree,
        bare_repo: bare_canonical,
        default_branch: Some(active_branch.clone()),
        branch_hooks: Default::default(),
    });
    config.save()?;

    Ok(CloneSummary {
        entry,
        branch: active_branch,
        created_from_branch,
        available_branches,
        identity,
        backed_up_files,
        backup_dir: used_backup_dir,
    })
}

fn ref_exists(runner: &GitRunner, full_ref: &str) -> bool {
    runner
        .run_bare_raw(&["show-ref", "--verify", "--quiet", full_ref])
        .map(|o| o.success())
        .unwrap_or(false)
}

fn list_local_head_names(runner: &GitRunner) -> Vec<String> {
    let Ok(out) = runner.run_bare_raw(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
    else {
        return Vec::new();
    };
    if !out.success() {
        return Vec::new();
    }
    out.stdout
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Inspect the exact files in `tree_ref` via `git ls-tree` and move any pre-existing
/// conflicting files in `work_tree` to a timestamped backup directory before checkout.
fn back_up_tree_conflicts(
    runner: &GitRunner,
    tree_ref: &str,
    work_tree: &Path,
    custom_backup_dir: Option<&Path>,
    backed_up_files: &mut Vec<PathBuf>,
    used_backup_dir: &mut Option<PathBuf>,
) -> Result<()> {
    let out = runner.run_bare_raw(&["ls-tree", "-r", "--name-only", "-z", tree_ref])?;
    if !out.success() {
        return Ok(());
    }

    let conflicts: Vec<PathBuf> = out
        .stdout
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .filter(|rel| {
            let src = work_tree.join(rel);
            src.exists() || src.symlink_metadata().is_ok()
        })
        .collect();

    if conflicts.is_empty() {
        return Ok(());
    }

    let backup_root = match custom_backup_dir {
        Some(custom) => resolve_path_against(work_tree, custom),
        None => {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            work_tree.join(".dotfiles-backup").join(ts.to_string())
        }
    };
    fs::create_dir_all(&backup_root)
        .with_context(|| format!("Failed to create backup directory {}", backup_root.display()))?;

    for rel in conflicts {
        let src = work_tree.join(&rel);
        if src.exists() || src.symlink_metadata().is_ok() {
            let dst = backup_root.join(&rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            move_file_safe(&src, &dst).with_context(|| {
                format!(
                    "Failed to back up conflicting file '{}' to '{}'",
                    src.display(),
                    dst.display()
                )
            })?;
            backed_up_files.push(rel);
        }
    }

    *used_backup_dir = Some(backup_root);
    Ok(())
}

fn move_file_safe(src: &Path, dst: &Path) -> Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(src, dst)?;
            fs::remove_file(src)?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_branch_names_and_avoids_main_master() {
        assert_eq!(normalize_branch_slug("CachyOS-Lenovo"), "cachyos-lenovo");
        assert_eq!(normalize_branch_slug("Arch Linux / ThinkPad"), "arch-linux-thinkpad");
        assert_eq!(normalize_branch_slug("main"), "local-device");
        assert_eq!(normalize_branch_slug("master"), "local-device");
        assert_eq!(normalize_branch_slug("   "), "local-device");
    }
}
