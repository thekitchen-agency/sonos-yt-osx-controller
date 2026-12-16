use crate::media_keys::MacMediaController;
use crate::sonos::discovery::discover_sonos_devices;
use crate::sonos::models::{
    PlaybackStatus, SharedSonosState, SonosDevice, SonosFavoriteItem, SonosZoneGroup,
    YtCookieStatus, YtLyricsResult, YtTrackResult,
};
use crate::sonos::soap::{
    av_become_standalone_coordinator, av_join_group, av_leave_group, av_next, av_pause, av_play,
    av_previous, av_seek, av_set_next_transport_uri, av_set_transport_uri, browse_favorites,
    fetch_playback_status, get_zone_groups_with_volumes, play_favorite, rc_set_volume,
};
use crate::streamer::{
    build_youtube_didl_metadata, check_youtube_cookie_session, detect_local_lan_ip,
    ensure_youtube_audio_url_cached, get_youtube_collection_tracks,
    get_youtube_personal_liked_tracks, get_youtube_recommended_playlists, get_youtube_track_lyrics,
    is_valid_video_id, search_youtube_tracks, set_cookies_browser_pref, start_stream_proxy_server,
};
use tauri::State;

#[tauri::command]
pub async fn discover_devices(
    state: State<'_, SharedSonosState>,
) -> Result<Vec<SonosDevice>, String> {
    let devices = discover_sonos_devices().await?;
    let mut guard = state.write().await;
    guard.active_devices = devices.clone();
    if guard.current_coordinator.is_none() {
        guard.current_coordinator = devices.first().map(|d| d.ip.clone());
    }
    Ok(devices)
}

#[tauri::command]
pub async fn get_playback_status(
    ip: String,
    state: State<'_, SharedSonosState>,
    media: State<'_, MacMediaController>,
) -> Result<PlaybackStatus, String> {
    let status = fetch_playback_status(&ip).await?;
    media.update_now_playing(
        &status.title,
        &status.artist,
        &status.album,
        status.album_art_uri.as_deref(),
        status.is_playing,
    );
    let mut guard = state.write().await;
    guard.current_coordinator = Some(ip.clone());
    guard.playback_status.insert(ip, status.clone());
    Ok(status)
}

#[tauri::command]
pub async fn play(
    ip: String,
    state: State<'_, SharedSonosState>,
    media: State<'_, MacMediaController>,
) -> Result<(), String> {
    if av_play(&ip).await.is_err() {
        let _ = av_become_standalone_coordinator(&ip).await;
        av_play(&ip).await?;
    }
    let mut guard = state.write().await;
    guard.current_coordinator = Some(ip.clone());
    if let Some(status) = guard.playback_status.get_mut(&ip) {
        status.is_playing = true;
        status.transport_state = "PLAYING".to_string();
        media.update_now_playing(
            &status.title,
            &status.artist,
            &status.album,
            status.album_art_uri.as_deref(),
            true,
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn pause(
    ip: String,
    state: State<'_, SharedSonosState>,
    media: State<'_, MacMediaController>,
) -> Result<(), String> {
    av_pause(&ip).await?;
    let mut guard = state.write().await;
    guard.current_coordinator = Some(ip.clone());
    if let Some(status) = guard.playback_status.get_mut(&ip) {
        status.is_playing = false;
        status.transport_state = "PAUSED_PLAYBACK".to_string();
        media.update_now_playing(
            &status.title,
            &status.artist,
            &status.album,
            status.album_art_uri.as_deref(),
            false,
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn next(ip: String, state: State<'_, SharedSonosState>) -> Result<(), String> {
    av_next(&ip).await?;
    let mut guard = state.write().await;
    guard.current_coordinator = Some(ip);
    Ok(())
}

#[tauri::command]
pub async fn previous(ip: String, state: State<'_, SharedSonosState>) -> Result<(), String> {
    av_previous(&ip).await?;
    let mut guard = state.write().await;
    guard.current_coordinator = Some(ip);
    Ok(())
}

#[tauri::command]
pub async fn set_volume(
    ip: String,
    volume: u16,
    state: State<'_, SharedSonosState>,
) -> Result<(), String> {
    rc_set_volume(&ip, volume).await?;
    let mut guard = state.write().await;
    guard.current_coordinator = Some(ip.clone());
    if let Some(status) = guard.playback_status.get_mut(&ip) {
        status.volume = volume.min(100);
    }
    Ok(())
}

#[tauri::command]
pub async fn seek_track(
    speaker_ip: String,
    position_secs: u64,
    video_id: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    state: State<'_, SharedSonosState>,
) -> Result<(), String> {
    if let Some(vid) = video_id.filter(|v| is_valid_video_id(v)) {
        ensure_youtube_audio_url_cached(&vid).await?;
        let proxy_port = {
            let guard = state.read().await;
            guard.proxy_port
        };
        let active_port = if proxy_port == 0 {
            let port = start_stream_proxy_server().await?;
            let mut guard = state.write().await;
            guard.proxy_port = port;
            port
        } else {
            proxy_port
        };

        let lan_ip = detect_local_lan_ip()?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let http_stream_url = format!(
            "http://{lan_ip}:{active_port}/stream/{vid}.mp3?start={position_secs}&t={ts}"
        );
        let track_title = title.unwrap_or_else(|| "YouTube Music".to_string());
        let track_artist = artist.unwrap_or_else(|| "YouTube Music".to_string());
        let didl_metadata =
            build_youtube_didl_metadata(&vid, &http_stream_url, &track_title, &track_artist);

        let mut played_ok = false;
        if av_set_transport_uri(&speaker_ip, &http_stream_url, &didl_metadata)
            .await
            .is_ok()
            && av_play(&speaker_ip).await.is_ok()
        {
            played_ok = true;
        }
        if !played_ok {
            let radio_uri = format!(
                "x-rincon-mp3radio://{lan_ip}:{active_port}/stream/{vid}.mp3?start={position_secs}&t={ts}"
            );
            av_set_transport_uri(&speaker_ip, &radio_uri, &didl_metadata).await?;
            av_play(&speaker_ip).await?;
        }
        return Ok(());
    }

    let hours = position_secs / 3600;
    let mins = (position_secs % 3600) / 60;
    let secs = position_secs % 60;
    let target_hms = format!("{hours}:{mins:02}:{secs:02}");
    av_seek(&speaker_ip, &target_hms).await
}

#[tauri::command]
pub async fn get_sonos_favorites(speaker_ip: String) -> Result<Vec<SonosFavoriteItem>, String> {
    browse_favorites(&speaker_ip).await
}

#[tauri::command]
pub async fn play_sonos_favorite(
    speaker_ip: String,
    item: SonosFavoriteItem,
    state: State<'_, SharedSonosState>,
) -> Result<(), String> {
    play_favorite(&speaker_ip, item).await?;
    let mut guard = state.write().await;
    guard.current_coordinator = Some(speaker_ip);
    Ok(())
}

#[tauri::command]
pub async fn search_youtube_music(
    query: String,
    page: Option<u32>,
    category: Option<String>,
) -> Result<Vec<YtTrackResult>, String> {
    search_youtube_tracks(&query, page.unwrap_or(1), category.as_deref()).await
}

#[tauri::command]
pub async fn get_youtube_playlist_tracks(
    playlist_id: String,
) -> Result<Vec<YtTrackResult>, String> {
    get_youtube_collection_tracks(&playlist_id).await
}

#[tauri::command]
pub async fn get_youtube_recommended() -> Result<Vec<YtTrackResult>, String> {
    get_youtube_recommended_playlists().await
}

#[tauri::command]
pub async fn get_youtube_liked_music() -> Result<Vec<YtTrackResult>, String> {
    get_youtube_personal_liked_tracks().await
}

#[tauri::command]
pub async fn get_youtube_lyrics(video_id: String) -> Result<YtLyricsResult, String> {
    get_youtube_track_lyrics(&video_id).await
}

#[tauri::command]
pub async fn get_zone_groups(speaker_ip: String) -> Result<Vec<SonosZoneGroup>, String> {
    get_zone_groups_with_volumes(&speaker_ip).await
}

#[tauri::command]
pub async fn join_speaker_group(
    member_ip: String,
    coordinator_uuid: String,
) -> Result<(), String> {
    av_join_group(&member_ip, &coordinator_uuid).await
}

#[tauri::command]
pub async fn leave_speaker_group(member_ip: String) -> Result<(), String> {
    av_leave_group(&member_ip).await
}

#[tauri::command]
pub async fn set_yt_cookies_browser(browser: String) -> Result<(), String> {
    set_cookies_browser_pref(&browser);
    Ok(())
}

#[tauri::command]
pub async fn check_yt_cookies_status(browser: String) -> Result<YtCookieStatus, String> {
    check_youtube_cookie_session(&browser).await
}

#[tauri::command]
pub async fn stream_youtube_track(
    speaker_ip: String,
    video_id: String,
    title: String,
    artist: String,
    state: State<'_, SharedSonosState>,
    media: State<'_, MacMediaController>,
) -> Result<(), String> {
    let resolved_vid = if video_id.starts_with("album:") || video_id.starts_with("playlist:") {
        let tracks = get_youtube_collection_tracks(&video_id).await?;
        tracks
            .first()
            .map(|t| t.video_id.clone())
            .ok_or_else(|| "No playable tracks found in album/playlist".to_string())?
    } else {
        video_id
    };

    if !is_valid_video_id(&resolved_vid) {
        return Err("Invalid YouTube video ID".to_string());
    }
    let video_id = resolved_vid;

    // 1. Use cached pre-resolved URL if already warm (<15m), otherwise resolve via yt-dlp.
    ensure_youtube_audio_url_cached(&video_id).await?;

    // 2. Ensure the background Axum stream proxy server is running
    let proxy_port = {
        let guard = state.read().await;
        guard.proxy_port
    };

    let active_port = if proxy_port == 0 {
        let port = start_stream_proxy_server().await?;
        let mut guard = state.write().await;
        guard.proxy_port = port;
        port
    } else {
        proxy_port
    };

    let lan_ip = detect_local_lan_ip()?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let http_stream_url = format!("http://{lan_ip}:{active_port}/stream/{video_id}.mp3?t={ts}");
    let didl_metadata =
        build_youtube_didl_metadata(&video_id, &http_stream_url, &title, &artist);

    // 3. Try playing as an HTTP MP3 track with DIDL metadata; if Sonos returns UPnP 701
    //    (e.g. speaker was grouped as a follower or firmware prefers x-rincon-mp3radio), fallback gracefully.
    let mut played_ok = false;
    if av_set_transport_uri(&speaker_ip, &http_stream_url, &didl_metadata)
        .await
        .is_ok()
    {
        if av_play(&speaker_ip).await.is_ok() {
            played_ok = true;
        }
    }

    if !played_ok {
        let _ = av_become_standalone_coordinator(&speaker_ip).await;
        if av_set_transport_uri(&speaker_ip, &http_stream_url, "")
            .await
            .is_ok()
            && av_play(&speaker_ip).await.is_ok()
        {
            played_ok = true;
        }
    }

    if !played_ok {
        let radio_uri =
            format!("x-rincon-mp3radio://{lan_ip}:{active_port}/stream/{video_id}.mp3?t={ts}");
        av_set_transport_uri(&speaker_ip, &radio_uri, &didl_metadata).await?;
        av_play(&speaker_ip).await?;
    }

    let thumb = format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg");
    media.update_now_playing(&title, &artist, "YouTube Music", Some(&thumb), true);

    let mut guard = state.write().await;
    guard.current_coordinator = Some(speaker_ip.clone());
    let entry = guard.playback_status.entry(speaker_ip.clone()).or_default();
    entry.ip = speaker_ip;
    entry.is_playing = true;
    entry.transport_state = "PLAYING".to_string();
    entry.title = title;
    entry.artist = artist;
    entry.album = "YouTube Music".to_string();
    entry.album_art_uri = Some(thumb);
    entry.track_uri = http_stream_url;

    Ok(())
}

/// Pre-resolve a queued YouTube track's audio URL in the background so switching to it is instant.
#[tauri::command]
pub async fn prefetch_youtube_track(video_id: String) -> Result<(), String> {
    if !is_valid_video_id(&video_id) {
        return Ok(());
    }
    ensure_youtube_audio_url_cached(&video_id).await.map(|_| ())
}

/// Pre-resolve and stage the next track on Sonos via `SetNextAVTransportURI` for seamless transitions.
#[tauri::command]
pub async fn queue_next_youtube_track(
    speaker_ip: String,
    video_id: String,
    title: String,
    artist: String,
    state: State<'_, SharedSonosState>,
) -> Result<(), String> {
    if !is_valid_video_id(&video_id) {
        return Err("Invalid YouTube video ID".to_string());
    }

    ensure_youtube_audio_url_cached(&video_id).await?;

    let proxy_port = {
        let guard = state.read().await;
        guard.proxy_port
    };
    let active_port = if proxy_port == 0 {
        let port = start_stream_proxy_server().await?;
        let mut guard = state.write().await;
        guard.proxy_port = port;
        port
    } else {
        proxy_port
    };

    let lan_ip = detect_local_lan_ip()?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let next_url = format!("http://{lan_ip}:{active_port}/stream/{video_id}.mp3?t={ts}");
    let didl_metadata = build_youtube_didl_metadata(&video_id, &next_url, &title, &artist);

    av_set_next_transport_uri(&speaker_ip, &next_url, &didl_metadata).await
}
