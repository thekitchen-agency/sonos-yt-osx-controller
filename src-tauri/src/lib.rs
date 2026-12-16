pub mod commands;
pub mod media_keys;
pub mod sonos;
pub mod streamer;
pub mod tray;

use commands::{
    check_yt_cookies_status, discover_devices, get_playback_status, get_sonos_favorites,
    get_youtube_liked_music, get_youtube_lyrics, get_youtube_playlist_tracks,
    get_youtube_recommended, get_zone_groups, join_speaker_group, leave_speaker_group, next, pause,
    play, play_sonos_favorite, prefetch_youtube_track, previous, queue_next_youtube_track,
    search_youtube_music, seek_track, set_volume, set_yt_cookies_browser, stream_youtube_track,
};
use media_keys::MacMediaController;
use sonos::models::{SharedSonosState, SonosControllerState};
use streamer::start_stream_proxy_server;
use tauri::{Manager, WindowEvent};
use tokio::sync::RwLock;
use tray::{init_tray, update_tray_state};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_state: SharedSonosState = RwLock::new(SonosControllerState::default());

    tauri::Builder::default()
        .manage(initial_state)
        .setup(|app| {
            // Register macOS MPRemoteCommandCenter / MPNowPlayingInfoCenter for Logitech & Apple media keys
            let media_controller = MacMediaController::new(app.handle().clone());
            app.manage(media_controller);

            // Build native macOS menu bar tray icon & dropdown
            init_tray(app);

            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(port) = start_stream_proxy_server().await {
                    let state = app_handle.state::<SharedSonosState>();
                    let mut guard = state.write().await;
                    guard.proxy_port = port;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // Hide main window to the macOS menu bar on close so playback & autoplay keep running
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            discover_devices,
            get_playback_status,
            play,
            pause,
            next,
            previous,
            set_volume,
            seek_track,
            get_sonos_favorites,
            play_sonos_favorite,
            search_youtube_music,
            get_youtube_playlist_tracks,
            get_youtube_recommended,
            get_youtube_liked_music,
            get_youtube_lyrics,
            get_zone_groups,
            join_speaker_group,
            leave_speaker_group,
            update_tray_state,
            set_yt_cookies_browser,
            check_yt_cookies_status,
            prefetch_youtube_track,
            queue_next_youtube_track,
            stream_youtube_track
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sonos Controller application");
}
