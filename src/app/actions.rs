use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result as AnyResult, ensure};

use crate::config::SwitchHooks;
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

pub enum SwitchUpdate {
    Stage(&'static str),
    CheckedOut,
    Output(String),
    Finished(AnyResult<()>),
}

pub fn switch_with_hooks(
    runner: &GitRunner,
    target: &str,
    hooks: &SwitchHooks,
    updates: &SyncSender<SwitchUpdate>,
) -> AnyResult<()> {
    let source = runner.run_bare_raw(&["symbolic-ref", "--quiet", "HEAD"])?;
    let source = source
        .stdout
        .trim_end()
        .strip_prefix("refs/heads/")
        .unwrap_or("");
    if source == target {
        return Ok(());
    }

    if let Some(path) = &hooks.pre_switch {
        let _ = updates.send(SwitchUpdate::Stage("Pre-hook"));
        run_switch_hook(runner, path, source, target, updates)
            .context("Pre-switch hook failed. Checkout was canceled.")?;
    }

    // Checkout can replace an ignored script in a home-directory work-tree.
    let post_script = hooks.post_switch.as_deref().map(|path| {
        let contents = read_hook_script(path);
        (path, contents)
    });

    let _ = updates.send(SwitchUpdate::Stage("Checkout"));
    checkout_for_switch(runner, target)?;
    let _ = updates.send(SwitchUpdate::CheckedOut);

    if let Some((path, contents)) = post_script {
        let _ = updates.send(SwitchUpdate::Stage("Post-hook"));
        (|| {
            ensure!(
                contents? == read_hook_script(path)?,
                "Hook script changed during checkout: {}",
                path.display()
            );
            run_switch_hook(runner, path, source, target, updates)
        })()
        .with_context(|| format!("Switched to '{target}', but the post-switch hook failed."))?;
    }
    Ok(())
}

pub fn checkout_for_switch(runner: &GitRunner, target: &str) -> AnyResult<()> {
    branch::checkout_branch(runner, target).with_context(|| {
        if runner.current_branch().0 == target {
            format!("Branch '{target}' is active, but Git reported a checkout error.")
        } else {
            "Checkout failed. Stash conflicting local changes first if Git reports an overwrite."
                .into()
        }
    })
}

fn read_hook_script(path: &Path) -> AnyResult<Vec<u8>> {
    ensure!(
        path.is_absolute(),
        "Hook path must be absolute: {}",
        path.display()
    );
    ensure!(
        path.is_file(),
        "Hook must be an existing file: {}",
        path.display()
    );
    std::fs::read(path).with_context(|| format!("Could not read hook '{}'", path.display()))
}

fn run_switch_hook(
    runner: &GitRunner,
    path: &Path,
    source: &str,
    target: &str,
    updates: &SyncSender<SwitchUpdate>,
) -> AnyResult<()> {
    ensure!(
        path.is_absolute(),
        "Hook path must be absolute: {}",
        path.display()
    );
    let mut child = Command::new(path)
        .args([source, target])
        .current_dir(&runner.work_tree)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not run hook '{}'", path.display()))?;
    let stdout = child.stdout.take().expect("hook stdout is piped");
    let stderr = child.stderr.take().expect("hook stderr is piped");
    let (status, stdout, stderr) = thread::scope(|scope| {
        let stdout = scope.spawn(|| stream_hook_output(stdout, "", updates));
        let stderr = scope.spawn(|| stream_hook_output(stderr, "stderr: ", updates));
        let status = child.wait();
        (status, stdout.join().unwrap(), stderr.join().unwrap())
    });

    let status = status.with_context(|| format!("Could not wait for hook '{}'", path.display()))?;
    let stdout = stdout.context("Could not read hook stdout")?;
    let stderr = stderr.context("Could not read hook stderr")?;
    let details = if stderr.is_empty() { stdout } else { stderr };
    ensure!(
        status.success(),
        "Hook '{}' failed ({status}). {details}",
        path.display()
    );
    Ok(())
}

fn stream_hook_output(
    pipe: impl Read,
    prefix: &str,
    updates: &SyncSender<SwitchUpdate>,
) -> std::io::Result<String> {
    let mut reader = BufReader::new(pipe);
    let mut bytes = Vec::new();
    let mut last_line = String::new();
    // Cap chunks even if the script writes a very long line without a newline.
    while (&mut reader).take(4096).read_until(b'\n', &mut bytes)? != 0 {
        let output = String::from_utf8_lossy(&bytes);
        let line = crate::git::sanitize_terminal_text(
            output
                .strip_suffix('\n')
                .unwrap_or(&output)
                .trim_end_matches('\r'),
        );
        if !line.trim().is_empty() {
            last_line.clone_from(&line);
        }
        let _ = updates.send(SwitchUpdate::Output(format!("{prefix}{line}")));
        bytes.clear();
    }
    Ok(last_line)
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
