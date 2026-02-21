use std::path::{Path, PathBuf};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use tokio::sync::mpsc;

use crate::events::AppEvent;
use crate::file_tree::highlight::ChangeTracker;
use crate::file_tree::tree::FileTree;
use crate::file_viewer::FileViewer;
use crate::pty::session::{AgentSession, SessionStatus};
use crate::pty::shell::ShellSession;
use crate::startup::DirPicker;

/// Which pane currently has focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Agent,
    Shell,
    FileTree,
}

/// Input mode determines how keystrokes are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    /// Keyboard shortcuts for navigation.
    Normal,
    /// Forward all keys to the focused PTY.
    Insert,
    /// Agent creation wizard is active.
    Prompt,
    /// File viewer overlay is open.
    Viewer,
}

/// Whether an agent works within the current project or an external one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentScope {
    CurrentProject,
    ExternalProject,
}

/// Steps in the new-agent wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep {
    Name,
    Scope,
    Directory,
    Description,
}

/// State for the multi-step agent creation wizard.
pub struct AgentWizard {
    pub step: WizardStep,
    pub name: String,
    pub scope: AgentScope,
    pub scope_selected: usize, // 0 = current project, 1 = external
    pub dir_picker: DirPicker,
    pub selected_dir: PathBuf,
    pub description: String,
}

/// File tree sidebar width.
pub const FILE_TREE_WIDTH: u16 = 25;

pub struct App {
    pub shell: ShellSession,
    pub agents: Vec<AgentSession>,
    pub active_agent: usize,
    pub focus: Focus,
    pub input_mode: InputMode,
    pub working_dir: PathBuf,
    pub agent_cmd: String,
    pub should_quit: bool,
    pub tx: mpsc::UnboundedSender<AppEvent>,
    pub terminal_rows: u16,
    pub terminal_cols: u16,
    next_session_id: usize,
    pub wizard: Option<AgentWizard>,
    pub file_viewer: Option<FileViewer>,
    pub file_tree: FileTree,
    pub change_tracker: ChangeTracker,
}

impl App {
    pub fn new(
        working_dir: PathBuf,
        agent_cmd: String,
        tx: mpsc::UnboundedSender<AppEvent>,
        rows: u16,
        cols: u16,
    ) -> anyhow::Result<Self> {
        let (_, shell_rows, shell_cols) = Self::compute_layout(rows, cols, false);

        let shell = ShellSession::spawn(0, &working_dir, shell_rows, shell_cols, tx.clone())?;

        let file_tree = FileTree::new(&working_dir);
        let change_tracker = ChangeTracker::new();

        let mut app = Self {
            shell,
            agents: Vec::new(),
            active_agent: 0,
            focus: Focus::Shell,
            input_mode: InputMode::Insert,
            working_dir,
            agent_cmd,
            should_quit: false,
            tx,
            terminal_rows: rows,
            terminal_cols: cols,
            next_session_id: 1,
            wizard: None,
            file_viewer: None,
            file_tree,
            change_tracker,
        };

        // Auto-launch the first agent session.
        app.spawn_agent("claude".to_string())?;

        Ok(app)
    }

    /// Compute layout dimensions by running the exact same ratatui layout
    /// splits as the render function, so PTY sizes match the actual panes.
    /// Returns (agent_rows, shell_rows, pane_cols).
    fn compute_layout(rows: u16, cols: u16, has_agents: bool) -> (u16, u16, u16) {
        let full = Rect::new(0, 0, cols, rows);

        // Vertical: [main content | status bar (1)]
        let v_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(3), Constraint::Length(1)])
            .split(full);
        let main_area = v_chunks[0];

        // Horizontal: [panes | sidebar]
        let h_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(20), Constraint::Length(FILE_TREE_WIDTH)])
            .split(main_area);
        let pane_area = h_chunks[0];

        // Inner width is pane area minus 2 for block borders.
        let pane_inner_cols = pane_area.width.saturating_sub(2).max(1);

        if has_agents {
            // [tab bar (1) | agent (70%) | shell (Min 3)]
            let pane_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1),
                    Constraint::Percentage(70),
                    Constraint::Min(3),
                ])
                .split(pane_area);

            let agent_area = pane_chunks[1];
            let shell_area = pane_chunks[2];

            // Inner = total height minus 2 for block borders (top + bottom).
            let agent_inner = agent_area.height.saturating_sub(2).max(1);
            let shell_inner = shell_area.height.saturating_sub(2).max(1);
            (agent_inner, shell_inner, pane_inner_cols)
        } else {
            // Shell only — the whole pane area with borders.
            let shell_inner = pane_area.height.saturating_sub(2).max(1);
            (1, shell_inner, pane_inner_cols)
        }
    }

    /// Handle an incoming event.
    pub fn handle_event(&mut self, event: AppEvent) -> anyhow::Result<()> {
        match event {
            AppEvent::Input(evt) => self.handle_input(evt)?,
            AppEvent::PtyOutput { session_id, data } => self.handle_pty_output(session_id, &data),
            AppEvent::PtyExited { session_id } => self.handle_pty_exited(session_id),
            AppEvent::SpawnAgent { name } => self.spawn_agent(name)?,
            AppEvent::SendToAgent { session_id, data } => {
                if let Some(agent) = self.agents.iter_mut().find(|a| a.id == session_id) {
                    let _ = agent.write_bytes(&data);
                }
            }
            AppEvent::FileChanged { paths } => self.handle_file_changed(paths),
            AppEvent::Tick => self.handle_tick(),
            AppEvent::Quit => self.should_quit = true,
        }
        Ok(())
    }

    fn handle_input(&mut self, event: Event) -> anyhow::Result<()> {
        match event {
            Event::Key(key) => self.handle_key(key)?,
            Event::Mouse(mouse) => self.handle_mouse(mouse)?,
            Event::Resize(cols, rows) => self.handle_resize(cols, rows)?,
            _ => {}
        }
        Ok(())
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> anyhow::Result<()> {
        if self.input_mode == InputMode::Viewer {
            if let Some(viewer) = &mut self.file_viewer {
                match mouse.kind {
                    MouseEventKind::ScrollUp => viewer.scroll_up(3),
                    MouseEventKind::ScrollDown => viewer.scroll_down(3),
                    MouseEventKind::ScrollLeft => viewer.scroll_left(4),
                    MouseEventKind::ScrollRight => viewer.scroll_right(4),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn handle_key(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        match self.input_mode {
            InputMode::Normal => self.handle_normal_key(key),
            InputMode::Insert => self.handle_insert_key(key),
            InputMode::Prompt => self.handle_prompt_key(key),
            InputMode::Viewer => self.handle_viewer_key(key),
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => {
                self.should_quit = true;
            }
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true;
            }
            // Enter insert mode
            KeyCode::Char('i') => {
                self.input_mode = InputMode::Insert;
            }
            // Enter: interact with file tree, or enter insert mode for other panes
            KeyCode::Enter => {
                match self.focus {
                    Focus::FileTree => {
                        if let Some(node) = self.file_tree.nodes.get(self.file_tree.selected) {
                            if node.is_dir {
                                self.file_tree.toggle_selected();
                            } else {
                                // Open file viewer for files.
                                let path = node.path.clone();
                                if let Some(mut viewer) =
                                    FileViewer::open(&path, &self.working_dir)
                                {
                                    let content_width = self.viewer_content_width();
                                    viewer.recompute_wrapped(content_width);
                                    self.file_viewer = Some(viewer);
                                    self.input_mode = InputMode::Viewer;
                                }
                            }
                        }
                    }
                    _ => {
                        self.input_mode = InputMode::Insert;
                    }
                }
            }
            // Cycle focus
            KeyCode::Tab => {
                self.cycle_focus_forward();
            }
            KeyCode::BackTab => {
                self.cycle_focus_backward();
            }
            // Agent tab navigation
            KeyCode::Char('h') if self.focus != Focus::FileTree => self.prev_agent_tab(),
            KeyCode::Char('l') if self.focus != Focus::FileTree => self.next_agent_tab(),
            KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                let idx = (c as usize) - ('1' as usize);
                if idx < self.agents.len() {
                    self.active_agent = idx;
                    self.focus = Focus::Agent;
                }
            }
            // File tree navigation
            KeyCode::Char('j') | KeyCode::Down if self.focus == Focus::FileTree => {
                self.file_tree.select_down();
            }
            KeyCode::Char('k') | KeyCode::Up if self.focus == Focus::FileTree => {
                self.file_tree.select_up();
            }
            // New agent — start the wizard
            KeyCode::Char('n') => {
                let picker = DirPicker::new_scoped(&self.working_dir, Some(&self.working_dir));
                self.wizard = Some(AgentWizard {
                    step: WizardStep::Name,
                    name: String::new(),
                    scope: AgentScope::CurrentProject,
                    scope_selected: 0,
                    dir_picker: picker,
                    selected_dir: self.working_dir.clone(),
                    description: String::new(),
                });
                self.input_mode = InputMode::Prompt;
            }
            // Close active agent
            KeyCode::Char('x') => {
                self.close_active_agent();
            }
            // Refresh file tree
            KeyCode::Char('r') if self.focus == Focus::FileTree => {
                self.file_tree.rebuild();
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_insert_key(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        if key.code == KeyCode::Esc {
            self.input_mode = InputMode::Normal;
            return Ok(());
        }

        if key.code == KeyCode::Char('q') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.should_quit = true;
            return Ok(());
        }

        if let Some(bytes) = key_to_bytes(&key) {
            match self.focus {
                Focus::Shell => {
                    self.shell.write_bytes(&bytes)?;
                }
                Focus::Agent => {
                    if let Some(agent) = self.agents.get_mut(self.active_agent) {
                        agent.write_bytes(&bytes)?;
                    }
                }
                Focus::FileTree => {
                    // Can't insert into file tree — switch to normal
                    self.input_mode = InputMode::Normal;
                }
            }
        }

        Ok(())
    }

    fn handle_prompt_key(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        // Esc always cancels the wizard from any step.
        if key.code == KeyCode::Esc {
            self.wizard = None;
            self.input_mode = InputMode::Normal;
            return Ok(());
        }

        let wizard = match self.wizard.as_mut() {
            Some(w) => w,
            None => {
                self.input_mode = InputMode::Normal;
                return Ok(());
            }
        };

        match wizard.step {
            WizardStep::Name => match key.code {
                KeyCode::Enter => {
                    let name = wizard.name.trim().to_string();
                    if !name.is_empty() {
                        wizard.name = name;
                        wizard.step = WizardStep::Scope;
                    }
                }
                KeyCode::Backspace => {
                    wizard.name.pop();
                }
                KeyCode::Char(c) => {
                    if wizard.name.len() < 30 {
                        wizard.name.push(c);
                    }
                }
                _ => {}
            },

            WizardStep::Scope => match key.code {
                KeyCode::Up | KeyCode::Char('1') => {
                    wizard.scope_selected = 0;
                    wizard.scope = AgentScope::CurrentProject;
                }
                KeyCode::Down | KeyCode::Char('2') => {
                    wizard.scope_selected = 1;
                    wizard.scope = AgentScope::ExternalProject;
                }
                KeyCode::Enter => {
                    // Initialize the dir picker based on scope choice.
                    match wizard.scope {
                        AgentScope::CurrentProject => {
                            wizard.dir_picker = DirPicker::new_scoped(
                                &self.working_dir,
                                Some(&self.working_dir),
                            );
                            wizard.selected_dir = self.working_dir.clone();
                        }
                        AgentScope::ExternalProject => {
                            let home = std::env::var("HOME")
                                .map(PathBuf::from)
                                .unwrap_or_else(|_| PathBuf::from("/"));
                            wizard.dir_picker = DirPicker::new_scoped(&home, None);
                            wizard.selected_dir = home;
                        }
                    }
                    wizard.step = WizardStep::Directory;
                }
                _ => {}
            },

            WizardStep::Directory => match key.code {
                KeyCode::Enter => {
                    // Select the highlighted directory and advance.
                    wizard.selected_dir = wizard.dir_picker.selected_dir();
                    wizard.step = WizardStep::Description;
                }
                KeyCode::Right | KeyCode::Tab => {
                    wizard.dir_picker.navigate_into();
                }
                KeyCode::Left | KeyCode::BackTab => {
                    wizard.dir_picker.navigate_up();
                }
                KeyCode::Backspace => {
                    if wizard.dir_picker.filter.is_empty() {
                        wizard.dir_picker.navigate_up();
                    } else {
                        wizard.dir_picker.filter.pop();
                        wizard.dir_picker.update_filter();
                    }
                }
                KeyCode::Up => wizard.dir_picker.select_up(),
                KeyCode::Down => wizard.dir_picker.select_down(),
                KeyCode::Char('.') if wizard.dir_picker.filter.is_empty() => {
                    wizard.selected_dir = wizard.dir_picker.current_dir.clone();
                    wizard.step = WizardStep::Description;
                }
                KeyCode::Char(c) => {
                    wizard.dir_picker.filter.push(c);
                    wizard.dir_picker.update_filter();
                }
                _ => {}
            },

            WizardStep::Description => match key.code {
                KeyCode::Enter => {
                    // Wizard complete — extract values and spawn.
                    let name = wizard.name.clone();
                    let scope = wizard.scope;
                    let dir = wizard.selected_dir.clone();
                    let desc = if wizard.description.trim().is_empty() {
                        None
                    } else {
                        Some(wizard.description.trim().to_string())
                    };

                    self.wizard = None;
                    self.input_mode = InputMode::Normal;

                    self.spawn_agent_full(name, scope, dir, desc)?;
                    return Ok(());
                }
                KeyCode::Backspace => {
                    wizard.description.pop();
                }
                KeyCode::Char(c) => {
                    if wizard.description.len() < 200 {
                        wizard.description.push(c);
                    }
                }
                _ => {}
            },
        }

        Ok(())
    }

    fn handle_viewer_key(&mut self, key: KeyEvent) -> anyhow::Result<()> {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.file_viewer = None;
                self.input_mode = InputMode::Normal;
            }
            KeyCode::Char('j') | KeyCode::Down => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_down(1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_up(1);
                }
            }
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_down(20);
                }
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_up(20);
                }
            }
            KeyCode::PageDown => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_down(40);
                }
            }
            KeyCode::PageUp => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_up(40);
                }
            }
            KeyCode::Char('g') => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_offset = 0;
                }
            }
            KeyCode::Char('G') => {
                if let Some(viewer) = &mut self.file_viewer {
                    // Use a large viewport estimate; render will clamp.
                    viewer.scroll_to_bottom(self.terminal_rows as usize);
                }
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_left(4);
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.scroll_right(4);
                }
            }
            KeyCode::Char('w') => {
                if let Some(viewer) = &mut self.file_viewer {
                    viewer.toggle_wrap();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_resize(&mut self, cols: u16, rows: u16) -> anyhow::Result<()> {
        self.terminal_rows = rows;
        self.terminal_cols = cols;
        self.resize_all_sessions()?;

        // Recompute wrapped lines if viewer is open.
        if let Some(viewer) = &mut self.file_viewer {
            let content_width = Self::compute_viewer_content_width(cols);
            viewer.recompute_wrapped(content_width);
        }

        Ok(())
    }

    /// Compute the content width available for the file viewer overlay.
    /// Overlay: 1-cell margin each side + 1-cell border each side - gutter(6) - prefix(2).
    fn viewer_content_width(&self) -> usize {
        Self::compute_viewer_content_width(self.terminal_cols)
    }

    fn compute_viewer_content_width(cols: u16) -> usize {
        // overlay width = cols - 2 (margins), inner = overlay - 2 (borders)
        // content = inner - 6 (gutter) - 2 (prefix)
        cols.saturating_sub(2 + 2 + 6 + 2) as usize
    }

    fn resize_all_sessions(&mut self) -> anyhow::Result<()> {
        let has_agents = !self.agents.is_empty();
        let (agent_rows, shell_rows, pane_cols) =
            Self::compute_layout(self.terminal_rows, self.terminal_cols, has_agents);

        // Pane inner width is pane_cols minus 2 for borders.
        let inner_cols = pane_cols.saturating_sub(2).max(1);

        self.shell.resize(shell_rows, inner_cols)?;

        for agent in &mut self.agents {
            agent.resize(agent_rows, inner_cols)?;
        }

        Ok(())
    }

    fn handle_pty_output(&mut self, session_id: usize, data: &[u8]) {
        if session_id == self.shell.id {
            self.shell.process_output(data);
        } else if let Some(agent) = self.agents.iter_mut().find(|a| a.id == session_id) {
            agent.process_output(data);
        }
    }

    fn handle_pty_exited(&mut self, session_id: usize) {
        if session_id == self.shell.id {
            self.should_quit = true;
        } else if let Some(agent) = self.agents.iter_mut().find(|a| a.id == session_id) {
            agent.status = SessionStatus::Exited;
        }
    }

    fn handle_file_changed(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            self.change_tracker.mark_changed(path);
        }
        // Rebuild file tree to pick up new/deleted files.
        self.file_tree.rebuild();
    }

    fn handle_tick(&mut self) {
        self.change_tracker.prune_stale();
    }

    fn spawn_agent(&mut self, name: String) -> anyhow::Result<()> {
        self.spawn_agent_full(name, AgentScope::CurrentProject, self.working_dir.clone(), None)
    }

    fn spawn_agent_full(
        &mut self,
        name: String,
        scope: AgentScope,
        working_dir: PathBuf,
        description: Option<String>,
    ) -> anyhow::Result<()> {
        let id = self.next_session_id;
        self.next_session_id += 1;

        let has_agents = true;
        let (agent_rows, _, pane_cols) =
            Self::compute_layout(self.terminal_rows, self.terminal_cols, has_agents);

        let inner_cols = pane_cols.saturating_sub(2).max(1);

        // Write context file if description provided.
        if let Some(ref desc) = description {
            self.write_agent_context_file(&name, scope, &working_dir, desc);
        }

        let agent = AgentSession::spawn(
            id,
            name,
            scope,
            &self.agent_cmd,
            &working_dir,
            agent_rows,
            inner_cols,
            self.tx.clone(),
        )?;

        self.agents.push(agent);
        self.active_agent = self.agents.len() - 1;
        self.focus = Focus::Agent;
        self.input_mode = InputMode::Insert;

        self.resize_all_sessions()?;

        // Auto-send description as the first message after a short delay.
        if let Some(desc) = description {
            let session_id = id;
            let tx = self.tx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(tokio::time::Duration::from_millis(1500)).await;
                let _ = tx.send(AppEvent::SendToAgent {
                    session_id,
                    data: format!("{}\r", desc).into_bytes(),
                });
            });
        }

        Ok(())
    }

    fn write_agent_context_file(
        &self,
        name: &str,
        scope: AgentScope,
        agent_dir: &Path,
        description: &str,
    ) {
        let agents_dir = self.working_dir.join(".airos").join("agents");
        let _ = std::fs::create_dir_all(&agents_dir);

        let scope_str = match scope {
            AgentScope::CurrentProject => "current-project",
            AgentScope::ExternalProject => "external-project",
        };

        let content = format!(
            "# Agent: {}\n\n## Task\n{}\n\n## Working Directory\n{}\n\n## Scope\n{}\n",
            name,
            description,
            agent_dir.display(),
            scope_str,
        );

        let file_path = agents_dir.join(format!("{}.md", name));
        let _ = std::fs::write(file_path, content);
    }

    fn close_active_agent(&mut self) {
        if self.agents.is_empty() {
            return;
        }
        self.agents.remove(self.active_agent);
        if self.agents.is_empty() {
            self.active_agent = 0;
            self.focus = Focus::Shell;
        } else if self.active_agent >= self.agents.len() {
            self.active_agent = self.agents.len() - 1;
        }
    }

    fn cycle_focus_forward(&mut self) {
        self.focus = match self.focus {
            Focus::Agent if !self.agents.is_empty() => Focus::Shell,
            Focus::Agent => Focus::FileTree,
            Focus::Shell => Focus::FileTree,
            Focus::FileTree if !self.agents.is_empty() => Focus::Agent,
            Focus::FileTree => Focus::Shell,
        };
    }

    fn cycle_focus_backward(&mut self) {
        self.focus = match self.focus {
            Focus::Agent if !self.agents.is_empty() => Focus::FileTree,
            Focus::Agent => Focus::Shell,
            Focus::Shell if !self.agents.is_empty() => Focus::Agent,
            Focus::Shell => Focus::FileTree,
            Focus::FileTree => Focus::Shell,
        };
    }

    fn prev_agent_tab(&mut self) {
        if !self.agents.is_empty() {
            if self.active_agent == 0 {
                self.active_agent = self.agents.len() - 1;
            } else {
                self.active_agent -= 1;
            }
            self.focus = Focus::Agent;
        }
    }

    fn next_agent_tab(&mut self) {
        if !self.agents.is_empty() {
            self.active_agent = (self.active_agent + 1) % self.agents.len();
            self.focus = Focus::Agent;
        }
    }

    /// Get the active agent session, if any.
    pub fn active_agent(&self) -> Option<&AgentSession> {
        self.agents.get(self.active_agent)
    }
}

/// Translate a crossterm KeyEvent into bytes suitable for a PTY.
fn key_to_bytes(key: &KeyEvent) -> Option<Vec<u8>> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    match key.code {
        KeyCode::Char(c) => {
            if ctrl {
                let ctrl_byte = (c.to_ascii_lowercase() as u8).wrapping_sub(b'a').wrapping_add(1);
                if ctrl_byte <= 26 {
                    Some(vec![ctrl_byte])
                } else {
                    Some(c.to_string().into_bytes())
                }
            } else {
                Some(c.to_string().into_bytes())
            }
        }
        KeyCode::Enter => Some(vec![b'\r']),
        KeyCode::Backspace => Some(vec![0x7f]),
        KeyCode::Tab => Some(vec![b'\t']),
        KeyCode::Esc => Some(vec![0x1b]),
        KeyCode::Up => Some(b"\x1b[A".to_vec()),
        KeyCode::Down => Some(b"\x1b[B".to_vec()),
        KeyCode::Right => Some(b"\x1b[C".to_vec()),
        KeyCode::Left => Some(b"\x1b[D".to_vec()),
        KeyCode::Home => Some(b"\x1b[H".to_vec()),
        KeyCode::End => Some(b"\x1b[F".to_vec()),
        KeyCode::PageUp => Some(b"\x1b[5~".to_vec()),
        KeyCode::PageDown => Some(b"\x1b[6~".to_vec()),
        KeyCode::Delete => Some(b"\x1b[3~".to_vec()),
        KeyCode::Insert => Some(b"\x1b[2~".to_vec()),
        KeyCode::F(n) => {
            let seq = match n {
                1 => "\x1bOP",
                2 => "\x1bOQ",
                3 => "\x1bOR",
                4 => "\x1bOS",
                5 => "\x1b[15~",
                6 => "\x1b[17~",
                7 => "\x1b[18~",
                8 => "\x1b[19~",
                9 => "\x1b[20~",
                10 => "\x1b[21~",
                11 => "\x1b[23~",
                12 => "\x1b[24~",
                _ => return None,
            };
            Some(seq.as_bytes().to_vec())
        }
        _ => None,
    }
}
