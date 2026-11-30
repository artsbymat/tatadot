pub mod branch;
pub mod commit;
pub mod diff;
pub mod remote;
pub mod setup;
pub mod status;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone)]
pub struct GitRunner {
    pub bare_repo: PathBuf,
    pub work_tree: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status_code == 0
    }

    pub fn combined_error(&self) -> String {
        let stderr = sanitize_terminal_text(&self.stderr);
        let stdout = sanitize_terminal_text(&self.stdout);
        let stderr = stderr.trim();
        let stdout = stdout.trim();
        if !stderr.is_empty() && !stdout.is_empty() {
            format!("{stderr}\n{stdout}")
        } else if !stderr.is_empty() {
            stderr.to_string()
        } else if !stdout.is_empty() {
            stdout.to_string()
        } else {
            format!("git exited with status {}", self.status_code)
        }
    }
}

impl GitRunner {
    pub fn new(bare_repo: PathBuf, work_tree: PathBuf) -> Self {
        Self {
            bare_repo,
            work_tree,
        }
    }

    /// Run git with --git-dir and --work-tree and return raw output regardless of exit code.
    pub fn run_raw(&self, args: &[&str]) -> Result<CommandOutput> {
        let output = Command::new("git")
            .arg("--git-dir")
            .arg(&self.bare_repo)
            .arg("--work-tree")
            .arg(&self.work_tree)
            .args(args)
            .current_dir(&self.work_tree)
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .with_context(|| format!("Failed to execute git {}", args.join(" ")))?;

        Ok(CommandOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    /// Run git and fail with stderr/stdout if exit code != 0.
    pub fn run(&self, args: &[&str]) -> Result<String> {
        let out = self.run_raw(args)?;
        if !out.success() {
            bail!("{}", out.combined_error());
        }
        Ok(out.stdout)
    }

    /// Run git in background-safe mode for remote operations (fetch/pull/push).
    /// Respects user `core.sshCommand` / `GIT_SSH_COMMAND` and allows `SSH_ASKPASS`
    /// without touching `/dev/tty` while the TUI is in raw mode.
    pub fn run_non_interactive(&self, args: &[&str]) -> Result<CommandOutput> {
        let mut cmd = Command::new("git");
        cmd.arg("--git-dir")
            .arg(&self.bare_repo)
            .arg("--work-tree")
            .arg(&self.work_tree)
            .args(args)
            .current_dir(&self.work_tree)
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_MERGE_AUTOEDIT", "no");

        let has_custom_ssh = std::env::var_os("GIT_SSH_COMMAND").is_some_and(|v| !v.is_empty())
            || std::env::var_os("GIT_SSH").is_some_and(|v| !v.is_empty())
            || self
                .run_bare_raw(&["config", "--get", "core.sshCommand"])
                .map(|o| o.success() && !o.stdout.trim().is_empty())
                .unwrap_or(false);
        let ssh_askpass = std::env::var("SSH_ASKPASS").ok();
        let ssh_askpass_require = std::env::var("SSH_ASKPASS_REQUIRE").ok();
        let ssh_env = resolve_remote_ssh_env(
            has_custom_ssh,
            ssh_askpass.as_deref(),
            ssh_askpass_require.as_deref(),
        );

        if let Some(ssh_cmd) = ssh_env.git_ssh_command {
            cmd.env("GIT_SSH_COMMAND", ssh_cmd);
        }
        if ssh_env.force_askpass {
            cmd.env("SSH_ASKPASS_REQUIRE", "force");
        }

        let output = cmd
            .output()
            .with_context(|| format!("Failed to execute git {}", args.join(" ")))?;

        Ok(CommandOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    /// Run git against bare repo only (without --work-tree).
    pub fn run_bare_raw(&self, args: &[&str]) -> Result<CommandOutput> {
        let output = Command::new("git")
            .arg("--git-dir")
            .arg(&self.bare_repo)
            .args(args)
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .with_context(|| format!("Failed to execute git {}", args.join(" ")))?;

        Ok(CommandOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    /// Returns true if HEAD points to an existing commit (false on unborn HEAD / 0 commits).
    pub fn has_commits(&self) -> bool {
        self.run_bare_raw(&["rev-parse", "--verify", "HEAD"])
            .map(|o| o.success())
            .unwrap_or(false)
    }

    /// Returns (branch_name_or_detached, is_unborn).
    pub fn current_branch(&self) -> (String, bool) {
        let unborn = !self.has_commits();
        if let Ok(out) = self.run_bare_raw(&["symbolic-ref", "--short", "HEAD"])
            && out.success() {
                let name = out.stdout.trim();
                if !name.is_empty() {
                    return (name.to_string(), unborn);
                }
            }
        if let Ok(out) = self.run_bare_raw(&["rev-parse", "--short", "HEAD"])
            && out.success() {
                let sha = out.stdout.trim();
                if !sha.is_empty() {
                    return (format!("HEAD@{sha}"), false);
                }
            }
        ("(unknown)".to_string(), unborn)
    }
}

pub fn is_valid_bare_repo(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    Command::new("git")
        .arg("--git-dir")
        .arg(path)
        .args(["rev-parse", "--is-bare-repository"])
        .stdin(Stdio::null())
        .output()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true")
        .unwrap_or(false)
}

/// Strip bare carriage returns (`\r` progress overwrites like `Rebasing (1/1)\r...`)
/// and control characters so git output can never corrupt the ratatui terminal buffer.
pub fn sanitize_terminal_text(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .split('\n')
        .map(|line| {
            let visible = line.rsplit('\r').next().unwrap_or("");
            let mut clean = String::with_capacity(visible.len());
            for ch in visible.chars() {
                if ch == '\t' {
                    clean.push_str("    ");
                } else if !ch.is_control() {
                    clean.push(ch);
                }
            }
            clean
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RemoteSshEnv {
    git_ssh_command: Option<&'static str>,
    force_askpass: bool,
}

fn resolve_remote_ssh_env(
    has_custom_ssh: bool,
    ssh_askpass: Option<&str>,
    ssh_askpass_require: Option<&str>,
) -> RemoteSshEnv {
    let askpass_enabled = ssh_askpass_require != Some("never")
        && (ssh_askpass.is_some_and(|v| !v.is_empty())
            || matches!(ssh_askpass_require, Some("force" | "prefer")));

    if askpass_enabled {
        RemoteSshEnv {
            git_ssh_command: (!has_custom_ssh).then_some("ssh -o ConnectTimeout=15"),
            force_askpass: true,
        }
    } else {
        RemoteSshEnv {
            git_ssh_command: (!has_custom_ssh)
                .then_some("ssh -o BatchMode=yes -o ConnectTimeout=15"),
            force_askpass: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_terminal_text_strips_cr_progress_overwrites_and_control_chars() {
        let raw = "Rebasing (1/1)\rAuto-merging .zshrc\r\nCONFLICT\t(content)\x07";
        assert_eq!(
            sanitize_terminal_text(raw),
            "Auto-merging .zshrc\nCONFLICT    (content)"
        );
    }

    #[test]
    fn ssh_env_enables_askpass_without_batch_mode_and_preserves_custom_ssh() {
        assert_eq!(
            resolve_remote_ssh_env(false, Some("/usr/bin/ksshaskpass"), None),
            RemoteSshEnv {
                git_ssh_command: Some("ssh -o ConnectTimeout=15"),
                force_askpass: true,
            }
        );

        assert_eq!(
            resolve_remote_ssh_env(true, Some("/usr/bin/ksshaskpass"), Some("prefer")),
            RemoteSshEnv {
                git_ssh_command: None,
                force_askpass: true,
            }
        );

        assert_eq!(
            resolve_remote_ssh_env(false, None, None),
            RemoteSshEnv {
                git_ssh_command: Some("ssh -o BatchMode=yes -o ConnectTimeout=15"),
                force_askpass: false,
            }
        );

        assert_eq!(
            resolve_remote_ssh_env(false, Some("/usr/bin/ksshaskpass"), Some("never")),
            RemoteSshEnv {
                git_ssh_command: Some("ssh -o BatchMode=yes -o ConnectTimeout=15"),
                force_askpass: false,
            }
        );

        assert_eq!(
            resolve_remote_ssh_env(true, None, None),
            RemoteSshEnv {
                git_ssh_command: None,
                force_askpass: false,
            }
        );
    }
}
