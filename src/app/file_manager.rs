use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};

use crate::app::text_input::TextInput;
use crate::config::{RecursiveSearch, RecursiveSearchScope, canonicalize_path};
use crate::git::GitRunner;
use crate::git::status::{TrackedIndex, WorkingFile, ignored_paths};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTrackStatus {
    TrackedClean,
    Modified,
    Staged,
    Untracked,
    Ignored,
    NestedGit,
}

impl FileTrackStatus {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::TrackedClean => "[✓]",
            Self::Modified => "[M]",
            Self::Staged => "[S]",
            Self::Untracked => "[ ]",
            Self::Ignored => "[I]",
            Self::NestedGit => "[git]",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FsEntry {
    pub name: String,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub status: FileTrackStatus,
}

#[derive(Debug, Clone)]
pub struct FileManagerState {
    pub work_tree: PathBuf,
    pub bare_repo: PathBuf,
    bare_repo_canonical: PathBuf,
    pub current_dir: PathBuf,
    pub show_hidden: bool,
    pub search_active: bool,
    pub search_query: TextInput,
    pub entries: Vec<FsEntry>,
    pub selected: usize,
    dir_stack: Vec<PathBuf>,
    dir_memory: HashMap<PathBuf, String>,
    pending_select_name: Option<String>,
}

impl FileManagerState {
    pub fn new(work_tree: PathBuf, bare_repo: PathBuf, show_hidden: bool) -> Self {
        let canonical_root = canonicalize_path(&work_tree).unwrap_or_else(|_| work_tree.clone());
        let bare_repo_canonical = canonicalize_path(&bare_repo).unwrap_or_else(|_| bare_repo.clone());
        Self {
            work_tree: work_tree.clone(),
            bare_repo,
            bare_repo_canonical,
            current_dir: work_tree,
            show_hidden,
            search_active: false,
            search_query: TextInput::default(),
            entries: Vec::new(),
            selected: 0,
            dir_stack: vec![canonical_root],
            dir_memory: HashMap::new(),
            pending_select_name: None,
        }
    }

    pub fn is_at_root(&self) -> bool {
        self.current_dir == self.work_tree
    }

    pub(super) fn pick_file(
        &self,
        backend: RecursiveSearch,
        scope: RecursiveSearchScope,
    ) -> Result<Option<PathBuf>> {
        let programs: &[&str] = match backend {
            RecursiveSearch::Auto => &["fzf", "sk"],
            RecursiveSearch::Fzf => &["fzf"],
            RecursiveSearch::Skim => &["sk"],
            RecursiveSearch::Disabled => return Ok(None),
        };
        let start = self.search_start(scope)?;
        let scope_label = match scope {
            RecursiveSearchScope::Root => "work-tree root",
            RecursiveSearchScope::Current => "current directory",
        };
        let header = format!("Recursive File Search · {scope_label} · Enter reveal · Esc back");
        let start_relative = start.strip_prefix(&self.work_tree)?;
        for &program in programs {
            let mut child = match Command::new(program)
                .args(["--read0", "--print0", "--layout=reverse"])
                .arg("--header")
                .arg(&header)
                .current_dir(start)
                .env_remove("FZF_DEFAULT_OPTS")
                .env_remove("FZF_DEFAULT_OPTS_FILE")
                .env_remove("SKIM_DEFAULT_OPTIONS")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
            {
                Ok(child) => child,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err).with_context(|| format!("Could not launch {program}")),
            };

            let stopped = AtomicBool::new(false);
            let input = child.stdin.take().expect("picker stdin is piped");
            let (output, written) = std::thread::scope(|scope| {
                let writer = scope
                    .spawn(|| self.write_search_paths(start, BufWriter::new(input), &stopped));
                let output = child.wait_with_output();
                stopped.store(true, Ordering::Relaxed);
                (output, writer.join().expect("file search writer panicked"))
            });
            let output = output.with_context(|| format!("Could not wait for {program}"))?;
            match output.status.code() {
                Some(1 | 130) => return Ok(None),
                Some(0) => {}
                _ => bail!("{program} exited with {}", output.status),
            }
            if let Err(err) = written
                && err.kind() != io::ErrorKind::BrokenPipe
            {
                return Err(err).context("Could not send file paths to the picker");
            }
            let selected = output.stdout.strip_suffix(&[0]).unwrap_or_default();
            if selected.is_empty() || selected.contains(&0) {
                bail!("{program} did not return a single file path");
            }
            let path = PathBuf::from(std::str::from_utf8(selected)?);
            if !path.starts_with(start_relative) {
                bail!("The selected file is outside the search directory");
            }
            return Ok(Some(path));
        }
        bail!(
            "Install {} to search recursively, or use / to filter this directory.",
            programs.join(" or ")
        )
    }

    fn search_start(&self, scope: RecursiveSearchScope) -> Result<&Path> {
        if scope == RecursiveSearchScope::Root || self.is_at_root() {
            return Ok(&self.work_tree);
        }

        let current = &self.current_dir;
        let relative = current.strip_prefix(&self.work_tree)?;
        let root = canonicalize_path(&self.work_tree)?;
        if !current.is_dir()
            || canonicalize_path(current)? != root.join(relative)
            || current
                .ancestors()
                .take_while(|path| *path != self.work_tree)
                .any(|path| {
                    !path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| self.can_search(path, name))
                })
        {
            bail!("The current directory is excluded from recursive search");
        }
        Ok(current)
    }

    fn can_search(&self, path: &Path, name: &str) -> bool {
        name != ".git"
            && (self.show_hidden || !name.starts_with('.'))
            && path != self.bare_repo
            && path != self.bare_repo_canonical
    }

    fn write_search_paths(
        &self,
        start: &Path,
        mut output: impl Write,
        stopped: &AtomicBool,
    ) -> io::Result<()> {
        let mut dirs = vec![start.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            if stopped.load(Ordering::Relaxed) {
                break;
            }
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if stopped.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let path = entry.path();
                // shortcut: skip non-UTF-8 names until the picker can round-trip their raw paths.
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if !self.can_search(&path, name) {
                    continue;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    dirs.push(path);
                } else if kind.is_file()
                    && let Ok(relative) = path.strip_prefix(&self.work_tree)
                    && let Some(relative) = relative.to_str()
                {
                    output.write_all(relative.as_bytes())?;
                    output.write_all(&[0])?;
                }
            }
        }
        output.flush()
    }

    pub(super) fn reveal_search_path(&mut self, relative: &Path) -> Result<()> {
        let mut path = self.work_tree.clone();
        let mut stack = vec![canonicalize_path(&path)?];
        let mut components = relative.components().peekable();
        while let Some(Component::Normal(name)) = components.next() {
            path.push(name);
            let kind = fs::symlink_metadata(&path)?.file_type();
            if !name
                .to_str()
                .is_some_and(|name| self.can_search(&path, name))
            {
                break;
            }
            if components.peek().is_none() && kind.is_file() {
                self.current_dir = path
                    .parent()
                    .expect("file is below work tree")
                    .to_path_buf();
                self.dir_stack = stack;
                self.search_query.clear();
                self.search_active = false;
                self.selected = 0;
                self.pending_select_name = name.to_str().map(str::to_owned);
                return Ok(());
            }
            if !kind.is_dir() {
                break;
            }
            let canonical = canonicalize_path(&path)?;
            if canonical != stack.last().expect("stack starts at work tree").join(name) {
                break;
            }
            stack.push(canonical);
        }
        bail!("The selected file is no longer available in the work tree")
    }

    pub fn refresh(
        &mut self,
        runner: &GitRunner,
        tracked: &TrackedIndex,
        working_files: &[WorkingFile],
    ) {
        let target_name = self
            .pending_select_name
            .take()
            .or_else(|| self.selected_entry().map(|e| e.name.clone()));

        let working_map: HashMap<&str, &WorkingFile> = working_files
            .iter()
            .map(|wf| (wf.path.as_str(), wf))
            .collect();

        let mut modified_dirs: HashSet<String> = HashSet::new();
        let mut staged_dirs: HashSet<String> = HashSet::new();
        for wf in working_files {
            let mut p = Path::new(&wf.path);
            while let Some(parent) = p.parent() {
                let s = parent.to_string_lossy();
                if s.is_empty() {
                    break;
                }
                if wf.has_unstaged() {
                    modified_dirs.insert(s.to_string());
                } else if wf.is_staged() {
                    staged_dirs.insert(s.to_string());
                }
                p = parent;
            }
        }

        let query = self.search_query.as_str().to_ascii_lowercase();
        let mut raw_entries: Vec<(String, String, PathBuf, bool, bool, Option<String>)> =
            Vec::new();

        if let Ok(read_dir) = fs::read_dir(&self.current_dir) {
            for item in read_dir.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                if name == "." || name == ".." {
                    continue;
                }
                if !self.show_hidden && name.starts_with('.') {
                    continue;
                }
                if !query.is_empty() && !name.to_ascii_lowercase().contains(&query) {
                    continue;
                }

                let abs_path = item.path();
                if abs_path == self.bare_repo || abs_path == self.bare_repo_canonical {
                    continue;
                }

                let sym_meta = match fs::symlink_metadata(&abs_path) {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let is_symlink = sym_meta.file_type().is_symlink();
                if is_symlink
                    && canonicalize_path(&abs_path).is_ok_and(|c| c == self.bare_repo_canonical)
                {
                    continue;
                }

                let rel_path = match abs_path.strip_prefix(&self.work_tree) {
                    Ok(r) => r.to_string_lossy().replace('\\', "/"),
                    Err(_) => continue,
                };

                let symlink_target = if is_symlink {
                    fs::read_link(&abs_path)
                        .ok()
                        .map(|t| t.display().to_string())
                } else {
                    None
                };

                // Symlink metadata alone doesn't tell whether the target is a directory; fall back safely on broken links.
                let is_dir = if is_symlink {
                    fs::metadata(&abs_path).map(|m| m.is_dir()).unwrap_or(false)
                } else {
                    sym_meta.is_dir()
                };

                raw_entries.push((
                    name,
                    rel_path,
                    abs_path,
                    is_dir,
                    is_symlink,
                    symlink_target,
                ));
            }
        }

        // Only query git check-ignore for entries whose status isn't already known from the tracked index.
        let ignore_candidates: Vec<String> = raw_entries
            .iter()
            .filter(|(_, rel, abs, is_dir, ..)| {
                if *is_dir {
                    !abs.join(".git").exists()
                        && !modified_dirs.contains(rel)
                        && !staged_dirs.contains(rel)
                        && !tracked.contains_dir(rel)
                } else {
                    !working_map.contains_key(rel.as_str()) && !tracked.contains_file(rel)
                }
            })
            .map(|(_, rel, ..)| rel.clone())
            .collect();
        let ignored = ignored_paths(runner, &ignore_candidates);

        let mut entries: Vec<FsEntry> = raw_entries
            .into_iter()
            .map(|(name, rel_path, abs_path, is_dir, is_symlink, symlink_target)| {
                let status = if is_dir && abs_path.join(".git").exists() {
                    FileTrackStatus::NestedGit
                } else if let Some(wf) = working_map.get(rel_path.as_str()) {
                    if wf.has_unstaged() {
                        FileTrackStatus::Modified
                    } else if wf.is_staged() {
                        FileTrackStatus::Staged
                    } else {
                        FileTrackStatus::TrackedClean
                    }
                } else if is_dir {
                    if modified_dirs.contains(&rel_path) {
                        FileTrackStatus::Modified
                    } else if staged_dirs.contains(&rel_path) {
                        FileTrackStatus::Staged
                    } else if tracked.contains_dir(&rel_path) {
                        FileTrackStatus::TrackedClean
                    } else if ignored.contains(&rel_path) {
                        FileTrackStatus::Ignored
                    } else {
                        FileTrackStatus::Untracked
                    }
                } else if tracked.contains_file(&rel_path) {
                    FileTrackStatus::TrackedClean
                } else if ignored.contains(&rel_path) {
                    FileTrackStatus::Ignored
                } else {
                    FileTrackStatus::Untracked
                };

                FsEntry {
                    name,
                    rel_path,
                    abs_path,
                    is_dir,
                    is_symlink,
                    symlink_target,
                    status,
                }
            })
            .collect();

        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });

        self.entries = entries;

        if let Some(target) = target_name
            && let Some(pos) = self.entries.iter().position(|e| e.name == target)
        {
            self.selected = pos;
            return;
        }
        if self.entries.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.entries.len() {
            self.selected = self.entries.len() - 1;
        }
    }

    pub fn selected_entry(&self) -> Option<&FsEntry> {
        self.entries.get(self.selected)
    }

    pub fn move_down(&mut self) {
        if !self.entries.is_empty() && self.selected + 1 < self.entries.len() {
            self.selected += 1;
        }
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn move_top(&mut self) {
        self.selected = 0;
    }

    pub fn move_bottom(&mut self) {
        if !self.entries.is_empty() {
            self.selected = self.entries.len() - 1;
        }
    }

    pub fn enter_selected_dir(&mut self) -> Result<bool, String> {
        let Some(entry) = self.selected_entry().cloned() else {
            return Ok(false);
        };
        if !entry.is_dir {
            return Ok(false);
        }

        let target_canonical =
            canonicalize_path(&entry.abs_path).unwrap_or_else(|_| entry.abs_path.clone());
        if self.dir_stack.contains(&target_canonical) {
            return Err(format!(
                "Symlink loop prevented: '{}' points to an ancestor directory.",
                entry.name
            ));
        }

        self.dir_memory
            .insert(self.current_dir.clone(), entry.name.clone());

        self.current_dir = entry.abs_path;
        self.dir_stack.push(target_canonical);
        self.search_query.clear();
        self.search_active = false;
        self.selected = 0;
        self.pending_select_name = self.dir_memory.get(&self.current_dir).cloned();
        Ok(true)
    }

    pub fn go_parent(&mut self) -> bool {
        if self.is_at_root() {
            return false;
        }
        if let Some(parent) = self.current_dir.parent() {
            let parent_buf = parent.to_path_buf();
            if parent_buf.starts_with(&self.work_tree) {
                if let Some(sel) = self.selected_entry() {
                    self.dir_memory
                        .insert(self.current_dir.clone(), sel.name.clone());
                }
                let left_dir_name = self
                    .current_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());

                self.current_dir = parent_buf;
                if self.dir_stack.len() > 1 {
                    self.dir_stack.pop();
                }
                self.search_query.clear();
                self.search_active = false;
                self.selected = 0;
                self.pending_select_name = self
                    .dir_memory
                    .get(&self.current_dir)
                    .cloned()
                    .or(left_dir_name);
                return true;
            }
        }
        false
    }

    pub fn go_root(&mut self) -> bool {
        if self.is_at_root() {
            return false;
        }
        if let Some(sel) = self.selected_entry() {
            self.dir_memory
                .insert(self.current_dir.clone(), sel.name.clone());
        }
        self.current_dir = self.work_tree.clone();
        self.dir_stack.truncate(1);
        self.search_query.clear();
        self.search_active = false;
        self.selected = 0;
        self.pending_select_name = self.dir_memory.get(&self.current_dir).cloned();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn recursive_search_lists_and_reveals_files_inside_the_work_tree() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("home");
        let bare = root.join("repo");
        let target = Path::new("nested/sub/init config.lua");
        for file in [
            target,
            Path::new(".hidden/init.lua"),
            Path::new("nested/.git/HEAD"),
            Path::new("repo/HEAD"),
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(temp.path(), root.join("loop")).unwrap();

        let mut manager = FileManagerState::new(root.clone(), bare, false);
        let mut paths = Vec::new();
        manager
            .write_search_paths(&root, &mut paths, &AtomicBool::new(false))
            .unwrap();
        let only_path = paths.strip_suffix(&[0]).unwrap();
        assert_eq!(Path::new(std::str::from_utf8(only_path).unwrap()), target);
        assert!(manager.reveal_search_path(Path::new("../outside")).is_err());
        #[cfg(unix)]
        assert!(
            manager
                .reveal_search_path(Path::new("loop/home/nested/sub/init config.lua"))
                .is_err()
        );
        assert!(manager.reveal_search_path(Path::new("repo/HEAD")).is_err());

        manager.show_hidden = true;
        paths.clear();
        manager
            .write_search_paths(&root, &mut paths, &AtomicBool::new(false))
            .unwrap();
        let paths: Vec<_> = paths
            .split(|&byte| byte == 0)
            .filter(|p| !p.is_empty())
            .map(|p| Path::new(std::str::from_utf8(p).unwrap()))
            .collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.contains(&Path::new(".hidden/init.lua")));

        manager.search_query = TextInput::from("old filter");
        manager.reveal_search_path(target).unwrap();
        assert_eq!(manager.current_dir, root.join("nested/sub"));
        assert!(manager.search_query.is_empty());
        let runner = GitRunner::new(manager.bare_repo.clone(), root.clone());
        manager.refresh(&runner, &TrackedIndex::default(), &[]);
        assert_eq!(
            manager.selected_entry().unwrap().abs_path,
            root.join(target)
        );
        assert_eq!(
            manager.search_start(RecursiveSearchScope::Root).unwrap(),
            root
        );
        let start = manager.search_start(RecursiveSearchScope::Current).unwrap();
        assert_eq!(start, root.join("nested/sub"));
        let mut scoped_paths = Vec::new();
        manager
            .write_search_paths(start, &mut scoped_paths, &AtomicBool::new(false))
            .unwrap();
        let scoped_path = scoped_paths.strip_suffix(&[0]).unwrap();
        assert_eq!(Path::new(std::str::from_utf8(scoped_path).unwrap()), target);
        #[cfg(unix)]
        {
            let mut linked = manager.clone();
            linked.current_dir = root.join("loop");
            assert!(linked.search_start(RecursiveSearchScope::Current).is_err());
        }
        assert!(manager.go_parent());
        assert_eq!(manager.current_dir, root.join("nested"));
        assert!(manager.go_parent());
        assert!(manager.is_at_root());
    }

    #[test]
    fn enforces_work_tree_boundary_and_hides_bare_repo_and_dotdot() {
        let dir = tempdir().unwrap();
        let wt = canonicalize_path(dir.path()).unwrap();
        let bare = wt.join(".dotfiles");
        fs::create_dir_all(&bare).unwrap();
        let sub = wt.join(".config");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("starship.toml"), "format = '$all'\n").unwrap();

        let runner = GitRunner::new(bare.clone(), wt.clone());
        let mut fm = FileManagerState::new(wt.clone(), bare.clone(), true);
        fm.refresh(&runner, &TrackedIndex::default(), &[]);

        // Must never contain ".." and must hide ".dotfiles"
        assert!(fm.entries.iter().all(|e| e.name != ".."));
        assert!(fm.entries.iter().all(|e| e.name != ".dotfiles"));
        assert!(fm.entries.iter().any(|e| e.name == ".config"));

        // Boundary lock: cannot go above root
        assert!(fm.is_at_root());
        assert!(!fm.go_parent());
        assert_eq!(fm.current_dir, wt);

        // Enter .config then return to root, then locked again
        assert!(fm.enter_selected_dir().unwrap());
        assert_eq!(fm.current_dir, sub);
        assert!(fm.go_parent());
        assert_eq!(fm.current_dir, wt);
        assert!(!fm.go_parent());
    }

    #[test]
    fn remembers_selected_position_when_returning_to_previous_directory() {
        let dir = tempdir().unwrap();
        let wt = canonicalize_path(dir.path()).unwrap();
        let bare = wt.join(".dotfiles");
        fs::create_dir_all(&bare).unwrap();
        fs::create_dir_all(wt.join("alpha")).unwrap();
        fs::create_dir_all(wt.join("beta")).unwrap();
        fs::create_dir_all(wt.join("gamma/sub1")).unwrap();
        fs::create_dir_all(wt.join("gamma/sub2")).unwrap();

        let runner = GitRunner::new(bare.clone(), wt.clone());
        let mut fm = FileManagerState::new(wt.clone(), bare, true);
        fm.refresh(&runner, &TrackedIndex::default(), &[]);

        // Move to `gamma` (index 2) and enter it
        fm.move_down();
        fm.move_down();
        assert_eq!(fm.selected_entry().unwrap().name, "gamma");
        assert!(fm.enter_selected_dir().unwrap());
        fm.refresh(&runner, &TrackedIndex::default(), &[]);

        // Inside `gamma`, select `sub2` (index 1) and enter it
        fm.move_down();
        assert_eq!(fm.selected_entry().unwrap().name, "sub2");
        assert!(fm.enter_selected_dir().unwrap());
        fm.refresh(&runner, &TrackedIndex::default(), &[]);

        // Go back to `gamma` -> cursor must land on `sub2` (index 1), not index 0
        assert!(fm.go_parent());
        fm.refresh(&runner, &TrackedIndex::default(), &[]);
        assert_eq!(fm.selected_entry().unwrap().name, "sub2");

        // Go back to root -> cursor must land on `gamma` (index 2), not `alpha`
        assert!(fm.go_parent());
        fm.refresh(&runner, &TrackedIndex::default(), &[]);
        assert_eq!(fm.selected_entry().unwrap().name, "gamma");

        // Re-enter `gamma` -> remembers `sub2`
        assert!(fm.enter_selected_dir().unwrap());
        fm.refresh(&runner, &TrackedIndex::default(), &[]);
        assert_eq!(fm.selected_entry().unwrap().name, "sub2");
    }
}
