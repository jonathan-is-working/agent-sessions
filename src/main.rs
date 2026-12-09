mod app;
mod model;
mod providers;
mod theme;
mod ui;

use anyhow::{Context, Result};
use app::{App, ExitAction};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use model::{ProviderMeta, Session};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::process::Command;
use std::time::Duration;

fn main() -> Result<()> {
    theme::load();

    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut initial_provider: Option<String> = None;
    let mut cwd_only = false;
    let mut list_mode = false;
    let mut json_mode = false;
    let mut limit: usize = 30;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "--cwd" | "-c" => cwd_only = true,
            "--list" | "-l" => list_mode = true,
            "--json" => json_mode = true,
            "--theme" | "-t" => {
                i += 1;
                let name = args.get(i).context("missing value for --theme")?;
                if let Some(idx) = theme::by_name(name) {
                    theme::preview(idx);
                } else {
                    let valid: Vec<&str> = theme::THEMES.iter().map(|t| t.name).collect();
                    anyhow::bail!("Unknown theme `{name}`. Available: {}", valid.join(", "));
                }
            }
            "--provider" | "--agent" | "-a" => {
                i += 1;
                let val = args.get(i).context("missing value for --provider")?;
                initial_provider = normalize_provider_arg(val);
            }
            "--limit" | "-n" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    limit = val.parse().unwrap_or(30);
                }
            }
            other if other.starts_with('-') => {
                anyhow::bail!("Unknown option: {other}. Run `sess --help`.");
            }
            other => {
                initial_provider = normalize_provider_arg(other);
            }
        }
        i += 1;
    }

    if list_mode || json_mode {
        let mut app = App::new(initial_provider, cwd_only);
        app.filtered_indices.truncate(limit);
        let sessions: Vec<&Session> = app
            .filtered_indices
            .iter()
            .filter_map(|&idx| app.all_sessions.get(idx))
            .collect();
        if json_mode {
            println!("{}", serde_json::to_string_pretty(&sessions)?);
        } else {
            for s in sessions {
                println!(
                    "{:<8} {:>4}  {:<22}  {}  ({})",
                    s.provider_id,
                    s.relative_time(),
                    truncate(&s.project_name(), 22),
                    truncate(&s.title, 58),
                    &s.id[..s.id.len().min(12)]
                );
            }
            if !app.warnings.is_empty() {
                eprintln!("Warnings: {}", app.warnings.join(" | "));
            }
        }
        return Ok(());
    }

    let action = run_tui(initial_provider, cwd_only)?;
    match action {
        ExitAction::Quit => Ok(()),
        ExitAction::PrintCommand(session, meta) => {
            println!("{}", session.resume_command_display(&meta));
            Ok(())
        }
        ExitAction::Resume(session, meta) => exec_resume(&session, &meta),
    }
}

fn run_tui(initial_provider: Option<String>, cwd_only: bool) -> Result<ExitAction> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = App::new(initial_provider, cwd_only);
    let result = event_loop(&mut terminal, &mut app);

    let _ = disable_raw_mode();
    let _ = terminal.backend_mut().execute(LeaveAlternateScreen);
    let _ = terminal.show_cursor();

    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<ExitAction> {
    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        if !event::poll(Duration::from_millis(200))? {
            continue;
        }

        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Ok(ExitAction::Quit);
        }

        app.status_message = None;

        // 1. Theme picker modal
        if app.theme_picker.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('T') => app.theme_cancel(),
                KeyCode::Enter => app.theme_confirm(),
                KeyCode::Down | KeyCode::Char('j') => app.theme_move(1),
                KeyCode::Up | KeyCode::Char('k') => app.theme_move(-1),
                _ => {}
            }
            continue;
        }

        // 2. Help modal
        if app.help_open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Enter => {
                    app.help_open = false;
                }
                _ => {}
            }
            continue;
        }

        // 3. Search input mode
        if app.search_mode {
            match key.code {
                KeyCode::Esc => {
                    app.search_query.clear();
                    app.search_mode = false;
                    app.apply_filters();
                }
                KeyCode::Enter => {
                    app.search_mode = false;
                }
                KeyCode::Backspace => {
                    app.search_query.pop();
                    app.apply_filters();
                }
                KeyCode::Down => app.move_down(1),
                KeyCode::Up => app.move_up(1),
                KeyCode::Char(c) => {
                    app.search_query.push(c);
                    app.apply_filters();
                }
                _ => {}
            }
            continue;
        }

        // 4. Normal mode
        match key.code {
            KeyCode::Char('q') => return Ok(ExitAction::Quit),
            KeyCode::Esc => {
                if !app.search_query.is_empty() {
                    app.search_query.clear();
                    app.apply_filters();
                } else {
                    return Ok(ExitAction::Quit);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => app.move_down(1),
            KeyCode::Up | KeyCode::Char('k') => app.move_up(1),
            KeyCode::PageDown => app.move_down(10),
            KeyCode::PageUp => app.move_up(10),
            KeyCode::Home | KeyCode::Char('g') => app.select_first(),
            KeyCode::End | KeyCode::Char('G') => app.select_last(),
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => app.next_tab(),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => app.prev_tab(),
            KeyCode::Char(c @ '1'..='9') => {
                app.select_tab((c as usize) - ('1' as usize));
            }
            KeyCode::Char('/') => {
                app.search_mode = true;
            }
            KeyCode::Char('c') => {
                app.toggle_cwd_only();
            }
            KeyCode::Char('r') => {
                app.reload();
                app.status_message = Some(format!("reloaded {} sessions", app.all_sessions.len()));
            }
            KeyCode::Char('T') => {
                app.open_theme_picker();
            }
            KeyCode::Char('?') => {
                app.help_open = true;
            }
            KeyCode::Char('p') => {
                if let Some((session, meta)) = app.selected_with_meta() {
                    return Ok(ExitAction::PrintCommand(session, meta));
                }
            }
            KeyCode::Enter => {
                if let Some((session, meta)) = app.selected_with_meta() {
                    return Ok(ExitAction::Resume(session, meta));
                }
            }
            _ => {}
        }
    }
}

fn exec_resume(session: &Session, meta: &ProviderMeta) -> Result<()> {
    let (program, args) = session.resume_command(meta);
    eprintln!("→ {}", session.resume_command_display(meta));

    let mut cmd = Command::new(&program);
    cmd.args(&args);

    if let Some(cwd) = &session.cwd {
        if cwd.is_dir() {
            cmd.current_dir(cwd);
        } else {
            eprintln!(
                "Warning: workspace {} no longer exists, launching in current directory",
                cwd.display()
            );
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        Err(err).with_context(|| format!("failed to exec `{program}`"))
    }
    #[cfg(not(unix))]
    {
        let status = cmd
            .status()
            .with_context(|| format!("failed to spawn `{program}`"))?;
        if !status.success() {
            anyhow::bail!("`{program}` exited with {status}");
        }
        Ok(())
    }
}

fn normalize_provider_arg(raw: &str) -> Option<String> {
    let lower = raw.trim().to_lowercase();
    if lower.is_empty() || lower == "all" {
        None
    } else {
        Some(lower)
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars > 1 {
        let mut t: String = taken.chars().take(max_chars - 1).collect();
        t.push('…');
        t
    } else {
        taken
    }
}

fn print_help() {
    println!(
        "sess — Minimalist Ratatui session browser for coding agents

USAGE:
    sess [OPTIONS] [PROVIDER]

OPTIONS:
    -a, --provider <ID>   Start filtered to a provider (e.g. claude, codex, agy, or custom)
    -c, --cwd             Filter sessions to the current working directory
    -t, --theme <NAME>    Override theme for this launch
    -l, --list            Print recent sessions to stdout instead of launching TUI
        --json            Output sessions as JSON
    -n, --limit <N>       Max rows for --list/--json (default: 30)
    -h, --help            Print this help

TUI KEYS:
    ↑/↓ or j/k            Navigate sessions
    Enter                 Resume selected session in its workspace
    Tab / 1–9             Switch provider tab
    /                     Search title, prompt, path, branch, model, or ID
    c                     Toggle current-directory filter
    T                     Open live theme picker (9 built-in palettes)
    r                     Reload sessions from disk
    p                     Exit and print shell resume command
    ?                     Toggle help overlay
    q / Esc               Clear filter or quit

CUSTOM PROVIDERS:
    Add extra providers without recompiling in ~/.config/sess/providers.toml"
    );
}
