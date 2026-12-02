use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, Paragraph};

use crate::app::App;
use crate::app::file_manager::FileTrackStatus;
use crate::config::shorten_home;
use crate::ui::{is_basic_tty, list_counter, panel_block, styled_list};

pub fn render(frame: &mut Frame, app: &mut App, area: Rect, active: bool) {
    let dir_short = shorten_home(&app.file_manager.current_dir);
    let total = app.file_manager.entries.len();
    let selected = app.file_manager.selected;
    let counter = list_counter(selected, total);
    let t = &app.theme.file_manager;

    let block = panel_block(
        format!("[1]-File Manager ({dir_short})"),
        Some(counter),
        active,
        &app.theme,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 2 {
        app.layout.file_manager_list = Rect::default();
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0)])
        .split(inner);

    app.layout.file_manager_list = chunks[1];

    // Top sub-bar: search input or root/hidden indicator
    if app.file_manager.search_active || !app.file_manager.search_query.is_empty() {
        let query = app.file_manager.search_query.as_str();
        let bar = Line::from(vec![
            Span::styled(
                format!(" / {query}"),
                Style::default()
                    .fg(t.search_query)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ({total} matches · Esc clear)"),
                Style::default().fg(t.subbar_text),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(bar).style(Style::default().bg(t.search_bg)),
            chunks[0],
        );
        if app.file_manager.search_active && app.modal.is_none() && chunks[0].width > 3 {
            let prefix_w = 3usize; // " / "
            let cursor_w = Span::raw(&query[..app.file_manager.search_query.cursor()]).width();
            let max_offset = (chunks[0].width as usize).saturating_sub(1);
            let cx = chunks[0].x + (prefix_w + cursor_w).min(max_offset) as u16;
            frame.set_cursor_position(Position::new(cx, chunks[0].y));
        }
    } else {
        let hidden_str = if app.file_manager.show_hidden { "ON" } else { "OFF" };
        let root_str = if app.file_manager.is_at_root() {
            "root (locked)"
        } else {
            "sub-dir (Bksp/h up)"
        };
        let info = Line::from(vec![
            Span::styled(format!(" {root_str}"), Style::default().fg(t.subbar_text)),
            Span::styled(
                format!("  ·  hidden: {hidden_str}"),
                Style::default().fg(t.subbar_text),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(info).style(Style::default().bg(t.subbar_bg)),
            chunks[0],
        );
    }

    if app.file_manager.entries.is_empty() {
        let empty = Paragraph::new(" (empty directory)").style(Style::default().fg(t.subbar_text));
        frame.render_widget(empty, chunks[1]);
        return;
    }

    let items: Vec<ListItem> = app
        .file_manager
        .entries
        .iter()
        .map(|entry| {
            let badge_color = match entry.status {
                FileTrackStatus::TrackedClean => t.badge_tracked,
                FileTrackStatus::Modified => t.badge_modified,
                FileTrackStatus::Staged => t.badge_staged,
                FileTrackStatus::Untracked => t.badge_untracked,
                FileTrackStatus::Ignored => t.ignored,
                FileTrackStatus::NestedGit => t.badge_nested_git,
            };

            let name_style = if entry.status == FileTrackStatus::Ignored {
                Style::default().fg(t.ignored).add_modifier(Modifier::DIM)
            } else if entry.is_dir {
                Style::default()
                    .fg(t.dir)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(t.file)
            };

            let badge = if is_basic_tty() && entry.status == FileTrackStatus::TrackedClean {
                "[+]"
            } else {
                entry.status.badge()
            };
            let mut spans = vec![
                Span::styled(
                    format!(" {badge:<3} "),
                    Style::default()
                        .fg(badge_color)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(entry.name.as_str(), name_style),
            ];

            if let Some(target) = &entry.symlink_target {
                spans.push(Span::styled(
                    format!(" -> {target}"),
                    Style::default().fg(t.symlink),
                ));
            } else if entry.status == FileTrackStatus::NestedGit {
                spans.push(Span::styled(
                    " (nested repo)",
                    Style::default().fg(t.symlink),
                ));
            }

            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = styled_list(items, active, &app.theme);
    app.fm_list_state.select(Some(selected));
    frame.render_stateful_widget(list, chunks[1], &mut app.fm_list_state);
}
