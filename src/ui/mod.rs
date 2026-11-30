pub mod branches;
pub mod commits;
pub mod diff;
pub mod file_manager;
pub mod footer;
pub mod header;
pub mod modal;
pub mod working_dir;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};

use crate::app::{App, Panel};

// Use terminal-native ANSI colors & Reset so the user's colorscheme and transparency apply.
pub const BG_MAIN: Color = Color::Reset;
pub const BG_BAR: Color = Color::Reset;
pub const BG_FOOTER: Color = Color::Reset;
pub const BG_SEL_ACTIVE: Color = Color::DarkGray;
pub const BG_SEL_INACTIVE: Color = Color::Reset;

pub const FG_TEXT: Color = Color::Reset;
pub const FG_SUBTEXT: Color = Color::Reset;
pub const FG_MUTED: Color = Color::DarkGray;
pub const FG_DIM: Color = Color::DarkGray;

pub const ACCENT_GREEN: Color = Color::Green;
pub const ACCENT_AMBER: Color = Color::Yellow;
pub const ACCENT_CYAN: Color = Color::Cyan;
pub const ACCENT_BLUE: Color = Color::Blue;
pub const ACCENT_RED: Color = Color::Red;
pub const ACCENT_MAUVE: Color = Color::Magenta;

pub fn panel_block<'a>(title: String, counter: Option<String>, active: bool) -> Block<'a> {
    let border_color = if active { ACCENT_GREEN } else { FG_MUTED };
    let title_color = if active { ACCENT_GREEN } else { ACCENT_AMBER };

    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(BG_MAIN).fg(FG_TEXT))
        .title(
            Line::from(format!(" {title} "))
                .style(Style::default().fg(title_color).add_modifier(Modifier::BOLD)),
        );

    if let Some(cnt) = counter {
        let cnt_style = if active {
            Style::default()
                .fg(ACCENT_GREEN)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG_MUTED)
        };
        block = block.title_bottom(Line::from(format!(" {cnt} ")).alignment(Alignment::Right).style(cnt_style));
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

pub fn list_highlight_style(active: bool) -> Style {
    let bg = if active {
        BG_SEL_ACTIVE
    } else {
        BG_SEL_INACTIVE
    };
    Style::default().bg(bg).add_modifier(Modifier::BOLD)
}

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(BG_MAIN)), area);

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
        .style(Style::default().fg(ACCENT_AMBER).bg(BG_MAIN))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT_RED))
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
