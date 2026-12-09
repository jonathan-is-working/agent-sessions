<div align="center">

# 🧭 agent-sessions (`sess`)

**One minimalist terminal UI to browse, search, and resume all your coding-agent sessions.**  
_Extensible Ratatui launcher for Claude Code, Codex CLI, Antigravity CLI, and any custom agent._

[![CI](https://img.shields.io/github/actions/workflow/status/jonathan-is-working/agent-sessions/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/jonathan-is-working/agent-sessions/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Ratatui](https://img.shields.io/badge/Ratatui-0.29-7aa2f7?style=for-the-badge)](https://ratatui.rs/)
[![License](https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-blue?style=for-the-badge)](#-license)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen?style=for-the-badge)](CONTRIBUTING.md)

<p align="center">
  <a href="#-preview">Preview</a> •
  <a href="#-features">Features</a> •
  <a href="#-quick-start">Quick Start</a> •
  <a href="#-custom-providers">Custom Providers</a> •
  <a href="#%EF%B8%8F-commands">Commands</a> •
  <a href="#-contributing">Contributing</a> •
  <a href="#-license">License</a>
</p>

</div>

---

## 🖼️ Preview

<div align="center">
  <img src="assets/screenshots/tui-dark.png" alt="agent-sessions TUI — Tokyo Night dark theme" width="840" />
  <br /><br />
  <table>
    <tr>
      <td align="center"><img src="assets/screenshots/tui-light.png" alt="Kansō Pearl light theme" width="410" /><br /><sub><b>Kansō Pearl (Light)</b></sub></td>
      <td align="center"><img src="assets/screenshots/tui-themes.png" alt="Live theme picker" width="410" /><br /><sub><b>Live Theme Picker (T)</b></sub></td>
    </tr>
  </table>
</div>

---

## ✨ Features

- **Unified session hub** — Aggregates recent sessions from Claude Code, Codex CLI, and Antigravity CLI in one place.
- **Instant workspace resume** — Press `Enter` to switch into the session's original directory and `exec` the right CLI.
- **Live search and filters** — Filter by provider tab, current directory, title, prompt, git branch, model, or session ID.
- **Pluggable provider architecture** — Implement one Rust `Provider` trait or declare custom agents in `providers.toml`.
- **9 built-in themes** — Press `T` for a live-preview palette switcher across dark and light themes.

---

## 🚀 Quick Start

**Prerequisites:** Rust toolchain (`cargo` / `rustc`). SQLite is bundled statically.

```sh
git clone https://github.com/jonathan-is-working/agent-sessions.git
cd agent-sessions
cargo install --path .
sess
```

---

## 🔌 Custom Providers

Plug in any personal or third-party CLI agent without recompiling by creating `~/.config/sess/providers.toml` (see [examples/providers.toml](examples/providers.toml)):

```toml
[[providers]]
id = "my-agent"
label = "MyAgent"
glyph = "◇"
color = "area"
kind = "json_dir"
dir = "~/.local/state/my-agent/chats"
resume = ["my-agent", "--resume", "{id}"]
```

Both `json_dir` (scans `*.json` session files) and `command` (runs any script printing a JSON array) adapters are supported out of the box.

---

## ⌨️ Commands

| Command | Description |
| :--- | :--- |
| `sess` | Launch the interactive TUI across all providers |
| `sess claude` | Open directly on a specific provider tab (`agy`, `claude`, `codex`, or custom ID) |
| `sess --cwd` | Show only sessions matching the current working directory |
| `sess --theme <name>` | Override the active theme for a single launch |
| `sess --list` | Print recent sessions as a compact table to stdout |
| `sess --json` | Output discovered sessions as JSON |

**Keybindings:** `↑↓ / j k` navigate · `Enter` resume · `Tab / 1–9` provider tab · `/` search · `c` cwd filter · `T` theme picker · `p` print resume command · `r` reload · `?` help · `q` quit.

---

## 🤝 Contributing

Issues and pull requests are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for local checks, provider trait guidelines, and architecture invariants.

---

## 📜 License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

<div align="center">
  <sub>Built with Rust and Ratatui.</sub>
</div>
