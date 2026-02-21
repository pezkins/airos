Build the airos project and report any errors.

Steps:
1. Run `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" && cargo build 2>&1`
2. If the build succeeds, report success
3. If the build fails, read the failing source files, fix the errors, and rebuild
4. Repeat until the build passes cleanly
