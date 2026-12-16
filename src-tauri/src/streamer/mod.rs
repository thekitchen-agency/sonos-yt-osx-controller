use crate::sonos::models::{YtCookieStatus, YtLyricsResult, YtTrackResult};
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
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio_util::io::ReaderStream;

/// Global browser preference for `--cookies-from-browser` so the Axum stream handler
/// can authenticate with the user's YouTube Premium session.
static YT_COOKIES_BROWSER: LazyLock<RwLock<String>> =
    LazyLock::new(|| RwLock::new("auto".to_string()));

/// Verified concrete `yt-dlp --cookies-from-browser` spec (e.g. `chrome:Profile 10`) discovered by
/// `check_youtube_cookie_session`, reused by streaming and `Sync YT Likes`.
static RESOLVED_COOKIE_SPEC: LazyLock<RwLock<Option<String>>> =
    LazyLock::new(|| RwLock::new(None));

/// Cached direct YouTube audio stream URL with matching HTTP headers and resolution timestamp.
#[derive(Clone, Debug)]
struct ResolvedStream {
    url: String,
    headers_raw: Option<String>,
    resolved_at: std::time::Instant,
}

const STREAM_URL_CACHE_TTL: Duration = Duration::from_secs(900);

/// Cache of pre-resolved direct YouTube audio URLs keyed by `video_id`.
/// Pre-resolving before calling Sonos `SetAVTransportURI` + `Play` ensures Sonos's
/// HTTP `HEAD`/`GET` request receives headers in milliseconds instead of timing out with UPnP 701.
static RESOLVED_STREAM_URLS: LazyLock<RwLock<HashMap<String, ResolvedStream>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Cache of YouTube InnerTube continuation tokens keyed by `"{query}::{category}"` for infinite pagination.
static SEARCH_CONTINUATIONS: LazyLock<RwLock<HashMap<String, String>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn set_cookies_browser_pref(browser: &str) {
    if let Ok(mut guard) = YT_COOKIES_BROWSER.write() {
        *guard = browser.trim().to_lowercase();
    }
    if let Ok(mut spec) = RESOLVED_COOKIE_SPEC.write() {
        *spec = None;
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
    if pref == "none" {
        return vec![None];
    }

    if let Ok(guard) = RESOLVED_COOKIE_SPEC.read() {
        if let Some(ref verified) = *guard {
            return vec![Some(verified.clone()), None];
        }
    }

    if pref == "auto" || pref.is_empty() {
        return vec![None];
    }

    let home = std::env::var("HOME").unwrap_or_default();
    let arc_profile = format!("{home}/Library/Application Support/Arc/User Data");

    match pref.as_str() {
        "arc" => vec![Some(format!("chrome:{arc_profile}")), None],
        "chrome" | "safari" | "brave" | "firefox" | "edge" | "vivaldi" => {
            vec![Some(pref), None]
        }
        _ => vec![None],
    }
}

/// Format `http_headers` JSON map from `yt-dlp -j` into CRLF-delimited header lines for `ffmpeg -headers`.
fn format_ffmpeg_headers(headers_val: Option<&Value>) -> Option<String> {
    let map = headers_val?.as_object()?;
    let mut out = String::new();
    for (k, v) in map {
        if let Some(val_str) = v.as_str() {
            if !k.contains(['\r', '\n']) && !val_str.contains(['\r', '\n']) {
                out.push_str(k);
                out.push_str(": ");
                out.push_str(val_str);
                out.push_str("\r\n");
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Return a cached non-expired audio URL immediately if available, otherwise resolve via `yt-dlp`.
pub async fn ensure_youtube_audio_url_cached(video_id: &str) -> Result<String, String> {
    if let Ok(cache) = RESOLVED_STREAM_URLS.read() {
        if let Some(entry) = cache.get(video_id) {
            if entry.resolved_at.elapsed() < STREAM_URL_CACHE_TTL {
                return Ok(entry.url.clone());
            }
        }
    }
    resolve_youtube_audio_url(video_id).await
}

/// Pre-resolve and cache the direct YouTube audio stream URL and HTTP headers for `video_id`
/// before telling Sonos to play.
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
            "-j",
        ]);
        if let Some(browser_spec) = cookie_opt {
            cmd.args(["--cookies-from-browser", browser_spec]);
        }
        cmd.arg(&yt_url);

        match cmd.output().await {
            Ok(output) if output.status.success() => {
                if let Ok(stdout_str) = String::from_utf8(output.stdout) {
                    if let Some(first_line) = stdout_str.lines().find(|l| !l.trim().is_empty()) {
                        if let Ok(val) = serde_json::from_str::<Value>(first_line) {
                            let direct_url = val
                                .get("url")
                                .and_then(|v| v.as_str())
                                .or_else(|| {
                                    val.pointer("/requested_formats/0/url")
                                        .and_then(|v| v.as_str())
                                })
                                .map(str::trim)
                                .filter(|u| !u.is_empty());

                            if let Some(url) = direct_url {
                                let headers_raw = format_ffmpeg_headers(
                                    val.get("http_headers").or_else(|| {
                                        val.pointer("/requested_formats/0/http_headers")
                                    }),
                                );
                                if let Ok(mut cache) = RESOLVED_STREAM_URLS.write() {
                                    cache.insert(
                                        video_id.to_string(),
                                        ResolvedStream {
                                            url: url.to_string(),
                                            headers_raw,
                                            resolved_at: std::time::Instant::now(),
                                        },
                                    );
                                }
                                return Ok(url.to_string());
                            }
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

/// Stream wrapper that yields a pre-verified initial MP3 chunk followed by `ffmpeg` stdout,
/// holding the `Child` handle so `kill_on_drop(true)` terminates `ffmpeg` cleanly when Sonos disconnects.
struct FfmpegAudioStream {
    first_chunk: Option<axum::body::Bytes>,
    reader: ReaderStream<tokio::process::ChildStdout>,
    _child: tokio::process::Child,
}

impl futures::Stream for FfmpegAudioStream {
    type Item = Result<axum::body::Bytes, std::io::Error>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        if let Some(chunk) = self.first_chunk.take() {
            return std::task::Poll::Ready(Some(Ok(chunk)));
        }
        std::pin::Pin::new(&mut self.reader).poll_next(cx)
    }
}

/// Spawn `ffmpeg` to transcode `resolved` into 192kbps MP3 and verify that initial audio bytes arrive
/// before returning `200 OK` to Sonos.
async fn spawn_verified_ffmpeg_stream(
    ffmpeg_bin: &str,
    resolved: &ResolvedStream,
    start_secs: u64,
) -> Option<FfmpegAudioStream> {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.env("PATH", enriched_path_env());
    cmd.kill_on_drop(true);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-probesize",
        "32768",
        "-analyzeduration",
        "500000",
        "-reconnect",
        "1",
        "-reconnect_streamed",
        "1",
        "-reconnect_delay_max",
        "5",
    ]);
    if let Some(ref hdrs) = resolved.headers_raw {
        cmd.args(["-headers", hdrs]);
    }
    if start_secs > 0 {
        cmd.args(["-ss", &start_secs.to_string()]);
    }
    cmd.args([
        "-i",
        &resolved.url,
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

    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;

    let mut buf = vec![0u8; 2048];
    let n = tokio::time::timeout(Duration::from_secs(8), stdout.read(&mut buf))
        .await
        .ok()?
        .ok()?;

    if n == 0 {
        // ffmpeg exited before producing any audio (e.g. upstream 403 / expired URL)
        let _ = child.kill().await;
        return None;
    }

    Some(FfmpegAudioStream {
        first_chunk: Some(axum::body::Bytes::copy_from_slice(&buf[..n])),
        reader: ReaderStream::new(stdout),
        _child: child,
    })
}

/// Read a non-expired `ResolvedStream` from cache, or resolve a fresh one via `yt-dlp`.
async fn get_or_resolve_stream(clean_id: &str, force_refresh: bool) -> Result<ResolvedStream, String> {
    if !force_refresh {
        if let Ok(cache) = RESOLVED_STREAM_URLS.read() {
            if let Some(entry) = cache.get(clean_id) {
                if entry.resolved_at.elapsed() < STREAM_URL_CACHE_TTL {
                    return Ok(entry.clone());
                }
            }
        }
    } else if let Ok(mut cache) = RESOLVED_STREAM_URLS.write() {
        cache.remove(clean_id);
    }

    resolve_youtube_audio_url(clean_id).await?;
    RESOLVED_STREAM_URLS
        .read()
        .ok()
        .and_then(|map| map.get(clean_id).cloned())
        .ok_or_else(|| format!("Resolved stream missing from cache for {clean_id}"))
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

    // Retrieve pre-resolved URL + headers from cache (with TTL), or resolve now if missing/expired
    let mut resolved = match get_or_resolve_stream(&clean_id, false).await {
        Ok(entry) => entry,
        Err(err) => {
            return (StatusCode::BAD_GATEWAY, err).into_response();
        }
    };

    // Preferred path: real-time MP3 transcode via ffmpeg (`audio/mpeg`) for 100% Sonos compatibility
    if let Some(ffmpeg_bin) = resolve_ffmpeg_bin() {
        let mut stream_opt = spawn_verified_ffmpeg_stream(&ffmpeg_bin, &resolved, start_secs).await;

        // If ffmpeg produced 0 bytes (stale URL / upstream 403), force-refresh URL once and retry
        if stream_opt.is_none() {
            if let Ok(fresh) = get_or_resolve_stream(&clean_id, true).await {
                resolved = fresh;
                stream_opt = spawn_verified_ffmpeg_stream(&ffmpeg_bin, &resolved, start_secs).await;
            }
        }

        if let Some(audio_stream) = stream_opt {
            let body = Body::from_stream(audio_stream);
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "audio/mpeg")
                .header(header::ACCEPT_RANGES, "none")
                .header(header::CACHE_CONTROL, "no-cache")
                .body(body)
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }

        return (
            StatusCode::BAD_GATEWAY,
            "Upstream YouTube audio stream failed to start in ffmpeg",
        )
            .into_response();
    }

    // Fallback: proxy upstream audio stream directly
    match proxy_direct_audio_url(&resolved.url, &headers).await {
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

/// Build a configured reqwest HTTP client for YouTube Music `WEB_REMIX` InnerTube requests.
fn build_ytm_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

/// Shared YouTube Music `WEB_REMIX` client context payload.
fn ytm_web_remix_context() -> Value {
    serde_json::json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20250317.01.00",
            "hl": "en",
            "gl": "US"
        }
    })
}

/// Execute a single YouTube Music `WEB_REMIX` `/youtubei/v1/search` call with a given filter `params`.
async fn execute_ytm_search_request(
    client: &Client,
    ytm_query: &str,
    params: &str,
    category: &str,
    limit: usize,
) -> Result<(Vec<YtTrackResult>, Option<String>), String> {
    let payload = serde_json::json!({
        "context": ytm_web_remix_context(),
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

/// Query real YouTube Music (`https://music.youtube.com/youtubei/v1/search`) using the `WEB_REMIX` client
/// and category filter `params` for Songs (`"single"`), Official Albums (`"album"`), or Playlists (`"playlist"`).
async fn search_youtube_http_category(
    base_query: &str,
    category: &str,
    limit: usize,
) -> Result<(Vec<YtTrackResult>, Option<String>), String> {
    let client = build_ytm_client()?;

    // YouTube Music WEB_REMIX search filter params:
    // - Songs: "EgWKAQIIAWoKEAMQBBAJEAoQBQ=="
    // - Albums: "EgWKAQIYAWoKEAMQBBAJEAoQBQ=="
    // - Featured Editorial Playlists: "EgeKAQQoADgBagwQDhAKEAMQBBAJEAU="
    // - Community Playlists: "EgeKAQQoAEABahAQBRAKEAMQCRAEEBAQFRAR"
    if category == "playlist" {
        let half_limit = (limit / 2).max(8);
        let featured_fut = execute_ytm_search_request(
            &client,
            base_query,
            "EgeKAQQoADgBagwQDhAKEAMQBBAJEAU=",
            "playlist",
            half_limit,
        );
        let community_fut = execute_ytm_search_request(
            &client,
            base_query,
            "EgeKAQQoAEABahAQBRAKEAMQCRAEEBAQFRAR",
            "playlist",
            limit,
        );
        let (featured_res, community_res) = tokio::join!(featured_fut, community_fut);

        if featured_res.is_err() && community_res.is_err() {
            return featured_res;
        }

        let mut merged = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut next_token: Option<String> = None;

        for res in [featured_res, community_res] {
            if let Ok((items, token)) = res {
                if next_token.is_none() {
                    next_token = token;
                }
                for item in items {
                    let key = item
                        .playlist_id
                        .clone()
                        .unwrap_or_else(|| item.video_id.clone());
                    if seen.insert(key) {
                        merged.push(item);
                        if merged.len() >= limit {
                            return Ok((merged, next_token));
                        }
                    }
                }
            }
        }

        return Ok((merged, next_token));
    }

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
        _ => (base_query.to_string(), "EgWKAQIIAWoKEAMQBBAJEAoQBQ=="),
    };

    execute_ytm_search_request(&client, &ytm_query, params, category, limit).await
}

/// Fetch the next page of YouTube Music search results using `WEB_REMIX` `/youtubei/v1/search` continuation API.
async fn fetch_youtube_continuation(
    continuation_token: &str,
    category: &str,
    limit: usize,
) -> Result<(Vec<YtTrackResult>, Option<String>), String> {
    let client = build_ytm_client()?;

    let payload = serde_json::json!({
        "context": ytm_web_remix_context(),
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

    let client = build_ytm_client()?;

    let payload = serde_json::json!({
        "context": ytm_web_remix_context(),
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

            // Carousel / shelf card renderer (YouTube Music Home mixes & editorial playlists)
            if let Some(mtrir) = map.get("musicTwoRowItemRenderer") {
                if let Some(item) = parse_ytm_two_row_item(mtrir, category) {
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

/// Parse a YouTube Music `musicTwoRowItemRenderer` (used in `FEmusic_home` shelves and Featured carousels).
fn parse_ytm_two_row_item(tr: &Value, category: &str) -> Option<YtTrackResult> {
    let title = concat_runs(tr.pointer("/title/runs"));
    if title.is_empty() {
        return None;
    }
    let subtitle = concat_runs(tr.pointer("/subtitle/runs"));

    let thumbnail_url = tr
        .pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|t| t.as_array())
        .and_then(|arr| arr.last())
        .and_then(|item| item.get("url"))
        .and_then(|u| u.as_str())
        .map(upgrade_ytm_thumbnail);

    let watch_playlist_id = tr
        .pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchPlaylistEndpoint/playlistId")
        .and_then(|v| v.as_str());

    let watch_video_id = tr
        .pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
        .or_else(|| tr.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str());

    let browse_id = tr
        .pointer("/navigationEndpoint/browseEndpoint/browseId")
        .and_then(|v| v.as_str());

    match category {
        "playlist" => {
            let pid = watch_playlist_id
                .filter(|p| !p.starts_with("OLAK"))
                .or_else(|| {
                    browse_id
                        .filter(|b| b.starts_with("VL"))
                        .map(|b| b.trim_start_matches("VL"))
                        .filter(|b| !b.is_empty() && *b != "LM" && !b.starts_with("OLAK"))
                })?;

            let (artist, duration) = if subtitle.contains(" • ") {
                let parts: Vec<&str> = subtitle.split(" • ").collect();
                let first = parts.first().map(|s| s.trim()).unwrap_or("");
                let rest = parts[1..].join(" • ");
                (
                    if first.is_empty() {
                        "YouTube Music".to_string()
                    } else {
                        first.to_string()
                    },
                    if rest.is_empty() {
                        "Recommended Mix".to_string()
                    } else {
                        rest
                    },
                )
            } else if !subtitle.is_empty() {
                (subtitle, "Recommended Mix".to_string())
            } else {
                ("YouTube Music".to_string(), "Recommended Mix".to_string())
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
        "album" => {
            let pid = watch_playlist_id
                .filter(|p| !p.starts_with("RD") && !p.starts_with("PL"))
                .or_else(|| browse_id.filter(|b| b.starts_with("MPREb_") || b.starts_with("OLAK")))?;

            let (artist, duration) = if subtitle.contains(" • ") {
                let parts: Vec<&str> = subtitle.split(" • ").collect();
                let artist = parts
                    .get(1)
                    .or_else(|| parts.first())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("YouTube Music")
                    .to_string();
                let dur = parts
                    .last()
                    .map(|s| format!("{} Album", s.trim()))
                    .unwrap_or_else(|| "Album".to_string());
                (artist, dur)
            } else {
                (
                    if subtitle.is_empty() {
                        "YouTube Music".to_string()
                    } else {
                        subtitle
                    },
                    "Album".to_string(),
                )
            };

            Some(YtTrackResult {
                video_id: format!("album:{pid}"),
                title,
                artist,
                duration,
                thumbnail_url,
                category: "album".to_string(),
                playlist_id: Some(pid.to_string()),
            })
        }
        "single" => {
            let vid = watch_video_id.filter(|v| is_valid_video_id(v))?;
            Some(YtTrackResult {
                video_id: vid.to_string(),
                title,
                artist: if subtitle.is_empty() {
                    "YouTube Music".to_string()
                } else {
                    subtitle
                },
                duration: "Track".to_string(),
                thumbnail_url: thumbnail_url
                    .or_else(|| Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"))),
                category: "single".to_string(),
                playlist_id: None,
            })
        }
        _ => None,
    }
}

/// Fetch recommended mixes & featured editorial playlists from YouTube Music `FEmusic_home`
/// merged with official Featured Playlists so playable curated mixes are always available.
pub async fn get_youtube_recommended_playlists() -> Result<Vec<YtTrackResult>, String> {
    let client = build_ytm_client()?;

    let home_payload = serde_json::json!({
        "context": ytm_web_remix_context(),
        "browseId": "FEmusic_home"
    });

    let home_fut = async {
        let resp_text = client
            .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ORIGIN, "https://music.youtube.com")
            .header(reqwest::header::REFERER, "https://music.youtube.com/")
            .body(home_payload.to_string())
            .send()
            .await
            .map_err(|e| format!("YouTube Music home browse failed: {e}"))?
            .text()
            .await
            .map_err(|e| format!("Failed to read YouTube Music home response: {e}"))?;

        let json_val: Value = serde_json::from_str(&resp_text)
            .map_err(|e| format!("Failed to parse YouTube Music home JSON: {e}"))?;

        let mut items = Vec::new();
        collect_renderers_for_category(&json_val, "playlist", 16, &mut items);
        Ok::<Vec<YtTrackResult>, String>(items)
    };

    let featured_fut = execute_ytm_search_request(
        &client,
        "essential mix today hits",
        "EgeKAQQoADgBagwQDhAKEAMQBBAJEAU=",
        "playlist",
        12,
    );

    let (home_res, featured_res) = tokio::join!(home_fut, featured_fut);

    let mut merged = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Ok(home_items) = home_res {
        for item in home_items {
            let key = item
                .playlist_id
                .clone()
                .unwrap_or_else(|| item.video_id.clone());
            if seen.insert(key) {
                merged.push(item);
            }
        }
    }

    if let Ok((featured_items, _)) = featured_res {
        for item in featured_items {
            let key = item
                .playlist_id
                .clone()
                .unwrap_or_else(|| item.video_id.clone());
            if seen.insert(key) {
                merged.push(item);
                if merged.len() >= 24 {
                    break;
                }
            }
        }
    }

    if merged.is_empty() {
        return Err("Unable to load recommended YouTube Music mixes right now.".to_string());
    }

    Ok(merged)
}

/// Sync the user's personal YouTube Music Liked Songs (`list=LM`) using their configured browser cookies.
pub async fn get_youtube_personal_liked_tracks() -> Result<Vec<YtTrackResult>, String> {
    let yt_bin = resolve_yt_dlp_bin().ok_or_else(|| {
        "yt-dlp is required to sync your YouTube Music Liked Songs library.".to_string()
    })?;

    let pref = get_cookies_browser_pref();
    let home = std::env::var("HOME").unwrap_or_default();
    let verified_spec = RESOLVED_COOKIE_SPEC
        .read()
        .ok()
        .and_then(|g| g.clone());
    let browser_spec = if let Some(spec) = verified_spec {
        spec
    } else {
        match pref.as_str() {
            "arc" => format!("chrome:{home}/Library/Application Support/Arc/User Data"),
            "chrome" | "safari" | "brave" | "firefox" | "edge" | "vivaldi" => pref,
            _ => {
                return Err(
                    "Select your signed-in browser (Chrome, Arc, Safari, etc.) in Settings to sync your YouTube Music Liked Songs."
                        .to_string(),
                );
            }
        }
    };

    let output = Command::new(&yt_bin)
        .env("PATH", enriched_path_env())
        .args([
            "--cookies-from-browser",
            &browser_spec,
            "--flat-playlist",
            "--playlist-end",
            "100",
            "--dump-json",
            "--no-warnings",
            "https://music.youtube.com/playlist?list=LM",
        ])
        .output()
        .await
        .map_err(|e| format!("Failed to invoke yt-dlp for Liked Songs: {e}"))?;

    if !output.status.success() {
        let stderr_str = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr_str.is_empty() {
            "Could not read your YouTube Music Liked Songs (`LM`). Ensure you are signed into music.youtube.com in the selected browser.".to_string()
        } else {
            format!("YouTube Music cookie sync error: {stderr_str}")
        });
    }

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    let mut parsed = parse_yt_dlp_json_lines(&stdout_str);
    let mut seen = std::collections::HashSet::new();
    let mut tracks = Vec::new();

    for mut item in parsed.drain(..) {
        if is_valid_video_id(&item.video_id) && seen.insert(item.video_id.clone()) {
            // Tracks in Liked Music are always individual playable singles regardless of title words like "Mix"
            item.category = "single".to_string();
            tracks.push(item);
        }
    }

    if tracks.is_empty() {
        return Err(
            "No Liked Songs returned. Confirm you are logged into music.youtube.com in your chosen browser."
                .to_string(),
        );
    }

    Ok(tracks)
}

/// Recursively locate a YouTube Music Lyrics tab browse ID (`MPLYt_...`) inside `/youtubei/v1/next`.
fn find_lyrics_browse_id(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(bid) = map.get("browseId").and_then(|v| v.as_str()) {
                if bid.starts_with("MPLYt_") {
                    return Some(bid.to_string());
                }
            }
            for v in map.values() {
                if let Some(found) = find_lyrics_browse_id(v) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for item in arr {
                if let Some(found) = find_lyrics_browse_id(item) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// Recursively locate `musicDescriptionShelfRenderer` lyrics text & optional source footer.
fn extract_lyrics_shelf(value: &Value) -> Option<YtLyricsResult> {
    match value {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicDescriptionShelfRenderer") {
                let lyrics = concat_runs(shelf.pointer("/description/runs"));
                if !lyrics.is_empty() {
                    let footer = concat_runs(shelf.pointer("/footer/runs"));
                    return Some(YtLyricsResult {
                        lyrics,
                        source: if footer.is_empty() {
                            None
                        } else {
                            Some(footer)
                        },
                    });
                }
            }
            for v in map.values() {
                if let Some(found) = extract_lyrics_shelf(v) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for item in arr {
                if let Some(found) = extract_lyrics_shelf(item) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// Fetch static plain-text lyrics for `video_id` directly from YouTube Music's Lyrics tab (`MPLYt_...`).
pub async fn get_youtube_track_lyrics(video_id: &str) -> Result<YtLyricsResult, String> {
    let clean_vid = video_id.trim();
    if !is_valid_video_id(clean_vid) {
        return Err("Invalid YouTube video ID".to_string());
    }

    let client = build_ytm_client()?;
    let next_payload = serde_json::json!({
        "context": ytm_web_remix_context(),
        "videoId": clean_vid
    });

    let next_text = client
        .post("https://music.youtube.com/youtubei/v1/next?prettyPrint=false")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::ORIGIN, "https://music.youtube.com")
        .header(reqwest::header::REFERER, "https://music.youtube.com/")
        .body(next_payload.to_string())
        .send()
        .await
        .map_err(|e| format!("Failed to fetch YouTube Music track tabs: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read YouTube Music next response: {e}"))?;

    let next_json: Value = serde_json::from_str(&next_text)
        .map_err(|e| format!("Failed to parse YouTube Music next JSON: {e}"))?;

    let Some(lyrics_browse_id) = find_lyrics_browse_id(&next_json) else {
        return Err("Lyrics are not available for this track.".to_string());
    };

    let browse_payload = serde_json::json!({
        "context": ytm_web_remix_context(),
        "browseId": lyrics_browse_id
    });

    let browse_text = client
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::ORIGIN, "https://music.youtube.com")
        .header(reqwest::header::REFERER, "https://music.youtube.com/")
        .body(browse_payload.to_string())
        .send()
        .await
        .map_err(|e| format!("Failed to fetch YouTube Music lyrics: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read YouTube Music lyrics response: {e}"))?;

    let browse_json: Value = serde_json::from_str(&browse_text)
        .map_err(|e| format!("Failed to parse YouTube Music lyrics JSON: {e}"))?;

    extract_lyrics_shelf(&browse_json)
        .ok_or_else(|| "Lyrics are not available for this track.".to_string())
}

/// Discover all Chromium profile directories inside `user_data_dir` that actually contain a `Cookies` DB.
fn list_chromium_cookie_profiles(user_data_dir: &str) -> Vec<(String, String)> {
    let mut profiles = Vec::new();
    let Ok(entries) = std::fs::read_dir(user_data_dir) else {
        return profiles;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name == "Guest Profile" || name == "System Profile" {
            continue;
        }
        if path.join("Cookies").is_file() {
            let full_path = path.to_string_lossy().to_string();
            profiles.push((name, full_path));
        }
    }
    // Check Default first, then Profile *
    profiles.sort_by(|a, b| {
        let a_def = a.0 == "Default";
        let b_def = b.0 == "Default";
        b_def.cmp(&a_def).then_with(|| a.0.cmp(&b.0))
    });
    profiles
}

/// Check whether the chosen browser is installed, has a real cookie database, is readable by `yt-dlp`,
/// and is signed into YouTube Music (`list=LM`). Automatically scans multiple Chrome/Brave/Arc profiles,
/// and when `browser` is `"auto"`, scans installed Chromium/Firefox browsers automatically.
pub async fn check_youtube_cookie_session(browser: &str) -> Result<YtCookieStatus, String> {
    let normalized = browser.trim().to_lowercase();
    if normalized == "none" {
        if let Ok(mut spec) = RESOLVED_COOKIE_SPEC.write() {
            *spec = None;
        }
        return Ok(YtCookieStatus {
            browser: normalized,
            status: "unconfigured".to_string(),
            message: "Cookies disabled. Select a browser to verify your YouTube Music login."
                .to_string(),
        });
    }

    let home = std::env::var("HOME").unwrap_or_default();
    let (label, candidate_specs): (String, Vec<(String, String)>) = match normalized.as_str() {
        "auto" | "" => {
            let mut specs = Vec::new();
            let chrome_dir = format!("{home}/Library/Application Support/Google/Chrome");
            let chrome_profiles = list_chromium_cookie_profiles(&chrome_dir);
            if chrome_profiles.is_empty() {
                specs.push(("Chrome".to_string(), "chrome".to_string()));
            } else {
                for (name, _) in chrome_profiles {
                    specs.push((format!("Chrome ({name})"), format!("chrome:{name}")));
                }
            }
            let brave_dir = format!("{home}/Library/Application Support/BraveSoftware/Brave-Browser");
            for (name, _) in list_chromium_cookie_profiles(&brave_dir) {
                specs.push((format!("Brave ({name})"), format!("brave:{name}")));
            }
            let arc_dir = format!("{home}/Library/Application Support/Arc/User Data");
            for (name, full_path) in list_chromium_cookie_profiles(&arc_dir) {
                specs.push((format!("Arc ({name})"), format!("chrome:{full_path}")));
            }
            let firefox_dir = format!("{home}/Library/Application Support/Firefox/Profiles");
            if std::path::Path::new(&firefox_dir).exists() {
                specs.push(("Firefox".to_string(), "firefox".to_string()));
            }
            ("installed browsers".to_string(), specs)
        }
        "chrome" => {
            let dir = format!("{home}/Library/Application Support/Google/Chrome");
            let mut specs: Vec<(String, String)> = list_chromium_cookie_profiles(&dir)
                .into_iter()
                .map(|(name, _)| (name.clone(), format!("chrome:{name}")))
                .collect();
            if specs.is_empty() {
                // Fallback to yt-dlp's built-in Chrome discovery if macOS restricts read_dir
                specs.push(("Default".to_string(), "chrome".to_string()));
            }
            ("Google Chrome".to_string(), specs)
        }
        "arc" => {
            let dir = format!("{home}/Library/Application Support/Arc/User Data");
            let specs = list_chromium_cookie_profiles(&dir)
                .into_iter()
                .map(|(name, full_path)| (name, format!("chrome:{full_path}")))
                .collect();
            ("Arc".to_string(), specs)
        }
        "brave" => {
            let dir = format!("{home}/Library/Application Support/BraveSoftware/Brave-Browser");
            let mut specs: Vec<(String, String)> = list_chromium_cookie_profiles(&dir)
                .into_iter()
                .map(|(name, _)| (name.clone(), format!("brave:{name}")))
                .collect();
            if specs.is_empty() {
                specs.push(("Default".to_string(), "brave".to_string()));
            }
            ("Brave".to_string(), specs)
        }
        "firefox" => {
            let dir = format!("{home}/Library/Application Support/Firefox/Profiles");
            let specs = if std::path::Path::new(&dir).exists() {
                vec![("Default".to_string(), "firefox".to_string())]
            } else {
                Vec::new()
            };
            ("Firefox".to_string(), specs)
        }
        "safari" => {
            let dir = format!("{home}/Library/Containers/com.apple.Safari/Data/Library/Cookies");
            let specs = if std::path::Path::new(&dir).exists() {
                vec![("Safari".to_string(), "safari".to_string())]
            } else {
                Vec::new()
            };
            ("Safari".to_string(), specs)
        }
        other => (
            other.to_string(),
            vec![(other.to_string(), other.to_string())],
        ),
    };

    if candidate_specs.is_empty() {
        return Ok(YtCookieStatus {
            browser: normalized,
            status: "not_installed".to_string(),
            message: format!("No {label} cookie database was found on this Mac."),
        });
    }

    let Some(yt_bin) = resolve_yt_dlp_bin() else {
        return Ok(YtCookieStatus {
            browser: normalized,
            status: "error".to_string(),
            message: "yt-dlp is not installed (`brew install yt-dlp`).".to_string(),
        });
    };

    let mut last_permission_hint: Option<String> = None;
    let mut saw_readable_but_signed_out = false;
    let mut last_err = String::new();

    for (profile_name, yt_spec) in &candidate_specs {
        let output = Command::new(&yt_bin)
            .env("PATH", enriched_path_env())
            .args([
                "--cookies-from-browser",
                yt_spec,
                "--flat-playlist",
                "--playlist-end",
                "1",
                "--dump-json",
                "--no-warnings",
                "https://www.youtube.com/playlist?list=LM",
            ])
            .output()
            .await
            .map_err(|e| format!("Failed to invoke yt-dlp: {e}"))?;

        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let stderr_str = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stderr_lower = stderr_str.to_lowercase();

        if output.status.success() && !parse_yt_dlp_json_lines(&stdout_str).is_empty() {
            if let Ok(mut spec_guard) = RESOLVED_COOKIE_SPEC.write() {
                *spec_guard = Some(yt_spec.clone());
            }
            let detail = if normalized == "auto" || normalized.is_empty() {
                profile_name.clone()
            } else if candidate_specs.len() > 1 {
                format!("{label} ({profile_name})")
            } else {
                label.clone()
            };
            return Ok(YtCookieStatus {
                browser: normalized,
                status: "valid".to_string(),
                message: format!("Signed into YouTube Music via {detail}."),
            });
        }

        if stderr_lower.contains("operation not permitted")
            || stderr_lower.contains("permission")
            || stderr_lower.contains("full disk access")
            || stderr_lower.contains("keychain")
            || stderr_lower.contains("failed to decrypt")
            || stderr_lower.contains("could not copy")
        {
            last_permission_hint = Some(if normalized == "safari" {
                "Safari cookies require Full Disk Access for Sonos Controller in macOS Privacy & Security."
                    .to_string()
            } else {
                format!(
                    "macOS blocked reading {label} cookies. Allow Keychain access when prompted or try another browser."
                )
            });
        } else if output.status.success()
            || stderr_lower.contains("sign in")
            || stderr_lower.contains("private")
            || stderr_lower.contains("unviewable")
            || stderr_lower.contains("does not exist")
        {
            saw_readable_but_signed_out = true;
        } else if !stderr_str.is_empty() {
            last_err = stderr_str.lines().last().unwrap_or(&stderr_str).to_string();
        }
    }

    if let Some(hint) = last_permission_hint {
        return Ok(YtCookieStatus {
            browser: normalized,
            status: "permission_error".to_string(),
            message: hint,
        });
    }

    if saw_readable_but_signed_out {
        return Ok(YtCookieStatus {
            browser: normalized,
            status: "not_signed_in".to_string(),
            message: format!(
                "{label} cookies are readable ({} profile{} checked), but no active music.youtube.com login was found.",
                candidate_specs.len(),
                if candidate_specs.len() == 1 { "" } else { "s" }
            ),
        });
    }

    Ok(YtCookieStatus {
        browser: normalized,
        status: "error".to_string(),
        message: if last_err.is_empty() {
            format!("Could not verify {label} session.")
        } else {
            last_err
        },
    })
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
    fn test_parse_ytm_two_row_item_playlist_and_album() {
        let playlist_card = serde_json::json!({
            "title": { "runs": [{ "text": "Mellow Pop Classics" }] },
            "subtitle": { "runs": [{ "text": "Coldplay, Adele, Ed Sheeran" }] },
            "navigationEndpoint": {
                "browseEndpoint": { "browseId": "VLRDCLAK5uy_example123" }
            },
            "thumbnailRenderer": {
                "musicThumbnailRenderer": {
                    "thumbnail": {
                        "thumbnails": [
                            { "url": "https://lh3.googleusercontent.com/abc=w226-h226-l90-rj" }
                        ]
                    }
                }
            },
            "thumbnailOverlay": {
                "musicItemThumbnailOverlayRenderer": {
                    "content": {
                        "musicPlayButtonRenderer": {
                            "playNavigationEndpoint": {
                                "watchPlaylistEndpoint": { "playlistId": "RDCLAK5uy_example123" }
                            }
                        }
                    }
                }
            }
        });

        let parsed = parse_ytm_two_row_item(&playlist_card, "playlist")
            .expect("Expected valid playlist card");
        assert_eq!(parsed.title, "Mellow Pop Classics");
        assert_eq!(parsed.artist, "Coldplay, Adele, Ed Sheeran");
        assert_eq!(parsed.category, "playlist");
        assert_eq!(parsed.playlist_id.as_deref(), Some("RDCLAK5uy_example123"));
        assert_eq!(
            parsed.thumbnail_url.as_deref(),
            Some("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj")
        );

        let artist_card = serde_json::json!({
            "title": { "runs": [{ "text": "Eminem" }] },
            "subtitle": { "runs": [{ "text": "Artist" }] },
            "navigationEndpoint": {
                "browseEndpoint": { "browseId": "UCedvG39x" }
            }
        });
        assert!(parse_ytm_two_row_item(&artist_card, "playlist").is_none());

        let album_card = serde_json::json!({
            "title": { "runs": [{ "text": "The Eminem Show" }] },
            "subtitle": { "runs": [{ "text": "Album • Eminem • 2002" }] },
            "navigationEndpoint": {
                "browseEndpoint": { "browseId": "MPREb_xyz" }
            },
            "thumbnailOverlay": {
                "musicItemThumbnailOverlayRenderer": {
                    "content": {
                        "musicPlayButtonRenderer": {
                            "playNavigationEndpoint": {
                                "watchPlaylistEndpoint": { "playlistId": "OLAK5uy_album999" }
                            }
                        }
                    }
                }
            }
        });
        assert!(parse_ytm_two_row_item(&album_card, "playlist").is_none());
        let parsed_album =
            parse_ytm_two_row_item(&album_card, "album").expect("Expected valid album card");
        assert_eq!(parsed_album.playlist_id.as_deref(), Some("OLAK5uy_album999"));
        assert_eq!(parsed_album.artist, "Eminem");
        assert_eq!(parsed_album.duration, "2002 Album");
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
