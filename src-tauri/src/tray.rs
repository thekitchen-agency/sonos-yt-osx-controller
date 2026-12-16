use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};

pub const TRAY_ID: &str = "sonos-tray";

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayRoomOption {
    pub ip: String,
    pub name: String,
    pub active: bool,
}

pub fn build_tray_menu(
    app: &AppHandle,
    now_playing_label: &str,
    is_playing: bool,
    rooms: &[TrayRoomOption],
) -> tauri::Result<Menu<tauri::Wry>> {
    let status_item = MenuItem::with_id(app, "tray-status", now_playing_label, false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let play_label = if is_playing { "Pause" } else { "Play" };
    let play_pause = MenuItem::with_id(app, "tray-toggle-play", play_label, true, None::<&str>)?;
    let next_item = MenuItem::with_id(app, "tray-next", "Next Track", true, None::<&str>)?;
    let prev_item = MenuItem::with_id(app, "tray-prev", "Previous Track", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let v20 = MenuItem::with_id(app, "tray-vol-20", "20%", true, None::<&str>)?;
    let v40 = MenuItem::with_id(app, "tray-vol-40", "40%", true, None::<&str>)?;
    let v60 = MenuItem::with_id(app, "tray-vol-60", "60%", true, None::<&str>)?;
    let v80 = MenuItem::with_id(app, "tray-vol-80", "80%", true, None::<&str>)?;
    let vol_sub = Submenu::with_items(app, "Volume", true, &[&v20, &v40, &v60, &v80])?;

    let mut room_items: Vec<MenuItem<tauri::Wry>> = Vec::new();
    for r in rooms {
        let prefix = if r.active { "✓ " } else { "   " };
        let id = format!("tray-room-{}", r.ip);
        room_items.push(MenuItem::with_id(
            app,
            id,
            format!("{prefix}{}", r.name),
            true,
            None::<&str>,
        )?);
    }

    let open_item =
        MenuItem::with_id(app, "tray-open", "Open Sonos Controller", true, None::<&str>)?;
    let quit_item =
        MenuItem::with_id(app, "tray-quit", "Quit Sonos Controller", true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    if !room_items.is_empty() {
        let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = room_items
            .iter()
            .map(|item| item as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
            .collect();
        let rooms_sub = Submenu::with_items(app, "Rooms", true, &refs)?;
        Menu::with_items(
            app,
            &[
                &status_item,
                &sep1,
                &play_pause,
                &next_item,
                &prev_item,
                &sep2,
                &vol_sub,
                &rooms_sub,
                &sep3,
                &open_item,
                &quit_item,
            ],
        )
    } else {
        Menu::with_items(
            app,
            &[
                &status_item,
                &sep1,
                &play_pause,
                &next_item,
                &prev_item,
                &sep2,
                &vol_sub,
                &sep3,
                &open_item,
                &quit_item,
            ],
        )
    }
}

pub fn init_tray(app: &tauri::App) {
    if let Ok(menu) = build_tray_menu(app.handle(), "Sonos Controller — Ready", false, &[]) {
        let mut builder = TrayIconBuilder::with_id(TRAY_ID)
            .menu(&menu)
            .show_menu_on_left_click(true)
            .tooltip("Sonos Controller")
            .on_menu_event(|app_handle, event| {
                let id = event.id.as_ref();
                match id {
                    "tray-toggle-play" => {
                        let _ = app_handle.emit("sonos-tray-action", "toggle-play-pause");
                    }
                    "tray-next" => {
                        let _ = app_handle.emit("sonos-tray-action", "next");
                    }
                    "tray-prev" => {
                        let _ = app_handle.emit("sonos-tray-action", "previous");
                    }
                    "tray-vol-20" | "tray-vol-40" | "tray-vol-60" | "tray-vol-80" => {
                        let vol = id.trim_start_matches("tray-vol-");
                        let _ = app_handle.emit("sonos-tray-action", format!("vol:{vol}"));
                    }
                    "tray-open" => {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                    "tray-quit" => {
                        app_handle.exit(0);
                    }
                    other if other.starts_with("tray-room-") => {
                        let ip = other.trim_start_matches("tray-room-");
                        let _ = app_handle.emit("sonos-tray-action", format!("room:{ip}"));
                    }
                    _ => {}
                }
            });

        if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }
        let _ = builder.build(app);
    }
}

#[tauri::command]
pub async fn update_tray_state(
    app: AppHandle,
    title: String,
    artist: String,
    is_playing: bool,
    rooms: Vec<TrayRoomOption>,
) -> Result<(), String> {
    let label = if title.trim().is_empty() || title == "Not Playing" {
        "Not Playing".to_string()
    } else {
        let icon = if is_playing { "▶" } else { "⏸" };
        let combined = if artist.trim().is_empty() {
            format!("{icon} {title}")
        } else {
            format!("{icon} {title} — {artist}")
        };
        if combined.chars().count() > 46 {
            let truncated: String = combined.chars().take(45).collect();
            format!("{truncated}…")
        } else {
            combined
        }
    };

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(&app, &label, is_playing, &rooms) {
            let _ = tray.set_menu(Some(menu));
        }
    }
    Ok(())
}
