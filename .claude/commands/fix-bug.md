Diagnose and fix a bug in airos.

Process:
1. Read the user's bug description carefully
2. Identify which component is likely affected:
   - **Input not working** → check key handlers in `src/app.rs` (handle_normal_key, handle_insert_key, etc.)
   - **Display/rendering issues** → check `src/ui/` widgets and the render pipeline in `src/ui/mod.rs`
   - **PTY/terminal issues** → check `src/pty/session.rs` or `src/pty/shell.rs`, also `compute_layout()` for sizing
   - **File tree issues** → check `src/file_tree/tree.rs` and `src/ui/file_tree.rs`
   - **File viewer issues** → check `src/file_viewer.rs` and `src/ui/file_viewer.rs`
   - **Crash/panic** → check panic hook in `src/main.rs`, look for unwrap() calls
3. Read the relevant source files
4. Identify the root cause
5. Apply the minimal fix
6. Build to verify: `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" && cargo build`
7. Explain what caused the bug and how the fix works
