use crate::layout::{
    clamp_geometry_to_screens, default_list_geometry, next_cascade_geometry, ScreenRect,
    MIN_LIST_HEIGHT, MIN_LIST_WIDTH, MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH,
};
use crate::models::{Note, NoteColor, WindowGeometry};
use crate::state::AppState;
use chrono::Utc;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

pub const NOTES_LIST_LABEL: &str = "notes-list";

pub fn note_window_label(note_id: &str) -> String {
    format!("note-{note_id}")
}

pub fn available_screen_rects(app: &AppHandle) -> Vec<ScreenRect> {
    let mut rects = Vec::new();
    if let Ok(monitors) = app.available_monitors() {
        for m in monitors {
            let scale = m.scale_factor();
            let pos = m.position();
            let size = m.size();
            rects.push(ScreenRect {
                x: f64::from(pos.x) / scale,
                y: f64::from(pos.y) / scale,
                width: f64::from(size.width) / scale,
                height: f64::from(size.height) / scale,
            });
        }
    }
    rects
}

fn read_logical_geometry(
    win: &WebviewWindow,
    is_open: bool,
    always_on_top: bool,
) -> Option<WindowGeometry> {
    let scale = win.scale_factor().ok().filter(|s| *s > 0.0).unwrap_or(1.0);
    let pos = win.outer_position().ok()?;
    let size = win.inner_size().ok()?;
    Some(WindowGeometry {
        x: f64::from(pos.x) / scale,
        y: f64::from(pos.y) / scale,
        width: f64::from(size.width) / scale,
        height: f64::from(size.height) / scale,
        is_open,
        always_on_top,
    })
}

pub fn setup_notes_list_window(app: &AppHandle) {
    let Some(win) = app.get_webview_window(NOTES_LIST_LABEL) else {
        return;
    };

    let state = app.state::<AppState>();
    let screens = available_screen_rects(app);

    let geo = {
        let layout = state.layout.lock().unwrap();
        match layout.notes_list {
            Some(saved) => clamp_geometry_to_screens(&saved, &screens, MIN_LIST_WIDTH, MIN_LIST_HEIGHT),
            None => default_list_geometry(&screens),
        }
    };

    let _ = win.set_size(LogicalSize::new(geo.width, geo.height));
    let _ = win.set_position(LogicalPosition::new(geo.x, geo.y));
    let _ = win.show();
    let _ = win.set_focus();

    {
        let mut layout = state.layout.lock().unwrap();
        layout.notes_list = Some(geo);
    }
    state.save_layout_locked();

    let app_handle = app.clone();
    let win_clone = win.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let state = app_handle.state::<AppState>();
            if let Some(updated) = read_logical_geometry(&win_clone, true, false) {
                {
                    let mut layout = state.layout.lock().unwrap();
                    layout.notes_list = Some(updated);
                }
                state.save_layout_locked();
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            let state = app_handle.state::<AppState>();
            if !state.is_quitting() {
                api.prevent_close();
                let _ = win_clone.hide();
                {
                    let mut layout = state.layout.lock().unwrap();
                    if let Some(ref mut list_geo) = layout.notes_list {
                        list_geo.is_open = false;
                    }
                }
                state.save_layout_locked();
            }
        }
        _ => {}
    });
}

pub fn show_notes_list(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(NOTES_LIST_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();

        let state = app.state::<AppState>();
        {
            let mut layout = state.layout.lock().unwrap();
            if let Some(ref mut list_geo) = layout.notes_list {
                list_geo.is_open = true;
            }
        }
        state.save_layout_locked();
    }
}

pub fn open_note_window(app: &AppHandle, note_id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let note = {
        let storage = state.storage.lock().unwrap();
        storage
            .load_note(note_id)?
            .ok_or_else(|| format!("Note {note_id} not found"))?
    };

    let label = note_window_label(note_id);
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        {
            let mut layout = state.layout.lock().unwrap();
            if let Some(geo) = layout.windows.get_mut(note_id) {
                geo.is_open = true;
            }
        }
        state.save_layout_locked();
        state.emit_list_changed(app);
        return Ok(());
    }

    let screens = available_screen_rects(app);
    let geo = {
        let mut layout = state.layout.lock().unwrap();
        let mut resolved = match layout.windows.get(note_id).copied() {
            Some(saved) => clamp_geometry_to_screens(
                &saved,
                &screens,
                MIN_NOTE_WIDTH,
                MIN_NOTE_HEIGHT,
            ),
            None => next_cascade_geometry(&layout, &screens),
        };
        resolved.is_open = true;
        resolved.always_on_top = note.pinned;
        layout.windows.insert(note_id.to_string(), resolved);
        resolved
    };
    state.save_layout_locked();

    let url = WebviewUrl::App(format!("note.html?id={note_id}").into());
    let win = WebviewWindowBuilder::new(app, &label, url)
        .title("DeskNote")
        .inner_size(geo.width, geo.height)
        .min_inner_size(MIN_NOTE_WIDTH, MIN_NOTE_HEIGHT)
        .position(geo.x, geo.y)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .resizable(true)
        .always_on_top(note.pinned)
        .build()
        .map_err(|e| format!("Failed to create note window: {e}"))?;

    let _ = win.set_focus();

    let app_handle = app.clone();
    let win_clone = win.clone();
    let tracked_id = note_id.to_string();

    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let state = app_handle.state::<AppState>();
            let pinned = state
                .layout
                .lock()
                .unwrap()
                .windows
                .get(&tracked_id)
                .map(|g| g.always_on_top)
                .unwrap_or(false);
            if let Some(updated) = read_logical_geometry(&win_clone, true, pinned) {
                {
                    let mut layout = state.layout.lock().unwrap();
                    layout.windows.insert(tracked_id.clone(), updated);
                }
                state.save_layout_locked();
            }
        }
        WindowEvent::CloseRequested { .. } => {
            let state = app_handle.state::<AppState>();
            if !state.is_quitting() {
                {
                    let mut layout = state.layout.lock().unwrap();
                    if let Some(geo) = layout.windows.get_mut(&tracked_id) {
                        geo.is_open = false;
                    }
                }
                state.save_layout_locked();
                state.emit_list_changed(&app_handle);
            }
        }
        _ => {}
    });

    state.emit_list_changed(app);
    Ok(())
}

pub fn close_note_window(app: &AppHandle, note_id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut layout = state.layout.lock().unwrap();
        if let Some(geo) = layout.windows.get_mut(note_id) {
            geo.is_open = false;
        }
    }
    state.save_layout_locked();

    let label = note_window_label(note_id);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }
    state.emit_list_changed(app);
    Ok(())
}

pub fn show_all_notes(app: &AppHandle, include_hidden: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let notes = state.storage.lock().unwrap().list_notes()?;

    let open_ids: Vec<String> = {
        let layout = state.layout.lock().unwrap();
        notes
            .iter()
            .filter(|n| {
                let live = app.get_webview_window(&note_window_label(&n.id)).is_some();
                let saved = layout.windows.get(&n.id).map(|g| g.is_open).unwrap_or(false);
                live || saved
            })
            .map(|n| n.id.clone())
            .collect()
    };

    if include_hidden {
        // Open up to 15 notes so desktop stays responsive even with large libraries
        for note in notes.iter().take(15) {
            let _ = open_note_window(app, &note.id);
        }
    } else if open_ids.is_empty() {
        for note in notes.iter().take(8) {
            let _ = open_note_window(app, &note.id);
        }
    } else {
        for id in open_ids {
            let _ = open_note_window(app, &id);
        }
    }
    Ok(())
}

pub fn hide_all_notes(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let ids: Vec<String> = {
        let mut layout = state.layout.lock().unwrap();
        let mut open_ids = Vec::new();
        for (id, geo) in layout.windows.iter_mut() {
            if geo.is_open {
                geo.is_open = false;
                open_ids.push(id.clone());
            }
        }
        open_ids
    };
    state.save_layout_locked();

    for (label, win) in app.webview_windows() {
        if label.starts_with("note-") {
            let _ = win.close();
        }
    }
    for id in ids {
        if let Some(win) = app.get_webview_window(&note_window_label(&id)) {
            let _ = win.close();
        }
    }
    state.emit_list_changed(app);
    Ok(())
}

pub fn create_and_open_note(app: &AppHandle, color: Option<NoteColor>) -> Result<Note, String> {
    let state = app.state::<AppState>();
    let now = Utc::now();
    let note = Note {
        id: uuid::Uuid::new_v4().to_string(),
        content: String::new(),
        color: color.unwrap_or(NoteColor::Yellow),
        created_at: now,
        updated_at: now,
        pinned: false,
        apple_note_id: None,
        apple_note_synced_at: None,
    };

    {
        let mut storage = state.storage.lock().unwrap();
        storage.save_note(&note)?;
    }

    open_note_window(app, &note.id)?;
    state.emit_list_changed(app);
    Ok(note)
}

pub fn restore_workspace_on_startup(app: &AppHandle) {
    setup_notes_list_window(app);

    let state = app.state::<AppState>();
    let existing_notes = state.storage.lock().unwrap().list_notes().unwrap_or_default();

    if existing_notes.is_empty() {
        let now = Utc::now();
        let welcome = Note {
            id: uuid::Uuid::new_v4().to_string(),
            content: "Chào mừng đến với DeskNote! ✨\n\n• Nhấn + để tạo ghi chú mới\n• Nhấn ••• để đổi 7 màu, ghim nổi trên cùng hoặc đồng bộ Apple Notes\n• Đóng cửa sổ (×) không xoá ghi chú — mọi note luôn được quản lý trong App trung tâm DeskNote Hub\n• Vào Cài đặt (⚙) trong Hub để bật đồng bộ iCloud Drive / Google Drive / Apple Notes".to_string(),
            color: NoteColor::Yellow,
            created_at: now,
            updated_at: now,
            pinned: false,
            apple_note_id: None,
            apple_note_synced_at: None,
        };
        if state.storage.lock().unwrap().save_note(&welcome).is_ok() {
            let _ = open_note_window(app, &welcome.id);
        }
        return;
    }

    let open_ids: Vec<String> = {
        let layout = state.layout.lock().unwrap();
        existing_notes
            .iter()
            .filter(|n| layout.windows.get(&n.id).map(|g| g.is_open).unwrap_or(false))
            .map(|n| n.id.clone())
            .collect()
    };

    for id in open_ids {
        let _ = open_note_window(app, &id);
    }

    // Keep Central Hub cleanly focused after restoring child windows
    show_notes_list(app);
}
