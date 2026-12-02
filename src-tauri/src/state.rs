use crate::apple_notes;
use crate::config::{load_config, save_config};
use crate::layout::{load_layout, save_layout};
use crate::models::{
    AppConfig, AppleNotesSyncMode, LayoutState, Note, NoteColor, NoteListItem, SyncReport,
};
use crate::storage::NoteStorage;
use crate::watcher::NotesWatcher;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub storage: Mutex<NoteStorage>,
    pub layout: Mutex<LayoutState>,
    pub watcher: Mutex<Option<NotesWatcher>>,
    pub quitting: AtomicBool,
    pub pending_auto_push: Mutex<HashMap<String, tauri::async_runtime::JoinHandle<()>>>,
}

impl AppState {
    pub fn initialize() -> Result<Self, String> {
        let config = load_config();
        let storage = NoteStorage::new(PathBuf::from(&config.storage_dir))?;
        let layout = load_layout();

        Ok(Self {
            config: Mutex::new(config),
            storage: Mutex::new(storage),
            layout: Mutex::new(layout),
            watcher: Mutex::new(None),
            quitting: AtomicBool::new(false),
            pending_auto_push: Mutex::new(HashMap::new()),
        })
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn set_quitting(&self, val: bool) {
        self.quitting.store(val, Ordering::SeqCst);
    }

    pub fn save_config_locked(&self) -> Result<AppConfig, String> {
        let cfg = self.config.lock().unwrap().clone();
        save_config(&cfg)?;
        Ok(cfg)
    }

    pub fn save_layout_locked(&self) {
        let layout = self.layout.lock().unwrap().clone();
        let _ = save_layout(&layout);
    }

    pub fn list_note_items(&self, app: &AppHandle) -> Result<Vec<NoteListItem>, String> {
        let notes = self.storage.lock().unwrap().list_notes()?;
        let layout = self.layout.lock().unwrap();
        let items = notes
            .into_iter()
            .map(|note| {
                let win_label = crate::windows::note_window_label(&note.id);
                let live_open = app.get_webview_window(&win_label).is_some();
                let is_open = live_open
                    || layout
                        .windows
                        .get(&note.id)
                        .map(|g| g.is_open)
                        .unwrap_or(false);
                NoteListItem { note, is_open }
            })
            .collect();
        Ok(items)
    }

    pub fn emit_list_changed(&self, app: &AppHandle) {
        let _ = app.emit("notes:list-changed", ());
    }

    pub fn emit_note_updated(&self, app: &AppHandle, note: &Note) {
        let _ = app.emit("note:updated", note);
        self.emit_list_changed(app);
    }

    pub fn start_or_restart_watcher(&self, app: AppHandle) -> Result<(), String> {
        let notes_dir = self.storage.lock().unwrap().notes_dir();
        let app_clone = app.clone();

        let watcher = NotesWatcher::start(&notes_dir, move |changed_paths| {
            let state = app_clone.state::<AppState>();
            let mut any_external_change = false;

            for path in changed_paths {
                let is_echo = {
                    let mut storage = state.storage.lock().unwrap();
                    storage.is_echo_for_path(&path)
                };
                if is_echo {
                    continue;
                }

                any_external_change = true;
                let Some(note_id) = path.file_stem().and_then(|s| s.to_str()).map(String::from)
                else {
                    continue;
                };

                if path.exists() {
                    if let Ok(note) = NoteStorage::read_note_file(&path) {
                        let _ = app_clone.emit("note:external-updated", &note);
                    }
                } else {
                    let label = crate::windows::note_window_label(&note_id);
                    if let Some(win) = app_clone.get_webview_window(&label) {
                        let _ = win.close();
                    }
                    let _ = app_clone.emit("note:external-deleted", &note_id);
                }
            }

            if any_external_change {
                state.emit_list_changed(&app_clone);
            }
        })?;

        *self.watcher.lock().unwrap() = Some(watcher);
        Ok(())
    }

    pub fn schedule_auto_push(&self, app: AppHandle, note_id: String) {
        let mode = self.config.lock().unwrap().apple_notes_mode;
        if mode == AppleNotesSyncMode::Manual {
            return;
        }

        let mut map = self.pending_auto_push.lock().unwrap();
        if let Some(prev) = map.remove(&note_id) {
            prev.abort();
        }

        let id_clone = note_id.clone();
        let handle = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let state = app.state::<AppState>();
            let _ = push_single_note_to_apple(&app, &state, &id_clone).await;
            let mut map = state.pending_auto_push.lock().unwrap();
            map.remove(&id_clone);
        });
        map.insert(note_id, handle);
    }
}

pub async fn push_single_note_to_apple(
    app: &AppHandle,
    state: &AppState,
    note_id: &str,
) -> Result<Note, String> {
    let folder = state.config.lock().unwrap().apple_notes_folder.clone();
    let note = {
        let storage = state.storage.lock().unwrap();
        storage
            .load_note(note_id)?
            .ok_or_else(|| format!("Note {note_id} not found"))?
    };

    let (apple_id, synced_at) = apple_notes::push_note(&note, &folder).await?;

    let updated = {
        let mut storage = state.storage.lock().unwrap();
        let mut latest = storage.load_note(note_id)?.unwrap_or(note);
        latest.apple_note_id = Some(apple_id);
        latest.apple_note_synced_at = Some(synced_at);
        storage.save_note(&latest)?;
        latest
    };

    state.emit_note_updated(app, &updated);
    Ok(updated)
}

pub async fn perform_apple_notes_sync(
    app: &AppHandle,
    state: &AppState,
    allow_pull: bool,
) -> Result<SyncReport, String> {
    let folder = state.config.lock().unwrap().apple_notes_folder.clone();
    let mut report = SyncReport {
        pushed: 0,
        pulled: 0,
        created_local: 0,
        errors: Vec::new(),
        synced_at: Utc::now(),
    };

    let local_notes = state.storage.lock().unwrap().list_notes()?;

    // Step 1: Optionally fetch remote notes from Apple Notes DeskNote folder
    let remote_notes = if allow_pull {
        match apple_notes::list_folder_notes(&folder).await {
            Ok(list) => list,
            Err(e) => {
                report.errors.push(e);
                return Ok(report);
            }
        }
    } else {
        Vec::new()
    };

    let mut remote_by_id: HashMap<String, apple_notes::RemoteAppleNote> = remote_notes
        .into_iter()
        .map(|rn| (rn.id.clone(), rn))
        .collect();

    // Step 2: Reconcile each local note
    for note in local_notes {
        if let Some(ref apple_id) = note.apple_note_id {
            if let Some(remote) = remote_by_id.remove(apple_id) {
                let remote_mod = remote
                    .modified_at
                    .as_deref()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| dt.with_timezone(&Utc));

                let remote_content = apple_notes::normalize_apple_plaintext(&remote.plaintext);
                let synced_at = note.apple_note_synced_at.unwrap_or(note.created_at);

                // If remote Apple Note is newer by > 2 seconds and content differs, pull it
                let remote_is_newer = remote_mod
                    .map(|rm| rm.timestamp() > synced_at.timestamp() + 2 && rm > note.updated_at)
                    .unwrap_or(false);

                if allow_pull && remote_is_newer && remote_content != note.content {
                    let mut updated = note.clone();
                    updated.content = remote_content;
                    updated.updated_at = remote_mod.unwrap_or_else(Utc::now);
                    updated.apple_note_synced_at = Some(Utc::now());
                    if state.storage.lock().unwrap().save_note(&updated).is_ok() {
                        let _ = app.emit("note:external-updated", &updated);
                        report.pulled += 1;
                    }
                    continue;
                }
            }
        }

        // Push if never synced OR locally updated after last sync
        let needs_push = match note.apple_note_synced_at {
            None => true,
            Some(last_sync) => note.updated_at.timestamp() > last_sync.timestamp() + 1,
        };

        if needs_push {
            match apple_notes::push_note(&note, &folder).await {
                Ok((apple_id, synced_at)) => {
                    let mut storage = state.storage.lock().unwrap();
                    if let Ok(Some(mut latest)) = storage.load_note(&note.id) {
                        latest.apple_note_id = Some(apple_id);
                        latest.apple_note_synced_at = Some(synced_at);
                        let _ = storage.save_note(&latest);
                    }
                    report.pushed += 1;
                }
                Err(e) => {
                    report.errors.push(format!("Note {}: {e}", note.id));
                }
            }
        }
    }

    // Step 3: Import any new notes created directly in Apple Notes' DeskNote folder
    if allow_pull {
        for (apple_id, remote) in remote_by_id {
            let content = apple_notes::normalize_apple_plaintext(&remote.plaintext);
            let mod_time = remote
                .modified_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(Utc::now);

            let new_note = Note {
                id: uuid::Uuid::new_v4().to_string(),
                content,
                color: NoteColor::Yellow,
                created_at: mod_time,
                updated_at: mod_time,
                pinned: false,
                apple_note_id: Some(apple_id),
                apple_note_synced_at: Some(Utc::now()),
            };
            if state.storage.lock().unwrap().save_note(&new_note).is_ok() {
                report.created_local += 1;
            }
        }
    }

    if report.pushed > 0 || report.pulled > 0 || report.created_local > 0 {
        state.emit_list_changed(app);
    }
    report.synced_at = Utc::now();
    Ok(report)
}
