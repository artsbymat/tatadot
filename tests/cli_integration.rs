use std::fs;
use std::path::Path;
use std::process::Command;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tempfile::tempdir;

use tatadot::app::{App, CommitField, ConfirmAction, DiffSource, ModalState, Panel};
use tatadot::config::{Config, ResolvedRepo, canonicalize_path};
use tatadot::git::{GitRunner, branch, commit, diff, remote, status};
use tatadot::ui;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_tatadot")
}

fn read_normalized(path: &Path) -> String {
    fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn git_in(bare: &Path, wt: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(bare)
        .arg("--work-tree")
        .arg(wt)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn init_fails_when_git_identity_missing_without_flags() {
    let dir = tempdir().unwrap();
    let wt = dir.path().join("home");
    fs::create_dir_all(&wt).unwrap();
    let cfg = dir.path().join("config.toml");
    let empty_gitcfg = dir.path().join("empty.gitconfig");
    fs::write(&empty_gitcfg, "").unwrap();

    let out = Command::new(bin())
        .args(["-r", ".dotfiles", "-b", "cachyos-lenovo"])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .env("GIT_CONFIG_GLOBAL", &empty_gitcfg)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();

    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("user.name") || stderr.contains("user.email"),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn init_multi_repo_list_and_remove_workflow() {
    let dir = tempdir().unwrap();
    let wt1 = dir.path().join("home");
    let wt2 = dir.path().join("nvim");
    fs::create_dir_all(&wt1).unwrap();
    fs::create_dir_all(&wt2).unwrap();
    let cfg = dir.path().join("config.toml");
    let empty_gitcfg = dir.path().join("empty.gitconfig");
    fs::write(&empty_gitcfg, "").unwrap();

    // 1. Setup repo 1 with -r -b -n -e -p
    let out1 = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
            "-p",
            "home-dot",
        ])
        .arg(&wt1)
        .env("TATADOT_CONFIG", &cfg)
        .env("GIT_CONFIG_GLOBAL", &empty_gitcfg)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out1.status.success(),
        "init 1 failed: {}",
        String::from_utf8_lossy(&out1.stderr)
    );

    let bare1 = wt1.join(".dotfiles");
    assert!(bare1.is_dir());
    assert_eq!(
        git_in(&bare1, &wt1, &["config", "--local", "--get", "status.showUntrackedFiles"]),
        "no"
    );
    let exclude = fs::read_to_string(bare1.join("info").join("exclude")).unwrap();
    assert!(exclude.contains("/.dotfiles"));
    assert!(exclude.contains("/.dotfiles-backup"));
    // Must not pollute work-tree with .gitignore
    assert!(!wt1.join(".gitignore").exists());

    // 2. Setup repo 2 (multi-repo) with auto device branch
    let out2 = Command::new(bin())
        .args([
            "init",
            "-r",
            ".nvim-bare",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
            "-p",
            "nvim-dot",
        ])
        .arg(&wt2)
        .env("TATADOT_CONFIG", &cfg)
        .env("GIT_CONFIG_GLOBAL", &empty_gitcfg)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out2.status.success(),
        "init 2 failed: {}",
        String::from_utf8_lossy(&out2.stderr)
    );

    // 3. `tatadot list` shows both projects
    let list_out = Command::new(bin())
        .arg("list")
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(list_out.status.success());
    let list_str = String::from_utf8_lossy(&list_out.stdout);
    assert!(list_str.contains("home-dot"));
    assert!(list_str.contains("nvim-dot"));

    // 4. `tatadot remove home-dot` unregisters only from config.toml; bare repo stays on disk
    let rm_out = Command::new(bin())
        .args(["remove", "home-dot"])
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(rm_out.status.success());
    assert!(bare1.is_dir(), "bare repo on disk must NOT be deleted");

    let loaded = Config::load_from(&cfg).unwrap();
    assert_eq!(loaded.repos.len(), 1);
    assert_eq!(loaded.repos[0].name, "nvim-dot");
}

#[test]
fn unborn_head_tracking_unstage_commit_branch_and_untrack() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    fs::create_dir_all(&wt).unwrap();
    let cfg_path = dir.path().join("config.toml");

    let bare = wt.join(".dotfiles");
    // Use binary init with isolated config file
    let init_out = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert!(init_out.status.success());
    let cfg = Config::load_from(&cfg_path).unwrap();
    assert_eq!(cfg.repos.len(), 1);

    let runner = GitRunner::new(bare.clone(), wt.clone());

    // Unborn state: 0 commits, branch still shown as unborn, commit list empty (no crash)
    assert!(!runner.has_commits());
    let branches = branch::list_branches(&runner).unwrap();
    assert_eq!(branches.len(), 1);
    assert_eq!(branches[0].name, "cachyos-lenovo");
    assert!(branches[0].is_unborn);
    assert!(commit::list_commits(&runner, 50).unwrap().is_empty());

    // Create dotfile & track it
    let zshrc = wt.join(".zshrc");
    fs::write(&zshrc, "export EDITOR=nvim\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();

    let wf = status::status_files(&runner).unwrap();
    assert_eq!(wf.len(), 1);
    assert_eq!(wf[0].index, 'A');

    // Unstage on unborn HEAD must succeed via git rm --cached and keep file on disk
    status::toggle_stage(&runner, &wf[0]).unwrap();
    assert!(zshrc.exists());
    assert!(status::status_files(&runner).unwrap().is_empty());

    // Re-track & create first commit
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "feat: add zshrc", "").unwrap();
    assert!(runner.has_commits());

    let commits = commit::list_commits(&runner, 50).unwrap();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].subject, "feat: add zshrc");

    let cdiff = diff::diff_commit(&runner, &commits[0].hash, &commits[0].short_hash).unwrap();
    assert!(cdiff.lines.iter().any(|l| l.contains("+export EDITOR=nvim")));

    // Branch operations: create, rename, checkout, delete
    branch::create_branch(&runner, "arch-desktop").unwrap();
    branch::rename_branch(&runner, "arch-desktop", "arch-thinkpad").unwrap();
    branch::checkout_branch(&runner, "cachyos-lenovo").unwrap();
    branch::delete_branch(&runner, "arch-thinkpad", false).unwrap();

    // Untrack file: removed from git index, file on disk MUST remain intact
    status::untrack_path(&runner, ".zshrc", false).unwrap();
    assert!(zshrc.exists());
    assert!(!status::tracked_index(&runner).unwrap().contains_file(".zshrc"));
}

#[test]
fn clone_sets_origin_fetch_refspec_and_backs_up_conflicts() {
    let dir = tempdir().unwrap();

    // Build a local bare "remote" repository with 1 commit on branch cachyos-lenovo
    let seed_wt = dir.path().join("seed_wt");
    let remote_bare = dir.path().join("remote.git");
    fs::create_dir_all(seed_wt.join(".config/nvim")).unwrap();
    fs::write(seed_wt.join(".zshrc"), "# remote zshrc\n").unwrap();
    fs::write(seed_wt.join(".config/nvim/init.lua"), "-- remote nvim\n").unwrap();

    let seed_cfg_path = dir.path().join("seed_cfg.toml");
    let seed_init = Command::new(bin())
        .args([
            "-r",
            remote_bare.to_str().unwrap(),
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
            "-p",
            "seed",
        ])
        .arg(&seed_wt)
        .env("TATADOT_CONFIG", &seed_cfg_path)
        .output()
        .unwrap();
    assert!(
        seed_init.status.success(),
        "seed init failed: {}",
        String::from_utf8_lossy(&seed_init.stderr)
    );
    // Cleanly commit into remote_bare
    let seed_runner = GitRunner::new(remote_bare.clone(), seed_wt.clone());
    status::track_path(&seed_runner, ".zshrc").unwrap();
    status::track_path(&seed_runner, ".config/nvim/init.lua").unwrap();
    commit::commit_message(&seed_runner, "init dotfiles", "").unwrap();

    // Prepare destination machine with conflicting local dotfiles
    let target_wt = dir.path().join("new_home");
    fs::create_dir_all(target_wt.join(".config/nvim")).unwrap();
    fs::write(target_wt.join(".zshrc"), "# local conflicting zshrc\n").unwrap();
    fs::write(
        target_wt.join(".config/nvim/init.lua"),
        "-- local conflicting nvim\n",
    )
    .unwrap();

    let clone_cfg = dir.path().join("clone_config.toml");
    let backup_dir = target_wt.join(".dotfiles-backup/test-run");

    let out = Command::new(bin())
        .args([
            "clone",
            remote_bare.to_str().unwrap(),
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
            "-p",
            "restored",
            "--backup-dir",
            backup_dir.to_str().unwrap(),
        ])
        .arg(&target_wt)
        .env("TATADOT_CONFIG", &clone_cfg)
        .env("LC_ALL", "C")
        .output()
        .unwrap();

    let clone_stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "clone failed: {clone_stderr}"
    );
    assert!(
        clone_stderr.contains("Cloning into bare repository"),
        "expected git clone progress on stderr, got: {clone_stderr}"
    );

    // Remote files checked out into work-tree
    assert_eq!(
        read_normalized(&target_wt.join(".zshrc")),
        "# remote zshrc\n"
    );
    assert_eq!(
        read_normalized(&target_wt.join(".config/nvim/init.lua")),
        "-- remote nvim\n"
    );

    // Original conflicting files safely preserved in backup directory
    assert_eq!(
        fs::read_to_string(backup_dir.join(".zshrc")).unwrap(),
        "# local conflicting zshrc\n"
    );
    assert_eq!(
        fs::read_to_string(backup_dir.join(".config/nvim/init.lua")).unwrap(),
        "-- local conflicting nvim\n"
    );

    // Verify origin/* refspec and upstream tracking
    let cloned_bare = target_wt.join(".dotfiles");
    assert_eq!(
        git_in(&cloned_bare, &target_wt, &["config", "--get", "remote.origin.fetch"]),
        "+refs/heads/*:refs/remotes/origin/*"
    );
    let cloned_runner = GitRunner::new(cloned_bare, target_wt);
    let branches = branch::list_branches(&cloned_runner).unwrap();
    assert_eq!(branches[0].upstream.as_deref(), Some("origin/cachyos-lenovo"));
    assert_eq!(branches[0].sync_indicator(), "✓");
}

#[test]
fn tui_renders_cleanly_across_panels_modals_and_small_terminal() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    fs::create_dir_all(&wt).unwrap();
    let cfg_path = dir.path().join("config.toml");

    let init_out = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
            "-p",
            "smoke",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert!(init_out.status.success());

    fs::write(wt.join(".zshrc"), "export EDITOR=nvim\n").unwrap();

    let resolved = ResolvedRepo {
        name: "smoke".into(),
        work_tree: wt.clone(),
        bare_repo: wt.join(".dotfiles"),
    };
    let mut app = App::new(resolved, true);

    let backend = TestBackend::new(120, 36);
    let mut terminal = Terminal::new(backend).unwrap();

    // Render all 5 panels focused
    for panel in [
        Panel::FileManager,
        Panel::WorkingDir,
        Panel::Branches,
        Panel::Commits,
        Panel::Diff,
    ] {
        app.active_panel = panel;
        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    }

    // Mouse click on panel [3] Branches switches focus
    let br_rect = app.layout.branches_panel;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: br_rect.x + 2,
        row: br_rect.y + 1,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.active_panel, Panel::Branches);

    // Mouse click on panel [5] Diff switches focus
    let diff_rect = app.layout.diff_panel;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: diff_rect.x + 2,
        row: diff_rect.y + 2,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.active_panel, Panel::Diff);

    // Render modals
    app.modal = Some(ModalState::Help);
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();

    // Clicking dismisses Help modal
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 10,
        row: 10,
        modifiers: KeyModifiers::NONE,
    });
    assert!(app.modal.is_none());

    app.modal = Some(ModalState::Commit {
        summary: "feat: initial".into(),
        description: "body".into(),
        field: CommitField::Summary,
    });
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();

    // Render narrow terminal warning guard (< 80x24)
    let small_backend = TestBackend::new(60, 18);
    let mut small_term = Terminal::new(small_backend).unwrap();
    small_term.draw(|f| ui::render(f, &mut app)).unwrap();
}

#[test]
fn working_directory_and_diff_auto_refresh_on_external_file_change() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    fs::create_dir_all(&wt).unwrap();
    let cfg_path = dir.path().join("config.toml");

    let init_out = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "rahmat@example.com",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert!(init_out.status.success());

    let bare = wt.join(".dotfiles");
    let runner = GitRunner::new(bare.clone(), wt.clone());
    let zshrc = wt.join(".zshrc");
    fs::write(&zshrc, "export EDITOR=vim\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "init", "").unwrap();

    let resolved = ResolvedRepo {
        name: "live".into(),
        work_tree: wt.clone(),
        bare_repo: bare,
    };
    let mut app = App::new(resolved, true);
    assert!(app.working_files.is_empty());
    // Startup on clean repo defaults to [1] File Manager and previews the selected file in [5] (via bat when available)
    assert_eq!(app.active_panel, Panel::FileManager);
    assert!(app.diff.is_preview);
    assert!(app
        .diff
        .lines
        .iter()
        .any(|l| ui::diff::parse_ansi_line(l).to_string().contains("export EDITOR=vim")));

    // Simulate external editor modifying .zshrc while tatadot is open
    fs::write(&zshrc, "export EDITOR=nvim\n").unwrap();

    // Trigger background refresh and verify both Working Directory list & File Manager preview update live
    app.trigger_background_refresh();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while app.working_files.is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(25));
        app.tick();
    }

    assert_eq!(app.working_files.len(), 1);
    assert_eq!(app.working_files[0].path, ".zshrc");
    assert_eq!(app.working_files[0].worktree, 'M');
    assert!(app.diff.is_preview);
    assert!(app
        .diff
        .lines
        .iter()
        .any(|l| ui::diff::parse_ansi_line(l).to_string().contains("export EDITOR=nvim")));

    // Switch to [2] Working Directory and verify [5] switches to git diff
    app.active_panel = Panel::WorkingDir;
    app.diff_source = DiffSource::WorkingDir;
    app.refresh_diff();
    assert!(!app.diff.is_preview);
    assert!(app.diff.lines.iter().any(|l| l.contains("+export EDITOR=nvim")));
}

#[test]
fn clone_without_branch_and_with_new_device_branch_both_populate_work_tree() {
    let dir = tempdir().unwrap();

    // Seed remote bare repo on branch `lenovo`
    let seed_wt = dir.path().join("seed_wt");
    let remote_bare = dir.path().join("remote.git");
    fs::create_dir_all(seed_wt.join(".config")).unwrap();
    fs::write(seed_wt.join(".zshrc"), "# from remote\n").unwrap();
    fs::write(seed_wt.join(".config/starship.toml"), "add_newline = false\n").unwrap();

    let seed_cfg = dir.path().join("seed_cfg.toml");
    let seed_init = Command::new(bin())
        .args([
            "-r",
            remote_bare.to_str().unwrap(),
            "-b",
            "lenovo",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&seed_wt)
        .env("TATADOT_CONFIG", &seed_cfg)
        .output()
        .unwrap();
    assert!(seed_init.status.success());

    let seed_runner = GitRunner::new(remote_bare.clone(), seed_wt.clone());
    status::track_path(&seed_runner, ".zshrc").unwrap();
    status::track_path(&seed_runner, ".config/starship.toml").unwrap();
    commit::commit_message(&seed_runner, "init", "").unwrap();

    // Case 1: Clone WITHOUT -b -> must populate work-tree with default branch files
    let wt_default = dir.path().join("cloned_default");
    fs::create_dir_all(&wt_default).unwrap();
    let cfg1 = dir.path().join("cfg1.toml");
    let out1 = Command::new(bin())
        .args([
            "clone",
            remote_bare.to_str().unwrap(),
            "-r",
            ".dotfiles",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&wt_default)
        .env("TATADOT_CONFIG", &cfg1)
        .output()
        .unwrap();
    assert!(
        out1.status.success(),
        "clone without -b failed: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    assert_eq!(
        read_normalized(&wt_default.join(".zshrc")),
        "# from remote\n"
    );
    assert_eq!(
        read_normalized(&wt_default.join(".config/starship.toml")),
        "add_newline = false\n"
    );
    // Working tree must be clean immediately after clone
    let r1 = GitRunner::new(wt_default.join(".dotfiles"), wt_default.clone());
    assert!(status::status_files(&r1).unwrap().is_empty());

    // Case 2: Clone WITH -b asus (branch not on remote) -> creates new branch from default & populates work-tree
    let wt_new = dir.path().join("cloned_asus");
    fs::create_dir_all(&wt_new).unwrap();
    let cfg2 = dir.path().join("cfg2.toml");
    let out2 = Command::new(bin())
        .args([
            "clone",
            remote_bare.to_str().unwrap(),
            "-r",
            ".dotfiles",
            "-b",
            "asus",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&wt_new)
        .env("TATADOT_CONFIG", &cfg2)
        .output()
        .unwrap();
    assert!(
        out2.status.success(),
        "clone with new branch failed: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    assert_eq!(
        read_normalized(&wt_new.join(".zshrc")),
        "# from remote\n"
    );
    let r2 = GitRunner::new(wt_new.join(".dotfiles"), wt_new.clone());
    let (active_branch, is_unborn) = r2.current_branch();
    assert_eq!(active_branch, "asus");
    assert!(!is_unborn);
    assert!(status::status_files(&r2).unwrap().is_empty());
}

#[test]
fn working_dir_space_prompts_before_discarding_new_file() {
    let dir = tempdir().unwrap();
    let wt = dir.path().join("home");
    let bare = wt.join(".dotfiles");
    let cfg = dir.path().join("cfg.toml");
    fs::create_dir_all(&wt).unwrap();

    let out = Command::new(bin())
        .args(["-r", ".dotfiles", "-b", "dev", "-n", "Test", "-e", "t@e.com"])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(out.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "init", "").unwrap();

    // Newly added file (A ) + modified tracked file ( M)
    fs::write(wt.join(".bashrc"), "new\n").unwrap();
    status::track_path(&runner, ".bashrc").unwrap();
    fs::write(wt.join(".zshrc"), "v2\n").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare,
        },
        true,
    );
    app.active_panel = Panel::WorkingDir;

    let space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE);

    // Selecting newly added `.bashrc` and pressing <space> opens DiscardFile confirm modal
    app.working_selected = app
        .working_files
        .iter()
        .position(|f| f.path == ".bashrc")
        .unwrap();
    app.handle_key(space);
    assert!(matches!(
        app.modal,
        Some(ModalState::Confirm {
            ref title,
            action: ConfirmAction::DiscardFile(ref f),
            ..
        }) if title == "Discard Changes (space)" && f.path == ".bashrc"
    ));

    // Declining keeps `.bashrc` staged in Working Directory
    app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert!(app.working_files.iter().any(|f| f.path == ".bashrc"));

    // Confirming removes `.bashrc` from Working Directory while keeping the file on disk
    app.handle_key(space);
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert!(!app.working_files.iter().any(|f| f.path == ".bashrc"));
    assert!(wt.join(".bashrc").exists());

    // Modified tracked `.zshrc` still toggles stage/unstage directly with no modal
    app.working_selected = app
        .working_files
        .iter()
        .position(|f| f.path == ".zshrc")
        .unwrap();
    app.handle_key(space);
    assert!(app.modal.is_none());
    assert!(app.working_files[app.working_selected].is_staged());
    app.handle_key(space);
    assert!(app.modal.is_none());
    assert!(!app.working_files[app.working_selected].is_staged());

    // Key 'a' stages `.zshrc` (no prompt), then unstages `.zshrc` (no prompt when no new files)
    let key_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
    app.handle_key(key_a);
    assert!(app.modal.is_none());
    assert!(app.working_files[0].is_staged());
    app.handle_key(key_a);
    assert!(app.modal.is_none());
    assert!(!app.working_files[0].is_staged());

    // When all staged files include a newly added file (`A `), pressing 'a' prompts before unstaging
    status::track_path(&runner, ".bashrc").unwrap();
    app.refresh_all();
    app.handle_key(key_a); // stages `.zshrc` so all files are now staged
    assert!(app.modal.is_none());
    app.handle_key(key_a); // unstage all would drop `.bashrc` -> confirm modal
    assert!(matches!(
        app.modal,
        Some(ModalState::Confirm {
            ref title,
            action: ConfirmAction::UnstageAll,
            ..
        }) if title == "Unstage All (a)"
    ));
    app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    assert!(app.working_files.iter().any(|f| f.path == ".bashrc"));

    app.handle_key(key_a);
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert!(!app.working_files.iter().any(|f| f.path == ".bashrc"));
    assert!(wt.join(".bashrc").exists());
}

#[test]
fn commit_panel_persists_draft_across_close_and_restart_and_supports_terminal_bindings() {
    let dir = tempdir().unwrap();
    let wt = dir.path().join("home");
    let bare = wt.join(".dotfiles");
    let cfg = dir.path().join("cfg.toml");
    fs::create_dir_all(&wt).unwrap();

    let out = Command::new(bin())
        .args(["-r", ".dotfiles", "-b", "dev", "-n", "Test", "-e", "t@e.com"])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(out.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();

    let resolved = ResolvedRepo {
        name: "home".into(),
        work_tree: wt.clone(),
        bare_repo: bare.clone(),
    };
    let mut app = App::new(resolved.clone(), true);
    app.active_panel = Panel::WorkingDir;

    let type_str = |app: &mut App, s: &str| {
        for ch in s.chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
    };

    // Open commit panel, type summary & edit with Ctrl+W / Ctrl+Left
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    type_str(&mut app, "feat: add zshrc wrong");
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL));
    type_str(&mut app, "my ");

    // Switch to description and type two lines
    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    type_str(&mut app, "line one");
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    type_str(&mut app, "line two");

    // Close commit panel with Esc -> draft must persist
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.modal.is_none());

    // Reopen commit panel in same session -> restored
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    match &app.modal {
        Some(ModalState::Commit {
            summary,
            description,
            ..
        }) => {
            assert_eq!(summary.as_str(), "feat: add my zshrc ");
            assert_eq!(description.as_str(), "line one\nline two");
        }
        other => panic!("expected Commit modal, got {other:?}"),
    }

    // Edit summary and quit directly with Ctrl+C while panel is open -> draft saved to disk
    app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(app.should_quit);

    // Simulate restarting tatadot -> draft restored from disk
    let mut reopened = App::new(resolved.clone(), true);
    reopened.active_panel = Panel::WorkingDir;
    reopened.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    match &reopened.modal {
        Some(ModalState::Commit {
            summary,
            description,
            ..
        }) => {
            assert_eq!(summary.as_str(), "feat: add my zshrc");
            assert_eq!(description.as_str(), "line one\nline two");
        }
        other => panic!("expected restored Commit modal, got {other:?}"),
    }

    // Commit via Ctrl+S -> clears persisted draft
    reopened.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(reopened.modal.is_none());
    assert!(reopened.commit_draft.summary.is_empty());
    assert!(reopened.commit_draft.description.is_empty());

    // Fresh instance after successful commit starts with empty draft
    let fresh = App::new(resolved, true);
    assert!(fresh.commit_draft.summary.is_empty());
    assert!(fresh.commit_draft.description.is_empty());
}

#[test]
fn input_modal_and_file_search_support_terminal_bindings() {
    let dir = tempdir().unwrap();
    let wt = dir.path().join("home");
    let bare = wt.join(".dotfiles");
    let cfg = dir.path().join("cfg.toml");
    fs::create_dir_all(&wt).unwrap();

    let out = Command::new(bin())
        .args(["-r", ".dotfiles", "-b", "dev", "-n", "Test", "-e", "t@e.com"])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(out.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    fs::write(wt.join(".bashrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "init", "").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt,
            bare_repo: bare,
        },
        true,
    );

    let type_str = |app: &mut App, s: &str| {
        for ch in s.chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
    };

    // File Manager search bar supports Ctrl+W / Ctrl+Left editing
    app.active_panel = Panel::FileManager;
    app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
    type_str(&mut app, "zsh wrong");
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(app.file_manager.search_query.as_str(), "zsh");
    assert!(app.file_manager.entries.iter().any(|e| e.name == ".zshrc"));
    assert!(!app.file_manager.entries.iter().any(|e| e.name == ".bashrc"));
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    // Branches 'n' (ModalState::Input) supports Ctrl+W / Ctrl+Left editing
    app.active_panel = Panel::Branches;
    app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    type_str(&mut app, "arch-laptop typo");
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert_eq!(app.current_branch, "arch-laptop");
}

#[test]
fn commits_panel_drop_commit_rewrites_history_guards_root_and_aborts_on_conflict() {
    let dir = tempdir().unwrap();
    let wt = dir.path().join("home");
    let bare = wt.join(".dotfiles");
    let cfg = dir.path().join("cfg.toml");
    fs::create_dir_all(&wt).unwrap();

    let out = Command::new(bin())
        .args(["-r", ".dotfiles", "-b", "dev", "-n", "Test", "-e", "t@e.com"])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(out.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "c1: zshrc", "").unwrap();

    fs::write(wt.join(".bashrc"), "b1\n").unwrap();
    status::track_path(&runner, ".bashrc").unwrap();
    commit::commit_message(&runner, "c2: bashrc", "").unwrap();

    fs::write(wt.join(".vimrc"), "v1\n").unwrap();
    status::track_path(&runner, ".vimrc").unwrap();
    commit::commit_message(&runner, "c3: vimrc", "").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare.clone(),
        },
        true,
    );
    app.active_panel = Panel::Commits;
    assert_eq!(app.commits.len(), 3);

    // Selecting middle commit `c2: bashrc` (index 1) and pressing 'd' prompts & drops it
    app.commit_selected = 1;
    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert!(matches!(
        app.modal,
        Some(ModalState::Confirm {
            action: ConfirmAction::DropCommit { .. },
            ..
        })
    ));
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    let subjects: Vec<&str> = app.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, vec!["c3: vimrc", "c1: zshrc"]);
    assert!(wt.join(".vimrc").exists());
    assert!(wt.join(".zshrc").exists());
    assert!(!wt.join(".bashrc").exists());

    // Selecting root commit (`c1: zshrc`, last index) refuses without opening confirm modal
    app.commit_selected = app.commits.len() - 1;
    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert!(app.toast.as_ref().is_some_and(|t| t.is_error));

    // Conflict scenario: edit `.zshrc` in two consecutive commits, then drop the middle one
    fs::write(wt.join(".zshrc"), "v2\n").unwrap();
    status::stage_file(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "c4: zshrc v2", "").unwrap();

    fs::write(wt.join(".zshrc"), "v3\n").unwrap();
    status::stage_file(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "c5: zshrc v3", "").unwrap();

    app.refresh_all();
    app.commit_selected = 1; // c4: zshrc v2
    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    // Must show error modal (with no raw '\r' that could glitch TUI), abort rebase cleanly, and leave `.zshrc` intact
    assert!(matches!(
        app.modal,
        Some(ModalState::Error { ref message, .. }) if !message.contains('\r')
    ));
    assert!(!bare.join("rebase-merge").exists());
    assert!(!bare.join("rebase-apply").exists());
    assert_eq!(read_normalized(&wt.join(".zshrc")), "v3\n");
}

#[test]
fn amend_requires_confirmation_and_pull_reconciles_divergent_branches() {
    let dir = tempdir().unwrap();
    let remote_bare = dir.path().join("remote.git");
    let wt = dir.path().join("home");
    let bare = wt.join(".dotfiles");
    let cfg = dir.path().join("cfg.toml");
    fs::create_dir_all(&wt).unwrap();

    assert!(
        Command::new("git")
            .args(["init", "--bare", "-b", "dev"])
            .arg(&remote_bare)
            .output()
            .unwrap()
            .status
            .success()
    );

    let out = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "dev",
            "-n",
            "Test",
            "-e",
            "t@e.com",
            "-u",
            remote_bare.to_str().unwrap(),
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(out.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "init", "").unwrap();
    remote::push(&runner).unwrap();

    // Create a divergent commit on remote (`README.md`)
    let seed = dir.path().join("seed");
    assert!(
        Command::new("git")
            .args(["clone"])
            .arg(&remote_bare)
            .arg(&seed)
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::write(seed.join("README.md"), "# remote\n").unwrap();
    for args in [
        &["config", "user.name", "Remote"][..],
        &["config", "user.email", "r@e.com"][..],
        &["add", "README.md"][..],
        &["commit", "-m", "remote readme"][..],
        &["push", "origin", "dev"][..],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&seed)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    // Create local commit + staged edit to test Amend ('A') confirmation
    fs::write(wt.join(".zshrc"), "v2\n").unwrap();
    status::stage_file(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "local change", "").unwrap();

    fs::write(wt.join(".zshrc"), "v2-amended\n").unwrap();
    status::stage_file(&runner, ".zshrc").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare,
        },
        true,
    );
    app.active_panel = Panel::WorkingDir;
    app.handle_key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::NONE));
    assert!(matches!(
        app.modal,
        Some(ModalState::Confirm {
            ref note,
            action: ConfirmAction::AmendLastCommit,
            ..
        }) if note.contains("force")
    ));
    // Confirming amends without adding a new commit
    let before_count = app.commits.len();
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert_eq!(app.commits.len(), before_count);

    // Pull on divergent branches reconciles cleanly, then Push succeeds
    remote::pull(&runner).unwrap();
    assert!(wt.join("README.md").exists());
    remote::push(&runner).unwrap();
}

#[test]
fn tatadot_config_env_overrides_xdg_config() {
    let dir = tempdir().unwrap();
    let default_dir = dir.path().join("tatadot");
    fs::create_dir(&default_dir).unwrap();
    fs::write(default_dir.join("config.toml"), "invalid config").unwrap();
    let custom_config = dir.path().join("custom.toml");
    fs::write(&custom_config, "repos = []\n").unwrap();

    let out = Command::new(bin())
        .arg("list")
        .env("XDG_CONFIG_HOME", dir.path())
        .env("TATADOT_CONFIG", &custom_config)
        .output()
        .expect("command should run");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("No repositories registered"));
}

#[cfg(unix)]
#[test]
fn branch_switch_hooks_follow_the_destination_and_report_failures() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};
    use tatadot::config::SwitchHooks;

    fn select_branch(app: &mut App, target: &str, key: KeyCode) {
        app.branch_selected = app
            .branches
            .iter()
            .position(|br| br.name == target)
            .unwrap();
        app.handle_key(KeyEvent::new(key, KeyModifiers::NONE));
        wait_for_switch(app, target);
    }

    fn wait_for_switch(app: &mut App, target: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.switch_stage.is_some() {
            assert!(Instant::now() < deadline, "switch to {target} timed out");
            app.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    let dir = tempdir().unwrap();
    let wt = dir.path().join("home");
    let bare = dir.path().join("repo.git");
    fs::create_dir(&wt).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "--bare", "--initial-branch=current"])
            .arg(&bare)
            .output()
            .unwrap()
            .status
            .success()
    );
    let runner = GitRunner::new(bare.clone(), wt.clone());
    git_in(&bare, &wt, &["config", "user.name", "Tatadot Test"]);
    git_in(&bare, &wt, &["config", "user.email", "test@example.com"]);
    fs::write(wt.join("settings"), "current").unwrap();
    git_in(&bare, &wt, &["add", "settings"]);
    git_in(&bare, &wt, &["commit", "-m", "current configuration"]);
    git_in(&bare, &wt, &["branch", "windows"]);
    branch::create_branch(&runner, "minimalist").unwrap();
    fs::write(wt.join("settings"), "minimalist").unwrap();
    git_in(&bare, &wt, &["commit", "-am", "minimalist configuration"]);
    branch::checkout_branch(&runner, "current").unwrap();

    let pre = dir.path().join("pre");
    let post = dir.path().join("post");
    for (path, stage) in [(&pre, "pre"), (&post, "post")] {
        fs::write(
            path,
            format!("#!/bin/sh\nprintf '%s %s %s %s\\n' {stage} \"$1\" \"$2\" \"$(cat settings)\" >> hook.log\n"),
        ).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let mut config: Config = toml::from_str(&format!(
        "[[repos]]\nname = 'test'\nwork_tree = '{}'\nbare_repo = '{}'\n[repos.branch_hooks.minimalist]\npre_switch = '{}'\npost_switch = '{}'\n",
        wt.display(), bare.display(), pre.display(), post.display()
    )).unwrap();
    let mut registration = config.repos[0].clone();
    registration.branch_hooks.clear();
    config.upsert_repo(registration);
    let config_path = dir.path().join("config.toml");
    config.save_to(&config_path).unwrap();
    let config = Config::load_from(&config_path).unwrap();
    let mut app = App::new(
        ResolvedRepo {
            name: "test".into(),
            work_tree: wt.clone(),
            bare_repo: bare,
        },
        true,
    );
    app.branch_hooks = config.repos[0].branch_hooks.clone();
    app.active_panel = Panel::Branches;

    let mut terminal = Terminal::new(TestBackend::new(160, 40)).unwrap();
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();
    let area = app.layout.branches_list;
    let rendered: Vec<String> = (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                .collect()
        })
        .collect();
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("[hook] minimalist"))
    );
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("windows") && !line.contains("[hook]"))
    );

    for (path, gate, message) in [
        (&pre, "release-hook", "echo live stdout; echo live stderr >&2"),
        (&post, "release-post-hook", "echo post-hook is running"),
    ] {
        let original = fs::read_to_string(path).unwrap();
        fs::write(
            path,
            format!(
                "{original}{message}\n\
                 count=0\n\
                 while [ ! -f {gate} ]; do\n\
                     sleep 0.05\n\
                     count=$((count + 1))\n\
                     [ \"$count\" -lt 100 ] || exit 1\n\
                 done\n"
            ),
        )
        .unwrap();
    }

    app.branch_selected = app
        .branches
        .iter()
        .position(|br| br.name == "minimalist")
        .unwrap();
    let press = |app: &mut App, key| app.handle_key(KeyEvent::new(key, KeyModifiers::NONE));
    press(&mut app, KeyCode::Enter);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !app
        .hook_output
        .iter()
        .any(|line| line == "stderr: live stderr")
        || !app.hook_output.iter().any(|line| line == "live stdout")
    {
        assert!(
            Instant::now() < deadline,
            "output did not stream during pre-hook"
        );
        app.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.switch_stage, Some("Pre-hook"));
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(app.active_panel, Panel::Commits);
    press(&mut app, KeyCode::Char('3'));
    app.branch_selected = app
        .branches
        .iter()
        .position(|br| br.name == "windows")
        .unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(runner.current_branch().0, "current");

    press(&mut app, KeyCode::Char('O'));
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();
    let screen = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(screen.contains("Hook output · Pre-hook"));
    assert!(screen.contains("live stdout") && screen.contains("stderr: live stderr"));
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.switch_elapsed().unwrap().as_secs() == 0 {
        assert!(Instant::now() < deadline, "pre-hook timer did not advance");
        app.tick();
        std::thread::sleep(Duration::from_millis(10));
    }

    fs::write(wt.join("release-hook"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.switch_stage != Some("Post-hook") {
        assert!(Instant::now() < deadline, "post-hook did not start");
        app.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.switch_elapsed().unwrap().as_secs(), 0);
    assert_eq!(app.current_branch, "minimalist");
    assert_eq!(app.active_branch_info().unwrap().name, "minimalist");
    assert_eq!(app.branches[app.branch_selected].name, "windows");
    press(&mut app, KeyCode::Esc);
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();
    let area = app.layout.branches_list;
    let first_row: String = (area.x..area.right())
        .map(|x| terminal.backend().buffer()[(x, area.y)].symbol())
        .collect();
    assert!(first_row.contains("* [hook] minimalist"), "{first_row}");
    press(&mut app, KeyCode::Char('O'));
    fs::write(wt.join("release-post-hook"), "").unwrap();
    wait_for_switch(&mut app, "minimalist");
    assert!(matches!(app.modal, Some(ModalState::HookOutput { .. })));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.current_branch, "minimalist");
    let log = "pre current minimalist current\npost current minimalist minimalist\n";
    assert_eq!(fs::read_to_string(wt.join("hook.log")).unwrap(), log);
    select_branch(&mut app, "windows", KeyCode::Char(' '));
    assert_eq!(app.current_branch, "windows");
    assert_eq!(fs::read_to_string(wt.join("hook.log")).unwrap(), log);

    fs::write(&pre, "#!/bin/sh\necho missing dependency >&2\nexit 1\n").unwrap();
    select_branch(&mut app, "minimalist", KeyCode::Enter);
    assert_eq!(app.current_branch, "windows");
    assert!(
        matches!(app.modal.take(), Some(ModalState::Error { message, .. }) if message.contains("missing dependency"))
    );
    assert_eq!(fs::read_to_string(wt.join("hook.log")).unwrap(), log);

    app.branch_hooks.insert(
        "minimalist".into(),
        SwitchHooks {
            pre_switch: None,
            post_switch: Some(post.clone()),
        },
    );
    fs::write(wt.join("settings"), "local edit").unwrap();
    select_branch(&mut app, "minimalist", KeyCode::Enter);
    assert_eq!(app.current_branch, "windows");
    assert!(matches!(app.modal.take(), Some(ModalState::Error { .. })));
    assert_eq!(fs::read_to_string(wt.join("hook.log")).unwrap(), log);

    fs::write(wt.join("settings"), "current").unwrap();
    fs::write(&post, "#!/bin/sh\nexit 1\n").unwrap();
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();
    let area = app.layout.branches_list;
    let index = app
        .branches
        .iter()
        .position(|br| br.name == "minimalist")
        .unwrap();
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x + 1,
        row: area.y + u16::try_from(index - app.br_list_state.offset()).unwrap(),
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse(click);
    app.handle_mouse(click);
    wait_for_switch(&mut app, "minimalist");
    assert_eq!(app.current_branch, "minimalist");
    assert!(
        matches!(app.modal.take(), Some(ModalState::Error { message, .. }) if message.contains("Switched to 'minimalist'"))
    );
}

#[test]
fn commits_track_and_render_pushed_vs_unpushed_status() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    let bare = wt.join(".dotfiles");
    let remote_bare = dir.path().join("origin.git");
    let cfg = dir.path().join("config.toml");
    fs::create_dir_all(&wt).unwrap();

    let init_remote = Command::new("git")
        .args(["init", "--bare"])
        .arg(&remote_bare)
        .output()
        .unwrap();
    assert!(init_remote.status.success());

    let init = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(init.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "first local commit", "").unwrap();

    // Without remote, all commits are unpushed.
    let before_push = commit::list_commits(&runner, 50).unwrap();
    assert_eq!(before_push.len(), 1);
    assert!(!before_push[0].is_pushed);

    // Push to origin so upstream tracking is established.
    remote::add_origin(&runner, remote_bare.to_str().unwrap()).unwrap();
    remote::push(&runner).unwrap();

    let after_push = commit::list_commits(&runner, 50).unwrap();
    assert_eq!(after_push.len(), 1);
    assert!(after_push[0].is_pushed);

    // Create a new unpushed commit ahead of origin.
    fs::write(wt.join(".zshrc"), "v2\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "unpushed commit", "").unwrap();

    let mixed = commit::list_commits(&runner, 50).unwrap();
    assert_eq!(mixed.len(), 2);
    assert!(!mixed[0].is_pushed);
    assert!(mixed[1].is_pushed);

    // Verify the Commits panel renders unpushed hash in Red and pushed hash in Yellow.
    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare.clone(),
        },
        true,
    );
    app.active_panel = Panel::FileManager;
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();

    let area = app.layout.commits_list;
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(area.x + 1, area.y)].fg, ratatui::style::Color::Red);
    assert_eq!(
        buf[(area.x + 1, area.y + 1)].fg,
        ratatui::style::Color::Yellow
    );

    // On a new local branch without upstream yet, commits already on remote stay pushed
    // while new local commits are unpushed.
    branch::create_branch(&runner, "local-experiment").unwrap();
    fs::write(wt.join(".zshrc"), "v3\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "branch local commit", "").unwrap();

    let no_upstream = commit::list_commits(&runner, 50).unwrap();
    assert_eq!(no_upstream.len(), 3);
    assert!(!no_upstream[0].is_pushed);
    assert!(!no_upstream[1].is_pushed);
    assert!(no_upstream[2].is_pushed);
}

#[test]
fn custom_theme_loads_from_config_round_trips_and_renders_elements() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    let bare = wt.join(".dotfiles");
    let cfg_path = dir.path().join("config.toml");
    fs::create_dir_all(&wt).unwrap();

    fs::write(
        &cfg_path,
        r##"
[ui]
show_hidden = true

[ui.theme]
bg = "#1e1e2e"
border_active = "#a6e3a1"
selection_bg = "#313244"
selection_fg = "#cdd6f4"

[ui.theme.header]
logo = "#89dceb"

[ui.theme.commits]
hash_unpushed = "#fab387"

[ui.theme.diff]
added = "#40a02b"
"##,
    )
    .unwrap();

    let cfg = Config::load_from(&cfg_path).unwrap();
    let theme = cfg.ui.theme.resolve();

    // Round-trip save preserves custom theme values cleanly.
    let saved_path = dir.path().join("saved.toml");
    cfg.save_to(&saved_path).unwrap();
    let reloaded = Config::load_from(&saved_path).unwrap();
    assert_eq!(reloaded.ui.theme, cfg.ui.theme);

    // Invalid color values fail clearly during config load.
    let bad_path = dir.path().join("bad.toml");
    fs::write(&bad_path, "[ui.theme]\nborder_active = \"nope\"\n").unwrap();
    assert!(Config::load_from(&bad_path).is_err());

    let init = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert!(init.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join(".zshrc"), "v1\n").unwrap();
    status::track_path(&runner, ".zshrc").unwrap();
    commit::commit_message(&runner, "initial commit", "").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare.clone(),
        },
        true,
    );
    app.theme = theme;
    app.active_panel = Panel::FileManager;

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();

    let buf = terminal.backend().buffer();
    // Header logo uses custom #89dceb on custom #1e1e2e background.
    assert_eq!(buf[(1, 0)].fg, ratatui::style::Color::Rgb(0x89, 0xdc, 0xeb));
    assert_eq!(buf[(1, 0)].bg, ratatui::style::Color::Rgb(0x1e, 0x1e, 0x2e));
    // Active panel border uses custom #a6e3a1.
    let fm_panel = app.layout.file_manager_panel;
    assert_eq!(
        buf[(fm_panel.x, fm_panel.y)].fg,
        ratatui::style::Color::Rgb(0xa6, 0xe3, 0xa1)
    );
    // Unpushed commit hash uses custom #fab387.
    let cm_area = app.layout.commits_list;
    assert_eq!(
        buf[(cm_area.x + 1, cm_area.y)].fg,
        ratatui::style::Color::Rgb(0xfa, 0xb3, 0x87)
    );
}

#[test]
fn custom_keybinds_load_round_trip_drive_app_actions_and_update_hints() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    let bare = wt.join(".dotfiles");
    let cfg_path = dir.path().join("config.toml");
    fs::create_dir_all(&wt).unwrap();

    fs::write(
        &cfg_path,
        r#"
[ui]
show_hidden = true

[ui.keybinds.global]
quit = "Q"
help = "F1"
push = []

[ui.keybinds.navigation]
down = ["n", "down"]
up = ["e", "up"]

[ui.keybinds.file_manager]
search = "ctrl+s"
edit = "v"

[ui.keybinds.modal]
close = ["x", "esc"]
"#,
    )
    .unwrap();

    let cfg = Config::load_from(&cfg_path).unwrap();
    let saved_path = dir.path().join("saved.toml");
    cfg.save_to(&saved_path).unwrap();
    let reloaded = Config::load_from(&saved_path).unwrap();
    assert_eq!(reloaded.ui.keybinds, cfg.ui.keybinds);

    // Invalid keybind fails clearly during config load.
    let bad_path = dir.path().join("bad.toml");
    fs::write(&bad_path, "[ui.keybinds.global]\nquit = \"ctrl+bogus\"\n").unwrap();
    assert!(Config::load_from(&bad_path).is_err());

    let init = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert!(init.status.success());

    fs::write(wt.join("a.txt"), "a\n").unwrap();
    fs::write(wt.join("b.txt"), "b\n").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare.clone(),
        },
        true,
    );
    app.keybinds = cfg.ui.keybinds.resolve();
    app.active_panel = Panel::FileManager;

    // Default 'q' no longer quits; custom 'Q' does.
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
    assert!(!app.should_quit);

    // Custom navigation 'n' moves down, 'e' moves up.
    assert_eq!(app.file_manager.selected, 0);
    app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    assert_eq!(app.file_manager.selected, 1);
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
    assert_eq!(app.file_manager.selected, 0);

    // Custom 'ctrl+s' opens file search.
    app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(app.file_manager.search_active);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.file_manager.search_active);

    // Custom F1 opens Help modal, Help modal reflects custom keys, and custom 'x' closes it.
    app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE));
    assert!(matches!(app.modal, Some(ModalState::Help)));

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|frame| ui::render(frame, &mut app)).unwrap();
    let buf = terminal.backend().buffer();
    let screen: String = (0..36)
        .map(|y| {
            (0..120)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(screen.contains("Keybindings Reference (F1)"));
    assert!(screen.contains("Ctrl+s: filter"));

    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    assert!(app.modal.is_none());

    // Disabled push ('P') does nothing.
    app.handle_key(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::SHIFT));
    assert!(app.modal.is_none());

    // Custom 'Q' quits cleanly.
    app.handle_key(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT));
    assert!(app.should_quit);
}

#[test]
fn bundled_default_config_matches_runtime_defaults() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("config.toml");
    let cfg = Config::load_from(&path).expect("bundled config.toml must parse cleanly");
    let defaults = tatadot::config::UiConfig::default();

    assert_eq!(cfg.ui.show_hidden, defaults.show_hidden);
    assert_eq!(cfg.ui.recursive_search, defaults.recursive_search);
    assert_eq!(
        cfg.ui.recursive_search_scope,
        defaults.recursive_search_scope
    );
    assert_eq!(cfg.ui.theme.resolve(), tatadot::theme::Theme::default());
    assert_eq!(
        cfg.ui.keybinds.resolve(),
        tatadot::keybinds::Keybinds::default()
    );
    assert!(cfg.repos.is_empty());
}

#[test]
fn init_and_remove_store_repos_separately_without_modifying_config_toml() {
    let dir = tempdir().unwrap();
    let xdg_config = dir.path().join("xdg_config");
    let xdg_state = dir.path().join("xdg_state");
    let wt = dir.path().join("home");
    fs::create_dir_all(xdg_config.join("tatadot")).unwrap();
    fs::create_dir_all(&wt).unwrap();

    let cfg_path = xdg_config.join("tatadot").join("config.toml");
    let user_config = "# tracked in dotfiles\n[ui]\nshow_hidden = false\n";
    fs::write(&cfg_path, user_config).unwrap();

    let init = Command::new(bin())
        .args([
            "init",
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
            "-p",
            "home-dot",
        ])
        .arg(&wt)
        .env("XDG_CONFIG_HOME", &xdg_config)
        .env("XDG_STATE_HOME", &xdg_state)
        .env_remove("TATADOT_CONFIG")
        .env_remove("TATADOT_REPOS")
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );

    // config.toml must remain completely untouched.
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), user_config);

    // Dynamic [[repos]] must be written under XDG_STATE_HOME/tatadot/repos.toml.
    let repos_path = xdg_state.join("tatadot").join("repos.toml");
    assert!(repos_path.exists());
    let repos_raw = fs::read_to_string(&repos_path).unwrap();
    assert!(repos_raw.contains("home-dot"));

    // `tatadot list` reads repos.toml and lists the registered project.
    let list = Command::new(bin())
        .arg("list")
        .env("XDG_CONFIG_HOME", &xdg_config)
        .env("XDG_STATE_HOME", &xdg_state)
        .env_remove("TATADOT_CONFIG")
        .env_remove("TATADOT_REPOS")
        .output()
        .unwrap();
    assert!(list.status.success());
    assert!(String::from_utf8_lossy(&list.stdout).contains("home-dot"));

    // `tatadot remove` updates repos.toml while still leaving config.toml untouched.
    let remove = Command::new(bin())
        .args(["remove", "home-dot"])
        .env("XDG_CONFIG_HOME", &xdg_config)
        .env("XDG_STATE_HOME", &xdg_state)
        .env_remove("TATADOT_CONFIG")
        .env_remove("TATADOT_REPOS")
        .output()
        .unwrap();
    assert!(remove.status.success());
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), user_config);
    assert!(!fs::read_to_string(&repos_path).unwrap().contains("home-dot"));
}

#[test]
fn cherry_pick_and_rebase_work_across_branches_and_abort_cleanly_on_conflict() {
    let dir = tempdir().unwrap();
    let wt = canonicalize_path(dir.path()).unwrap().join("home");
    let bare = wt.join(".dotfiles");
    let cfg = dir.path().join("config.toml");
    fs::create_dir_all(&wt).unwrap();

    let init = Command::new(bin())
        .args([
            "-r",
            ".dotfiles",
            "-b",
            "base-dev",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .arg(&wt)
        .env("TATADOT_CONFIG", &cfg)
        .output()
        .unwrap();
    assert!(init.status.success());

    let runner = GitRunner::new(bare.clone(), wt.clone());
    fs::write(wt.join("shared.conf"), "base\n").unwrap();
    status::track_path(&runner, "shared.conf").unwrap();
    commit::commit_message(&runner, "root commit", "").unwrap();

    // Branch `feature` adds a non-conflicting file and a conflicting edit.
    branch::create_branch(&runner, "feature").unwrap();
    fs::write(wt.join("extra.conf"), "from feature\n").unwrap();
    status::track_path(&runner, "extra.conf").unwrap();
    commit::commit_message(&runner, "add extra.conf", "").unwrap();

    fs::write(wt.join("shared.conf"), "feature edit\n").unwrap();
    status::track_path(&runner, "shared.conf").unwrap();
    commit::commit_message(&runner, "edit shared on feature", "").unwrap();

    // Switch back to `base-dev` and add a separate commit so branches diverge.
    branch::checkout_branch(&runner, "base-dev").unwrap();
    fs::write(wt.join("base.conf"), "only on base\n").unwrap();
    status::track_path(&runner, "base.conf").unwrap();
    commit::commit_message(&runner, "add base.conf", "").unwrap();

    let mut app = App::new(
        ResolvedRepo {
            name: "home".into(),
            work_tree: wt.clone(),
            bare_repo: bare.clone(),
        },
        true,
    );

    // 1. Rebase `base-dev` onto `feature` via [3]-Branches 'b' (no conflict on different files,
    //    `feature` edited shared.conf, `base-dev` added base.conf).
    app.active_panel = Panel::Branches;
    app.branch_selected = app
        .branches
        .iter()
        .position(|b| b.name == "feature")
        .unwrap();
    app.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    assert!(matches!(
        app.modal,
        Some(ModalState::Confirm {
            action: ConfirmAction::RebaseBranch(ref name),
            ..
        }) if name == "feature"
    ));
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert_eq!(read_normalized(&wt.join("extra.conf")), "from feature\n");
    assert_eq!(read_normalized(&wt.join("base.conf")), "only on base\n");
    assert_eq!(app.commits[0].subject, "add base.conf");

    // 2. Cherry-pick `add base.conf` from `base-dev` onto a fresh branch `cherry-target`.
    app.active_panel = Panel::Commits;
    app.commit_selected = 0;
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    assert_eq!(app.cherry_pick_commits.len(), 1);

    // Verify interactive rebase ('i') triggers ExternalRequest::RebaseInteractive.
    app.handle_key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
    assert!(matches!(
        app.pending_external.take(),
        Some(tatadot::app::ExternalRequest::RebaseInteractive(ref base)) if !base.is_empty()
    ));

    // Switch to `feature` and paste copied commit with 'v'.
    branch::checkout_branch(&runner, "feature").unwrap();
    app.refresh_all();
    assert!(!wt.join("base.conf").exists());
    app.active_panel = Panel::Commits;
    app.handle_key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
    assert!(matches!(
        app.modal,
        Some(ModalState::Confirm {
            action: ConfirmAction::CherryPick(ref hashes),
            ..
        }) if hashes.len() == 1
    ));
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(app.modal.is_none());
    assert!(app.cherry_pick_commits.is_empty());
    assert_eq!(read_normalized(&wt.join("base.conf")), "only on base\n");

    // 3. Verify conflict during both rebase and cherry-pick aborts cleanly.
    branch::checkout_branch(&runner, "base-dev").unwrap();
    fs::write(wt.join("shared.conf"), "conflict from base-dev\n").unwrap();
    status::track_path(&runner, "shared.conf").unwrap();
    commit::commit_message(&runner, "conflict base-dev", "").unwrap();

    branch::checkout_branch(&runner, "feature").unwrap();
    fs::write(wt.join("shared.conf"), "conflict from feature\n").unwrap();
    status::track_path(&runner, "shared.conf").unwrap();
    commit::commit_message(&runner, "conflict feature", "").unwrap();

    let rebase_err = branch::rebase_branch(&runner, "base-dev").unwrap_err();
    assert!(rebase_err.to_string().contains("aborted cleanly"));
    assert!(!bare.join("rebase-merge").exists());
    assert!(!bare.join("rebase-apply").exists());
    assert_eq!(
        read_normalized(&wt.join("shared.conf")),
        "conflict from feature\n"
    );

    let base_head = git_in(&bare, &wt, &["rev-parse", "base-dev"]);
    let cp_err = commit::cherry_pick_commits(&runner, &[base_head]).unwrap_err();
    assert!(cp_err.to_string().contains("aborted cleanly"));
    assert!(!bare.join("CHERRY_PICK_HEAD").exists());
    assert_eq!(
        read_normalized(&wt.join("shared.conf")),
        "conflict from feature\n"
    );
}
