use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use anyhow::Result;

use crate::git::GitRunner;
use crate::git::status::WorkingFile;

pub const MAX_DIFF_LINES: usize = 5000;
const MAX_PREVIEW_BYTES: usize = 256 * 1024;
const MAX_DIR_PREVIEW_ITEMS: usize = 200;

#[derive(Debug, Clone, Default)]
pub struct DiffContent {
    pub title: String,
    pub lines: Vec<String>,
    pub truncated: bool,
    pub is_binary: bool,
    pub is_preview: bool,
    pub is_ansi: bool,
}

/// Expand tabs to 4 spaces and strip `\r` so ratatui never leaves stale terminal cells behind.
pub fn sanitize_text_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        match ch {
            '\t' => out.push_str("    "),
            '\r' => {}
            c if c.is_control() && c != '\x1b' && c != '\x1e' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn diff_working_file(runner: &GitRunner, file: &WorkingFile) -> Result<DiffContent> {
    let mut combined: Vec<String> = Vec::new();
    let has_staged = file.is_staged();
    let has_unstaged = file.has_unstaged();

    let title = match (has_staged, has_unstaged) {
        (true, true) => format!("Staged & Unstaged: {}", file.path),
        (true, false) => format!("Staged changes: {}", file.path),
        (false, true) => format!("Unstaged changes: {}", file.path),
        (false, false) => file.path.clone(),
    };

    if has_staged {
        let out = runner.run_raw(&["diff", "--cached", "--no-color", "--", &file.path])?;
        if out.success() && !out.stdout.trim().is_empty() {
            if has_unstaged {
                combined.push("═══ Staged Changes ═══".to_string());
            }
            combined.extend(out.stdout.lines().map(sanitize_text_line));
        }
    }

    if has_unstaged {
        let out = runner.run_raw(&["diff", "--no-color", "--", &file.path])?;
        if out.success() && !out.stdout.trim().is_empty() {
            if has_staged && !combined.is_empty() {
                combined.push(String::new());
                combined.push("═══ Unstaged Changes ═══".to_string());
            }
            combined.extend(out.stdout.lines().map(sanitize_text_line));
        }
    }

    Ok(finalize_diff(title, combined))
}

pub fn diff_commit(runner: &GitRunner, hash: &str, short_hash: &str) -> Result<DiffContent> {
    let out = runner.run_raw(&["show", "--stat", "--patch", "--no-color", hash])?;
    let title = format!("Commit: {short_hash}");
    if !out.success() {
        return Ok(DiffContent {
            title,
            lines: vec![format!("Failed to load commit diff: {}", out.combined_error())],
            truncated: false,
            is_binary: false,
            is_preview: false,
            is_ansi: false,
        });
    }

    let lines = out.stdout.lines().map(sanitize_text_line).collect();
    Ok(finalize_diff(title, lines))
}

fn bat_binary() -> Option<&'static str> {
    static BAT: OnceLock<Option<&'static str>> = OnceLock::new();
    *BAT.get_or_init(|| {
        ["bat", "batcat"].into_iter().find(|bin| {
            Command::new(bin)
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    })
}

fn run_bat_preview(abs_path: &Path) -> Option<Vec<String>> {
    let bin = bat_binary()?;
    let range = format!(":{MAX_DIFF_LINES}");
    let output = Command::new(bin)
        .args([
            "--color=always",
            "--style=numbers",
            "--paging=never",
            "--tabs=4",
            "--line-range",
            &range,
            "--",
        ])
        .arg(abs_path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(text.lines().map(sanitize_text_line).collect())
}

/// Generate a safe preview for a file or directory selected in [1] File Manager.
/// Uses `bat` / `batcat` when available for syntax-highlighted previews, with a clean built-in fallback.
pub fn preview_path(
    abs_path: &Path,
    rel_path: &str,
    is_dir: bool,
    symlink_target: Option<&str>,
) -> DiffContent {
    if is_dir {
        let title = rel_path.to_string();
        let mut dirs = Vec::new();
        let mut files = Vec::new();

        match fs::read_dir(abs_path) {
            Ok(rd) => {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name == "." || name == ".." {
                        continue;
                    }
                    let entry_is_dir = entry
                        .file_type()
                        .map(|t| t.is_dir())
                        .unwrap_or(false);
                    if entry_is_dir {
                        dirs.push(format!("  \x1edir {name}"));
                    } else {
                        files.push(format!("  {name}"));
                    }
                }
            }
            Err(e) => {
                return DiffContent {
                    title,
                    lines: vec![format!("Unable to read directory: {e}")],
                    truncated: false,
                    is_binary: false,
                    is_preview: true,
                    is_ansi: false,
                };
            }
        }

        dirs.sort_by_key(|s| s.to_ascii_lowercase());
        files.sort_by_key(|s| s.to_ascii_lowercase());

        let total = dirs.len() + files.len();
        let mut lines = Vec::new();
        if let Some(target) = symlink_target {
            lines.push(format!("Symlink -> {target}"));
        }
        lines.push(format!(
            "Directory: {rel_path} ({} dirs, {} files)",
            dirs.len(),
            files.len()
        ));
        lines.push(String::new());

        let mut truncated = false;
        let combined: Vec<String> = dirs.into_iter().chain(files).collect();
        if combined.is_empty() {
            lines.push("  (empty directory)".to_string());
        } else if combined.len() > MAX_DIR_PREVIEW_ITEMS {
            lines.extend(combined.into_iter().take(MAX_DIR_PREVIEW_ITEMS));
            lines.push(String::new());
            lines.push(format!(
                "... directory listing truncated ({total} entries total; showing first {MAX_DIR_PREVIEW_ITEMS}) ..."
            ));
            truncated = true;
        } else {
            lines.extend(combined);
        }

        return DiffContent {
            title,
            lines,
            truncated,
            is_binary: false,
            is_preview: true,
            is_ansi: false,
        };
    }

    let title = rel_path.to_string();
    let meta = match fs::metadata(abs_path) {
        Ok(m) => m,
        Err(e) => {
            let mut lines = Vec::new();
            if let Some(target) = symlink_target {
                lines.push(format!("Symlink -> {target}"));
                lines.push(String::new());
                lines.push("Broken symlink (target does not exist).".to_string());
            } else {
                lines.push(format!("Unable to read file metadata: {e}"));
            }
            return DiffContent {
                title,
                lines,
                truncated: false,
                is_binary: false,
                is_preview: true,
                is_ansi: false,
            };
        }
    };

    let file_size = meta.len();
    let mut file = match File::open(abs_path) {
        Ok(f) => f,
        Err(e) => {
            return DiffContent {
                title,
                lines: vec![format!("Unable to open file: {e}")],
                truncated: false,
                is_binary: false,
                is_preview: true,
                is_ansi: false,
            };
        }
    };

    // Sample first 8 KiB to detect binary files quickly before spawning bat
    let mut probe = vec![0u8; (file_size as usize).min(8192)];
    let probe_read = file.read(&mut probe).unwrap_or(0);
    if probe[..probe_read].contains(&0) {
        let mut lines = Vec::new();
        if let Some(target) = symlink_target {
            lines.push(format!("Symlink -> {target}"));
        }
        lines.push(format!(
            "Binary file ({}) — preview skipped.",
            format_size(file_size)
        ));
        return DiffContent {
            title,
            lines,
            truncated: false,
            is_binary: true,
            is_preview: true,
            is_ansi: false,
        };
    }

    if file_size == 0 {
        let mut lines = Vec::new();
        if let Some(target) = symlink_target {
            lines.push(format!("Symlink -> {target}"));
            lines.push(String::new());
        }
        lines.push("  (empty file)".to_string());
        return DiffContent {
            title,
            lines,
            truncated: false,
            is_binary: false,
            is_preview: true,
            is_ansi: false,
        };
    }

    // Prefer `bat` / `batcat` for syntax-highlighted preview
    if let Some(mut bat_lines) = run_bat_preview(abs_path) {
        let truncated = bat_lines.len() >= MAX_DIFF_LINES;
        let mut lines = Vec::new();
        if let Some(target) = symlink_target {
            lines.push(format!("\x1b[36mSymlink -> {target}\x1b[0m"));
            lines.push(String::new());
        }
        lines.append(&mut bat_lines);
        if truncated {
            lines.push(String::new());
            lines.push(format!(
                "\x1b[33m... preview truncated at {MAX_DIFF_LINES} lines (file size: {}) ...\x1b[0m",
                format_size(file_size)
            ));
        }
        return DiffContent {
            title,
            lines,
            truncated,
            is_binary: false,
            is_preview: true,
            is_ansi: true,
        };
    }

    // Fallback built-in preview if `bat` is not installed
    let mut buf = probe[..probe_read].to_vec();
    if file_size as usize > probe_read {
        let remain = (MAX_PREVIEW_BYTES + 1).saturating_sub(probe_read);
        let mut limited = file.by_ref().take(remain as u64);
        let _ = limited.read_to_end(&mut buf);
    }

    let bytes_truncated = buf.len() > MAX_PREVIEW_BYTES;
    if bytes_truncated {
        buf.truncate(MAX_PREVIEW_BYTES);
    }

    let text = String::from_utf8_lossy(&buf);
    let mut raw_lines: Vec<String> = text.lines().map(sanitize_text_line).collect();
    let mut truncated = bytes_truncated;

    if raw_lines.len() > MAX_DIFF_LINES {
        raw_lines.truncate(MAX_DIFF_LINES);
        truncated = true;
    }

    let mut lines = Vec::new();
    if let Some(target) = symlink_target {
        lines.push(format!("Symlink -> {target}"));
        lines.push(String::new());
    }

    if raw_lines.is_empty() {
        lines.push("  (empty file)".to_string());
    } else {
        for (i, content) in raw_lines.into_iter().enumerate() {
            lines.push(format!("{:>4} │ {content}", i + 1));
        }
    }

    if truncated {
        lines.push(String::new());
        lines.push(format!(
            "... preview truncated (file size: {}) ...",
            format_size(file_size)
        ));
    }

    DiffContent {
        title,
        lines,
        truncated,
        is_binary: false,
        is_preview: true,
        is_ansi: false,
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn finalize_diff(title: String, raw_lines: Vec<String>) -> DiffContent {
    let is_binary = raw_lines.iter().any(|l| {
        (l.starts_with("Binary files ") && l.ends_with(" differ"))
            || l.starts_with("GIT binary patch")
    });

    if is_binary && raw_lines.iter().all(|l| !l.starts_with("@@ ")) {
        return DiffContent {
            title,
            lines: vec![
                "Binary file differs — preview skipped.".to_string(),
                String::new(),
                "Tip: Press 'e' in Working Directory or inspect externally if needed.".to_string(),
            ],
            truncated: false,
            is_binary: true,
            is_preview: false,
            is_ansi: false,
        };
    }

    if raw_lines.len() > MAX_DIFF_LINES {
        let total = raw_lines.len();
        let mut lines: Vec<String> = raw_lines.into_iter().take(MAX_DIFF_LINES).collect();
        lines.push(String::new());
        lines.push(format!(
            "... diff truncated ({total} lines total; showing first {MAX_DIFF_LINES} lines) ..."
        ));
        return DiffContent {
            title,
            lines,
            truncated: true,
            is_binary,
            is_preview: false,
            is_ansi: false,
        };
    }

    DiffContent {
        title,
        lines: raw_lines,
        truncated: false,
        is_binary,
        is_preview: false,
        is_ansi: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn expands_tabs_and_strips_cr() {
        assert_eq!(sanitize_text_line("\tdefaultBranch = main\r"), "    defaultBranch = main");
    }

    #[test]
    fn skips_binary_file_preview() {
        let diff = finalize_diff(
            "wallpaper.png".into(),
            vec![
                "diff --git a/wallpaper.png b/wallpaper.png".into(),
                "Binary files a/wallpaper.png and b/wallpaper.png differ".into(),
            ],
        );
        assert!(diff.is_binary);
        assert!(diff.lines[0].contains("Binary file differs"));
    }

    #[test]
    fn truncates_large_diffs() {
        let big: Vec<String> = (0..(MAX_DIFF_LINES + 50))
            .map(|i| format!("+line {i}"))
            .collect();
        let diff = finalize_diff("big.txt".into(), big);
        assert!(diff.truncated);
        assert_eq!(diff.lines.len(), MAX_DIFF_LINES + 2);
        assert!(diff.lines.last().unwrap().contains("truncated"));
    }

    #[test]
    fn previews_text_binary_and_directory_entries() {
        let dir = tempdir().unwrap();
        let txt = dir.path().join(".gitconfig");
        fs::write(&txt, "[init]\n\tdefaultBranch = main\n").unwrap();
        let bin = dir.path().join("icon.bin");
        fs::write(&bin, [0u8, 1, 2, 3]).unwrap();

        let p_txt = preview_path(&txt, ".gitconfig", false, None);
        assert!(p_txt.is_preview);
        assert!(!p_txt.is_binary);
        assert!(p_txt.lines.iter().all(|l| !l.contains('\t')));
        assert!(p_txt.lines.iter().any(|l| l.contains("defaultBranch")));

        let p_bin = preview_path(&bin, "icon.bin", false, None);
        assert!(p_bin.is_preview);
        assert!(p_bin.is_binary);
        assert!(p_bin.lines[0].contains("Binary file"));

        let p_dir = preview_path(dir.path(), "home", true, None);
        assert!(p_dir.is_preview);
        assert!(p_dir.lines.iter().any(|l| l.contains(".gitconfig")));
    }
}
