use std::time::Duration;

use crossterm::event::EventStream;
use futures::StreamExt;
use tokio::sync::mpsc;

use super::AppEvent;

/// Initialize crossterm's internal event reader.
///
/// Must be called before creating an `EventStream` — the reader source
/// is lazily initialized on first `poll()`, but `EventStream::new()` needs
/// the waker which requires the source to exist.
pub fn init_event_reader() {
    let _ = crossterm::event::poll(Duration::from_millis(0));
}

/// Spawns an async task that reads crossterm events and forwards them.
pub fn spawn_input_reader(tx: mpsc::UnboundedSender<AppEvent>) {
    tokio::spawn(async move {
        let mut stream = EventStream::new();
        while let Some(Ok(event)) = stream.next().await {
            if tx.send(AppEvent::Input(event)).is_err() {
                break;
            }
        }
    });
}
