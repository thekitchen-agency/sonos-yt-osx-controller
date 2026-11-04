# Changelog

All notable changes to **YouTube Music × Sonos Desktop Controller** (`sonos-yt-osx-controller`) are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

