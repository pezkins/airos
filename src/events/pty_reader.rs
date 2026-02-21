use std::io::Read;
use tokio::sync::mpsc;

use super::AppEvent;

/// Spawns a std::thread that reads from a PTY reader (blocking I/O).
///
/// `portable-pty` readers are blocking `std::io::Read` — they must NOT
/// run inside tokio tasks or they will block the async runtime.
pub fn spawn_pty_reader(
    session_id: usize,
    mut reader: Box<dyn Read + Send>,
    tx: mpsc::UnboundedSender<AppEvent>,
) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(AppEvent::PtyExited { session_id });
                    break;
                }
                Ok(n) => {
                    let data = buf[..n].to_vec();
                    if tx.send(AppEvent::PtyOutput { session_id, data }).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    let _ = tx.send(AppEvent::PtyExited { session_id });
                    break;
                }
            }
        }
    });
}
