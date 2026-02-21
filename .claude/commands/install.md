Build and install the airos binary so it can be run from anywhere.

Steps:
1. Run `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" && cargo install --path . --force 2>&1`
2. If the install succeeds, confirm the binary is available
3. If it fails, diagnose and fix the issue
