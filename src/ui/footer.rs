use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Panel};
use crate::ui::{ACCENT_BLUE, ACCENT_CYAN, ACCENT_GREEN, ACCENT_RED, BG_FOOTER, FG_MUTED};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    if let (Some(stage), Some(elapsed)) = (app.switch_stage, app.switch_elapsed()) {
        let status = Paragraph::new(switch_status(stage, elapsed)).style(
            Style::default()
                .bg(BG_FOOTER)
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        );
        frame.render_widget(status, area);
        return;
    }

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
                " /: filter │ Ctrl+f: find │ Enter: open │ Space: track │ u: untrack │ ?: help"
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

    let hint = if app.hook_output.is_empty() {
        "[1-5] Panel"
    } else {
        "O: Hook output"
    };
    let right = Line::from(Span::styled(
        format!("{hint} │ v{} ", env!("CARGO_PKG_VERSION")),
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

fn switch_status(stage: &str, elapsed: Duration) -> String {
    const FRAMES: [char; 4] = ['|', '/', '-', '\\'];
    let frame = (elapsed.as_millis() / 80) % FRAMES.len() as u128;
    format!(
        " {} {stage} {}s │ O: output",
        FRAMES[frame as usize],
        elapsed.as_secs()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_status_animates_and_shows_elapsed_time() {
        let stage = "Pre-hook";
        assert_eq!(
            switch_status(stage, Duration::ZERO),
            " | Pre-hook 0s │ O: output"
        );
        assert_eq!(
            switch_status(stage, Duration::from_millis(80)),
            " / Pre-hook 0s │ O: output"
        );
        assert_eq!(
            switch_status(stage, Duration::from_secs(60)),
            " - Pre-hook 60s │ O: output"
        );
    }
}
