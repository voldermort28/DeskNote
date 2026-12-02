use crate::models::{AppConfig, AppleNotesSyncMode, DetectedCloudTarget, StorageMode};
use std::fs;
use std::path::{Path, PathBuf};

pub fn app_support_dir() -> PathBuf {
    let base = dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("DeskNote")
}

pub fn default_local_storage_dir() -> PathBuf {
    app_support_dir().join("data")
}

pub fn config_file_path() -> PathBuf {
    app_support_dir().join("config.json")
}

pub fn layout_file_path() -> PathBuf {
    app_support_dir().join("layout.json")
}

pub fn default_config() -> AppConfig {
    AppConfig {
        storage_mode: StorageMode::Local,
        storage_dir: default_local_storage_dir().to_string_lossy().to_string(),
        apple_notes_mode: AppleNotesSyncMode::Manual,
        apple_notes_folder: "DeskNote".to_string(),
        apple_notes_delete_on_remove: false,
    }
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
            if cfg.storage_dir.trim().is_empty() {
                cfg.storage_dir = default_local_storage_dir().to_string_lossy().to_string();
            }
            if cfg.apple_notes_folder.trim().is_empty() {
                cfg.apple_notes_folder = "DeskNote".to_string();
            }
            return cfg;
        }
    }
    let cfg = default_config();
    let _ = save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    atomic_write_string(&path, &json)
}

pub fn atomic_write_string(target: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create parent directory: {e}"))?;
    }
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = target.with_file_name(format!(".tmp-{file_name}-{pid}-{nanos}"));
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp file: {e}"))?;
        f.write_all(content.as_bytes())
            .map_err(|e| format!("Failed to write temp file: {e}"))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to rename temp file into place: {e}")
    })
}

pub fn detect_cloud_targets() -> Vec<DetectedCloudTarget> {
    let mut targets = Vec::new();

    // 1. Local storage (always available)
    let local_dir = default_local_storage_dir();
    targets.push(DetectedCloudTarget {
        mode: StorageMode::Local,
        label: "Local (This Mac)".to_string(),
        path: local_dir.to_string_lossy().to_string(),
        available: true,
    });

    if let Some(home) = dirs::home_dir() {
        // 2. iCloud Drive
        let icloud_root = home
            .join("Library")
            .join("Mobile Documents")
            .join("com~apple~CloudDocs");
        let icloud_available = icloud_root.is_dir();
        targets.push(DetectedCloudTarget {
            mode: StorageMode::ICloudDrive,
            label: "iCloud Drive".to_string(),
            path: icloud_root.join("DeskNote").to_string_lossy().to_string(),
            available: icloud_available,
        });

        // 3. Google Drive for Desktop (macOS File Provider under ~/Library/CloudStorage)
        let mut found_gdrive = false;
        let cloud_storage = home.join("Library").join("CloudStorage");
        if let Ok(entries) = fs::read_dir(&cloud_storage) {
            let mut gdrive_dirs: Vec<PathBuf> = entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|name| name.starts_with("GoogleDrive"))
                            .unwrap_or(false)
                })
                .collect();
            gdrive_dirs.sort();

            for gdir in gdrive_dirs {
                let account_label = gdir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("GoogleDrive")
                    .strip_prefix("GoogleDrive-")
                    .unwrap_or("Google Drive")
                    .to_string();
                let my_drive = gdir.join("My Drive");
                let base = if my_drive.is_dir() { my_drive } else { gdir };
                targets.push(DetectedCloudTarget {
                    mode: StorageMode::GoogleDrive,
                    label: format!("Google Drive ({account_label})"),
                    path: base.join("DeskNote").to_string_lossy().to_string(),
                    available: true,
                });
                found_gdrive = true;
            }
        }

        // Legacy Google Drive location fallback
        if !found_gdrive {
            let legacy = home.join("Google Drive").join("My Drive");
            if legacy.is_dir() {
                targets.push(DetectedCloudTarget {
                    mode: StorageMode::GoogleDrive,
                    label: "Google Drive".to_string(),
                    path: legacy.join("DeskNote").to_string_lossy().to_string(),
                    available: true,
                });
                found_gdrive = true;
            }
        }

        if !found_gdrive {
            targets.push(DetectedCloudTarget {
                mode: StorageMode::GoogleDrive,
                label: "Google Drive (Not detected)".to_string(),
                path: cloud_storage
                    .join("GoogleDrive")
                    .join("My Drive")
                    .join("DeskNote")
                    .to_string_lossy()
                    .to_string(),
                available: false,
            });
        }
    }

    targets
}
