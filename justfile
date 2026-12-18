# vibedeck - project commands. `just` lists them, `just <recipe>` runs one.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Keep the home directory out of binaries (panic messages, debug info).
export RUSTFLAGS := "--remap-path-prefix=" + env("HOME") + "=~"
export CFLAGS := "-ffile-prefix-map=" + env("HOME") + "=~"

# List all commands
default:
    @just --list --unsorted

# One-time setup after cloning: git hooks and dependencies (system packages: see README.md)
setup:
    git config core.hooksPath .githooks
    npm --prefix ui install
    command -v cargo-tauri >/dev/null || cargo install --locked tauri-cli
    @command -v gitleaks >/dev/null || echo "install gitleaks for the secret scans"

# Build the UI and the app for development
build: ui
    cargo build --workspace --features vibedeck/custom-protocol

# Build the Debian package (target/release/bundle/deb)
release:
    cargo tauri build

# Run the app with a live-reloading UI
run:
    cargo tauri dev

# Build the web UI
ui:
    npm --prefix ui run build

# Run all tests
test: ui
    cargo test --workspace

# Measure which lines the tests cover
coverage: ui
    command -v cargo-llvm-cov >/dev/null || cargo install --locked cargo-llvm-cov
    mkdir -p target/coverage
    # The remapped home directory would end up in the report.
    RUSTFLAGS= cargo llvm-cov --workspace --lcov --output-path target/coverage/lcov.info

# Drive the real app through its main features in a headless session
selftest: build
    scripts/selftest.sh

# Format all code (the pre-commit hook does this too)
format:
    cargo fmt --all
    npm --prefix ui run format

# Check formatting, lints and UI types
lint: ui
    cargo fmt --all --check
    npm --prefix ui run format:check
    cargo clippy --workspace --all-targets -- -D warnings
    npm --prefix ui run check

# Take screenshots of every view, light and dark, with made-up data (ui/.screenshots)
screenshots:
    node ui/scripts/screenshots.mjs

# Install the built Debian package (asks for the password)
install-deb:
    sudo apt install --reinstall "$(ls -t ./target/release/bundle/deb/*.deb | head -n 1)"

# Remove all build artifacts
clean:
    cargo clean
    rm -rf ui/dist ui/.screenshots

# Print the version of the current commit
version:
    @scripts/version.sh

# Scan the whole git history for secrets and email addresses
secrets:
    gitleaks git --redact --log-opts=--all .
