use crate::model::{sanitize_one_line, AccentSlot, LiveStatus, ProviderMeta, Session};
use crate::providers::Provider;
use anyhow::{Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Default)]
pub struct CodexProvider {
    base_dir_override: Option<PathBuf>,
}

impl Provider for CodexProvider {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "codex".into(),
            label: "Codex".into(),
            glyph: "■".into(),
            color: AccentSlot::Ok,
            resume_program: "codex".into(),
            resume_args: vec!["resume".into(), "{id}".into()],
        }
    }

    fn load_sessions(&self) -> Result<Vec<Session>> {
        let base_dir = match &self.base_dir_override {
            Some(p) => p.clone(),
            None => match dirs::home_dir() {
                Some(h) => h.join(".codex"),
                None => return Ok(Vec::new()),
            },
        };
        load_from_dir(&base_dir)
    }
}

#[derive(Deserialize)]
struct SessionIndexEntry {
    id: String,
    thread_name: Option<String>,
}

pub fn load_from_dir(codex_dir: &Path) -> Result<Vec<Session>> {
    let db_path = codex_dir.join("state_5.sqlite");
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let index_names = read_session_index(&codex_dir.join("session_index.jsonl"));

    let conn = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("opening {}", db_path.display()))?;
    let _ = conn.busy_timeout(Duration::from_millis(250));

    let mut stmt = conn.prepare(
        "SELECT id, name, title, first_user_message, preview, cwd,
                COALESCE(updated_at_ms, updated_at * 1000) AS ts_ms,
                model, git_branch, source
         FROM threads
         WHERE archived = 0
           AND attached_thread_parent_id IS NULL
           AND source NOT LIKE '{%'
         ORDER BY ts_ms DESC
         LIMIT 200",
    )?;

    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1).unwrap_or(None),
            row.get::<_, String>(2).unwrap_or_default(),
            row.get::<_, String>(3).unwrap_or_default(),
            row.get::<_, String>(4).unwrap_or_default(),
            row.get::<_, String>(5).unwrap_or_default(),
            row.get::<_, i64>(6).unwrap_or(0),
            row.get::<_, Option<String>>(7).unwrap_or(None),
            row.get::<_, Option<String>>(8).unwrap_or(None),
            row.get::<_, String>(9).unwrap_or_default(),
        ))
    })?;

    let mut sessions = Vec::new();
    for row in rows.flatten() {
        let (id, db_name, db_title, first_msg, db_preview, cwd, ts_ms, model, git_branch, source) =
            row;

        let index_name = index_names.get(&id).cloned();
        let title_raw = db_name
            .filter(|s| !s.trim().is_empty())
            .or(index_name)
            .or_else(|| (!db_title.trim().is_empty()).then_some(db_title.clone()))
            .or_else(|| (!first_msg.trim().is_empty()).then_some(first_msg.clone()))
            .unwrap_or_else(|| id.clone());

        let preview_raw = if !db_preview.trim().is_empty() {
            db_preview
        } else if !first_msg.trim().is_empty() {
            first_msg
        } else {
            db_title
        };

        let title = sanitize_one_line(&title_raw);
        let preview = sanitize_one_line(&preview_raw);
        let updated_at = ts_ms_to_utc(ts_ms).unwrap_or_else(Utc::now);

        sessions.push(Session {
            id,
            provider_id: "codex".into(),
            title,
            preview,
            cwd: (!cwd.is_empty()).then(|| PathBuf::from(cwd)),
            updated_at,
            status: LiveStatus::Idle,
            model: model.filter(|s| !s.is_empty()),
            git_branch: git_branch.filter(|s| !s.is_empty()),
            source: (!source.is_empty()).then_some(source),
            step_count: None,
        });
    }

    Ok(sessions)
}

fn read_session_index(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(file) = File::open(path) else {
        return map;
    };
    let reader = BufReader::new(file);
    for line in reader.lines().map_while(Result::ok) {
        if let Ok(entry) = serde_json::from_str::<SessionIndexEntry>(&line) {
            if let Some(name) = entry.thread_name.filter(|s| !s.trim().is_empty()) {
                map.insert(entry.id, name);
            }
        }
    }
    map
}

fn ts_ms_to_utc(ms: i64) -> Option<DateTime<Utc>> {
    if ms <= 0 {
        return None;
    }
    Utc.timestamp_millis_opt(ms).single()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_threads_and_skips_subagents_and_archived() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("state_5.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE threads (
                id TEXT PRIMARY KEY,
                name TEXT,
                title TEXT NOT NULL DEFAULT '',
                first_user_message TEXT NOT NULL DEFAULT '',
                preview TEXT NOT NULL DEFAULT '',
                cwd TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL DEFAULT 0,
                updated_at_ms INTEGER,
                model TEXT,
                git_branch TEXT,
                source TEXT NOT NULL DEFAULT 'cli',
                archived INTEGER NOT NULL DEFAULT 0,
                attached_thread_parent_id TEXT
            );
            INSERT INTO threads VALUES
              ('t-1', 'Build REST API', 'build api', 'build api', 'preview text', '/tmp/api', 1765000000, 1765000000000, 'gpt-5', 'main', 'cli', 0, NULL),
              ('t-2', 'Archived', 'old', '', '', '/tmp/old', 1764000000, NULL, NULL, NULL, 'cli', 1, NULL),
              ('t-3', 'Subagent', 'sub', '', '', '/tmp/api', 1765000100, NULL, NULL, NULL, '{\"subagent\":{}}', 0, NULL);",
        )
        .unwrap();

        let sessions = load_from_dir(dir.path()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "t-1");
        assert_eq!(sessions[0].title, "Build REST API");
        assert_eq!(sessions[0].model.as_deref(), Some("gpt-5"));
        assert_eq!(sessions[0].git_branch.as_deref(), Some("main"));
    }
}
