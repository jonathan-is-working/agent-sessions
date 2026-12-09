//! User-defined providers loaded from `~/.config/sess/providers.toml`.
//!
//! Supports two zero-code adapters so any local CLI agent can be plugged in:
//! - `kind = "json_dir"`: scans `*.json` files in a directory with configurable field paths.
//! - `kind = "command"`: executes a command that prints a JSON array of sessions to stdout.

use crate::model::{sanitize_one_line, AccentSlot, LiveStatus, ProviderMeta, Session};
use crate::providers::Provider;
use anyhow::{bail, Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Deserialize)]
struct ProvidersConfigFile {
    #[serde(default)]
    providers: Vec<CustomProviderSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CustomProviderSpec {
    pub id: String,
    pub label: Option<String>,
    #[serde(default = "default_glyph")]
    pub glyph: String,
    #[serde(default)]
    pub color: AccentSlot,
    /// Command and arguments to resume a session, e.g. `["my-agent", "--resume", "{id}"]`.
    pub resume: Vec<String>,
    /// Adapter type: `"json_dir"` or `"command"`.
    pub kind: String,

    // --- `json_dir` fields ---
    pub dir: Option<String>,
    #[serde(default = "default_id_field")]
    pub id_field: String,
    #[serde(default = "default_title_field")]
    pub title_field: String,
    pub preview_field: Option<String>,
    #[serde(default = "default_cwd_field")]
    pub cwd_field: String,
    #[serde(default = "default_updated_at_field")]
    pub updated_at_field: String,
    pub model_field: Option<String>,
    pub branch_field: Option<String>,

    // --- `command` fields ---
    pub command: Option<Vec<String>>,
}

fn default_glyph() -> String {
    "◇".into()
}
fn default_id_field() -> String {
    "id".into()
}
fn default_title_field() -> String {
    "title".into()
}
fn default_cwd_field() -> String {
    "cwd".into()
}
fn default_updated_at_field() -> String {
    "updated_at".into()
}

pub struct CustomProvider {
    spec: CustomProviderSpec,
}

impl CustomProvider {
    pub fn new(spec: CustomProviderSpec) -> Result<Self> {
        if spec.id.trim().is_empty() {
            bail!("custom provider `id` must not be empty");
        }
        if spec.resume.is_empty() {
            bail!(
                "custom provider `{}` must specify `resume` command",
                spec.id
            );
        }
        match spec.kind.as_str() {
            "json_dir" if spec.dir.is_none() => {
                bail!("custom provider `{}` (json_dir) requires `dir`", spec.id);
            }
            "command" if spec.command.as_ref().is_none_or(|c| c.is_empty()) => {
                bail!("custom provider `{}` (command) requires `command`", spec.id);
            }
            "json_dir" | "command" => {}
            other => {
                bail!(
                    "custom provider `{}` has unknown kind `{other}` (expected `json_dir` or `command`)",
                    spec.id
                );
            }
        }
        Ok(Self { spec })
    }
}

impl Provider for CustomProvider {
    fn meta(&self) -> ProviderMeta {
        let label = self
            .spec
            .label
            .clone()
            .unwrap_or_else(|| capitalize(&self.spec.id));
        ProviderMeta {
            id: self.spec.id.clone(),
            label,
            glyph: self.spec.glyph.clone(),
            color: self.spec.color,
            resume_program: self.spec.resume[0].clone(),
            resume_args: self.spec.resume[1..].to_vec(),
        }
    }

    fn load_sessions(&self) -> Result<Vec<Session>> {
        match self.spec.kind.as_str() {
            "json_dir" => self.load_json_dir(),
            "command" => self.load_command(),
            _ => Ok(Vec::new()),
        }
    }
}

impl CustomProvider {
    fn load_json_dir(&self) -> Result<Vec<Session>> {
        let Some(raw_dir) = &self.spec.dir else {
            return Ok(Vec::new());
        };
        let dir = expand_path(raw_dir);
        if !dir.is_dir() {
            return Ok(Vec::new());
        }

        let mut sessions = Vec::new();
        for entry in fs::read_dir(&dir)?.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&content) else {
                continue;
            };

            let id = lookup_str(&val, &self.spec.id_field)
                .or_else(|| path.file_stem().and_then(|s| s.to_str()).map(String::from))
                .unwrap_or_default();
            if id.is_empty() {
                continue;
            }

            let title_raw = lookup_str(&val, &self.spec.title_field).unwrap_or_else(|| id.clone());
            let preview_raw = self
                .spec
                .preview_field
                .as_deref()
                .and_then(|f| lookup_str(&val, f))
                .unwrap_or_default();
            let cwd = lookup_str(&val, &self.spec.cwd_field).map(PathBuf::from);
            let updated_at = lookup_timestamp(&val, &self.spec.updated_at_field)
                .or_else(|| file_mtime(&path))
                .unwrap_or_else(Utc::now);
            let model = self
                .spec
                .model_field
                .as_deref()
                .and_then(|f| lookup_str(&val, f));
            let git_branch = self
                .spec
                .branch_field
                .as_deref()
                .and_then(|f| lookup_str(&val, f));

            sessions.push(Session {
                id,
                provider_id: self.spec.id.clone(),
                title: sanitize_one_line(&title_raw),
                preview: sanitize_one_line(&preview_raw),
                cwd,
                updated_at,
                status: LiveStatus::Idle,
                model,
                git_branch,
                source: None,
                step_count: None,
            });
        }

        sessions.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        Ok(sessions)
    }

    fn load_command(&self) -> Result<Vec<Session>> {
        let Some(cmd_vec) = &self.spec.command else {
            return Ok(Vec::new());
        };
        let output = Command::new(&cmd_vec[0])
            .args(&cmd_vec[1..])
            .output()
            .with_context(|| format!("running custom provider command `{}`", cmd_vec[0]))?;
        if !output.status.success() {
            bail!("command `{}` exited with {}", cmd_vec[0], output.status);
        }

        #[derive(Deserialize)]
        struct CommandSession {
            id: String,
            title: Option<String>,
            preview: Option<String>,
            cwd: Option<String>,
            updated_at: Option<Value>,
            status: Option<LiveStatus>,
            model: Option<String>,
            git_branch: Option<String>,
            source: Option<String>,
            step_count: Option<i64>,
        }

        let parsed: Vec<CommandSession> = serde_json::from_slice(&output.stdout)
            .with_context(|| format!("parsing JSON output of `{}`", cmd_vec[0]))?;

        let sessions = parsed
            .into_iter()
            .filter(|s| !s.id.is_empty())
            .map(|s| {
                let updated_at = s
                    .updated_at
                    .as_ref()
                    .and_then(parse_timestamp_value)
                    .unwrap_or_else(Utc::now);
                let title = s
                    .title
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| s.id.clone());
                Session {
                    id: s.id,
                    provider_id: self.spec.id.clone(),
                    title: sanitize_one_line(&title),
                    preview: sanitize_one_line(&s.preview.unwrap_or_default()),
                    cwd: s.cwd.filter(|c| !c.is_empty()).map(PathBuf::from),
                    updated_at,
                    status: s.status.unwrap_or(LiveStatus::Idle),
                    model: s.model.filter(|m| !m.is_empty()),
                    git_branch: s.git_branch.filter(|b| !b.is_empty()),
                    source: s.source.filter(|x| !x.is_empty()),
                    step_count: s.step_count,
                }
            })
            .collect();

        Ok(sessions)
    }
}

pub fn load_configured_providers() -> Result<Vec<Box<dyn Provider>>> {
    let Some(path) = config_path() else {
        return Ok(Vec::new());
    };
    load_from_toml_path(&path)
}

pub fn load_from_toml_path(path: &Path) -> Result<Vec<Box<dyn Provider>>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content =
        fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let cfg: ProvidersConfigFile =
        toml::from_str(&content).with_context(|| format!("parsing {}", path.display()))?;

    let mut out: Vec<Box<dyn Provider>> = Vec::with_capacity(cfg.providers.len());
    for spec in cfg.providers {
        out.push(Box::new(CustomProvider::new(spec)?));
    }
    Ok(out)
}

fn config_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SESS_PROVIDERS_CONFIG") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    dirs::config_dir().map(|c| c.join("sess/providers.toml"))
}

fn expand_path(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(raw)
}

/// Supports dot-separated paths (e.g. `"meta.cwd"`) or JSON pointers (`"/meta/cwd"`).
fn lookup_value<'a>(val: &'a Value, path: &str) -> Option<&'a Value> {
    if path.starts_with('/') {
        return val.pointer(path);
    }
    let mut cur = val;
    for part in path.split('.') {
        cur = cur.get(part)?;
    }
    Some(cur)
}

fn lookup_str(val: &Value, path: &str) -> Option<String> {
    lookup_value(val, path)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn lookup_timestamp(val: &Value, path: &str) -> Option<DateTime<Utc>> {
    lookup_value(val, path).and_then(parse_timestamp_value)
}

fn parse_timestamp_value(v: &Value) -> Option<DateTime<Utc>> {
    if let Some(n) = v.as_i64() {
        if n > 10_000_000_000 {
            return Utc.timestamp_millis_opt(n).single();
        }
        if n > 0 {
            return Utc.timestamp_opt(n, 0).single();
        }
    }
    if let Some(s) = v.as_str() {
        let normalized = s.trim().replacen(' ', "T", 1);
        if let Ok(dt) = DateTime::parse_from_rfc3339(&normalized) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    None
}

fn file_mtime(path: &Path) -> Option<DateTime<Utc>> {
    let mtime = fs::metadata(path).ok()?.modified().ok()?;
    let dur = mtime.duration_since(std::time::UNIX_EPOCH).ok()?;
    Utc.timestamp_opt(dur.as_secs() as i64, 0).single()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_json_dir_custom_provider_from_toml() {
        let dir = tempdir().unwrap();
        let chats = dir.path().join("chats");
        fs::create_dir_all(&chats).unwrap();
        fs::write(
            chats.join("chat-42.json"),
            r#"{"id":"chat-42","title":"Ship v1","cwd":"/tmp/demo","updated_at":1765000000,"meta":{"summary":"final review"}}"#,
        )
        .unwrap();

        let toml_path = dir.path().join("providers.toml");
        fs::write(
            &toml_path,
            format!(
                r#"
[[providers]]
id = "custom"
label = "Custom"
glyph = "◇"
color = "area"
kind = "json_dir"
dir = "{}"
preview_field = "meta.summary"
resume = ["my-cli", "--resume", "{{id}}"]
"#,
                chats.display()
            ),
        )
        .unwrap();

        let providers = load_from_toml_path(&toml_path).unwrap();
        assert_eq!(providers.len(), 1);
        let meta = providers[0].meta();
        assert_eq!(meta.id, "custom");
        assert_eq!(
            meta.build_resume_command("chat-42"),
            ("my-cli".into(), vec!["--resume".into(), "chat-42".into()])
        );

        let sessions = providers[0].load_sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].title, "Ship v1");
        assert_eq!(sessions[0].preview, "final review");
        assert_eq!(sessions[0].cwd, Some(PathBuf::from("/tmp/demo")));
    }

    #[test]
    fn loads_command_custom_provider_from_toml() {
        let dir = tempdir().unwrap();
        let toml_path = dir.path().join("providers.toml");
        fs::write(
            &toml_path,
            r#"
[[providers]]
id = "scripted"
kind = "command"
command = ["printf", "[{\"id\":\"s1\",\"title\":\"From script\",\"cwd\":\"/tmp\",\"updated_at\":1765000000}]"]
resume = ["agent-cli", "resume", "{id}"]
"#,
        )
        .unwrap();

        let providers = load_from_toml_path(&toml_path).unwrap();
        assert_eq!(providers.len(), 1);
        let sessions = providers[0].load_sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "s1");
        assert_eq!(sessions[0].title, "From script");
    }
}
