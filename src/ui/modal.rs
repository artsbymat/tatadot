use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, ListItem, ListState, Paragraph, Wrap};

use crate::app::{App, CommitField, ModalState, TextInput};
use crate::keybinds::Keybinds;
use crate::theme::ModalTheme;
use crate::ui::{border_type, centered_rect, is_basic_tty, styled_list};

pub fn render(frame: &mut Frame, app: &App, modal: &ModalState, area: Rect) {
    let t = &app.theme.modal;
    let kb = &app.keybinds;
    match modal {
        ModalState::Help => render_help(frame, t, kb, area),
        ModalState::HookOutput { back, column } => {
            render_hook_output(frame, app, *back, *column, area);
        }
        ModalState::Error { title, message } => render_error(frame, title, message, t, kb, area),
        ModalState::Commit {
            summary,
            description,
            field,
        } => render_commit(frame, summary, description, *field, t, kb, area),
        ModalState::Input {
            title,
            prompt,
            hint,
            value,
            ..
        } => render_input(frame, title, prompt, hint.as_deref(), value, t, kb, area),
        ModalState::Confirm {
            title,
            question,
            command_preview,
            note,
            is_warning,
            ..
        } => render_confirm(
            frame,
            title,
            question,
            command_preview,
            note,
            *is_warning,
            t,
            kb,
            area,
        ),
        ModalState::StashManager { selected } => render_stash_manager(frame, app, *selected, area),
    }
}

fn render_hook_output(frame: &mut Frame, app: &App, back: usize, column: u16, area: Rect) {
    let t = &app.theme.modal;
    let kb = &app.keybinds;
    let rect = centered_rect(85, area.height.saturating_sub(6), area);
    let title = match app.switch_stage {
        Some(stage) => format!("Hook output · {stage}"),
        None => "Hook output".to_string(),
    };
    let footer = format!(
        " {}/{} Scroll · {}/{} Pan · {} Follow · {} Close ",
        kb.navigation.up.primary(),
        kb.navigation.down.primary(),
        kb.modal.hook_left.primary(),
        kb.modal.hook_right.primary(),
        kb.navigation.bottom.primary(),
        kb.modal.hook_close.primary(),
    );
    let block = popup_block(&title, t.border_info, t).title_bottom(
        Line::from(footer)
            .right_aligned()
            .style(Style::default().fg(t.hint)),
    );
    let inner = block.inner(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);

    let end = app.hook_output.len().saturating_sub(back);
    let start = end.saturating_sub(usize::from(inner.height));
    let lines = if app.hook_output.is_empty() {
        vec![Line::styled(
            "No hook output yet.",
            Style::default().fg(t.prompt),
        )]
    } else {
        (start..end)
            .map(|index| Line::raw(app.hook_output[index].as_str()))
            .collect()
    };
    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(t.bg).fg(t.fg))
            .scroll((0, column)),
        inner,
    );
}

fn popup_block<'a>(title: &str, border_color: Color, t: &ModalTheme) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(t.bg).fg(t.fg))
        .title(
            Line::from(format!(" {title} "))
                .style(Style::default().fg(border_color).add_modifier(Modifier::BOLD)),
        )
}

fn display_width(s: &str) -> usize {
    Span::raw(s).width()
}

fn char_display_width(ch: char) -> usize {
    let mut buf = [0u8; 4];
    display_width(ch.encode_utf8(&mut buf))
}

/// Wrap text into visual rows of at most `width` display columns, returning
/// `(rows, cursor_row, cursor_col)` with `cursor_col < width`.
fn wrap_text_with_cursor(text: &str, cursor: usize, width: usize) -> (Vec<String>, usize, usize) {
    let width = width.max(1);
    let mut rows: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_cols = 0usize;
    let mut cursor_row = 0usize;
    let mut cursor_col = 0usize;
    let mut cursor_found = false;

    for (byte_idx, ch) in text.char_indices() {
        if ch == '\n' {
            if byte_idx == cursor {
                cursor_row = rows.len();
                cursor_col = current_cols.min(width - 1);
                cursor_found = true;
            }
            rows.push(std::mem::take(&mut current));
            current_cols = 0;
            continue;
        }

        let ch_w = char_display_width(ch);
        if current_cols >= width || (current_cols > 0 && current_cols + ch_w > width) {
            rows.push(std::mem::take(&mut current));
            current_cols = 0;
        }

        if byte_idx == cursor {
            cursor_row = rows.len();
            cursor_col = current_cols;
            cursor_found = true;
        }

        current.push(ch);
        current_cols += ch_w;
    }

    if !cursor_found {
        if current_cols >= width {
            rows.push(std::mem::take(&mut current));
            current_cols = 0;
        }
        cursor_row = rows.len();
        cursor_col = current_cols;
    }
    rows.push(current);

    (rows, cursor_row, cursor_col)
}

fn render_commit(
    frame: &mut Frame,
    summary: &TextInput,
    description: &TextInput,
    field: CommitField,
    t: &ModalTheme,
    kb: &Keybinds,
    area: Rect,
) {
    let width = (area.width.saturating_mul(2) / 3)
        .clamp(56, 84)
        .min(area.width.saturating_sub(2));
    let height = 12u16.min(area.height.saturating_sub(2));
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(4)])
        .split(rect);

    let sum_rect = chunks[0];
    let desc_rect = chunks[1];

    frame.render_widget(Clear, sum_rect);
    let sum_focused = field == CommitField::Summary;
    let sum_border = if sum_focused {
        t.border
    } else {
        t.border_unfocused
    };
    let sum_len = summary.as_str().chars().count();
    let count_color = if sum_len > 72 {
        t.summary_over
    } else if sum_len > 50 {
        t.summary_warn
    } else if sum_focused {
        t.border
    } else {
        t.border_unfocused
    };
    let sum_block = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(sum_border))
        .style(Style::default().bg(t.bg).fg(t.fg))
        .title(
            Line::from(" Commit summary ")
                .style(Style::default().fg(sum_border).add_modifier(Modifier::BOLD)),
        )
        .title(
            Line::from(format!(" {sum_len} "))
                .alignment(Alignment::Right)
                .style(Style::default().fg(count_color)),
        );
    let sum_inner = sum_block.inner(sum_rect);
    let sum_cursor_col = display_width(&summary.as_str()[..summary.cursor()]);
    let sum_inner_w = sum_inner.width as usize;
    let sum_scroll_x = if sum_focused && sum_inner_w > 0 {
        sum_cursor_col.saturating_sub(sum_inner_w.saturating_sub(1))
    } else {
        0
    };
    let sum_box = Paragraph::new(summary.as_str())
        .scroll((0, sum_scroll_x as u16))
        .style(Style::default().fg(t.fg).bg(t.bg))
        .block(sum_block);
    frame.render_widget(sum_box, sum_rect);

    frame.render_widget(Clear, desc_rect);
    let desc_focused = field == CommitField::Description;
    let desc_border = if desc_focused {
        t.border
    } else {
        t.border_unfocused
    };
    let desc_block = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(desc_border))
        .style(Style::default().bg(t.bg).fg(t.fg))
        .title(
            Line::from(" Commit description ")
                .style(Style::default().fg(desc_border).add_modifier(Modifier::BOLD)),
        )
        .title(
            Line::from(format!(" <{}> toggle focus ", kb.modal.commit_toggle_field.primary()))
                .alignment(Alignment::Right)
                .style(Style::default().fg(t.prompt)),
        )
        .title_bottom(
            Line::from(format!(
                " <{}/{}> commit │ <{}> close ",
                kb.modal.commit_submit_summary.primary(),
                kb.modal.commit_submit.primary(),
                kb.modal.commit_close.primary(),
            ))
            .alignment(Alignment::Right)
            .style(Style::default().fg(t.hint)),
        );
    let desc_inner = desc_block.inner(desc_rect);
    let desc_inner_w = desc_inner.width as usize;
    let desc_inner_h = desc_inner.height as usize;
    let (desc_rows, desc_cursor_row, desc_cursor_col) =
        wrap_text_with_cursor(description.as_str(), description.cursor(), desc_inner_w);
    let desc_scroll_y = if desc_focused && desc_inner_h > 0 {
        desc_cursor_row.saturating_sub(desc_inner_h.saturating_sub(1))
    } else {
        0
    };
    let desc_lines: Vec<Line> = desc_rows.into_iter().map(Line::from).collect();
    let desc_box = Paragraph::new(desc_lines)
        .scroll((desc_scroll_y as u16, 0))
        .style(Style::default().fg(t.fg).bg(t.bg))
        .block(desc_block);
    frame.render_widget(desc_box, desc_rect);

    if sum_focused && sum_inner.width > 0 && sum_inner.height > 0 {
        let cx = sum_inner.x + (sum_cursor_col - sum_scroll_x) as u16;
        frame.set_cursor_position(Position::new(cx, sum_inner.y));
    } else if desc_focused && desc_inner.width > 0 && desc_inner.height > 0 {
        let cx = desc_inner.x + desc_cursor_col as u16;
        let cy = desc_inner.y + (desc_cursor_row - desc_scroll_y) as u16;
        frame.set_cursor_position(Position::new(cx, cy));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_input(
    frame: &mut Frame,
    title: &str,
    prompt: &str,
    hint: Option<&str>,
    value: &TextInput,
    t: &ModalTheme,
    kb: &Keybinds,
    area: Rect,
) {
    let width = (area.width.saturating_mul(2) / 3)
        .clamp(56, 78)
        .min(area.width.saturating_sub(2));
    let height = if hint.is_some() { 7 } else { 5 }.min(area.height.saturating_sub(2));
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    frame.render_widget(Clear, rect);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(t.border))
        .style(Style::default().bg(t.bg).fg(t.fg))
        .title(
            Line::from(format!(" {title} "))
                .style(Style::default().fg(t.border).add_modifier(Modifier::BOLD)),
        )
        .title_bottom(
            Line::from(format!(
                " <{}> confirm │ <{}> cancel ",
                kb.modal.input_confirm.primary(),
                kb.modal.input_cancel.primary(),
            ))
            .alignment(Alignment::Right)
            .style(Style::default().fg(t.hint)),
        );
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if hint.is_some() {
            vec![
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(1),
            ]
        } else {
            vec![Constraint::Length(1), Constraint::Min(1)]
        })
        .split(inner);

    frame.render_widget(
        Paragraph::new(prompt).style(Style::default().fg(t.prompt)),
        chunks[0],
    );

    let input_area = chunks[1];
    let prefix = if is_basic_tty() { "> " } else { "› " };
    let prefix_w = display_width(prefix);
    let text_area = Rect::new(
        input_area.x.saturating_add(prefix_w as u16),
        input_area.y,
        input_area.width.saturating_sub(prefix_w as u16),
        1,
    );
    frame.render_widget(
        Paragraph::new(Span::styled(
            prefix,
            Style::default()
                .fg(t.input_prefix)
                .add_modifier(Modifier::BOLD),
        )),
        Rect::new(input_area.x, input_area.y, (prefix_w as u16).min(input_area.width), 1),
    );

    let cursor_col = display_width(&value.as_str()[..value.cursor()]);
    let inner_w = text_area.width as usize;
    let scroll_x = if inner_w > 0 {
        cursor_col.saturating_sub(inner_w.saturating_sub(1))
    } else {
        0
    };
    frame.render_widget(
        Paragraph::new(value.as_str())
            .scroll((0, scroll_x as u16))
            .style(Style::default().fg(t.fg).bg(t.bg)),
        text_area,
    );

    if let Some(h) = hint
        && chunks.len() > 2
    {
        frame.render_widget(
            Paragraph::new(h)
                .wrap(Wrap { trim: true })
                .style(Style::default().fg(t.input_hint)),
            chunks[2],
        );
    }

    if text_area.width > 0 && text_area.height > 0 {
        let cx = text_area.x + (cursor_col - scroll_x) as u16;
        frame.set_cursor_position(Position::new(cx, text_area.y));
    }
}

fn wrapped_line_count(text: &str, width: usize) -> u16 {
    let width = width.max(1);
    text.split('\n')
        .map(|line| display_width(line).max(1).div_ceil(width))
        .sum::<usize>() as u16
}

#[allow(clippy::too_many_arguments)]
fn render_confirm(
    frame: &mut Frame,
    title: &str,
    question: &str,
    command_preview: &str,
    note: &str,
    is_warning: bool,
    t: &ModalTheme,
    kb: &Keybinds,
    area: Rect,
) {
    let width = (area.width.saturating_mul(2) / 3)
        .clamp(52, 74)
        .min(area.width.saturating_sub(2));
    let inner_w = width.saturating_sub(2) as usize;
    let cmd_line = format!("$ {command_preview}");
    let q_h = wrapped_line_count(question, inner_w);
    let c_h = wrapped_line_count(&cmd_line, inner_w);
    let n_h = wrapped_line_count(note, inner_w);
    let max_h = area.height.saturating_sub(2).max(5);
    let height = (2 + q_h + c_h + n_h).clamp(5, max_h);

    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    frame.render_widget(Clear, rect);

    let border_color = if is_warning {
        t.border_warning
    } else {
        t.border
    };
    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(t.bg).fg(t.fg))
        .title(
            Line::from(format!(" {title} "))
                .style(Style::default().fg(border_color).add_modifier(Modifier::BOLD)),
        )
        .title_bottom(
            Line::from(vec![
                Span::styled(
                    format!(" [{}] Confirm ", kb.modal.confirm_yes.joined(2)),
                    Style::default()
                        .fg(t.confirm_ok)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("│", Style::default().fg(t.prompt)),
                Span::styled(
                    format!(" [{}] Cancel ", kb.modal.confirm_no.joined(2)),
                    Style::default().fg(t.confirm_cancel),
                ),
            ])
            .alignment(Alignment::Right),
        );
    let inner = outer.inner(rect);
    frame.render_widget(outer, rect);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(q_h),
            Constraint::Length(c_h),
            Constraint::Min(1),
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(question)
            .wrap(Wrap { trim: true })
            .style(
                Style::default()
                    .fg(t.fg)
                    .add_modifier(Modifier::BOLD),
            ),
        chunks[0],
    );

    frame.render_widget(
        Paragraph::new(cmd_line)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(t.command_preview)),
        chunks[1],
    );

    let note_color = if is_warning {
        t.border_warning
    } else {
        t.confirm_ok
    };
    frame.render_widget(
        Paragraph::new(note)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(note_color)),
        chunks[2],
    );
}

fn render_error(
    frame: &mut Frame,
    title: &str,
    message: &str,
    t: &ModalTheme,
    kb: &Keybinds,
    area: Rect,
) {
    let clean = crate::git::sanitize_terminal_text(message);
    let width = (area.width.saturating_mul(3) / 4)
        .clamp(58, 86)
        .min(area.width.saturating_sub(2));
    let inner_w = width.saturating_sub(2) as usize;
    let msg_h = wrapped_line_count(&clean, inner_w);
    let max_h = area.height.saturating_sub(4).clamp(6, 20);
    let height = (2 + msg_h).clamp(6, max_h);

    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    frame.render_widget(Clear, rect);

    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(Style::default().fg(t.border_error))
        .style(Style::default().bg(t.bg).fg(t.fg))
        .title(
            Line::from(format!(" {title} "))
                .style(Style::default().fg(t.border_error).add_modifier(Modifier::BOLD)),
        )
        .title_bottom(
            Line::from(format!(" <{}> close ", kb.modal.close.joined(2)))
                .alignment(Alignment::Right)
                .style(Style::default().fg(t.hint)),
        );
    let inner = outer.inner(rect);
    frame.render_widget(outer, rect);

    frame.render_widget(
        Paragraph::new(clean)
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(t.fg)),
        inner,
    );
}

fn render_stash_manager(frame: &mut Frame, app: &App, selected: usize, area: Rect) {
    let t = &app.theme.modal;
    let kb = &app.keybinds;
    let rect = centered_rect(64, 15, area);
    frame.render_widget(Clear, rect);

    let title = format!("Stash Manager ({})", kb.working_dir.stash_manager.primary());
    let outer = popup_block(&title, t.border_accent, t);
    let inner = outer.inner(rect);
    frame.render_widget(outer, rect);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(inner);

    if app.stashes.is_empty() {
        frame.render_widget(
            Paragraph::new(format!(
                " No stashes stored. Press '{}' in [2] Working Directory to stash changes.",
                kb.working_dir.stash_push.primary()
            ))
            .style(Style::default().fg(t.prompt)),
            chunks[0],
        );
    } else {
        let items: Vec<ListItem> = app
            .stashes
            .iter()
            .map(|st| {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!(" {:<11} ", st.reference),
                        Style::default()
                            .fg(t.border_accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(&st.message, Style::default().fg(t.fg)),
                ]))
            })
            .collect();
        let list = styled_list(items, true, &app.theme);
        let mut state = ListState::default();
        state.select(Some(selected.min(app.stashes.len().saturating_sub(1))));
        frame.render_stateful_widget(list, chunks[0], &mut state);
    }

    frame.render_widget(
        Paragraph::new(format!(
            " {} Apply │ {} Pop │ {} Drop │ {} Close",
            kb.modal.stash_apply.primary(),
            kb.modal.stash_pop.primary(),
            kb.modal.stash_drop.primary(),
            kb.modal.stash_close.primary(),
        ))
        .style(Style::default().fg(t.hint)),
        chunks[1],
    );
}

fn help_row(keys: String, desc: &str) -> Line<'static> {
    Line::from(format!("  {keys:<11}{desc}"))
}

fn render_help(frame: &mut Frame, t: &ModalTheme, kb: &Keybinds, area: Rect) {
    let rect = centered_rect(76, 22, area);
    frame.render_widget(Clear, rect);

    let title = format!("Keybindings Reference ({})", kb.global.help.primary());
    let outer = popup_block(&title, t.border_accent, t);
    let inner = outer.inner(rect);
    frame.render_widget(outer, rect);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(inner);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[0]);

    let left = Paragraph::new(vec![
        Line::from(Span::styled(
            " Global & Navigation",
            Style::default()
                .fg(t.help_global)
                .add_modifier(Modifier::BOLD),
        )),
        help_row(
            format!("{}-{}", kb.global.panel_1.primary(), kb.global.panel_5.primary()),
            "Jump to panel [1]-[5]",
        ),
        help_row(
            format!("{}/{}", kb.global.next_panel.primary(), kb.global.prev_panel.primary()),
            "Next / Previous panel",
        ),
        help_row(
            format!("{} / {}", kb.global.column_left.primary(), kb.global.column_right.primary()),
            "Move left / right column",
        ),
        help_row(
            format!(
                "{}/{}, {}/{}",
                kb.navigation.down.primary(),
                kb.navigation.up.primary(),
                kb.navigation.top.primary(),
                kb.navigation.bottom.primary()
            ),
            "Cursor down/up, top/bottom",
        ),
        help_row(
            format!(
                "{} / {} / {}",
                kb.global.pull.primary(),
                kb.global.push.primary(),
                kb.global.fetch.primary()
            ),
            "Pull / Push / Fetch",
        ),
        help_row(kb.global.refresh.joined(2), "Refresh git & fs state"),
        help_row(kb.global.hook_output.primary(), "Hook output"),
        help_row(
            format!("{} / {}", kb.global.help.primary(), kb.global.quit.primary()),
            "Help / Quit",
        ),
        Line::from(""),
        Line::from(Span::styled(
            " [1] File Manager",
            Style::default()
                .fg(t.help_file_manager)
                .add_modifier(Modifier::BOLD),
        )),
        help_row(
            format!("{}/{}", kb.file_manager.open.primary(), kb.file_manager.enter_dir.primary()),
            "Enter folder / preview",
        ),
        help_row(kb.file_manager.parent.joined(2), "Parent (locked to root)"),
        help_row(kb.file_manager.track.joined(2), "Track file/dir (git add)"),
        help_row(kb.file_manager.untrack.primary(), "Untrack (git rm --cached)"),
        help_row(
            format!(
                "{} {} {}",
                kb.file_manager.search.primary(),
                kb.file_manager.toggle_hidden.primary(),
                kb.file_manager.root.primary()
            ),
            "Search / Hidden / Root",
        ),
        help_row(kb.file_manager.recursive_search.primary(), "Recursive file search"),
        help_row(kb.file_manager.edit.primary(), "Edit file in $EDITOR"),
    ]);

    let right = Paragraph::new(vec![
        Line::from(Span::styled(
            " [2] Working Directory",
            Style::default()
                .fg(t.help_working_dir)
                .add_modifier(Modifier::BOLD),
        )),
        help_row(kb.working_dir.toggle_stage.primary(), "Toggle stage / unstage"),
        help_row(kb.working_dir.toggle_stage_all.primary(), "Stage / unstage all"),
        help_row(
            format!("{} / {}", kb.working_dir.commit.primary(), kb.working_dir.commit_editor.primary()),
            "Commit popup / $EDITOR",
        ),
        help_row(kb.working_dir.amend.primary(), "Amend last commit"),
        help_row(kb.working_dir.discard.primary(), "Discard file changes"),
        help_row(
            format!("{} / {}", kb.working_dir.stash_push.primary(), kb.working_dir.stash_manager.primary()),
            "Stash push / Stash Manager",
        ),
        help_row(kb.working_dir.edit.primary(), "Edit file in $EDITOR"),
        Line::from(""),
        Line::from(Span::styled(
            " [3] Branches & [4] Commits & [5] Diff",
            Style::default()
                .fg(t.help_git)
                .add_modifier(Modifier::BOLD),
        )),
        help_row(kb.branches.checkout.primary(), "Checkout branch / commit"),
        help_row(
            format!("{} / {}", kb.branches.new.primary(), kb.branches.rename.primary()),
            "New / Rename branch",
        ),
        help_row(
            format!("{} / {}", kb.branches.delete.primary(), kb.branches.force_delete.primary()),
            "Delete / Force delete branch",
        ),
        help_row(
            format!("{} / {}", kb.branches.merge.primary(), kb.branches.rebase.primary()),
            "Merge / Rebase branch",
        ),
        help_row(
            format!(
                "{} / {}",
                kb.commits.cherry_pick_copy.primary(),
                kb.commits.cherry_pick_paste.primary()
            ),
            "Cherry-pick copy / paste",
        ),
        help_row(kb.commits.rebase_interactive.primary(), "Interactive rebase ($EDITOR)"),
        help_row(
            format!(
                "{} / {} / {}",
                kb.commits.copy_hash.primary(),
                kb.commits.revert.primary(),
                kb.commits.drop.primary()
            ),
            "Copy / Revert / Drop commit",
        ),
        help_row(
            format!(
                "{}/{}",
                kb.diff.half_page_down.primary(),
                kb.diff.half_page_up.primary()
            ),
            "Page scroll in [5] Diff",
        ),
    ]);

    frame.render_widget(left, cols[0]);
    frame.render_widget(right, cols[1]);

    frame.render_widget(
        Paragraph::new(format!(" Press {} to close", kb.modal.close.joined(3)))
            .style(Style::default().fg(t.hint)),
        chunks[1],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn wrap_text_tracks_cursor_across_spaces_newlines_and_wraps() {
        // Trailing space keeps cursor directly after the space
        let (rows, r, c) = wrap_text_with_cursor("hello ", 6, 10);
        assert_eq!(rows, vec!["hello "]);
        assert_eq!((r, c), (0, 6));

        // Newline places cursor at start of next visual row
        let (rows, r, c) = wrap_text_with_cursor("hello\n", 6, 10);
        assert_eq!(rows, vec!["hello", ""]);
        assert_eq!((r, c), (1, 0));

        // Exact-width line wraps cursor cleanly onto next row without overflowing
        let (rows, r, c) = wrap_text_with_cursor("abcde", 5, 5);
        assert_eq!(rows, vec!["abcde", ""]);
        assert_eq!((r, c), (1, 0));

        // Exact-width line followed by '\n' does not create a duplicate blank row
        let (rows, r, c) = wrap_text_with_cursor("abcde\nxy", 8, 5);
        assert_eq!(rows, vec!["abcde", "xy"]);
        assert_eq!((r, c), (1, 2));

        // Wrapped line above pushes cursor visual row down accurately
        let (rows, r, c) = wrap_text_with_cursor("abcdef\nghi", 7, 5);
        assert_eq!(rows, vec!["abcde", "f", "ghi"]);
        assert_eq!((r, c), (2, 0));

        // Double-width emoji advances cursor by 2 display columns and wraps cleanly
        let (rows, r, c) = wrap_text_with_cursor("a🚀b", "a🚀".len(), 5);
        assert_eq!(rows, vec!["a🚀b"]);
        assert_eq!((r, c), (0, 3));
        let (rows, r, c) = wrap_text_with_cursor("abc🚀", "abc🚀".len(), 4);
        assert_eq!(rows, vec!["abc", "🚀"]);
        assert_eq!((r, c), (1, 2));
    }

    #[test]
    fn commit_modal_places_terminal_cursor_accurately_in_description() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();

        let summary = TextInput::from("feat: test");
        let description = TextInput::from("line 1 \nline 2");
        let theme = crate::theme::Theme::default();
        let kb = Keybinds::default();
        terminal
            .draw(|f| {
                render_commit(
                    f,
                    &summary,
                    &description,
                    CommitField::Description,
                    &theme.modal,
                    &kb,
                    f.area(),
                )
            })
            .unwrap();

        let pos = terminal.get_cursor_position().unwrap();
        // Width = 66 centered in 100 -> x = 17, desc_inner.x = 18; "line 2" has 6 chars -> cx = 24
        // Height = 12 centered in 30 -> y = 9, desc_rect.y = 12, desc_inner.y = 13, row 1 -> cy = 14
        assert_eq!(pos, Position::new(24, 14));
    }

    #[test]
    fn input_modal_places_terminal_cursor_with_display_width() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();

        let value = TextInput::from("dev-🚀");
        let theme = crate::theme::Theme::default();
        let kb = Keybinds::default();
        terminal
            .draw(|f| {
                render_input(
                    f,
                    "New Branch (n)",
                    "Branch name:",
                    None,
                    &value,
                    &theme.modal,
                    &kb,
                    f.area(),
                )
            })
            .unwrap();

        let pos = terminal.get_cursor_position().unwrap();
        // Width = 66 centered in 100 -> x = 17, inner.x = 18, prefix "› " = 2 -> text_x = 20
        // "dev-🚀" display width = 4 + 2 = 6 -> cx = 26
        // Height = 5 centered in 30 -> y = 12, inner.y = 13, input line row 1 -> cy = 14
        assert_eq!(pos, Position::new(26, 14));
    }
}
