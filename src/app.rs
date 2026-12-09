use crate::model::{LiveStatus, ProviderMeta, Session};
use crate::providers::{LoadReport, ProviderRegistry};
use crate::theme;
use ratatui::widgets::ListState;
use std::collections::HashMap;
use std::path::PathBuf;

/// Filter state: `None` means All providers, `Some(provider_id)` selects one provider tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProviderFilter {
    #[default]
    All,
    Provider(String),
}

impl ProviderFilter {
    pub fn matches(&self, provider_id: &str) -> bool {
        match self {
            Self::All => true,
            Self::Provider(id) => id == provider_id,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ExitAction {
    Quit,
    Resume(Session, ProviderMeta),
    PrintCommand(Session, ProviderMeta),
}

pub struct ThemePicker {
    pub state: ListState,
    pub original_index: usize,
}

pub struct App {
    pub providers: Vec<ProviderMeta>,
    pub provider_map: HashMap<String, ProviderMeta>,
    pub all_sessions: Vec<Session>,
    pub filtered_indices: Vec<usize>,
    pub list_state: ListState,
    pub filter: ProviderFilter,
    pub search_query: String,
    pub search_mode: bool,
    pub cwd_only: bool,
    pub current_dir: PathBuf,
    pub warnings: Vec<String>,
    pub status_message: Option<String>,
    pub help_open: bool,
    pub theme_picker: Option<ThemePicker>,
}

impl App {
    pub fn new(initial_provider: Option<String>, cwd_only: bool) -> Self {
        let report = ProviderRegistry::default_registry().load_all();
        Self::from_report(report, initial_provider, cwd_only)
    }

    pub fn from_report(
        report: LoadReport,
        initial_provider: Option<String>,
        cwd_only: bool,
    ) -> Self {
        let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let filter = match initial_provider {
            Some(id) if report.provider_map.contains_key(&id) => ProviderFilter::Provider(id),
            _ => ProviderFilter::All,
        };

        let mut app = Self {
            providers: report.providers,
            provider_map: report.provider_map,
            all_sessions: report.sessions,
            filtered_indices: Vec::new(),
            list_state: ListState::default(),
            filter,
            search_query: String::new(),
            search_mode: false,
            cwd_only,
            current_dir,
            warnings: report.warnings,
            status_message: None,
            help_open: false,
            theme_picker: None,
        };
        app.apply_filters();
        app
    }

    pub fn reload(&mut self) {
        let report = ProviderRegistry::default_registry().load_all();
        self.providers = report.providers;
        self.provider_map = report.provider_map;
        self.all_sessions = report.sessions;
        self.warnings = report.warnings;
        if let ProviderFilter::Provider(id) = &self.filter {
            if !self.provider_map.contains_key(id) {
                self.filter = ProviderFilter::All;
            }
        }
        self.apply_filters();
    }

    pub fn apply_filters(&mut self) {
        let prev_selected_id = self.selected_session().map(|s| s.id.clone());

        self.filtered_indices = self
            .all_sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| self.filter.matches(&s.provider_id))
            .filter(|(_, s)| !self.cwd_only || s.matches_dir(&self.current_dir))
            .filter(|(_, s)| s.matches_query(&self.search_query))
            .map(|(i, _)| i)
            .collect();

        if self.filtered_indices.is_empty() {
            self.list_state.select(None);
            return;
        }

        if let Some(prev_id) = prev_selected_id {
            if let Some(pos) = self
                .filtered_indices
                .iter()
                .position(|&idx| self.all_sessions[idx].id == prev_id)
            {
                self.list_state.select(Some(pos));
                return;
            }
        }

        self.list_state.select(Some(0));
    }

    pub fn selected_session(&self) -> Option<&Session> {
        let row = self.list_state.selected()?;
        let idx = *self.filtered_indices.get(row)?;
        self.all_sessions.get(idx)
    }

    pub fn provider_meta(&self, provider_id: &str) -> Option<&ProviderMeta> {
        self.provider_map.get(provider_id)
    }

    pub fn selected_with_meta(&self) -> Option<(Session, ProviderMeta)> {
        let session = self.selected_session()?.clone();
        let meta = self.provider_map.get(&session.provider_id)?.clone();
        Some((session, meta))
    }

    pub fn move_down(&mut self, step: usize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let max = self.filtered_indices.len() - 1;
        let next = self
            .list_state
            .selected()
            .map(|i| (i + step).min(max))
            .unwrap_or(0);
        self.list_state.select(Some(next));
    }

    pub fn move_up(&mut self, step: usize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let next = self
            .list_state
            .selected()
            .map(|i| i.saturating_sub(step))
            .unwrap_or(0);
        self.list_state.select(Some(next));
    }

    pub fn select_first(&mut self) {
        if !self.filtered_indices.is_empty() {
            self.list_state.select(Some(0));
        }
    }

    pub fn select_last(&mut self) {
        if !self.filtered_indices.is_empty() {
            self.list_state
                .select(Some(self.filtered_indices.len() - 1));
        }
    }

    pub fn active_tab_index(&self) -> usize {
        match &self.filter {
            ProviderFilter::All => 0,
            ProviderFilter::Provider(id) => self
                .providers
                .iter()
                .position(|p| &p.id == id)
                .map(|i| i + 1)
                .unwrap_or(0),
        }
    }

    pub fn select_tab(&mut self, tab_idx: usize) {
        let total_tabs = 1 + self.providers.len();
        if tab_idx >= total_tabs {
            return;
        }
        self.filter = if tab_idx == 0 {
            ProviderFilter::All
        } else {
            ProviderFilter::Provider(self.providers[tab_idx - 1].id.clone())
        };
        self.apply_filters();
    }

    pub fn next_tab(&mut self) {
        let total = 1 + self.providers.len();
        let next = (self.active_tab_index() + 1) % total;
        self.select_tab(next);
    }

    pub fn prev_tab(&mut self) {
        let total = 1 + self.providers.len();
        let prev = (self.active_tab_index() + total - 1) % total;
        self.select_tab(prev);
    }

    pub fn toggle_cwd_only(&mut self) {
        self.cwd_only = !self.cwd_only;
        self.apply_filters();
    }

    pub fn count_for_filter(&self, filter: &ProviderFilter) -> usize {
        self.all_sessions
            .iter()
            .filter(|s| filter.matches(&s.provider_id))
            .filter(|s| !self.cwd_only || s.matches_dir(&self.current_dir))
            .filter(|s| s.matches_query(&self.search_query))
            .count()
    }

    pub fn live_count(&self) -> usize {
        self.filtered_indices
            .iter()
            .filter_map(|&idx| self.all_sessions.get(idx))
            .filter(|s| s.status == LiveStatus::Running)
            .count()
    }

    pub fn open_theme_picker(&mut self) {
        let cur = theme::index();
        let mut state = ListState::default();
        state.select(Some(cur));
        self.theme_picker = Some(ThemePicker {
            state,
            original_index: cur,
        });
    }

    pub fn theme_move(&mut self, delta: isize) {
        let Some(picker) = &mut self.theme_picker else {
            return;
        };
        let len = theme::THEMES.len();
        let cur = picker.state.selected().unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(len as isize) as usize;
        picker.state.select(Some(next));
        theme::preview(next);
    }

    pub fn theme_confirm(&mut self) {
        if let Some(picker) = self.theme_picker.take() {
            let idx = picker.state.selected().unwrap_or(picker.original_index);
            match theme::save(idx) {
                Ok(()) => {
                    self.status_message = Some(format!("theme · {}", theme::current().label));
                }
                Err(e) => {
                    self.status_message = Some(format!("theme save error: {e}"));
                }
            }
        }
    }

    pub fn theme_cancel(&mut self) {
        if let Some(picker) = self.theme_picker.take() {
            theme::preview(picker.original_index);
        }
    }
}
