Plan and implement a new feature for airos.

Process:
1. Enter plan mode to design the approach before writing code
2. Explore the relevant parts of the codebase to understand existing patterns
3. Identify which files need to be modified and what new files (if any) are needed
4. Consider how the feature interacts with:
   - The event system (`src/events/mod.rs` — does it need a new `AppEvent` variant?)
   - Input modes (`src/app.rs` — does it need new key bindings or a new mode?)
   - The UI (`src/ui/` — does it need a new widget or overlay?)
   - PTY sessions (`src/pty/` — does it need a new session type?)
   - The file tree (`src/file_tree/` — does it affect file display?)
5. Write the plan and get approval
6. Implement following the established patterns in the codebase
7. Build and verify: `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" && cargo build`
8. Update README.md if the feature is user-facing
9. Update CLAUDE.md if the feature changes architecture or conventions
