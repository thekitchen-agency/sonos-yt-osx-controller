# Changelog

All notable changes to **YouTube Music × Sonos Desktop Controller** (`sonos-yt-osx-controller`) are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [0.2.6] - 2026-12-16

### Improved
- **Collapsible Left Sidebar (`App.vue`):** Added a macOS-style sidebar toggle button in the top header and a **`⌘B`** keyboard shortcut with `localStorage` persistence so the center workspace can expand to full width.
- **Clamped Top Tracks Panel (`YouTubeSearchView.vue`):** Contained **Top Tracks (Singles & Songs)** inside a fixed-height scrollable box (`max-h-[540px]`) in `All Grouped` view and disabled automatic scroll-bottom lazy loading in grouped view so **Albums** and **Playlists** below never jump while scrolling.

---

## [0.2.5] - 2026-12-16

### Improved
- **Desktop Horizontal Carousel Sliders (`YouTubeSearchView.vue`):**
  - Replaced responsive scaling grids in **Recommended Playlists & Mixes**, **Albums**, and **Playlists & Mixes** with fixed-width (`w-44`) snap-scrolling horizontal carousels so widening the window naturally displays more covers at crisp, consistent sizes.
  - Removed the **Show All / Show Fewer** toggle and added left/right scroll arrow buttons (`‹` / `›`) alongside trackpad horizontal scrolling and hover-revealed play controls.

---

## [0.2.4] - 2026-12-16

### Fixed
- **Resume After Long Pause (`togglePlayPause`):** Automatically re-opens the YouTube Music stream at the saved `currentPositionSec` via `seekToSeconds` if Sonos dropped the idle HTTP proxy connection while paused.
- **Scrub Bar Stability (`seekToSeconds`, `fetchPlaybackStatus`, `VolumeControl.vue`):** Added a `seekSettleUntil` guard window so status polling no longer overwrites the scrub position with pre-seek `relTime` while `ffmpeg -ss` starts, locked `isScrubbing` immediately on `@pointerdown`, and re-staged `SetNextAVTransportURI` after seeking.
- **Next & Previous Transport Controls (`nextTrack`, `previousTrack`):**
  - Pressing **Previous** now restarts the current track at `0:00` when `> 3s` in or when history is empty, and pops `ytHistory` without re-pushing the departing track (`recordHistory = false`), eliminating the 2-song ping-pong loop.
  - Pressing **Next** on a single track now awaits any in-flight Autoplay Radio fetch (`autoplayInFlightPromise`) and force-fetches related tracks when the queue is empty instead of sending an unsupported raw UPnP `Next` to a single HTTP stream.

---

## [0.2.3] - 2026-12-16

### Added
- **Seamless Track Transitions & Background Prefetching:**
  - Added Sonos native UPnP `AVTransport:1#SetNextAVTransportURI` (`av_set_next_transport_uri` / `queue_next_youtube_track`) so Sonos pre-buffers the next track in **Up Next** while the current song is still playing and transitions seamlessly.
  - Added background URL prefetching (`prefetch_youtube_track` / `ensure_youtube_audio_url_cached`) for the next 2 tracks in **Up Next**, reusing warm cached URLs (`< 15m` TTL) so manual Next/Previous skips avoid cold `yt-dlp` delays.
  - Updated `fetchPlaybackStatus` (`src/stores/sonos.ts`) to detect seamless Sonos hardware transitions via `trackUri`, automatically promoting the staged track into Now Playing, refreshing Lyrics, and staging the following track.
- **GitHub Actions Automated macOS Releases (`.github/workflows/release.yml`):**
  - Automated CI workflow that tests, builds, ad-hoc signs (`Info.plist` bound), packages a `.dmg`, and publishes a GitHub Release on every push to `main` or `v*` tag.

### Improved
- **Low-Latency `ffmpeg` Startup (`src-tauri/src/streamer/mod.rs`):**
  - Tuned `ffmpeg` with `-probesize 32768 -analyzeduration 500000` and reduced initial first-byte verification buffer from `8192` to `2048` bytes so audio begins streaming to Sonos much faster.

---

## [0.2.2] - 2026-12-16

### Fixed
- **Multi-Profile Chromium Cookie Scanning & Auto-Detection (`src-tauri/src/streamer/mod.rs`):**
  - Added `list_chromium_cookie_profiles` so Chrome, Brave, and Arc verification checks real profile folders containing a `Cookies` database (preventing false errors on empty folders), scans multiple Chrome profiles (`Default`, `Profile *`), caches the verified `yt-dlp` profile spec (`RESOLVED_COOKIE_SPEC`), and falls back to `yt-dlp`'s built-in browser lookup when macOS restricts `read_dir`.
  - Updated `Auto` mode to scan installed browsers automatically and query `https://www.youtube.com/playlist?list=LM` directly without redirect overhead.
- **macOS SSDP Discovery Socket Binding (`src-tauri/src/sonos/discovery.rs`):**
  - Bound the SSDP M-SEARCH UDP socket to `0.0.0.0:0` so macOS receives both multicast and unicast Sonos replies reliably while keeping the `/24` port-`1400` HTTP fallback scan.

---

## [0.2.1] - 2026-12-16

### Added
- **YouTube Music Browser Cookie Verification & Persistence:**
  - Added `check_yt_cookies_status` (`check_youtube_cookie_session`) verifying whether the chosen macOS browser profile exists, is readable by `yt-dlp`, and has an active `music.youtube.com` login (`list=LM`).
  - Added a live color-coded session status badge (`valid`, `not_signed_in`, `permission_error`, `not_installed`, `unconfigured`) and **Verify** button inside the **Settings** popover, with `localStorage` persistence for the selected browser.

### Fixed
- **macOS SSDP Discovery Startup Error (`Failed to send SSDP M-SEARCH packet`):**
  - Updated `discover_sonos_devices` (`src-tauri/src/sonos/discovery.rs`) to bind to the host Mac's active LAN IPv4 interface and added a fast `/24` port-`1400` HTTP fallback scan (`fallback_subnet_scan`) when multicast is blocked by a VPN, router, or macOS privacy.
  - Added `src-tauri/Info.plist` with `NSLocalNetworkUsageDescription` so macOS Sequoia properly grants Local Network permission to bundled `.app` builds.

---

## [0.2.0] - 2026-12-16

### Added
- **YouTube Music Featured Playlists, Recommended Mixes & Personal Liked Songs (`LM`):**
  - Dual playlist search querying both **Featured Editorial Playlists** and **Community Playlists** concurrently via `WEB_REMIX` InnerTube, plus `musicTwoRowItemRenderer` carousel card parsing.
  - **Recommended Mixes** shelf and left-sidebar quick access powered by YouTube Music's `FEmusic_home` browse feed merged with curated mixes (`get_youtube_recommended`).
  - **Liked Songs** view (`LikedSongsView.vue`) with local persistence (`localStorage`), **Sync YT Likes** via browser cookies (`get_youtube_liked_music` for `list=LM`), and track-level **Like (`👍`) / Dislike (`👎`)** controls that immediately skip disliked tracks and exclude them from Autoplay Radio & queues.
- **Sonos Multi-Room Grouping & Per-Room Volume:**
  - Added UPnP `ZoneGroupTopology:1#GetZoneGroupState`, `x-rincon:<UUID>` group joining (`join_speaker_group`), standalone ungrouping (`leave_speaker_group`), and concurrent per-room volume polling (`get_zone_groups`).
  - Added a compact **Rooms** pill in the bottom dock (`RoomsPopover.vue`) opening a native top-layer popover with speaker grouping toggles and per-room volume sliders.
- **macOS Menu Bar Mini-Player & Background Playback:**
  - Added native Tauri v2 macOS menu bar tray dropdown (`src-tauri/src/tray.rs`) showing live track title, Play/Pause, Next, Previous, Volume presets (`20%`–`80%`), Room switcher, and Open/Quit.
  - Closing the main window now hides it to the menu bar so Sonos playback and Autoplay Radio continue uninterrupted.
- **Live Lyrics Panel & Collapsible Right Drawer:**
  - Added `get_youtube_lyrics` fetching static plain-text lyrics directly from YouTube Music's `MPLYt_...` lyrics tab.
  - Added a collapsible **Right Drawer** (`RightDrawer.vue`) toggled from the bottom dock between **Up Next / Autoplay** and **Lyrics**.
- **Full UI/UX Redesign & Custom macOS App Icon:**
  - Decluttered into a 2-column default workspace with a minimal top search header and a native **Settings** popover (`popover="auto"`) for YouTube Premium browser cookies, speaker rescan, and Liked Songs sync.
  - Added a dedicated full-page **Album & Playlist View** (`CollectionDetailView.vue`) with Back navigation, large artwork + ambient color wash, and hover-revealed row actions (click row to play).
  - Retired the redundant `NowPlaying.vue` tab and duplicate Quick Mixes sidebar grid; consolidated active-track controls into the bottom player dock (`VolumeControl.vue`).
  - Replaced placeholder black square icons with a custom brushed-obsidian & amber-gold macOS app icon bundle (`icon.icns`, `icon.ico`, and PNG sizes).

### Fixed
- **Streaming Reliability & Queue Recovery:**
  - Upgraded `resolve_youtube_audio_url` to fetch `yt-dlp -j` metadata and cache both direct audio URLs and matching `http_headers` (`ResolvedStream`) with a 15-minute TTL.
  - Passed resolved headers into `ffmpeg -headers`, verified initial MP3 bytes arrive before returning HTTP `200 OK` (with automatic cache eviction + fresh retry on upstream `403` / 0-byte failures), and attached `kill_on_drop(true)` via `FfmpegAudioStream` to prevent leaked `ffmpeg` child processes.
  - Added `?t=<timestamp>` cache-busting query tokens to local stream URIs so Sonos reliably plays single-track retries.
  - Fixed `ytStreamStartedAt` grace timing, added `NO_MEDIA_PRESENT` completion detection, and added automatic failed-track skip recovery (up to 3 consecutive failures) so queues never stall into silence.

---

## [0.1.0] - 2026-11-04

### Added
- **YouTube Music (`WEB_REMIX`) InnerTube Search & Category Grouping:**
  - Direct integration with `https://music.youtube.com/youtubei/v1/search` using YouTube Music's `WEB_REMIX` client.
  - Grouped search results into **Singles & Songs**, **Official Studio Albums**, and **Community Playlists** with category filter pills (`All Grouped`, `Singles`, `Albums`, `Playlists`).
  - High-resolution `544×544` square album artwork upgrading (`upgrade_ytm_thumbnail`).
  - Infinite pagination and `+ Load More` support powered by YouTube Music continuation tokens.
- **Album & Playlist Tracklist Browsing:**
  - Added `get_youtube_playlist_tracks` Tauri command querying `https://music.youtube.com/youtubei/v1/next` to resolve full tracklists for official YouTube Music Albums (`OLAK5uy_...`) and Playlists (`PL...`).
  - Added interactive **Album Tracklist Drawer** in the search view, **Album Tracklist Panel** in the persistent right-hand sidebar, and **Playing from Album** tracklist on the **Now Playing Stage**.
- **Autoplay Radio & Continuous Queue Playback:**
  - Added **Autoplay Radio** (`RDAMVM{videoId}` Automix engine) that automatically queues ~15 matching tracks when the **Up Next** queue runs low.
  - Added automatic track-completion detection in `fetchPlaybackStatus` (`PLAYING` → `STOPPED`) to seamlessly advance to the next track in the album or Autoplay queue.
  - Added **Autoplay Radio (`ON` / `OFF`)** switch and `+ Radio` button in the right sidebar.
- **Local Audio Stream Proxy (`Axum` + `yt-dlp` + `ffmpeg`):**
  - Background Axum HTTP server bound to `0.0.0.0:0` serving `GET /stream/:video_id.mp3` and instant `<1ms` `HEAD` responses for Sonos `AVTransport` probes.
  - Pre-resolution stream URL caching (`RESOLVED_STREAM_URLS`) and real-time `192kbps` `audio/mpeg` (`.mp3`) transcoding via `ffmpeg` to prevent Sonos UPnP `701` errors.
  - Optional YouTube Premium browser cookie pass-through (`--cookies-from-browser`).
- **Interactive Scrub Bar & Seeking:**
  - Replaced static progress bars with interactive `<input type="range">` scrub sliders in both the bottom player dock (`VolumeControl.vue`) and `NowPlaying.vue`.
  - Added 1-second local progress clock synced with YouTube Music track durations and Sonos `RelTime`.
  - Added `seek_track` command supporting both fast `ffmpeg -ss` HTTP stream seeking (`?start=<seconds>`) for YouTube Music tracks and native UPnP `AVTransport:1#Seek` (`REL_TIME`) for Sonos Favorites.
- **Sonos Discovery, Transport Controls & Sonos Favorites (`FV:2`):**
  - UDP SSDP multicast discovery (`239.255.255.250:1900`) and speaker room/zone picker.
  - SOAP actions for `Play`, `Pause`, `Next`, `Previous`, `Seek`, `GetPositionInfo`, `GetTransportInfo`, `SetAVTransportURI`, `BecomeCoordinatorOfStandaloneGroup`, `GetVolume`, `SetVolume`, and `ContentDirectory:1#Browse` (`FV:2` Sonos Favorites).
- **macOS Hardware Media Key Integration:**
  - Native macOS `MPRemoteCommandCenter` and `MPNowPlayingInfoCenter` support via `souvlaki` so Logitech and Apple hardware media keys (`Play/Pause`, `Next`, `Previous`) work globally, alongside Web `MediaSession` and keyboard shortcuts.
- **Desktop Widescreen UI (`1180 × 780`):**
  - 3-column dark-mode desktop layout with left navigation & speaker zone sidebar, center YouTube Music / Favorites / Now Playing stage, right Album Tracklist & Up Next queue sidebar, and bottom transport/scrub/volume dock.

### Fixed
- Fixed macOS `.app` bundle subprocess `PATH` resolution (`enriched_path_env`) so `yt-dlp` and `ffmpeg` always use Homebrew Python 3.11+ (`/opt/homebrew/bin`) instead of Apple's older system Xcode Python 3.9 (`/usr/bin/python3`).
- Fixed Sonos UPnP `701` transition errors when playing ad-hoc streams or addressing grouped speakers.
- Added Pinia Hot Module Replacement (`acceptHMRUpdate`) support in `src/stores/sonos.ts`.

