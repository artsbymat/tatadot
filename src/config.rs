use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, bail};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};

use crate::git;
use crate::keybinds::KeybindsConfig;
use crate::theme::ThemeConfig;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub ui: UiConfig,
    #[serde(default)]
    pub repos: Vec<RepoEntry>,
}

#[derive(Serialize)]
struct UiConfigFile<'a> {
    ui: &'a UiConfig,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ReposFile {
    #[serde(default)]
    repos: Vec<RepoEntry>,
}

#[derive(Serialize)]
struct ReposFileRef<'a> {
    repos: &'a [RepoEntry],
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    #[serde(default = "default_show_hidden")]
    pub show_hidden: bool,
    #[serde(default)]
    pub recursive_search: RecursiveSearch,
    #[serde(default)]
    pub recursive_search_scope: RecursiveSearchScope,
    #[serde(default, skip_serializing_if = "ThemeConfig::is_empty")]
    pub theme: ThemeConfig,
    #[serde(default, skip_serializing_if = "KeybindsConfig::is_empty")]
    pub keybinds: KeybindsConfig,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecursiveSearch {
    #[default]
    Auto,
    Fzf,
    Skim,
    Disabled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecursiveSearchScope {
    #[default]
    Root,
    Current,
}

fn default_show_hidden() -> bool {
    true
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            show_hidden: default_show_hidden(),
            recursive_search: RecursiveSearch::default(),
            recursive_search_scope: RecursiveSearchScope::default(),
            theme: ThemeConfig::default(),
            keybinds: KeybindsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepoEntry {
    pub name: String,
    pub work_tree: PathBuf,
    pub bare_repo: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_hooks: BranchHooks,
}

pub type BranchHooks = BTreeMap<String, SwitchHooks>;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwitchHooks {
    pub pre_switch: Option<PathBuf>,
    pub post_switch: Option<PathBuf>,
}

impl SwitchHooks {
    pub fn is_empty(&self) -> bool {
        self.pre_switch.is_none() && self.post_switch.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRepo {
    pub name: String,
    pub work_tree: PathBuf,
    pub bare_repo: PathBuf,
}

impl Config {
    pub fn config_path() -> Result<PathBuf> {
        if let Ok(custom) = std::env::var("TATADOT_CONFIG")
            && !custom.trim().is_empty()
        {
            return Ok(PathBuf::from(custom));
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return Ok(PathBuf::from(xdg).join("tatadot").join("config.toml"));
        }
        if let Some(base) = BaseDirs::new() {
            return Ok(base.config_dir().join("tatadot").join("config.toml"));
        }
        bail!("Unable to determine config directory. Set XDG_CONFIG_HOME or TATADOT_CONFIG.")
    }

    pub fn repos_path() -> Result<PathBuf> {
        if let Ok(custom) = std::env::var("TATADOT_REPOS")
            && !custom.trim().is_empty()
        {
            return Ok(PathBuf::from(custom));
        }
        if let Ok(custom_cfg) = std::env::var("TATADOT_CONFIG")
            && !custom_cfg.trim().is_empty()
        {
            return Ok(Self::repos_path_for(Path::new(&custom_cfg)));
        }
        if let Ok(xdg_state) = std::env::var("XDG_STATE_HOME")
            && !xdg_state.trim().is_empty()
        {
            return Ok(PathBuf::from(xdg_state).join("tatadot").join("repos.toml"));
        }
        if let Some(base) = BaseDirs::new() {
            let state_root = base
                .state_dir()
                .unwrap_or_else(|| base.data_local_dir());
            return Ok(state_root.join("tatadot").join("repos.toml"));
        }
        bail!("Unable to determine state directory. Set XDG_STATE_HOME or TATADOT_REPOS.")
    }

    /// Derive the companion repos file for an explicit config file path
    /// (`config.toml` -> `repos.toml`, `<name>.toml` -> `<name>.repos.toml`).
    pub fn repos_path_for(config_path: &Path) -> PathBuf {
        let file_name = config_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("config.toml");
        let repos_name = if file_name == "config.toml" {
            "repos.toml".to_string()
        } else {
            let stem = config_path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("tatadot");
            format!("{stem}.repos.toml")
        };
        config_path.with_file_name(repos_name)
    }

    pub fn load() -> Result<Self> {
        let config_path = Self::config_path()?;
        let repos_path = Self::repos_path()?;
        Self::load_from_paths(&config_path, &repos_path)
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let repos_path = Self::repos_path_for(path);
        Self::load_from_paths(path, &repos_path)
    }

    pub fn load_from_paths(config_path: &Path, repos_path: &Path) -> Result<Self> {
        let mut cfg = if config_path.exists() {
            let raw = fs::read_to_string(config_path)
                .with_context(|| format!("Failed to read config file {}", config_path.display()))?;
            toml::from_str::<Config>(&raw)
                .with_context(|| format!("Failed to parse config file {}", config_path.display()))?
        } else {
            Self::default()
        };

        if repos_path.exists() {
            let raw = fs::read_to_string(repos_path)
                .with_context(|| format!("Failed to read repos file {}", repos_path.display()))?;
            let repos_file: ReposFile = toml::from_str(&raw)
                .with_context(|| format!("Failed to parse repos file {}", repos_path.display()))?;
            cfg.repos = repos_file.repos;
        }

        Ok(cfg)
    }

    /// Persist dynamic `[[repos]]` registrations to `repos.toml` without touching `config.toml`.
    pub fn save(&self) -> Result<PathBuf> {
        let path = Self::repos_path()?;
        self.save_repos_to(&path)?;
        Ok(path)
    }

    pub fn save_repos_to(&self, repos_path: &Path) -> Result<()> {
        if let Some(parent) = repos_path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create repos directory {}", parent.display())
            })?;
        }
        let serialized = toml::to_string_pretty(&ReposFileRef { repos: &self.repos })
            .context("Failed to serialize repos.toml")?;
        fs::write(repos_path, serialized)
            .with_context(|| format!("Failed to write repos file {}", repos_path.display()))?;
        Ok(())
    }

    /// Save static UI settings to `path` and dynamic `[[repos]]` to its companion repos file.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create config directory {}", parent.display())
            })?;
        }
        let serialized = toml::to_string_pretty(&UiConfigFile { ui: &self.ui })
            .context("Failed to serialize config.toml")?;
        fs::write(path, serialized)
            .with_context(|| format!("Failed to write config file {}", path.display()))?;

        let repos_path = Self::repos_path_for(path);
        if !self.repos.is_empty() || repos_path.exists() {
            self.save_repos_to(&repos_path)?;
        }
        Ok(())
    }

    pub fn derive_project_name(&self, work_tree: &Path, bare_repo: &Path) -> String {
        let base = work_tree
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("dotfiles")
            .to_lowercase();
        let slug = sanitize_project_slug(&base);
        if !self.repos.iter().any(|r| {
            r.name == slug && (r.work_tree != work_tree || r.bare_repo != bare_repo)
        }) {
            return slug;
        }
        for i in 2..1000 {
            let candidate = format!("{slug}-{i}");
            if !self.repos.iter().any(|r| r.name == candidate) {
                return candidate;
            }
        }
        format!("{slug}-repo")
    }

    pub fn upsert_repo(&mut self, mut entry: RepoEntry) -> RepoEntry {
        if let Some(existing) = self.repos.iter_mut().find(|r| {
            r.name == entry.name
                || (r.work_tree == entry.work_tree && r.bare_repo == entry.bare_repo)
        }) {
            if entry.branch_hooks.is_empty()
                && existing.work_tree == entry.work_tree
                && existing.bare_repo == entry.bare_repo
            {
                entry.branch_hooks = std::mem::take(&mut existing.branch_hooks);
            }
            *existing = entry;
            return existing.clone();
        }
        self.repos.push(entry.clone());
        entry
    }

    pub fn remove_repo(&mut self, name: &str) -> Option<RepoEntry> {
        let pos = self.repos.iter().position(|r| r.name == name)?;
        Some(self.repos.remove(pos))
    }

    /// Resolution order: `-p` alias -> `-r` override -> work-tree match in config -> `<work-tree>/.dotfiles`.
    pub fn resolve_repo(
        &self,
        project: Option<&str>,
        repo_override: Option<&Path>,
        work_tree_arg: Option<&Path>,
    ) -> Result<ResolvedRepo> {
        if let Some(project_name) = project {
            let entry = self
                .repos
                .iter()
                .find(|r| r.name == project_name)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Project '{}' is not registered in repos.toml. Run `tatadot list` to see available projects.",
                        project_name
                    )
                })?;
            let bare_repo = match repo_override {
                Some(r) => resolve_path_against(&entry.work_tree, r),
                None => entry.bare_repo.clone(),
            };
            if !git::is_valid_bare_repo(&bare_repo) {
                bail!(
                    "Bare repository '{}' for project '{}' is missing or not a valid bare git repo.",
                    bare_repo.display(),
                    entry.name
                );
            }
            return Ok(ResolvedRepo {
                name: entry.name.clone(),
                work_tree: entry.work_tree.clone(),
                bare_repo,
            });
        }

        let wt_raw = work_tree_arg.unwrap_or_else(|| Path::new("."));
        let work_tree = canonicalize_path(wt_raw).with_context(|| {
            format!("Work-tree directory '{}' does not exist", wt_raw.display())
        })?;
        if !work_tree.is_dir() {
            bail!("Work-tree '{}' is not a directory.", work_tree.display());
        }

        if let Some(repo_path) = repo_override {
            let bare_repo = resolve_path_against(&work_tree, repo_path);
            let bare_canonical = canonicalize_path(&bare_repo).unwrap_or(bare_repo);
            if !git::is_valid_bare_repo(&bare_canonical) {
                bail!(
                    "Bare repository '{}' does not exist or is not a valid git bare repository.",
                    bare_canonical.display()
                );
            }
            let name = self
                .repos
                .iter()
                .find(|r| r.work_tree == work_tree && r.bare_repo == bare_canonical)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| self.derive_project_name(&work_tree, &bare_canonical));
            return Ok(ResolvedRepo {
                name,
                work_tree,
                bare_repo: bare_canonical,
            });
        }

        let matches: Vec<&RepoEntry> = self
            .repos
            .iter()
            .filter(|r| r.work_tree == work_tree)
            .collect();

        if matches.len() == 1 {
            let entry = matches[0];
            if !git::is_valid_bare_repo(&entry.bare_repo) {
                bail!(
                    "Registered bare repository '{}' for project '{}' is missing or invalid.",
                    entry.bare_repo.display(),
                    entry.name
                );
            }
            return Ok(ResolvedRepo {
                name: entry.name.clone(),
                work_tree: entry.work_tree.clone(),
                bare_repo: entry.bare_repo.clone(),
            });
        }

        if matches.len() > 1 {
            let list = matches
                .iter()
                .map(|m| format!("  - {} ({})", m.name, m.bare_repo.display()))
                .collect::<Vec<_>>()
                .join("\n");
            bail!(
                "Multiple bare repositories are registered for work-tree '{}':\n{}\nSelect one with `tatadot -p <project>` or `tatadot -r <bare-repo>`.",
                work_tree.display(),
                list
            );
        }

        let fallback = work_tree.join(".dotfiles");
        if git::is_valid_bare_repo(&fallback) {
            return Ok(ResolvedRepo {
                name: self.derive_project_name(&work_tree, &fallback),
                work_tree,
                bare_repo: fallback,
            });
        }

        bail!(
            "No bare repository found for work-tree '{}'.\nSetup a new one with:\n  tatadot -r .dotfiles\nOr list registered projects with:\n  tatadot list",
            work_tree.display()
        )
    }
}

pub fn resolve_path_against(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

pub fn shorten_home(path: &Path) -> String {
    static HOME: OnceLock<Option<PathBuf>> = OnceLock::new();
    if let Some(home) = HOME
        .get_or_init(|| BaseDirs::new().map(|b| b.home_dir().to_path_buf()))
        .as_deref()
    {
        if path == home {
            return "~".to_string();
        }
        if let Ok(rel) = path.strip_prefix(home) {
            return format!("~/{}", rel.display());
        }
    }
    path.display().to_string()
}

fn sanitize_project_slug(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "dotfiles".to_string()
    } else {
        trimmed
    }
}

#[cfg(any(windows, test))]
fn strip_windows_verbatim_str(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        Some(format!(r"\\{rest}"))
    } else {
        s.strip_prefix(r"\\?\").map(str::to_string)
    }
}

/// Canonicalize a path and strip Windows verbatim `\\?\` prefixes so external tools
/// such as Git for Windows can use the returned path.
pub fn canonicalize_path(path: &Path) -> io::Result<PathBuf> {
    let canonical = fs::canonicalize(path)?;
    #[cfg(windows)]
    if let Some(stripped) = canonical.to_str().and_then(strip_windows_verbatim_str) {
        return Ok(PathBuf::from(stripped));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn strips_windows_verbatim_prefixes() {
        assert_eq!(
            strip_windows_verbatim_str(r"\\?\C:\Users\me\.dotfiles").as_deref(),
            Some(r"C:\Users\me\.dotfiles")
        );
        assert_eq!(
            strip_windows_verbatim_str(r"\\?\UNC\server\share\dotfiles").as_deref(),
            Some(r"\\server\share\dotfiles")
        );
        assert_eq!(strip_windows_verbatim_str(r"C:\Users\me\.dotfiles"), None);
    }

    #[test]
    fn round_trips_multi_repo_config() {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("config.toml");

        let mut cfg = Config::default();
        cfg.upsert_repo(RepoEntry {
            name: "home-dotfiles".into(),
            work_tree: PathBuf::from("/home/user"),
            bare_repo: PathBuf::from("/home/user/.dotfiles"),
            default_branch: Some("cachyos-lenovo".into()),
            branch_hooks: Default::default(),
        });
        cfg.upsert_repo(RepoEntry {
            name: "nvim-config".into(),
            work_tree: PathBuf::from("/home/user/.config/nvim"),
            bare_repo: PathBuf::from("/home/user/repos/nvim.git"),
            default_branch: Some("cachyos-lenovo".into()),
            branch_hooks: Default::default(),
        });

        cfg.save_to(&cfg_path).unwrap();
        let cfg_raw = fs::read_to_string(&cfg_path).unwrap();
        assert!(!cfg_raw.contains("[[repos]]"));
        assert!(dir.path().join("repos.toml").exists());

        let loaded = Config::load_from(&cfg_path).unwrap();
        assert_eq!(loaded.repos.len(), 2);
        assert!(loaded.ui.show_hidden);
        assert_eq!(loaded.ui.recursive_search, RecursiveSearch::Auto);
        assert_eq!(loaded.repos[0].name, "home-dotfiles");
        assert_eq!(loaded.repos[1].name, "nvim-config");
    }

    #[test]
    fn loads_legacy_repos_from_config_until_repos_file_exists() {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("config.toml");
        let repos_path = dir.path().join("repos.toml");

        let original_cfg = "# keep my comment\n[ui]\nshow_hidden = false\n\n[[repos]]\nname = \"legacy\"\nwork_tree = \"/tmp/wt\"\nbare_repo = \"/tmp/bare\"\n";
        fs::write(&cfg_path, original_cfg).unwrap();

        // Without repos.toml, legacy [[repos]] in config.toml still loads.
        let mut cfg = Config::load_from_paths(&cfg_path, &repos_path).unwrap();
        assert!(!cfg.ui.show_hidden);
        assert_eq!(cfg.repos.len(), 1);
        assert_eq!(cfg.repos[0].name, "legacy");

        // Saving repos writes only repos.toml and leaves config.toml untouched.
        cfg.upsert_repo(RepoEntry {
            name: "fresh".into(),
            work_tree: PathBuf::from("/tmp/wt2"),
            bare_repo: PathBuf::from("/tmp/bare2"),
            default_branch: None,
            branch_hooks: Default::default(),
        });
        cfg.save_repos_to(&repos_path).unwrap();
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), original_cfg);

        // Once repos.toml exists, it takes precedence over legacy [[repos]].
        let reloaded = Config::load_from_paths(&cfg_path, &repos_path).unwrap();
        assert_eq!(reloaded.repos.len(), 2);
        assert_eq!(reloaded.repos[1].name, "fresh");
    }

    #[test]
    fn recursive_search_accepts_picker_settings_and_defaults_for_old_configs() {
        let old: Config = toml::from_str("[ui]\nshow_hidden = false").unwrap();
        assert_eq!(old.ui.recursive_search, RecursiveSearch::Auto);
        assert_eq!(old.ui.recursive_search_scope, RecursiveSearchScope::Root);
        let current: Config = toml::from_str("[ui]\nrecursive_search_scope = 'current'").unwrap();
        assert_eq!(current.ui.recursive_search_scope, RecursiveSearchScope::Current);
        for (name, expected) in [
            ("auto", RecursiveSearch::Auto),
            ("fzf", RecursiveSearch::Fzf),
            ("skim", RecursiveSearch::Skim),
            ("disabled", RecursiveSearch::Disabled),
        ] {
            let cfg: Config =
                toml::from_str(&format!("[ui]\nrecursive_search = '{name}'")).unwrap();
            assert_eq!(cfg.ui.recursive_search, expected);
        }
    }

    #[test]
    fn removes_only_target_repo() {
        let mut cfg = Config::default();
        cfg.upsert_repo(RepoEntry {
            name: "a".into(),
            work_tree: PathBuf::from("/tmp/a"),
            bare_repo: PathBuf::from("/tmp/a/.dotfiles"),
            default_branch: None,
            branch_hooks: Default::default(),
        });
        cfg.upsert_repo(RepoEntry {
            name: "b".into(),
            work_tree: PathBuf::from("/tmp/b"),
            bare_repo: PathBuf::from("/tmp/b/.dotfiles"),
            default_branch: None,
            branch_hooks: Default::default(),
        });
        let removed = cfg.remove_repo("a");
        assert!(removed.is_some());
        assert_eq!(cfg.repos.len(), 1);
        assert_eq!(cfg.repos[0].name, "b");
    }
}
