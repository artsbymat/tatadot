use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, Paragraph};

use crate::app::App;
use crate::ui::{
    ACCENT_AMBER, ACCENT_BLUE, ACCENT_CYAN, ACCENT_GREEN, ACCENT_MAUVE, ACCENT_RED, FG_MUTED,
    FG_TEXT, is_basic_tty, list_counter, panel_block, styled_list,
};

fn lane_color(idx: usize) -> Color {
    match idx % 6 {
        0 => ACCENT_RED,
        1 => ACCENT_AMBER,
        2 => ACCENT_CYAN,
        3 => ACCENT_GREEN,
        4 => ACCENT_MAUVE,
        _ => ACCENT_BLUE,
    }
}

fn author_color(initials: &str) -> Color {
    let sum: usize = initials.bytes().map(usize::from).sum();
    match sum % 5 {
        0 => ACCENT_RED,
        1 => ACCENT_AMBER,
        2 => ACCENT_CYAN,
        3 => ACCENT_MAUVE,
        _ => ACCENT_GREEN,
    }
}

pub fn render(frame: &mut Frame, app: &mut App, area: Rect, active: bool) {
    let selected = app.commit_selected;
    let counter = list_counter(selected, app.commits.len());

    let block = panel_block("[4]-Commits".to_string(), Some(counter), active);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.layout.commits_list = inner;

    if app.commits.is_empty() {
        let empty = Paragraph::new(vec![
            Line::from(Span::styled(
                " No commits yet on this branch.",
                Style::default().fg(ACCENT_AMBER),
            )),
            Line::from(Span::styled(
                " Track files in [1] and press 'c' in [2] to create the initial commit.",
                Style::default().fg(FG_MUTED),
            )),
        ]);
        frame.render_widget(empty, inner);
        return;
    }

    let items: Vec<ListItem> = app
        .commits
        .iter()
        .map(|c| {
            let hash_color = if c.is_pushed {
                ACCENT_AMBER
            } else {
                ACCENT_RED
            };
            let mut spans = vec![
                Span::raw(" "),
                Span::styled(
                    format!("{:<7}", c.short_hash),
                    Style::default().fg(hash_color),
                ),
                Span::raw(" "),
                Span::styled(
                    format!("{:<2}", c.author_initials),
                    Style::default()
                        .fg(author_color(&c.author_initials))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" "),
            ];

            let basic_tty = is_basic_tty();
            for seg in &c.graph {
                if seg.text == " " {
                    spans.push(Span::raw(" "));
                } else {
                    let glyph = if basic_tty && seg.text == "○" {
                        "*"
                    } else {
                        seg.text
                    };
                    spans.push(Span::styled(
                        glyph,
                        Style::default().fg(lane_color(seg.color_idx)),
                    ));
                }
            }

            spans.push(Span::raw(" "));
            spans.push(Span::styled(&c.subject, Style::default().fg(FG_TEXT)));

            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = styled_list(items, active);
    app.cm_list_state.select(Some(selected));
    frame.render_stateful_widget(list, inner, &mut app.cm_list_state);
}
