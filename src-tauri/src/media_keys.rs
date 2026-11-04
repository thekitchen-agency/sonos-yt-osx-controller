use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

pub struct MacMediaController {
    controls: Mutex<Option<MediaControls>>,
}

// Safety: On macOS, MPRemoteCommandCenter and MPNowPlayingInfoCenter are thread-safe singletons.
unsafe impl Send for MacMediaController {}
unsafe impl Sync for MacMediaController {}

impl MacMediaController {
    pub fn new(app_handle: AppHandle) -> Self {
        let config = PlatformConfig {
            dbus_name: "com.sonoscontroller.desktop",
            display_name: "Sonos Controller",
            hwnd: None,
        };

        let mut controls_opt = MediaControls::new(config).ok();

        if let Some(ref mut controls) = controls_opt {
            let handle = app_handle.clone();
            let _ = controls.attach(move |event: MediaControlEvent| {
                let action = match event {
                    MediaControlEvent::Toggle => Some("toggle"),
                    MediaControlEvent::Play => Some("play"),
                    MediaControlEvent::Pause => Some("pause"),
                    MediaControlEvent::Next => Some("next"),
                    MediaControlEvent::Previous => Some("previous"),
                    MediaControlEvent::Stop => Some("pause"),
                    _ => None,
                };

                if let Some(act) = action {
                    let _ = handle.emit("sonos-media-key", act);
                }
            });

            // Claim macOS Now Playing session immediately so hardware media keys route here
            let _ = controls.set_metadata(MediaMetadata {
                title: Some("Sonos Controller"),
                artist: Some("Ready"),
                album: Some("YouTube Music × Sonos"),
                ..Default::default()
            });
            let _ = controls.set_playback(MediaPlayback::Paused { progress: None });
        }

        Self {
            controls: Mutex::new(controls_opt),
        }
    }

    pub fn update_now_playing(
        &self,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: Option<&str>,
        is_playing: bool,
    ) {
        if let Ok(mut guard) = self.controls.lock() {
            if let Some(ref mut controls) = *guard {
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(title),
                    artist: if artist.is_empty() {
                        None
                    } else {
                        Some(artist)
                    },
                    album: if album.is_empty() { None } else { Some(album) },
                    cover_url,
                    ..Default::default()
                });

                let playback = if is_playing {
                    MediaPlayback::Playing { progress: None }
                } else {
                    MediaPlayback::Paused { progress: None }
                };
                let _ = controls.set_playback(playback);
            }
        }
    }
}

