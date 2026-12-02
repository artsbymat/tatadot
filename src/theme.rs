use ratatui::style::Color;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A color value in `config.toml` supporting `#rrggbb`, `#rgb`, ANSI color names,
/// and 256-color indices (`"0"`..=`"255"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeColor(pub Color);

impl ThemeColor {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        if let Some(hex) = s.strip_prefix('#') {
            return parse_hex_color(hex)
                .map(Self)
                .ok_or_else(|| format!("invalid color '{raw}' (expected #rrggbb or #rgb)"));
        }

        if let Ok(idx) = s.parse::<u8>() {
            return Ok(Self(Color::Indexed(idx)));
        }

        let norm: String = s
            .chars()
            .filter(|c| !matches!(c, '_' | '-' | ' '))
            .map(|c| c.to_ascii_lowercase())
            .collect();

        let color = match norm.as_str() {
            "reset" | "default" | "none" => Color::Reset,
            "black" => Color::Black,
            "red" => Color::Red,
            "green" => Color::Green,
            "yellow" => Color::Yellow,
            "blue" => Color::Blue,
            "magenta" | "purple" => Color::Magenta,
            "cyan" => Color::Cyan,
            "gray" | "grey" => Color::Gray,
            "darkgray" | "darkgrey" | "brightblack" => Color::DarkGray,
            "lightred" | "brightred" => Color::LightRed,
            "lightgreen" | "brightgreen" => Color::LightGreen,
            "lightyellow" | "brightyellow" => Color::LightYellow,
            "lightblue" | "brightblue" => Color::LightBlue,
            "lightmagenta" | "brightmagenta" | "lightpurple" | "brightpurple" => {
                Color::LightMagenta
            }
            "lightcyan" | "brightcyan" => Color::LightCyan,
            "white" | "brightwhite" => Color::White,
            _ => {
                return Err(format!(
                    "invalid color '{raw}' (expected #rrggbb, #rgb, ANSI name, or 0-255)"
                ));
            }
        };
        Ok(Self(color))
    }

    pub fn format(self) -> String {
        match self.0 {
            Color::Reset => "reset".into(),
            Color::Black => "black".into(),
            Color::Red => "red".into(),
            Color::Green => "green".into(),
            Color::Yellow => "yellow".into(),
            Color::Blue => "blue".into(),
            Color::Magenta => "magenta".into(),
            Color::Cyan => "cyan".into(),
            Color::Gray => "gray".into(),
            Color::DarkGray => "dark_gray".into(),
            Color::LightRed => "light_red".into(),
            Color::LightGreen => "light_green".into(),
            Color::LightYellow => "light_yellow".into(),
            Color::LightBlue => "light_blue".into(),
            Color::LightMagenta => "light_magenta".into(),
            Color::LightCyan => "light_cyan".into(),
            Color::White => "white".into(),
            Color::Indexed(i) => i.to_string(),
            Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color::Rgb(r, g, b))
        }
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
            Some(Color::Rgb(r * 17, g * 17, b * 17))
        }
        _ => None,
    }
}

impl Serialize for ThemeColor {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.format())
    }
}

impl<'de> Deserialize<'de> for ThemeColor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(de::Error::custom)
    }
}

fn c(opt: Option<ThemeColor>, fallback: Color) -> Color {
    opt.map_or(fallback, |tc| tc.0)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeConfig {
    // Base surface, text, borders, and selection
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_active: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_inactive: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_active: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_inactive: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_active: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_inactive: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_fg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_inactive_bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_inactive_fg: Option<ThemeColor>,

    // Base semantic accent palette (inherited by element-specific fields below)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub green: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yellow: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cyan: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blue: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub red: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magenta: Option<ThemeColor>,

    // Per-element overrides
    #[serde(default, skip_serializing_if = "HeaderThemeConfig::is_empty")]
    pub header: HeaderThemeConfig,
    #[serde(default, skip_serializing_if = "FooterThemeConfig::is_empty")]
    pub footer: FooterThemeConfig,
    #[serde(default, skip_serializing_if = "FileManagerThemeConfig::is_empty")]
    pub file_manager: FileManagerThemeConfig,
    #[serde(default, skip_serializing_if = "WorkingDirThemeConfig::is_empty")]
    pub working_dir: WorkingDirThemeConfig,
    #[serde(default, skip_serializing_if = "BranchesThemeConfig::is_empty")]
    pub branches: BranchesThemeConfig,
    #[serde(default, skip_serializing_if = "CommitsThemeConfig::is_empty")]
    pub commits: CommitsThemeConfig,
    #[serde(default, skip_serializing_if = "DiffThemeConfig::is_empty")]
    pub diff: DiffThemeConfig,
    #[serde(default, skip_serializing_if = "ModalThemeConfig::is_empty")]
    pub modal: ModalThemeConfig,
}

impl ThemeConfig {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn resolve(&self) -> Theme {
        let bg = c(self.bg, Color::Reset);
        let fg = c(self.fg, Color::Reset);
        let muted = c(self.muted, Color::DarkGray);
        let dim = c(self.dim, muted);
        let white = c(self.white, Color::White);

        let green = c(self.green, Color::Green);
        let yellow = c(self.yellow, Color::Yellow);
        let cyan = c(self.cyan, Color::Cyan);
        let blue = c(self.blue, Color::Blue);
        let red = c(self.red, Color::Red);
        let magenta = c(self.magenta, Color::Magenta);

        let border_active = c(self.border_active, green);
        let border_inactive = c(self.border_inactive, muted);
        let title_active = c(self.title_active, green);
        let title_inactive = c(self.title_inactive, yellow);
        let counter_active = c(self.counter_active, title_active);
        let counter_inactive = c(self.counter_inactive, muted);
        let selection_bg = self.selection_bg.map(|tc| tc.0);
        let selection_fg = self.selection_fg.map(|tc| tc.0);
        let selection_inactive_bg = c(self.selection_inactive_bg, bg);
        let selection_inactive_fg = self.selection_inactive_fg.map(|tc| tc.0);

        let default_graph = vec![red, yellow, cyan, green, magenta, blue];
        let default_authors = vec![red, yellow, cyan, magenta, green];

        Theme {
            bg,
            fg,
            muted,
            border_active,
            border_inactive,
            title_active,
            title_inactive,
            counter_active,
            counter_inactive,
            selection_bg,
            selection_fg,
            selection_inactive_bg,
            selection_inactive_fg,
            header: HeaderTheme {
                bg: c(self.header.bg, bg),
                logo: c(self.header.logo, cyan),
                separator: c(self.header.separator, muted),
                text: c(self.header.text, fg),
                branch: c(self.header.branch, green),
                sync: c(self.header.sync, yellow),
                remote: c(self.header.remote, muted),
                stash: c(self.header.stash, magenta),
                busy: c(self.header.busy, cyan),
            },
            footer: FooterTheme {
                bg: c(self.footer.bg, bg),
                hint: c(self.footer.hint, blue),
                meta: c(self.footer.meta, muted),
                toast_ok: c(self.footer.toast_ok, green),
                toast_error: c(self.footer.toast_error, red),
                switch_status: c(self.footer.switch_status, cyan),
            },
            file_manager: FileManagerTheme {
                subbar_bg: c(self.file_manager.subbar_bg, bg),
                search_bg: c(self.file_manager.search_bg, selection_inactive_bg),
                search_query: c(self.file_manager.search_query, cyan),
                subbar_text: c(self.file_manager.subbar_text, muted),
                dir: c(self.file_manager.dir, blue),
                file: c(self.file_manager.file, white),
                ignored: c(self.file_manager.ignored, dim),
                symlink: c(self.file_manager.symlink, muted),
                badge_tracked: c(self.file_manager.badge_tracked, cyan),
                badge_modified: c(self.file_manager.badge_modified, yellow),
                badge_staged: c(self.file_manager.badge_staged, green),
                badge_untracked: c(self.file_manager.badge_untracked, muted),
                badge_nested_git: c(self.file_manager.badge_nested_git, red),
            },
            working_dir: WorkingDirTheme {
                subbar_bg: c(self.working_dir.subbar_bg, bg),
                subbar_text: c(self.working_dir.subbar_text, muted),
                clean: c(self.working_dir.clean, green),
                index_status: c(self.working_dir.index_status, green),
                worktree_status: c(self.working_dir.worktree_status, red),
                path: c(self.working_dir.path, fg),
                path_staged: c(self.working_dir.path_staged, green),
                path_deleted: c(self.working_dir.path_deleted, red),
                additions: c(self.working_dir.additions, green),
                deletions: c(self.working_dir.deletions, red),
                new_label: c(self.working_dir.new_label, yellow),
            },
            branches: BranchesTheme {
                current: c(self.branches.current, green),
                other: c(self.branches.other, fg),
                hook_badge: c(self.branches.hook_badge, cyan),
                upstream: c(self.branches.upstream, muted),
                sync_clean: c(self.branches.sync_clean, green),
                sync_ahead: c(self.branches.sync_ahead, cyan),
                sync_behind: c(self.branches.sync_behind, yellow),
                empty: c(self.branches.empty, muted),
            },
            commits: CommitsTheme {
                hash_pushed: c(self.commits.hash_pushed, yellow),
                hash_unpushed: c(self.commits.hash_unpushed, red),
                cherry_pick: c(self.commits.cherry_pick, cyan),
                subject: c(self.commits.subject, fg),
                empty_title: c(self.commits.empty_title, yellow),
                empty_hint: c(self.commits.empty_hint, muted),
                graph: self
                    .commits
                    .graph
                    .as_ref()
                    .filter(|v| !v.is_empty())
                    .map(|v| v.iter().map(|tc| tc.0).collect())
                    .unwrap_or(default_graph),
                authors: self
                    .commits
                    .authors
                    .as_ref()
                    .filter(|v| !v.is_empty())
                    .map(|v| v.iter().map(|tc| tc.0).collect())
                    .unwrap_or(default_authors),
            },
            diff: DiffTheme {
                bg: c(self.diff.bg, bg),
                added: c(self.diff.added, green),
                removed: c(self.diff.removed, red),
                hunk: c(self.diff.hunk, cyan),
                header: c(self.diff.header, yellow),
                file_header: c(self.diff.file_header, fg),
                meta: c(self.diff.meta, muted),
                context: c(self.diff.context, fg),
                line_number: c(self.diff.line_number, muted),
                preview_header: c(self.diff.preview_header, cyan),
                preview_dir: c(self.diff.preview_dir, blue),
                preview_file: c(self.diff.preview_file, white),
                preview_notice: c(self.diff.preview_notice, yellow),
                scrollbar_thumb: c(self.diff.scrollbar_thumb, yellow),
                scrollbar_track: c(self.diff.scrollbar_track, muted),
            },
            modal: ModalTheme {
                bg: c(self.modal.bg, bg),
                fg: c(self.modal.fg, fg),
                border: c(self.modal.border, green),
                border_unfocused: c(self.modal.border_unfocused, muted),
                border_info: c(self.modal.border_info, cyan),
                border_warning: c(self.modal.border_warning, yellow),
                border_error: c(self.modal.border_error, red),
                border_accent: c(self.modal.border_accent, magenta),
                hint: c(self.modal.hint, blue),
                prompt: c(self.modal.prompt, muted),
                input_prefix: c(self.modal.input_prefix, green),
                input_hint: c(self.modal.input_hint, yellow),
                command_preview: c(self.modal.command_preview, cyan),
                confirm_ok: c(self.modal.confirm_ok, green),
                confirm_cancel: c(self.modal.confirm_cancel, fg),
                summary_warn: c(self.modal.summary_warn, yellow),
                summary_over: c(self.modal.summary_over, red),
                help_global: c(self.modal.help_global, green),
                help_file_manager: c(self.modal.help_file_manager, yellow),
                help_working_dir: c(self.modal.help_working_dir, cyan),
                help_git: c(self.modal.help_git, red),
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy: Option<ThemeColor>,
}

impl HeaderThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FooterThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toast_ok: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toast_error: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_status: Option<ThemeColor>,
}

impl FooterThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileManagerThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subbar_bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_query: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subbar_text: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symlink: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_tracked: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_modified: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_staged: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_untracked: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_nested_git: Option<ThemeColor>,
}

impl FileManagerThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkingDirThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subbar_bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subbar_text: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clean: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_status: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_status: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_staged: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_deleted: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additions: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletions: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_label: Option<ThemeColor>,
}

impl WorkingDirThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchesThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_badge: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_clean: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_ahead: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_behind: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<ThemeColor>,
}

impl BranchesThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitsThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash_pushed: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash_unpushed: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cherry_pick: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_title: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_hint: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<Vec<ThemeColor>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<ThemeColor>>,
}

impl CommitsThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunk: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_header: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_number: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_header: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_dir: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_file: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_notice: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrollbar_thumb: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrollbar_track: Option<ThemeColor>,
}

impl DiffThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalThemeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_unfocused: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_info: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_warning: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_error: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_accent: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_prefix: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_hint: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_preview: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_ok: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_cancel: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_warn: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_over: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_global: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_file_manager: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_working_dir: Option<ThemeColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_git: Option<ThemeColor>,
}

impl ModalThemeConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Resolved concrete colors used during TUI rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub muted: Color,
    pub border_active: Color,
    pub border_inactive: Color,
    pub title_active: Color,
    pub title_inactive: Color,
    pub counter_active: Color,
    pub counter_inactive: Color,
    pub selection_bg: Option<Color>,
    pub selection_fg: Option<Color>,
    pub selection_inactive_bg: Color,
    pub selection_inactive_fg: Option<Color>,
    pub header: HeaderTheme,
    pub footer: FooterTheme,
    pub file_manager: FileManagerTheme,
    pub working_dir: WorkingDirTheme,
    pub branches: BranchesTheme,
    pub commits: CommitsTheme,
    pub diff: DiffTheme,
    pub modal: ModalTheme,
}

impl Default for Theme {
    fn default() -> Self {
        ThemeConfig::default().resolve()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderTheme {
    pub bg: Color,
    pub logo: Color,
    pub separator: Color,
    pub text: Color,
    pub branch: Color,
    pub sync: Color,
    pub remote: Color,
    pub stash: Color,
    pub busy: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterTheme {
    pub bg: Color,
    pub hint: Color,
    pub meta: Color,
    pub toast_ok: Color,
    pub toast_error: Color,
    pub switch_status: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileManagerTheme {
    pub subbar_bg: Color,
    pub search_bg: Color,
    pub search_query: Color,
    pub subbar_text: Color,
    pub dir: Color,
    pub file: Color,
    pub ignored: Color,
    pub symlink: Color,
    pub badge_tracked: Color,
    pub badge_modified: Color,
    pub badge_staged: Color,
    pub badge_untracked: Color,
    pub badge_nested_git: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingDirTheme {
    pub subbar_bg: Color,
    pub subbar_text: Color,
    pub clean: Color,
    pub index_status: Color,
    pub worktree_status: Color,
    pub path: Color,
    pub path_staged: Color,
    pub path_deleted: Color,
    pub additions: Color,
    pub deletions: Color,
    pub new_label: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchesTheme {
    pub current: Color,
    pub other: Color,
    pub hook_badge: Color,
    pub upstream: Color,
    pub sync_clean: Color,
    pub sync_ahead: Color,
    pub sync_behind: Color,
    pub empty: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitsTheme {
    pub hash_pushed: Color,
    pub hash_unpushed: Color,
    pub cherry_pick: Color,
    pub subject: Color,
    pub empty_title: Color,
    pub empty_hint: Color,
    pub graph: Vec<Color>,
    pub authors: Vec<Color>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffTheme {
    pub bg: Color,
    pub added: Color,
    pub removed: Color,
    pub hunk: Color,
    pub header: Color,
    pub file_header: Color,
    pub meta: Color,
    pub context: Color,
    pub line_number: Color,
    pub preview_header: Color,
    pub preview_dir: Color,
    pub preview_file: Color,
    pub preview_notice: Color,
    pub scrollbar_thumb: Color,
    pub scrollbar_track: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModalTheme {
    pub bg: Color,
    pub fg: Color,
    pub border: Color,
    pub border_unfocused: Color,
    pub border_info: Color,
    pub border_warning: Color,
    pub border_error: Color,
    pub border_accent: Color,
    pub hint: Color,
    pub prompt: Color,
    pub input_prefix: Color,
    pub input_hint: Color,
    pub command_preview: Color,
    pub confirm_ok: Color,
    pub confirm_cancel: Color,
    pub summary_warn: Color,
    pub summary_over: Color,
    pub help_global: Color,
    pub help_file_manager: Color,
    pub help_working_dir: Color,
    pub help_git: Color,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_ansi_and_indexed_colors_and_rejects_invalid() {
        assert_eq!(
            ThemeColor::parse("#a6e3a1").unwrap().0,
            Color::Rgb(0xa6, 0xe3, 0xa1)
        );
        assert_eq!(
            ThemeColor::parse("#F0a").unwrap().0,
            Color::Rgb(0xff, 0x00, 0xaa)
        );
        assert_eq!(ThemeColor::parse("dark-gray").unwrap().0, Color::DarkGray);
        assert_eq!(ThemeColor::parse("bright_cyan").unwrap().0, Color::LightCyan);
        assert_eq!(ThemeColor::parse("default").unwrap().0, Color::Reset);
        assert_eq!(ThemeColor::parse("208").unwrap().0, Color::Indexed(208));
        assert!(ThemeColor::parse("#12345").is_err());
        assert!(ThemeColor::parse("not-a-color").is_err());
        assert!(ThemeColor::parse("999").is_err());
    }

    #[test]
    fn base_palette_flows_to_elements_and_element_overrides_win() {
        let cfg: ThemeConfig = toml::from_str(
            r##"
            bg = "#1e1e2e"
            green = "#a6e3a1"
            red = "#f38ba8"
            [commits]
            hash_unpushed = "#fab387"
            graph = ["#f38ba8", "#89b4fa"]
            [diff]
            added = "#40a02b"
            "##,
        )
        .unwrap();

        let theme = cfg.resolve();
        assert_eq!(theme.bg, Color::Rgb(0x1e, 0x1e, 0x2e));
        assert_eq!(theme.header.bg, Color::Rgb(0x1e, 0x1e, 0x2e));
        assert_eq!(theme.border_active, Color::Rgb(0xa6, 0xe3, 0xa1));
        assert_eq!(theme.working_dir.clean, Color::Rgb(0xa6, 0xe3, 0xa1));
        assert_eq!(theme.diff.added, Color::Rgb(0x40, 0xa0, 0x2b));
        assert_eq!(theme.diff.removed, Color::Rgb(0xf3, 0x8b, 0xa8));
        assert_eq!(theme.commits.hash_unpushed, Color::Rgb(0xfa, 0xb3, 0x87));
        assert_eq!(
            theme.commits.graph,
            vec![Color::Rgb(0xf3, 0x8b, 0xa8), Color::Rgb(0x89, 0xb4, 0xfa)]
        );
    }

    #[test]
    fn empty_commit_palettes_fall_back_to_non_empty_defaults() {
        let cfg: ThemeConfig = toml::from_str(
            r#"
            [commits]
            graph = []
            authors = []
            "#,
        )
        .unwrap();
        let theme = cfg.resolve();
        assert!(!theme.commits.graph.is_empty());
        assert!(!theme.commits.authors.is_empty());
    }
}
