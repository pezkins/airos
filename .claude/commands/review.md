Review the current state of the airos codebase for issues.

Check for:
1. **Dead code** — unused imports, functions, structs (run `cargo build 2>&1` and check warnings)
2. **Consistency** — do all key handlers follow the same pattern? Are all modes handled in the status bar?
3. **PTY sizing** — does `compute_layout()` use the same constraints as `ui/mod.rs::render()`?
4. **Missing error handling** — any `.unwrap()` calls that could panic?
5. **Terminal cleanup** — does the panic hook restore raw mode, mouse capture, and alternate screen?
6. **README accuracy** — do the documented keybinds match the actual implementation in `app.rs`?
7. **CLAUDE.md accuracy** — does the project layout and conventions section match reality?

Report findings with file paths and line numbers.
