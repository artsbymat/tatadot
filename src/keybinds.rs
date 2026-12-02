use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A single key press such as `j`, `P`, `ctrl+f`, `shift+tab`, `space`, `enter`, or `f5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyStroke {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyStroke {
    pub const fn new(code: KeyCode, modifiers: KeyModifiers) -> Self {
        Self { code, modifiers }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        if s.is_empty() {
            return Err("keybind cannot be empty".to_string());
        }

        // Handle literal '+' or modifier-joined combinations like "ctrl++".
        let mut modifiers = KeyModifiers::NONE;
        let parts: Vec<&str> = if s == "+" {
            vec!["+"]
        } else if let Some(prefix) = s.strip_suffix("++") {
            let mut p: Vec<&str> = prefix.split('+').filter(|x| !x.is_empty()).collect();
            p.push("+");
            p
        } else {
            s.split('+').collect()
        };

        if parts.is_empty() || parts.iter().any(|p| p.trim().is_empty()) {
            return Err(format!("invalid keybind '{raw}'"));
        }

        let key_part = parts[parts.len() - 1].trim();
        for &m in &parts[..parts.len() - 1] {
            match m.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "c" => modifiers |= KeyModifiers::CONTROL,
                "alt" | "meta" | "m" => modifiers |= KeyModifiers::ALT,
                "shift" | "s" => modifiers |= KeyModifiers::SHIFT,
                other => {
                    return Err(format!(
                        "invalid modifier '{other}' in keybind '{raw}' (expected ctrl, alt, or shift)"
                    ));
                }
            }
        }

        let code = parse_key_code(key_part, &mut modifiers)
            .ok_or_else(|| format!("invalid key '{key_part}' in keybind '{raw}'"))?;

        // Normalize BackTab and Char+Shift so matching matches crossterm reliably.
        let (code, modifiers) = normalize_stroke(code, modifiers);
        Ok(Self { code, modifiers })
    }

    pub fn matches(self, key: KeyEvent) -> bool {
        let (norm_code, norm_mods) = normalize_stroke(key.code, key.modifiers);
        self.code == norm_code && self.modifiers == norm_mods
    }

    pub fn format(self) -> String {
        let mut out = String::new();
        if self.modifiers.contains(KeyModifiers::CONTROL) {
            out.push_str("ctrl+");
        }
        if self.modifiers.contains(KeyModifiers::ALT) {
            out.push_str("alt+");
        }
        if self.modifiers.contains(KeyModifiers::SHIFT) {
            out.push_str("shift+");
        }
        match self.code {
            KeyCode::Char(' ') => out.push_str("space"),
            KeyCode::Char(c) => out.push(c),
            KeyCode::Enter => out.push_str("enter"),
            KeyCode::Esc => out.push_str("esc"),
            KeyCode::Tab => out.push_str("tab"),
            KeyCode::BackTab => out.push_str("shift+tab"),
            KeyCode::Backspace => out.push_str("backspace"),
            KeyCode::Delete => out.push_str("delete"),
            KeyCode::Insert => out.push_str("insert"),
            KeyCode::Up => out.push_str("up"),
            KeyCode::Down => out.push_str("down"),
            KeyCode::Left => out.push_str("left"),
            KeyCode::Right => out.push_str("right"),
            KeyCode::Home => out.push_str("home"),
            KeyCode::End => out.push_str("end"),
            KeyCode::PageUp => out.push_str("pageup"),
            KeyCode::PageDown => out.push_str("pagedown"),
            KeyCode::F(n) => out.push_str(&format!("f{n}")),
            _ => out.push_str("unknown"),
        }
        out
    }

    /// Compact human-readable label for footer/help hints.
    pub fn display(self) -> String {
        let mut out = String::new();
        if self.modifiers.contains(KeyModifiers::CONTROL) {
            out.push_str("Ctrl+");
        }
        if self.modifiers.contains(KeyModifiers::ALT) {
            out.push_str("Alt+");
        }
        if self.modifiers.contains(KeyModifiers::SHIFT) {
            out.push_str("S-");
        }
        match self.code {
            KeyCode::Char(' ') => out.push_str("Space"),
            KeyCode::Char(c) => out.push(c),
            KeyCode::Enter => out.push_str("Enter"),
            KeyCode::Esc => out.push_str("Esc"),
            KeyCode::Tab => out.push_str("Tab"),
            KeyCode::BackTab => out.push_str("S-Tab"),
            KeyCode::Backspace => out.push_str("Bksp"),
            KeyCode::Delete => out.push_str("Del"),
            KeyCode::Insert => out.push_str("Ins"),
            KeyCode::Up => out.push_str("Up"),
            KeyCode::Down => out.push_str("Down"),
            KeyCode::Left => out.push_str("Left"),
            KeyCode::Right => out.push_str("Right"),
            KeyCode::Home => out.push_str("Home"),
            KeyCode::End => out.push_str("End"),
            KeyCode::PageUp => out.push_str("PgUp"),
            KeyCode::PageDown => out.push_str("PgDn"),
            KeyCode::F(n) => out.push_str(&format!("F{n}")),
            _ => out.push('?'),
        }
        out
    }
}

fn parse_key_code(part: &str, modifiers: &mut KeyModifiers) -> Option<KeyCode> {
    let mut chars = part.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        if modifiers.contains(KeyModifiers::SHIFT) && ch.is_ascii_alphabetic() {
            modifiers.remove(KeyModifiers::SHIFT);
            return Some(KeyCode::Char(ch.to_ascii_uppercase()));
        }
        if modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) && ch.is_ascii_alphabetic()
        {
            return Some(KeyCode::Char(ch.to_ascii_lowercase()));
        }
        return Some(KeyCode::Char(ch));
    }

    let norm: String = part
        .chars()
        .filter(|c| !matches!(c, '_' | '-' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect();

    if let Some(rest) = norm.strip_prefix('f')
        && !rest.is_empty()
        && let Ok(n) = rest.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return Some(KeyCode::F(n));
    }

    match norm.as_str() {
        "space" | "spc" => Some(KeyCode::Char(' ')),
        "enter" | "return" | "cr" => Some(KeyCode::Enter),
        "esc" | "escape" => Some(KeyCode::Esc),
        "tab" => {
            if modifiers.contains(KeyModifiers::SHIFT) {
                modifiers.remove(KeyModifiers::SHIFT);
                Some(KeyCode::BackTab)
            } else {
                Some(KeyCode::Tab)
            }
        }
        "backtab" | "stab" => {
            modifiers.remove(KeyModifiers::SHIFT);
            Some(KeyCode::BackTab)
        }
        "backspace" | "bksp" | "bs" => Some(KeyCode::Backspace),
        "delete" | "del" => Some(KeyCode::Delete),
        "insert" | "ins" => Some(KeyCode::Insert),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        "left" => Some(KeyCode::Left),
        "right" => Some(KeyCode::Right),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pageup" | "pgup" => Some(KeyCode::PageUp),
        "pagedown" | "pgdn" | "pgdown" => Some(KeyCode::PageDown),
        _ => None,
    }
}

fn normalize_stroke(code: KeyCode, modifiers: KeyModifiers) -> (KeyCode, KeyModifiers) {
    let mut mods = modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
    match code {
        KeyCode::Char(c) => {
            // Case/symbol of `c` already encodes Shift for printable chars.
            mods.remove(KeyModifiers::SHIFT);
            let c = if mods.contains(KeyModifiers::CONTROL) {
                c.to_ascii_lowercase()
            } else {
                c
            };
            (KeyCode::Char(c), mods)
        }
        KeyCode::BackTab => {
            mods.remove(KeyModifiers::SHIFT);
            (KeyCode::BackTab, mods)
        }
        other => (other, mods),
    }
}

/// One or more keystrokes bound to an action. Accepts `"j"`, `["j", "down"]`, or `[]` (disabled).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyBinding(pub Vec<KeyStroke>);

impl KeyBinding {
    pub fn from_strs(keys: &[&str]) -> Self {
        Self(
            keys.iter()
                .map(|k| KeyStroke::parse(k).expect("valid default keybind"))
                .collect(),
        )
    }

    pub fn matches(&self, key: KeyEvent) -> bool {
        self.0.iter().any(|ks| ks.matches(key))
    }

    /// First key label (or `-` when disabled), suitable for compact footer hints.
    pub fn primary(&self) -> String {
        self.0
            .first()
            .map_or_else(|| "-".to_string(), |k| k.display())
    }

    /// Up to `max` key labels joined by `/` (or `-` when disabled).
    pub fn joined(&self, max: usize) -> String {
        if self.0.is_empty() {
            return "-".to_string();
        }
        self.0
            .iter()
            .take(max)
            .map(|k| k.display())
            .collect::<Vec<_>>()
            .join("/")
    }
}

impl Serialize for KeyBinding {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.len() == 1 {
            serializer.serialize_str(&self.0[0].format())
        } else {
            let list: Vec<String> = self.0.iter().map(|k| k.format()).collect();
            list.serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for KeyBinding {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMany {
            One(String),
            Many(Vec<String>),
        }

        let raw_list = match OneOrMany::deserialize(deserializer)? {
            OneOrMany::One(s) => vec![s],
            OneOrMany::Many(v) => v,
        };
        let mut strokes = Vec::with_capacity(raw_list.len());
        for raw in raw_list {
            strokes.push(KeyStroke::parse(&raw).map_err(de::Error::custom)?);
        }
        Ok(Self(strokes))
    }
}

fn b(opt: &Option<KeyBinding>, default: &[&str]) -> KeyBinding {
    opt.clone().unwrap_or_else(|| KeyBinding::from_strs(default))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindsConfig {
    #[serde(default, skip_serializing_if = "GlobalKeybindsConfig::is_empty")]
    pub global: GlobalKeybindsConfig,
    #[serde(default, skip_serializing_if = "NavigationKeybindsConfig::is_empty")]
    pub navigation: NavigationKeybindsConfig,
    #[serde(default, skip_serializing_if = "FileManagerKeybindsConfig::is_empty")]
    pub file_manager: FileManagerKeybindsConfig,
    #[serde(default, skip_serializing_if = "WorkingDirKeybindsConfig::is_empty")]
    pub working_dir: WorkingDirKeybindsConfig,
    #[serde(default, skip_serializing_if = "BranchesKeybindsConfig::is_empty")]
    pub branches: BranchesKeybindsConfig,
    #[serde(default, skip_serializing_if = "CommitsKeybindsConfig::is_empty")]
    pub commits: CommitsKeybindsConfig,
    #[serde(default, skip_serializing_if = "DiffKeybindsConfig::is_empty")]
    pub diff: DiffKeybindsConfig,
    #[serde(default, skip_serializing_if = "ModalKeybindsConfig::is_empty")]
    pub modal: ModalKeybindsConfig,
}

impl KeybindsConfig {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn resolve(&self) -> Keybinds {
        Keybinds {
            global: GlobalKeybinds {
                quit: b(&self.global.quit, &["q"]),
                force_quit: b(&self.global.force_quit, &["ctrl+c"]),
                help: b(&self.global.help, &["?"]),
                hook_output: b(&self.global.hook_output, &["O"]),
                panel_1: b(&self.global.panel_1, &["1"]),
                panel_2: b(&self.global.panel_2, &["2"]),
                panel_3: b(&self.global.panel_3, &["3"]),
                panel_4: b(&self.global.panel_4, &["4"]),
                panel_5: b(&self.global.panel_5, &["5"]),
                next_panel: b(&self.global.next_panel, &["tab"]),
                prev_panel: b(&self.global.prev_panel, &["shift+tab"]),
                column_left: b(&self.global.column_left, &["H"]),
                column_right: b(&self.global.column_right, &["L"]),
                refresh: b(&self.global.refresh, &["R", "f5"]),
                fetch: b(&self.global.fetch, &["f"]),
                pull: b(&self.global.pull, &["p"]),
                push: b(&self.global.push, &["P"]),
            },
            navigation: NavigationKeybinds {
                down: b(&self.navigation.down, &["j", "down"]),
                up: b(&self.navigation.up, &["k", "up"]),
                top: b(&self.navigation.top, &["g", "home"]),
                bottom: b(&self.navigation.bottom, &["G", "end"]),
            },
            file_manager: FileManagerKeybinds {
                open: b(&self.file_manager.open, &["enter"]),
                enter_dir: b(&self.file_manager.enter_dir, &["l", "right"]),
                parent: b(&self.file_manager.parent, &["backspace", "h", "left"]),
                root: b(&self.file_manager.root, &["~"]),
                toggle_hidden: b(&self.file_manager.toggle_hidden, &["."]),
                search: b(&self.file_manager.search, &["/"]),
                clear_search: b(&self.file_manager.clear_search, &["esc"]),
                search_confirm: b(&self.file_manager.search_confirm, &["enter"]),
                search_cancel: b(&self.file_manager.search_cancel, &["esc"]),
                recursive_search: b(&self.file_manager.recursive_search, &["ctrl+f"]),
                track: b(&self.file_manager.track, &["space", "a"]),
                untrack: b(&self.file_manager.untrack, &["u"]),
                edit: b(&self.file_manager.edit, &["e"]),
            },
            working_dir: WorkingDirKeybinds {
                inspect_diff: b(&self.working_dir.inspect_diff, &["enter"]),
                toggle_stage: b(&self.working_dir.toggle_stage, &["space"]),
                toggle_stage_all: b(&self.working_dir.toggle_stage_all, &["a"]),
                commit: b(&self.working_dir.commit, &["c"]),
                commit_editor: b(&self.working_dir.commit_editor, &["C"]),
                amend: b(&self.working_dir.amend, &["A"]),
                discard: b(&self.working_dir.discard, &["d"]),
                stash_push: b(&self.working_dir.stash_push, &["s"]),
                stash_manager: b(&self.working_dir.stash_manager, &["S"]),
                edit: b(&self.working_dir.edit, &["e"]),
            },
            branches: BranchesKeybinds {
                checkout: b(&self.branches.checkout, &["space", "enter"]),
                new: b(&self.branches.new, &["n"]),
                rename: b(&self.branches.rename, &["r"]),
                delete: b(&self.branches.delete, &["d"]),
                force_delete: b(&self.branches.force_delete, &["D"]),
                merge: b(&self.branches.merge, &["M"]),
                rebase: b(&self.branches.rebase, &["b"]),
            },
            commits: CommitsKeybinds {
                inspect_diff: b(&self.commits.inspect_diff, &["enter"]),
                checkout: b(&self.commits.checkout, &["space"]),
                copy_hash: b(&self.commits.copy_hash, &["y"]),
                cherry_pick_copy: b(&self.commits.cherry_pick_copy, &["c"]),
                cherry_pick_paste: b(&self.commits.cherry_pick_paste, &["v"]),
                cherry_pick_clear: b(&self.commits.cherry_pick_clear, &["esc"]),
                rebase_interactive: b(&self.commits.rebase_interactive, &["i"]),
                revert: b(&self.commits.revert, &["t"]),
                drop: b(&self.commits.drop, &["d"]),
            },
            diff: DiffKeybinds {
                back: b(&self.diff.back, &["esc"]),
                half_page_down: b(&self.diff.half_page_down, &["ctrl+d"]),
                half_page_up: b(&self.diff.half_page_up, &["ctrl+u"]),
                page_down: b(&self.diff.page_down, &["pagedown"]),
                page_up: b(&self.diff.page_up, &["pageup"]),
                scroll_left: b(&self.diff.scroll_left, &["h", "left"]),
                scroll_right: b(&self.diff.scroll_right, &["l", "right"]),
            },
            modal: ModalKeybinds {
                close: b(&self.modal.close, &["esc", "enter", "q", "?"]),
                confirm_yes: b(&self.modal.confirm_yes, &["y", "Y", "enter"]),
                confirm_no: b(&self.modal.confirm_no, &["n", "N", "esc"]),
                input_confirm: b(&self.modal.input_confirm, &["enter"]),
                input_cancel: b(&self.modal.input_cancel, &["esc"]),
                commit_submit: b(&self.modal.commit_submit, &["ctrl+s"]),
                commit_submit_summary: b(&self.modal.commit_submit_summary, &["enter"]),
                commit_toggle_field: b(&self.modal.commit_toggle_field, &["tab", "shift+tab"]),
                commit_close: b(&self.modal.commit_close, &["esc"]),
                stash_close: b(&self.modal.stash_close, &["esc", "q"]),
                stash_apply: b(&self.modal.stash_apply, &["space"]),
                stash_pop: b(&self.modal.stash_pop, &["g"]),
                stash_drop: b(&self.modal.stash_drop, &["d"]),
                hook_close: b(&self.modal.hook_close, &["esc", "O", "q"]),
                hook_page_up: b(&self.modal.hook_page_up, &["pageup"]),
                hook_page_down: b(&self.modal.hook_page_down, &["pagedown"]),
                hook_left: b(&self.modal.hook_left, &["h", "left"]),
                hook_right: b(&self.modal.hook_right, &["l", "right"]),
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quit: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_quit: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_output: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_1: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_2: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_3: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_4: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_5: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_panel: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_panel: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_left: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_right: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetch: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<KeyBinding>,
}

impl GlobalKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavigationKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<KeyBinding>,
}

impl NavigationKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileManagerKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter_dir: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_hidden: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_search: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_confirm: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_cancel: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recursive_search: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untrack: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<KeyBinding>,
}

impl FileManagerKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkingDirKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspect_diff: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_stage: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_stage_all: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_editor: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amend: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discard: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_push: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_manager: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<KeyBinding>,
}

impl WorkingDirKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchesKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_delete: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebase: Option<KeyBinding>,
}

impl BranchesKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitsKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspect_diff: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_hash: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cherry_pick_copy: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cherry_pick_paste: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cherry_pick_clear: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebase_interactive: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revert: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop: Option<KeyBinding>,
}

impl CommitsKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half_page_down: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half_page_up: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_down: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_up: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_left: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_right: Option<KeyBinding>,
}

impl DiffKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalKeybindsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_yes: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_no: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_confirm: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cancel: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_submit: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_submit_summary: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_toggle_field: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_close: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_close: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_apply: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_pop: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_drop: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_close: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_page_up: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_page_down: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_left: Option<KeyBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_right: Option<KeyBinding>,
}

impl ModalKeybindsConfig {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Resolved concrete keybinds used during event handling and UI hint rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keybinds {
    pub global: GlobalKeybinds,
    pub navigation: NavigationKeybinds,
    pub file_manager: FileManagerKeybinds,
    pub working_dir: WorkingDirKeybinds,
    pub branches: BranchesKeybinds,
    pub commits: CommitsKeybinds,
    pub diff: DiffKeybinds,
    pub modal: ModalKeybinds,
}

impl Default for Keybinds {
    fn default() -> Self {
        KeybindsConfig::default().resolve()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalKeybinds {
    pub quit: KeyBinding,
    pub force_quit: KeyBinding,
    pub help: KeyBinding,
    pub hook_output: KeyBinding,
    pub panel_1: KeyBinding,
    pub panel_2: KeyBinding,
    pub panel_3: KeyBinding,
    pub panel_4: KeyBinding,
    pub panel_5: KeyBinding,
    pub next_panel: KeyBinding,
    pub prev_panel: KeyBinding,
    pub column_left: KeyBinding,
    pub column_right: KeyBinding,
    pub refresh: KeyBinding,
    pub fetch: KeyBinding,
    pub pull: KeyBinding,
    pub push: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationKeybinds {
    pub down: KeyBinding,
    pub up: KeyBinding,
    pub top: KeyBinding,
    pub bottom: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileManagerKeybinds {
    pub open: KeyBinding,
    pub enter_dir: KeyBinding,
    pub parent: KeyBinding,
    pub root: KeyBinding,
    pub toggle_hidden: KeyBinding,
    pub search: KeyBinding,
    pub clear_search: KeyBinding,
    pub search_confirm: KeyBinding,
    pub search_cancel: KeyBinding,
    pub recursive_search: KeyBinding,
    pub track: KeyBinding,
    pub untrack: KeyBinding,
    pub edit: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingDirKeybinds {
    pub inspect_diff: KeyBinding,
    pub toggle_stage: KeyBinding,
    pub toggle_stage_all: KeyBinding,
    pub commit: KeyBinding,
    pub commit_editor: KeyBinding,
    pub amend: KeyBinding,
    pub discard: KeyBinding,
    pub stash_push: KeyBinding,
    pub stash_manager: KeyBinding,
    pub edit: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchesKeybinds {
    pub checkout: KeyBinding,
    pub new: KeyBinding,
    pub rename: KeyBinding,
    pub delete: KeyBinding,
    pub force_delete: KeyBinding,
    pub merge: KeyBinding,
    pub rebase: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitsKeybinds {
    pub inspect_diff: KeyBinding,
    pub checkout: KeyBinding,
    pub copy_hash: KeyBinding,
    pub cherry_pick_copy: KeyBinding,
    pub cherry_pick_paste: KeyBinding,
    pub cherry_pick_clear: KeyBinding,
    pub rebase_interactive: KeyBinding,
    pub revert: KeyBinding,
    pub drop: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffKeybinds {
    pub back: KeyBinding,
    pub half_page_down: KeyBinding,
    pub half_page_up: KeyBinding,
    pub page_down: KeyBinding,
    pub page_up: KeyBinding,
    pub scroll_left: KeyBinding,
    pub scroll_right: KeyBinding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModalKeybinds {
    pub close: KeyBinding,
    pub confirm_yes: KeyBinding,
    pub confirm_no: KeyBinding,
    pub input_confirm: KeyBinding,
    pub input_cancel: KeyBinding,
    pub commit_submit: KeyBinding,
    pub commit_submit_summary: KeyBinding,
    pub commit_toggle_field: KeyBinding,
    pub commit_close: KeyBinding,
    pub stash_close: KeyBinding,
    pub stash_apply: KeyBinding,
    pub stash_pop: KeyBinding,
    pub stash_drop: KeyBinding,
    pub hook_close: KeyBinding,
    pub hook_page_up: KeyBinding,
    pub hook_page_down: KeyBinding,
    pub hook_left: KeyBinding,
    pub hook_right: KeyBinding,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_strokes_and_matches_crossterm_events() {
        let ctrl_f = KeyStroke::parse("ctrl+f").unwrap();
        assert!(ctrl_f.matches(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL)));
        assert!(!ctrl_f.matches(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE)));

        let upper_p = KeyStroke::parse("P").unwrap();
        assert!(upper_p.matches(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::SHIFT)));
        assert!(upper_p.matches(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::NONE)));
        assert!(!upper_p.matches(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE)));

        let shift_tab = KeyStroke::parse("shift+tab").unwrap();
        assert!(shift_tab.matches(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)));
        assert!(shift_tab.matches(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE)));

        let plus = KeyStroke::parse("+").unwrap();
        assert!(plus.matches(KeyEvent::new(KeyCode::Char('+'), KeyModifiers::NONE)));

        let f5 = KeyStroke::parse("f5").unwrap();
        assert!(f5.matches(KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE)));

        assert!(KeyStroke::parse("").is_err());
        assert!(KeyStroke::parse("super+x").is_err());
        assert!(KeyStroke::parse("ctrl+notakey").is_err());
    }

    #[test]
    fn deserializes_single_multiple_and_disabled_keybinds() {
        let cfg: KeybindsConfig = toml::from_str(
            r#"
            [global]
            quit = "Q"
            refresh = ["r", "f5"]
            push = []
            [navigation]
            down = ["n", "down"]
            "#,
        )
        .unwrap();

        let kb = cfg.resolve();
        assert!(kb.global.quit.matches(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT)));
        assert!(!kb.global.quit.matches(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)));
        assert!(kb.global.refresh.matches(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE)));
        assert!(kb.global.refresh.matches(KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE)));
        assert!(kb.global.push.0.is_empty());
        assert_eq!(kb.global.push.primary(), "-");
        assert!(kb.navigation.down.matches(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE)));
        // Unspecified bindings keep defaults.
        assert!(kb.navigation.up.matches(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE)));
    }
}
