use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, Paragraph};

use crate::app::App;
use crate::ui::{is_basic_tty, list_counter, panel_block, styled_list};

fn lane_color(palette: &[Color], idx: usize) -> Color {
    palette[idx % palette.len()]
}

fn author_color(palette: &[Color], initials: &str) -> Color {
    let sum: usize = initials.bytes().map(usize::from).sum();
    palette[sum % palette.len()]
}

pub fn render(frame: &mut Frame, app: &mut App, area: Rect, active: bool) {
    let selected = app.commit_selected;
    let counter = list_counter(selected, app.commits.len());
    let t = &app.theme.commits;

    let title = if app.cherry_pick_commits.is_empty() {
        "[4]-Commits".to_string()
    } else {
        format!("[4]-Commits ({} cherry-pick)", app.cherry_pick_commits.len())
    };
    let block = panel_block(title, Some(counter), active, &app.theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.layout.commits_list = inner;

    if app.commits.is_empty() {
        let empty = Paragraph::new(vec![
            Line::from(Span::styled(
                " No commits yet on this branch.",
                Style::default().fg(t.empty_title),
            )),
            Line::from(Span::styled(
                " Track files in [1] and press 'c' in [2] to create the initial commit.",
                Style::default().fg(t.empty_hint),
            )),
        ]);
        frame.render_widget(empty, inner);
        return;
    }

    let items: Vec<ListItem> = app
        .commits
        .iter()
        .map(|c| {
            let is_picked = app
                .cherry_pick_commits
                .iter()
                .any(|item| item.hash == c.hash);
            let hash_style = if is_picked {
                Style::default()
                    .fg(t.cherry_pick)
                    .add_modifier(Modifier::BOLD)
            } else if c.is_pushed {
                Style::default().fg(t.hash_pushed)
            } else {
                Style::default().fg(t.hash_unpushed)
            };
            let mut spans = vec![
                Span::raw(" "),
                Span::styled(format!("{:<7}", c.short_hash), hash_style),
                Span::raw(" "),
                Span::styled(
                    format!("{:<2}", c.author_initials),
                    Style::default()
                        .fg(author_color(&t.authors, &c.author_initials))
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
                        Style::default().fg(lane_color(&t.graph, seg.color_idx)),
                    ));
                }
            }

            spans.push(Span::raw(" "));
            spans.push(Span::styled(&c.subject, Style::default().fg(t.subject)));

            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = styled_list(items, active, &app.theme);
    app.cm_list_state.select(Some(selected));
    frame.render_stateful_widget(list, inner, &mut app.cm_list_state);
}
