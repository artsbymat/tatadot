pub mod branches;
pub mod commits;
pub mod diff;
pub mod file_manager;
pub mod footer;
pub mod header;
pub mod modal;
pub mod working_dir;

use std::sync::OnceLock;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Wrap};

use crate::app::{App, Panel};
use crate::theme::Theme;

fn is_basic_tty_term(term: Option<&str>) -> bool {
    matches!(
        term.map(str::trim),
        Some("linux" | "vt100" | "vt220" | "dumb" | "cons25" | "ansi")
    )
}

pub fn is_basic_tty() -> bool {
    static IS_TTY: OnceLock<bool> = OnceLock::new();
    *IS_TTY.get_or_init(|| is_basic_tty_term(std::env::var("TERM").ok().as_deref()))
}

pub fn border_type() -> BorderType {
    if is_basic_tty() {
        BorderType::Plain
    } else {
        BorderType::Rounded
    }
}

pub fn panel_block<'a>(
    title: String,
    counter: Option<String>,
    active: bool,
    theme: &Theme,
) -> Block<'a> {
    let border_color = if active {
        theme.border_active
    } else {
        theme.border_inactive
    };
    let title_color = if active {
        theme.title_active
    } else {
        theme.title_inactive
    };

    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .title(
            Line::from(format!(" {title} "))
                .style(Style::default().fg(title_color).add_modifier(Modifier::BOLD)),
        );

    if let Some(cnt) = counter {
        let cnt_style = if active {
            Style::default()
                .fg(theme.counter_active)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.counter_inactive)
        };
        block = block.title_bottom(
            Line::from(format!(" {cnt} "))
                .alignment(Alignment::Right)
                .style(cnt_style),
        );
    }

    block
}

pub fn list_counter(selected: usize, total: usize) -> String {
    if total == 0 {
        "0 of 0".to_string()
    } else {
        format!("{} of {total}", selected + 1)
    }
}

fn list_highlight_style_for(active: bool, basic_tty: bool, theme: &Theme) -> Style {
    if active && basic_tty {
        // Linux TTY (TERM=linux) ignores bright backgrounds (SGR 100 / DarkGray),
        // and REVERSED turns Blue/DarkGray spans into dark-on-dark. Explicit Black
        // on Gray (SGR 30 on 47) without BOLD/DIM stays high-contrast by default.
        Style::default()
            .fg(theme.selection_fg.unwrap_or(Color::Black))
            .bg(theme.selection_bg.unwrap_or(Color::Gray))
            .remove_modifier(Modifier::BOLD | Modifier::DIM)
    } else if active {
        let mut style = Style::default()
            .bg(theme.selection_bg.unwrap_or(Color::DarkGray))
            .add_modifier(Modifier::BOLD);
        if let Some(fg) = theme.selection_fg {
            style = style.fg(fg);
        }
        style
    } else {
        let mut style = Style::default()
            .bg(theme.selection_inactive_bg)
            .add_modifier(Modifier::BOLD);
        if let Some(fg) = theme.selection_inactive_fg {
            style = style.fg(fg);
        }
        style
    }
}

pub fn list_highlight_style(active: bool, theme: &Theme) -> Style {
    list_highlight_style_for(active, is_basic_tty(), theme)
}

pub fn styled_list<'a>(items: Vec<ListItem<'a>>, active: bool, theme: &Theme) -> List<'a> {
    List::new(items).highlight_style(list_highlight_style(active, theme))
}

pub fn display_sync_indicator(sync: &str) -> String {
    if is_basic_tty() {
        sync.replace('✓', "=")
    } else {
        sync.to_string()
    }
}

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(app.theme.bg)),
        area,
    );

    if area.width < 80 || area.height < 24 {
        let msg = Paragraph::new(vec![
            Line::from("Terminal is too small for tatadot."),
            Line::from(format!(
                "Current size: {}x{} (minimum: 80x24).",
                area.width, area.height
            )),
            Line::from("Enlarge terminal window or press 'q' to quit."),
        ])
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .style(Style::default().fg(app.theme.modal.border_warning).bg(app.theme.bg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(border_type())
                .border_style(Style::default().fg(app.theme.modal.border_error))
                .title(" tatadot "),
        );
        frame.render_widget(msg, area);
        return;
    }

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);

    header::render(frame, app, vertical[0]);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(vertical[1]);

    let row1 = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[0]);

    let row2 = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[1]);

    let row2_left = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
        .split(row2[0]);

    app.layout.file_manager_panel = row1[0];
    app.layout.working_dir_panel = row1[1];
    app.layout.branches_panel = row2_left[0];
    app.layout.commits_panel = row2_left[1];
    app.layout.diff_panel = row2[1];

    file_manager::render(frame, app, row1[0], app.active_panel == Panel::FileManager);
    working_dir::render(frame, app, row1[1], app.active_panel == Panel::WorkingDir);
    branches::render(frame, app, row2_left[0], app.active_panel == Panel::Branches);
    commits::render(frame, app, row2_left[1], app.active_panel == Panel::Commits);
    diff::render(frame, app, row2[1], app.active_panel == Panel::Diff);

    footer::render(frame, app, vertical[2]);

    if let Some(m) = &app.modal {
        modal::render(frame, app, m, area);
    }
}

pub fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(height.min(area.height.saturating_sub(2))),
            Constraint::Min(0),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100u16.saturating_sub(percent_x)) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100u16.saturating_sub(percent_x)) / 2),
        ])
        .split(vert[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::text::Span;
    use ratatui::widgets::ListState;

    #[test]
    fn tty_detection_and_highlight_adapt_for_linux_console() {
        assert!(is_basic_tty_term(Some("linux")));
        assert!(is_basic_tty_term(Some("vt220")));
        assert!(is_basic_tty_term(Some("dumb")));
        assert!(!is_basic_tty_term(Some("xterm-256color")));
        assert!(!is_basic_tty_term(Some("xterm-kitty")));
        assert!(!is_basic_tty_term(None));

        let theme = Theme::default();
        let tty_active = list_highlight_style_for(true, true, &theme);
        assert_eq!(tty_active.fg, Some(Color::Black));
        assert_eq!(tty_active.bg, Some(Color::Gray));
        assert!(tty_active.sub_modifier.contains(Modifier::BOLD));
        assert!(tty_active.sub_modifier.contains(Modifier::DIM));

        let gui_active = list_highlight_style_for(true, false, &theme);
        assert_eq!(gui_active.bg, Some(Color::DarkGray));
        assert!(!gui_active.add_modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn tty_highlight_overrides_directory_blue_and_bold_for_contrast() {
        let backend = TestBackend::new(30, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        let theme = Theme::default();
        let items = vec![ListItem::new(Line::from(vec![
            Span::styled(
                " [+] ",
                Style::default()
                    .fg(theme.file_manager.badge_tracked)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                ".config",
                Style::default()
                    .fg(theme.file_manager.dir)
                    .add_modifier(Modifier::BOLD),
            ),
        ]))];
        let list = List::new(items).highlight_style(list_highlight_style_for(true, true, &theme));
        let mut state = ListState::default();
        state.select(Some(0));

        terminal
            .draw(|f| f.render_stateful_widget(list, f.area(), &mut state))
            .unwrap();

        let buf = terminal.backend().buffer();
        // Check a cell inside ".config" (column 5 = '.')
        let cell = &buf[(5, 0)];
        assert_eq!(cell.symbol(), ".");
        assert_eq!(cell.fg, Color::Black);
        assert_eq!(cell.bg, Color::Gray);
        assert!(!cell.modifier.contains(Modifier::BOLD));
    }
}
