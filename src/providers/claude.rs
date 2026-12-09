use crate::model::{sanitize_one_line, AccentSlot, LiveStatus, ProviderMeta, Session};
use crate::providers::Provider;
use anyhow::Result;
use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const MAX_ENRICHED_SESSIONS: usize = 80;
const TAIL_BYTES: u64 = 64 * 1024;
const HEAD_BYTES: usize = 16 * 1024;

#[derive(Default)]
pub struct ClaudeProvider {
    base_dir_override: Option<PathBuf>,
}

impl Provider for ClaudeProvider {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "claude".into(),
            label: "Claude".into(),
            glyph: "●".into(),
            color: AccentSlot::Warn,
            resume_program: "claude".into(),
            resume_args: vec!["--resume".into(), "{id}".into()],
        }
    }

    fn load_sessions(&self) -> Result<Vec<Session>> {
        let base_dir = match &self.base_dir_override {
            Some(p) => p.clone(),
            None => match dirs::home_dir() {
                Some(h) => h.join(".claude"),
                None => return Ok(Vec::new()),
            },
        };
        load_from_dir(&base_dir)
    }
}

#[derive(Deserialize)]
struct HistoryEntry {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    display: Option<String>,
    project: Option<String>,
    timestamp: Option<i64>,
}

#[derive(Deserialize)]
struct LiveSessionFile {
    pid: Option<u32>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    cwd: Option<String>,
    status: Option<String>,
    #[serde(rename = "updatedAt")]
    updated_at: Option<i64>,
}

#[derive(Default)]
struct ClaudeAccum {
    cwd: Option<PathBuf>,
    last_ts_ms: i64,
    latest_prompt: String,
    first_prompt: String,
    jsonl_path: Option<PathBuf>,
    live: bool,
    live_status_label: Option<String>,
}

pub fn load_from_dir(claude_dir: &Path) -> Result<Vec<Session>> {
    if !claude_dir.exists() {
        return Ok(Vec::new());
    }

    let mut map: HashMap<String, ClaudeAccum> = HashMap::new();

    // 1. Parse history.jsonl for fast cwd, prompt, and timestamp aggregation
    let history_path = claude_dir.join("history.jsonl");
    if let Ok(file) = File::open(&history_path) {
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let Ok(entry) = serde_json::from_str::<HistoryEntry>(&line) else {
                continue;
            };
            let Some(sid) = entry.session_id.filter(|s| !s.is_empty()) else {
                continue;
            };
            let acc = map.entry(sid).or_default();
            if let Some(proj) = entry.project.filter(|p| !p.is_empty()) {
                acc.cwd = Some(PathBuf::from(proj));
            }
            if let Some(ts) = entry.timestamp {
                if ts >= acc.last_ts_ms {
                    acc.last_ts_ms = ts;
                }
            }
            if let Some(disp) = entry.display {
                let clean = sanitize_one_line(&disp);
                if !clean.is_empty() {
                    if acc.first_prompt.is_empty() && !clean.starts_with('/') {
                        acc.first_prompt = clean.clone();
                    }
                    if !clean.starts_with('/') || acc.latest_prompt.is_empty() {
                        acc.latest_prompt = clean;
                    }
                }
            }
        }
    }

    // 2. Index projects/*/*.jsonl files by session ID (stem) and mtime
    let projects_dir = claude_dir.join("projects");
    if let Ok(proj_entries) = fs::read_dir(&projects_dir) {
        for proj_entry in proj_entries.flatten() {
            let proj_path = proj_entry.path();
            if !proj_path.is_dir() {
                continue;
            }
            let Ok(files) = fs::read_dir(&proj_path) else {
                continue;
            };
            for file_entry in files.flatten() {
                let fpath = file_entry.path();
                if fpath.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    continue;
                }
                let Some(stem) = fpath.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if stem.is_empty() {
                    continue;
                }
                let mtime_ms = file_entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);

                let acc = map.entry(stem.to_string()).or_default();
                acc.jsonl_path = Some(fpath);
                if mtime_ms > acc.last_ts_ms {
                    acc.last_ts_ms = mtime_ms;
                }
            }
        }
    }

    // 3. Detect live Claude processes via sessions/*.json
    let sessions_dir = claude_dir.join("sessions");
    if let Ok(entries) = fs::read_dir(&sessions_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(live) = serde_json::from_str::<LiveSessionFile>(&content) else {
                continue;
            };
            let Some(sid) = live.session_id.filter(|s| !s.is_empty()) else {
                continue;
            };
            let is_alive = live
                .pid
                .map(|pid| Path::new(&format!("/proc/{pid}")).exists())
                .unwrap_or(false);
            if !is_alive {
                continue;
            }
            let acc = map.entry(sid).or_default();
            acc.live = true;
            acc.live_status_label = live.status;
            if acc.cwd.is_none() {
                acc.cwd = live.cwd.map(PathBuf::from);
            }
            if let Some(ts) = live.updated_at {
                if ts > acc.last_ts_ms {
                    acc.last_ts_ms = ts;
                }
            }
        }
    }

    let mut items: Vec<(String, ClaudeAccum)> = map.into_iter().collect();
    items.sort_by(|a, b| b.1.last_ts_ms.cmp(&a.1.last_ts_ms));
    items.truncate(200);

    let mut sessions = Vec::with_capacity(items.len());
    for (idx, (id, mut acc)) in items.into_iter().enumerate() {
        let mut custom_title: Option<String> = None;
        let mut ai_title: Option<String> = None;
        let mut summary: Option<String> = None;
        let mut last_prompt: Option<String> = None;
        let mut git_branch: Option<String> = None;

        if idx < MAX_ENRICHED_SESSIONS {
            if let Some(path) = &acc.jsonl_path {
                let meta = inspect_jsonl_metadata(path, acc.cwd.is_none());
                custom_title = meta.custom_title;
                ai_title = meta.ai_title;
                summary = meta.summary;
                last_prompt = meta.last_prompt;
                git_branch = meta.git_branch;
                if acc.cwd.is_none() {
                    acc.cwd = meta.cwd;
                }
                if acc.first_prompt.is_empty() {
                    if let Some(fp) = meta.first_user_text {
                        acc.first_prompt = fp;
                    }
                }
            }
        }

        let title_raw = custom_title
            .or(ai_title)
            .or(summary)
            .or_else(|| {
                if !acc.first_prompt.is_empty() {
                    Some(acc.first_prompt.clone())
                } else if !acc.latest_prompt.is_empty() {
                    Some(acc.latest_prompt.clone())
                } else {
                    last_prompt.clone()
                }
            })
            .unwrap_or_default();

        let preview_raw = last_prompt
            .or_else(|| {
                if !acc.latest_prompt.is_empty() {
                    Some(acc.latest_prompt.clone())
                } else if !acc.first_prompt.is_empty() {
                    Some(acc.first_prompt.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        if title_raw.is_empty() && preview_raw.is_empty() && !acc.live {
            continue;
        }

        let title = if title_raw.is_empty() {
            id.clone()
        } else {
            sanitize_one_line(&title_raw)
        };
        let preview = sanitize_one_line(&preview_raw);
        let updated_at = ts_ms_to_utc(acc.last_ts_ms).unwrap_or_else(Utc::now);

        sessions.push(Session {
            id,
            provider_id: "claude".into(),
            title,
            preview,
            cwd: acc.cwd,
            updated_at,
            status: if acc.live {
                LiveStatus::Running
            } else {
                LiveStatus::Idle
            },
            model: None,
            git_branch,
            source: acc.live_status_label.map(|s| format!("live:{s}")),
            step_count: None,
        });
    }

    Ok(sessions)
}

#[derive(Default)]
struct JsonlMeta {
    custom_title: Option<String>,
    ai_title: Option<String>,
    summary: Option<String>,
    last_prompt: Option<String>,
    cwd: Option<PathBuf>,
    git_branch: Option<String>,
    first_user_text: Option<String>,
}

fn inspect_jsonl_metadata(path: &Path, need_cwd: bool) -> JsonlMeta {
    let mut meta = JsonlMeta::default();
    let Ok(mut file) = File::open(path) else {
        return meta;
    };
    let Ok(file_len) = file.metadata().map(|m| m.len()) else {
        return meta;
    };

    let tail_start = file_len.saturating_sub(TAIL_BYTES);
    if file.seek(SeekFrom::Start(tail_start)).is_ok() {
        let mut buf = Vec::new();
        if file.read_to_end(&mut buf).is_ok() {
            let text = String::from_utf8_lossy(&buf);
            let iter = text.lines().skip(usize::from(tail_start > 0));
            for line in iter {
                parse_claude_jsonl_line(line, &mut meta);
            }
        }
    }

    let need_head = (need_cwd && meta.cwd.is_none())
        || (meta.ai_title.is_none() && meta.custom_title.is_none());
    if need_head && file.seek(SeekFrom::Start(0)).is_ok() {
        let mut buf = vec![0u8; HEAD_BYTES.min(file_len as usize)];
        if let Ok(n) = file.read(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]);
            for line in text.lines() {
                parse_claude_jsonl_line(line, &mut meta);
            }
        }
    }

    meta
}

fn parse_claude_jsonl_line(line: &str, meta: &mut JsonlMeta) {
    if !line.starts_with('{') {
        return;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    if meta.cwd.is_none() {
        if let Some(cwd) = v
            .get("cwd")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            meta.cwd = Some(PathBuf::from(cwd));
        }
    }
    if meta.git_branch.is_none() {
        if let Some(br) = v
            .get("gitBranch")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            meta.git_branch = Some(br.to_string());
        }
    }

    match v.get("type").and_then(|x| x.as_str()) {
        Some("custom-title") => {
            if let Some(t) = v
                .get("customTitle")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
            {
                meta.custom_title = Some(t.to_string());
            }
        }
        Some("ai-title") => {
            if let Some(t) = v
                .get("aiTitle")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
            {
                meta.ai_title = Some(t.to_string());
            }
        }
        Some("summary") => {
            if let Some(t) = v
                .get("summary")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
            {
                meta.summary = Some(t.to_string());
            }
        }
        Some("last-prompt") => {
            if let Some(t) = v
                .get("lastPrompt")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
            {
                meta.last_prompt = Some(t.to_string());
            }
        }
        Some("user") if meta.first_user_text.is_none() => {
            if let Some(content) = v.pointer("/message/content").and_then(|x| x.as_str()) {
                let clean = sanitize_one_line(content);
                if !clean.is_empty() && !clean.starts_with("<local-command") {
                    meta.first_user_text = Some(clean);
                }
            }
        }
        _ => {}
    }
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
    fn merges_history_and_project_jsonl_ai_title() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("history.jsonl"),
            r#"{"sessionId":"sess-1","display":"fix login bug","project":"/tmp/app","timestamp":1765000000000}"#,
        )
        .unwrap();

        let proj = dir.path().join("projects/-tmp-app");
        fs::create_dir_all(&proj).unwrap();
        fs::write(
            proj.join("sess-1.jsonl"),
            concat!(
                "{\"type\":\"user\",\"cwd\":\"/tmp/app\",\"gitBranch\":\"main\",\"message\":{\"content\":\"fix login bug\"}}\n",
                "{\"type\":\"ai-title\",\"aiTitle\":\"Fix OAuth login flow\"}\n",
                "{\"type\":\"last-prompt\",\"lastPrompt\":\"add regression test\"}\n",
            ),
        )
        .unwrap();

        let sessions = load_from_dir(dir.path()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].title, "Fix OAuth login flow");
        assert_eq!(sessions[0].preview, "add regression test");
        assert_eq!(sessions[0].cwd, Some(PathBuf::from("/tmp/app")));
        assert_eq!(sessions[0].git_branch.as_deref(), Some("main"));
    }
}
