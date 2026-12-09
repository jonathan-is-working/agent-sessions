use crate::app::{App, ProviderFilter};
use crate::model::{shorten_home, AccentSlot, LiveStatus};
use crate::theme::{
    self, accent, bg, concept, due, faint, line, muted, ok, sel_bg, session_col, slot_color,
    surface, tc, text, warn,
};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, HighlightSpacing, List, ListItem, Padding, Paragraph, Wrap,
};
use ratatui::Frame;

pub fn render(frame: &mut Frame, app: &mut App) {
    // Full-bleed theme canvas
    frame.render_widget(
        Block::new().style(Style::new().bg(bg()).fg(text())),
        frame.area(),
    );

    let [head, body_outer, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(10),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    // 1-cell window margin around body
    let body = Rect {
        x: body_outer.x + 1,
        y: body_outer.y + 1,
        width: body_outer.width.saturating_sub(2),
        height: body_outer.height.saturating_sub(1),
    };

    draw_header(frame, app, head);
    draw_body(frame, app, body);
    draw_footer(frame, app, foot);

    if app.help_open {
        draw_help(frame, app.providers.len());
    }
    if app.theme_picker.is_some() {
        draw_theme_picker(frame, app);
    }
}

/// Quiet rounded panel on elevated surface with title breaking the frame on `bg()`.
fn panel(title: &str, subtitle: Option<&str>, focused: bool) -> Block<'static> {
    let mut spans = vec![Span::styled(
        format!(" {title} "),
        Style::new()
            .fg(if focused { accent() } else { text() })
            .bg(bg())
            .add_modifier(Modifier::BOLD),
    )];
    if let Some(sub) = subtitle.filter(|s| !s.is_empty()) {
        spans.push(Span::styled(
            format!("{sub} "),
            Style::new().fg(muted()).bg(bg()),
        ));
    }

    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(
            Style::new()
                .fg(if focused { accent() } else { line() })
                .bg(bg()),
        )
        .style(Style::new().bg(surface()).fg(text()))
        .padding(Padding::horizontal(1))
        .title(Line::from(spans))
}

fn sel_style() -> Style {
    Style::new().bg(sel_bg()).add_modifier(Modifier::BOLD)
}

fn row_marker(selected: bool, focused: bool) -> Span<'static> {
    if selected && focused {
        Span::styled("▌ ", Style::new().fg(accent()))
    } else {
        Span::raw("  ")
    }
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let bar = Style::new().bg(surface());
    let mut spans = vec![
        Span::styled(" ◆ ", bar.fg(accent())),
        Span::styled("Sessions   ", bar.fg(text()).add_modifier(Modifier::BOLD)),
    ];

    let active_idx = app.active_tab_index();

    // Tab 1: All
    let all_label = " 1 All ";
    if active_idx == 0 {
        spans.push(Span::styled(
            all_label,
            Style::new()
                .fg(bg())
                .bg(accent())
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        spans.push(Span::styled(all_label, bar.fg(muted())));
        let count = app.count_for_filter(&ProviderFilter::All);
        if area.width >= 96 && count > 0 {
            spans.push(Span::styled(format!("{count} "), bar.fg(faint())));
        }
    }
    spans.push(Span::styled(" ", bar));

    // Dynamic tabs: 2..N for every registered provider
    for (idx, provider) in app.providers.iter().enumerate() {
        let tab_num = idx + 2;
        let label = if tab_num <= 9 {
            format!(" {tab_num} {} ", provider.label)
        } else {
            format!(" {} ", provider.label)
        };
        if active_idx == idx + 1 {
            spans.push(Span::styled(
                label,
                Style::new()
                    .fg(bg())
                    .bg(accent())
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(label, bar.fg(muted())));
            let count = app.count_for_filter(&ProviderFilter::Provider(provider.id.clone()));
            if area.width >= 96 && count > 0 {
                spans.push(Span::styled(format!("{count} "), bar.fg(faint())));
            }
        }
        spans.push(Span::styled(" ", bar));
    }

    let mut right_spans: Vec<Span> = Vec::new();
    if app.cwd_only {
        right_spans.push(Span::styled(
            format!(" cwd: {} ", shorten_home(&app.current_dir)),
            Style::new()
                .fg(bg())
                .bg(warn())
                .add_modifier(Modifier::BOLD),
        ));
        right_spans.push(Span::styled("  ", bar));
    }
    let live = app.live_count();
    if live > 0 {
        right_spans.push(Span::styled(format!("● {live} live  "), bar.fg(ok())));
    }
    right_spans.push(Span::styled(
        format!("{} ", theme::current().name),
        bar.fg(faint()),
    ));

    let left_w: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    let right_w: usize = right_spans.iter().map(|s| s.content.chars().count()).sum();
    let pad = (area.width as usize).saturating_sub(left_w + right_w);
    spans.push(Span::styled(" ".repeat(pad), bar));
    spans.extend(right_spans);

    frame.render_widget(Paragraph::new(Line::from(spans)).style(bar), area);
}

fn draw_body(frame: &mut Frame, app: &mut App, area: Rect) {
    let wide = area.width >= 96;
    let panes = Layout::default()
        .direction(if wide {
            Direction::Horizontal
        } else {
            Direction::Vertical
        })
        .spacing(1)
        .constraints(if wide {
            [Constraint::Percentage(62), Constraint::Percentage(38)]
        } else {
            [Constraint::Percentage(58), Constraint::Percentage(42)]
        })
        .split(area);

    draw_left_column(frame, app, panes[0]);
    draw_right_column(frame, app, panes[1]);
}

fn draw_left_column(frame: &mut Frame, app: &mut App, area: Rect) {
    let [search_area, list_area] = Layout::vertical([Constraint::Length(3), Constraint::Min(6)])
        .spacing(1)
        .areas(area);

    draw_search(frame, app, search_area);
    draw_sessions_list(frame, app, list_area);
}

fn draw_search(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel("Search", None, app.search_mode);
    let inner_w = area.width.saturating_sub(4) as usize;

    let line = if app.search_mode {
        Line::from(vec![
            Span::styled("⌕ ", Style::new().fg(accent())),
            Span::styled(&app.search_query, Style::new().fg(text())),
            Span::styled("█", Style::new().fg(accent())),
        ])
    } else if !app.search_query.is_empty() {
        let hint = "Esc clear";
        let used = 2 + app.search_query.chars().count() + hint.len();
        let pad = inner_w.saturating_sub(used);
        Line::from(vec![
            Span::styled("⌕ ", Style::new().fg(accent())),
            Span::styled(&app.search_query, Style::new().fg(text())),
            Span::raw(" ".repeat(pad)),
            Span::styled(hint, Style::new().fg(faint())),
        ])
    } else {
        Line::from(vec![
            Span::styled("⌕ ", Style::new().fg(faint())),
            Span::styled("/ to filter sessions", Style::new().fg(faint())),
        ])
    };

    frame.render_widget(Paragraph::new(line).block(block), area);
}

fn draw_sessions_list(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused = !app.search_mode && !app.help_open && app.theme_picker.is_none();
    let count = app.filtered_indices.len();
    let live = app.live_count();
    let sub = if live > 0 {
        format!("{count} · {live} live")
    } else {
        format!("{count}")
    };

    let block = panel("Sessions", Some(&sub), focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.filtered_indices.is_empty() {
        let empty = Paragraph::new(Line::from(Span::styled(
            "No matching sessions.",
            Style::new().fg(muted()),
        )));
        frame.render_widget(empty, inner);
        return;
    }

    let row_w = inner.width.saturating_sub(2) as usize;
    let show_proj = row_w >= 46;
    let proj_w = if show_proj { 16 } else { 0 };
    let age_w = 5;
    let tag_w = app
        .providers
        .iter()
        .map(|p| p.id.chars().count())
        .max()
        .unwrap_or(6)
        .clamp(4, 8);
    let agent_col_w = 2 + tag_w + 1;
    let fixed = agent_col_w + age_w + if show_proj { proj_w + 2 } else { 0 };
    let title_w = row_w.saturating_sub(fixed).max(8);

    let selected_row = app.list_state.selected();
    let items: Vec<ListItem> = app
        .filtered_indices
        .iter()
        .enumerate()
        .filter_map(|(row_idx, &idx)| app.all_sessions.get(idx).map(|s| (row_idx, s)))
        .map(|(row_idx, s)| {
            let meta = app.provider_meta(&s.provider_id);
            let p_color = slot_color(meta.map(|m| m.color).unwrap_or(AccentSlot::Accent));
            let p_glyph = meta.map(|m| m.glyph.as_str()).unwrap_or("◇");

            let (glyph, glyph_col) = if s.status == LiveStatus::Running {
                ("●", ok())
            } else {
                (p_glyph, p_color)
            };

            let tag = fit_width(&s.provider_id, tag_w);
            let title = fit_width(&s.title, title_w);
            let title_pad = title_w.saturating_sub(title.chars().count());

            let mut spans = vec![
                row_marker(selected_row == Some(row_idx), focused),
                Span::styled(format!("{glyph} "), Style::new().fg(glyph_col)),
                Span::styled(format!("{tag:<tag_w$} "), Style::new().fg(p_color)),
                Span::styled(title, Style::new().fg(text())),
                Span::raw(" ".repeat(title_pad)),
            ];

            if show_proj {
                let proj = fit_width(&s.project_name(), proj_w);
                spans.push(Span::raw("  "));
                spans.push(Span::styled(
                    format!("{proj:>proj_w$}"),
                    Style::new().fg(muted()),
                ));
            }

            spans.push(Span::styled(
                format!("{:>age_w$}", s.relative_time()),
                Style::new().fg(faint()),
            ));

            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(sel_style())
        .highlight_spacing(HighlightSpacing::Never);

    frame.render_stateful_widget(list, inner, &mut app.list_state);
}

fn draw_right_column(frame: &mut Frame, app: &App, area: Rect) {
    let constraints = if area.height >= 20 {
        [
            Constraint::Length(11),
            Constraint::Min(5),
            Constraint::Length(5),
        ]
    } else {
        [
            Constraint::Min(6),
            Constraint::Min(3),
            Constraint::Length(3),
        ]
    };
    let [meta_area, preview_area, cmd_area] = Layout::vertical(constraints).spacing(1).areas(area);

    let Some(s) = app.selected_session() else {
        let block = panel("Session", None, false);
        frame.render_widget(
            Paragraph::new(Span::styled("—", Style::new().fg(faint()))).block(block),
            area,
        );
        return;
    };

    let meta = app.provider_meta(&s.provider_id);
    let p_color = slot_color(meta.map(|m| m.color).unwrap_or(AccentSlot::Accent));

    // 1. Metadata card
    let mut meta_lines: Vec<Line> = Vec::new();
    let mut badges = vec![Span::styled(
        format!(" {} ", s.provider_id),
        Style::new()
            .fg(bg())
            .bg(p_color)
            .add_modifier(Modifier::BOLD),
    )];
    if s.status == LiveStatus::Running {
        badges.push(Span::raw("  "));
        badges.push(Span::styled(
            "● running",
            Style::new().fg(ok()).add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(src) = &s.source {
        badges.push(Span::styled(format!("  {src}"), Style::new().fg(muted())));
    }
    meta_lines.push(Line::from(badges));
    meta_lines.push(Line::from(""));

    meta_lines.push(Line::from(Span::styled(
        &s.title,
        Style::new().fg(text()).add_modifier(Modifier::BOLD),
    )));
    meta_lines.push(Line::from(""));

    let cwd_exists = s.cwd.as_ref().map(|p| p.exists()).unwrap_or(true);
    let mut dir_spans = vec![
        Span::styled("dir      ", Style::new().fg(faint())),
        Span::styled(
            s.short_cwd(),
            Style::new().fg(if cwd_exists { concept() } else { due() }),
        ),
    ];
    if !cwd_exists {
        dir_spans.push(Span::styled(" (missing)", Style::new().fg(due())));
    }
    meta_lines.push(Line::from(dir_spans));

    meta_lines.push(Line::from(vec![
        Span::styled("updated  ", Style::new().fg(faint())),
        Span::styled(s.formatted_local_time(), Style::new().fg(text())),
        Span::styled(
            format!("  ({} ago)", s.relative_time()),
            Style::new().fg(muted()),
        ),
    ]));

    meta_lines.push(Line::from(vec![
        Span::styled("id       ", Style::new().fg(faint())),
        Span::styled(&s.id, Style::new().fg(muted())),
    ]));

    let mut extras: Vec<Span> = Vec::new();
    if let Some(model) = &s.model {
        extras.push(Span::styled("model    ", Style::new().fg(faint())));
        extras.push(Span::styled(model.clone(), Style::new().fg(accent())));
    }
    if let Some(branch) = &s.git_branch {
        if !extras.is_empty() {
            extras.push(Span::styled("   ", Style::new()));
        } else {
            extras.push(Span::styled("branch   ", Style::new().fg(faint())));
        }
        extras.push(Span::styled(
            format!("⎇ {branch}"),
            Style::new().fg(session_col()),
        ));
    }
    if let Some(steps) = s.step_count {
        if extras.is_empty() {
            extras.push(Span::styled("steps    ", Style::new().fg(faint())));
            extras.push(Span::styled(steps.to_string(), Style::new().fg(muted())));
        }
    }
    if !extras.is_empty() {
        meta_lines.push(Line::from(extras));
    }

    frame.render_widget(
        Paragraph::new(meta_lines)
            .block(panel("Session", None, false))
            .wrap(Wrap { trim: false }),
        meta_area,
    );

    // 2. Preview card
    let preview_text = if !s.preview.is_empty() && s.preview != s.title {
        Span::styled(&s.preview, Style::new().fg(muted()))
    } else {
        Span::styled("—", Style::new().fg(faint()))
    };
    frame.render_widget(
        Paragraph::new(Line::from(preview_text))
            .block(panel("Last prompt", None, false))
            .wrap(Wrap { trim: false }),
        preview_area,
    );

    // 3. Resume command card
    let cmd_display = meta
        .map(|m| s.resume_command_compact(m))
        .unwrap_or_else(|| "—".to_string());
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            cmd_display,
            Style::new().fg(warn()),
        )))
        .block(panel("Resume", Some("Enter"), false))
        .wrap(Wrap { trim: false }),
        cmd_area,
    );
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let bar = Style::new().bg(surface());

    let (mode_label, mode_col) = if app.theme_picker.is_some() {
        (" THEME ", session_col())
    } else if app.help_open {
        (" HELP ", warn())
    } else if app.search_mode {
        (" SEARCH ", ok())
    } else {
        (" NORMAL ", accent())
    };

    let mut spans = vec![Span::styled(
        mode_label,
        Style::new()
            .fg(bg())
            .bg(mode_col)
            .add_modifier(Modifier::BOLD),
    )];

    if let Some(msg) = &app.status_message {
        spans.push(Span::styled(format!("  {msg}"), bar.fg(text())));
    } else if !app.warnings.is_empty() {
        spans.push(Span::styled(
            format!("  ⚠ {}", app.warnings.join(" · ")),
            bar.fg(due()),
        ));
    } else {
        spans.push(Span::styled(
            format!("  {} sessions", app.filtered_indices.len()),
            bar.fg(muted()),
        ));
    }

    let right_spans = vec![
        Span::styled("T", bar.fg(accent()).add_modifier(Modifier::BOLD)),
        Span::styled(" theme   ", bar.fg(muted())),
        Span::styled("c", bar.fg(accent()).add_modifier(Modifier::BOLD)),
        Span::styled(" cwd   ", bar.fg(muted())),
        Span::styled("Enter", bar.fg(accent()).add_modifier(Modifier::BOLD)),
        Span::styled(" resume   ", bar.fg(muted())),
        Span::styled(" ? help ", Style::new().fg(text()).bg(sel_bg())),
    ];

    let left_w: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    let right_w: usize = right_spans.iter().map(|s| s.content.chars().count()).sum();
    let pad = (area.width as usize).saturating_sub(left_w + right_w);
    spans.push(Span::styled(" ".repeat(pad), bar));
    spans.extend(right_spans);

    frame.render_widget(Paragraph::new(Line::from(spans)).style(bar), area);
}

fn draw_theme_picker(frame: &mut Frame, app: &mut App) {
    let Some(picker) = &mut app.theme_picker else {
        return;
    };
    let themes = theme::THEMES;
    let area = centered(frame.area(), 54, themes.len() as u16 + 5);
    frame.render_widget(Clear, area);

    let block = panel("Theme", Some("live preview"), true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [list_a, hint_a] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(2)]).areas(inner);

    let selected_idx = picker.state.selected();
    let items: Vec<ListItem> = themes
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let sw = |hex: &str| Span::styled("■", Style::new().fg(tc(hex)).bg(tc(t.bg)));
            ListItem::new(Line::from(vec![
                row_marker(selected_idx == Some(i), true),
                Span::styled(format!("{:<24}", t.label), Style::new().fg(text())),
                Span::styled(" ", Style::new().bg(tc(t.bg))),
                sw(t.accent),
                sw(t.area),
                sw(t.ok),
                sw(t.warn),
                sw(t.concept),
                sw(t.text),
                Span::styled(" ", Style::new().bg(tc(t.bg))),
            ]))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(sel_style())
        .highlight_spacing(HighlightSpacing::Never);

    frame.render_stateful_widget(list, list_a, &mut picker.state);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "j/k preview · Enter apply · Esc cancel",
            Style::new().fg(muted()),
        ))),
        hint_a,
    );
}

fn draw_help(frame: &mut Frame, provider_count: usize) {
    let max_tab = (1 + provider_count).min(9);
    let tab_hint = format!("Tab / 1–{max_tab}");
    let area = centered(frame.area(), 58, 17);
    frame.render_widget(Clear, area);

    let rows: Vec<(&str, &str)> = vec![
        ("↑↓ / j k", "Move selection"),
        ("g / G", "First / last session"),
        ("Enter", "Resume selected session in its workspace"),
        (&tab_hint, "Switch provider tab"),
        ("/", "Search title, prompt, path, branch, model, ID"),
        ("c", "Toggle current working directory filter"),
        ("p", "Exit and print shell resume command"),
        ("r", "Reload sessions from disk"),
        ("T", "Open theme picker (~/.config/sess/theme.json)"),
        ("?", "Toggle this help"),
        ("q / Esc", "Clear filter or quit"),
    ];

    let lines: Vec<Line> = rows
        .iter()
        .map(|(k, desc)| {
            Line::from(vec![
                Span::styled(
                    format!("{k:<12}"),
                    Style::new().fg(accent()).add_modifier(Modifier::BOLD),
                ),
                Span::styled(*desc, Style::new().fg(text())),
            ])
        })
        .collect();

    let p = Paragraph::new(lines)
        .block(panel("Keys", Some("Esc to close"), true))
        .wrap(Wrap { trim: false });
    frame.render_widget(p, area);
}

fn centered(area: Rect, max_w: u16, max_h: u16) -> Rect {
    let w = max_w.min(area.width.saturating_sub(4));
    let h = max_h.min(area.height.saturating_sub(2));
    Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 2,
        width: w,
        height: h,
    }
}

fn fit_width(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProviderMeta, Session};
    use crate::providers::LoadReport;
    use chrono::Utc;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn sample_app() -> App {
        let meta = ProviderMeta {
            id: "claude".into(),
            label: "Claude".into(),
            glyph: "●".into(),
            color: AccentSlot::Warn,
            resume_program: "claude".into(),
            resume_args: vec!["--resume".into(), "{id}".into()],
        };
        let mut map = HashMap::new();
        map.insert(meta.id.clone(), meta.clone());

        let report = LoadReport {
            providers: vec![meta],
            provider_map: map,
            sessions: vec![Session {
                id: "abcd-1234".into(),
                provider_id: "claude".into(),
                title: "Add custom providers".into(),
                preview: "load ~/.config/sess/providers.toml".into(),
                cwd: Some(PathBuf::from("/tmp/agent-sessions")),
                updated_at: Utc::now(),
                status: LiveStatus::Running,
                model: Some("sonnet".into()),
                git_branch: Some("main".into()),
                source: Some("live:busy".into()),
                step_count: None,
            }],
            warnings: Vec::new(),
        };
        App::from_report(report, None, false)
    }

    #[test]
    fn renders_normal_search_theme_and_help_without_panicking() {
        let mut app = sample_app();
        let mut term = Terminal::new(TestBackend::new(110, 32)).unwrap();

        term.draw(|f| render(f, &mut app)).unwrap();

        app.search_mode = true;
        app.search_query = "custom".into();
        term.draw(|f| render(f, &mut app)).unwrap();
        app.search_mode = false;

        app.open_theme_picker();
        term.draw(|f| render(f, &mut app)).unwrap();
        app.theme_cancel();

        app.help_open = true;
        term.draw(|f| render(f, &mut app)).unwrap();
    }
}
