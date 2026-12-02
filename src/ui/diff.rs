use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::app::App;
use crate::theme::DiffTheme;
use crate::ui::panel_block;

pub fn render(frame: &mut Frame, app: &App, area: Rect, active: bool) {
    let t = &app.theme.diff;
    let prefix = if app.diff.is_preview {
        "[5]-Preview"
    } else {
        "[5]-Diff"
    };
    let title = format!("{prefix} ({})", app.diff.title);
    let total_lines = app.diff.lines.len();
    let counter = if total_lines == 0 {
        None
    } else {
        Some(format!(
            "{}/{}",
            (app.diff_scroll_y as usize + 1).min(total_lines),
            total_lines
        ))
    };

    let block = panel_block(title, counter, active, &app.theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let is_preview = app.diff.is_preview;
    let is_ansi = app.diff.is_ansi;
    let start = (app.diff_scroll_y as usize).min(total_lines);
    let end = (start + inner.height as usize).min(total_lines);
    let styled_lines: Vec<Line> = app.diff.lines[start..end]
        .iter()
        .map(|raw| {
            if is_ansi {
                parse_ansi_line(raw)
            } else if is_preview {
                style_preview_line(raw, t)
            } else {
                style_diff_line(raw, t)
            }
        })
        .collect();

    let paragraph = Paragraph::new(styled_lines)
        .style(Style::default().bg(t.bg))
        .scroll((0, app.diff_scroll_x));

    frame.render_widget(paragraph, inner);

    if total_lines > inner.height as usize {
        let mut sb_state = ScrollbarState::new(total_lines).position(app.diff_scroll_y as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .thumb_style(Style::default().fg(t.scrollbar_thumb))
            .track_style(Style::default().fg(t.scrollbar_track));
        frame.render_stateful_widget(scrollbar, inner, &mut sb_state);
    }
}

/// Parse ANSI SGR escape codes (16-color, 256-color, TrueColor, and text modifiers)
/// emitted by `bat --color=always` into styled Ratatui `Line` spans.
pub fn parse_ansi_line(input: &str) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut current_style = Style::default();
    let mut rest = input;

    while let Some(esc_pos) = rest.find('\x1b') {
        if esc_pos > 0 {
            spans.push(Span::styled(rest[..esc_pos].to_string(), current_style));
        }
        let after_esc = &rest[esc_pos + 1..];
        if let Some(csi) = after_esc.strip_prefix('[') {
            if let Some(m_pos) = csi.find(|c: char| c.is_ascii_alphabetic()) {
                let code_byte = csi.as_bytes()[m_pos];
                if code_byte == b'm' {
                    apply_sgr(&csi[..m_pos], &mut current_style);
                }
                rest = &csi[m_pos + 1..];
            } else {
                rest = "";
                break;
            }
        } else {
            rest = after_esc;
        }
    }

    if !rest.is_empty() {
        spans.push(Span::styled(rest.to_string(), current_style));
    }

    Line::from(spans)
}

fn apply_sgr(params: &str, style: &mut Style) {
    if params.is_empty() {
        *style = Style::default();
        return;
    }

    let mut nums = params.split(';').map(|p| p.parse::<u16>().unwrap_or(0));
    while let Some(code) = nums.next() {
        match code {
            0 => *style = Style::default(),
            1 => *style = style.add_modifier(Modifier::BOLD),
            2 => *style = style.add_modifier(Modifier::DIM),
            3 => *style = style.add_modifier(Modifier::ITALIC),
            4 => *style = style.add_modifier(Modifier::UNDERLINED),
            7 => *style = style.add_modifier(Modifier::REVERSED),
            22 => *style = style.remove_modifier(Modifier::BOLD | Modifier::DIM),
            23 => *style = style.remove_modifier(Modifier::ITALIC),
            24 => *style = style.remove_modifier(Modifier::UNDERLINED),
            27 => *style = style.remove_modifier(Modifier::REVERSED),
            30 => *style = style.fg(Color::Black),
            31 => *style = style.fg(Color::Red),
            32 => *style = style.fg(Color::Green),
            33 => *style = style.fg(Color::Yellow),
            34 => *style = style.fg(Color::Blue),
            35 => *style = style.fg(Color::Magenta),
            36 => *style = style.fg(Color::Cyan),
            37 => *style = style.fg(Color::Gray),
            39 => *style = style.fg(Color::Reset),
            90 => *style = style.fg(Color::DarkGray),
            91 => *style = style.fg(Color::LightRed),
            92 => *style = style.fg(Color::LightGreen),
            93 => *style = style.fg(Color::LightYellow),
            94 => *style = style.fg(Color::LightBlue),
            95 => *style = style.fg(Color::LightMagenta),
            96 => *style = style.fg(Color::LightCyan),
            97 => *style = style.fg(Color::White),
            40 => *style = style.bg(Color::Black),
            41 => *style = style.bg(Color::Red),
            42 => *style = style.bg(Color::Green),
            43 => *style = style.bg(Color::Yellow),
            44 => *style = style.bg(Color::Blue),
            45 => *style = style.bg(Color::Magenta),
            46 => *style = style.bg(Color::Cyan),
            47 => *style = style.bg(Color::Gray),
            49 => *style = style.bg(Color::Reset),
            100 => *style = style.bg(Color::DarkGray),
            101 => *style = style.bg(Color::LightRed),
            102 => *style = style.bg(Color::LightGreen),
            103 => *style = style.bg(Color::LightYellow),
            104 => *style = style.bg(Color::LightBlue),
            105 => *style = style.bg(Color::LightMagenta),
            106 => *style = style.bg(Color::LightCyan),
            107 => *style = style.bg(Color::White),
            38 | 48 => {
                let is_fg = code == 38;
                match nums.next() {
                    Some(5) => {
                        if let Some(idx) = nums.next() {
                            let c = Color::Indexed(idx as u8);
                            *style = if is_fg { style.fg(c) } else { style.bg(c) };
                        }
                    }
                    Some(2) => {
                        if let (Some(r), Some(g), Some(b)) = (nums.next(), nums.next(), nums.next())
                        {
                            let c = Color::Rgb(r as u8, g as u8, b as u8);
                            *style = if is_fg { style.fg(c) } else { style.bg(c) };
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn style_preview_line<'a>(line: &'a str, t: &DiffTheme) -> Line<'a> {
    if let Some((num, rest)) = line.split_once(" │ ") {
        Line::from(vec![
            Span::styled(format!("{num} │ "), Style::default().fg(t.line_number)),
            Span::styled(rest, Style::default().fg(t.context)),
        ])
    } else if line.starts_with("Directory:") || line.starts_with("Symlink ->") {
        Line::from(Span::styled(
            line,
            Style::default()
                .fg(t.preview_header)
                .add_modifier(Modifier::BOLD),
        ))
    } else if let Some(dir_name) = line.strip_prefix("  \x1edir ") {
        Line::from(Span::styled(
            format!("  {dir_name}"),
            Style::default()
                .fg(t.preview_dir)
                .add_modifier(Modifier::BOLD),
        ))
    } else if line.starts_with("Binary file") || line.starts_with("... preview truncated") {
        Line::from(Span::styled(line, Style::default().fg(t.preview_notice)))
    } else if line.starts_with("  ") {
        Line::from(Span::styled(line, Style::default().fg(t.preview_file)))
    } else {
        Line::from(Span::styled(line, Style::default().fg(t.context)))
    }
}

fn style_diff_line<'a>(line: &'a str, t: &DiffTheme) -> Line<'a> {
    if line.starts_with("═══") || line.starts_with("commit ") {
        Line::from(Span::styled(
            line,
            Style::default()
                .fg(t.header)
                .add_modifier(Modifier::BOLD),
        ))
    } else if line.starts_with("diff --git ")
        || line.starts_with("--- ")
        || line.starts_with("+++ ")
    {
        Line::from(Span::styled(
            line,
            Style::default()
                .fg(t.file_header)
                .add_modifier(Modifier::BOLD),
        ))
    } else if line.starts_with("@@ ") {
        Line::from(Span::styled(line, Style::default().fg(t.hunk)))
    } else if line.starts_with('+') {
        Line::from(Span::styled(line, Style::default().fg(t.added)))
    } else if line.starts_with('-') {
        Line::from(Span::styled(line, Style::default().fg(t.removed)))
    } else if line.starts_with("index ")
        || line.starts_with("Author:")
        || line.starts_with("Date:")
        || line.starts_with("... diff truncated")
    {
        Line::from(Span::styled(line, Style::default().fg(t.meta)))
    } else {
        Line::from(Span::styled(line, Style::default().fg(t.context)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bat_truecolor_and_reset_sgr() {
        let raw = "\x1b[38;2;104;105;122m   1\x1b[0m \x1b[38;2;126;156;216minit\x1b[0m";
        let line = parse_ansi_line(raw);
        assert_eq!(line.spans.len(), 3);
        assert_eq!(line.spans[0].content, "   1");
        assert_eq!(line.spans[0].style.fg, Some(Color::Rgb(104, 105, 122)));
        assert_eq!(line.spans[1].content, " ");
        assert_eq!(line.spans[2].content, "init");
        assert_eq!(line.spans[2].style.fg, Some(Color::Rgb(126, 156, 216)));
    }
}
