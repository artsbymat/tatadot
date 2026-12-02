use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::App;
use crate::config::shorten_home;
use crate::ui::{display_sync_indicator, is_basic_tty};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme.header;
    let bare_short = shorten_home(&app.runner.bare_repo);
    let wt_short = shorten_home(&app.runner.work_tree);
    let basic_tty = is_basic_tty();

    let sync_text = app
        .active_branch_info()
        .map(|b| display_sync_indicator(&b.sync_indicator()))
        .unwrap_or_default();

    let remote_label = match &app.remote_name {
        Some(r) => format!(" ({r})"),
        None => " (no remote)".to_string(),
    };

    let logo = if basic_tty { " * tatadot " } else { " ● tatadot " };
    let branch_icon = if basic_tty { "@" } else { "⎇" };
    let mut spans = vec![
        Span::styled(
            logo,
            Style::default()
                .fg(t.logo)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("│ ", Style::default().fg(t.separator)),
        Span::styled(
            format!("project: {} ", app.project_name),
            Style::default().fg(t.text),
        ),
        Span::styled("│ ", Style::default().fg(t.separator)),
        Span::styled(
            format!("repo: {bare_short} "),
            Style::default().fg(t.text),
        ),
        Span::styled("│ ", Style::default().fg(t.separator)),
        Span::styled(
            format!("work-tree: {wt_short} "),
            Style::default().fg(t.text),
        ),
        Span::styled("│ ", Style::default().fg(t.separator)),
        Span::styled(
            format!("{branch_icon} {}", app.current_branch),
            Style::default()
                .fg(t.branch)
                .add_modifier(Modifier::BOLD),
        ),
    ];

    if !sync_text.is_empty() {
        spans.push(Span::styled(
            format!(" {sync_text}"),
            Style::default().fg(t.sync),
        ));
    }

    spans.push(Span::styled(remote_label, Style::default().fg(t.remote)));

    if !app.stashes.is_empty() {
        spans.push(Span::styled("  ", Style::default()));
        spans.push(Span::styled(
            format!("[stash: {}]", app.stashes.len()),
            Style::default()
                .fg(t.stash)
                .add_modifier(Modifier::BOLD),
        ));
    }

    if let Some(op) = app.remote_worker.busy {
        let busy_icon = if basic_tty { "~" } else { "⟳" };
        spans.push(Span::styled("  ", Style::default()));
        spans.push(Span::styled(
            format!("{busy_icon} {}", op.label()),
            Style::default()
                .fg(t.busy)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let line = Line::from(spans);
    let widget = Paragraph::new(line).style(Style::default().bg(t.bg));
    frame.render_widget(widget, area);
}
