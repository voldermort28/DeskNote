use crate::apple_notes;
use crate::config::detect_cloud_targets;
use crate::models::{
    AppConfig, AppleNotesStatus, AppleNotesSyncMode, DetectedCloudTarget, Note, NoteColor,
    NoteListItem, StorageChangeResult, StorageMode, SyncReport,
};
use crate::state::{perform_apple_notes_sync, push_single_note_to_apple, AppState};
use crate::windows;
use chrono::Utc;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn list_notes(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<NoteListItem>, String> {
    state.list_note_items(&app)
}

#[tauri::command]
pub fn get_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<NoteListItem>, String> {
    let note = state.storage.lock().unwrap().load_note(&id)?;
    let Some(note) = note else {
        return Ok(None);
    };
    let live_open = app
        .get_webview_window(&windows::note_window_label(&note.id))
        .is_some();
    let is_open = live_open
        || state
            .layout
            .lock()
            .unwrap()
            .windows
            .get(&note.id)
            .map(|g| g.is_open)
            .unwrap_or(false);
    Ok(Some(NoteListItem { note, is_open }))
}

#[tauri::command]
pub fn create_note(
    app: AppHandle,
    color: Option<NoteColor>,
) -> Result<NoteListItem, String> {
    let note = windows::create_and_open_note(&app, color)?;
    Ok(NoteListItem {
        note,
        is_open: true,
    })
}

#[tauri::command]
pub fn update_note_content(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    content: String,
) -> Result<Note, String> {
    let updated = {
        let mut storage = state.storage.lock().unwrap();
        let mut note = storage
            .load_note(&id)?
            .ok_or_else(|| format!("Note {id} not found"))?;
        if note.content == content {
            return Ok(note);
        }
        note.content = content;
        note.updated_at = Utc::now();
        storage.save_note(&note)?;
        note
    };

    state.emit_list_changed(&app);
    state.schedule_auto_push(app, id);
    Ok(updated)
}

#[tauri::command]
pub fn update_note_color(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    color: NoteColor,
) -> Result<Note, String> {
    let updated = {
        let mut storage = state.storage.lock().unwrap();
        let mut note = storage
            .load_note(&id)?
            .ok_or_else(|| format!("Note {id} not found"))?;
        note.color = color;
        note.updated_at = Utc::now();
        storage.save_note(&note)?;
        note
    };

    state.emit_note_updated(&app, &updated);
    Ok(updated)
}

#[tauri::command]
pub fn toggle_note_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Note, String> {
    let updated = {
        let mut storage = state.storage.lock().unwrap();
        let mut note = storage
            .load_note(&id)?
            .ok_or_else(|| format!("Note {id} not found"))?;
        note.pinned = !note.pinned;
        note.updated_at = Utc::now();
        storage.save_note(&note)?;
        note
    };

    {
        let mut layout = state.layout.lock().unwrap();
        if let Some(geo) = layout.windows.get_mut(&id) {
            geo.always_on_top = updated.pinned;
        }
    }
    state.save_layout_locked();

    let label = windows::note_window_label(&id);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.set_always_on_top(updated.pinned);
    }

    state.emit_note_updated(&app, &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn delete_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    // Cancel any pending auto-push for this note
    if let Some(handle) = state.pending_auto_push.lock().unwrap().remove(&id) {
        handle.abort();
    }

    let label = windows::note_window_label(&id);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }

    let removed = {
        let mut storage = state.storage.lock().unwrap();
        storage.delete_note(&id)?
    };

    {
        let mut layout = state.layout.lock().unwrap();
        layout.windows.remove(&id);
    }
    state.save_layout_locked();

    let (delete_remote, folder) = {
        let cfg = state.config.lock().unwrap();
        (cfg.apple_notes_delete_on_remove, cfg.apple_notes_folder.clone())
    };
    if delete_remote {
        if let Some(apple_id) = removed.and_then(|n| n.apple_note_id) {
            let _ = apple_notes::delete_apple_note(&folder, &apple_id).await;
        }
    }

    state.emit_list_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn open_note_window(app: AppHandle, id: String) -> Result<(), String> {
    windows::open_note_window(&app, &id)
}

#[tauri::command]
pub fn close_note_window(app: AppHandle, id: String) -> Result<(), String> {
    windows::close_note_window(&app, &id)
}

#[tauri::command]
pub fn show_notes_list(app: AppHandle) {
    windows::show_notes_list(&app);
}

#[tauri::command]
pub fn show_all_notes(app: AppHandle, include_hidden: bool) -> Result<(), String> {
    windows::show_all_notes(&app, include_hidden)
}

#[tauri::command]
pub fn hide_all_notes(app: AppHandle) -> Result<(), String> {
    windows::hide_all_notes(&app)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
pub fn detect_cloud_targets_cmd() -> Vec<DetectedCloudTarget> {
    detect_cloud_targets()
}

#[tauri::command]
pub fn set_storage_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: StorageMode,
    path: String,
    migrate: bool,
) -> Result<StorageChangeResult, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Storage directory path cannot be empty".to_string());
    }
    let new_dir = PathBuf::from(trimmed);

    let (copied_count, total_notes) = {
        let mut storage = state.storage.lock().unwrap();
        let (copied, total) = if migrate && storage.storage_dir() != new_dir.as_path() {
            storage.migrate_notes_to(&new_dir)?
        } else {
            let notes_dir = new_dir.join("notes");
            std::fs::create_dir_all(&notes_dir)
                .map_err(|e| format!("Failed to create target notes directory: {e}"))?;
            (0, 0)
        };
        storage.set_storage_dir(new_dir)?;
        let count = if total > 0 {
            total
        } else {
            storage.list_notes().map(|n| n.len()).unwrap_or(0)
        };
        (copied, count)
    };

    let updated_cfg = {
        let mut cfg = state.config.lock().unwrap();
        cfg.storage_mode = mode;
        cfg.storage_dir = trimmed.to_string();
        cfg.clone()
    };
    state.save_config_locked()?;
    state.start_or_restart_watcher(app.clone())?;
    state.emit_list_changed(&app);

    Ok(StorageChangeResult {
        config: updated_cfg,
        copied_count,
        total_notes,
    })
}

#[tauri::command]
pub fn open_storage_in_finder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.storage.lock().unwrap().notes_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to ensure directory: {e}"))?;
    std::process::Command::new("open")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Failed to open Finder: {e}"))?;
    Ok(())
}

#[tauri::command]
pub async fn check_apple_notes_status(
    state: State<'_, AppState>,
) -> Result<AppleNotesStatus, String> {
    let folder = state.config.lock().unwrap().apple_notes_folder.clone();
    Ok(apple_notes::check_access(&folder).await)
}

#[tauri::command]
pub async fn push_note_to_apple_notes(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Note, String> {
    push_single_note_to_apple(&app, &state, &id).await
}

#[tauri::command]
pub async fn sync_all_apple_notes(
    app: AppHandle,
    state: State<'_, AppState>,
    pull: Option<bool>,
) -> Result<SyncReport, String> {
    let mode = state.config.lock().unwrap().apple_notes_mode;
    let allow_pull = pull.unwrap_or(mode == AppleNotesSyncMode::TwoWay);
    perform_apple_notes_sync(&app, &state, allow_pull).await
}

#[tauri::command]
pub fn update_apple_notes_config(
    state: State<'_, AppState>,
    mode: AppleNotesSyncMode,
    folder: String,
    delete_on_remove: bool,
) -> Result<AppConfig, String> {
    let clean_folder = if folder.trim().is_empty() {
        "DeskNote".to_string()
    } else {
        folder.trim().to_string()
    };
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.apple_notes_mode = mode;
        cfg.apple_notes_folder = clean_folder;
        cfg.apple_notes_delete_on_remove = delete_on_remove;
    }
    state.save_config_locked()
}

#[tauri::command]
pub fn open_automation_settings() -> Result<(), String> {
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation")
        .spawn()
        .map_err(|e| format!("Failed to open System Settings: {e}"))?;
    Ok(())
}
