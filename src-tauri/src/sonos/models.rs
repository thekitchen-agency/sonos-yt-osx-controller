use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SonosDevice {
    pub ip: String,
    pub friendly_name: String,
    pub room_name: String,
    pub model_name: String,
    pub udn: String,
    pub location: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStatus {
    pub ip: String,
    pub transport_state: String,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_art_uri: Option<String>,
    pub track_uri: String,
    pub duration: String,
    pub rel_time: String,
    pub volume: u16,
}

impl Default for PlaybackStatus {
    fn default() -> Self {
        Self {
            ip: String::new(),
            transport_state: "STOPPED".to_string(),
            is_playing: false,
            title: "Not Playing".to_string(),
            artist: String::new(),
            album: String::new(),
            album_art_uri: None,
            track_uri: String::new(),
            duration: "0:00:00".to_string(),
            rel_time: "0:00:00".to_string(),
            volume: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SonosFavoriteItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(alias = "album_art_uri")]
    pub album_art_uri: Option<String>,
    #[serde(alias = "res_uri")]
    pub uri: String,
    #[serde(default)]
    pub metadata: String,
}

fn default_yt_category() -> String {
    "single".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct YtTrackResult {
    #[serde(alias = "video_id")]
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration: String,
    #[serde(alias = "thumbnail_url")]
    pub thumbnail_url: Option<String>,
    #[serde(default = "default_yt_category")]
    pub category: String,
    #[serde(default, alias = "playlist_id")]
    pub playlist_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SonosZoneMember {
    pub uuid: String,
    pub ip: String,
    pub room_name: String,
    pub is_coordinator: bool,
    pub volume: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SonosZoneGroup {
    pub coordinator_uuid: String,
    pub coordinator_ip: String,
    pub coordinator_name: String,
    pub members: Vec<SonosZoneMember>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct YtLyricsResult {
    pub lyrics: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct YtCookieStatus {
    pub browser: String,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct SonosControllerState {
    pub active_devices: Vec<SonosDevice>,
    pub current_coordinator: Option<String>,
    pub playback_status: HashMap<String, PlaybackStatus>,
    pub proxy_port: u16,
}

pub type SharedSonosState = RwLock<SonosControllerState>;
