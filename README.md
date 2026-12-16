# YouTube Music × Sonos Desktop Controller (`sonos-yt-osx-controller`)

A native macOS desktop application built with **Tauri v2 (Rust)** and **Vue 3 + TypeScript + Tailwind CSS v4** that bridges **YouTube Music** and **Sonos speakers** over your local network — without requiring cloud API keys, Sonos developer accounts, or AirPlay compression.

---

## ✨ Key Features

- **Authentic YouTube Music Search & Discovery (`WEB_REMIX` InnerTube API)**
  - Search YouTube Music directly with results grouped into **Singles & Songs**, **Official Studio Albums**, and **Featured + Community Playlists**.
  - **Recommended Mixes** shelf and sidebar quick-access powered by YouTube Music's `FEmusic_home` feed.
  - Infinite multi-page browsing powered by YouTube Music continuation tokens (`+ Load More` or scroll-to-load), high-resolution `544×544` artwork, and mood/genre filter chips.
- **Dedicated Album & Playlist Views + Hover Row Actions**
  - Click any Album, Playlist, or Recommended Mix to open a full-page detail view with ambient artwork color wash, **Play All**, and click-to-play tracks with hover-revealed actions.
- **Like (`👍`) / Dislike (`👎`) Controls & Personal Liked Songs (`LM`)**
  - Like tracks from search results, album views, or the bottom dock to save them into **Liked Songs**, or sync your YouTube Music `LM` library via browser cookies.
  - Disliking a playing track immediately skips it on Sonos and permanently excludes it from **Autoplay Radio** and queues.
- **Collapsible Queue / Autoplay Radio & Lyrics Drawer**
  - Toggle the right-hand drawer from the bottom player dock between **Up Next / Autoplay Radio** (`RDAMVM` Automix engine with automatic track advancement and failed-track recovery) and **Lyrics** (fetched directly from YouTube Music's `MPLYt_...` lyrics tab).
- **Sonos Multi-Room Grouping & Per-Room Volume**
  - Zero-config **SSDP multicast discovery** (`239.255.255.250:1900`) and UPnP `ZoneGroupTopology` support.
  - Compact **Rooms** pill in the bottom dock opens a native top-layer popover to switch rooms, group/ungroup multiple speakers (`x-rincon:`), and adjust per-room volume sliders.
  - Browse and one-click play your saved **Sonos Favorites** (`FV:2`).
- **macOS Menu Bar Mini-Player & Hardware Media Keys**
  - Native macOS menu bar tray dropdown showing the active track, Play/Pause, Next, Previous, Volume presets (`20%`–`80%`), Room switcher, and Open/Quit.
  - Closing the main window hides it to the menu bar so playback & Autoplay keep running.
  - Global macOS `MPRemoteCommandCenter` / `MPNowPlayingInfoCenter` integration via `souvlaki` for Logitech and Apple keyboard media keys.
- **Resilient Local Audio Stream Proxy (`Axum` + `yt-dlp` + `ffmpeg`)**
  - Pre-resolves direct YouTube Music audio URLs with matching `http_headers` (`15m` TTL cache) via `yt-dlp -j` and transcodes in real time to `192kbps` MP3 via `ffmpeg` with first-byte verification, automatic `403` refresh retry, `kill_on_drop` process cleanup, and `?start=<seconds>` scrubbing.
  - Optional YouTube Premium browser cookie selection inside the top-bar **Settings** popover.

---

## 🏗️ Architecture

```mermaid
flowchart LR
  subgraph macOS["macOS Desktop App (Tauri v2)"]
    UI["Vue 3 + Pinia UI\n(Explore, Album View, Queue/Lyrics, Rooms)"]
    TRAY["macOS Menu Bar Tray\n(tray.rs)"]
    CMD["Tauri Commands\n(commands.rs)"]
    YTM["YouTube Music InnerTube\n(Search, Home Mixes, Radio, Lyrics)"]
    PROXY["Axum Local HTTP Proxy\n(GET /stream/:id.mp3?start=s&t=ts)"]
    SOAP["Sonos SSDP & SOAP Client\n(AVTransport, RenderingControl, ZoneGroupTopology)"]
    KEYS["macOS Media Keys\n(souvlaki MPRemoteCommandCenter)"]
  end

  YT["YouTube Music CDN\n(yt-dlp -j + ffmpeg 192k MP3)"]
  SONOS["Sonos Speakers\n(Port 1400 UPnP/SOAP)"]

  UI <--> CMD
  TRAY <--> UI
  KEYS --> UI
  CMD --> YTM
  CMD --> SOAP
  SOAP -- "SetAVTransportURI / Group / Volume" --> SONOS
  SONOS -- "HTTP GET /stream/:id.mp3" --> PROXY
  PROXY -- "yt-dlp headers & ffmpeg -ss" --> YT
```

---

## 📂 Project Structure

```text
SonosController/
├── src/                                  # Vue 3 + TypeScript + Tailwind CSS v4 frontend
│   ├── App.vue                           # 2-column desktop shell, minimal search header & Settings popover
│   ├── style.css                         # Dark theme tokens & accessible custom range slider styles
│   ├── stores/
│   │   └── sonos.ts                      # Pinia store: Sonos polling, grouping, YT search/mixes/likes/lyrics, Autoplay
│   ├── types/
│   │   └── sonos.ts                      # TypeScript interfaces for devices, zone groups, playback, lyrics & YT tracks
│   └── components/
│       ├── YouTubeSearchView.vue         # Mood filters, Recommended Mixes, grouped Singles/Albums/Playlists
│       ├── CollectionDetailView.vue      # Dedicated full-page Album & Playlist view with ambient artwork glow
│       ├── LikedSongsView.vue            # Local + YouTube Music (LM) synced Liked Songs library
│       ├── FavoritesView.vue             # Native Sonos Favorites (FV:2) grid
│       ├── RightDrawer.vue               # Collapsible Up Next / Autoplay Radio & Lyrics side panel
│       ├── RoomsPopover.vue              # Bottom-dock multi-room grouping & per-room volume mixer popover
│       └── VolumeControl.vue             # Bottom player dock: Now Playing, Like/Dislike, transport, scrub & volume
└── src-tauri/                            # Rust backend (Tauri v2)
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── icons/                            # Custom macOS .icns, .ico & multi-res PNG app icon bundle
    └── src/
        ├── lib.rs                        # Tauri app builder, hide-to-tray window handling & command registration
        ├── tray.rs                       # Native macOS menu bar tray dropdown & live state updates
        ├── commands.rs                   # IPC commands exposed to the Vue frontend
        ├── media_keys.rs                 # macOS MPRemoteCommandCenter & MPNowPlayingInfoCenter integration
        ├── sonos/
        │   ├── discovery.rs              # UDP SSDP multicast discovery & device_description.xml parser
        │   ├── models.rs                 # Shared Rust data structures
        │   └── soap.rs                   # UPnP SOAP client (AVTransport, RenderingControl, ZoneGroupTopology, Favorites)
        └── streamer/
            └── mod.rs                    # Axum stream proxy, verified ffmpeg MP3 streaming, yt-dlp & InnerTube API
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

The compiled macOS installers will be output to:
- `src-tauri/target/release/bundle/dmg/Sonos Controller_0.2.0_aarch64.dmg`
- `src-tauri/target/release/bundle/macos/Sonos Controller.app`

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
