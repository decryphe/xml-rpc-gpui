use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};
use strum::{EnumIter, VariantNames};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnectionId(Uuid);

impl ConnectionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for ConnectionId {
    fn default() -> Self {
        Self(Uuid::nil())
    }
}

impl fmt::Display for ConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Serialize for ConnectionId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for ConnectionId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Uuid::parse_str(raw.trim())
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionDraft {
    pub name: String,
    pub endpoint: String,
    pub username: String,
    pub password: String,
    pub use_basic_auth: bool,
}

impl ConnectionDraft {
    pub fn validate(&self) -> Result<(), String> {
        if self.endpoint.trim().is_empty() {
            return Err("Endpoint is required.".to_string());
        }

        if !looks_like_url(self.endpoint.trim()) {
            return Err("Endpoint must start with http:// or https://".to_string());
        }

        Ok(())
    }
}

impl TryFrom<ConnectionDraft> for crate::ui_state::ConnectionSummary {
    type Error = String;

    fn try_from(draft: ConnectionDraft) -> Result<Self, Self::Error> {
        draft.validate()?;
        let endpoint = draft.endpoint.trim();

        let name = normalize_or_default(&draft.name, endpoint);
        let username = normalize_optional(&draft.username);
        let password = normalize_optional(&draft.password);

        Ok(crate::ui_state::ConnectionSummary {
            id: ConnectionId::default(),
            name,
            endpoint: endpoint.to_string(),
            username,
            password,
            use_basic_auth: draft.use_basic_auth,
            is_connected: false,
            manual_methods: Vec::new(),
            introspected_methods: Vec::new(),
            call_history: Vec::new(),
        })
    }
}

fn looks_like_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn normalize_or_default(value: &str, default: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        default.to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_optional(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum ThemeName {
    #[serde(rename = "Ayu Light")]
    AyuLight,
    #[serde(rename = "Ayu Dark")]
    AyuDark,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, EnumIter, VariantNames)]
#[serde(rename_all = "PascalCase")]
pub enum Language {
    English,
    Chinese,
    Japanese,
    Spanish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, EnumIter, VariantNames)]
pub enum ResponseFormat {
    #[serde(rename = "Auto")]
    Auto,
    #[serde(rename = "JSON")]
    Json,
    #[serde(rename = "XML")]
    Xml,
    #[serde(rename = "Plaintext")]
    Plaintext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, EnumIter, VariantNames)]
pub enum HistoryRecordMode {
    #[serde(rename = "Recent Commands")]
    RecentCommands,
    #[serde(rename = "Record Every Call")]
    RecordEveryCall,
}

impl fmt::Display for ThemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThemeName::AyuLight => write!(f, "Ayu Light"),
            ThemeName::AyuDark => write!(f, "Ayu Dark"),
            ThemeName::Custom(name) => write!(f, "{name}"),
        }
    }
}

impl From<ThemeName> for String {
    fn from(value: ThemeName) -> Self {
        value.to_string()
    }
}

impl TryFrom<String> for ThemeName {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.trim() {
            "Ayu Light" => Ok(ThemeName::AyuLight),
            "Ayu Dark" => Ok(ThemeName::AyuDark),
            _ => Ok(ThemeName::Custom(value)),
        }
    }
}

impl FromStr for ThemeName {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        Ok(match trimmed {
            "Ayu Light" => ThemeName::AyuLight,
            "Ayu Dark" => ThemeName::AyuDark,
            _ => ThemeName::Custom(trimmed.to_string()),
        })
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Language::English => write!(f, "English"),
            Language::Chinese => write!(f, "Chinese"),
            Language::Japanese => write!(f, "Japanese"),
            Language::Spanish => write!(f, "Spanish"),
        }
    }
}

impl FromStr for Language {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "english" => Ok(Language::English),
            "chinese" => Ok(Language::Chinese),
            "japanese" => Ok(Language::Japanese),
            "spanish" => Ok(Language::Spanish),
            _ => Err(format!("Unknown language: {value}")),
        }
    }
}

impl fmt::Display for ResponseFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResponseFormat::Auto => write!(f, "Auto"),
            ResponseFormat::Json => write!(f, "JSON"),
            ResponseFormat::Xml => write!(f, "XML"),
            ResponseFormat::Plaintext => write!(f, "Plaintext"),
        }
    }
}

impl fmt::Display for HistoryRecordMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HistoryRecordMode::RecentCommands => write!(f, "Recent Commands"),
            HistoryRecordMode::RecordEveryCall => write!(f, "Record Every Call"),
        }
    }
}

impl FromStr for ResponseFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "auto" => Ok(ResponseFormat::Auto),
            "json" => Ok(ResponseFormat::Json),
            "xml" => Ok(ResponseFormat::Xml),
            "plaintext" | "text" => Ok(ResponseFormat::Plaintext),
            _ => Err(format!("Unknown response format: {value}")),
        }
    }
}

impl FromStr for HistoryRecordMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "recent commands" => Ok(HistoryRecordMode::RecentCommands),
            "record every call" => Ok(HistoryRecordMode::RecordEveryCall),
            _ => Err(format!("Unknown history record mode: {value}")),
        }
    }
}
