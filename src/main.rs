use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Parser;
use crossterm::event::{
    DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use tatadot::app::App;
use tatadot::cli::{Cli, Commands};
use tatadot::config::{
    BranchHooks, Config, canonicalize_path, resolve_path_against, shorten_home,
};
use tatadot::git;
use tatadot::git::setup::{
    CloneOptions, InitOptions, clone_bare_repo, detect_device_branch_name, init_bare_repo,
};

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut config = Config::load()?;

    if let Some(cmd) = cli.command {
        match cmd {
            Commands::Init(args) => {
                let wt = args.work_tree.unwrap_or_else(|| PathBuf::from("."));
                run_init(
                    InitOptions {
                        repo: args.repo,
                        work_tree: wt,
                        branch: args.branch,
                        name: args.name,
                        email: args.email,
                        remote: args.remote,
                        project: args.project,
                    },
                    &mut config,
                )?;
                return Ok(());
            }
            Commands::Clone(args) => {
                let wt = args.work_tree.unwrap_or_else(|| PathBuf::from("."));
                let summary = clone_bare_repo(
                    CloneOptions {
                        url: args.url,
                        repo: args.repo,
                        work_tree: wt,
                        branch: args.branch,
                        name: args.name,
                        email: args.email,
                        project: args.project,
                        backup_dir: args.backup_dir,
                    },
                    &mut config,
                )?;
                println!("✓ Cloned bare repository to {}", summary.entry.bare_repo.display());
                println!("✓ Work-tree: {}", summary.entry.work_tree.display());
                if let Some(base) = &summary.created_from_branch {
                    println!(
                        "✓ Branch '{}' did not exist on remote; created new branch from '{}'",
                        summary.branch, base
                    );
                    if !summary.available_branches.is_empty() {
                        println!(
                            "  Remote branches available: {}",
                            summary.available_branches.join(", ")
                        );
                    }
                } else {
                    println!("✓ Checked out branch: {}", summary.branch);
                }
                println!("✓ Configured status.showUntrackedFiles = no & origin/* fetch refspec");
                if !summary.backed_up_files.is_empty()
                    && let Some(bdir) = &summary.backup_dir {
                        println!(
                            "✓ Backed up {} conflicting file(s) to {}:",
                            summary.backed_up_files.len(),
                            bdir.display()
                        );
                        for f in &summary.backed_up_files {
                            println!("    - {}", f.display());
                        }
                    }
                println!(
                    "✓ Registered project '{}' in config.toml",
                    summary.entry.name
                );
                return Ok(());
            }
            Commands::List => {
                if config.repos.is_empty() {
                    println!("No repositories registered in config.toml.");
                    println!("Initialize one with: tatadot -r .dotfiles");
                } else {
                    println!("{:<20} {:<20} {:<30} BARE REPO", "PROJECT", "BRANCH", "WORK-TREE");
                    for r in &config.repos {
                        let br = r.default_branch.as_deref().unwrap_or("-");
                        println!(
                            "{:<20} {:<20} {:<30} {}",
                            r.name,
                            br,
                            shorten_home(&r.work_tree),
                            shorten_home(&r.bare_repo)
                        );
                    }
                }
                return Ok(());
            }
            Commands::Remove { project } => {
                if let Some(removed) = config.remove_repo(&project) {
                    config.save()?;
                    println!(
                        "✓ Unregistered project '{}' from config.toml (files and bare repo at '{}' were NOT deleted).",
                        removed.name,
                        removed.bare_repo.display()
                    );
                } else {
                    bail!(
                        "Project '{}' not found in config.toml. Run `tatadot list` to view registered projects.",
                        project
                    );
                }
                return Ok(());
            }
        }
    }

    if let Some(repo_arg) = &cli.repo {
        let wt_raw = cli.work_tree.clone().unwrap_or_else(|| PathBuf::from("."));
        let wt_canon = canonicalize_path(&wt_raw).with_context(|| {
            format!("Work-tree directory '{}' does not exist", wt_raw.display())
        })?;
        let target_bare = resolve_path_against(&wt_canon, repo_arg);

        if !target_bare.exists() {
            if cli.has_setup_flags() {
                run_init(
                    InitOptions {
                        repo: repo_arg.clone(),
                        work_tree: wt_canon,
                        branch: cli.branch.clone(),
                        name: cli.name.clone(),
                        email: cli.email.clone(),
                        remote: cli.remote.clone(),
                        project: cli.project.clone(),
                    },
                    &mut config,
                )?;
                return Ok(());
            }

            // Anti-typo confirmation when `-r` is passed alone for a non-existent path
            let auto_branch = detect_device_branch_name();
            if prompt_confirm_init(&target_bare, &auto_branch)? {
                run_init(
                    InitOptions {
                        repo: repo_arg.clone(),
                        work_tree: wt_canon,
                        branch: Some(auto_branch),
                        name: cli.name.clone(),
                        email: cli.email.clone(),
                        remote: cli.remote.clone(),
                        project: cli.project.clone(),
                    },
                    &mut config,
                )?;
                return Ok(());
            } else {
                bail!("Aborted. Use `tatadot init -r <path>` to explicitly initialize a new bare repo.");
            }
        } else if cli.has_setup_flags() && !git::is_valid_bare_repo(&target_bare) {
            bail!(
                "Path '{}' already exists and is not a valid git bare repository.",
                target_bare.display()
            );
        }
    } else if cli.has_setup_flags() {
        bail!("Setup flags (-b, -n, -e, -u) require `-r <bare-repo-path>`.");
    }

    let resolved = config.resolve_repo(
        cli.project.as_deref(),
        cli.repo.as_deref(),
        cli.work_tree.as_deref(),
    )?;

    let branch_hooks = config
        .repos
        .into_iter()
        .find(|repo| {
            repo.name == resolved.name
                && repo.work_tree == resolved.work_tree
                && repo.bare_repo == resolved.bare_repo
        })
        .map(|repo| repo.branch_hooks)
        .unwrap_or_default();

    launch_tui(resolved, config.ui, branch_hooks)
}

fn run_init(opts: InitOptions, config: &mut Config) -> Result<()> {
    let summary = init_bare_repo(opts, config)?;
    println!(
        "✓ Git identity verified ({} <{}>)",
        summary.identity.name, summary.identity.email
    );
    let br_note = if summary.branch_auto_detected {
        " (auto device name)"
    } else {
        ""
    };
    println!(
        "✓ Bare repo initialized at {} (branch: {}{})",
        summary.entry.bare_repo.display(),
        summary.branch,
        br_note
    );
    println!("✓ Set status.showUntrackedFiles = no");
    if summary.exclude_updated {
        println!(
            "✓ Updated {}/info/exclude",
            summary.entry.bare_repo.display()
        );
    }
    if let Some(url) = summary.remote_added {
        println!("✓ Added remote origin: {url}");
    }
    println!(
        "✓ Registered project '{}' (work-tree: {}) in config.toml",
        summary.entry.name,
        summary.entry.work_tree.display()
    );
    println!("\nLaunch TUI with:");
    println!("  tatadot {}", shorten_home(&summary.entry.work_tree));
    println!("  tatadot -p {}", summary.entry.name);
    Ok(())
}

fn prompt_confirm_init(bare_path: &Path, auto_branch: &str) -> Result<bool> {
    print!(
        "Bare repo '{}' not found. Initialize a new bare repo with branch '{}'? [y/N]: ",
        bare_path.display(),
        auto_branch
    );
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let ans = line.trim().to_ascii_lowercase();
    Ok(ans == "y" || ans == "yes")
}

fn launch_tui(
    resolved: tatadot::config::ResolvedRepo,
    ui: tatadot::config::UiConfig,
    branch_hooks: BranchHooks,
) -> Result<()> {
    // Install panic hook to guarantee terminal restoration even on panic
    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            DisableFocusChange,
            LeaveAlternateScreen
        );
        orig_hook(panic_info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableFocusChange,
        EnableMouseCapture
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = App::new(resolved, ui.show_hidden);
    app.branch_hooks = branch_hooks;
    app.recursive_search = ui.recursive_search;
    app.recursive_search_scope = ui.recursive_search_scope;
    app.theme = ui.theme.resolve();
    app.keybinds = ui.keybinds.resolve();
    let run_res = app.run_event_loop(&mut terminal);

    let _ = disable_raw_mode();
    let _ = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        DisableFocusChange,
        LeaveAlternateScreen
    );
    let _ = terminal.show_cursor();

    run_res
}
