use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Panel};
use crate::ui::{ACCENT_BLUE, ACCENT_GREEN, ACCENT_RED, BG_FOOTER, FG_MUTED};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(28)])
        .split(area);

    let left = if let Some(toast) = &app.toast {
        let color = if toast.is_error {
            ACCENT_RED
        } else {
            ACCENT_GREEN
        };
        Line::from(Span::styled(
            format!(" {}", toast.message),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ))
    } else {
        let hint = match app.active_panel {
            Panel::FileManager if app.file_manager.search_active => {
                " Type to filter │ Enter: lock │ Esc: clear search"
            }
            Panel::FileManager => {
                " Enter/l: open │ Bksp/h: up │ <space>: track │ u: untrack │ /: filter │ .: hidden │ e: edit │ ?: help"
            }
            Panel::WorkingDir => {
                " <space>: stage │ a: all │ c/C: commit │ d: discard │ s/S: stash │ e: edit │ P: push │ p: pull │ ?: help"
            }
            Panel::Branches => {
                " <space>/Enter: checkout │ n: new │ r: rename │ d/D: delete │ M: merge │ P: push │ p: pull │ f: fetch │ ?: help"
            }
            Panel::Commits => {
                " Enter: inspect diff │ <space>: checkout │ d: drop │ t: revert │ y: copy hash │ P: push │ p: pull │ ?: help"
            }
            Panel::Diff => {
                " j/k: scroll │ Ctrl+d/u: page │ h/l: horiz │ g/G: top/bottom │ Esc: back │ ?: help"
            }
        };
        Line::from(Span::styled(hint, Style::default().fg(ACCENT_BLUE)))
    };

    let right = Line::from(Span::styled(
        format!("[1-5] Panel │ v{} ", env!("CARGO_PKG_VERSION")),
        Style::default().fg(FG_MUTED),
    ));

    frame.render_widget(Paragraph::new(left).style(Style::default().bg(BG_FOOTER)), cols[0]);
    frame.render_widget(
        Paragraph::new(right)
            .alignment(ratatui::layout::Alignment::Right)
            .style(Style::default().bg(BG_FOOTER)),
        cols[1],
    );
}
