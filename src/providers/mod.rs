//! Extensible session provider registry.
//!
//! To add a new built-in provider:
//! 1. Create `src/providers/<name>.rs` implementing [`Provider`].
//! 2. Register it in [`ProviderRegistry::default_registry`].
//!
//! Users can also plug in external or personal providers without recompiling
//! via `~/.config/sess/providers.toml` (see `examples/providers.toml`).

pub mod agy;
pub mod claude;
pub mod codex;
pub mod custom;

use crate::model::{ProviderMeta, Session};
use anyhow::Result;
use std::collections::HashMap;

/// Interface implemented by every session source.
pub trait Provider: Send + Sync {
    /// Static metadata used by the TUI tabs, row badges, and resume launcher.
    fn meta(&self) -> ProviderMeta;

    /// Loads sessions from local storage in read-only mode.
    fn load_sessions(&self) -> Result<Vec<Session>>;
}

#[derive(Debug, Default)]
pub struct LoadReport {
    pub providers: Vec<ProviderMeta>,
    pub provider_map: HashMap<String, ProviderMeta>,
    pub sessions: Vec<Session>,
    pub warnings: Vec<String>,
}

pub struct ProviderRegistry {
    providers: Vec<Box<dyn Provider>>,
    init_warnings: Vec<String>,
}

impl ProviderRegistry {
    /// Builds the default registry with built-in providers plus any custom
    /// providers configured in `~/.config/sess/providers.toml`.
    pub fn default_registry() -> Self {
        let mut providers: Vec<Box<dyn Provider>> = vec![
            Box::new(agy::AgyProvider::default()),
            Box::new(claude::ClaudeProvider::default()),
            Box::new(codex::CodexProvider::default()),
        ];

        let mut init_warnings = Vec::new();
        match custom::load_configured_providers() {
            Ok(mut extra) => providers.append(&mut extra),
            Err(e) => init_warnings.push(format!("providers.toml: {e}")),
        }

        Self {
            providers,
            init_warnings,
        }
    }

    #[cfg(test)]
    pub fn from_providers(providers: Vec<Box<dyn Provider>>) -> Self {
        Self {
            providers,
            init_warnings: Vec::new(),
        }
    }

    pub fn load_all(&self) -> LoadReport {
        let mut report = LoadReport {
            warnings: self.init_warnings.clone(),
            ..Default::default()
        };

        for provider in &self.providers {
            let meta = provider.meta();
            report.provider_map.insert(meta.id.clone(), meta.clone());
            report.providers.push(meta.clone());

            match provider.load_sessions() {
                Ok(mut list) => report.sessions.append(&mut list),
                Err(e) => report.warnings.push(format!("{}: {e}", meta.id)),
            }
        }

        report
            .sessions
            .sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AccentSlot, LiveStatus};
    use chrono::{Duration, Utc};

    struct StubProvider {
        id: &'static str,
        age_secs: i64,
    }

    impl Provider for StubProvider {
        fn meta(&self) -> ProviderMeta {
            ProviderMeta {
                id: self.id.into(),
                label: self.id.to_uppercase(),
                glyph: "◆".into(),
                color: AccentSlot::Accent,
                resume_program: self.id.into(),
                resume_args: vec!["--resume".into(), "{id}".into()],
            }
        }

        fn load_sessions(&self) -> Result<Vec<Session>> {
            Ok(vec![Session {
                id: format!("{}-1", self.id),
                provider_id: self.id.into(),
                title: format!("Session from {}", self.id),
                preview: String::new(),
                cwd: None,
                updated_at: Utc::now() - Duration::seconds(self.age_secs),
                status: LiveStatus::Idle,
                model: None,
                git_branch: None,
                source: None,
                step_count: None,
            }])
        }
    }

    #[test]
    fn registry_aggregates_and_sorts_newest_first() {
        let reg = ProviderRegistry::from_providers(vec![
            Box::new(StubProvider {
                id: "older",
                age_secs: 300,
            }),
            Box::new(StubProvider {
                id: "newer",
                age_secs: 10,
            }),
        ]);

        let report = reg.load_all();
        assert_eq!(report.providers.len(), 2);
        assert_eq!(report.sessions.len(), 2);
        assert_eq!(report.sessions[0].provider_id, "newer");
        assert_eq!(report.sessions[1].provider_id, "older");
        assert!(report.warnings.is_empty());
    }
}
