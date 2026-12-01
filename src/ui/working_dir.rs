use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, Paragraph};

use crate::app::App;
use crate::ui::{
    ACCENT_AMBER, ACCENT_GREEN, ACCENT_RED, BG_MAIN, FG_MUTED, FG_TEXT, is_basic_tty, list_counter,
    panel_block, styled_list,
};

pub fn render(frame: &mut Frame, app: &mut App, area: Rect, active: bool) {
    let selected = app.working_selected;
    let counter = list_counter(selected, app.working_files.len());

    let block = panel_block(
        "[2]-Working Directory (tracked only)".to_string(),
        Some(counter),
        active,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 2 {
        app.layout.working_dir_list = Rect::default();
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0)])
        .split(inner);

    app.layout.working_dir_list = chunks[1];

    let staged_cnt = app.working_files.iter().filter(|f| f.is_staged()).count();
    let unstaged_cnt = app.working_files.iter().filter(|f| f.has_unstaged()).count();

    let sub = Line::from(vec![
        Span::styled(
            " status.showUntrackedFiles = no",
            Style::default().fg(FG_MUTED),
        ),
        Span::styled(
            format!("   ·   {staged_cnt} staged · {unstaged_cnt} unstaged"),
            Style::default().fg(FG_MUTED),
        ),
    ]);
    frame.render_widget(Paragraph::new(sub).style(Style::default().bg(BG_MAIN)), chunks[0]);

    if app.working_files.is_empty() {
        let ok_icon = if is_basic_tty() { "*" } else { "✓" };
        let clean = Paragraph::new(vec![
            Line::from(Span::styled(
                format!(" {ok_icon} Working tree clean (no modified tracked files)"),
                Style::default().fg(ACCENT_GREEN),
            )),
            Line::from(Span::styled(
                " Tip: Switch to [1] File Manager and press <space> to track new dotfiles.",
                Style::default().fg(FG_MUTED),
            )),
        ]);
        frame.render_widget(clean, chunks[1]);
        return;
    }

    let items: Vec<ListItem> = app
        .working_files
        .iter()
        .map(|wf| {
            let idx_style = Style::default()
                .fg(ACCENT_GREEN)
                .add_modifier(Modifier::BOLD);
            let wt_style = Style::default()
                .fg(ACCENT_RED)
                .add_modifier(Modifier::BOLD);

            let path_color = if wf.worktree == 'D' || wf.index == 'D' {
                ACCENT_RED
            } else if wf.is_staged() && !wf.has_unstaged() {
                ACCENT_GREEN
            } else {
                FG_TEXT
            };

            let mut spans = vec![
                Span::raw(" "),
                Span::styled(wf.index.to_string(), idx_style),
                Span::styled(wf.worktree.to_string(), wt_style),
                Span::raw("  "),
                Span::styled(&wf.path, Style::default().fg(path_color)),
            ];

            if wf.additions > 0 || wf.deletions > 0 {
                spans.push(Span::raw("  "));
                if wf.additions > 0 {
                    spans.push(Span::styled(
                        format!("+{}", wf.additions),
                        Style::default().fg(ACCENT_GREEN),
                    ));
                }
                if wf.deletions > 0 {
                    spans.push(Span::styled(
                        format!(" -{}", wf.deletions),
                        Style::default().fg(ACCENT_RED),
                    ));
                }
            } else if wf.index == 'A' {
                spans.push(Span::styled("  (new)", Style::default().fg(ACCENT_AMBER)));
            }

            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = styled_list(items, active);
    app.wd_list_state.select(Some(selected));
    frame.render_stateful_widget(list, chunks[1], &mut app.wd_list_state);
}
