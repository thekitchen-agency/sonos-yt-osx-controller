<script setup lang="ts">
import { onMounted, onUnmounted } from "vue";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import DevicePicker from "./components/DevicePicker.vue";
import FavoritesView from "./components/FavoritesView.vue";
import NowPlaying from "./components/NowPlaying.vue";
import VolumeControl from "./components/VolumeControl.vue";
import YouTubeSearchView from "./components/YouTubeSearchView.vue";
import { MOOD_CATEGORIES, useSonosStore } from "./stores/sonos";
import type { ActiveTab } from "./types/sonos";

const store = useSonosStore();

const navItems: { id: ActiveTab; label: string }[] = [
  { id: "youtube", label: "YouTube Music" },
  { id: "favorites", label: "Sonos Favorites" },
  { id: "now-playing", label: "Now Playing Stage" },
];

const browserOptions = [
  { id: "auto", label: "YT Premium: Auto" },
  { id: "chrome", label: "YT Premium: Chrome" },
  { id: "safari", label: "YT Premium: Safari" },
  { id: "arc", label: "YT Premium: Arc" },
  { id: "brave", label: "YT Premium: Brave" },
  { id: "firefox", label: "YT Premium: Firefox" },
  { id: "none", label: "No Cookies" },
];

function onSearchInput(event: Event) {
  const target = event.target as HTMLInputElement;
  store.searchYouTubeDebounced(target.value);
}

function onSearchKeydown(event: KeyboardEvent) {
  if (event.key === "Enter") {
    event.preventDefault();
    // IME-safe Enter check per modern-web-guidance `ime-safe-enter-submit`
    if (event.isComposing || event.keyCode === 229) {
      return;
    }
    void store.searchYouTubeImmediate();
  }
}

function onSearchSubmit(event: Event) {
  event.preventDefault();
  void store.searchYouTubeImmediate();
}

function onBrowserChange(event: Event) {
  const target = event.target as HTMLSelectElement;
  void store.setYtCookiesBrowser(target.value);
}

function handleToggleAutoplay() {
  if (typeof store.toggleAutoplay === "function") {
    store.toggleAutoplay();
  } else {
    store.autoplayEnabled = !store.autoplayEnabled;
  }
}

function handleFetchRadio() {
  if (
    store.currentYtTrack &&
    typeof store.ensureAutoplayRecommendations === "function"
  ) {
    void store.ensureAutoplayRecommendations(store.currentYtTrack.videoId);
  }
}

function handleCloseCollection() {
  if (typeof store.closeCollection === "function") {
    store.closeCollection();
  } else {
    store.selectedCollection = null;
    store.collectionTracks = [];
  }
}

let unlistenMediaKey: UnlistenFn | null = null;

function handleMediaAction(action: string) {
  switch (action) {
    case "toggle":
      void store.togglePlayPause();
      break;
    case "play":
      if (!store.playbackStatus?.isPlaying) {
        void store.togglePlayPause();
      }
      break;
    case "pause":
      if (store.playbackStatus?.isPlaying) {
        void store.togglePlayPause();
      }
      break;
    case "next":
      void store.nextTrack();
      break;
    case "previous":
      void store.previousTrack();
      break;
  }
}

function onGlobalKeydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null;
  const tag = target?.tagName?.toLowerCase();
  const isTyping =
    tag === "input" ||
    tag === "textarea" ||
    tag === "select" ||
    target?.isContentEditable;

  if (event.key === "MediaPlayPause") {
    event.preventDefault();
    void store.togglePlayPause();
    return;
  }
  if (event.key === "MediaTrackNext") {
    event.preventDefault();
    void store.nextTrack();
    return;
  }
  if (event.key === "MediaTrackPrevious") {
    event.preventDefault();
    void store.previousTrack();
    return;
  }

  // Spacebar toggles play/pause when not focused inside a form control or button
  if (!isTyping && tag !== "button" && event.code === "Space") {
    event.preventDefault();
    void store.togglePlayPause();
  }
}

onMounted(async () => {
  try {
    const win = getCurrentWindow();
    void win.setFullscreen(false);
    void win.setSize(new LogicalSize(1180, 780));
  } catch {
    // Ignore outside Tauri runtime
  }

  window.addEventListener("keydown", onGlobalKeydown);

  // Register Web MediaSession handlers as secondary fallback
  if ("mediaSession" in navigator) {
    navigator.mediaSession.setActionHandler("play", () => handleMediaAction("play"));
    navigator.mediaSession.setActionHandler("pause", () => handleMediaAction("pause"));
    navigator.mediaSession.setActionHandler("previoustrack", () =>
      handleMediaAction("previous")
    );
    navigator.mediaSession.setActionHandler("nexttrack", () =>
      handleMediaAction("next")
    );
  }

  // Listen to native macOS MPRemoteCommandCenter events from Rust (`souvlaki`)
  try {
    unlistenMediaKey = await listen<string>("sonos-media-key", (event) => {
      handleMediaAction(event.payload);
    });
  } catch {
    // Ignore outside Tauri runtime
  }

  void store.discoverDevices();
});

onUnmounted(() => {
  window.removeEventListener("keydown", onGlobalKeydown);
  if (unlistenMediaKey) {
    unlistenMediaKey();
    unlistenMediaKey = null;
  }
  store.stopPolling();
});
</script>

<template>
  <div
    class="w-full h-screen flex flex-col bg-zinc-950 text-zinc-100 overflow-hidden select-none"
  >
    <!-- Top Desktop Header Bar (with macOS Titlebar Drag Region & Global Search) -->
    <header
      data-tauri-drag-region
      class="h-14 px-5 pl-22 flex items-center justify-between gap-6 border-b border-zinc-800/80 bg-zinc-950/95 shrink-0"
    >
      <!-- App Title -->
      <div data-tauri-drag-region class="flex items-center gap-2.5 shrink-0">
        <div
          class="w-7 h-7 rounded-lg bg-amber-500 text-zinc-950 flex items-center justify-center font-bold text-xs shadow-sm"
          aria-hidden="true"
        >
          ▶
        </div>
        <h1
          data-tauri-drag-region
          class="text-sm font-bold tracking-tight text-zinc-100"
        >
          YouTube Music <span class="text-amber-400 font-normal">×</span> Sonos
        </h1>
      </div>

      <!-- Global YouTube Music Search Form -->
      <form
        class="flex-1 max-w-xl flex items-center gap-2"
        @submit="onSearchSubmit"
      >
        <label for="yt-search-input" class="visually-hidden">
          Search YouTube Music songs, albums, or artists
        </label>
        <div class="relative flex-1">
          <svg
            aria-hidden="true"
            class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-zinc-400"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
          >
            <circle cx="11" cy="11" r="8" />
            <line x1="21" y1="21" x2="16.65" y2="16.65" />
          </svg>
          <input
            id="yt-search-input"
            type="search"
            :value="store.ytQuery"
            placeholder="Search songs, artists, albums on YouTube Music…"
            class="w-full rounded-full bg-zinc-900 border border-zinc-800 pl-10 pr-4 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-1"
            @input="onSearchInput"
            @keydown="onSearchKeydown"
          />
        </div>
        <button
          type="submit"
          :disabled="store.isSearchingYt || !store.ytQuery.trim()"
          class="px-4 py-1.5 min-h-8 rounded-full text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-400 focus-visible:outline-offset-2"
        >
          {{ store.isSearchingYt ? "Searching…" : "Search" }}
        </button>
      </form>

      <!-- Right Header Controls: YT Premium Session & Active Speaker -->
      <div class="flex items-center gap-3 shrink-0">
        <label for="yt-cookie-browser" class="visually-hidden">
          YouTube Premium Browser Session
        </label>
        <select
          id="yt-cookie-browser"
          :value="store.ytCookiesBrowser"
          class="bg-zinc-900 text-amber-300 border border-zinc-800 rounded-lg px-2.5 py-1.5 text-xs font-medium cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
          @change="onBrowserChange"
        >
          <option v-for="opt in browserOptions" :key="opt.id" :value="opt.id">
            {{ opt.label }}
          </option>
        </select>
      </div>
    </header>

    <!-- Non-intrusive Status / Error Banner -->
    <div
      v-if="store.error"
      role="status"
      aria-live="polite"
      class="mx-6 mt-2 px-4 py-2 rounded-xl bg-rose-950/80 border border-rose-800/70 text-rose-200 text-xs flex items-center justify-between gap-2 shrink-0"
    >
      <span class="truncate">{{ store.error }}</span>
      <button
        type="button"
        class="text-rose-300 hover:text-white text-xs font-semibold px-1.5 cursor-pointer"
        aria-label="Dismiss error message"
        @click="store.error = null"
      >
        ✕
      </button>
    </div>

    <!-- 3-Column Desktop Workspace -->
    <div class="flex-1 flex min-h-0 overflow-hidden">
      <!-- Left Sidebar: Navigation, Moods & Sonos Speaker Zones -->
      <aside
        aria-label="Sidebar navigation and speaker zones"
        class="w-64 border-r border-zinc-800/80 bg-zinc-950/60 p-4 flex flex-col justify-between gap-4 overflow-y-auto shrink-0"
      >
        <div class="space-y-5">
          <!-- Primary View Switcher -->
          <nav aria-label="Primary views" class="space-y-1">
            <p
              class="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-500"
            >
              Library & Browse
            </p>
            <button
              v-for="item in navItems"
              :key="item.id"
              type="button"
              :aria-pressed="store.activeTab === item.id"
              class="w-full flex items-center justify-between px-3 py-2 min-h-9 rounded-xl text-xs font-semibold transition-all cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
              :class="
                store.activeTab === item.id
                  ? 'bg-amber-500 text-zinc-950 shadow-sm'
                  : 'text-zinc-300 hover:bg-zinc-900 hover:text-zinc-100'
              "
              @click="store.setActiveTab(item.id)"
            >
              <span>{{ item.label }}</span>
            </button>
          </nav>

          <!-- Quick Mood Stations -->
          <div class="space-y-1">
            <p
              class="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-500"
            >
              Quick Mixes
            </p>
            <div class="grid grid-cols-2 gap-1.5">
              <button
                v-for="mood in MOOD_CATEGORIES"
                :key="mood.id"
                type="button"
                class="px-2.5 py-1.5 rounded-lg text-[11px] font-medium text-left truncate transition-colors cursor-pointer"
                :class="
                  store.activeMoodId === mood.id && store.activeTab === 'youtube'
                    ? 'bg-zinc-800 text-amber-300 border border-zinc-700'
                    : 'bg-zinc-900/60 text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200 border border-zinc-800/60'
                "
                @click="store.selectMoodCategory(mood.id)"
              >
                {{ mood.label }}
              </button>
            </div>
          </div>
        </div>

        <!-- Sonos Speaker Zone Selector -->
        <div class="pt-3 border-t border-zinc-800/80">
          <DevicePicker />
        </div>
      </aside>

      <!-- Center Main Content Area -->
      <main class="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden bg-zinc-950">
        <YouTubeSearchView v-if="store.activeTab === 'youtube'" />
        <FavoritesView v-else-if="store.activeTab === 'favorites'" />
        <NowPlaying v-else />
      </main>

      <!-- Right Sidebar: Album Tracklist & Up Next / Autoplay Queue (Always Visible) -->
      <aside
        aria-label="Album Tracklist and Up Next Queue"
        class="w-80 border-l border-zinc-800/80 bg-zinc-950/75 p-4 flex flex-col gap-3 min-h-0 shrink-0"
      >
        <!-- Autoplay Radio Switch Card -->
        <div
          class="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-zinc-900/80 border border-zinc-800/90 shrink-0"
        >
          <div class="min-w-0">
            <div class="flex items-center gap-1.5">
              <span class="text-xs font-semibold text-zinc-100">Autoplay Radio</span>
              <span
                class="px-1.5 py-0.2 rounded text-[9px] font-bold uppercase tracking-wider"
                :class="
                  store.autoplayEnabled
                    ? 'bg-emerald-500/20 text-emerald-300 border border-emerald-500/30'
                    : 'bg-zinc-800 text-zinc-400'
                "
              >
                {{ store.autoplayEnabled ? "ON" : "OFF" }}
              </span>
            </div>
            <p class="text-[10px] text-zinc-400 truncate">
              {{
                store.isFetchingAutoplay
                  ? "Finding matching YouTube Music tracks…"
                  : "Auto-queues matching songs next"
              }}
            </p>
          </div>

          <button
            type="button"
            role="switch"
            :aria-checked="store.autoplayEnabled !== false"
            aria-label="Toggle Autoplay Radio"
            class="relative inline-flex h-6 w-11 shrink-0 cursor-pointer rounded-full border-2 border-transparent transition-colors duration-200 ease-in-out focus-visible:outline-2 focus-visible:outline-amber-500"
            :class="store.autoplayEnabled !== false ? 'bg-amber-500' : 'bg-zinc-700'"
            @click="handleToggleAutoplay"
          >
            <span
              aria-hidden="true"
              class="pointer-events-none inline-block h-5 w-5 transform rounded-full bg-zinc-950 shadow ring-0 transition duration-200 ease-in-out"
              :class="store.autoplayEnabled !== false ? 'translate-x-5' : 'translate-x-0'"
            />
          </button>
        </div>

        <!-- Active Album / Playlist Tracklist Section (Shown whenever an Album/Playlist is active) -->
        <div
          v-if="store.selectedCollection"
          class="flex flex-col min-h-0 max-h-[54%] rounded-xl bg-zinc-900/60 border border-sky-500/35 overflow-hidden shrink-0"
        >
          <div
            class="flex items-center justify-between gap-2 px-3 py-2 bg-sky-500/10 border-b border-zinc-800/80 shrink-0"
          >
            <div class="flex items-center gap-2 min-w-0">
              <img
                v-if="store.selectedCollection.thumbnailUrl"
                :src="store.selectedCollection.thumbnailUrl"
                :alt="store.selectedCollection.title"
                class="w-8 h-8 rounded-lg object-cover shrink-0 border border-zinc-700"
              />
              <div class="min-w-0">
                <p class="text-[10px] font-bold uppercase tracking-wider text-sky-300">
                  Album Tracklist ({{ store.collectionTracks.length }})
                </p>
                <p class="text-xs font-semibold text-zinc-100 truncate">
                  {{ store.selectedCollection.title }}
                </p>
              </div>
            </div>
            <button
              type="button"
              class="text-zinc-400 hover:text-zinc-100 text-xs px-1.5 py-0.5 rounded bg-zinc-950/60 cursor-pointer shrink-0"
              aria-label="Close album tracklist"
              @click="handleCloseCollection"
            >
              ✕
            </button>
          </div>

          <div
            v-if="store.isLoadingCollection"
            class="py-6 text-center text-xs text-zinc-400"
          >
            Loading album tracks…
          </div>

          <ul
            v-else-if="store.collectionTracks.length > 0"
            role="list"
            class="flex-1 overflow-y-auto divide-y divide-zinc-800/50 min-h-0"
          >
            <li
              v-for="(track, idx) in store.collectionTracks"
              :key="`side-alb-${track.videoId}-${idx}`"
              class="flex items-center gap-2 px-2.5 py-1.5 hover:bg-zinc-800/70 transition-colors"
              :class="{
                'bg-amber-500/15': store.currentYtTrack?.videoId === track.videoId,
              }"
            >
              <span
                class="w-5 text-center text-[11px] font-mono shrink-0"
                :class="
                  store.currentYtTrack?.videoId === track.videoId
                    ? 'text-amber-400 font-bold'
                    : 'text-zinc-500'
                "
              >
                {{
                  store.currentYtTrack?.videoId === track.videoId
                    ? "▶"
                    : idx + 1
                }}
              </span>
              <button
                type="button"
                class="flex-1 min-w-0 text-left cursor-pointer"
                @click="
                  () => {
                    store.ytQueue = store.collectionTracks.slice(idx + 1);
                    store.streamYouTubeTrack(track, false);
                  }
                "
              >
                <p
                  class="text-xs font-medium truncate"
                  :class="
                    store.currentYtTrack?.videoId === track.videoId
                      ? 'text-amber-300 font-semibold'
                      : 'text-zinc-200'
                  "
                >
                  {{ track.title }}
                </p>
              </button>
              <span class="text-[10px] font-mono text-zinc-400 shrink-0">
                {{ track.duration }}
              </span>
            </li>
          </ul>
        </div>

        <!-- Up Next & Autoplay Queue Section -->
        <div class="flex-1 flex flex-col min-h-0">
          <div class="flex items-center justify-between mb-2 shrink-0">
            <h2 class="text-xs font-semibold uppercase tracking-wider text-zinc-400">
              Up Next ({{ store.ytQueue.length }})
            </h2>
            <div class="flex items-center gap-2">
              <button
                v-if="store.currentYtTrack && store.autoplayEnabled !== false"
                type="button"
                class="text-[11px] text-amber-300 hover:text-amber-200 cursor-pointer"
                @click="handleFetchRadio"
              >
                + Radio
              </button>
              <button
                v-if="store.ytQueue.length > 0"
                type="button"
                class="text-[11px] text-zinc-400 hover:text-rose-300 cursor-pointer"
                @click="store.clearQueue()"
              >
                Clear
              </button>
            </div>
          </div>

          <ul
            v-if="store.ytQueue.length > 0"
            role="list"
            class="flex-1 overflow-y-auto space-y-1.5 pr-0.5 min-h-0"
          >
            <li
              v-for="(item, idx) in store.ytQueue"
              :key="`q-${item.videoId}-${idx}`"
              class="flex items-center gap-2.5 p-2 rounded-xl bg-zinc-900/60 hover:bg-zinc-800/70 border border-zinc-800/70 group"
            >
              <button
                type="button"
                class="flex-1 flex items-center gap-2.5 text-left min-w-0 cursor-pointer"
                @click="
                  () => {
                    store.removeFromQueue(idx);
                    store.streamYouTubeTrack(item, false);
                  }
                "
              >
                <img
                  v-if="item.thumbnailUrl"
                  :src="item.thumbnailUrl"
                  :alt="`Thumbnail for ${item.title}`"
                  class="w-9 h-9 rounded-md object-cover shrink-0 bg-zinc-950"
                />
                <div class="min-w-0 flex-1">
                  <p class="text-xs font-medium text-zinc-200 truncate">
                    {{ item.title }}
                  </p>
                  <p class="text-[10px] text-zinc-400 truncate">
                    {{ item.artist }}
                  </p>
                </div>
              </button>
              <button
                type="button"
                class="text-zinc-500 hover:text-rose-400 text-xs px-1 cursor-pointer"
                :aria-label="`Remove ${item.title} from queue`"
                @click="store.removeFromQueue(idx)"
              >
                ✕
              </button>
            </li>
          </ul>

          <div
            v-else
            class="flex-1 flex flex-col items-center justify-center text-center px-3 text-zinc-500"
          >
            <p class="text-xs font-medium text-zinc-400 mb-1">Queue is Empty</p>
            <p class="text-[11px] text-zinc-500">
              Play any song or album — with Autoplay ON, matching YouTube Music tracks are queued automatically.
            </p>
          </div>
        </div>
      </aside>
    </div>

    <!-- Full-Width Bottom Player Bar -->
    <VolumeControl />
  </div>
</template>
