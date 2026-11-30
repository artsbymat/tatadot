use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "tatadot",
    version,
    about = "TUI & CLI dotfiles manager using Git Bare Repository (no symlinks, no copies)",
    long_about = "Manage dotfiles cleanly with a Git Bare Repository.\n\nQuick setup:\n  tatadot -r .dotfiles -b cachyos-lenovo\n\nLaunch TUI:\n  tatadot [work-tree-directory]\n  tatadot -p <project-name>"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Name or path of the git bare repository folder (e.g. .dotfiles or ~/repos/.dotfiles)
    #[arg(short = 'r', long = "repo", value_name = "PATH")]
    pub repo: Option<PathBuf>,

    /// Initial branch name (defaults to device-based name like <os>-<hostname>, not main/master)
    #[arg(short = 'b', long = "branch", value_name = "NAME")]
    pub branch: Option<String>,

    /// Override git user.name locally for this bare repository
    #[arg(short = 'n', long = "name", value_name = "USER_NAME")]
    pub name: Option<String>,

    /// Override git user.email locally for this bare repository
    #[arg(short = 'e', long = "email", value_name = "USER_EMAIL")]
    pub email: Option<String>,

    /// Add remote origin URL during setup
    #[arg(short = 'u', long = "remote", value_name = "URL")]
    pub remote: Option<String>,

    /// Project/repository alias in ~/.config/tatadot/config.toml
    #[arg(short = 'p', long = "project", value_name = "NAME")]
    pub project: Option<String>,

    /// Work-tree root directory (defaults to current directory '.')
    #[arg(value_name = "WORK_TREE")]
    pub work_tree: Option<PathBuf>,
}

impl Cli {
    /// Returns true if any setup-only flags (-b, -n, -e, -u) were provided on the root command.
    pub fn has_setup_flags(&self) -> bool {
        self.branch.is_some()
            || self.name.is_some()
            || self.email.is_some()
            || self.remote.is_some()
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize a new git bare repository for dotfiles
    Init(InitArgs),
    /// Clone and restore dotfiles from a remote bare repository (with automatic conflict backup)
    Clone(CloneArgs),
    /// List all registered multi-project/multi-repository entries in config.toml
    List,
    /// Remove a project entry from config.toml (does not delete files or bare repo on disk)
    Remove {
        /// Project alias name to unregister
        project: String,
    },
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Name or path of the git bare repository folder
    #[arg(short = 'r', long = "repo", value_name = "PATH")]
    pub repo: PathBuf,

    /// Initial branch name (defaults to device-based name like <os>-<hostname>)
    #[arg(short = 'b', long = "branch", value_name = "NAME")]
    pub branch: Option<String>,

    /// Override git user.name locally
    #[arg(short = 'n', long = "name", value_name = "USER_NAME")]
    pub name: Option<String>,

    /// Override git user.email locally
    #[arg(short = 'e', long = "email", value_name = "USER_EMAIL")]
    pub email: Option<String>,

    /// Add remote origin URL
    #[arg(short = 'u', long = "remote", value_name = "URL")]
    pub remote: Option<String>,

    /// Project alias name in config.toml
    #[arg(short = 'p', long = "project", value_name = "NAME")]
    pub project: Option<String>,

    /// Work-tree root directory (defaults to '.')
    #[arg(value_name = "WORK_TREE")]
    pub work_tree: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct CloneArgs {
    /// Remote git repository URL
    #[arg(value_name = "REMOTE_URL")]
    pub url: String,

    /// Destination name or path for the local git bare repository
    #[arg(short = 'r', long = "repo", value_name = "PATH")]
    pub repo: PathBuf,

    /// Branch to checkout after cloning
    #[arg(short = 'b', long = "branch", value_name = "NAME")]
    pub branch: Option<String>,

    /// Override git user.name locally
    #[arg(short = 'n', long = "name", value_name = "USER_NAME")]
    pub name: Option<String>,

    /// Override git user.email locally
    #[arg(short = 'e', long = "email", value_name = "USER_EMAIL")]
    pub email: Option<String>,

    /// Project alias name in config.toml
    #[arg(short = 'p', long = "project", value_name = "NAME")]
    pub project: Option<String>,

    /// Custom backup directory for conflicting dotfiles during checkout
    #[arg(long = "backup-dir", value_name = "DIR")]
    pub backup_dir: Option<PathBuf>,

    /// Work-tree root directory (defaults to '.')
    #[arg(value_name = "WORK_TREE")]
    pub work_tree: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quick_setup_command() {
        let cli = Cli::try_parse_from(["tatadot", "-r", ".dotfiles", "-b", "cachyos-lenovo"])
            .expect("should parse");
        assert!(cli.command.is_none());
        assert_eq!(cli.repo, Some(PathBuf::from(".dotfiles")));
        assert_eq!(cli.branch.as_deref(), Some("cachyos-lenovo"));
        assert!(cli.has_setup_flags());
    }

    #[test]
    fn parses_launch_with_work_tree() {
        let cli = Cli::try_parse_from(["tatadot", "/home/rahmat"]).expect("should parse");
        assert!(cli.command.is_none());
        assert_eq!(cli.work_tree, Some(PathBuf::from("/home/rahmat")));
        assert!(!cli.has_setup_flags());
    }

    #[test]
    fn parses_launch_with_project_alias() {
        let cli = Cli::try_parse_from(["tatadot", "-p", "home-dotfiles"]).expect("should parse");
        assert!(cli.command.is_none());
        assert_eq!(cli.project.as_deref(), Some("home-dotfiles"));
    }

    #[test]
    fn parses_subcommands() {
        let list = Cli::try_parse_from(["tatadot", "list"]).expect("list");
        assert!(matches!(list.command, Some(Commands::List)));

        let rem = Cli::try_parse_from(["tatadot", "remove", "home-dotfiles"]).expect("remove");
        assert!(matches!(rem.command, Some(Commands::Remove { .. })));

        let cl = Cli::try_parse_from([
            "tatadot",
            "clone",
            "git@github.com:user/dot.git",
            "-r",
            ".dotfiles",
            "-b",
            "cachyos-lenovo",
            "-n",
            "Rahmat",
            "-e",
            "r@example.com",
        ])
        .expect("clone");
        assert!(matches!(cl.command, Some(Commands::Clone(_))));
    }
}
