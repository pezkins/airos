use std::io::Write;
use std::path::PathBuf;

use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use tokio::sync::mpsc;

use crate::events::{pty_reader, AppEvent};

/// The persistent shell session displayed in the bottom pane.
pub struct ShellSession {
    pub id: usize,
    pub master: Box<dyn MasterPty + Send>,
    pub writer: Box<dyn Write + Send>,
    pub parser: vt100::Parser,
}

impl ShellSession {
    /// Spawn a new shell PTY session.
    ///
    /// `tx` is used to wire up the PTY reader thread.
    pub fn spawn(
        id: usize,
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

        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let mut cmd = CommandBuilder::new(&shell);
        cmd.cwd(working_dir);
        cmd.env("TERM", "xterm-256color");

        let _child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| anyhow::anyhow!("Failed to spawn shell: {}", e))?;

        // Drop the slave — we only need the master side.
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| anyhow::anyhow!("Failed to clone PTY reader: {}", e))?;

        let writer = pair
            .master
            .take_writer()
            .map_err(|e| anyhow::anyhow!("Failed to take PTY writer: {}", e))?;

        // Spawn the blocking reader thread.
        pty_reader::spawn_pty_reader(id, reader, tx);

        let parser = vt100::Parser::new(rows, cols, 0);

        Ok(Self {
            id,
            master: pair.master,
            writer,
            parser,
        })
    }

    /// Write raw bytes to the PTY (forwarding user input).
    pub fn write_bytes(&mut self, data: &[u8]) -> anyhow::Result<()> {
        self.writer.write_all(data)?;
        self.writer.flush()?;
        Ok(())
    }

    /// Process output bytes through the vt100 parser.
    pub fn process_output(&mut self, data: &[u8]) {
        self.parser.process(data);
    }

    /// Resize the PTY and parser to match new dimensions.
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
