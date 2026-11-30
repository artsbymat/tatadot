use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// UTF-8 safe text input buffer with terminal/readline-style editing bindings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    /// Byte index into `text`, always on a UTF-8 char boundary (`0..=text.len()`).
    cursor: usize,
}

impl From<String> for TextInput {
    fn from(text: String) -> Self {
        let cursor = text.len();
        Self { text, cursor }
    }
}

impl From<&str> for TextInput {
    fn from(text: &str) -> Self {
        Self::from(text.to_string())
    }
}

impl TextInput {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    /// Handle a key event using terminal/readline-style bindings.
    /// Returns `true` if the key was consumed.
    pub fn handle_key(&mut self, key: KeyEvent, multiline: bool) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        match key.code {
            KeyCode::Left if ctrl || alt => self.move_word_left(),
            KeyCode::Right if ctrl || alt => self.move_word_right(),
            KeyCode::Left => self.move_left(),
            KeyCode::Right => self.move_right(),
            KeyCode::Up if multiline => self.move_up(),
            KeyCode::Down if multiline => self.move_down(),
            KeyCode::Home => self.move_line_start(),
            KeyCode::End => self.move_line_end(),
            KeyCode::Backspace if ctrl || alt => self.delete_word_backward(),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete if ctrl || alt => self.delete_word_forward(),
            KeyCode::Delete => self.delete(),
            KeyCode::Enter if multiline => self.insert_char('\n'),
            KeyCode::Char('a') if ctrl => self.move_line_start(),
            KeyCode::Char('e') if ctrl => self.move_line_end(),
            KeyCode::Char('b') if ctrl => self.move_left(),
            KeyCode::Char('f') if ctrl => self.move_right(),
            KeyCode::Char('p') if ctrl && multiline => self.move_up(),
            KeyCode::Char('n') if ctrl && multiline => self.move_down(),
            KeyCode::Char('h') if ctrl => self.backspace(),
            KeyCode::Char('d') if ctrl => self.delete(),
            KeyCode::Char('w') if ctrl => self.delete_unix_word_backward(),
            KeyCode::Char('u') if ctrl => self.delete_to_line_start(),
            KeyCode::Char('k') if ctrl => self.delete_to_line_end(),
            KeyCode::Char('b') if alt => self.move_word_left(),
            KeyCode::Char('f') if alt => self.move_word_right(),
            KeyCode::Char('d') if alt => self.delete_word_forward(),
            KeyCode::Char(c) if !ctrl && !alt => self.insert_char(c),
            _ => return false,
        }
        true
    }

    fn prev_char_boundary(&self, idx: usize) -> usize {
        self.text[..idx]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_char_boundary(&self, idx: usize) -> usize {
        self.text[idx..]
            .chars()
            .next()
            .map(|c| idx + c.len_utf8())
            .unwrap_or(self.text.len())
    }

    fn line_start(&self) -> usize {
        self.text[..self.cursor]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0)
    }

    fn line_end(&self) -> usize {
        self.text[self.cursor..]
            .find('\n')
            .map(|i| self.cursor + i)
            .unwrap_or(self.text.len())
    }

    fn prev_word_boundary(&self) -> usize {
        let mut idx = self.cursor;
        while idx > 0 {
            let prev = self.prev_char_boundary(idx);
            let ch = self.text[prev..idx].chars().next().unwrap();
            if is_word_char(ch) {
                break;
            }
            idx = prev;
        }
        while idx > 0 {
            let prev = self.prev_char_boundary(idx);
            let ch = self.text[prev..idx].chars().next().unwrap();
            if !is_word_char(ch) {
                break;
            }
            idx = prev;
        }
        idx
    }

    fn next_word_boundary(&self) -> usize {
        let mut idx = self.cursor;
        while idx < self.text.len() {
            let ch = self.text[idx..].chars().next().unwrap();
            if is_word_char(ch) {
                break;
            }
            idx += ch.len_utf8();
        }
        while idx < self.text.len() {
            let ch = self.text[idx..].chars().next().unwrap();
            if !is_word_char(ch) {
                break;
            }
            idx += ch.len_utf8();
        }
        idx
    }

    pub fn insert_char(&mut self, c: char) {
        self.text.insert(self.cursor, c);
        self.cursor += c.len_utf8();
    }

    pub fn move_left(&mut self) {
        self.cursor = self.prev_char_boundary(self.cursor);
    }

    pub fn move_right(&mut self) {
        self.cursor = self.next_char_boundary(self.cursor);
    }

    pub fn move_word_left(&mut self) {
        self.cursor = self.prev_word_boundary();
    }

    pub fn move_word_right(&mut self) {
        self.cursor = self.next_word_boundary();
    }

    pub fn move_line_start(&mut self) {
        self.cursor = self.line_start();
    }

    pub fn move_line_end(&mut self) {
        self.cursor = self.line_end();
    }

    pub fn move_up(&mut self) {
        let cur_start = self.line_start();
        if cur_start == 0 {
            return;
        }
        let col = self.text[cur_start..self.cursor].chars().count();
        let prev_end = cur_start - 1;
        let prev_start = self.text[..prev_end]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        self.cursor = byte_index_at_col(&self.text[prev_start..prev_end], col) + prev_start;
    }

    pub fn move_down(&mut self) {
        let cur_start = self.line_start();
        let cur_end = self.line_end();
        if cur_end >= self.text.len() {
            return;
        }
        let col = self.text[cur_start..self.cursor].chars().count();
        let next_start = cur_end + 1;
        let next_end = self.text[next_start..]
            .find('\n')
            .map(|i| next_start + i)
            .unwrap_or(self.text.len());
        self.cursor = byte_index_at_col(&self.text[next_start..next_end], col) + next_start;
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = self.prev_char_boundary(self.cursor);
        self.text.drain(prev..self.cursor);
        self.cursor = prev;
    }

    pub fn delete(&mut self) {
        if self.cursor >= self.text.len() {
            return;
        }
        let next = self.next_char_boundary(self.cursor);
        self.text.drain(self.cursor..next);
    }

    /// Readline `unix-word-rubout` (`Ctrl+W`): delete whitespace-delimited word before cursor.
    pub fn delete_unix_word_backward(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = self.prev_char_boundary(self.cursor);
        if self.text[prev..self.cursor].starts_with('\n') {
            self.text.drain(prev..self.cursor);
            self.cursor = prev;
            return;
        }
        let line_start = self.line_start();
        let mut idx = self.cursor;
        while idx > line_start {
            let p = self.prev_char_boundary(idx);
            let ch = self.text[p..idx].chars().next().unwrap();
            if !ch.is_whitespace() {
                break;
            }
            idx = p;
        }
        while idx > line_start {
            let p = self.prev_char_boundary(idx);
            let ch = self.text[p..idx].chars().next().unwrap();
            if ch.is_whitespace() {
                break;
            }
            idx = p;
        }
        self.text.drain(idx..self.cursor);
        self.cursor = idx;
    }

    pub fn delete_word_backward(&mut self) {
        let start = self.prev_word_boundary();
        if start < self.cursor {
            self.text.drain(start..self.cursor);
            self.cursor = start;
        }
    }

    pub fn delete_word_forward(&mut self) {
        let end = self.next_word_boundary();
        if end > self.cursor {
            self.text.drain(self.cursor..end);
        }
    }

    pub fn delete_to_line_start(&mut self) {
        let start = self.line_start();
        if start < self.cursor {
            self.text.drain(start..self.cursor);
            self.cursor = start;
        }
    }

    pub fn delete_to_line_end(&mut self) {
        let end = self.line_end();
        if end > self.cursor {
            self.text.drain(self.cursor..end);
        } else if self.cursor < self.text.len() {
            // At end of line before '\n': join with next line like readline Ctrl+K
            let next = self.next_char_boundary(self.cursor);
            self.text.drain(self.cursor..next);
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn byte_index_at_col(line: &str, col: usize) -> usize {
    line.char_indices()
        .nth(col)
        .map(|(i, _)| i)
        .unwrap_or(line.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn word_motion_and_ctrl_w_behave_like_terminal() {
        let mut input = TextInput::from("feat: add dotfile-sync");
        assert_eq!(input.cursor(), input.as_str().len());

        // Ctrl+Left jumps across word boundaries
        input.handle_key(key(KeyCode::Left, KeyModifiers::CONTROL), false);
        assert_eq!(&input.as_str()[..input.cursor()], "feat: add dotfile-");

        input.handle_key(key(KeyCode::Left, KeyModifiers::CONTROL), false);
        assert_eq!(&input.as_str()[..input.cursor()], "feat: add ");

        // Ctrl+Right jumps forward over word
        input.handle_key(key(KeyCode::Right, KeyModifiers::CONTROL), false);
        assert_eq!(&input.as_str()[..input.cursor()], "feat: add dotfile");

        // Insert in the middle
        input.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), false);
        assert_eq!(input.as_str(), "feat: add dotfiles-sync");

        // Ctrl+W deletes previous whitespace-delimited word
        input.handle_key(key(KeyCode::Char('w'), KeyModifiers::CONTROL), false);
        assert_eq!(input.as_str(), "feat: add -sync");

        // Ctrl+A / Ctrl+K / Ctrl+U
        input.handle_key(key(KeyCode::Char('a'), KeyModifiers::CONTROL), false);
        assert_eq!(input.cursor(), 0);
        input.handle_key(key(KeyCode::Right, KeyModifiers::CONTROL), false);
        input.handle_key(key(KeyCode::Char('k'), KeyModifiers::CONTROL), false);
        assert_eq!(input.as_str(), "feat");
        input.handle_key(key(KeyCode::Char('u'), KeyModifiers::CONTROL), false);
        assert_eq!(input.as_str(), "");
    }

    #[test]
    fn multiline_navigation_and_utf8_editing() {
        let mut input = TextInput::from("café 🚀\nbar");
        // Up moves to first line preserving column (col 3)
        input.handle_key(key(KeyCode::Up, KeyModifiers::NONE), true);
        assert_eq!(&input.as_str()[..input.cursor()], "caf");

        // Enter splits line at cursor
        input.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), true);
        assert_eq!(input.as_str(), "caf\né 🚀\nbar");

        // Down moves to third line
        input.handle_key(key(KeyCode::Down, KeyModifiers::NONE), true);
        assert_eq!(&input.as_str()[input.cursor()..], "bar");

        // Ctrl+E moves to end of current line
        input.handle_key(key(KeyCode::Char('e'), KeyModifiers::CONTROL), true);
        assert_eq!(input.cursor(), input.as_str().len());
    }
}
