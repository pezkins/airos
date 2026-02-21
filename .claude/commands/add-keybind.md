Add a new keyboard shortcut to airos.

The user will describe what key and what action. Follow this process:

1. Read `src/app.rs` to understand the current key handling structure
2. Determine which input mode the keybind belongs to:
   - NORMAL mode → `handle_normal_key()` — navigation shortcuts
   - INSERT mode → `handle_insert_key()` — rare, most keys go to PTY
   - VIEWER mode → `handle_viewer_key()` — file viewer controls
   - PROMPT mode → `handle_prompt_key()` — wizard input
3. Add the `KeyCode` match arm in the correct handler
4. Update the status bar hints in `src/ui/mod.rs` → `render_status_bar()` if the key should be shown
5. Update any overlay hint bars (viewer hint bar in `src/ui/file_viewer.rs`, etc.)
6. Update the README.md keybind tables
7. Build to verify: `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" && cargo build`
