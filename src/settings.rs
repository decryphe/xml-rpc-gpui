use gpui::{App, Entity, Subscription};
use gpui_component::{
    Theme, ThemeRegistry,
    input::InputState,
    select::{SearchableVec, SelectState},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

use crate::model::{HistoryRecordMode, Language, ResponseFormat, ThemeName};
use crate::ui_state::ConnectionSummary;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsRuntime {
    pub language: Language,
    pub theme: ThemeName,
    pub pretty_print_responses: bool,
    pub history_record_mode: HistoryRecordMode,
    pub response_display_limit_kb: u32,
    pub request_timeout_secs: u32,
    pub default_response_format: ResponseFormat,
}

impl Default for SettingsRuntime {
    fn default() -> Self {
        Self {
            language: Language::English,
            theme: ThemeName::AyuLight,
            pretty_print_responses: true,
            history_record_mode: HistoryRecordMode::RecentCommands,
            response_display_limit_kb: 512,
            request_timeout_secs: 30,
            default_response_format: ResponseFormat::Auto,
        }
    }
}

#[derive(Default)]
pub struct SettingsControls {
    pub initialized: bool,
    pub language_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    pub theme_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    pub response_format_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    pub history_record_mode_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    pub response_limit_input: Option<Entity<InputState>>,
    pub timeout_input: Option<Entity<InputState>>,
    pub _subscriptions: Vec<Subscription>,
}

pub fn apply_theme_by_name(cx: &mut App, name: &ThemeName) {
    let key = name.to_string();
    if let Some(theme) = ThemeRegistry::global(cx)
        .themes()
        .get(key.as_str())
        .cloned()
    {
        Theme::global_mut(cx).apply_config(&theme);
    }
}

pub fn load_settings_file() -> (SettingsRuntime, Vec<ConnectionSummary>) {
    if let Ok(contents) = fs::read_to_string(settings_path()) {
        if let Ok(file) = serde_json::from_str::<SettingsFile>(&contents) {
            return (file.settings, file.connections);
        }
    }
    (SettingsRuntime::default(), Vec::new())
}

pub fn save_settings_file(
    settings: &SettingsRuntime,
    connections: &[ConnectionSummary],
) -> std::io::Result<()> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = SettingsFile {
        settings: settings.clone(),
        connections: connections.to_vec(),
    };
    let contents = serde_json::to_string_pretty(&file).unwrap_or_else(|_| "{}".to_string());
    fs::write(path, contents)
}

fn settings_path() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home)
            .join(".config")
            .join("xml-rpc-gpui")
            .join("settings.conf")
    } else {
        PathBuf::from(".xml-rpc-gpui").join("settings.conf")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct SettingsFile {
    settings: SettingsRuntime,
    connections: Vec<ConnectionSummary>,
}

impl Default for SettingsFile {
    fn default() -> Self {
        Self {
            settings: SettingsRuntime::default(),
            connections: Vec::new(),
        }
    }
}
