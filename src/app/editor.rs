use std::io::stdout;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use crossterm::event::{
    DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::git::GitRunner;

fn resolve_editor() -> String {
    std::env::var("VISUAL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("EDITOR")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "vi".to_string())
}

pub(super) fn with_suspended_tui<B, F, T>(
    terminal: &mut Terminal<CrosstermBackend<B>>,
    f: F,
) -> Result<T>
where
    B: std::io::Write,
    F: FnOnce() -> Result<T>,
{
    disable_raw_mode()?;
    execute!(
        stdout(),
        DisableMouseCapture,
        DisableFocusChange,
        LeaveAlternateScreen
    )?;

    let res = f();

    enable_raw_mode()?;
    execute!(
        stdout(),
        EnterAlternateScreen,
        EnableFocusChange,
        EnableMouseCapture
    )?;
    terminal.clear()?;

    res
}

pub fn open_file_in_editor<B: std::io::Write>(
    terminal: &mut Terminal<CrosstermBackend<B>>,
    path: &Path,
) -> Result<()> {
    let editor = resolve_editor();
    with_suspended_tui(terminal, || {
        let mut parts = editor.split_whitespace();
        let bin = parts.next().unwrap_or("vi");
        let args: Vec<&str> = parts.collect();
        let status = Command::new(bin)
            .args(args)
            .arg(path)
            .status()
            .with_context(|| format!("Failed to launch editor '{editor}'"))?;
        if !status.success() {
            bail!("Editor exited with status {status}");
        }
        Ok(())
    })
}

pub fn commit_in_editor<B: std::io::Write>(
    terminal: &mut Terminal<CrosstermBackend<B>>,
    runner: &GitRunner,
) -> Result<()> {
    with_suspended_tui(terminal, || {
        let status = Command::new("git")
            .arg("--git-dir")
            .arg(&runner.bare_repo)
            .arg("--work-tree")
            .arg(&runner.work_tree)
            .arg("commit")
            .current_dir(&runner.work_tree)
            .status()
            .context("Failed to execute `git commit` in $EDITOR")?;
        if !status.success() {
            bail!("git commit cancelled or failed (status {status})");
        }
        Ok(())
    })
}

pub fn rebase_interactive_in_editor<B: std::io::Write>(
    terminal: &mut Terminal<CrosstermBackend<B>>,
    runner: &GitRunner,
    base_arg: &str,
) -> Result<()> {
    with_suspended_tui(terminal, || {
        let status = Command::new("git")
            .arg("--git-dir")
            .arg(&runner.bare_repo)
            .arg("--work-tree")
            .arg(&runner.work_tree)
            .args(["rebase", "-i", base_arg])
            .current_dir(&runner.work_tree)
            .status()
            .context("Failed to execute `git rebase -i` in $EDITOR")?;
        if !status.success() {
            if runner.bare_repo.join("rebase-merge").exists()
                || runner.bare_repo.join("rebase-apply").exists()
            {
                let _ = runner.run_raw(&["rebase", "--abort"]);
                bail!("Interactive rebase conflicted or failed — rebase was aborted cleanly.");
            }
            bail!("git rebase -i cancelled or failed (status {status})");
        }
        Ok(())
    })
}
