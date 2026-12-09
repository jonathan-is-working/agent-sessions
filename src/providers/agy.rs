use crate::model::{sanitize_one_line, AccentSlot, LiveStatus, ProviderMeta, Session};
use crate::providers::Provider;
use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Default)]
pub struct AgyProvider {
    base_dir_override: Option<PathBuf>,
}

impl Provider for AgyProvider {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "agy".into(),
            label: "Agy".into(),
            glyph: "◆".into(),
            color: AccentSlot::Concept,
            resume_program: "agy".into(),
            resume_args: vec!["--resume".into(), "{id}".into()],
        }
    }

    fn load_sessions(&self) -> Result<Vec<Session>> {
        let base_dir = match &self.base_dir_override {
            Some(p) => p.clone(),
            None => match dirs::home_dir() {
                Some(h) => h.join(".gemini/antigravity-cli"),
                None => return Ok(Vec::new()),
            },
        };
        load_from_dir(&base_dir)
    }
}

pub fn load_from_dir(base_dir: &Path) -> Result<Vec<Session>> {
    let db_path = base_dir.join("conversation_summaries.db");
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let conn = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("opening {}", db_path.display()))?;
    let _ = conn.busy_timeout(Duration::from_millis(250));

    let annotations_dir = base_dir.join("annotations");

    let mut stmt = conn.prepare(
        "SELECT conversation_id, title, preview, step_count, last_modified_time,
                workspace_uris, status, source
         FROM conversation_summaries
         WHERE parent_conversation_id = '' AND nesting_depth = 0
         ORDER BY last_modified_time DESC
         LIMIT 200",
    )?;

    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1).unwrap_or_default(),
            row.get::<_, String>(2).unwrap_or_default(),
            row.get::<_, i64>(3).unwrap_or(0),
            row.get::<_, String>(4).unwrap_or_default(),
            row.get::<_, String>(5).unwrap_or_default(),
            row.get::<_, String>(6).unwrap_or_default(),
            row.get::<_, String>(7).unwrap_or_default(),
        ))
    })?;

    let mut sessions = Vec::new();
    for row in rows.flatten() {
        let (id, raw_title, raw_preview, step_count, raw_time, workspace_uris, status_str, source) =
            row;

        let ann = read_annotation(&annotations_dir, &id);
        if ann.archived {
            continue;
        }

        let title_candidate = if !ann.title.is_empty() {
            ann.title
        } else if !raw_title.trim().is_empty() {
            raw_title
        } else if !raw_preview.trim().is_empty() {
            raw_preview.clone()
        } else {
            id.clone()
        };

        let title = sanitize_one_line(&title_candidate);
        let preview = sanitize_one_line(&raw_preview);
        let cwd = parse_first_workspace_uri(&workspace_uris);
        let updated_at = parse_agy_timestamp(&raw_time).unwrap_or_else(Utc::now);
        let status = if status_str == "CASCADE_RUN_STATUS_RUNNING" {
            LiveStatus::Running
        } else {
            LiveStatus::Idle
        };

        sessions.push(Session {
            id,
            provider_id: "agy".into(),
            title,
            preview,
            cwd,
            updated_at,
            status,
            model: None,
            git_branch: None,
            source: (!source.is_empty()).then_some(source),
            step_count: (step_count > 0).then_some(step_count),
        });
    }

    Ok(sessions)
}

#[derive(Default)]
struct Annotation {
    title: String,
    archived: bool,
}

fn read_annotation(dir: &Path, id: &str) -> Annotation {
    let path = dir.join(format!("{id}.pbtxt"));
    let Ok(content) = fs::read_to_string(path) else {
        return Annotation::default();
    };
    let mut ann = Annotation::default();
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("title:") {
            let rest = rest.trim();
            if let Ok(parsed) = serde_json::from_str::<String>(rest) {
                ann.title = parsed;
            } else {
                ann.title = rest.trim_matches('"').to_string();
            }
        } else if line == "archived:true" || line == "archived: true" {
            ann.archived = true;
        }
    }
    ann
}

fn parse_first_workspace_uri(raw: &str) -> Option<PathBuf> {
    let uris: Vec<String> = serde_json::from_str(raw).ok()?;
    let first = uris.into_iter().find(|u| !u.is_empty())?;
    let stripped = first.strip_prefix("file://").unwrap_or(&first);
    let decoded = percent_decode(stripped);
    (!decoded.is_empty()).then(|| PathBuf::from(decoded))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_agy_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let normalized = s.replacen(' ', "T", 1);
    if let Ok(dt) = DateTime::parse_from_rfc3339(&normalized) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f") {
        return Some(naive.and_utc());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_conversations_skips_archived_and_decodes_workspace() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("conversation_summaries.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                preview TEXT NOT NULL DEFAULT '',
                step_count INTEGER NOT NULL DEFAULT 0,
                last_modified_time TEXT NOT NULL,
                workspace_uris TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT '',
                parent_conversation_id TEXT NOT NULL DEFAULT '',
                nesting_depth INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO conversation_summaries VALUES
              ('id-1', 'Active task', 'initial prompt', 12, '2026-12-08 10:00:00+00:00', '[\"file:///tmp/my%20repo\"]', 'CASCADE_RUN_STATUS_RUNNING', '', '', 0),
              ('id-2', 'Archived task', 'old', 4, '2026-12-07 10:00:00+00:00', '[\"file:///tmp/old\"]', 'CASCADE_RUN_STATUS_IDLE', '', '', 0),
              ('id-3', 'Subagent', 'child', 2, '2026-12-08 11:00:00+00:00', '[]', '', '', 'id-1', 1);",
        )
        .unwrap();

        let ann_dir = dir.path().join("annotations");
        fs::create_dir_all(&ann_dir).unwrap();
        fs::write(ann_dir.join("id-2.pbtxt"), "archived: true\n").unwrap();

        let sessions = load_from_dir(dir.path()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "id-1");
        assert_eq!(sessions[0].cwd, Some(PathBuf::from("/tmp/my repo")));
        assert_eq!(sessions[0].status, LiveStatus::Running);
        assert_eq!(sessions[0].step_count, Some(12));
    }
}
