//! Curated minimalist TUI color palettes with live preview and persistence.

use crate::model::AccentSlot;
use anyhow::Result;
use ratatui::style::Color;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Theme {
    pub name: &'static str,
    pub label: &'static str,
    pub light: bool,
    pub bg: &'static str,
    pub panel: &'static str,
    pub sel: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub faint: &'static str,
    pub accent: &'static str,
    pub due: &'static str,
    pub warn: &'static str,
    pub ok: &'static str,
    pub area: &'static str,
    pub session: &'static str,
    pub concept: &'static str,
}

const fn kanso(
    name: &'static str,
    label: &'static str,
    bg: &'static str,
    panel: &'static str,
) -> Theme {
    Theme {
        name,
        label,
        light: false,
        bg,
        panel,
        sel: "#393B44",
        text: "#C5C9C7",
        muted: "#909398",
        faint: "#5C6066",
        accent: "#938AA9",
        due: "#c4746e",
        warn: "#c4b28a",
        ok: "#8a9a7b",
        area: "#c4746e",
        session: "#6A9589",
        concept: "#658594",
    }
}

pub const THEMES: &[Theme] = &[
    kanso("kanso-zen", "Kansō zen · black", "#000000", "#16191e"),
    kanso("kanso-ink", "Kansō ink", "#14171d", "#22262D"),
    kanso("kanso-mist", "Kansō mist", "#22262d", "#2a2c35"),
    Theme {
        name: "kanso-pearl",
        label: "Kansō pearl · light",
        light: true,
        bg: "#f2f1ef",
        panel: "#e2e1df",
        sel: "#d2d1cd",
        text: "#22262d",
        muted: "#6d6d69",
        faint: "#9f9f99",
        accent: "#624c83",
        due: "#c84053",
        warn: "#836f4a",
        ok: "#6f894e",
        area: "#b35b79",
        session: "#597b75",
        concept: "#4d699b",
    },
    Theme {
        name: "tokyonight-night",
        label: "Tokyo Night",
        light: false,
        bg: "#1a1b26",
        panel: "#292e42",
        sel: "#283457",
        text: "#c0caf5",
        muted: "#565f89",
        faint: "#3b4261",
        accent: "#bb9af7",
        due: "#db4b4b",
        warn: "#e0af68",
        ok: "#9ece6a",
        area: "#ff9e64",
        session: "#73daca",
        concept: "#7aa2f7",
    },
    Theme {
        name: "tokyonight-moon",
        label: "Tokyo Night moon",
        light: false,
        bg: "#222436",
        panel: "#2f334d",
        sel: "#2d3f76",
        text: "#c8d3f5",
        muted: "#636da6",
        faint: "#3b4261",
        accent: "#c099ff",
        due: "#c53b53",
        warn: "#ffc777",
        ok: "#c3e88d",
        area: "#ff966c",
        session: "#4fd6be",
        concept: "#82aaff",
    },
    Theme {
        name: "astrodark",
        label: "Astro dark",
        light: false,
        bg: "#1a1d23",
        panel: "#1e222a",
        sel: "#26343f",
        text: "#adb0bb",
        muted: "#696c76",
        faint: "#3a3e47",
        accent: "#dd97f1",
        due: "#f8747e",
        warn: "#d09214",
        ok: "#87c05f",
        area: "#dfab25",
        session: "#4ac2b8",
        concept: "#5eb7ff",
    },
    Theme {
        name: "eldritch",
        label: "Eldritch",
        light: false,
        bg: "#212337",
        panel: "#292e42",
        sel: "#3b4261",
        text: "#ebfafa",
        muted: "#7081d0",
        faint: "#4a5279",
        accent: "#a48cf2",
        due: "#f16c75",
        warn: "#f7c67f",
        ok: "#37f499",
        area: "#f16c75",
        session: "#04d1f9",
        concept: "#f265b5",
    },
    Theme {
        name: "morta",
        label: "Morta",
        light: false,
        bg: "#1b1c29",
        panel: "#292b3e",
        sel: "#2f3555",
        text: "#d2dafd",
        muted: "#8086a3",
        faint: "#606980",
        accent: "#bc95f9",
        due: "#f7678c",
        warn: "#e0af68",
        ok: "#9ece6a",
        area: "#f7678c",
        session: "#2ac3de",
        concept: "#7aa2f7",
    },
];

static CURRENT: AtomicUsize = AtomicUsize::new(1); // Default: kanso-ink

pub fn current() -> &'static Theme {
    &THEMES[CURRENT.load(Ordering::Relaxed).min(THEMES.len() - 1)]
}

pub fn index() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

pub fn by_name(name: &str) -> Option<usize> {
    THEMES.iter().position(|t| t.name == name)
}

fn config_theme_path() -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var("SESS_THEME_FILE") {
        if !override_path.is_empty() {
            return Some(PathBuf::from(override_path));
        }
    }
    dirs::config_dir().map(|c| c.join("sess/theme.json"))
}

fn read_theme_name(path: &PathBuf) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["name"].as_str().map(String::from))
}

/// Loads the persisted theme from `~/.config/sess/theme.json` (or `$SESS_THEME_FILE`).
pub fn load() {
    let name = config_theme_path().and_then(|p| read_theme_name(&p));
    if let Some(i) = name.as_deref().and_then(by_name) {
        CURRENT.store(i, Ordering::Relaxed);
    }
}

pub fn preview(i: usize) {
    CURRENT.store(i.min(THEMES.len() - 1), Ordering::Relaxed);
}

pub fn save(i: usize) -> Result<()> {
    let i = i.min(THEMES.len() - 1);
    CURRENT.store(i, Ordering::Relaxed);
    if let Some(path) = config_theme_path() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&THEMES[i])?;
        std::fs::write(path, json)?;
    }
    Ok(())
}

pub fn rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    (p(0), p(2), p(4))
}

pub fn tc(hex: &str) -> Color {
    let (r, g, b) = rgb(hex);
    Color::Rgb(r, g, b)
}

pub fn mix(a: &str, b: &str, t: f32) -> Color {
    let (a, b) = (rgb(a), rgb(b));
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

pub fn slot_color(slot: AccentSlot) -> Color {
    match slot {
        AccentSlot::Accent => accent(),
        AccentSlot::Concept => concept(),
        AccentSlot::Warn => warn(),
        AccentSlot::Ok => ok(),
        AccentSlot::Area => area_col(),
        AccentSlot::Session => session_col(),
    }
}

pub fn bg() -> Color {
    tc(current().bg)
}

pub fn surface() -> Color {
    let t = current();
    mix(t.bg, t.panel, 0.6)
}

pub fn line() -> Color {
    let t = current();
    mix(t.panel, t.faint, 0.75)
}

pub fn sel_bg() -> Color {
    tc(current().sel)
}

pub fn text() -> Color {
    tc(current().text)
}

pub fn muted() -> Color {
    tc(current().muted)
}

pub fn faint() -> Color {
    tc(current().faint)
}

pub fn accent() -> Color {
    tc(current().accent)
}

pub fn due() -> Color {
    tc(current().due)
}

pub fn warn() -> Color {
    tc(current().warn)
}

pub fn ok() -> Color {
    tc(current().ok)
}

pub fn session_col() -> Color {
    tc(current().session)
}

pub fn concept() -> Color {
    tc(current().concept)
}

pub fn area_col() -> Color {
    tc(current().area)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_mixes_colors() {
        assert_eq!(rgb("#1a1b26"), (0x1a, 0x1b, 0x26));
        assert_eq!(mix("#000000", "#ffffff", 0.5), Color::Rgb(128, 128, 128));
    }

    #[test]
    fn resolves_builtin_themes_by_name() {
        assert!(by_name("kanso-zen").is_some());
        assert!(by_name("kanso-pearl").is_some());
        assert!(by_name("tokyonight-night").is_some());
        assert!(by_name("does-not-exist").is_none());
    }
}
