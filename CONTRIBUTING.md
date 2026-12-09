# Contributing to agent-sessions

Thank you for contributing! This project is intentionally small, fast, and easy to extend with new coding-agent providers.

## Local Verification

Run these checks before opening a pull request (all four run in CI):

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Tests must pass from a clean checkout without relying on any personal files in `$HOME`.

## Adding a Built-In Provider

1. Create `src/providers/<name>.rs` implementing the `Provider` trait (`meta(&self) -> ProviderMeta` and `load_sessions(&self) -> Result<Vec<Session>>`).
2. Expose a testable `load_from_dir(path: &Path)` helper and add unit tests using `tempfile::tempdir()`.
3. Register the provider in `ProviderRegistry::default_registry()` inside `src/providers/mod.rs`.

## Architectural Invariants

- **Provider-agnostic UI**: `src/app.rs` and `src/ui.rs` must never hardcode provider names or fixed tab counts. Tabs, glyphs, colors, and resume commands are driven solely by `ProviderMeta`.
- **Read-only local storage**: Always open third-party SQLite databases with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX` and a short busy timeout so running agents are never locked.
- **No external runtime dependencies**: SQLite is statically bundled via `rusqlite` (`bundled`), so `cargo install --path .` works out of the box.
- **Personal or experimental agents belong in config**: Use `~/.config/sess/providers.toml` (see `examples/providers.toml`) rather than hardcoding private tools into the binary.

## Reporting Bugs

Please open an issue with:
- Your OS, terminal emulator, and Rust version (`rustc --version`).
- Which provider(s) are involved and the output of `sess --list` or `sess --json` (redacting any private paths or prompts).

## License

By contributing, you agree that your contributions are licensed under the project's terms (MIT OR Apache-2.0).
