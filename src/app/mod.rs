pub mod actions;
pub mod editor;
pub mod file_manager;
pub mod text_input;

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Position, Rect};
use ratatui::widgets::ListState;
use serde::{Deserialize, Serialize};

use crate::app::actions::{
    RefreshWorker, RemoteOp, RemoteWorker, RepoSnapshot, SwitchUpdate, checkout_for_switch,
    copy_to_clipboard, switch_with_hooks,
};
use crate::app::file_manager::{FileManagerState, FileTrackStatus};
pub use crate::app::text_input::TextInput;
use crate::config::{BranchHooks, RecursiveSearch, RecursiveSearchScope, ResolvedRepo};
use crate::git::branch::{self, BranchInfo};
use crate::git::commit::{self, CommitEntry, StashEntry};
use crate::git::diff::{self, DiffContent};
use crate::git::remote;
use crate::git::setup::detect_device_branch_name;
use crate::git::status::{self, TrackedIndex, WorkingFile};
use crate::git::GitRunner;
use crate::theme::Theme;
use crate::ui;

const COMMIT_PAGE_SIZE: usize = 200;
const COMMIT_DRAFT_FILE: &str = "TATADOT_COMMIT_DRAFT";
const LEGACY_COMMIT_DRAFT_FILE: &str = "DOTATA_COMMIT_DRAFT";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommitDraft {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
}

fn load_commit_draft(bare_repo: &Path) -> CommitDraft {
    let primary = bare_repo.join(COMMIT_DRAFT_FILE);
    let legacy = bare_repo.join(LEGACY_COMMIT_DRAFT_FILE);
    fs::read_to_string(&primary)
        .or_else(|_| fs::read_to_string(&legacy))
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    FileManager,
    WorkingDir,
    Branches,
    Commits,
    Diff,
}

impl Panel {
    pub fn next(self) -> Self {
        match self {
            Self::FileManager => Self::WorkingDir,
            Self::WorkingDir => Self::Branches,
            Self::Branches => Self::Commits,
            Self::Commits => Self::Diff,
            Self::Diff => Self::FileManager,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::FileManager => Self::Diff,
            Self::WorkingDir => Self::FileManager,
            Self::Branches => Self::WorkingDir,
            Self::Commits => Self::Branches,
            Self::Diff => Self::Commits,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffSource {
    FileManager,
    WorkingDir,
    Commits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitField {
    Summary,
    Description,
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    TrackDir(String),
    TrackSensitive { rel_path: String, is_dir: bool },
    TrackNestedGit(String),
    Untrack { rel_path: String, is_dir: bool },
    DiscardFile(WorkingFile),
    UnstageAll,
    AmendLastCommit,
    DeleteBranch { name: String, force: bool },
    MergeBranch(String),
    CheckoutCommit { hash: String, short: String },
    RevertCommit { hash: String, short: String },
    DropCommit { hash: String, short: String },
    DropStash(String),
}

#[derive(Debug, Clone)]
pub enum InputAction {
    NewBranch,
    RenameBranch { old: String },
    StashPush,
    AddRemoteOrigin { push_after: bool },
}

#[derive(Debug, Clone)]
pub enum ModalState {
    Help,
    HookOutput {
        back: usize,
        column: u16,
    },
    Error {
        title: String,
        message: String,
    },
    Commit {
        summary: TextInput,
        description: TextInput,
        field: CommitField,
    },
    Input {
        title: String,
        prompt: String,
        hint: Option<String>,
        value: TextInput,
        action: InputAction,
    },
    Confirm {
        title: String,
        question: String,
        command_preview: String,
        note: String,
        is_warning: bool,
        action: ConfirmAction,
    },
    StashManager {
        selected: usize,
    },
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

pub enum ExternalRequest {
    EditFile(PathBuf),
    CommitInEditor,
    SearchFiles,
}

#[derive(Debug, Clone, Default)]
pub struct UiLayout {
    pub file_manager_panel: Rect,
    pub file_manager_list: Rect,
    pub working_dir_panel: Rect,
    pub working_dir_list: Rect,
    pub branches_panel: Rect,
    pub branches_list: Rect,
    pub commits_panel: Rect,
    pub commits_list: Rect,
    pub diff_panel: Rect,
}

pub struct App {
    pub project_name: String,
    pub runner: GitRunner,
    pub active_panel: Panel,
    pub diff_source: DiffSource,
    pub return_panel_from_diff: Panel,

    pub file_manager: FileManagerState,
    pub tracked_index: TrackedIndex,
    pub working_files: Vec<WorkingFile>,
    pub working_selected: usize,

    pub branches: Vec<BranchInfo>,
    pub branch_selected: usize,
    pub branch_hooks: BranchHooks,
    pub switch_stage: Option<&'static str>,
    pub hook_output: VecDeque<String>,
    pending_switch: Option<(String, Instant, Receiver<SwitchUpdate>)>,
    pub current_branch: String,
    pub is_unborn: bool,
    pub remote_name: Option<String>,

    pub commits: Vec<CommitEntry>,
    pub commit_selected: usize,
    pub commit_limit: usize,

    pub stashes: Vec<StashEntry>,

    pub diff: DiffContent,
    pub diff_scroll_y: u16,
    pub diff_scroll_x: u16,

    pub fm_list_state: ListState,
    pub wd_list_state: ListState,
    pub br_list_state: ListState,
    pub cm_list_state: ListState,
    pub layout: UiLayout,
    last_click: Option<(Panel, usize, Instant)>,
    last_preview_sig: Option<(PathBuf, u64, Option<SystemTime>)>,

    pub modal: Option<ModalState>,
    pub commit_draft: CommitDraft,
    pub toast: Option<Toast>,
    pub remote_worker: RemoteWorker,
    pub refresh_worker: RefreshWorker,
    pub device_branch_hint: String,
    pub should_quit: bool,
    pub pending_external: Option<ExternalRequest>,
    pub recursive_search: RecursiveSearch,
    pub recursive_search_scope: RecursiveSearchScope,
    pub theme: Theme,
}

impl App {
    pub fn new(resolved: ResolvedRepo, show_hidden: bool) -> Self {
        let commit_draft = load_commit_draft(&resolved.bare_repo);
        let runner = GitRunner::new(resolved.bare_repo.clone(), resolved.work_tree.clone());
        let file_manager = FileManagerState::new(
            resolved.work_tree.clone(),
            resolved.bare_repo.clone(),
            show_hidden,
        );

        let mut app = Self {
            project_name: resolved.name,
            runner,
            active_panel: Panel::WorkingDir,
            diff_source: DiffSource::WorkingDir,
            return_panel_from_diff: Panel::WorkingDir,
            file_manager,
            tracked_index: TrackedIndex::default(),
            working_files: Vec::new(),
            working_selected: 0,
            branches: Vec::new(),
            branch_selected: 0,
            branch_hooks: BranchHooks::default(),
            switch_stage: None,
            hook_output: VecDeque::new(),
            pending_switch: None,
            current_branch: String::new(),
            is_unborn: false,
            remote_name: None,
            commits: Vec::new(),
            commit_selected: 0,
            commit_limit: COMMIT_PAGE_SIZE,
            stashes: Vec::new(),
            diff: DiffContent::default(),
            diff_scroll_y: 0,
            diff_scroll_x: 0,
            fm_list_state: ListState::default(),
            wd_list_state: ListState::default(),
            br_list_state: ListState::default(),
            cm_list_state: ListState::default(),
            layout: UiLayout::default(),
            last_click: None,
            last_preview_sig: None,
            modal: None,
            commit_draft,
            toast: None,
            remote_worker: RemoteWorker::new(),
            refresh_worker: RefreshWorker::new(),
            device_branch_hint: detect_device_branch_name(),
            should_quit: false,
            pending_external: None,
            recursive_search: RecursiveSearch::default(),
            recursive_search_scope: RecursiveSearchScope::default(),
            theme: Theme::default(),
        };

        app.refresh_all();
        // If working directory is clean at startup, default focus to File Manager + preview
        if app.working_files.is_empty() {
            app.active_panel = Panel::FileManager;
            app.diff_source = DiffSource::FileManager;
            app.refresh_diff();
        }
        app
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(4),
        });
    }

    pub fn show_error(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.modal = Some(ModalState::Error {
            title: title.into(),
            message: message.into(),
        });
    }

    pub fn refresh_all(&mut self) {
        let snap = RepoSnapshot::collect_without_diff(&self.runner, self.commit_limit);
        self.current_branch = snap.current_branch;
        self.is_unborn = snap.is_unborn;
        self.remote_name = snap.remote_name;
        self.tracked_index = snap.tracked_index;
        self.working_files = snap.working_files;
        self.branches = snap.branches;
        self.commits = snap.commits;
        self.stashes = snap.stashes;

        self.working_selected = clamp_index(self.working_selected, self.working_files.len());
        self.branch_selected = clamp_index(self.branch_selected, self.branches.len());
        self.commit_selected = clamp_index(self.commit_selected, self.commits.len());

        self.file_manager
            .refresh(&self.runner, &self.tracked_index, &self.working_files);
        self.refresh_diff();
        self.refresh_worker.mark_synced();
    }

    pub fn trigger_background_refresh(&mut self) {
        if self.remote_worker.busy.is_some() || self.pending_switch.is_some() {
            return;
        }
        let selected_path = self
            .working_files
            .get(self.working_selected)
            .map(|wf| wf.path.clone());
        self.refresh_worker
            .spawn(self.runner.clone(), self.commit_limit, selected_path);
    }

    pub fn apply_snapshot(&mut self, snap: RepoSnapshot) {
        let prev_working_path = self
            .working_files
            .get(self.working_selected)
            .map(|wf| wf.path.clone());
        let prev_branch_name = self
            .branches
            .get(self.branch_selected)
            .map(|b| b.name.clone());
        let prev_commit_hash = self
            .commits
            .get(self.commit_selected)
            .map(|c| c.hash.clone());

        self.current_branch = snap.current_branch;
        self.is_unborn = snap.is_unborn;
        self.remote_name = snap.remote_name;
        self.tracked_index = snap.tracked_index;
        self.working_files = snap.working_files;
        self.branches = snap.branches;
        self.commits = snap.commits;
        self.stashes = snap.stashes;

        self.working_selected = restore_selection(
            &self.working_files,
            prev_working_path.as_deref(),
            |wf| wf.path.as_str(),
            self.working_selected,
        );
        self.branch_selected = restore_selection(
            &self.branches,
            prev_branch_name.as_deref(),
            |b| b.name.as_str(),
            self.branch_selected,
        );
        self.commit_selected = restore_selection(
            &self.commits,
            prev_commit_hash.as_deref(),
            |c| c.hash.as_str(),
            self.commit_selected,
        );

        self.file_manager
            .refresh(&self.runner, &self.tracked_index, &self.working_files);

        if self.diff_source == DiffSource::WorkingDir {
            let current_selected_path = self
                .working_files
                .get(self.working_selected)
                .map(|wf| wf.path.as_str());

            match (current_selected_path, snap.working_diff) {
                (Some(sel), Some((diff_path, new_diff))) if sel == diff_path => {
                    let same_file = prev_working_path.as_deref() == Some(sel);
                    self.diff = new_diff;
                    if same_file {
                        let max_y = self.diff.lines.len().saturating_sub(1) as u16;
                        self.diff_scroll_y = self.diff_scroll_y.min(max_y);
                    } else {
                        self.diff_scroll_y = 0;
                        self.diff_scroll_x = 0;
                    }
                }
                _ => self.refresh_diff(),
            }
        } else if self.diff_source == DiffSource::FileManager {
            // Re-run preview (e.g. `bat`) only when the file path, size, or mtime changed.
            let current_sig = self.current_preview_sig();
            if current_sig != self.last_preview_sig {
                let prev_scroll_y = self.diff_scroll_y;
                let prev_scroll_x = self.diff_scroll_x;
                let prev_title = self.diff.title.clone();
                self.refresh_diff();
                if self.diff.title == prev_title {
                    let max_y = self.diff.lines.len().saturating_sub(1) as u16;
                    self.diff_scroll_y = prev_scroll_y.min(max_y);
                    self.diff_scroll_x = prev_scroll_x;
                }
            }
        }
    }

    fn current_preview_sig(&self) -> Option<(PathBuf, u64, Option<SystemTime>)> {
        let entry = self.file_manager.selected_entry()?;
        let meta = std::fs::metadata(&entry.abs_path).ok();
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta.and_then(|m| m.modified().ok());
        Some((entry.abs_path.clone(), len, mtime))
    }

    pub fn refresh_diff(&mut self) {
        self.diff_scroll_y = 0;
        self.diff_scroll_x = 0;

        match self.diff_source {
            DiffSource::FileManager => {
                self.last_preview_sig = self.current_preview_sig();
                if let Some(entry) = self.file_manager.selected_entry() {
                    self.diff = diff::preview_path(
                        &entry.abs_path,
                        &entry.rel_path,
                        entry.is_dir,
                        entry.symlink_target.as_deref(),
                    );
                } else {
                    self.diff = DiffContent {
                        title: "Empty directory".to_string(),
                        lines: vec!["(no files in current directory)".to_string()],
                        truncated: false,
                        is_binary: false,
                        is_preview: true,
                        is_ansi: false,
                    };
                }
            }
            DiffSource::WorkingDir => {
                self.last_preview_sig = None;
                if let Some(wf) = self.working_files.get(self.working_selected) {
                    self.diff = diff::diff_working_file(&self.runner, wf).unwrap_or_default();
                } else {
                    self.diff = DiffContent {
                        title: "No changes selected".to_string(),
                        lines: vec![
                            "Working tree clean.".to_string(),
                            String::new(),
                            "Track new dotfiles in [1] File Manager with <space> or select a commit in [4] Commits.".to_string(),
                        ],
                        truncated: false,
                        is_binary: false,
                        is_preview: false,
                        is_ansi: false,
                    };
                }
            }
            DiffSource::Commits => {
                self.last_preview_sig = None;
                if let Some(c) = self.selected_commit() {
                    self.diff =
                        diff::diff_commit(&self.runner, &c.hash, &c.short_hash).unwrap_or_default();
                } else {
                    self.diff = DiffContent {
                        title: "No commit selected".to_string(),
                        lines: vec!["No commits yet on this branch.".to_string()],
                        truncated: false,
                        is_binary: false,
                        is_preview: false,
                        is_ansi: false,
                    };
                }
            }
        }
    }

    pub fn selected_commit(&self) -> Option<&CommitEntry> {
        self.commits.get(self.commit_selected)
    }

    pub fn active_branch_info(&self) -> Option<&BranchInfo> {
        self.branches.iter().find(|b| b.is_current)
    }

    pub fn switch_elapsed(&self) -> Option<Duration> {
        self.pending_switch
            .as_ref()
            .map(|(_, started, _)| started.elapsed())
    }

    pub fn tick(&mut self) {
        if let Some(toast) = &self.toast
            && Instant::now() >= toast.expires_at
        {
            self.toast = None;
        }
        if let Some((target, mut started, updates)) = self.pending_switch.take() {
            for _ in 0..128 {
                match updates.try_recv() {
                    Ok(SwitchUpdate::Stage(stage)) => {
                        started = Instant::now();
                        self.switch_stage = Some(stage);
                        self.push_hook_output(format!("[{stage}]"));
                    }
                    Ok(SwitchUpdate::CheckedOut) => self.mark_branch_checked_out(&target),
                    Ok(SwitchUpdate::Output(line)) => self.push_hook_output(line),
                    Ok(SwitchUpdate::Finished(result)) => {
                        if let Err(err) = &result {
                            for line in format!("{err:#}").lines() {
                                self.push_hook_output(line.into());
                            }
                        }
                        self.finish_branch_switch(&target, result);
                        return;
                    }
                    Err(TryRecvError::Empty) => {
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.finish_branch_switch(
                            &target,
                            Err(anyhow::anyhow!("Branch switch worker stopped.")),
                        );
                        return;
                    }
                }
            }
            self.pending_switch = Some((target, started, updates));
            return;
        }
        if let Some(done) = self.remote_worker.poll() {
            match done.result {
                Ok(msg) => {
                    self.refresh_all();
                    self.set_toast(msg, false);
                }
                Err(err) => {
                    let title = match done.op {
                        RemoteOp::Fetch => "Git Fetch Error",
                        RemoteOp::Pull => "Git Pull Error",
                        RemoteOp::Push => "Git Push Error",
                    };
                    self.show_error(title, err);
                }
            }
        }
        if let Some(snap) = self.refresh_worker.poll() {
            self.apply_snapshot(snap);
        }
        if self.refresh_worker.should_poll() && self.remote_worker.busy.is_none() {
            self.trigger_background_refresh();
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.pending_switch.is_some() && self.modal.is_none() {
            let navigation = matches!(
                key.code,
                KeyCode::Char('O' | '?' | '1'..='5' | 'H' | 'L' | 'j' | 'k' | 'g' | 'G')
                    | KeyCode::Tab
                    | KeyCode::BackTab
                    | KeyCode::Down
                    | KeyCode::Up
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::Esc
            ) || (self.active_panel == Panel::Diff
                && matches!(
                    key.code,
                    KeyCode::PageDown
                        | KeyCode::PageUp
                        | KeyCode::Left
                        | KeyCode::Right
                        | KeyCode::Char('h' | 'l')
                ))
                || (self.active_panel == Panel::FileManager
                    && matches!(
                        key.code,
                        KeyCode::Left
                            | KeyCode::Right
                            | KeyCode::Backspace
                            | KeyCode::Char('h' | 'l' | '~' | '.' | '/')
                    ))
                || (self.active_panel != Panel::Branches && key.code == KeyCode::Enter);
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            let diff_scroll = ctrl
                && self.active_panel == Panel::Diff
                && matches!(key.code, KeyCode::Char('d' | 'u'));
            if !(diff_scroll || (navigation && !ctrl)) {
                return;
            }
        }
        if self.pending_switch.is_none()
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && key.code == KeyCode::Char('c')
        {
            self.persist_open_commit_draft();
            self.should_quit = true;
            return;
        }
        if self.modal.is_some() {
            self.handle_modal_key(key);
            return;
        }
        if key.code == KeyCode::Char('O')
            && (self.pending_switch.is_some()
                || self.active_panel != Panel::FileManager
                || !self.file_manager.search_active)
        {
            self.modal = Some(ModalState::HookOutput { back: 0, column: 0 });
            return;
        }
        if self.active_panel == Panel::FileManager
            && key.code == KeyCode::Char('f')
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            if self.recursive_search == RecursiveSearch::Disabled {
                self.set_toast(
                    "Recursive search is disabled. Use / to filter this directory.",
                    false,
                );
            } else {
                self.pending_external = Some(ExternalRequest::SearchFiles);
            }
            return;
        }
        if self.active_panel == Panel::FileManager && self.file_manager.search_active {
            self.handle_file_search_key(key);
            return;
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => self.modal = Some(ModalState::Help),
            KeyCode::Char('1') => self.switch_panel(Panel::FileManager),
            KeyCode::Char('2') => self.switch_panel(Panel::WorkingDir),
            KeyCode::Char('3') => self.switch_panel(Panel::Branches),
            KeyCode::Char('4') => self.switch_panel(Panel::Commits),
            KeyCode::Char('5') => self.switch_panel(Panel::Diff),
            KeyCode::Tab => self.switch_panel(self.active_panel.next()),
            KeyCode::BackTab => self.switch_panel(self.active_panel.prev()),
            KeyCode::Char('H') => {
                let target = match self.active_panel {
                    Panel::WorkingDir => Panel::FileManager,
                    Panel::Diff => match self.diff_source {
                        DiffSource::FileManager => Panel::FileManager,
                        DiffSource::Commits => Panel::Commits,
                        DiffSource::WorkingDir => Panel::Branches,
                    },
                    other => other,
                };
                self.switch_panel(target);
            }
            KeyCode::Char('L') => {
                let target = match self.active_panel {
                    Panel::FileManager => Panel::WorkingDir,
                    Panel::Branches | Panel::Commits => Panel::Diff,
                    other => other,
                };
                self.switch_panel(target);
            }
            KeyCode::Char('R') | KeyCode::F(5) => {
                self.refresh_all();
                self.set_toast("Refreshed git & filesystem state", false);
            }
            KeyCode::Char('f') => self.trigger_remote(RemoteOp::Fetch),
            KeyCode::Char('p') => self.trigger_remote(RemoteOp::Pull),
            KeyCode::Char('P') => self.trigger_push(),
            _ => match self.active_panel {
                Panel::FileManager => self.handle_file_manager_key(key),
                Panel::WorkingDir => self.handle_working_dir_key(key),
                Panel::Branches => self.handle_branches_key(key),
                Panel::Commits => self.handle_commits_key(key),
                Panel::Diff => self.handle_diff_key(key),
            },
        }
    }

    fn switch_panel(&mut self, target: Panel) {
        if target == Panel::Diff && self.active_panel != Panel::Diff {
            self.return_panel_from_diff = self.active_panel;
        }
        self.active_panel = target;
        match target {
            Panel::FileManager => {
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            Panel::WorkingDir => {
                self.diff_source = DiffSource::WorkingDir;
                self.refresh_diff();
            }
            Panel::Commits => {
                self.diff_source = DiffSource::Commits;
                self.refresh_diff();
            }
            _ => {}
        }
    }

    fn trigger_remote(&mut self, op: RemoteOp) {
        if self.remote_worker.busy.is_some() {
            self.set_toast("Remote operation already in progress...", false);
            return;
        }
        if self.remote_worker.spawn(op, self.runner.clone()) {
            self.set_toast(op.label(), false);
        }
    }

    fn trigger_push(&mut self) {
        if !remote::has_origin(&self.runner) {
            self.modal = Some(ModalState::Input {
                title: "Add Remote 'origin'".to_string(),
                prompt: "No remote 'origin' configured. Enter remote URL:".to_string(),
                hint: Some("Example: git@github.com:user/dotfiles.git".to_string()),
                value: TextInput::default(),
                action: InputAction::AddRemoteOrigin { push_after: true },
            });
            return;
        }
        self.trigger_remote(RemoteOp::Push);
    }

    fn handle_file_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.file_manager.search_query.clear();
                self.file_manager.search_active = false;
                self.file_manager
                    .refresh(&self.runner, &self.tracked_index, &self.working_files);
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            KeyCode::Enter => {
                self.file_manager.search_active = false;
            }
            _ => {
                if self.file_manager.search_query.handle_key(key, false) {
                    self.file_manager
                        .refresh(&self.runner, &self.tracked_index, &self.working_files);
                    self.diff_source = DiffSource::FileManager;
                    self.refresh_diff();
                }
            }
        }
    }

    fn handle_file_manager_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.file_manager.move_down();
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.file_manager.move_up();
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.file_manager.move_top();
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.file_manager.move_bottom();
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                match self.file_manager.enter_selected_dir() {
                    Ok(true) => {
                        self.file_manager.refresh(
                            &self.runner,
                            &self.tracked_index,
                            &self.working_files,
                        );
                        self.diff_source = DiffSource::FileManager;
                        self.refresh_diff();
                    }
                    Ok(false) => {
                        // Selected entry is a file: Enter focuses [5] Preview for scrolling
                        if key.code == KeyCode::Enter && self.file_manager.selected_entry().is_some()
                        {
                            self.diff_source = DiffSource::FileManager;
                            self.refresh_diff();
                            self.return_panel_from_diff = Panel::FileManager;
                            self.active_panel = Panel::Diff;
                        }
                    }
                    Err(msg) => self.set_toast(msg, true),
                }
            }
            KeyCode::Backspace | KeyCode::Char('h') | KeyCode::Left => {
                if self.file_manager.go_parent() {
                    self.file_manager.refresh(
                        &self.runner,
                        &self.tracked_index,
                        &self.working_files,
                    );
                    self.diff_source = DiffSource::FileManager;
                    self.refresh_diff();
                } else {
                    self.set_toast("Locked to work-tree root directory", false);
                }
            }
            KeyCode::Char('~') => {
                if self.file_manager.go_root() {
                    self.file_manager.refresh(
                        &self.runner,
                        &self.tracked_index,
                        &self.working_files,
                    );
                    self.diff_source = DiffSource::FileManager;
                    self.refresh_diff();
                }
            }
            KeyCode::Char('.') => {
                self.file_manager.show_hidden = !self.file_manager.show_hidden;
                self.file_manager
                    .refresh(&self.runner, &self.tracked_index, &self.working_files);
                self.diff_source = DiffSource::FileManager;
                self.refresh_diff();
            }
            KeyCode::Char('/') => {
                self.file_manager.search_active = true;
            }
            KeyCode::Esc => {
                if !self.file_manager.search_query.is_empty() {
                    self.file_manager.search_query.clear();
                    self.file_manager.refresh(
                        &self.runner,
                        &self.tracked_index,
                        &self.working_files,
                    );
                    self.diff_source = DiffSource::FileManager;
                    self.refresh_diff();
                }
            }
            KeyCode::Char(' ') | KeyCode::Char('a') => {
                let Some(entry) = self.file_manager.selected_entry().cloned() else {
                    return;
                };
                if entry.status == FileTrackStatus::NestedGit {
                    self.modal = Some(ModalState::Confirm {
                        title: "Nested Git Repo Detected".to_string(),
                        question: format!("'{}' contains its own .git repository!", entry.rel_path),
                        command_preview: format!("git add -- {}", entry.rel_path),
                        note: "Tracking another git repo inside dotfiles is usually a mistake. Continue anyway?".to_string(),
                        is_warning: true,
                        action: ConfirmAction::TrackNestedGit(entry.rel_path),
                    });
                    return;
                }
                if status::is_sensitive_path(&entry.rel_path) {
                    self.modal = Some(ModalState::Confirm {
                        title: "Sensitive Path Warning".to_string(),
                        question: format!(
                            "'{}' looks like a private key or credential file!",
                            entry.rel_path
                        ),
                        command_preview: format!("git add -- {}", entry.rel_path),
                        note: "Be careful not to push secrets to a public remote. Track anyway?"
                            .to_string(),
                        is_warning: true,
                        action: ConfirmAction::TrackSensitive {
                            rel_path: entry.rel_path,
                            is_dir: entry.is_dir,
                        },
                    });
                    return;
                }
                if entry.is_dir {
                    self.modal = Some(ModalState::Confirm {
                        title: "Track Directory".to_string(),
                        question: format!("Track all files inside '{}/'?", entry.rel_path),
                        command_preview: format!("git add -- {}", entry.rel_path),
                        note: "All non-ignored files in this folder will be staged for tracking."
                            .to_string(),
                        is_warning: false,
                        action: ConfirmAction::TrackDir(entry.rel_path),
                    });
                    return;
                }

                match status::track_path(&self.runner, &entry.rel_path) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Tracked '{}'", entry.rel_path), false);
                    }
                    Err(e) => self.show_error("Track Error", e.to_string()),
                }
            }
            KeyCode::Char('u') => {
                let Some(entry) = self.file_manager.selected_entry().cloned() else {
                    return;
                };
                let is_tracked = matches!(
                    entry.status,
                    FileTrackStatus::TrackedClean
                        | FileTrackStatus::Modified
                        | FileTrackStatus::Staged
                );
                if !is_tracked {
                    self.set_toast(format!("'{}' is not tracked by git", entry.name), false);
                    return;
                }
                let flag = if entry.is_dir { "rm --cached -r" } else { "rm --cached" };
                self.modal = Some(ModalState::Confirm {
                    title: "Confirm Untrack (u)".to_string(),
                    question: format!("Stop tracking '{}'?", entry.rel_path),
                    command_preview: format!("git {flag} -- {}", entry.rel_path),
                    note: "✓ File on disk will NOT be deleted. Only removed from git bare index."
                        .to_string(),
                    is_warning: false,
                    action: ConfirmAction::Untrack {
                        rel_path: entry.rel_path,
                        is_dir: entry.is_dir,
                    },
                });
            }
            KeyCode::Char('e') => {
                if let Some(entry) = self.file_manager.selected_entry()
                    && !entry.is_dir {
                        self.pending_external =
                            Some(ExternalRequest::EditFile(entry.abs_path.clone()));
                    }
            }
            _ => {}
        }
    }

    fn handle_working_dir_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.working_files.is_empty()
                    && self.working_selected + 1 < self.working_files.len()
                {
                    self.working_selected += 1;
                    self.diff_source = DiffSource::WorkingDir;
                    self.refresh_diff();
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.working_selected > 0 {
                    self.working_selected -= 1;
                    self.diff_source = DiffSource::WorkingDir;
                    self.refresh_diff();
                }
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.working_selected = 0;
                self.diff_source = DiffSource::WorkingDir;
                self.refresh_diff();
            }
            KeyCode::Char('G') | KeyCode::End => {
                if !self.working_files.is_empty() {
                    self.working_selected = self.working_files.len() - 1;
                    self.diff_source = DiffSource::WorkingDir;
                    self.refresh_diff();
                }
            }
            KeyCode::Enter => {
                self.diff_source = DiffSource::WorkingDir;
                self.refresh_diff();
                self.return_panel_from_diff = Panel::WorkingDir;
                self.active_panel = Panel::Diff;
            }
            KeyCode::Char(' ') => {
                let Some(file) = self.working_files.get(self.working_selected).cloned() else {
                    return;
                };
                self.toggle_working_file_stage(file, "Discard Changes (space)");
            }
            KeyCode::Char('a') => {
                if self.working_files.is_empty() {
                    return;
                }
                let has_unstaged = self.working_files.iter().any(|f| f.has_unstaged());
                if has_unstaged {
                    match status::stage_all_tracked(&self.runner) {
                        Ok(()) => {
                            self.diff_source = DiffSource::WorkingDir;
                            self.refresh_all();
                        }
                        Err(e) => self.show_error("Stage All Error", e.to_string()),
                    }
                    return;
                }
                let new_count = self
                    .working_files
                    .iter()
                    .filter(|f| f.is_staged() && (self.is_unborn || f.index == 'A'))
                    .count();
                if new_count > 0 {
                    let cmd = if self.is_unborn {
                        "git rm --cached -r --ignore-unmatch .".to_string()
                    } else {
                        "git reset HEAD --".to_string()
                    };
                    let question = if new_count == self.working_files.len() {
                        format!("Unstage all {new_count} newly added file(s)?")
                    } else {
                        format!("Unstage all files ({new_count} newly added)?")
                    };
                    self.modal = Some(ModalState::Confirm {
                        title: "Unstage All (a)".to_string(),
                        question,
                        command_preview: cmd,
                        note: "Unstages newly added file(s) (files on disk will be kept)."
                            .to_string(),
                        is_warning: true,
                        action: ConfirmAction::UnstageAll,
                    });
                    return;
                }
                match status::unstage_all(&self.runner) {
                    Ok(()) => {
                        self.diff_source = DiffSource::WorkingDir;
                        self.refresh_all();
                    }
                    Err(e) => self.show_error("Stage All Error", e.to_string()),
                }
            }
            KeyCode::Char('c') => {
                if !self.working_files.iter().any(|f| f.is_staged()) {
                    self.set_toast("No staged changes to commit (press <space> to stage)", true);
                    return;
                }
                self.modal = Some(ModalState::Commit {
                    summary: TextInput::from(self.commit_draft.summary.as_str()),
                    description: TextInput::from(self.commit_draft.description.as_str()),
                    field: CommitField::Summary,
                });
            }
            KeyCode::Char('C') => {
                if !self.working_files.iter().any(|f| f.is_staged()) {
                    self.set_toast("No staged changes to commit (press <space> to stage)", true);
                    return;
                }
                self.pending_external = Some(ExternalRequest::CommitInEditor);
            }
            KeyCode::Char('A') => {
                if self.is_unborn {
                    self.set_toast("Cannot amend before the first commit", true);
                    return;
                }
                let question = if let Some(last) = self.commits.first() {
                    format!(
                        "Amend last commit {} ({}) with staged changes?",
                        last.short_hash, last.subject
                    )
                } else {
                    "Amend the last commit with staged changes?".to_string()
                };
                self.modal = Some(ModalState::Confirm {
                    title: "Amend Last Commit (A)".to_string(),
                    question,
                    command_preview: "git commit --amend --no-edit".to_string(),
                    note: "WARNING: Rewrites the last commit hash. If already pushed, you may need `git push --force-with-lease`."
                        .to_string(),
                    is_warning: true,
                    action: ConfirmAction::AmendLastCommit,
                });
            }
            KeyCode::Char('d') => {
                let Some(file) = self.working_files.get(self.working_selected).cloned() else {
                    return;
                };
                self.confirm_discard_file(file, "Discard Changes (d)");
            }
            KeyCode::Char('s') => {
                if self.is_unborn {
                    self.set_toast("Cannot stash before the initial commit", true);
                    return;
                }
                self.modal = Some(ModalState::Input {
                    title: "Stash Push (s)".to_string(),
                    prompt: "Optional stash message (leave empty for default):".to_string(),
                    hint: Some("Runs: git stash push [-m <msg>]".to_string()),
                    value: TextInput::default(),
                    action: InputAction::StashPush,
                });
            }
            KeyCode::Char('S') => {
                self.modal = Some(ModalState::StashManager { selected: 0 });
            }
            KeyCode::Char('e') => {
                if let Some(file) = self.working_files.get(self.working_selected) {
                    let abs = self.runner.work_tree.join(&file.path);
                    self.pending_external = Some(ExternalRequest::EditFile(abs));
                }
            }
            _ => {}
        }
    }

    fn toggle_working_file_stage(&mut self, file: WorkingFile, confirm_title: &str) {
        // Unstaging a newly added or unborn-HEAD file removes it from Working Directory,
        // so confirm first just like 'd'.
        if !file.has_unstaged() && file.is_staged() && (self.is_unborn || file.index == 'A') {
            self.confirm_discard_file(file, confirm_title);
            return;
        }
        match status::toggle_stage(&self.runner, &file) {
            Ok(()) => {
                self.diff_source = DiffSource::WorkingDir;
                self.refresh_all();
            }
            Err(e) => self.show_error("Stage / Unstage Error", e.to_string()),
        }
    }

    fn confirm_discard_file(&mut self, file: WorkingFile, title: &str) {
        let cmd = if self.is_unborn || file.index == 'A' {
            format!("git rm --cached -- {}", file.path)
        } else {
            format!("git checkout -- {}", file.path)
        };
        let note = if self.is_unborn || file.index == 'A' {
            "Unstages newly added file (file on disk will be kept).".to_string()
        } else {
            "WARNING: Unstaged modifications to this file will be permanently lost!".to_string()
        };
        self.modal = Some(ModalState::Confirm {
            title: title.to_string(),
            question: format!("Discard changes in '{}'?", file.path),
            command_preview: cmd,
            note,
            is_warning: true,
            action: ConfirmAction::DiscardFile(file),
        });
    }

    fn switch_branch(&mut self, target: String) {
        if self.remote_worker.busy.is_some() {
            self.set_toast(
                "Wait for the remote operation before switching branches.",
                false,
            );
            return;
        }

        let Some(hooks) = self
            .branch_hooks
            .get(&target)
            .filter(|hooks| !hooks.is_empty())
            .cloned()
        else {
            let result = checkout_for_switch(&self.runner, &target);
            self.finish_branch_switch(&target, result);
            return;
        };

        let runner = self.runner.clone();
        let (tx, rx) = mpsc::sync_channel(128);
        self.hook_output.clear();
        self.last_click = None;
        self.switch_stage = Some("Switching");
        self.pending_switch = Some((target.clone(), Instant::now(), rx));
        thread::spawn(move || {
            let result = switch_with_hooks(&runner, &target, &hooks, &tx);
            let _ = tx.send(SwitchUpdate::Finished(result));
        });
    }

    fn push_hook_output(&mut self, line: String) {
        const OUTPUT_LIMIT: usize = 256;
        if self.hook_output.len() == OUTPUT_LIMIT {
            self.hook_output.pop_front();
        }
        self.hook_output.push_back(line);
        if let Some(ModalState::HookOutput { back, .. }) = &mut self.modal
            && *back > 0
        {
            *back = (*back + 1).min(self.hook_output.len().saturating_sub(1));
        }
    }

    fn mark_branch_checked_out(&mut self, target: &str) {
        self.current_branch = target.to_owned();
        self.is_unborn = false;

        let selected = self
            .branches
            .get(self.branch_selected)
            .map(|br| br.name.clone());
        for branch in &mut self.branches {
            branch.is_current = branch.name == target;
        }
        self.branches
            .sort_by(|a, b| b.is_current.cmp(&a.is_current).then(a.name.cmp(&b.name)));
        if let Some(index) = self
            .branches
            .iter()
            .position(|br| Some(&br.name) == selected.as_ref())
        {
            self.branch_selected = index;
        }
    }

    fn finish_branch_switch(&mut self, target: &str, result: Result<()>) {
        self.switch_stage = None;
        // Discard any in-flight snapshot taken before checkout.
        self.refresh_worker = RefreshWorker::new();
        self.refresh_all();
        match result {
            Ok(()) => self.set_toast(format!("Switched to branch '{target}'"), false),
            Err(err) if matches!(self.modal, Some(ModalState::HookOutput { .. })) => {
                self.set_toast(err.to_string(), true);
            }
            Err(err) => self.show_error("Branch Switch Error", format!("{err:#}")),
        }
    }

    fn handle_branches_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.branches.is_empty() && self.branch_selected + 1 < self.branches.len() {
                    self.branch_selected += 1;
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.branch_selected > 0 {
                    self.branch_selected -= 1;
                }
            }
            KeyCode::Char('g') | KeyCode::Home => self.branch_selected = 0,
            KeyCode::Char('G') | KeyCode::End => {
                if !self.branches.is_empty() {
                    self.branch_selected = self.branches.len() - 1;
                }
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                let Some(br) = self.branches.get(self.branch_selected).cloned() else {
                    return;
                };
                if br.is_current {
                    self.set_toast(format!("Already on branch '{}'", br.name), false);
                    return;
                }
                self.switch_branch(br.name);
            }
            KeyCode::Char('n') => {
                self.modal = Some(ModalState::Input {
                    title: "New Branch (n)".to_string(),
                    prompt: format!("Branch name (from HEAD: {}):", self.current_branch),
                    hint: Some(format!(
                        "Tip: Use device-based names (<os>-<host>, e.g. {}) instead of main/master.",
                        self.device_branch_hint
                    )),
                    value: TextInput::default(),
                    action: InputAction::NewBranch,
                });
            }
            KeyCode::Char('r') => {
                let Some(br) = self.branches.get(self.branch_selected).cloned() else {
                    return;
                };
                self.modal = Some(ModalState::Input {
                    title: "Rename Branch (r)".to_string(),
                    prompt: format!("New name for branch '{}':", br.name),
                    hint: None,
                    value: TextInput::from(br.name.clone()),
                    action: InputAction::RenameBranch { old: br.name },
                });
            }
            KeyCode::Char('d') => {
                let Some(br) = self.branches.get(self.branch_selected).cloned() else {
                    return;
                };
                if br.is_current {
                    self.set_toast("Cannot delete the currently checked-out branch", true);
                    return;
                }
                self.modal = Some(ModalState::Confirm {
                    title: "Delete Branch (d)".to_string(),
                    question: format!("Delete local branch '{}'?", br.name),
                    command_preview: format!("git branch -d {}", br.name),
                    note: "Use 'D' for force delete (-D) if the branch is not fully merged."
                        .to_string(),
                    is_warning: true,
                    action: ConfirmAction::DeleteBranch {
                        name: br.name,
                        force: false,
                    },
                });
            }
            KeyCode::Char('D') => {
                let Some(br) = self.branches.get(self.branch_selected).cloned() else {
                    return;
                };
                if br.is_current {
                    self.set_toast("Cannot delete the currently checked-out branch", true);
                    return;
                }
                self.modal = Some(ModalState::Confirm {
                    title: "Force Delete Branch (D)".to_string(),
                    question: format!("Force delete branch '{}'?", br.name),
                    command_preview: format!("git branch -D {}", br.name),
                    note: "WARNING: Unmerged commits on this branch may become unreachable."
                        .to_string(),
                    is_warning: true,
                    action: ConfirmAction::DeleteBranch {
                        name: br.name,
                        force: true,
                    },
                });
            }
            KeyCode::Char('M') => {
                let Some(br) = self.branches.get(self.branch_selected).cloned() else {
                    return;
                };
                if br.is_current {
                    self.set_toast("Cannot merge a branch into itself", true);
                    return;
                }
                self.modal = Some(ModalState::Confirm {
                    title: "Merge Branch (M)".to_string(),
                    question: format!("Merge '{}' into '{}'?", br.name, self.current_branch),
                    command_preview: format!("git merge --no-edit {}", br.name),
                    note: "Ensure working tree is clean before merging.".to_string(),
                    is_warning: false,
                    action: ConfirmAction::MergeBranch(br.name),
                });
            }
            _ => {}
        }
    }

    fn handle_commits_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.commits.is_empty() && self.commit_selected + 1 < self.commits.len() {
                    self.commit_selected += 1;
                    // Auto-load more commits near bottom
                    if self.commit_selected + 5 >= self.commits.len()
                        && self.commits.len() >= self.commit_limit
                    {
                        self.commit_limit += COMMIT_PAGE_SIZE;
                        self.commits = commit::list_commits(&self.runner, self.commit_limit)
                            .unwrap_or_default();
                    }
                    self.diff_source = DiffSource::Commits;
                    self.refresh_diff();
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.commit_selected > 0 {
                    self.commit_selected -= 1;
                    self.diff_source = DiffSource::Commits;
                    self.refresh_diff();
                }
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.commit_selected = 0;
                self.diff_source = DiffSource::Commits;
                self.refresh_diff();
            }
            KeyCode::Char('G') | KeyCode::End => {
                if !self.commits.is_empty() {
                    self.commit_selected = self.commits.len() - 1;
                    self.diff_source = DiffSource::Commits;
                    self.refresh_diff();
                }
            }
            KeyCode::Enter => {
                self.diff_source = DiffSource::Commits;
                self.refresh_diff();
                self.return_panel_from_diff = Panel::Commits;
                self.active_panel = Panel::Diff;
            }
            KeyCode::Char(' ') => {
                let Some(c) = self.selected_commit().cloned() else {
                    return;
                };
                self.modal = Some(ModalState::Confirm {
                    title: "Checkout Commit (Detached HEAD)".to_string(),
                    question: format!("Checkout commit {} ({})?", c.short_hash, c.subject),
                    command_preview: format!("git checkout {}", c.hash),
                    note: "This puts your repository in detached HEAD state.".to_string(),
                    is_warning: true,
                    action: ConfirmAction::CheckoutCommit {
                        hash: c.hash,
                        short: c.short_hash,
                    },
                });
            }
            KeyCode::Char('y') => {
                if let Some(c) = self.selected_commit().cloned() {
                    if copy_to_clipboard(&c.hash) {
                        self.set_toast(format!("Copied hash: {}", c.hash), false);
                    } else {
                        self.set_toast(format!("Hash: {}", c.hash), false);
                    }
                }
            }
            KeyCode::Char('t') => {
                let Some(c) = self.selected_commit().cloned() else {
                    return;
                };
                self.modal = Some(ModalState::Confirm {
                    title: "Revert Commit (t)".to_string(),
                    question: format!("Revert commit {} ({})?", c.short_hash, c.subject),
                    command_preview: format!("git revert --no-edit {}", c.hash),
                    note: "Creates a new commit that undoes the changes from this commit."
                        .to_string(),
                    is_warning: true,
                    action: ConfirmAction::RevertCommit {
                        hash: c.hash,
                        short: c.short_hash,
                    },
                });
            }
            KeyCode::Char('d') => {
                let Some(c) = self.selected_commit().cloned() else {
                    return;
                };
                if commit::commit_first_parent(&self.runner, &c.hash).is_none() {
                    self.set_toast("Cannot drop the initial (root) commit", true);
                    return;
                }
                self.modal = Some(ModalState::Confirm {
                    title: "Drop Commit (d)".to_string(),
                    question: format!("Drop commit {} ({})?", c.short_hash, c.subject),
                    command_preview: format!("git rebase --onto {}^ {}", c.short_hash, c.short_hash),
                    note: "WARNING: Rewrites history and removes this commit's changes from disk!"
                        .to_string(),
                    is_warning: true,
                    action: ConfirmAction::DropCommit {
                        hash: c.hash,
                        short: c.short_hash,
                    },
                });
            }
            _ => {}
        }
    }

    fn handle_diff_key(&mut self, key: KeyEvent) {
        let max_y = self.diff.lines.len().saturating_sub(1) as u16;
        match key.code {
            KeyCode::Esc => {
                self.active_panel = self.return_panel_from_diff;
            }
            KeyCode::Char('j') | KeyCode::Down => {
                self.diff_scroll_y = self.diff_scroll_y.saturating_add(1).min(max_y);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.diff_scroll_y = self.diff_scroll_y.saturating_sub(1);
            }
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.diff_scroll_y = self.diff_scroll_y.saturating_add(15).min(max_y);
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.diff_scroll_y = self.diff_scroll_y.saturating_sub(15);
            }
            KeyCode::PageDown => {
                self.diff_scroll_y = self.diff_scroll_y.saturating_add(20).min(max_y);
            }
            KeyCode::PageUp => {
                self.diff_scroll_y = self.diff_scroll_y.saturating_sub(20);
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.diff_scroll_y = 0;
                self.diff_scroll_x = 0;
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.diff_scroll_y = max_y;
            }
            KeyCode::Char('l') | KeyCode::Right => {
                self.diff_scroll_x = self.diff_scroll_x.saturating_add(4);
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.diff_scroll_x = self.diff_scroll_x.saturating_sub(4);
            }
            _ => {}
        }
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let Some(modal) = self.modal.take() else {
            return;
        };

        match modal {
            ModalState::HookOutput {
                mut back,
                mut column,
            } => {
                let max_back = self.hook_output.len().saturating_sub(1);
                match key.code {
                    KeyCode::Esc | KeyCode::Char('O' | 'q') => return,
                    KeyCode::Up | KeyCode::Char('k') => back = (back + 1).min(max_back),
                    KeyCode::Down | KeyCode::Char('j') => back = back.saturating_sub(1),
                    KeyCode::PageUp => back = (back + 10).min(max_back),
                    KeyCode::PageDown => back = back.saturating_sub(10),
                    KeyCode::Home | KeyCode::Char('g') => back = max_back,
                    KeyCode::End | KeyCode::Char('G') => back = 0,
                    KeyCode::Left | KeyCode::Char('h') => column = column.saturating_sub(8),
                    KeyCode::Right | KeyCode::Char('l') => column = column.saturating_add(8),
                    _ => {}
                }
                self.modal = Some(ModalState::HookOutput { back, column });
            }
            ModalState::Help | ModalState::Error { .. } => {
                if matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char('?')
                ) {
                    // Close modal
                } else {
                    self.modal = Some(modal);
                }
            }
            ModalState::Commit {
                mut summary,
                mut description,
                mut field,
            } => {
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => {
                        self.save_commit_draft(summary.as_str(), description.as_str());
                    }
                    KeyCode::Tab | KeyCode::BackTab => {
                        field = match field {
                            CommitField::Summary => CommitField::Description,
                            CommitField::Description => CommitField::Summary,
                        };
                        self.modal = Some(ModalState::Commit {
                            summary,
                            description,
                            field,
                        });
                    }
                    KeyCode::Char('s') if ctrl => {
                        self.execute_commit(summary.as_str(), description.as_str());
                    }
                    KeyCode::Enter if field == CommitField::Summary => {
                        self.execute_commit(summary.as_str(), description.as_str());
                    }
                    _ => {
                        match field {
                            CommitField::Summary => {
                                summary.handle_key(key, false);
                            }
                            CommitField::Description => {
                                description.handle_key(key, true);
                            }
                        }
                        self.modal = Some(ModalState::Commit {
                            summary,
                            description,
                            field,
                        });
                    }
                }
            }
            ModalState::Input {
                title,
                prompt,
                hint,
                mut value,
                action,
            } => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    self.execute_input_action(action, value.as_str().to_string());
                }
                _ => {
                    value.handle_key(key, false);
                    self.modal = Some(ModalState::Input {
                        title,
                        prompt,
                        hint,
                        value,
                        action,
                    });
                }
            },
            ModalState::Confirm {
                title,
                question,
                command_preview,
                note,
                is_warning,
                action,
            } => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.execute_confirm_action(action);
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {}
                _ => {
                    self.modal = Some(ModalState::Confirm {
                        title,
                        question,
                        command_preview,
                        note,
                        is_warning,
                        action,
                    });
                }
            },
            ModalState::StashManager { mut selected } => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {}
                KeyCode::Char('j') | KeyCode::Down => {
                    if !self.stashes.is_empty() && selected + 1 < self.stashes.len() {
                        selected += 1;
                    }
                    self.modal = Some(ModalState::StashManager { selected });
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    selected = selected.saturating_sub(1);
                    self.modal = Some(ModalState::StashManager { selected });
                }
                KeyCode::Char(' ') => {
                    if let Some(st) = self.stashes.get(selected).cloned() {
                        match commit::stash_apply(&self.runner, &st.reference) {
                            Ok(()) => {
                                self.refresh_all();
                                self.set_toast(format!("Applied {}", st.reference), false);
                            }
                            Err(e) => self.show_error("Stash Apply Error", e.to_string()),
                        }
                    }
                }
                KeyCode::Char('g') => {
                    if let Some(st) = self.stashes.get(selected).cloned() {
                        match commit::stash_pop(&self.runner, &st.reference) {
                            Ok(()) => {
                                self.refresh_all();
                                self.set_toast(format!("Popped {}", st.reference), false);
                            }
                            Err(e) => self.show_error("Stash Pop Error", e.to_string()),
                        }
                    }
                }
                KeyCode::Char('d') => {
                    if let Some(st) = self.stashes.get(selected).cloned() {
                        self.modal = Some(ModalState::Confirm {
                            title: "Drop Stash (d)".to_string(),
                            question: format!("Drop {} ({})?", st.reference, st.message),
                            command_preview: format!("git stash drop {}", st.reference),
                            note: "WARNING: Dropped stash cannot be easily recovered.".to_string(),
                            is_warning: true,
                            action: ConfirmAction::DropStash(st.reference),
                        });
                    }
                }
                _ => {
                    self.modal = Some(ModalState::StashManager { selected });
                }
            },
        }
    }

    fn save_commit_draft(&mut self, summary: &str, description: &str) {
        self.commit_draft = CommitDraft {
            summary: summary.to_string(),
            description: description.to_string(),
        };
        let path = self.runner.bare_repo.join(COMMIT_DRAFT_FILE);
        let legacy = self.runner.bare_repo.join(LEGACY_COMMIT_DRAFT_FILE);
        if summary.is_empty() && description.is_empty() {
            let _ = fs::remove_file(path);
            let _ = fs::remove_file(legacy);
        } else if let Ok(serialized) = toml::to_string(&self.commit_draft) {
            let _ = fs::write(path, serialized);
            let _ = fs::remove_file(legacy);
        }
    }

    fn clear_commit_draft(&mut self) {
        self.save_commit_draft("", "");
    }

    fn persist_open_commit_draft(&mut self) {
        if let Some(ModalState::Commit {
            summary,
            description,
            ..
        }) = &self.modal
        {
            let s = summary.as_str().to_string();
            let d = description.as_str().to_string();
            self.save_commit_draft(&s, &d);
        }
    }

    fn execute_commit(&mut self, summary: &str, description: &str) {
        self.save_commit_draft(summary, description);
        match commit::commit_message(&self.runner, summary, description) {
            Ok(msg) => {
                self.clear_commit_draft();
                self.refresh_all();
                self.set_toast(msg, false);
            }
            Err(e) => self.show_error("Commit Error", e.to_string()),
        }
    }

    fn execute_input_action(&mut self, action: InputAction, value: String) {
        let trimmed = value.trim();
        match action {
            InputAction::NewBranch => {
                if trimmed.is_empty() {
                    self.set_toast("Branch name cannot be empty", true);
                    return;
                }
                match branch::create_branch(&self.runner, trimmed) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Created & checked out '{trimmed}'"), false);
                    }
                    Err(e) => self.show_error("Create Branch Error", e.to_string()),
                }
            }
            InputAction::RenameBranch { old } => {
                if trimmed.is_empty() || trimmed == old {
                    return;
                }
                match branch::rename_branch(&self.runner, &old, trimmed) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Renamed '{old}' -> '{trimmed}'"), false);
                    }
                    Err(e) => self.show_error("Rename Branch Error", e.to_string()),
                }
            }
            InputAction::StashPush => {
                let msg = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                };
                match commit::stash_push(&self.runner, msg) {
                    Ok(out) => {
                        self.refresh_all();
                        self.set_toast(
                            if out.is_empty() {
                                "Stashed changes".to_string()
                            } else {
                                out
                            },
                            false,
                        );
                    }
                    Err(e) => self.show_error("Stash Error", e.to_string()),
                }
            }
            InputAction::AddRemoteOrigin { push_after } => {
                if trimmed.is_empty() {
                    self.set_toast("Remote URL cannot be empty", true);
                    return;
                }
                match remote::add_origin(&self.runner, trimmed) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Added remote origin: {trimmed}"), false);
                        if push_after {
                            self.trigger_remote(RemoteOp::Push);
                        }
                    }
                    Err(e) => self.show_error("Remote Error", e.to_string()),
                }
            }
        }
    }

    fn execute_confirm_action(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::TrackDir(rel)
            | ConfirmAction::TrackNestedGit(rel)
            | ConfirmAction::TrackSensitive { rel_path: rel, .. } => {
                match status::track_path(&self.runner, &rel) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Tracked '{rel}'"), false);
                    }
                    Err(e) => self.show_error("Track Error", e.to_string()),
                }
            }
            ConfirmAction::Untrack { rel_path, is_dir } => {
                match status::untrack_path(&self.runner, &rel_path, is_dir) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(
                            format!("Untracked '{rel_path}' (file kept on disk)"),
                            false,
                        );
                    }
                    Err(e) => self.show_error("Untrack Error", e.to_string()),
                }
            }
            ConfirmAction::DiscardFile(file) => match status::discard_file(&self.runner, &file) {
                Ok(()) => {
                    self.diff_source = DiffSource::WorkingDir;
                    self.refresh_all();
                    self.set_toast(format!("Discarded '{}'", file.path), false);
                }
                Err(e) => self.show_error("Discard Error", e.to_string()),
            },
            ConfirmAction::UnstageAll => match status::unstage_all(&self.runner) {
                Ok(()) => {
                    self.diff_source = DiffSource::WorkingDir;
                    self.refresh_all();
                    self.set_toast("Unstaged all files", false);
                }
                Err(e) => self.show_error("Unstage All Error", e.to_string()),
            },
            ConfirmAction::AmendLastCommit => match commit::amend_no_edit(&self.runner) {
                Ok(msg) => {
                    self.diff_source = DiffSource::WorkingDir;
                    self.refresh_all();
                    self.set_toast(msg, false);
                }
                Err(e) => self.show_error("Amend Error", e.to_string()),
            },
            ConfirmAction::DeleteBranch { name, force } => {
                match branch::delete_branch(&self.runner, &name, force) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Deleted branch '{name}'"), false);
                    }
                    Err(e) => self.show_error("Delete Branch Error", e.to_string()),
                }
            }
            ConfirmAction::MergeBranch(name) => match branch::merge_branch(&self.runner, &name) {
                Ok(out) => {
                    self.refresh_all();
                    self.set_toast(
                        out.lines()
                            .next()
                            .unwrap_or("Merged branch")
                            .trim()
                            .to_string(),
                        false,
                    );
                }
                Err(e) => self.show_error("Merge Error", e.to_string()),
            },
            ConfirmAction::CheckoutCommit { hash, short } => {
                match commit::checkout_commit(&self.runner, &hash) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Checked out commit {short} (detached)"), false);
                    }
                    Err(e) => self.show_error("Checkout Commit Error", e.to_string()),
                }
            }
            ConfirmAction::RevertCommit { hash, short } => {
                match commit::revert_commit(&self.runner, &hash) {
                    Ok(msg) => {
                        self.refresh_all();
                        self.set_toast(format!("Reverted {short}: {msg}"), false);
                    }
                    Err(e) => self.show_error("Revert Commit Error", e.to_string()),
                }
            }
            ConfirmAction::DropCommit { hash, short } => {
                match commit::drop_commit(&self.runner, &hash) {
                    Ok(()) => {
                        self.diff_source = DiffSource::Commits;
                        self.refresh_all();
                        self.set_toast(format!("Dropped commit {short}"), false);
                    }
                    Err(e) => self.show_error("Drop Commit Error", e.to_string()),
                }
            }
            ConfirmAction::DropStash(reference) => {
                match commit::stash_drop(&self.runner, &reference) {
                    Ok(()) => {
                        self.refresh_all();
                        self.set_toast(format!("Dropped {reference}"), false);
                    }
                    Err(e) => self.show_error("Stash Drop Error", e.to_string()),
                }
            }
        }
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) {
        let switching = self.pending_switch.is_some();
        let pos = Position::new(mouse.column, mouse.row);

        // If a modal is open, allow left-clicking to dismiss Help/Error modals;
        // ignore other mouse clicks so confirmations/inputs aren't accidentally triggered.
        if let Some(modal) = &self.modal {
            if matches!(modal, ModalState::HookOutput { .. }) {
                let key = match mouse.kind {
                    MouseEventKind::ScrollUp => KeyCode::PageUp,
                    MouseEventKind::ScrollDown => KeyCode::PageDown,
                    _ => return,
                };
                self.handle_modal_key(KeyEvent::new(key, KeyModifiers::NONE));
                return;
            }
            if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                && matches!(modal, ModalState::Help | ModalState::Error { .. })
            {
                self.modal = None;
            }
            return;
        }

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.layout.file_manager_panel.contains(pos) {
                    self.active_panel = Panel::FileManager;
                    self.diff_source = DiffSource::FileManager;
                    if let Some(idx) = clicked_list_index(
                        self.layout.file_manager_list,
                        self.fm_list_state.offset(),
                        mouse.row,
                        self.file_manager.entries.len(),
                    ) {
                        let is_double = self.register_click(Panel::FileManager, idx);
                        self.file_manager.selected = idx;
                        if is_double {
                            match self.file_manager.enter_selected_dir() {
                                Ok(true) => self.file_manager.refresh(
                                    &self.runner,
                                    &self.tracked_index,
                                    &self.working_files,
                                ),
                                Ok(false) => {}
                                Err(msg) => self.set_toast(msg, true),
                            }
                        }
                    }
                    self.refresh_diff();
                } else if self.layout.working_dir_panel.contains(pos) {
                    self.active_panel = Panel::WorkingDir;
                    self.diff_source = DiffSource::WorkingDir;
                    if let Some(idx) = clicked_list_index(
                        self.layout.working_dir_list,
                        self.wd_list_state.offset(),
                        mouse.row,
                        self.working_files.len(),
                    ) {
                        let is_double = !switching && self.register_click(Panel::WorkingDir, idx);
                        self.working_selected = idx;
                        self.refresh_diff();
                        if is_double && let Some(file) = self.working_files.get(idx).cloned() {
                            self.toggle_working_file_stage(file, "Discard Changes");
                        }
                    } else {
                        self.refresh_diff();
                    }
                } else if self.layout.branches_panel.contains(pos) {
                    self.active_panel = Panel::Branches;
                    if let Some(idx) = clicked_list_index(
                        self.layout.branches_list,
                        self.br_list_state.offset(),
                        mouse.row,
                        self.branches.len(),
                    ) {
                        let is_double = !switching && self.register_click(Panel::Branches, idx);
                        self.branch_selected = idx;
                        if is_double
                            && let Some(br) = self.branches.get(idx).cloned()
                            && !br.is_current
                        {
                            self.switch_branch(br.name);
                        }
                    }
                } else if self.layout.commits_panel.contains(pos) {
                    self.active_panel = Panel::Commits;
                    self.diff_source = DiffSource::Commits;
                    if let Some(idx) = clicked_list_index(
                        self.layout.commits_list,
                        self.cm_list_state.offset(),
                        mouse.row,
                        self.commits.len(),
                    ) {
                        self.register_click(Panel::Commits, idx);
                        self.commit_selected = idx;
                    }
                    self.refresh_diff();
                } else if self.layout.diff_panel.contains(pos) {
                    if self.active_panel != Panel::Diff {
                        self.return_panel_from_diff = self.active_panel;
                    }
                    self.active_panel = Panel::Diff;
                }
            }
            MouseEventKind::ScrollDown => {
                if self.layout.file_manager_panel.contains(pos) {
                    self.file_manager.move_down();
                    self.diff_source = DiffSource::FileManager;
                    self.refresh_diff();
                } else if self.layout.working_dir_panel.contains(pos) {
                    if !self.working_files.is_empty()
                        && self.working_selected + 1 < self.working_files.len()
                    {
                        self.working_selected += 1;
                        self.diff_source = DiffSource::WorkingDir;
                        self.refresh_diff();
                    }
                } else if self.layout.branches_panel.contains(pos) {
                    if !self.branches.is_empty()
                        && self.branch_selected + 1 < self.branches.len()
                    {
                        self.branch_selected += 1;
                    }
                } else if self.layout.commits_panel.contains(pos) {
                    if !self.commits.is_empty() && self.commit_selected + 1 < self.commits.len() {
                        self.commit_selected += 1;
                        self.diff_source = DiffSource::Commits;
                        self.refresh_diff();
                    }
                } else if self.layout.diff_panel.contains(pos) {
                    let max_y = self.diff.lines.len().saturating_sub(1) as u16;
                    self.diff_scroll_y = self.diff_scroll_y.saturating_add(3).min(max_y);
                }
            }
            MouseEventKind::ScrollUp => {
                if self.layout.file_manager_panel.contains(pos) {
                    self.file_manager.move_up();
                    self.diff_source = DiffSource::FileManager;
                    self.refresh_diff();
                } else if self.layout.working_dir_panel.contains(pos) {
                    if self.working_selected > 0 {
                        self.working_selected -= 1;
                        self.diff_source = DiffSource::WorkingDir;
                        self.refresh_diff();
                    }
                } else if self.layout.branches_panel.contains(pos) {
                    self.branch_selected = self.branch_selected.saturating_sub(1);
                } else if self.layout.commits_panel.contains(pos) {
                    if self.commit_selected > 0 {
                        self.commit_selected -= 1;
                        self.diff_source = DiffSource::Commits;
                        self.refresh_diff();
                    }
                } else if self.layout.diff_panel.contains(pos) {
                    self.diff_scroll_y = self.diff_scroll_y.saturating_sub(3);
                }
            }
            _ => {}
        }
    }

    fn register_click(&mut self, panel: Panel, idx: usize) -> bool {
        let now = Instant::now();
        let is_double = match self.last_click {
            Some((p, i, ts)) => {
                p == panel && i == idx && now.duration_since(ts) <= Duration::from_millis(400)
            }
            None => false,
        };
        if is_double {
            self.last_click = None;
        } else {
            self.last_click = Some((panel, idx, now));
        }
        is_double
    }

    pub fn run_event_loop<B: std::io::Write>(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<B>>,
    ) -> Result<()> {
        while !self.should_quit {
            self.tick();
            terminal.draw(|f| ui::render(f, self))?;

            if let Some(ext) = self.pending_external.take() {
                let res = match ext {
                    ExternalRequest::EditFile(path) => editor::open_file_in_editor(terminal, &path),
                    ExternalRequest::CommitInEditor => {
                        editor::commit_in_editor(terminal, &self.runner)
                    }
                    ExternalRequest::SearchFiles => {
                        let result = editor::with_suspended_tui(terminal, || {
                            self.file_manager
                                .pick_file(self.recursive_search, self.recursive_search_scope)
                        })
                        .and_then(|path| {
                            if let Some(path) = path {
                                self.file_manager.reveal_search_path(&path)?;
                                self.file_manager.refresh(
                                    &self.runner,
                                    &self.tracked_index,
                                    &self.working_files,
                                );
                                self.diff_source = DiffSource::FileManager;
                                self.refresh_diff();
                            }
                            Ok(())
                        });
                        if let Err(err) = result {
                            self.show_error("Recursive File Search", err.to_string());
                        }
                        continue;
                    }
                };
                self.refresh_all();
                match res {
                    Ok(()) => self.set_toast("Returned from $EDITOR", false),
                    Err(e) => self.show_error("Editor Error", e.to_string()),
                }
                continue;
            }

            if event::poll(Duration::from_millis(80))? {
                match event::read()? {
                    Event::Key(key) => self.handle_key(key),
                    Event::Mouse(mouse) => self.handle_mouse(mouse),
                    Event::FocusGained => self.trigger_background_refresh(),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

fn clamp_index(idx: usize, len: usize) -> usize {
    if len == 0 { 0 } else { idx.min(len - 1) }
}

fn restore_selection<T>(
    items: &[T],
    prev_key: Option<&str>,
    key_fn: impl Fn(&T) -> &str,
    fallback: usize,
) -> usize {
    if let Some(prev) = prev_key.filter(|k| !k.is_empty())
        && let Some(pos) = items.iter().position(|item| key_fn(item) == prev)
    {
        return pos;
    }
    clamp_index(fallback, items.len())
}

fn clicked_list_index(list_rect: Rect, offset: usize, row: u16, len: usize) -> Option<usize> {
    if len == 0 || row < list_rect.y || row >= list_rect.y + list_rect.height {
        return None;
    }
    let idx = offset + (row - list_rect.y) as usize;
    if idx < len { Some(idx) } else { None }
}
