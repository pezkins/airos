pub mod input;
pub mod pty_reader;

use std::path::PathBuf;

/// Unified event type — everything flows through a single channel.
#[derive(Debug)]
#[allow(dead_code)]
pub enum AppEvent {
    /// Raw crossterm input event (key press, mouse, resize).
    Input(crossterm::event::Event),

    /// Bytes read from a PTY session.
    PtyOutput { session_id: usize, data: Vec<u8> },

    /// A PTY child process exited.
    PtyExited { session_id: usize },

    /// File(s) changed on disk.
    FileChanged { paths: Vec<PathBuf> },

    /// Animation tick (100ms interval).
    Tick,

    /// Request to spawn a new agent session.
    SpawnAgent { name: String },

    /// Send bytes to a specific agent's PTY (for auto-sending description).
    SendToAgent { session_id: usize, data: Vec<u8> },

    /// Quit the application.
    Quit,
}
