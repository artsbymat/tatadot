use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph};

use crate::app::App;
use crate::ui::{
    ACCENT_AMBER, ACCENT_CYAN, ACCENT_GREEN, FG_MUTED, FG_TEXT, list_counter,
    list_highlight_style, panel_block,
};

pub fn render(frame: &mut Frame, app: &mut App, area: Rect, active: bool) {
    let selected = app.branch_selected;
    let counter = list_counter(selected, app.branches.len());

    let block = panel_block("[3]-Branches".to_string(), Some(counter), active);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.layout.branches_list = inner;

    if app.branches.is_empty() {
        let empty = Paragraph::new(" (no branches)").style(Style::default().fg(FG_MUTED));
        frame.render_widget(empty, inner);
        return;
    }

    let show_hooks = app.branches.iter().any(|br| {
        app.branch_hooks
            .get(&br.name)
            .is_some_and(|hooks| !hooks.is_empty())
    });
    let items: Vec<ListItem> = app
        .branches
        .iter()
        .map(|br| {
            let prefix = if br.is_current { " * " } else { "   " };
            let name_style = if br.is_current {
                Style::default()
                    .fg(ACCENT_GREEN)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(FG_TEXT)
            };

            let mut spans = vec![Span::styled(prefix, name_style)];
            if show_hooks {
                let badge = if app
                    .branch_hooks
                    .get(&br.name)
                    .is_some_and(|hooks| !hooks.is_empty())
                {
                    "[hook] "
                } else {
                    "       "
                };
                spans.push(Span::styled(badge, Style::default().fg(ACCENT_CYAN)));
            }
            spans.push(Span::styled(format!("{:<22}", br.name), name_style));

            if let Some(up) = &br.upstream {
                spans.push(Span::styled(
                    format!(" {up} "),
                    Style::default().fg(FG_MUTED),
                ));
            }

            let sync = br.sync_indicator();
            if !sync.is_empty() {
                let sync_color = if br.is_unborn || br.behind > 0 {
                    ACCENT_AMBER
                } else if br.ahead > 0 {
                    ACCENT_CYAN
                } else {
                    ACCENT_GREEN
                };
                spans.push(Span::styled(
                    format!(" {sync}"),
                    Style::default().fg(sync_color).add_modifier(Modifier::BOLD),
                ));
            }

            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = List::new(items).highlight_style(list_highlight_style(active));
    app.br_list_state.select(Some(selected));
    frame.render_stateful_widget(list, inner, &mut app.br_list_state);
}
