# airos — Claude Code-Centric Terminal Multiplexer

## What This Is
A Rust TUI that lets you run multiple Claude Code agent sessions in a single window with a persistent shell, file tree sidebar, and built-in file viewer with git diff highlighting.

## Build & Run
```bash
# Cargo may not be in PATH — use the full toolchain path if needed:
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"

cargo build                              # Dev build
cargo build --release                    # Optimized build (LTO + strip)
cargo install --path . --force           # Install binary to ~/.cargo/bin
cargo run -- ~/myproject                 # Run with a project dir
cargo run                                # Run with interactive dir picker
cargo run -- . --agent-cmd bash          # Use bash instead of claude
```

## Tech Stack
- **Rust 2021** with `tokio` async runtime (multi-thread)
- **ratatui 0.30** + **crossterm 0.29** (event-stream) — TUI rendering + mouse support
- **portable-pty 0.9** — real pseudo-terminals per session
- **vt100 0.16** — ANSI escape sequence parsing (vim, htop, claude render correctly)
- **notify 8.0** — filesystem change detection
- **clap 4** (derive) — CLI argument parsing
- **thiserror 2** + **anyhow 1** — error handling

## Architecture

### Event System
Single `mpsc::unbounded_channel::<AppEvent>` — all events funnel through one loop:
- `Input(Event)` — keyboard, mouse, resize (from async crossterm EventStream)
- `PtyOutput { session_id, data }` — terminal output from agents/shell
- `PtyExited { session_id }` — process exit notification
- `FileChanged { paths }` — filesystem notifications (filtered, no target/node_modules/.git/.claude)
- `Tick` — 100ms animation timer for fade effects
- `SpawnAgent { name }` / `SendToAgent { session_id, data }` — agent lifecycle
- `Quit`

### Critical Rules
1. **PTY readers MUST use `std::thread`** — blocking I/O cannot run in tokio tasks
2. **vt100 parser size must match PTY size** — always resize both together via `session.resize(rows, cols)`
3. **Layout math must use ratatui's Layout::split()** — never compute PTY dimensions manually. Use the same constraints as the render function (see `compute_layout()`)
4. **Panic hook must restore terminal** — disable raw mode + mouse capture + leave alternate screen before printing panic
5. **Alternate screen cleanup** — `Clear(ClearType::All)` before `LeaveAlternateScreen` to prevent old sessions from bleeding through

### Input Modes (vim-style)
| Mode | Color | Purpose |
|------|-------|---------|
| INSERT | Green | Keystrokes forwarded to focused PTY |
| NORMAL | Cyan | Navigation shortcuts, no PTY input |
| PROMPT | Yellow | Agent creation wizard (4 steps) |
| VIEWER | Magenta | File viewer overlay |

### Focus Panes
`Focus::Agent` | `Focus::Shell` | `Focus::FileTree` — determines which pane receives input in INSERT mode and which has highlighted borders.

## Project Layout
```
src/
├── main.rs                 # Entry point, CLI args, panic hook, event loop, file watcher
├── app.rs                  # App struct, event dispatch, session lifecycle, key handling
├── error.rs                # AirosError enum (thiserror)
├── startup.rs              # DirPicker — interactive directory picker (reused by wizard)
├── file_viewer.rs          # FileViewer — file loading, git diff parsing, word wrap
├── events/
│   ├── mod.rs              # AppEvent enum
│   ├── input.rs            # Async crossterm input reader
│   └── pty_reader.rs       # Blocking PTY output reader (std::thread)
├── pty/
│   ├── mod.rs
│   ├── session.rs          # AgentSession (Claude Code instances)
│   └── shell.rs            # ShellSession (persistent shell)
├── file_tree/
│   ├── mod.rs
│   ├── tree.rs             # FileTree + TreeNode (flat-list, expand/collapse)
│   └── highlight.rs        # ChangeTracker (file modification fade-out)
└── ui/
    ├── mod.rs              # Root render() function, layout, status bar
    ├── terminal_pane.rs    # vt100 Screen → ratatui bridge (color/attribute conversion)
    ├── tabs.rs             # TabBar widget (agent tabs with status dots)
    ├── modal.rs            # AgentWizardModal (4-step creation flow)
    ├── file_tree.rs        # FileTreeWidget (sidebar with change highlighting)
    └── file_viewer.rs      # FileViewerOverlay (diff display, word wrap)
```

## Key Patterns

### Adding a new key binding
1. Determine which mode handles it (handle_normal_key / handle_insert_key / handle_viewer_key / handle_prompt_key in `app.rs`)
2. Add the `KeyCode` match arm in the appropriate handler
3. Update the status bar hints in `ui/mod.rs` → `render_status_bar()`
4. Update the hint bar in the relevant overlay if applicable

### Adding a new UI overlay
Follow the FileViewer pattern:
1. Create data struct in `src/` (e.g., `file_viewer.rs`) with state + methods
2. Add `Option<YourOverlay>` field to `App`
3. Add a new `InputMode` variant if it needs its own key handling
4. Create widget in `src/ui/` implementing `ratatui::widgets::Widget`
5. Render it last in `ui/mod.rs::render()` (overlays render after base layout)

### Adding a new PTY session type
Follow AgentSession pattern in `pty/session.rs`:
1. Create struct with `master`, `writer`, `parser`, `id` fields
2. Use `portable_pty::native_pty_system()` to create PTY pair
3. Set `TERM=xterm-256color` in command builder
4. Spawn blocking reader thread via `events::pty_reader::spawn_pty_reader()`
5. Reader sends `AppEvent::PtyOutput` / `AppEvent::PtyExited` through the channel

### Rendering a terminal (vt100 → ratatui)
Use `TerminalPane::new(session.screen()).show_cursor(bool)` — it handles all color/attribute conversion from vt100's `Screen` to ratatui's `Buffer`.

## Conventions
- `thiserror` for library errors, `anyhow` for propagation in main/app
- `TERM=xterm-256color` in all PTY environments
- Skip dirs in file tree: `target`, `node_modules`, `.git`, `.claude`, `__pycache__`, `.venv`, `dist`, `build`
- File tree sidebar width: 25 columns (`FILE_TREE_WIDTH` constant)
- Agent/shell split: 70% / Min(3) with 1-row tab bar
- Tick interval: 100ms
- File change highlight: orange color, fades over 3 seconds
- Agent context files saved to `.airos/agents/<name>.md`

## Common Issues
- **Cargo not in PATH**: Use `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"` before cargo commands
- **Shell cursor past border**: PTY size doesn't match rendered pane size → check `compute_layout()` uses same constraints as `render()`
- **Old sessions visible on scroll**: Missing `Clear(ClearType::All)` before `LeaveAlternateScreen`
- **Can't enter INSERT mode**: Check that `i` key handler in `handle_normal_key()` goes directly to `InputMode::Insert` without being intercepted by focus-specific logic (only `Enter` should interact with FileTree)
