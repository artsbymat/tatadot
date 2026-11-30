use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::git::branch::{self, BranchInfo};
use crate::git::commit::{self, CommitEntry, StashEntry};
use crate::git::diff::{self, DiffContent};
use crate::git::status::{self, TrackedIndex, WorkingFile};
use crate::git::{GitRunner, remote};

pub const AUTO_REFRESH_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteOp {
    Fetch,
    Pull,
    Push,
}

impl RemoteOp {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fetch => "Fetching remotes...",
            Self::Pull => "Pulling changes...",
            Self::Push => "Pushing branch...",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RemoteJobResult {
    pub op: RemoteOp,
    pub result: Result<String, String>,
}

pub struct RemoteWorker {
    tx: Sender<RemoteJobResult>,
    rx: Receiver<RemoteJobResult>,
    pub busy: Option<RemoteOp>,
}

impl RemoteWorker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx, busy: None }
    }

    pub fn spawn(&mut self, op: RemoteOp, runner: GitRunner) -> bool {
        if self.busy.is_some() {
            return false;
        }
        self.busy = Some(op);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = match op {
                RemoteOp::Fetch => remote::fetch_all(&runner),
                RemoteOp::Pull => remote::pull(&runner),
                RemoteOp::Push => remote::push(&runner),
            };
            let _ = tx.send(RemoteJobResult {
                op,
                result: res.map_err(|e| e.to_string()),
            });
        });
        true
    }

    pub fn poll(&mut self) -> Option<RemoteJobResult> {
        match self.rx.try_recv() {
            Ok(done) => {
                self.busy = None;
                Some(done)
            }
            Err(_) => None,
        }
    }
}

impl Default for RemoteWorker {
    fn default() -> Self {
        Self::new()
    }
}

/// Snapshot collected asynchronously in a background thread so Working Directory,
/// Diff, Branches, and Commits update live without blocking TUI input.
#[derive(Debug, Clone)]
pub struct RepoSnapshot {
    pub current_branch: String,
    pub is_unborn: bool,
    pub remote_name: Option<String>,
    pub tracked_index: TrackedIndex,
    pub working_files: Vec<WorkingFile>,
    pub branches: Vec<BranchInfo>,
    pub commits: Vec<CommitEntry>,
    pub stashes: Vec<StashEntry>,
    pub working_diff: Option<(String, DiffContent)>,
}

impl RepoSnapshot {
    pub fn collect(
        runner: &GitRunner,
        commit_limit: usize,
        selected_working_path: Option<&str>,
    ) -> Self {
        Self::collect_inner(runner, commit_limit, selected_working_path, true)
    }

    pub(crate) fn collect_without_diff(runner: &GitRunner, commit_limit: usize) -> Self {
        Self::collect_inner(runner, commit_limit, None, false)
    }

    fn collect_inner(
        runner: &GitRunner,
        commit_limit: usize,
        selected_working_path: Option<&str>,
        include_diff: bool,
    ) -> Self {
        let (current_branch, is_unborn) = runner.current_branch();
        let remote_name = remote::origin_name(runner);
        let tracked_index = status::tracked_index(runner).unwrap_or_default();
        let working_files = status::status_files(runner).unwrap_or_default();
        let branches =
            branch::list_branches_with_state(runner, &current_branch, is_unborn).unwrap_or_default();
        let commits =
            commit::list_commits_with_state(runner, commit_limit, is_unborn).unwrap_or_default();
        let stashes = commit::list_stashes(runner).unwrap_or_default();

        let working_diff = if include_diff {
            selected_working_path
                .and_then(|p| working_files.iter().find(|wf| wf.path == p))
                .or_else(|| working_files.first())
                .and_then(|wf| {
                    diff::diff_working_file(runner, wf)
                        .ok()
                        .map(|d| (wf.path.clone(), d))
                })
        } else {
            None
        };

        Self {
            current_branch,
            is_unborn,
            remote_name,
            tracked_index,
            working_files,
            branches,
            commits,
            stashes,
            working_diff,
        }
    }
}

pub struct RefreshWorker {
    tx: Sender<RepoSnapshot>,
    rx: Receiver<RepoSnapshot>,
    pub busy: bool,
    last_spawn: Instant,
}

impl RefreshWorker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            busy: false,
            last_spawn: Instant::now(),
        }
    }

    pub fn should_poll(&self) -> bool {
        !self.busy && self.last_spawn.elapsed() >= AUTO_REFRESH_INTERVAL
    }

    pub fn spawn(
        &mut self,
        runner: GitRunner,
        commit_limit: usize,
        selected_working_path: Option<String>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.last_spawn = Instant::now();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let snap =
                RepoSnapshot::collect(&runner, commit_limit, selected_working_path.as_deref());
            let _ = tx.send(snap);
        });
    }

    pub fn mark_synced(&mut self) {
        self.last_spawn = Instant::now();
    }

    pub fn poll(&mut self) -> Option<RepoSnapshot> {
        let mut latest = None;
        while let Ok(snap) = self.rx.try_recv() {
            latest = Some(snap);
        }
        if latest.is_some() {
            self.busy = false;
        }
        latest
    }
}

impl Default for RefreshWorker {
    fn default() -> Self {
        Self::new()
    }
}

/// Best-effort clipboard copy using wl-copy / xclip / xsel on Linux.
pub fn copy_to_clipboard(text: &str) -> bool {
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];

    for (bin, args) in candidates {
        if let Ok(mut child) = Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            && let Some(mut stdin) = child.stdin.take()
            && stdin.write_all(text.as_bytes()).is_ok()
        {
            drop(stdin);
            if let Ok(status) = child.wait()
                && status.success()
            {
                return true;
            }
        }
    }
    false
}
