pub mod file_tree;
pub mod file_viewer;
pub mod modal;
pub mod tabs;
pub mod terminal_pane;

use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

use crate::app::{App, Focus, InputMode, FILE_TREE_WIDTH};
use crate::pty::session::SessionStatus;
use file_tree::FileTreeWidget;
use file_viewer::FileViewerOverlay;
use modal::AgentWizardModal;
use tabs::{TabBar, TabInfo};
use terminal_pane::TerminalPane;

/// Root render function — draws the entire UI.
pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();

    // Vertical split: [main content | status bar]
    let v_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),     // Main content
            Constraint::Length(1),  // Status bar
        ])
        .split(area);

    let main_area = v_chunks[0];
    let status_area = v_chunks[1];

    // Horizontal split: [panes | sidebar]
    let h_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(20),
            Constraint::Length(FILE_TREE_WIDTH),
        ])
        .split(main_area);

    let pane_area = h_chunks[0];
    let sidebar_area = h_chunks[1];

    // Render terminal panes.
    if app.agents.is_empty() {
        render_shell_only(frame, app, pane_area);
    } else {
        render_full_layout(frame, app, pane_area);
    }

    // Render file tree sidebar.
    render_sidebar(frame, app, sidebar_area);

    // Render status bar.
    render_status_bar(frame, app, status_area);

    // Render modal overlay if in prompt mode.
    if app.input_mode == InputMode::Prompt {
        if let Some(wizard) = app.wizard.as_mut() {
            let modal = AgentWizardModal::new(wizard);
            let buf = frame.buffer_mut();
            modal.render(area, buf);
        }
    }

    // Render file viewer overlay if in viewer mode.
    if app.input_mode == InputMode::Viewer {
        if let Some(ref viewer) = app.file_viewer {
            let overlay = FileViewerOverlay::new(viewer);
            frame.render_widget(overlay, area);
        }
    }
}

/// Render just the shell pane (no agents).
fn render_shell_only(frame: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(shell_title(app))
        .border_style(pane_border_style(app, Focus::Shell));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let show_cursor = app.input_mode == InputMode::Insert && app.focus == Focus::Shell;
    let pane = TerminalPane::new(app.shell.screen()).show_cursor(show_cursor);
    frame.render_widget(pane, inner);
}

/// Render: tab bar + agent pane + shell pane.
fn render_full_layout(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Percentage(70),
            Constraint::Min(3),
        ])
        .split(area);

    let tab_area = chunks[0];
    let agent_area = chunks[1];
    let shell_area = chunks[2];

    // Tab bar.
    let tab_infos: Vec<TabInfo> = app
        .agents
        .iter()
        .enumerate()
        .map(|(i, agent)| TabInfo {
            name: agent.name.clone(),
            active: i == app.active_agent,
            running: agent.status == SessionStatus::Running,
            external: agent.scope == crate::app::AgentScope::ExternalProject,
        })
        .collect();

    frame.render_widget(TabBar::new(&tab_infos), tab_area);

    // Agent pane.
    let agent_title = if let Some(agent) = app.active_agent() {
        let status = match agent.status {
            SessionStatus::Running => "running",
            SessionStatus::Exited => "exited",
        };
        format!(" {} [{}] ", agent.name, status)
    } else {
        " Agent ".to_string()
    };

    let agent_block = Block::default()
        .borders(Borders::ALL)
        .title(agent_title)
        .border_style(pane_border_style(app, Focus::Agent));

    let agent_inner = agent_block.inner(agent_area);
    frame.render_widget(agent_block, agent_area);

    if let Some(agent) = app.active_agent() {
        let show_cursor = app.input_mode == InputMode::Insert && app.focus == Focus::Agent;
        let pane = TerminalPane::new(agent.screen()).show_cursor(show_cursor);
        frame.render_widget(pane, agent_inner);
    }

    // Shell pane.
    let shell_block = Block::default()
        .borders(Borders::ALL)
        .title(shell_title(app))
        .border_style(pane_border_style(app, Focus::Shell));

    let shell_inner = shell_block.inner(shell_area);
    frame.render_widget(shell_block, shell_area);

    let show_shell_cursor = app.input_mode == InputMode::Insert && app.focus == Focus::Shell;
    let shell_pane = TerminalPane::new(app.shell.screen()).show_cursor(show_shell_cursor);
    frame.render_widget(shell_pane, shell_inner);
}

/// Render the file tree sidebar.
fn render_sidebar(frame: &mut Frame, app: &mut App, area: Rect) {
    let sidebar_focused = app.focus == Focus::FileTree;
    let border_color = if sidebar_focused {
        Color::Cyan
    } else {
        Color::DarkGray
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Files ")
        .border_style(Style::default().fg(border_color));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Ensure selected item is visible before rendering.
    app.file_tree.ensure_visible(inner.height as usize);

    let widget = FileTreeWidget::new(&app.file_tree, &app.change_tracker, sidebar_focused);
    frame.render_widget(widget, inner);
}

/// Render the status bar at the bottom.
fn render_status_bar(frame: &mut Frame, app: &App, area: Rect) {
    let buf = frame.buffer_mut();

    // Fill background.
    let bg_style = Style::default().fg(Color::Black).bg(Color::DarkGray);
    for x in area.x..area.x + area.width {
        buf[(x, area.y)].set_symbol(" ").set_style(bg_style);
    }

    // Left side: mode indicator
    let mode_str = match app.input_mode {
        InputMode::Normal => " NORMAL ",
        InputMode::Insert => " INSERT ",
        InputMode::Prompt => " PROMPT ",
        InputMode::Viewer => " VIEWER ",
    };
    let mode_style = match app.input_mode {
        InputMode::Normal => Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
        InputMode::Insert => Style::default()
            .fg(Color::Black)
            .bg(Color::Green)
            .add_modifier(Modifier::BOLD),
        InputMode::Prompt => Style::default()
            .fg(Color::Black)
            .bg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
        InputMode::Viewer => Style::default()
            .fg(Color::Black)
            .bg(Color::Magenta)
            .add_modifier(Modifier::BOLD),
    };
    write_str(buf, area.x, area.y, mode_str, mode_style);

    // Focus indicator
    let focus_str = match app.focus {
        Focus::Agent => " Agent ",
        Focus::Shell => " Shell ",
        Focus::FileTree => " Files ",
    };
    let focus_x = area.x + mode_str.len() as u16 + 1;
    let focus_style = Style::default().fg(Color::White).bg(Color::DarkGray);
    write_str(buf, focus_x, area.y, focus_str, focus_style);

    // Right side: keybind hints
    let hints = match app.input_mode {
        InputMode::Normal => "Esc:mode  Tab:focus  n:new  x:close  h/l:tabs  q:quit",
        InputMode::Insert => "Esc:normal  Ctrl+Q:quit",
        InputMode::Prompt => "Enter:confirm  Esc:cancel",
        InputMode::Viewer => "j/k:scroll  g/G:top/bottom  w:wrap  Esc/q:close",
    };
    let hints_len = hints.len() as u16;
    let hints_x = (area.x + area.width).saturating_sub(hints_len + 1);
    let hints_style = Style::default().fg(Color::Gray).bg(Color::DarkGray);
    write_str(buf, hints_x, area.y, hints, hints_style);
}

fn write_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) {
    for (i, ch) in s.chars().enumerate() {
        let cx = x + i as u16;
        if cx < buf.area.x + buf.area.width {
            buf[(cx, y)].set_symbol(&ch.to_string()).set_style(style);
        }
    }
}

fn shell_title(app: &App) -> String {
    let mode = match app.input_mode {
        InputMode::Normal => "NORMAL",
        InputMode::Insert => "INSERT",
        InputMode::Prompt => "PROMPT",
        InputMode::Viewer => "VIEWER",
    };
    format!(" Shell [{}] ", mode)
}

fn pane_border_style(app: &App, pane: Focus) -> Style {
    let is_focused = app.focus == pane;
    let color = if is_focused {
        match app.input_mode {
            InputMode::Insert => Color::Green,
            _ => Color::Cyan,
        }
    } else {
        Color::DarkGray
    };
    Style::default().fg(color)
}
