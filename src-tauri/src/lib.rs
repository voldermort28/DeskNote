mod apple_notes;
mod commands;
mod config;
mod layout;
mod models;
mod state;
mod storage;
mod watcher;
mod windows;

use models::AppleNotesSyncMode;
use state::{perform_apple_notes_sync, AppState};
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent};

fn build_app_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let app_quit = MenuItemBuilder::with_id("menu_quit", "Quit DeskNote")
        .accelerator("CmdOrCtrl+Q")
        .build(app)?;
    let app_submenu = SubmenuBuilder::new(app, "DeskNote")
        .about(None)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&app_quit)
        .build()?;

    let file_new = MenuItemBuilder::with_id("menu_new_note", "New Sticky Note")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;
    let file_hub = MenuItemBuilder::with_id("menu_open_hub", "Open DeskNote Hub")
        .accelerator("CmdOrCtrl+L")
        .build(app)?;
    let file_submenu = SubmenuBuilder::new(app, "File")
        .item(&file_new)
        .item(&file_hub)
        .separator()
        .close_window()
        .build()?;

    let edit_submenu = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let window_submenu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .separator()
        .item(
            &MenuItemBuilder::with_id("menu_show_all", "Bring Open Notes to Front")
                .build(app)?,
        )
        .item(&MenuItemBuilder::with_id("menu_hide_all", "Hide All Sticky Notes").build(app)?)
        .build()?;

    MenuBuilder::new(app)
        .item(&app_submenu)
        .item(&file_submenu)
        .item(&edit_submenu)
        .item(&window_submenu)
        .build()
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let new_note = MenuItemBuilder::with_id("tray_new_note", "New Sticky Note").build(app)?;
    let open_hub = MenuItemBuilder::with_id("tray_open_hub", "Open DeskNote Hub").build(app)?;
    let show_all =
        MenuItemBuilder::with_id("tray_show_all", "Bring Open Notes to Front").build(app)?;
    let hide_all = MenuItemBuilder::with_id("tray_hide_all", "Hide All Sticky Notes").build(app)?;
    let sync_apple =
        MenuItemBuilder::with_id("tray_sync_apple", "Sync with Apple Notes").build(app)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItemBuilder::with_id("tray_quit", "Quit DeskNote").build(app)?;

    let tray_menu = MenuBuilder::new(app)
        .item(&new_note)
        .item(&open_hub)
        .item(&show_all)
        .item(&hide_all)
        .item(&sync_apple)
        .item(&sep)
        .item(&quit)
        .build()?;

    let icon_bytes = include_bytes!("../icons/tray-template.png");
    let icon = Image::from_bytes(icon_bytes)?;

    TrayIconBuilder::with_id("desknote-tray")
        .icon(icon)
        .icon_as_template(true)
        .tooltip("DeskNote")
        .menu(&tray_menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                windows::show_notes_list(app);
            }
        })
        .on_menu_event(|app, event| handle_menu_action(app, event.id().as_ref()))
        .build(app)?;

    Ok(())
}

fn handle_menu_action(app: &AppHandle, id: &str) {
    match id {
        "tray_new_note" | "menu_new_note" => {
            let _ = windows::create_and_open_note(app, None);
        }
        "tray_open_hub" | "menu_open_hub" => {
            windows::show_notes_list(app);
        }
        "tray_show_all" | "menu_show_all" => {
            let _ = windows::show_all_notes(app, false);
        }
        "tray_hide_all" | "menu_hide_all" => {
            let _ = windows::hide_all_notes(app);
        }
        "tray_sync_apple" => {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app_clone.state::<AppState>();
                let mode = state.config.lock().unwrap().apple_notes_mode;
                let allow_pull = mode == AppleNotesSyncMode::TwoWay;
                let _ = perform_apple_notes_sync(&app_clone, &state, allow_pull).await;
            });
        }
        "tray_quit" | "menu_quit" => {
            let state = app.state::<AppState>();
            state.set_quitting(true);
            state.save_layout_locked();
            app.exit(0);
        }
        _ => {}
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::initialize().expect("Failed to initialize DeskNote state");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle().clone();

            if let Ok(menu) = build_app_menu(&handle) {
                let _ = app.set_menu(menu);
            }
            app.on_menu_event(|app_handle, event| {
                handle_menu_action(app_handle, event.id().as_ref());
            });

            let _ = setup_tray(&handle);

            // Start real-time FSEvents file watcher for iCloud / Google Drive sync
            let state = app.state::<AppState>();
            let _ = state.start_or_restart_watcher(handle.clone());

            // Restore Central Hub and previously open child sticky notes
            windows::restore_workspace_on_startup(&handle);

            // Periodic background two-way Apple Notes sync (only active in TwoWay mode)
            let sync_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(60));
                ticker.tick().await; // skip immediate first tick
                loop {
                    ticker.tick().await;
                    let state = sync_handle.state::<AppState>();
                    let mode = state.config.lock().unwrap().apple_notes_mode;
                    if mode == AppleNotesSyncMode::TwoWay {
                        let _ = perform_apple_notes_sync(&sync_handle, &state, true).await;
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_notes,
            commands::get_note,
            commands::create_note,
            commands::update_note_content,
            commands::update_note_color,
            commands::toggle_note_pin,
            commands::delete_note,
            commands::open_note_window,
            commands::close_note_window,
            commands::show_notes_list,
            commands::show_all_notes,
            commands::hide_all_notes,
            commands::get_config,
            commands::detect_cloud_targets_cmd,
            commands::set_storage_dir,
            commands::open_storage_in_finder,
            commands::check_apple_notes_status,
            commands::push_note_to_apple_notes,
            commands::sync_all_apple_notes,
            commands::update_apple_notes_config,
            commands::open_automation_settings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building DeskNote");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            let state = app_handle.state::<AppState>();
            // code.is_none() happens when last window closes; keep running in Menu Bar unless quitting
            if code.is_none() && !state.is_quitting() {
                api.prevent_exit();
            } else {
                state.set_quitting(true);
                state.save_layout_locked();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            windows::show_notes_list(app_handle);
        }
        _ => {}
    });
}
