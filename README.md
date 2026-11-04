# YouTube Music × Sonos Desktop Controller (`sonos-yt-osx-controller`)

A native macOS desktop application built with **Tauri v2 (Rust)** and **Vue 3 + TypeScript + Tailwind CSS v4** that bridges **YouTube Music** and **Sonos speakers** over your local network — without requiring cloud API keys, Sonos developer accounts, or AirPlay compression.

---

## ✨ Key Features

- **Authentic YouTube Music Search (`WEB_REMIX` InnerTube API)**
  - Search YouTube Music directly with results grouped into **Singles & Songs**, **Official Studio Albums**, and **Community Playlists**.
  - Infinite multi-page browsing powered by YouTube Music continuation tokens (`+ Load More` or scroll-to-load).
  - High-resolution `544×544` album artwork and quick mood/genre station chips (*Top Tracks*, *Chill & Lo-Fi*, *Deep Focus*, *Indie & Alt*, *Electronic*, *Jazz Lounge*, *Rock Classics*, *R&B & Soul*).
- **Full Album & Playlist Tracklist Browsing**
  - Click any Album or Playlist to inspect its complete tracklist in both the center **Album Tracklist Drawer** and the persistent right-hand **Album Tracklist Sidebar**.
  - Play an entire album in order or jump to any individual song inside the release.
- **Autoplay Radio (`RDAMVM` Automix Engine)**
  - Automatically queues matching YouTube Music songs when your **Up Next** queue runs low and advances to the next track when the current song finishes on Sonos.
  - Toggle **Autoplay Radio (`ON` / `OFF`)** or pull fresh recommendations at any time with `+ Radio`.
- **Zero-Config Local Audio Stream Proxy (`Axum` + `yt-dlp` + `ffmpeg`)**
  - Spins up a lightweight background HTTP server bound to your Mac's LAN IP (`0.0.0.0:0`).
  - Pre-resolves and caches direct YouTube Music audio URLs via `yt-dlp` and transcodes in real time to `192kbps` `audio/mpeg` (`.mp3`) via `ffmpeg` so Sonos hardware decoders play every stream reliably without UPnP `701` errors.
- **Interactive Scrub Bar & Instant Seeking**
  - Live 1-second progress clock and draggable `<input type="range">` scrub bar in both the bottom player dock and the **Now Playing Stage**.
  - Supports instant HTTP input seeking (`?start=<seconds>` → `ffmpeg -ss`) for YouTube Music streams as well as native UPnP `AVTransport:1#Seek` (`REL_TIME`) for Sonos Favorites.
- **YouTube Premium Session Support**
  - Optional browser cookie selector (*Auto*, *Chrome*, *Safari*, *Arc*, *Brave*, *Firefox*, *None*) passed to `yt-dlp --cookies-from-browser` for ad-free YouTube Premium streams.
- **Native Sonos UPnP/SOAP & Sonos Favorites (`FV:2`)**
  - Zero-config **SSDP multicast discovery** (`239.255.255.250:1900`) finds all Sonos speakers and room zones on your LAN.
  - Browse and one-click play your saved **Sonos Favorites** via `ContentDirectory:1#Browse`.
  - Automatic standalone coordinator recovery (`BecomeCoordinatorOfStandaloneGroup`) when addressing grouped speakers.
- **macOS Hardware Media Keys (Logitech & Apple Keyboards)**
  - Native macOS `MPRemoteCommandCenter` and `MPNowPlayingInfoCenter` integration via `souvlaki`, plus Web `MediaSession` and keyboard shortcuts (`MediaPlayPause`, `MediaTrackNext`, `MediaTrackPrevious`, `Space`).

---

## 🏗️ Architecture

```mermaid
flowchart LR
  subgraph macOS["macOS Desktop App (Tauri v2)"]
    UI["Vue 3 + Pinia UI\n(Search, Album Tracklist, Scrub Bar)"]
    CMD["Tauri Commands\n(commands.rs)"]
    YTM["YouTube Music InnerTube\n(WEB_REMIX Search & Radio)"]
    PROXY["Axum Local HTTP Proxy\n(GET /stream/:id.mp3?start=s)"]
    SOAP["Sonos SSDP & SOAP Client\n(AVTransport / RenderingControl)"]
    KEYS["macOS Media Keys\n(souvlaki MPRemoteCommandCenter)"]
  end

  YT["YouTube Music CDN\n(yt-dlp + ffmpeg 192k MP3)"]
  SONOS["Sonos Speaker\n(Port 1400 UPnP/SOAP)"]

  UI <--> CMD
  KEYS --> UI
  CMD --> YTM
  CMD --> SOAP
  SOAP -- "SetAVTransportURI + Play" --> SONOS
  SONOS -- "HTTP GET /stream/:id.mp3" --> PROXY
  PROXY -- "yt-dlp -g & ffmpeg -ss" --> YT
```

---

## 📂 Project Structure

```text
SonosController/
├── src/                              # Vue 3 + TypeScript + Tailwind CSS v4 frontend
│   ├── App.vue                       # 3-column desktop shell, header search, Album Tracklist & Up Next sidebar
│   ├── style.css                     # Dark theme tokens & accessible custom range slider styles
│   ├── stores/
│   │   └── sonos.ts                  # Pinia store: Sonos polling, YT search, Album tracklists, Autoplay Radio, seeking
│   ├── types/
│   │   └── sonos.ts                  # TypeScript interfaces for devices, playback status, favorites, and YT tracks
│   └── components/
│       ├── YouTubeSearchView.vue     # Grouped Singles, Albums, Playlists + Album Tracklist Drawer + infinite scroll
│       ├── FavoritesView.vue         # Native Sonos Favorites (FV:2) grid
│       ├── NowPlaying.vue            # Now Playing stage with artwork, interactive scrub bar & active album tracklist
│       ├── VolumeControl.vue         # Persistent bottom player dock with transport controls, scrub bar & volume
│       └── DevicePicker.vue          # Sonos room/zone selector & SSDP discovery trigger
└── src-tauri/                        # Rust backend (Tauri v2)
    ├── Cargo.toml
    ├── tauri.conf.json
    └── src/
        ├── lib.rs                    # Tauri app builder, state management & command registration
        ├── commands.rs               # IPC commands exposed to the Vue frontend
        ├── media_keys.rs             # macOS MPRemoteCommandCenter & MPNowPlayingInfoCenter integration
        ├── sonos/
        │   ├── discovery.rs          # UDP SSDP multicast discovery & device_description.xml parser
        │   ├── models.rs             # Shared Rust data structures
        │   └── soap.rs               # UPnP SOAP client (AVTransport, RenderingControl, ContentDirectory)
        └── streamer/
            └── mod.rs                # Axum HTTP stream proxy, ffmpeg MP3 transcoding, yt-dlp & YouTube Music WEB_REMIX API
```

---

## 🛠️ Prerequisites

1. **macOS** (Apple Silicon or Intel)
2. **Rust & Cargo** (`rustup` stable toolchain)
3. **Node.js** (v18+ recommended)
4. **`yt-dlp` and `ffmpeg`** installed via Homebrew:

```bash
brew install yt-dlp ffmpeg
```

> **Note for macOS `.app` Bundles:** Ensure `/opt/homebrew/bin/python3` (Python 3.11+) is installed via Homebrew so `yt-dlp` can run when the packaged `.app` is launched directly from Finder or Dock.

---

## 🚀 Getting Started

### 1. Install Frontend Dependencies

```bash
npm install
```

### 2. Run in Development Mode

```bash
npm run tauri dev
```

### 3. Run Quality Checks & Unit Tests

```bash
# Type-check Vue/TypeScript and build frontend bundle
npm run build

# Run Rust compiler check and unit tests
cd src-tauri && cargo check && cargo test
```

### 4. Build Production macOS `.app` / `.dmg`

```bash
npm run tauri build
```

The compiled macOS application bundle will be output to:
`src-tauri/target/release/bundle/macos/Sonos Controller.app`

---

## ⌨️ Keyboard & Media Shortcuts

| Shortcut / Key | Action |
| :--- | :--- |
| **Play / Pause Hardware Key** (`F8` / Logitech Media Key) | Toggle Sonos Play / Pause |
| **Next Track Hardware Key** (`F9` / Logitech Media Key) | Skip to next track in Up Next / Autoplay Queue |
| **Previous Track Hardware Key** (`F7` / Logitech Media Key) | Return to previous track in history |
| **`Space`** (when not typing in an input) | Toggle Sonos Play / Pause |
| **`Enter`** (inside search input) | Execute immediate YouTube Music search |

---

## 📄 License

MIT
