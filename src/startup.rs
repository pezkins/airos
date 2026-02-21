use std::io;
use std::path::{Path, PathBuf};

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear};
use ratatui::Frame;
use ratatui::Terminal;

/// Directories to skip in the picker.
const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    ".claude",
    "__pycache__",
    ".venv",
    "dist",
    "build",
    ".Trash",
    "Library",
];

pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

pub struct DirPicker {
    pub current_dir: PathBuf,
    pub entries: Vec<DirEntry>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub filter: String,
    pub filtered_indices: Vec<usize>,
    /// Optional root boundary — navigate_up() won't go above this.
    root: Option<PathBuf>,
    /// When true, show all directories (don't filter SKIP_DIRS).
    pub show_all: bool,
    /// When true, insert a ". (use this directory)" entry at the top.
    pub show_current_dir_option: bool,
}

impl DirPicker {
    pub fn new(start: &Path) -> Self {
        let mut picker = Self {
            current_dir: start.to_path_buf(),
            entries: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            filter: String::new(),
            filtered_indices: Vec::new(),
            root: None,
            show_all: false,
            show_current_dir_option: false,
        };
        picker.load_entries();
        picker
    }

    /// Create a picker with an optional root boundary.
    /// If `root` is Some, the picker can't navigate above that directory.
    pub fn new_scoped(start: &Path, root: Option<&Path>) -> Self {
        let mut picker = Self {
            current_dir: start.to_path_buf(),
            entries: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            filter: String::new(),
            filtered_indices: Vec::new(),
            root: root.map(|p| p.to_path_buf()),
            show_all: true,
            show_current_dir_option: true,
        };
        picker.load_entries();
        picker
    }

    pub fn load_entries(&mut self) {
        self.entries.clear();
        self.selected = 0;
        self.scroll_offset = 0;
        self.filter.clear();

        let show_all = self.show_all;

        // Insert ". (use this directory)" as the first entry if enabled.
        if self.show_current_dir_option {
            let dir_name = self
                .current_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| self.current_dir.display().to_string());
            self.entries.push(DirEntry {
                path: self.current_dir.clone(),
                name: format!(". ({})", dir_name),
                is_dir: true,
            });
        }

        let mut entries: Vec<DirEntry> = match std::fs::read_dir(&self.current_dir) {
            Ok(iter) => iter
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);

                    // Skip hidden files/dirs (except show dirs starting with .)
                    if name.starts_with('.') && !is_dir {
                        return None;
                    }
                    // Skip noisy directories (unless show_all is set)
                    if !show_all && is_dir && SKIP_DIRS.contains(&name.as_str()) {
                        return None;
                    }

                    Some(DirEntry {
                        path: e.path(),
                        name,
                        is_dir,
                    })
                })
                .collect(),
            Err(_) => Vec::new(),
        };

        // Sort: directories first, then alphabetical.
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        self.entries.extend(entries);
        self.update_filter();
    }

    pub fn update_filter(&mut self) {
        if self.filter.is_empty() {
            self.filtered_indices = (0..self.entries.len()).collect();
        } else {
            let lower_filter = self.filter.to_lowercase();
            self.filtered_indices = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.name.to_lowercase().contains(&lower_filter))
                .map(|(i, _)| i)
                .collect();
        }
        // Clamp selection.
        if !self.filtered_indices.is_empty() {
            self.selected = self.selected.min(self.filtered_indices.len() - 1);
        } else {
            self.selected = 0;
        }
    }

    pub fn selected_entry(&self) -> Option<&DirEntry> {
        self.filtered_indices
            .get(self.selected)
            .and_then(|&i| self.entries.get(i))
    }

    pub fn navigate_into(&mut self) {
        if let Some(entry) = self.selected_entry() {
            if entry.is_dir {
                self.current_dir = entry.path.clone();
                self.load_entries();
            }
        }
    }

    pub fn navigate_up(&mut self) {
        // Don't navigate above the root boundary if one is set.
        if let Some(ref root) = self.root {
            if self.current_dir == *root {
                return;
            }
        }
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.load_entries();
        }
    }

    /// Get the currently selected directory path (the highlighted entry, or current_dir).
    pub fn selected_dir(&self) -> PathBuf {
        if let Some(entry) = self.selected_entry() {
            if entry.is_dir {
                return entry.path.clone();
            }
        }
        self.current_dir.clone()
    }

    pub fn select_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn select_down(&mut self) {
        if !self.filtered_indices.is_empty() && self.selected + 1 < self.filtered_indices.len() {
            self.selected += 1;
        }
    }

    pub fn ensure_visible(&mut self, viewport_height: usize) {
        if viewport_height == 0 {
            return;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + viewport_height {
            self.scroll_offset = self.selected - viewport_height + 1;
        }
    }
}

/// Run the interactive directory picker. Returns the chosen directory.
pub fn pick_directory(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
) -> anyhow::Result<Option<PathBuf>> {
    let home = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"));

    let mut picker = DirPicker::new(&home);

    loop {
        terminal.draw(|frame| render_picker(frame, &mut picker))?;

        if let Event::Key(key) = event::read()? {
            match key.code {
                // Quit without selecting.
                KeyCode::Esc => return Ok(None),
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(None);
                }

                // Confirm: select the current directory.
                KeyCode::Enter => {
                    if let Some(entry) = picker.selected_entry() {
                        if entry.is_dir {
                            // Enter selects this directory as the project root.
                            return Ok(Some(entry.path.clone()));
                        }
                    }
                    // If nothing selected or not a dir, select current_dir itself.
                    return Ok(Some(picker.current_dir.clone()));
                }

                // Navigate into selected directory.
                KeyCode::Right | KeyCode::Tab => {
                    picker.navigate_into();
                }

                // Navigate up to parent.
                KeyCode::Left | KeyCode::BackTab => {
                    picker.navigate_up();
                }
                KeyCode::Backspace => {
                    if picker.filter.is_empty() {
                        picker.navigate_up();
                    } else {
                        picker.filter.pop();
                        picker.update_filter();
                    }
                }

                // Move selection.
                KeyCode::Up => picker.select_up(),
                KeyCode::Down => picker.select_down(),

                // Use current directory (not a subdirectory).
                KeyCode::Char('.') if picker.filter.is_empty() => {
                    return Ok(Some(picker.current_dir.clone()));
                }

                // Type to filter.
                KeyCode::Char(c) => {
                    picker.filter.push(c);
                    picker.update_filter();
                }

                _ => {}
            }
        }
    }
}

fn render_picker(frame: &mut Frame, picker: &mut DirPicker) {
    let area = frame.area();

    // Clear screen.
    frame.render_widget(Clear, area);

    // Main layout.
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Length(3), // Current path + filter
            Constraint::Min(5),   // Directory listing
            Constraint::Length(3), // Help bar
        ])
        .split(area);

    render_header(frame, chunks[0]);
    render_path_bar(frame, picker, chunks[1]);
    render_listing(frame, picker, chunks[2]);
    render_help(frame, chunks[3]);
}

fn render_header(frame: &mut Frame, area: Rect) {
    let buf = frame.buffer_mut();
    let title_style = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);

    let title = "  airos - Select Project Directory";
    let y = area.y + 1;
    write_str(buf, area.x, y, title, title_style);
}

fn render_path_bar(frame: &mut Frame, picker: &DirPicker, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let buf = frame.buffer_mut();

    // Current path.
    let path_str = picker.current_dir.display().to_string();
    let label = if picker.filter.is_empty() {
        format!("  {}", path_str)
    } else {
        format!("  {} / filter: {}", path_str, picker.filter)
    };

    let path_style = Style::default().fg(Color::Yellow);
    write_str(buf, inner.x, inner.y, &label, path_style);

    // Filter cursor.
    if !picker.filter.is_empty() {
        let cursor_x = inner.x + label.len() as u16;
        if cursor_x < inner.x + inner.width {
            buf[(cursor_x, inner.y)]
                .set_symbol(" ")
                .set_style(Style::default().bg(Color::White));
        }
    }
}

fn render_listing(frame: &mut Frame, picker: &mut DirPicker, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Directories ")
        .border_style(Style::default().fg(Color::Cyan));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let viewport = inner.height as usize;
    picker.ensure_visible(viewport);

    let buf = frame.buffer_mut();

    if picker.filtered_indices.is_empty() {
        let empty_msg = if picker.filter.is_empty() {
            "  (empty directory)"
        } else {
            "  (no matches)"
        };
        write_str(
            buf,
            inner.x,
            inner.y,
            empty_msg,
            Style::default().fg(Color::DarkGray),
        );
        return;
    }

    for (vi, &entry_idx) in picker
        .filtered_indices
        .iter()
        .skip(picker.scroll_offset)
        .take(viewport)
        .enumerate()
    {
        let entry = &picker.entries[entry_idx];
        let list_idx = picker.scroll_offset + vi;
        let is_selected = list_idx == picker.selected;

        let y = inner.y + vi as u16;

        let icon = if entry.is_dir { "  " } else { "  " };
        let line = format!("{}{}", icon, entry.name);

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
        }

        // Fill the entire row for selected highlight.
        if is_selected {
            for x in inner.x..inner.x + inner.width {
                buf[(x, y)].set_style(style);
            }
        }

        write_str(buf, inner.x, y, &line, style);
    }
}

fn render_help(frame: &mut Frame, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let buf = frame.buffer_mut();
    let help = " Up/Down: navigate  Right/Tab: open  Left/Backspace: back  Enter: select  .: use current  Esc: quit  Type to filter";
    let style = Style::default().fg(Color::Gray);
    write_str(buf, inner.x, inner.y, help, style);
}

fn write_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) {
    for (i, ch) in s.chars().enumerate() {
        let cx = x + i as u16;
        if cx < buf.area.x + buf.area.width && y < buf.area.y + buf.area.height {
            buf[(cx, y)].set_symbol(&ch.to_string()).set_style(style);
        }
    }
}
