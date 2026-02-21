mod app;
mod error;
mod events;
mod file_tree;
mod file_viewer;
mod pty;
mod startup;
mod ui;

use std::io;
use std::panic;
use std::path::PathBuf;

use clap::Parser;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{
        disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen,
        LeaveAlternateScreen,
    },
};
use notify::{Event as NotifyEvent, EventKind, RecursiveMode, Watcher};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::app::App;
use crate::events::input::{init_event_reader, spawn_input_reader};
use crate::events::AppEvent;

#[derive(Parser, Debug)]
#[command(
    name = "airos",
    about = "Claude Code-centric terminal multiplexer",
    after_help = "EXAMPLES:\n  airos ~/myproject        Open airos in ~/myproject\n  airos                    Interactive directory picker\n  airos . --agent-cmd bash Use bash instead of claude"
)]
struct Args {
    /// Project directory to work in. If omitted, an interactive picker opens.
    #[arg(value_name = "DIR")]
    dir: Option<PathBuf>,

    /// Command to run for new agent sessions
    #[arg(long, default_value = "claude")]
    agent_cmd: String,
}

fn main() -> anyhow::Result<()> {
    // Install panic hook that restores terminal before printing panic.
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
        default_hook(info);
    }));

    let args = Args::parse();

    // Resolve working directory: from argument or interactive picker.
    let working_dir = match args.dir {
        Some(dir) => {
            let canonical = std::fs::canonicalize(&dir)
                .map_err(|_| anyhow::anyhow!("Directory not found: {}", dir.display()))?;
            if !canonical.is_dir() {
                anyhow::bail!("Not a directory: {}", canonical.display());
            }
            canonical
        }
        None => {
            // Launch the interactive directory picker.
            enable_raw_mode()?;
            init_event_reader();

            let mut stdout = io::stdout();
            execute!(
                stdout,
                EnterAlternateScreen,
                Clear(ClearType::All),
                crossterm::cursor::MoveTo(0, 0)
            )?;

            let backend = CrosstermBackend::new(stdout);
            let mut terminal = Terminal::new(backend)?;
            terminal.clear()?;

            let result = startup::pick_directory(&mut terminal);

            // Restore terminal from picker — we'll re-enter for the main app.
            disable_raw_mode()?;
            execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
            terminal.show_cursor()?;

            match result? {
                Some(dir) => dir,
                None => {
                    // User pressed Esc.
                    return Ok(());
                }
            }
        }
    };

    // Now launch the main TUI.
    enable_raw_mode()?;
    init_event_reader();

    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        Clear(ClearType::All),
        crossterm::cursor::MoveTo(0, 0)
    )?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let size = terminal.size()?;

    let rt = tokio::runtime::Runtime::new()?;
    let result = rt.block_on(run_event_loop(
        &mut terminal,
        working_dir,
        args.agent_cmd,
        size.height,
        size.width,
    ));

    // Restore terminal.
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        Clear(ClearType::All),
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()?;

    result
}

async fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    working_dir: PathBuf,
    agent_cmd: String,
    rows: u16,
    cols: u16,
) -> anyhow::Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<AppEvent>();

    // Spawn the crossterm input reader.
    spawn_input_reader(tx.clone());

    // Spawn the tick timer (100ms).
    let tick_tx = tx.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(100));
        loop {
            interval.tick().await;
            if tick_tx.send(AppEvent::Tick).is_err() {
                break;
            }
        }
    });

    // Set up the file watcher.
    let fs_tx = tx.clone();
    let watch_dir = working_dir.clone();
    let mut _watcher =
        notify::recommended_watcher(move |res: Result<NotifyEvent, notify::Error>| {
            if let Ok(event) = res {
                match event.kind {
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => {
                        let paths: Vec<PathBuf> = event
                            .paths
                            .into_iter()
                            .filter(|p| {
                                let rel = p.strip_prefix(&watch_dir).unwrap_or(p);
                                !rel.components().any(|c| {
                                    let s = c.as_os_str().to_string_lossy();
                                    matches!(
                                        s.as_ref(),
                                        "target" | "node_modules" | ".git" | ".claude"
                                    )
                                })
                            })
                            .collect();
                        if !paths.is_empty() {
                            let _ = fs_tx.send(AppEvent::FileChanged { paths });
                        }
                    }
                    _ => {}
                }
            }
        })?;

    _watcher.watch(&working_dir, RecursiveMode::Recursive)?;

    // Create app state.
    let mut app = App::new(working_dir, agent_cmd, tx.clone(), rows, cols)?;

    // Initial draw.
    terminal.draw(|frame| ui::render(frame, &mut app))?;

    // Main event loop.
    while let Some(event) = rx.recv().await {
        app.handle_event(event)?;

        if app.should_quit {
            break;
        }

        terminal.draw(|frame| ui::render(frame, &mut app))?;
    }

    Ok(())
}
