pub mod commands;
pub mod media_keys;
pub mod sonos;
pub mod streamer;

use commands::{
    discover_devices, get_playback_status, get_sonos_favorites, get_youtube_playlist_tracks, next,
    pause, play, play_sonos_favorite, previous, search_youtube_music, seek_track, set_volume,
    set_yt_cookies_browser, stream_youtube_track,
};
use media_keys::MacMediaController;
use sonos::models::{SharedSonosState, SonosControllerState};
use streamer::start_stream_proxy_server;
use tauri::Manager;
use tokio::sync::RwLock;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_state: SharedSonosState = RwLock::new(SonosControllerState::default());

    tauri::Builder::default()
        .manage(initial_state)
        .setup(|app| {
            // Register macOS MPRemoteCommandCenter / MPNowPlayingInfoCenter for Logitech & Apple media keys
            let media_controller = MacMediaController::new(app.handle().clone());
            app.manage(media_controller);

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
            set_yt_cookies_browser,
            stream_youtube_track
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sonos Controller application");
}
