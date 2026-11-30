use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::App;
use crate::config::shorten_home;
use crate::ui::{
    ACCENT_AMBER, ACCENT_CYAN, ACCENT_GREEN, ACCENT_MAUVE, BG_BAR, FG_MUTED, FG_SUBTEXT,
};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let bare_short = shorten_home(&app.runner.bare_repo);
    let wt_short = shorten_home(&app.runner.work_tree);

    let sync_text = app
        .active_branch_info()
        .map(|b| b.sync_indicator())
        .unwrap_or_default();

    let remote_label = match &app.remote_name {
        Some(r) => format!(" ({r})"),
        None => " (no remote)".to_string(),
    };

    let mut spans = vec![
        Span::styled(
            " ● tatadot ",
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("│ ", Style::default().fg(FG_MUTED)),
        Span::styled(
            format!("project: {} ", app.project_name),
            Style::default().fg(FG_SUBTEXT),
        ),
        Span::styled("│ ", Style::default().fg(FG_MUTED)),
        Span::styled(
            format!("repo: {bare_short} "),
            Style::default().fg(FG_SUBTEXT),
        ),
        Span::styled("│ ", Style::default().fg(FG_MUTED)),
        Span::styled(
            format!("work-tree: {wt_short} "),
            Style::default().fg(FG_SUBTEXT),
        ),
        Span::styled("│ ", Style::default().fg(FG_MUTED)),
        Span::styled(
            format!("⎇ {}", app.current_branch),
            Style::default()
                .fg(ACCENT_GREEN)
                .add_modifier(Modifier::BOLD),
        ),
    ];

    if !sync_text.is_empty() {
        spans.push(Span::styled(
            format!(" {sync_text}"),
            Style::default().fg(ACCENT_AMBER),
        ));
    }

    spans.push(Span::styled(remote_label, Style::default().fg(FG_MUTED)));

    if !app.stashes.is_empty() {
        spans.push(Span::styled("  ", Style::default()));
        spans.push(Span::styled(
            format!("[stash: {}]", app.stashes.len()),
            Style::default()
                .fg(ACCENT_MAUVE)
                .add_modifier(Modifier::BOLD),
        ));
    }

    if let Some(op) = app.remote_worker.busy {
        spans.push(Span::styled("  ", Style::default()));
        spans.push(Span::styled(
            format!("⟳ {}", op.label()),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let line = Line::from(spans);
    let widget = Paragraph::new(line).style(Style::default().bg(BG_BAR));
    frame.render_widget(widget, area);
}
