use std::io::Write;
use std::path::PathBuf;

use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use tokio::sync::mpsc;

use crate::app::AgentScope;
use crate::events::{pty_reader, AppEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Running,
    Exited,
}

/// An agent session — runs a command (typically `claude`) in its own PTY.
pub struct AgentSession {
    pub id: usize,
    pub name: String,
    pub scope: AgentScope,
    #[allow(dead_code)]
    pub working_dir: PathBuf,
    pub master: Box<dyn MasterPty + Send>,
    pub writer: Box<dyn Write + Send>,
    pub parser: vt100::Parser,
    pub status: SessionStatus,
}

impl AgentSession {
    /// Spawn a new agent session.
    pub fn spawn(
        id: usize,
        name: String,
        scope: AgentScope,
        agent_cmd: &str,
        working_dir: &PathBuf,
        rows: u16,
        cols: u16,
        tx: mpsc::UnboundedSender<AppEvent>,
    ) -> anyhow::Result<Self> {
        let pty_system = native_pty_system();

        let pty_size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };

        let pair = pty_system
            .openpty(pty_size)
            .map_err(|e| anyhow::anyhow!("Failed to open PTY: {}", e))?;

        // Parse the agent command — support simple space-separated args.
        let parts: Vec<&str> = agent_cmd.split_whitespace().collect();
        let (program, args) = parts
            .split_first()
            .ok_or_else(|| anyhow::anyhow!("Empty agent command"))?;

        let mut cmd = CommandBuilder::new(program);
        for arg in args {
            cmd.arg(arg);
        }
        cmd.cwd(working_dir);
        cmd.env("TERM", "xterm-256color");

        let _child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| anyhow::anyhow!("Failed to spawn agent '{}': {}", agent_cmd, e))?;

        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| anyhow::anyhow!("Failed to clone PTY reader: {}", e))?;

        let writer = pair
            .master
            .take_writer()
            .map_err(|e| anyhow::anyhow!("Failed to take PTY writer: {}", e))?;

        pty_reader::spawn_pty_reader(id, reader, tx);

        let parser = vt100::Parser::new(rows, cols, 0);

        Ok(Self {
            id,
            name,
            scope,
            working_dir: working_dir.clone(),
            master: pair.master,
            writer,
            parser,
            status: SessionStatus::Running,
        })
    }

    /// Write raw bytes to the agent PTY.
    pub fn write_bytes(&mut self, data: &[u8]) -> anyhow::Result<()> {
        self.writer.write_all(data)?;
        self.writer.flush()?;
        Ok(())
    }

    /// Process output bytes through the vt100 parser.
    pub fn process_output(&mut self, data: &[u8]) {
        self.parser.process(data);
    }

    /// Resize the PTY and parser.
    pub fn resize(&mut self, rows: u16, cols: u16) -> anyhow::Result<()> {
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| anyhow::anyhow!("Failed to resize PTY: {}", e))?;
        self.parser.screen_mut().set_size(rows, cols);
        Ok(())
    }

    /// Get a reference to the vt100 screen for rendering.
    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }
}
