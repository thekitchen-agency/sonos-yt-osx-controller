use crate::sonos::models::YtTrackResult;
use crate::sonos::soap::xml_escape;
use axum::{
    body::Body,
    extract::Path,
    http::{header, HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use reqwest::Client;
use serde_json::Value;
use std::collections::HashMap;
use std::net::UdpSocket;
use std::process::Stdio;
use std::sync::{LazyLock, RwLock};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio_util::io::ReaderStream;

/// Global browser preference for `--cookies-from-browser` so the Axum stream handler
/// can authenticate with the user's YouTube Premium session.
static YT_COOKIES_BROWSER: LazyLock<RwLock<String>> =
    LazyLock::new(|| RwLock::new("auto".to_string()));

/// Cache of pre-resolved direct YouTube audio URLs keyed by `video_id`.
/// Pre-resolving before calling Sonos `SetAVTransportURI` + `Play` ensures Sonos's
/// HTTP `HEAD`/`GET` request receives headers in milliseconds instead of timing out with UPnP 701.
static RESOLVED_STREAM_URLS: LazyLock<RwLock<HashMap<String, String>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Cache of YouTube InnerTube continuation tokens keyed by `"{query}::{category}"` for infinite pagination.
static SEARCH_CONTINUATIONS: LazyLock<RwLock<HashMap<String, String>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn set_cookies_browser_pref(browser: &str) {
    if let Ok(mut guard) = YT_COOKIES_BROWSER.write() {
        *guard = browser.trim().to_lowercase();
    }
}

pub fn get_cookies_browser_pref() -> String {
    YT_COOKIES_BROWSER
        .read()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "auto".to_string())
}

/// Build an enriched `PATH` environment variable for macOS `.app` bundles launched from Finder/Dock,
/// ensuring `/opt/homebrew/bin` (Python 3.11+, ffmpeg, yt-dlp) is always searched before `/usr/bin` (Xcode Python 3.9).
pub fn enriched_path_env() -> String {
    let existing = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let mut parts = vec![
        "/opt/homebrew/bin".to_string(),
        "/opt/homebrew/sbin".to_string(),
        "/usr/local/bin".to_string(),
        "/Library/Frameworks/Python.framework/Versions/3.11/bin".to_string(),
    ];
    if !home.is_empty() {
        parts.insert(0, format!("{home}/.pyenv/shims"));
    }
    if !existing.is_empty() {
        parts.push(existing);
    } else {
        parts.push("/usr/bin:/bin:/usr/sbin:/sbin".to_string());
    }
    parts.join(":")
}

/// Candidate paths for `yt-dlp` on macOS (Homebrew Apple Silicon, Intel, and system PATH).
fn resolve_yt_dlp_bin() -> Option<String> {
    for candidate in ["/opt/homebrew/bin/yt-dlp", "/usr/local/bin/yt-dlp"] {
        if std::path::Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
    }
    if std::process::Command::new("yt-dlp")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
    {
        return Some("yt-dlp".to_string());
    }
    None
}

/// Candidate paths for `ffmpeg` on macOS.
fn resolve_ffmpeg_bin() -> Option<String> {
    for candidate in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
        if std::path::Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
    }
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
    {
        return Some("ffmpeg".to_string());
    }
    None
}

/// Return ordered candidate `--cookies-from-browser` arguments based on user preference
/// and detected macOS browser profile directories.
fn resolve_cookie_browser_candidates() -> Vec<Option<String>> {
    let pref = get_cookies_browser_pref();
    let home = std::env::var("HOME").unwrap_or_default();
    let arc_profile = format!("{home}/Library/Application Support/Arc/User Data");

    match pref.as_str() {
        "none" | "auto" | "" => vec![None],
        "arc" => vec![Some(format!("chrome:{arc_profile}")), None],
        "chrome" | "safari" | "brave" | "firefox" | "edge" | "vivaldi" => {
            vec![Some(pref), None]
        }
        _ => vec![None],
    }
}

/// Pre-resolve and cache the direct YouTube audio stream URL for `video_id` before telling Sonos to play.
pub async fn resolve_youtube_audio_url(video_id: &str) -> Result<String, String> {
    let yt_bin = resolve_yt_dlp_bin().ok_or_else(|| {
        "yt-dlp is not installed yet (Homebrew is installing it or run `brew install yt-dlp`)"
            .to_string()
    })?;

    let yt_url = format!("https://music.youtube.com/watch?v={video_id}");
    let cookie_candidates = resolve_cookie_browser_candidates();

    let mut last_err = String::new();

    for cookie_opt in &cookie_candidates {
        let mut cmd = Command::new(&yt_bin);
        cmd.env("PATH", enriched_path_env());
        cmd.args([
            "-f",
            "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio",
            "--no-playlist",
            "--no-warnings",
        ]);
        if let Some(browser_spec) = cookie_opt {
            cmd.args(["--cookies-from-browser", browser_spec]);
        }
        cmd.args(["-g", &yt_url]);

        match cmd.output().await {
            Ok(output) if output.status.success() => {
                if let Ok(stdout_str) = String::from_utf8(output.stdout) {
                    if let Some(direct_url) = stdout_str.lines().next().map(str::trim) {
                        if !direct_url.is_empty() {
                            if let Ok(mut cache) = RESOLVED_STREAM_URLS.write() {
                                cache.insert(video_id.to_string(), direct_url.to_string());
                            }
                            return Ok(direct_url.to_string());
                        }
                    }
                }
            }
            Ok(output) => {
                last_err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }

    Err(format!(
        "Failed to resolve YouTube audio stream for {video_id}: {last_err}"
    ))
}

/// Validate that a YouTube `video_id` contains only safe URL characters.
pub fn is_valid_video_id(video_id: &str) -> bool {
    let len = video_id.len();
    (6..=24).contains(&len)
        && video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Detect the host Mac's local LAN IPv4 address (e.g. `192.168.x.x`) using OS routing table lookup.
pub fn detect_local_lan_ip() -> Result<String, String> {
    let socket = UdpSocket::bind("0.0.0.0:0")
        .map_err(|e| format!("Failed to bind UDP socket for LAN IP detection: {e}"))?;
    socket
        .connect("8.8.8.8:80")
        .map_err(|e| format!("Failed to determine local LAN route: {e}"))?;
    let local_addr = socket
        .local_addr()
        .map_err(|e| format!("Failed to read local socket address: {e}"))?;
    Ok(local_addr.ip().to_string())
}

/// Format duration in seconds (`f64` or `u64`) into `M:SS` or `H:MM:SS`.
pub fn format_duration_seconds(seconds: u64) -> String {
    let hours = seconds / 3600;
    let mins = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

/// Build DIDL-Lite XML metadata for streaming an ad-hoc YouTube track to Sonos via `SetAVTransportURI`.
pub fn build_youtube_didl_metadata(
    video_id: &str,
    stream_url: &str,
    title: &str,
    artist: &str,
) -> String {
    let escaped_title = xml_escape(title);
    let escaped_artist = xml_escape(artist);
    let escaped_stream_url = xml_escape(stream_url);
    let thumb_url = format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg");

    format!(
        r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"><item id="yt-{video_id}" parentID="0" restricted="true"><dc:title>{escaped_title}</dc:title><dc:creator>{escaped_artist}</dc:creator><upnp:album>YouTube Music</upnp:album><upnp:albumArtURI>{thumb_url}</upnp:albumArtURI><upnp:class>object.item.audioItem.musicTrack</upnp:class><res protocolInfo="http-get:*:audio/mpeg:*">{escaped_stream_url}</res></item></DIDL-Lite>"#
    )
}

/// Spin up a background Axum HTTP proxy server bound to `0.0.0.0:0` and return the assigned port.
pub async fn start_stream_proxy_server() -> Result<u16, String> {
    let app = Router::new().route("/stream/:video_id", get(handle_stream_request));

    let listener = TcpListener::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Failed to bind local stream proxy server: {e}"))?;

    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to inspect proxy server local address: {e}"))?
        .port();

    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            eprintln!("Local audio stream proxy error: {err}");
        }
    });

    Ok(port)
}

/// Axum handler for `GET /stream/:video_id` (and `HEAD /stream/:video_id`).
/// Supports optional `?start=<seconds>` query parameter for instant scrubbing/seeking via `ffmpeg -ss`.
/// Serves a real-time 192kbps `audio/mpeg` (MP3) stream transcoded via `ffmpeg` from the pre-resolved
/// YouTube audio URL so Sonos hardware decoders never reject WebM/Opus or DASH fragmented MP4 with UPnP 701.
async fn handle_stream_request(
    method: Method,
    Path(video_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let clean_id = video_id
        .split('.')
        .next()
        .unwrap_or(&video_id)
        .trim()
        .to_string();

    if !is_valid_video_id(&clean_id) {
        return (StatusCode::BAD_REQUEST, "Invalid YouTube video ID").into_response();
    }

    let start_secs: u64 = uri
        .query()
        .and_then(|q| {
            q.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                if k == "start" {
                    v.parse::<u64>().ok()
                } else {
                    None
                }
            })
        })
        .unwrap_or(0);

    // Respond instantaneously to Sonos HEAD probes so AVTransport never times out
    if method == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "audio/mpeg")
            .header(header::ACCEPT_RANGES, "none")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::OK.into_response());
    }

    // Retrieve pre-resolved URL from cache, or resolve now if uncached
    let cached_url = RESOLVED_STREAM_URLS
        .read()
        .ok()
        .and_then(|map| map.get(&clean_id).cloned());

    let direct_url = match cached_url {
        Some(url) => url,
        None => match resolve_youtube_audio_url(&clean_id).await {
            Ok(url) => url,
            Err(err) => {
                return (StatusCode::BAD_GATEWAY, err).into_response();
            }
        },
    };

    // Preferred path: real-time MP3 transcode via ffmpeg (`audio/mpeg`) for 100% Sonos compatibility
    if let Some(ffmpeg_bin) = resolve_ffmpeg_bin() {
        let mut cmd = Command::new(&ffmpeg_bin);
        cmd.env("PATH", enriched_path_env());
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_delay_max",
            "5",
        ]);
        if start_secs > 0 {
            cmd.args(["-ss", &start_secs.to_string()]);
        }
        cmd.args([
            "-i",
            &direct_url,
            "-vn",
            "-acodec",
            "libmp3lame",
            "-ab",
            "192k",
            "-ar",
            "44100",
            "-ac",
            "2",
            "-f",
            "mp3",
            "pipe:1",
        ]);

        if let Ok(mut child) = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
            if let Some(stdout) = child.stdout.take() {
                let reader_stream = ReaderStream::new(stdout);
                let body = Body::from_stream(reader_stream);
                return Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "audio/mpeg")
                    .header(header::ACCEPT_RANGES, "none")
                    .header(header::CACHE_CONTROL, "no-cache")
                    .body(body)
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        }
    }

    // Fallback: proxy upstream audio stream directly
    match proxy_direct_audio_url(&direct_url, &headers).await {
        Ok(resp) => resp,
        Err(err) => (StatusCode::BAD_GATEWAY, err).into_response(),
    }
}

/// Proxy the direct audio URL returned by `yt-dlp -g` back to the Sonos speaker.
async fn proxy_direct_audio_url(
    direct_url: &str,
    incoming_headers: &HeaderMap,
) -> Result<Response, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client.get(direct_url);
    if let Some(range) = incoming_headers.get(header::RANGE) {
        req = req.header(header::RANGE, range.clone());
    }

    let upstream = req.send().await.map_err(|e| e.to_string())?;
    if !upstream.status().is_success() && upstream.status() != reqwest::StatusCode::PARTIAL_CONTENT
    {
        return Err(format!("Upstream returned HTTP {}", upstream.status()));
    }

    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::OK);
    let content_type = upstream
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/mp4")
        .to_string();
    let content_length = upstream
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let content_range = upstream
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let stream = upstream.bytes_stream();
    let body = Body::from_stream(stream);

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes");

    if let Some(len) = content_length {
        builder = builder.header(header::CONTENT_LENGTH, len);
    }
    if let Some(range) = content_range {
        builder = builder.header(header::CONTENT_RANGE, range);
    }

    builder.body(body).map_err(|e| e.to_string())
}

/// Search YouTube Music for tracks, albums, and playlists matching `query`.
/// Supports multi-page browsing via YouTube InnerTube continuation tokens (`page >= 2`)
/// and optional category filtering (`"all"`, `"single"`, `"album"`, `"playlist"`).
pub async fn search_youtube_tracks(
    query: &str,
    page: u32,
    category_filter: Option<&str>,
) -> Result<Vec<YtTrackResult>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let filter = category_filter.unwrap_or("all");
    let page_num = page.max(1);

    let want_singles = filter == "all" || filter == "single";
    let want_albums = filter == "all" || filter == "album";
    let want_playlists = filter == "all" || filter == "playlist";

    let singles_fut = async {
        if want_singles {
            fetch_category_page(trimmed, "single", page_num, 25).await
        } else {
            Ok(Vec::new())
        }
    };
    let albums_fut = async {
        if want_albums {
            fetch_category_page(trimmed, "album", page_num, 16).await
        } else {
            Ok(Vec::new())
        }
    };
    let playlists_fut = async {
        if want_playlists {
            fetch_category_page(trimmed, "playlist", page_num, 16).await
        } else {
            Ok(Vec::new())
        }
    };

    let (singles_res, albums_res, playlists_res) =
        tokio::join!(singles_fut, albums_fut, playlists_fut);

    let mut combined = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for group in [singles_res, albums_res, playlists_res].into_iter().flatten() {
        for item in group {
            if seen_ids.insert(format!("{}:{}", item.category, item.video_id)) {
                combined.push(item);
            }
        }
    }

    if !combined.is_empty() {
        return Ok(combined);
    }

    if let Some(yt_bin) = resolve_yt_dlp_bin() {
        let count = (page_num * 20).min(60);
        let search_spec = format!("ytsearch{count}:{trimmed}");
        if let Ok(output) = Command::new(&yt_bin)
            .env("PATH", enriched_path_env())
            .args([
                &search_spec,
                "--flat-playlist",
                "--dump-json",
                "--no-warnings",
            ])
            .output()
            .await
        {
            if output.status.success() {
                if let Ok(stdout_str) = String::from_utf8(output.stdout) {
                    let parsed = parse_yt_dlp_json_lines(&stdout_str);
                    if !parsed.is_empty() {
                        return Ok(parsed);
                    }
                }
            }
        }
    }

    Err("No YouTube Music results found".to_string())
}

async fn fetch_category_page(
    base_query: &str,
    category: &str,
    page: u32,
    limit: usize,
) -> Result<Vec<YtTrackResult>, String> {
    let cont_key = format!("{}::{}", base_query.to_lowercase(), category);

    // If loading page > 1, try YouTube Music InnerTube continuation token first
    if page > 1 {
        let token_opt = SEARCH_CONTINUATIONS
            .read()
            .ok()
            .and_then(|map| map.get(&cont_key).cloned());

        if let Some(token) = token_opt {
            if let Ok((items, next_token)) =
                fetch_youtube_continuation(&token, category, limit).await
            {
                if let Some(nt) = next_token {
                    if let Ok(mut map) = SEARCH_CONTINUATIONS.write() {
                        map.insert(cont_key.clone(), nt);
                    }
                }
                if !items.is_empty() {
                    return Ok(items);
                }
            }
        }
    }

    let (items, next_token) = search_youtube_http_category(base_query, category, limit).await?;
    if let Some(nt) = next_token {
        if let Ok(mut map) = SEARCH_CONTINUATIONS.write() {
            map.insert(cont_key, nt);
        }
    }
    Ok(items)
}

/// Classify a track title/duration into `"single"`, `"album"`, or `"playlist"` when parsing generic JSON.
fn infer_category(title: &str, duration_secs: Option<f64>) -> String {
    let lower = title.to_lowercase();
    if lower.contains("playlist") || lower.contains("mix") || lower.contains("radio") {
        "playlist".to_string()
    } else if lower.contains("full album")
        || lower.contains("(album)")
        || lower.contains("[album]")
        || duration_secs.unwrap_or(0.0) >= 1200.0
    {
        "album".to_string()
    } else {
        "single".to_string()
    }
}

/// Parse newline-delimited JSON objects emitted by `yt-dlp --flat-playlist --dump-json`.
pub fn parse_yt_dlp_json_lines(jsonl: &str) -> Vec<YtTrackResult> {
    let mut results = Vec::new();

    for line in jsonl.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            continue;
        };

        let Some(video_id) = val.get("id").and_then(|v| v.as_str()).map(str::to_string) else {
            continue;
        };
        if !is_valid_video_id(&video_id) {
            continue;
        }

        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled Track")
            .to_string();

        let artist = val
            .get("uploader")
            .or_else(|| val.get("channel"))
            .or_else(|| val.get("artist"))
            .and_then(|v| v.as_str())
            .unwrap_or("YouTube Music")
            .to_string();

        let duration_secs = val.get("duration").and_then(|v| v.as_f64());
        let duration = if let Some(dur_str) = val.get("duration_string").and_then(|v| v.as_str()) {
            dur_str.to_string()
        } else if let Some(secs) = duration_secs {
            format_duration_seconds(secs.round() as u64)
        } else {
            "0:00".to_string()
        };

        let thumbnail_url = val
            .get("thumbnails")
            .and_then(|t| t.as_array())
            .and_then(|arr| arr.last())
            .and_then(|item| item.get("url"))
            .and_then(|u| u.as_str())
            .map(str::to_string)
            .or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")));

        let category = infer_category(&title, duration_secs);

        results.push(YtTrackResult {
            video_id,
            title,
            artist,
            duration,
            thumbnail_url,
            category,
            playlist_id: None,
        });
    }

    results
}

/// Upgrade YouTube Music square artwork URLs (e.g. `=w60-h60-...` or `=w120-h120-...`) to crisp 544x544 covers.
fn upgrade_ytm_thumbnail(raw_url: &str) -> String {
    if raw_url.contains("googleusercontent.com") || raw_url.contains("ggpht.com") {
        if let Some(eq_idx) = raw_url.rfind('=') {
            return format!("{}=w544-h544-l90-rj", &raw_url[..eq_idx]);
        }
    }
    raw_url.to_string()
}

/// Concatenate all `.text` runs inside a YouTube Music `runs` array.
fn concat_runs(runs_val: Option<&Value>) -> String {
    let Some(arr) = runs_val.and_then(|v| v.as_array()) else {
        return String::new();
    };
    let mut out = String::new();
    for item in arr {
        if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
            out.push_str(t);
        }
    }
    out.trim().to_string()
}

/// Query real YouTube Music (`https://music.youtube.com/youtubei/v1/search`) using the `WEB_REMIX` client
/// and category filter `params` for Songs (`"single"`), Official Albums (`"album"`), or Playlists (`"playlist"`).
async fn search_youtube_http_category(
    base_query: &str,
    category: &str,
    limit: usize,
) -> Result<(Vec<YtTrackResult>, Option<String>), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    // YouTube Music WEB_REMIX search filter params:
    // - Songs: "EgWKAQIIAWoKEAMQBBAJEAoQBQ=="
    // - Albums: "EgWKAQIYAWoKEAMQBBAJEAoQBQ=="
    // - Community Playlists: "EgeKAQQoAEABahAQBRAKEAMQCRAEEBAQFRAR"
    let (ytm_query, params) = match category {
        "album" => {
            let lower = base_query.to_lowercase();
            let q = if lower.contains("album") {
                base_query.to_string()
            } else {
                format!("{base_query} albums")
            };
            (q, "EgWKAQIYAWoKEAMQBBAJEAoQBQ==")
        }
        "playlist" => (
            base_query.to_string(),
            "EgeKAQQoAEABahAQBRAKEAMQCRAEEBAQFRAR",
        ),
        _ => (base_query.to_string(), "EgWKAQIIAWoKEAMQBBAJEAoQBQ=="),
    };

    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250317.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": ytm_query,
        "params": params
    });

    let resp_text = client
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::ORIGIN, "https://music.youtube.com")
        .header(reqwest::header::REFERER, "https://music.youtube.com/")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|e| format!("YouTube Music search request failed: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read YouTube Music search response: {e}"))?;

    let json_val: Value = serde_json::from_str(&resp_text)
        .map_err(|e| format!("Failed to parse YouTube Music search JSON: {e}"))?;

    let mut tracks = Vec::new();
    collect_renderers_for_category(&json_val, category, limit, &mut tracks);
    let next_token = find_continuation_token(&json_val);
    Ok((tracks, next_token))
}

/// Fetch the next page of YouTube Music search results using `WEB_REMIX` `/youtubei/v1/search` continuation API.
async fn fetch_youtube_continuation(
    continuation_token: &str,
    category: &str,
    limit: usize,
) -> Result<(Vec<YtTrackResult>, Option<String>), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250317.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "continuation": continuation_token
    });

    let resp_text = client
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::ORIGIN, "https://music.youtube.com")
        .header(reqwest::header::REFERER, "https://music.youtube.com/")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|e| format!("YouTube Music continuation request failed: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read YouTube Music continuation response: {e}"))?;

    let json_val: Value = serde_json::from_str(&resp_text)
        .map_err(|e| format!("Failed to parse YouTube Music continuation JSON: {e}"))?;

    let mut tracks = Vec::new();
    collect_renderers_for_category(&json_val, category, limit, &mut tracks);
    let next_token = find_continuation_token(&json_val);
    Ok((tracks, next_token))
}

/// Resolve all individual tracks inside a YouTube Music Album (`OLAK5uy_...`) or Playlist (`PL...`)
/// via YouTube Music's `WEB_REMIX` `/youtubei/v1/next` endpoint.
pub async fn get_youtube_collection_tracks(playlist_id: &str) -> Result<Vec<YtTrackResult>, String> {
    let clean_pid = playlist_id
        .trim()
        .trim_start_matches("album:")
        .trim_start_matches("playlist:")
        .trim_start_matches("VL")
        .to_string();

    if clean_pid.is_empty() {
        return Err("Empty album or playlist ID".to_string());
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250317.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "playlistId": clean_pid
    });

    let resp_text = client
        .post("https://music.youtube.com/youtubei/v1/next?prettyPrint=false")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::ORIGIN, "https://music.youtube.com")
        .header(reqwest::header::REFERER, "https://music.youtube.com/")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|e| format!("Failed to fetch album/playlist tracks: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read album/playlist response: {e}"))?;

    let json_val: Value = serde_json::from_str(&resp_text)
        .map_err(|e| format!("Failed to parse album/playlist JSON: {e}"))?;

    let mut tracks = Vec::new();
    collect_playlist_panel_tracks(&json_val, &clean_pid, &mut tracks);

    if tracks.is_empty() {
        return Err("No playable tracks found in this album or playlist".to_string());
    }

    Ok(tracks)
}

fn collect_playlist_panel_tracks(
    value: &Value,
    playlist_id: &str,
    out: &mut Vec<YtTrackResult>,
) {
    match value {
        Value::Object(map) => {
            if let Some(ppvr) = map.get("playlistPanelVideoRenderer") {
                if let Some(video_id) = ppvr.get("videoId").and_then(|v| v.as_str()) {
                    if is_valid_video_id(video_id) {
                        let title = concat_runs(ppvr.pointer("/title/runs"));
                        let raw_byline = concat_runs(
                            ppvr.pointer("/longBylineText/runs")
                                .or_else(|| ppvr.pointer("/shortBylineText/runs")),
                        );
                        let duration = concat_runs(ppvr.pointer("/lengthText/runs"));
                        let artist = raw_byline
                            .split(" • ")
                            .take(2)
                            .collect::<Vec<_>>()
                            .join(" • ");

                        let thumbnail_url = ppvr
                            .pointer("/thumbnail/thumbnails")
                            .and_then(|t| t.as_array())
                            .and_then(|arr| arr.last())
                            .and_then(|item| item.get("url"))
                            .and_then(|u| u.as_str())
                            .map(upgrade_ytm_thumbnail)
                            .or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")));

                        out.push(YtTrackResult {
                            video_id: video_id.to_string(),
                            title: if title.is_empty() {
                                "Untitled Track".to_string()
                            } else {
                                title
                            },
                            artist: if artist.is_empty() {
                                "YouTube Music".to_string()
                            } else {
                                artist
                            },
                            duration: if duration.is_empty() {
                                "3:30".to_string()
                            } else {
                                duration
                            },
                            thumbnail_url,
                            category: "single".to_string(),
                            playlist_id: Some(playlist_id.to_string()),
                        });
                    }
                }
            }
            for v in map.values() {
                collect_playlist_panel_tracks(v, playlist_id, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_playlist_panel_tracks(item, playlist_id, out);
            }
        }
        _ => {}
    }
}

fn find_continuation_token(value: &Value) -> Option<String> {
    if let Some(token) = value
        .pointer("/nextContinuationData/continuation")
        .or_else(|| value.pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token"))
        .and_then(|v| v.as_str())
    {
        if !token.is_empty() {
            return Some(token.to_string());
        }
    }
    match value {
        Value::Object(map) => {
            for v in map.values() {
                if let Some(found) = find_continuation_token(v) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for item in arr {
                if let Some(found) = find_continuation_token(item) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

fn collect_renderers_for_category(
    value: &Value,
    category: &str,
    limit: usize,
    out: &mut Vec<YtTrackResult>,
) {
    if out.len() >= limit {
        return;
    }
    match value {
        Value::Object(map) => {
            // Primary YouTube Music WEB_REMIX renderer: musicResponsiveListItemRenderer
            if let Some(mrlir) = map.get("musicResponsiveListItemRenderer") {
                if let Some(item) = parse_ytm_responsive_item(mrlir, category) {
                    out.push(item);
                    if out.len() >= limit {
                        return;
                    }
                }
            }

            // Fallback standard YouTube web renderers
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(video_id) = vr.get("videoId").and_then(|v| v.as_str()) {
                    if is_valid_video_id(video_id) {
                        let title = vr
                            .pointer("/title/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Untitled Track")
                            .to_string();
                        let artist = vr
                            .pointer("/ownerText/runs/0/text")
                            .or_else(|| vr.pointer("/longBylineText/runs/0/text"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("YouTube Music")
                            .to_string();
                        let duration = vr
                            .pointer("/lengthText/simpleText")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Live")
                            .to_string();
                        let thumbnail_url = Some(format!(
                            "https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"
                        ));

                        out.push(YtTrackResult {
                            video_id: video_id.to_string(),
                            title,
                            artist,
                            duration,
                            thumbnail_url,
                            category: category.to_string(),
                            playlist_id: None,
                        });
                    }
                }
            }

            for v in map.values() {
                collect_renderers_for_category(v, category, limit, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_renderers_for_category(item, category, limit, out);
            }
        }
        _ => {}
    }
}

/// Parse a YouTube Music `musicResponsiveListItemRenderer` into a `YtTrackResult` for `"single"`, `"album"`, or `"playlist"`.
fn parse_ytm_responsive_item(mrlir: &Value, category: &str) -> Option<YtTrackResult> {
    let flex_cols = mrlir.get("flexColumns")?.as_array()?;
    let col0_runs = flex_cols
        .first()
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs"));
    let col1_runs = flex_cols
        .get(1)
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs"));

    let title = concat_runs(col0_runs);
    if title.is_empty() {
        return None;
    }
    let subtitle = concat_runs(col1_runs);

    let thumbnail_url = mrlir
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|t| t.as_array())
        .and_then(|arr| arr.last())
        .and_then(|item| item.get("url"))
        .and_then(|u| u.as_str())
        .map(upgrade_ytm_thumbnail);

    let direct_vid = mrlir
        .pointer("/playlistItemData/videoId")
        .or_else(|| {
            mrlir.pointer(
                "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId",
            )
        })
        .and_then(|v| v.as_str());

    let watch_playlist_id = mrlir
        .pointer(
            "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchPlaylistEndpoint/playlistId",
        )
        .and_then(|v| v.as_str());

    let browse_id = mrlir
        .pointer("/navigationEndpoint/browseEndpoint/browseId")
        .and_then(|v| v.as_str());

    match category {
        "single" => {
            let vid = direct_vid?;
            if !is_valid_video_id(vid) {
                return None;
            }
            // subtitle format: "Eminem • The Eminem Show • 4:28"
            let parts: Vec<&str> = subtitle.split(" • ").collect();
            let (artist, duration) = if parts.len() >= 2 {
                let last = parts[parts.len() - 1].trim();
                if last.contains(':') && last.len() <= 8 {
                    (parts[..parts.len() - 1].join(" • "), last.to_string())
                } else {
                    (subtitle.clone(), "Track".to_string())
                }
            } else {
                (
                    if subtitle.is_empty() {
                        "YouTube Music".to_string()
                    } else {
                        subtitle
                    },
                    "Track".to_string(),
                )
            };

            Some(YtTrackResult {
                video_id: vid.to_string(),
                title,
                artist,
                duration,
                thumbnail_url: thumbnail_url
                    .or_else(|| Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"))),
                category: "single".to_string(),
                playlist_id: watch_playlist_id.map(str::to_string),
            })
        }
        "album" => {
            let pid = watch_playlist_id.or(browse_id)?;
            // subtitle format: "Album • Eminem • 2000" or "EP • Artist • 2023"
            let parts: Vec<&str> = subtitle.split(" • ").collect();
            // Skip items explicitly marked as "Single" when browsing the Albums section if we have real albums
            if parts.first().map(|s| *s == "Single").unwrap_or(false) {
                return None;
            }
            let artist = if parts.len() >= 2 {
                parts[1].trim().to_string()
            } else if !subtitle.is_empty() {
                subtitle.clone()
            } else {
                "YouTube Music".to_string()
            };
            let year = if parts.len() >= 3 {
                format!("{} Album", parts[parts.len() - 1].trim())
            } else {
                "Album".to_string()
            };

            Some(YtTrackResult {
                video_id: format!("album:{pid}"),
                title,
                artist,
                duration: year,
                thumbnail_url,
                category: "album".to_string(),
                playlist_id: Some(pid.to_string()),
            })
        }
        "playlist" => {
            let pid = watch_playlist_id
                .or_else(|| browse_id.map(|b| b.trim_start_matches("VL")))?;
            // subtitle format: "90s Hip Hop • 18 songs" or "Echo Aura • 3.4K views"
            let parts: Vec<&str> = subtitle.split(" • ").collect();
            let artist = parts
                .first()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "YouTube Music".to_string());
            let duration = if parts.len() >= 2 {
                parts[1..].join(" • ")
            } else {
                "Playlist".to_string()
            };

            Some(YtTrackResult {
                video_id: format!("playlist:{pid}"),
                title,
                artist,
                duration,
                thumbnail_url,
                category: "playlist".to_string(),
                playlist_id: Some(pid.to_string()),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_yt_dlp_json_lines() {
        let sample = r#"{"id": "dQw4w9WgXcQ", "title": "Never Gonna Give You Up", "uploader": "Rick Astley", "duration": 213.0}"#;
        let items = parse_yt_dlp_json_lines(sample);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(items[0].title, "Never Gonna Give You Up");
        assert_eq!(items[0].artist, "Rick Astley");
        assert_eq!(items[0].duration, "3:33");
    }

    #[test]
    fn test_build_youtube_didl_metadata() {
        let didl = build_youtube_didl_metadata(
            "dQw4w9WgXcQ",
            "http://192.168.1.25:54321/stream/dQw4w9WgXcQ.mp3",
            "Track & Title",
            "Artist <One>",
        );
        assert!(didl.contains("Track &amp; Title"));
        assert!(didl.contains("Artist &lt;One&gt;"));
        assert!(didl.contains("http://192.168.1.25:54321/stream/dQw4w9WgXcQ.mp3"));
    }
}
