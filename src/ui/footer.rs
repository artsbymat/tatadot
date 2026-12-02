use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Panel};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme.footer;
    let kb = &app.keybinds;
    if let (Some(stage), Some(elapsed)) = (app.switch_stage, app.switch_elapsed()) {
        let status = Paragraph::new(switch_status(
            stage,
            elapsed,
            &kb.global.hook_output.primary(),
        ))
        .style(
            Style::default()
                .bg(t.bg)
                .fg(t.switch_status)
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
            t.toast_error
        } else {
            t.toast_ok
        };
        Line::from(Span::styled(
            format!(" {}", toast.message),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ))
    } else {
        let hint = match app.active_panel {
            Panel::FileManager if app.file_manager.search_active => format!(
                " Type to filter │ {}: lock │ {}: clear search",
                kb.file_manager.search_confirm.primary(),
                kb.file_manager.search_cancel.primary(),
            ),
            Panel::FileManager => format!(
                " {}: filter │ {}: find │ {}: open │ {}: track │ {}: untrack │ {}: help",
                kb.file_manager.search.primary(),
                kb.file_manager.recursive_search.primary(),
                kb.file_manager.open.primary(),
                kb.file_manager.track.primary(),
                kb.file_manager.untrack.primary(),
                kb.global.help.primary(),
            ),
            Panel::WorkingDir => format!(
                " {}: stage │ {}: all │ {}/{}: commit │ {}: discard │ {}/{}: stash │ {}: edit │ {}: push │ {}: pull │ {}: help",
                kb.working_dir.toggle_stage.primary(),
                kb.working_dir.toggle_stage_all.primary(),
                kb.working_dir.commit.primary(),
                kb.working_dir.commit_editor.primary(),
                kb.working_dir.discard.primary(),
                kb.working_dir.stash_push.primary(),
                kb.working_dir.stash_manager.primary(),
                kb.working_dir.edit.primary(),
                kb.global.push.primary(),
                kb.global.pull.primary(),
                kb.global.help.primary(),
            ),
            Panel::Branches => format!(
                " {}: checkout │ {}: new │ {}: rename │ {}/{}: delete │ {}: merge │ {}: rebase │ {}: push │ {}: pull │ {}: help",
                kb.branches.checkout.joined(2),
                kb.branches.new.primary(),
                kb.branches.rename.primary(),
                kb.branches.delete.primary(),
                kb.branches.force_delete.primary(),
                kb.branches.merge.primary(),
                kb.branches.rebase.primary(),
                kb.global.push.primary(),
                kb.global.pull.primary(),
                kb.global.help.primary(),
            ),
            Panel::Commits => format!(
                " {}: diff │ {}: checkout │ {}/{}: cherry-pick │ {}: rebase -i │ {}: revert │ {}: drop │ {}: copy │ {}: help",
                kb.commits.inspect_diff.primary(),
                kb.commits.checkout.primary(),
                kb.commits.cherry_pick_copy.primary(),
                kb.commits.cherry_pick_paste.primary(),
                kb.commits.rebase_interactive.primary(),
                kb.commits.revert.primary(),
                kb.commits.drop.primary(),
                kb.commits.copy_hash.primary(),
                kb.global.help.primary(),
            ),
            Panel::Diff => format!(
                " {}/{}: scroll │ {}/{}: page │ {}/{}: horiz │ {}/{}: top/bottom │ {}: back │ {}: help",
                kb.navigation.down.primary(),
                kb.navigation.up.primary(),
                kb.diff.half_page_down.primary(),
                kb.diff.half_page_up.primary(),
                kb.diff.scroll_left.primary(),
                kb.diff.scroll_right.primary(),
                kb.navigation.top.primary(),
                kb.navigation.bottom.primary(),
                kb.diff.back.primary(),
                kb.global.help.primary(),
            ),
        };
        Line::from(Span::styled(hint, Style::default().fg(t.hint)))
    };

    let hint = if app.hook_output.is_empty() {
        format!(
            "[{}-{}] Panel",
            kb.global.panel_1.primary(),
            kb.global.panel_5.primary()
        )
    } else {
        format!("{}: Hook output", kb.global.hook_output.primary())
    };
    let right = Line::from(Span::styled(
        format!("{hint} │ v{} ", env!("CARGO_PKG_VERSION")),
        Style::default().fg(t.meta),
    ));

    frame.render_widget(Paragraph::new(left).style(Style::default().bg(t.bg)), cols[0]);
    frame.render_widget(
        Paragraph::new(right)
            .alignment(ratatui::layout::Alignment::Right)
            .style(Style::default().bg(t.bg)),
        cols[1],
    );
}

fn switch_status(stage: &str, elapsed: Duration, output_key: &str) -> String {
    const FRAMES: [char; 4] = ['|', '/', '-', '\\'];
    let frame = (elapsed.as_millis() / 80) % FRAMES.len() as u128;
    format!(
        " {} {stage} {}s │ {output_key}: output",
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
            switch_status(stage, Duration::ZERO, "O"),
            " | Pre-hook 0s │ O: output"
        );
        assert_eq!(
            switch_status(stage, Duration::from_millis(80), "O"),
            " / Pre-hook 0s │ O: output"
        );
        assert_eq!(
            switch_status(stage, Duration::from_secs(60), "O"),
            " - Pre-hook 60s │ O: output"
        );
    }
}
