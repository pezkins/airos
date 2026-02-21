use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear, Widget};

use crate::app::{AgentWizard, WizardStep};

/// A centered modal overlay for the multi-step agent creation wizard.
pub struct AgentWizardModal<'a> {
    wizard: &'a mut AgentWizard,
}

impl<'a> AgentWizardModal<'a> {
    pub fn new(wizard: &'a mut AgentWizard) -> Self {
        Self { wizard }
    }
}

impl AgentWizardModal<'_> {
    pub fn render(self, area: Rect, buf: &mut Buffer) {
        // Modal size depends on the step.
        let (modal_width, modal_height) = match self.wizard.step {
            WizardStep::Name | WizardStep::Description => {
                let w = 50u16.min(area.width.saturating_sub(4));
                let h = 8u16.min(area.height.saturating_sub(2));
                (w, h)
            }
            WizardStep::Scope => {
                let w = 50u16.min(area.width.saturating_sub(4));
                let h = 10u16.min(area.height.saturating_sub(2));
                (w, h)
            }
            WizardStep::Directory => {
                let w = 60u16.min(area.width.saturating_sub(4));
                let h = (area.height * 60 / 100).max(12).min(area.height.saturating_sub(2));
                (w, h)
            }
        };

        // Center the modal.
        let [modal_area] = Layout::horizontal([Constraint::Length(modal_width)])
            .flex(Flex::Center)
            .areas(area);
        let [modal_area] = Layout::vertical([Constraint::Length(modal_height)])
            .flex(Flex::Center)
            .areas(modal_area);

        // Clear the area behind the modal.
        Clear.render(modal_area, buf);

        let step_num = match self.wizard.step {
            WizardStep::Name => 1,
            WizardStep::Scope => 2,
            WizardStep::Directory => 3,
            WizardStep::Description => 4,
        };

        let title = format!(" New Agent ({}/4) ", step_num);
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(Style::default().fg(Color::Yellow));

        let inner = block.inner(modal_area);
        block.render(modal_area, buf);

        if inner.height == 0 || inner.width == 0 {
            return;
        }

        // Render step indicator bar at top.
        render_step_indicator(buf, inner, self.wizard.step);

        // Content area starts below step indicator.
        let content_y = inner.y + 2;
        let content_area = Rect {
            x: inner.x,
            y: content_y,
            width: inner.width,
            height: inner.height.saturating_sub(2),
        };

        match self.wizard.step {
            WizardStep::Name => render_name_step(buf, content_area, &self.wizard.name),
            WizardStep::Scope => {
                render_scope_step(buf, content_area, self.wizard.scope_selected);
            }
            WizardStep::Directory => {
                render_directory_step(buf, content_area, &mut self.wizard.dir_picker);
            }
            WizardStep::Description => {
                render_description_step(buf, content_area, &self.wizard.description);
            }
        }
    }
}

fn render_step_indicator(buf: &mut Buffer, area: Rect, current: WizardStep) {
    let steps = [
        (WizardStep::Name, "Name"),
        (WizardStep::Scope, "Scope"),
        (WizardStep::Directory, "Dir"),
        (WizardStep::Description, "Desc"),
    ];

    let mut x = area.x + 1;
    let y = area.y;

    for (i, (step, label)) in steps.iter().enumerate() {
        let style = if *step == current {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else if (*step as u8) < (current as u8) {
            Style::default().fg(Color::Green)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        write_str(buf, x, y, label, style, area.x + area.width);
        x += label.len() as u16;

        if i < steps.len() - 1 {
            let arrow_style = Style::default().fg(Color::DarkGray);
            write_str(buf, x, y, " > ", arrow_style, area.x + area.width);
            x += 3;
        }
    }
}

fn render_name_step(buf: &mut Buffer, area: Rect, name: &str) {
    if area.height == 0 {
        return;
    }

    let label = "Name: ";
    let label_style = Style::default().fg(Color::Cyan);
    write_str(buf, area.x + 1, area.y, label, label_style, area.x + area.width);

    let input_x = area.x + 1 + label.len() as u16;
    let input_style = Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD);
    write_str(buf, input_x, area.y, name, input_style, area.x + area.width);

    // Block cursor.
    let cursor_x = input_x + name.len() as u16;
    if cursor_x < area.x + area.width {
        buf[(cursor_x, area.y)]
            .set_symbol(" ")
            .set_style(Style::default().fg(Color::Black).bg(Color::White));
    }

    // Hint
    if area.height > 1 {
        let hint = "Enter to continue, Esc to cancel";
        write_str(
            buf,
            area.x + 1,
            area.y + 2,
            hint,
            Style::default().fg(Color::DarkGray),
            area.x + area.width,
        );
    }
}

fn render_scope_step(buf: &mut Buffer, area: Rect, selected: usize) {
    if area.height == 0 {
        return;
    }

    let question = "Where will this agent work?";
    write_str(
        buf,
        area.x + 1,
        area.y,
        question,
        Style::default().fg(Color::Cyan),
        area.x + area.width,
    );

    let options = [
        ("1", "Current project", "Directory picker stays within project"),
        ("2", "Different project", "Pick any directory on your system"),
    ];

    for (i, (key, label, desc)) in options.iter().enumerate() {
        let y = area.y + 2 + i as u16;
        if y >= area.y + area.height {
            break;
        }

        let is_selected = i == selected;

        // Selection indicator
        let indicator = if is_selected { ">" } else { " " };
        let ind_style = Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD);
        write_str(buf, area.x + 1, y, indicator, ind_style, area.x + area.width);

        // Key badge
        let badge = format!(" [{}] ", key);
        let badge_style = if is_selected {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        write_str(buf, area.x + 3, y, &badge, badge_style, area.x + area.width);

        // Label
        let label_style = if is_selected {
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        let label_x = area.x + 3 + badge.len() as u16;
        write_str(buf, label_x, y, label, label_style, area.x + area.width);

        // Description on the next line
        let desc_y = y + 1;
        if desc_y < area.y + area.height {
            let desc_style = Style::default().fg(Color::DarkGray);
            write_str(buf, area.x + 8, desc_y, desc, desc_style, area.x + area.width);
        }
    }

    // Hint at bottom
    let hint_y = area.y + area.height.saturating_sub(1);
    write_str(
        buf,
        area.x + 1,
        hint_y,
        "Up/Down or 1/2 to pick, Enter to confirm",
        Style::default().fg(Color::DarkGray),
        area.x + area.width,
    );
}

fn render_directory_step(
    buf: &mut Buffer,
    area: Rect,
    picker: &mut crate::startup::DirPicker,
) {
    if area.height < 3 {
        return;
    }

    // Current path
    let path_str = picker.current_dir.display().to_string();
    let path_label = if picker.filter.is_empty() {
        path_str
    } else {
        format!("{} | filter: {}", path_str, picker.filter)
    };
    let path_style = Style::default().fg(Color::Yellow);
    write_str(buf, area.x + 1, area.y, &path_label, path_style, area.x + area.width);

    // Directory listing area
    let list_y = area.y + 1;
    let list_height = area.height.saturating_sub(3) as usize; // leave room for path + hints
    picker.ensure_visible(list_height);

    if picker.filtered_indices.is_empty() {
        let msg = if picker.filter.is_empty() {
            "(empty)"
        } else {
            "(no matches)"
        };
        write_str(
            buf,
            area.x + 2,
            list_y,
            msg,
            Style::default().fg(Color::DarkGray),
            area.x + area.width,
        );
    } else {
        for (vi, &entry_idx) in picker
            .filtered_indices
            .iter()
            .skip(picker.scroll_offset)
            .take(list_height)
            .enumerate()
        {
            let entry = &picker.entries[entry_idx];
            let row_idx = picker.scroll_offset + vi;
            let is_selected = row_idx == picker.selected;

            let y = list_y + vi as u16;
            if y >= area.y + area.height.saturating_sub(1) {
                break;
            }

            let icon = if entry.is_dir { " " } else { " " };
            let line = format!(" {}{}", icon, entry.name);

            let mut style = if entry.is_dir {
                Style::default().fg(Color::Blue)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            if is_selected {
                style = style
                    .bg(Color::Rgb(30, 60, 90))
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD);

                // Fill entire row
                for x in area.x..area.x + area.width {
                    if y < buf.area.y + buf.area.height {
                        buf[(x, y)].set_style(style);
                    }
                }
            }

            write_str(buf, area.x, y, &line, style, area.x + area.width);
        }
    }

    // Hints at bottom
    let hint_y = area.y + area.height.saturating_sub(1);
    let hint = "Arrows:nav  Right:open  Left:back  Enter:select  .:here";
    write_str(
        buf,
        area.x + 1,
        hint_y,
        hint,
        Style::default().fg(Color::DarkGray),
        area.x + area.width,
    );
}

fn render_description_step(buf: &mut Buffer, area: Rect, description: &str) {
    if area.height == 0 {
        return;
    }

    let label = "Describe this agent's task:";
    let label_style = Style::default().fg(Color::Cyan);
    write_str(buf, area.x + 1, area.y, label, label_style, area.x + area.width);

    // Input on next line
    let input_y = area.y + 1;
    if input_y >= area.y + area.height {
        return;
    }

    let input_style = Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD);

    // Show the description, potentially truncated to fit
    let max_visible = (area.width as usize).saturating_sub(3);
    let visible = if description.len() > max_visible {
        &description[description.len() - max_visible..]
    } else {
        description
    };
    write_str(buf, area.x + 1, input_y, visible, input_style, area.x + area.width);

    // Block cursor
    let cursor_x = area.x + 1 + visible.len() as u16;
    if cursor_x < area.x + area.width {
        buf[(cursor_x, input_y)]
            .set_symbol(" ")
            .set_style(Style::default().fg(Color::Black).bg(Color::White));
    }

    // Hints
    if area.height > 3 {
        let hint = "Enter to create agent, Esc to cancel";
        write_str(
            buf,
            area.x + 1,
            area.y + 3,
            hint,
            Style::default().fg(Color::DarkGray),
            area.x + area.width,
        );

        let hint2 = "(leave empty to skip sending instructions)";
        if area.height > 4 {
            write_str(
                buf,
                area.x + 1,
                area.y + 4,
                hint2,
                Style::default().fg(Color::DarkGray),
                area.x + area.width,
            );
        }
    }
}

fn write_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style, max_x: u16) {
    for (i, ch) in s.chars().enumerate() {
        let cx = x + i as u16;
        if cx >= max_x || cx >= buf.area.x + buf.area.width {
            break;
        }
        if y < buf.area.y + buf.area.height {
            buf[(cx, y)].set_symbol(&ch.to_string()).set_style(style);
        }
    }
}
