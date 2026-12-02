use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteColor {
    #[default]
    Yellow,
    Green,
    Pink,
    Purple,
    Blue,
    Gray,
    Charcoal,
}

impl NoteColor {
    pub fn as_str(&self) -> &'static str {
        match self {
            NoteColor::Yellow => "yellow",
            NoteColor::Green => "green",
            NoteColor::Pink => "pink",
            NoteColor::Purple => "purple",
            NoteColor::Blue => "blue",
            NoteColor::Gray => "gray",
            NoteColor::Charcoal => "charcoal",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "green" => NoteColor::Green,
            "pink" => NoteColor::Pink,
            "purple" => NoteColor::Purple,
            "blue" => NoteColor::Blue,
            "gray" | "grey" => NoteColor::Gray,
            "charcoal" | "dark" => NoteColor::Charcoal,
            _ => NoteColor::Yellow,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub content: String,
    pub color: NoteColor,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub apple_note_id: Option<String>,
    #[serde(default)]
    pub apple_note_synced_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteListItem {
    #[serde(flatten)]
    pub note: Note,
    pub is_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum StorageMode {
    #[default]
    Local,
    ICloudDrive,
    GoogleDrive,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AppleNotesSyncMode {
    #[default]
    Manual,
    AutoPush,
    TwoWay,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub storage_mode: StorageMode,
    pub storage_dir: String,
    #[serde(default)]
    pub apple_notes_mode: AppleNotesSyncMode,
    #[serde(default = "default_apple_notes_folder")]
    pub apple_notes_folder: String,
    #[serde(default)]
    pub apple_notes_delete_on_remove: bool,
}

fn default_apple_notes_folder() -> String {
    "DeskNote".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedCloudTarget {
    pub mode: StorageMode,
    pub label: String,
    pub path: String,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WindowGeometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub is_open: bool,
    #[serde(default)]
    pub always_on_top: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LayoutState {
    pub notes_list: Option<WindowGeometry>,
    #[serde(default)]
    pub windows: HashMap<String, WindowGeometry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppleNotesStatus {
    pub ready: bool,
    pub permission_denied: bool,
    pub folder_exists: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub pushed: usize,
    pub pulled: usize,
    pub created_local: usize,
    pub errors: Vec<String>,
    pub synced_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageChangeResult {
    pub config: AppConfig,
    pub copied_count: usize,
    pub total_notes: usize,
}
