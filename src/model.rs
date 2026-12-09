use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Semantic color slot mapped dynamically onto whichever UI theme is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccentSlot {
    #[default]
    Accent,
    Concept,
    Warn,
    Ok,
    Area,
    Session,
}

/// Static descriptor for a session provider (built-in or user-configured).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderMeta {
    /// Short lowercase identifier used in CLI flags and tab matching (e.g. `"claude"`).
    pub id: String,
    /// Display name shown in header tabs (e.g. `"Claude"`).
    pub label: String,
    /// Single-character marker rendered next to rows in the list.
    pub glyph: String,
    /// Theme-adaptive color slot.
    pub color: AccentSlot,
    /// Executable invoked to resume a session (e.g. `"claude"`).
    pub resume_program: String,
    /// Arguments passed to `resume_program`; `{id}` is replaced with the session ID.
    pub resume_args: Vec<String>,
}

impl ProviderMeta {
    /// Expands the resume command template for a given session ID.
    pub fn build_resume_command(&self, session_id: &str) -> (String, Vec<String>) {
        let args = self
            .resume_args
            .iter()
            .map(|a| a.replace("{id}", session_id))
            .collect();
        (self.resume_program.clone(), args)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LiveStatus {
    Running,
    #[default]
    Idle,
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub id: String,
    pub provider_id: String,
    pub title: String,
    pub preview: String,
    pub cwd: Option<PathBuf>,
    pub updated_at: DateTime<Utc>,
    pub status: LiveStatus,
    pub model: Option<String>,
    pub git_branch: Option<String>,
    pub source: Option<String>,
    pub step_count: Option<i64>,
}

impl Session {
    /// Returns `(program, args)` to resume this session using its provider metadata.
    pub fn resume_command(&self, meta: &ProviderMeta) -> (String, Vec<String>) {
        meta.build_resume_command(&self.id)
    }

    /// Shell-friendly display command including `cd` when `cwd` is known.
    pub fn resume_command_display(&self, meta: &ProviderMeta) -> String {
        let (prog, args) = self.resume_command(meta);
        let escaped_args: Vec<String> = args.iter().map(|a| shell_escape_str(a)).collect();
        let cmd = if escaped_args.is_empty() {
            prog
        } else {
            format!("{prog} {}", escaped_args.join(" "))
        };
        if let Some(cwd) = &self.cwd {
            format!("cd {} && {}", shell_escape(cwd), cmd)
        } else {
            cmd
        }
    }

    /// Compact display command using `~` for the home directory (for TUI display).
    pub fn resume_command_compact(&self, meta: &ProviderMeta) -> String {
        let (prog, args) = self.resume_command(meta);
        let escaped_args: Vec<String> = args.iter().map(|a| shell_escape_str(a)).collect();
        let cmd = if escaped_args.is_empty() {
            prog
        } else {
            format!("{prog} {}", escaped_args.join(" "))
        };
        if let Some(cwd) = &self.cwd {
            format!("cd {} && {}", shell_escape_str(&shorten_home(cwd)), cmd)
        } else {
            cmd
        }
    }

    pub fn short_cwd(&self) -> String {
        let Some(cwd) = &self.cwd else {
            return "—".to_string();
        };
        shorten_home(cwd)
    }

    pub fn project_name(&self) -> String {
        let Some(cwd) = &self.cwd else {
            return "—".to_string();
        };
        if let Some(home) = dirs::home_dir() {
            if cwd == &home {
                return "~".to_string();
            }
        }
        cwd.file_name()
            .and_then(|s| s.to_str())
            .map(String::from)
            .unwrap_or_else(|| shorten_home(cwd))
    }

    pub fn relative_time(&self) -> String {
        relative_time_from(self.updated_at, Utc::now())
    }

    pub fn formatted_local_time(&self) -> String {
        self.updated_at
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    }

    pub fn matches_query(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let q = query.to_lowercase();
        let cwd_str = self
            .cwd
            .as_ref()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        self.title.to_lowercase().contains(&q)
            || self.preview.to_lowercase().contains(&q)
            || self.id.to_lowercase().contains(&q)
            || self.provider_id.to_lowercase().contains(&q)
            || cwd_str.contains(&q)
            || self
                .git_branch
                .as_ref()
                .map(|b| b.to_lowercase().contains(&q))
                .unwrap_or(false)
            || self
                .model
                .as_ref()
                .map(|m| m.to_lowercase().contains(&q))
                .unwrap_or(false)
    }

    pub fn matches_dir(&self, dir: &Path) -> bool {
        let Some(cwd) = &self.cwd else {
            return false;
        };
        cwd == dir || cwd.starts_with(dir) || dir.starts_with(cwd)
    }
}

pub fn relative_time_from(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = now.signed_duration_since(then).num_seconds();
    if secs < 0 {
        return "now".to_string();
    }
    if secs < 60 {
        return format!("{secs}s");
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins}m");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h");
    }
    let days = hours / 24;
    if days < 30 {
        return format!("{days}d");
    }
    let months = days / 30;
    if months < 12 {
        return format!("{months}mo");
    }
    format!("{}y", months / 12)
}

pub fn shorten_home(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = path.strip_prefix(&home) {
            if rest.as_os_str().is_empty() {
                return "~".to_string();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

pub fn sanitize_one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shell_escape(path: &Path) -> String {
    shell_escape_str(&path.to_string_lossy())
}

fn shell_escape_str(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-~:=".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn sample_meta() -> ProviderMeta {
        ProviderMeta {
            id: "claude".into(),
            label: "Claude".into(),
            glyph: "●".into(),
            color: AccentSlot::Warn,
            resume_program: "claude".into(),
            resume_args: vec!["--resume".into(), "{id}".into()],
        }
    }

    #[test]
    fn resume_command_substitutes_id_and_escapes_paths() {
        let meta = sample_meta();
        let session = Session {
            id: "abc-123".into(),
            provider_id: "claude".into(),
            title: "Fix auth".into(),
            preview: String::new(),
            cwd: Some(PathBuf::from("/tmp/my project")),
            updated_at: Utc::now(),
            status: LiveStatus::Idle,
            model: None,
            git_branch: None,
            source: None,
            step_count: None,
        };
        assert_eq!(
            session.resume_command_display(&meta),
            "cd '/tmp/my project' && claude --resume abc-123"
        );
    }

    #[test]
    fn relative_time_formats_all_units() {
        let now = Utc::now();
        assert_eq!(relative_time_from(now + Duration::seconds(5), now), "now");
        assert_eq!(relative_time_from(now - Duration::seconds(42), now), "42s");
        assert_eq!(relative_time_from(now - Duration::minutes(7), now), "7m");
        assert_eq!(relative_time_from(now - Duration::hours(5), now), "5h");
        assert_eq!(relative_time_from(now - Duration::days(3), now), "3d");
        assert_eq!(relative_time_from(now - Duration::days(65), now), "2mo");
        assert_eq!(relative_time_from(now - Duration::days(400), now), "1y");
    }

    #[test]
    fn query_matches_across_fields() {
        let session = Session {
            id: "deadbeef".into(),
            provider_id: "codex".into(),
            title: "Refactor router".into(),
            preview: "add custom providers".into(),
            cwd: Some(PathBuf::from("/workspace/demo")),
            updated_at: Utc::now(),
            status: LiveStatus::Idle,
            model: Some("gpt-5".into()),
            git_branch: Some("feat/plugins".into()),
            source: None,
            step_count: None,
        };
        assert!(session.matches_query("router"));
        assert!(session.matches_query("custom"));
        assert!(session.matches_query("CODEX"));
        assert!(session.matches_query("feat/plugins"));
        assert!(session.matches_query("gpt-5"));
        assert!(!session.matches_query("nonexistent"));
    }
}
