<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import CollectionDetailView from "./components/CollectionDetailView.vue";
import FavoritesView from "./components/FavoritesView.vue";
import LikedSongsView from "./components/LikedSongsView.vue";
import RightDrawer from "./components/RightDrawer.vue";
import VolumeControl from "./components/VolumeControl.vue";
import YouTubeSearchView from "./components/YouTubeSearchView.vue";
import { useSonosStore } from "./stores/sonos";
import type { ActiveTab, YtTrackResult } from "./types/sonos";

const store = useSonosStore();
const SIDEBAR_STORAGE_KEY = "sonos_left_sidebar_open_v1";
const isLeftSidebarOpen = ref<boolean>(
  (() => {
    try {
      const saved = window.localStorage.getItem(SIDEBAR_STORAGE_KEY);
      return saved === null ? true : saved === "true";
    } catch {
      return true;
    }
  })()
);

function toggleLeftSidebar() {
  isLeftSidebarOpen.value = !isLeftSidebarOpen.value;
  try {
    window.localStorage.setItem(
      SIDEBAR_STORAGE_KEY,
      String(isLeftSidebarOpen.value)
    );
  } catch {
    // Ignore storage errors
  }
}

const navItems: { id: ActiveTab; label: string }[] = [
  { id: "youtube", label: "Home & Explore" },
  { id: "liked", label: "Liked Songs" },
  { id: "favorites", label: "Sonos Favorites" },
];

const browserOptions = [
  { id: "auto", label: "Auto (Unauthenticated)" },
  { id: "chrome", label: "Google Chrome" },
  { id: "safari", label: "Safari" },
  { id: "arc", label: "Arc Browser" },
  { id: "brave", label: "Brave" },
  { id: "firefox", label: "Firefox" },
  { id: "none", label: "No Cookies" },
];

function selectNavTab(tab: ActiveTab) {
  store.closeCollection();
  store.setActiveTab(tab);
}

function openMixFromSidebar(mix: YtTrackResult) {
  store.setActiveTab("youtube");
  void store.openCollection(mix);
}

function onSearchInput(event: Event) {
  const target = event.target as HTMLInputElement;
  store.closeCollection();
  store.searchYouTubeDebounced(target.value);
}

function onSearchKeydown(event: KeyboardEvent) {
  if (event.key === "Enter") {
    event.preventDefault();
    if (event.isComposing || event.keyCode === 229) {
      return;
    }
    store.closeCollection();
    void store.searchYouTubeImmediate();
  }
}

function onSearchSubmit(event: Event) {
  event.preventDefault();
  store.closeCollection();
  void store.searchYouTubeImmediate();
}

function onBrowserChange(event: Event) {
  const target = event.target as HTMLSelectElement;
  void store.setYtCookiesBrowser(target.value);
}

let unlistenMediaKey: UnlistenFn | null = null;
let unlistenTrayAction: UnlistenFn | null = null;

function handleMediaAction(action: string) {
  switch (action) {
    case "toggle":
    case "toggle-play-pause":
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

function handleTrayAction(payload: string) {
  if (payload.startsWith("vol:")) {
    const vol = Number.parseInt(payload.slice(4), 10);
    if (!Number.isNaN(vol)) {
      store.setVolumeDebounced(vol);
    }
    return;
  }
  if (payload.startsWith("room:")) {
    const ip = payload.slice(5);
    if (ip) {
      void store.selectDevice(ip);
    }
    return;
  }
  handleMediaAction(payload);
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
  if (!isTyping && (event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "b") {
    event.preventDefault();
    toggleLeftSidebar();
    return;
  }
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

  try {
    unlistenMediaKey = await listen<string>("sonos-media-key", (event) => {
      handleMediaAction(event.payload);
    });
    unlistenTrayAction = await listen<string>("sonos-tray-action", (event) => {
      handleTrayAction(event.payload);
    });
  } catch {
    // Ignore outside Tauri runtime
  }

  void store.setYtCookiesBrowser(store.ytCookiesBrowser, false);
  void store.discoverDevices();
  void store.fetchRecommendedPlaylists();
});

onUnmounted(() => {
  window.removeEventListener("keydown", onGlobalKeydown);
  if (unlistenMediaKey) {
    unlistenMediaKey();
    unlistenMediaKey = null;
  }
  if (unlistenTrayAction) {
    unlistenTrayAction();
    unlistenTrayAction = null;
  }
  store.stopPolling();
});
</script>

<template>
  <div
    class="w-full h-screen flex flex-col bg-zinc-950 text-zinc-100 overflow-hidden select-none"
  >
    <!-- Minimal Top Header Bar (macOS Titlebar Drag Region + Centered Search + Settings Popover) -->
    <header
      data-tauri-drag-region
      class="h-14 px-5 pl-22 flex items-center justify-between gap-6 border-b border-zinc-800/60 bg-zinc-950/95 shrink-0"
    >
      <!-- Sidebar Toggle & Subtle Brand Mark -->
      <div data-tauri-drag-region class="flex items-center gap-2.5 shrink-0">
        <button
          type="button"
          :aria-expanded="isLeftSidebarOpen"
          aria-label="Toggle left sidebar"
          title="Toggle Sidebar (⌘B)"
          class="p-1.5 min-w-8 min-h-8 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
          :class="
            isLeftSidebarOpen
              ? 'text-zinc-200 hover:bg-zinc-900'
              : 'text-amber-400 bg-amber-500/10 hover:bg-amber-500/20'
          "
          @click="toggleLeftSidebar"
        >
          <svg
            aria-hidden="true"
            class="w-4 h-4"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <rect x="3" y="3" width="18" height="18" rx="3" />
            <line x1="9" y1="3" x2="9" y2="21" />
          </svg>
        </button>

        <span
          class="w-6 h-6 rounded-lg bg-gradient-to-br from-amber-400 to-orange-500 text-zinc-950 flex items-center justify-center font-bold text-[11px] shadow-sm"
          aria-hidden="true"
        >
          ▶
        </span>
        <h1
          data-tauri-drag-region
          class="text-xs font-semibold tracking-tight text-zinc-200"
        >
          Sonos Controller
        </h1>
      </div>

      <!-- Centered Global Search -->
      <form
        class="flex-1 max-w-lg flex items-center"
        @submit="onSearchSubmit"
      >
        <label for="yt-search-input" class="visually-hidden">
          Search YouTube Music songs, albums, or artists
        </label>
        <div class="relative flex-1">
          <svg
            aria-hidden="true"
            class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-zinc-500"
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
            placeholder="Search songs, artists, albums, playlists…"
            class="w-full rounded-full bg-zinc-900/90 border border-zinc-800/80 pl-9 pr-4 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 hover:border-zinc-700 focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-1 transition-colors"
            @input="onSearchInput"
            @keydown="onSearchKeydown"
          />
        </div>
      </form>

      <!-- Settings Popover Trigger -->
      <div class="relative shrink-0">
        <button
          type="button"
          popovertarget="app-settings-popover"
          aria-label="Open settings"
          title="Settings"
          class="p-2 min-w-8 min-h-8 rounded-full text-zinc-400 hover:text-zinc-100 hover:bg-zinc-900 border border-transparent hover:border-zinc-800 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
        >
          <svg
            aria-hidden="true"
            class="w-4 h-4"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <circle cx="12" cy="12" r="3" />
            <path
              d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"
            />
          </svg>
        </button>

        <!-- Native Top-Layer Settings Popover -->
        <div
          id="app-settings-popover"
          popover="auto"
          class="m-0 fixed top-15 right-5 left-auto bottom-auto w-76 rounded-2xl bg-zinc-900/98 text-zinc-100 border border-zinc-700/80 shadow-2xl p-4 space-y-4 backdrop-blur-xl"
        >
          <div class="pb-2 border-b border-zinc-800">
            <h2 class="text-xs font-semibold uppercase tracking-wider text-zinc-300">
              Controller Settings
            </h2>
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between gap-2">
              <label
                for="yt-cookie-browser"
                class="block text-xs font-medium text-zinc-300"
              >
                YouTube Premium Browser Cookies
              </label>
              <button
                type="button"
                :disabled="store.isCheckingCookies"
                class="text-[11px] font-medium text-amber-400 hover:text-amber-300 transition-colors cursor-pointer disabled:opacity-50"
                @click="store.checkYtCookiesStatus()"
              >
                {{ store.isCheckingCookies ? "Checking…" : "Verify" }}
              </button>
            </div>
            <select
              id="yt-cookie-browser"
              :value="store.ytCookiesBrowser"
              class="w-full bg-zinc-950 text-zinc-100 border border-zinc-800 rounded-xl px-3 py-2 text-xs font-medium cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
              @change="onBrowserChange"
            >
              <option v-for="opt in browserOptions" :key="opt.id" :value="opt.id">
                {{ opt.label }}
              </option>
            </select>

            <!-- Live Cookie Verification Status Badge -->
            <div
              v-if="store.ytCookieStatus"
              role="status"
              aria-live="polite"
              class="flex items-start gap-2 px-2.5 py-2 rounded-xl border text-[11px] leading-snug"
              :class="{
                'bg-emerald-500/10 border-emerald-500/30 text-emerald-200':
                  store.ytCookieStatus.status === 'valid',
                'bg-amber-500/10 border-amber-500/30 text-amber-200':
                  store.ytCookieStatus.status === 'not_signed_in',
                'bg-rose-500/10 border-rose-500/30 text-rose-200':
                  store.ytCookieStatus.status === 'permission_error' ||
                  store.ytCookieStatus.status === 'error',
                'bg-zinc-950/70 border-zinc-800 text-zinc-400':
                  store.ytCookieStatus.status === 'unconfigured' ||
                  store.ytCookieStatus.status === 'not_installed',
              }"
            >
              <span
                class="mt-1 w-2 h-2 rounded-full shrink-0"
                :class="{
                  'bg-emerald-400': store.ytCookieStatus.status === 'valid',
                  'bg-amber-400': store.ytCookieStatus.status === 'not_signed_in',
                  'bg-rose-400':
                    store.ytCookieStatus.status === 'permission_error' ||
                    store.ytCookieStatus.status === 'error',
                  'bg-zinc-500':
                    store.ytCookieStatus.status === 'unconfigured' ||
                    store.ytCookieStatus.status === 'not_installed',
                }"
                aria-hidden="true"
              />
              <span>{{ store.ytCookieStatus.message }}</span>
            </div>
            <p v-else class="text-[11px] text-zinc-500 leading-relaxed">
              Select your signed-in browser and click <strong class="text-zinc-300">Verify</strong> to test YouTube Music cookies.
            </p>
          </div>

          <div class="flex flex-col gap-2 pt-2 border-t border-zinc-800">
            <button
              type="button"
              :disabled="store.isDiscovering"
              class="w-full px-3 py-2 min-h-8 rounded-xl text-xs font-medium text-zinc-200 bg-zinc-800 hover:bg-zinc-700 transition-colors cursor-pointer disabled:opacity-50"
              @click="store.discoverDevices()"
            >
              {{
                store.isDiscovering
                  ? "Scanning local network…"
                  : "Rescan Sonos Speakers"
              }}
            </button>
            <button
              type="button"
              :disabled="store.isSyncingLikes"
              class="w-full px-3 py-2 min-h-8 rounded-xl text-xs font-medium text-amber-300 bg-amber-500/10 hover:bg-amber-500/20 border border-amber-500/30 transition-colors cursor-pointer disabled:opacity-50"
              @click="store.syncYouTubeLikedMusic()"
            >
              {{
                store.isSyncingLikes
                  ? "Syncing YouTube Likes…"
                  : "Sync YouTube Music Likes"
              }}
            </button>
          </div>
        </div>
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

    <!-- Clean 2-Column Workspace + Collapsible Right Drawer (Queue / Lyrics) -->
    <div class="flex-1 flex min-h-0 overflow-hidden">
      <!-- Left Sidebar: Pure Music Navigation & Recommended Mixes (Collapsible) -->
      <aside
        v-if="isLeftSidebarOpen"
        aria-label="Library and recommended mixes"
        class="w-60 border-r border-zinc-800/60 bg-zinc-950/70 p-4 flex flex-col gap-6 overflow-y-auto shrink-0"
      >
        <!-- Primary Navigation -->
        <nav aria-label="Primary" class="space-y-1">
          <p
            class="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-500"
          >
            Library
          </p>
          <button
            v-for="item in navItems"
            :key="item.id"
            type="button"
            :aria-pressed="store.activeTab === item.id && !store.selectedCollection"
            class="w-full flex items-center justify-between px-3 py-2 min-h-9 rounded-xl text-xs font-medium transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
            :class="
              store.activeTab === item.id && !store.selectedCollection
                ? 'bg-zinc-800/90 text-amber-400 font-semibold'
                : 'text-zinc-300 hover:bg-zinc-900 hover:text-zinc-100'
            "
            @click="selectNavTab(item.id)"
          >
            <span>{{ item.label }}</span>
            <span
              v-if="item.id === 'liked' && store.likedTracks.length > 0"
              class="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-zinc-900 text-zinc-400"
            >
              {{ store.likedTracks.length }}
            </span>
          </button>
        </nav>

        <!-- Recommended Mixes -->
        <div class="space-y-2 flex-1 min-h-0 flex flex-col">
          <div class="flex items-center justify-between px-2.5">
            <p
              class="text-[10px] font-semibold uppercase tracking-wider text-zinc-500"
            >
              Recommended Mixes
            </p>
            <button
              type="button"
              :disabled="store.isLoadingRecommended"
              class="text-[10px] font-medium text-zinc-500 hover:text-amber-400 transition-colors cursor-pointer disabled:opacity-50"
              aria-label="Refresh recommended mixes"
              @click="store.fetchRecommendedPlaylists()"
            >
              {{ store.isLoadingRecommended ? "…" : "Refresh" }}
            </button>
          </div>

          <div
            v-if="store.isLoadingRecommended && store.recommendedPlaylists.length === 0"
            class="px-2.5 py-3 text-[11px] text-zinc-500"
          >
            Loading mixes…
          </div>

          <ul
            v-else-if="store.recommendedPlaylists.length > 0"
            role="list"
            aria-label="Recommended YouTube Music mixes"
            class="space-y-0.5 overflow-y-auto"
          >
            <li
              v-for="mix in store.recommendedPlaylists.slice(0, 8)"
              :key="`side-mix-${mix.videoId}`"
            >
              <button
                type="button"
                class="w-full flex items-center gap-2.5 px-2 py-1.5 rounded-xl text-left transition-colors cursor-pointer hover:bg-zinc-900/90 focus-visible:outline-2 focus-visible:outline-amber-500"
                :class="
                  store.selectedCollection?.videoId === mix.videoId
                    ? 'bg-zinc-900 text-amber-300'
                    : 'text-zinc-300'
                "
                @click="openMixFromSidebar(mix)"
              >
                <img
                  v-if="mix.thumbnailUrl"
                  :src="mix.thumbnailUrl"
                  :alt="`${mix.title} artwork`"
                  class="w-8 h-8 rounded-lg object-cover shrink-0 bg-zinc-900"
                  loading="lazy"
                />
                <div
                  v-else
                  class="w-8 h-8 rounded-lg bg-zinc-900 flex items-center justify-center text-xs text-zinc-500 shrink-0"
                  aria-hidden="true"
                >
                  ♫
                </div>
                <div class="min-w-0 flex-1">
                  <p class="text-xs font-medium truncate">
                    {{ mix.title }}
                  </p>
                  <p class="text-[10px] text-zinc-500 truncate">
                    {{ mix.artist }}
                  </p>
                </div>
              </button>
            </li>
          </ul>
        </div>
      </aside>

      <!-- Center Main Stage (Dedicated Album/Playlist View or Active Tab) -->
      <main class="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden bg-zinc-950">
        <CollectionDetailView v-if="store.selectedCollection" />
        <YouTubeSearchView v-else-if="store.activeTab === 'youtube'" />
        <LikedSongsView v-else-if="store.activeTab === 'liked'" />
        <FavoritesView v-else />
      </main>

      <!-- Collapsible Right Drawer (Queue / Autoplay & Lyrics) -->
      <RightDrawer />
    </div>

    <!-- Bottom Player Dock (Single Source of Truth: Now Playing, Transport, Queue/Lyrics, Rooms & Volume) -->
    <VolumeControl />
  </div>
</template>
