<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { MOOD_CATEGORIES, useSonosStore } from "../stores/sonos";
import type { YtTrackResult } from "../types/sonos";

const store = useSonosStore();
const scrollContainerRef = ref<HTMLElement | null>(null);

async function handleOpenCollection(item: YtTrackResult) {
  if (typeof store.openCollection === "function") {
    await store.openCollection(item);
    return;
  }
  const pid = item.playlistId || item.videoId;
  if (!pid) return;
  store.selectedCollection = item;
  store.collectionTracks = [];
  store.isLoadingCollection = true;
  try {
    const tracks = await invoke<YtTrackResult[]>("get_youtube_playlist_tracks", {
      playlistId: pid,
    });
    store.collectionTracks = tracks.map((t) => ({
      ...t,
      thumbnailUrl: t.thumbnailUrl || item.thumbnailUrl,
    }));
  } finally {
    store.isLoadingCollection = false;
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

watch(
  () => store.selectedCollection,
  (newCol) => {
    if (newCol && scrollContainerRef.value) {
      scrollContainerRef.value.scrollTo({ top: 0, behavior: "smooth" });
    }
  }
);

type GroupFilter = "all" | "single" | "album" | "playlist";
const selectedGroupFilter = ref<GroupFilter>("all");

const singleTracks = computed<YtTrackResult[]>(() =>
  store.ytResults.filter((t) => !t.category || t.category === "single")
);

const albumItems = computed<YtTrackResult[]>(() =>
  store.ytResults.filter((t) => t.category === "album")
);

const playlistItems = computed<YtTrackResult[]>(() =>
  store.ytResults.filter((t) => t.category === "playlist")
);

const groupFilters = computed(() => [
  { id: "all" as const, label: "All Grouped", count: store.ytResults.length },
  { id: "single" as const, label: "Singles", count: singleTracks.value.length },
  { id: "album" as const, label: "Albums", count: albumItems.value.length },
  {
    id: "playlist" as const,
    label: "Playlists",
    count: playlistItems.value.length,
  },
]);

const activeSectionTitle = computed(() => {
  if (store.ytQuery.trim()) {
    return `Results for "${store.ytQuery.trim()}"`;
  }
  const mood = MOOD_CATEGORIES.find((m) => m.id === store.activeMoodId);
  return mood ? mood.label : "Recommended Music";
});

function onScrollContainer(event: Event) {
  const el = event.target as HTMLElement | null;
  if (!el || store.isLoadingMoreYt || store.isSearchingYt) return;
  const remaining = el.scrollHeight - el.scrollTop - el.clientHeight;
  if (remaining < 180 && store.ytResults.length > 0) {
    void store.loadMoreYouTubeResults(selectedGroupFilter.value);
  }
}

onMounted(() => {
  if (store.ytResults.length === 0 && !store.isSearchingYt) {
    void store.selectMoodCategory(store.activeMoodId || "trending");
  }
});
</script>

<template>
  <section
    ref="scrollContainerRef"
    class="flex-1 flex flex-col min-h-0 overflow-y-auto px-6 py-5 space-y-6"
    @scroll="onScrollContainer"
  >
    <!-- Top Bar: Mood Filters + Group Filter Tabs + Play All -->
    <div class="space-y-3">
      <div class="flex items-center justify-between gap-4 flex-wrap">
        <div
          role="group"
          aria-label="YouTube Music mood and genre filters"
          class="flex items-center gap-2 flex-wrap"
        >
          <button
            v-for="mood in MOOD_CATEGORIES"
            :key="mood.id"
            type="button"
            :aria-pressed="store.activeMoodId === mood.id && !store.ytQuery.trim()"
            class="px-3.5 py-1.5 min-h-8 rounded-full text-xs font-medium transition-all cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
            :class="
              store.activeMoodId === mood.id && !store.ytQuery.trim()
                ? 'bg-zinc-100 text-zinc-950 font-semibold shadow-sm'
                : 'bg-zinc-900 text-zinc-300 border border-zinc-800 hover:bg-zinc-800 hover:text-zinc-100'
            "
            @click="store.selectMoodCategory(mood.id)"
          >
            {{ mood.label }}
          </button>
        </div>

        <button
          v-if="store.ytResults.length > 0"
          type="button"
          :disabled="!store.selectedIp"
          class="inline-flex items-center gap-2 px-4 py-1.5 min-h-8 rounded-full text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 transition-all cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-400 focus-visible:outline-offset-2 shrink-0"
          @click="store.playAllFromIndex(0)"
        >
          <svg aria-hidden="true" class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="currentColor">
            <path d="M8 5v14l11-7z" />
          </svg>
          <span>Play All on Sonos</span>
        </button>
      </div>

      <!-- Category Group Filter Bar (All Grouped / Singles / Albums / Playlists) -->
      <div
        v-if="store.ytResults.length > 0"
        class="flex items-center justify-between gap-3 pt-1 border-b border-zinc-800/80 pb-2.5"
      >
        <div
          role="group"
          aria-label="Filter results by Singles, Albums, or Playlists"
          class="flex items-center gap-1.5"
        >
          <button
            v-for="gf in groupFilters"
            :key="gf.id"
            type="button"
            :aria-pressed="selectedGroupFilter === gf.id"
            class="inline-flex items-center gap-1.5 px-3 py-1 min-h-7 rounded-lg text-xs font-semibold transition-all cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
            :class="
              selectedGroupFilter === gf.id
                ? 'bg-amber-500/20 text-amber-300 border border-amber-500/40'
                : 'bg-zinc-900/70 text-zinc-400 border border-zinc-800/80 hover:text-zinc-200'
            "
            @click="selectedGroupFilter = gf.id"
          >
            <span>{{ gf.label }}</span>
            <span
              class="px-1.5 py-0.2 rounded-full text-[10px] font-mono bg-zinc-950/80 text-zinc-400"
            >
              {{ gf.count }}
            </span>
          </button>
        </div>

        <span class="text-xs text-zinc-400">
          {{ activeSectionTitle }} · Page {{ store.ytPage }}
          <template v-if="store.isSearchingYt || store.isLoadingMoreYt">
            · Loading…
          </template>
        </span>
      </div>
    </div>

    <!-- Loading Skeleton State -->
    <div
      v-if="store.isSearchingYt && store.ytResults.length === 0"
      class="flex-1 flex flex-col items-center justify-center py-16 text-center"
    >
      <div
        class="w-10 h-10 rounded-full border-2 border-amber-500 border-t-transparent animate-spin mb-3"
        aria-hidden="true"
      />
      <p class="text-sm font-medium text-zinc-200">
        Searching YouTube Music Singles, Albums & Playlists…
      </p>
    </div>

    <template v-else-if="store.ytResults.length > 0">
      <!-- ACTIVE ALBUM / PLAYLIST TRACKLIST DRAWER -->
      <div
        v-if="store.selectedCollection"
        class="rounded-2xl bg-zinc-900/90 border border-sky-500/40 shadow-2xl overflow-hidden"
      >
        <div
          class="flex items-center justify-between gap-4 p-4 bg-gradient-to-r from-sky-500/15 via-zinc-900 to-zinc-900 border-b border-zinc-800"
        >
          <div class="flex items-center gap-4 min-w-0">
            <img
              v-if="store.selectedCollection.thumbnailUrl"
              :src="store.selectedCollection.thumbnailUrl"
              :alt="store.selectedCollection.title"
              class="w-16 h-16 rounded-xl object-cover border border-zinc-700 shadow-md shrink-0"
            />
            <div class="min-w-0">
              <span
                class="inline-block px-2 py-0.5 rounded text-[10px] font-bold uppercase tracking-wider bg-sky-500/20 text-sky-300 border border-sky-500/30 mb-1"
              >
                {{
                  store.selectedCollection.category === "playlist"
                    ? "YouTube Music Playlist"
                    : "Official YouTube Music Album"
                }}
              </span>
              <h3 class="text-base font-bold text-zinc-100 truncate">
                {{ store.selectedCollection.title }}
              </h3>
              <p class="text-xs text-zinc-400 truncate">
                {{ store.selectedCollection.artist }} ·
                {{ store.selectedCollection.duration }}
                <template v-if="store.collectionTracks.length > 0">
                  · {{ store.collectionTracks.length }} tracks
                </template>
              </p>
            </div>
          </div>

          <div class="flex items-center gap-2 shrink-0">
            <button
              type="button"
              :disabled="!store.selectedIp || store.isLoadingCollection"
              class="inline-flex items-center gap-1.5 px-3.5 py-1.5 min-h-8 rounded-lg text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 transition-colors cursor-pointer disabled:opacity-50"
              @click="store.streamYouTubeTrack(store.selectedCollection, false)"
            >
              <svg aria-hidden="true" class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="currentColor">
                <path d="M8 5v14l11-7z" />
              </svg>
              <span>Play All</span>
            </button>

            <button
              type="button"
              :disabled="store.isLoadingCollection"
              class="px-3 py-1.5 min-h-8 rounded-lg text-xs font-medium text-zinc-200 bg-zinc-800 hover:bg-zinc-700 border border-zinc-700 transition-colors cursor-pointer disabled:opacity-50"
              @click="store.addToQueue(store.selectedCollection)"
            >
              + Queue Album
            </button>

            <button
              type="button"
              class="px-2.5 py-1.5 min-h-8 rounded-lg text-xs font-medium text-zinc-400 hover:text-zinc-100 bg-zinc-950/70 hover:bg-zinc-800 border border-zinc-800 transition-colors cursor-pointer"
              @click="handleCloseCollection"
            >
              Close ✕
            </button>
          </div>
        </div>

        <div
          v-if="store.isLoadingCollection"
          class="py-8 flex items-center justify-center gap-2.5 text-xs text-zinc-400"
        >
          <span
            class="w-4 h-4 rounded-full border-2 border-sky-400 border-t-transparent animate-spin"
            aria-hidden="true"
          />
          <span>Loading album tracklist from YouTube Music…</span>
        </div>

        <ul
          v-else-if="store.collectionTracks.length > 0"
          role="list"
          class="divide-y divide-zinc-800/60 max-h-72 overflow-y-auto"
        >
          <li
            v-for="(track, idx) in store.collectionTracks"
            :key="`col-track-${track.videoId}-${idx}`"
            class="flex items-center gap-3 px-4 py-2 hover:bg-zinc-800/60 transition-colors"
            :class="{
              'bg-amber-500/10': store.currentYtTrack?.videoId === track.videoId,
            }"
          >
            <span class="w-6 text-center text-xs font-mono text-zinc-500 shrink-0">
              {{ idx + 1 }}
            </span>
            <div class="flex-1 min-w-0">
              <p
                class="text-xs font-semibold truncate"
                :class="
                  store.currentYtTrack?.videoId === track.videoId
                    ? 'text-amber-300'
                    : 'text-zinc-100'
                "
              >
                {{ track.title }}
              </p>
              <p class="text-[11px] text-zinc-400 truncate">
                {{ track.artist }}
              </p>
            </div>
            <span class="text-xs font-mono text-zinc-400 shrink-0">
              {{ track.duration }}
            </span>
            <button
              type="button"
              class="px-2 py-1 rounded text-[11px] font-medium text-zinc-300 hover:text-zinc-100 bg-zinc-950 border border-zinc-800 cursor-pointer"
              @click="store.addToQueue(track)"
            >
              + Queue
            </button>
            <button
              type="button"
              :disabled="!store.selectedIp || store.streamingVideoId === track.videoId"
              class="px-2.5 py-1 rounded text-[11px] font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 cursor-pointer disabled:opacity-50"
              @click="
                () => {
                  store.ytQueue = store.collectionTracks.slice(idx + 1);
                  store.streamYouTubeTrack(track, false);
                }
              "
            >
              Play
            </button>
          </li>
        </ul>
      </div>

      <!-- 1. SINGLES / SONGS GROUP -->
      <div
        v-if="
          (selectedGroupFilter === 'all' || selectedGroupFilter === 'single') &&
          singleTracks.length > 0
        "
        class="space-y-3"
      >
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <span
              class="px-2 py-0.5 rounded-md text-[10px] font-bold uppercase tracking-wider bg-amber-500/20 text-amber-300 border border-amber-500/30"
            >
              Singles & Songs
            </span>
            <h2 class="text-base font-bold tracking-tight text-zinc-100">
              Top Tracks ({{ singleTracks.length }})
            </h2>
          </div>

          <button
            type="button"
            :disabled="store.isLoadingMoreYt"
            class="px-3 py-1 rounded-lg text-xs font-medium text-amber-300 bg-amber-500/10 hover:bg-amber-500/20 border border-amber-500/30 transition-colors cursor-pointer disabled:opacity-50"
            @click="store.loadMoreYouTubeResults('single')"
          >
            {{ store.isLoadingMoreYt ? "Loading…" : "+ Load More Singles" }}
          </button>
        </div>

        <ul
          role="list"
          class="divide-y divide-zinc-800/60 rounded-2xl bg-zinc-900/40 border border-zinc-800/80 overflow-hidden"
        >
          <li
            v-for="(track, index) in singleTracks"
            :key="`single-${track.videoId}`"
            class="flex items-center gap-3.5 px-4 py-2.5 hover:bg-zinc-800/60 transition-colors group"
            :class="{
              'bg-amber-500/10': store.currentYtTrack?.videoId === track.videoId,
            }"
          >
            <span class="w-6 text-center text-xs font-mono text-zinc-500 shrink-0">
              {{ index + 1 }}
            </span>

            <div
              class="relative w-11 h-11 rounded-lg bg-zinc-950 border border-zinc-800 overflow-hidden shrink-0"
            >
              <img
                v-if="track.thumbnailUrl"
                :src="track.thumbnailUrl"
                :alt="`Thumbnail for ${track.title}`"
                class="w-full h-full object-cover"
              />
            </div>

            <div class="flex-1 min-w-0">
              <p
                class="text-sm font-semibold truncate"
                :class="
                  store.currentYtTrack?.videoId === track.videoId
                    ? 'text-amber-300'
                    : 'text-zinc-100'
                "
              >
                {{ track.title }}
              </p>
              <p class="text-xs text-zinc-400 truncate">
                {{ track.artist }} · Single
              </p>
            </div>

            <span class="text-xs font-mono text-zinc-400 shrink-0">
              {{ track.duration }}
            </span>

            <div class="flex items-center gap-2 shrink-0">
              <button
                type="button"
                class="px-2.5 py-1.5 min-h-8 rounded-lg text-xs font-medium text-zinc-300 hover:text-zinc-100 bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
                @click="store.addToQueue(track)"
              >
                + Queue
              </button>

              <button
                type="button"
                :disabled="!store.selectedIp || store.streamingVideoId === track.videoId"
                class="inline-flex items-center gap-1.5 px-3 py-1.5 min-h-8 rounded-lg text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-400"
                @click="store.streamYouTubeTrack(track, true)"
              >
                <svg
                  v-if="store.streamingVideoId === track.videoId"
                  aria-hidden="true"
                  class="w-3.5 h-3.5 animate-spin"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.5"
                >
                  <path d="M21 12a9 9 0 1 1-6.219-8.56" />
                </svg>
                <svg
                  v-else
                  aria-hidden="true"
                  class="w-3.5 h-3.5"
                  viewBox="0 0 24 24"
                  fill="currentColor"
                >
                  <path d="M8 5v14l11-7z" />
                </svg>
                <span>Play</span>
              </button>
            </div>
          </li>
        </ul>
      </div>

      <!-- 2. ALBUMS GROUP -->
      <div
        v-if="
          (selectedGroupFilter === 'all' || selectedGroupFilter === 'album') &&
          albumItems.length > 0
        "
        class="space-y-3"
      >
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <span
              class="px-2 py-0.5 rounded-md text-[10px] font-bold uppercase tracking-wider bg-sky-500/20 text-sky-300 border border-sky-500/30"
            >
              Albums
            </span>
            <h2 class="text-base font-bold tracking-tight text-zinc-100">
              Albums & Full Releases ({{ albumItems.length }})
            </h2>
          </div>

          <button
            type="button"
            :disabled="store.isLoadingMoreYt"
            class="px-3 py-1 rounded-lg text-xs font-medium text-sky-300 bg-sky-500/10 hover:bg-sky-500/20 border border-sky-500/30 transition-colors cursor-pointer disabled:opacity-50"
            @click="store.loadMoreYouTubeResults('album')"
          >
            {{ store.isLoadingMoreYt ? "Loading…" : "+ Load More Albums" }}
          </button>
        </div>

        <ul role="list" class="grid grid-cols-2 lg:grid-cols-4 gap-4">
          <li
            v-for="album in albumItems"
            :key="`album-${album.videoId}`"
            class="group relative flex flex-col rounded-2xl bg-zinc-900/70 hover:bg-zinc-800/80 border border-zinc-800/80 hover:border-sky-500/40 p-3 transition-all"
          >
            <div
              class="relative aspect-square w-full rounded-xl overflow-hidden bg-zinc-950 mb-3 cursor-pointer"
              @click="handleOpenCollection(album)"
            >
              <img
                v-if="album.thumbnailUrl"
                :src="album.thumbnailUrl"
                :alt="`Album art for ${album.title}`"
                class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
              />
              <span
                class="absolute top-2 left-2 px-2 py-0.5 rounded-md bg-zinc-950/85 border border-zinc-700/70 text-[10px] font-semibold uppercase tracking-wide text-sky-300"
              >
                Album
              </span>
              <span
                class="absolute bottom-2 left-2 px-1.5 py-0.5 rounded bg-zinc-950/85 text-[10px] font-mono text-zinc-200"
              >
                {{ album.duration }}
              </span>

              <button
                type="button"
                :disabled="!store.selectedIp || store.streamingVideoId === album.videoId"
                class="absolute bottom-2 right-2 w-10 h-10 rounded-full bg-amber-500 text-zinc-950 shadow-lg flex items-center justify-center hover:bg-amber-400 hover:scale-105 transition-all cursor-pointer disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-white"
                @click.stop="store.streamYouTubeTrack(album, false)"
              >
                <span class="visually-hidden">Play album {{ album.title }}</span>
                <svg
                  v-if="store.streamingVideoId === album.videoId"
                  aria-hidden="true"
                  class="w-4 h-4 animate-spin"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.5"
                >
                  <path d="M21 12a9 9 0 1 1-6.219-8.56" />
                </svg>
                <svg
                  v-else
                  aria-hidden="true"
                  class="w-5 h-5 translate-x-0.5"
                  viewBox="0 0 24 24"
                  fill="currentColor"
                >
                  <path d="M8 5v14l11-7z" />
                </svg>
              </button>
            </div>

            <button
              type="button"
              class="text-left text-xs font-semibold text-zinc-100 hover:text-sky-300 line-clamp-1 cursor-pointer"
              :title="album.title"
              @click="handleOpenCollection(album)"
            >
              {{ album.title }}
            </button>
            <div class="flex items-center justify-between gap-1.5 mt-1">
              <p class="text-[11px] text-zinc-400 truncate">
                {{ album.artist }}
              </p>
              <div class="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  class="text-[10px] font-medium text-sky-300 hover:text-sky-200 px-1.5 py-0.5 rounded bg-sky-500/10 border border-sky-500/30 cursor-pointer"
                  @click="handleOpenCollection(album)"
                >
                  Tracks
                </button>
                <button
                  type="button"
                  class="text-[10px] font-medium text-zinc-400 hover:text-amber-300 px-1.5 py-0.5 rounded bg-zinc-950/60 border border-zinc-800 cursor-pointer"
                  @click="store.addToQueue(album)"
                >
                  + Queue
                </button>
              </div>
            </div>
          </li>
        </ul>
      </div>

      <!-- 3. PLAYLISTS GROUP -->
      <div
        v-if="
          (selectedGroupFilter === 'all' || selectedGroupFilter === 'playlist') &&
          playlistItems.length > 0
        "
        class="space-y-3"
      >
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <span
              class="px-2 py-0.5 rounded-md text-[10px] font-bold uppercase tracking-wider bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
            >
              Playlists
            </span>
            <h2 class="text-base font-bold tracking-tight text-zinc-100">
              Playlists & Mixes ({{ playlistItems.length }})
            </h2>
          </div>

          <button
            type="button"
            :disabled="store.isLoadingMoreYt"
            class="px-3 py-1 rounded-lg text-xs font-medium text-emerald-300 bg-emerald-500/10 hover:bg-emerald-500/20 border border-emerald-500/30 transition-colors cursor-pointer disabled:opacity-50"
            @click="store.loadMoreYouTubeResults('playlist')"
          >
            {{ store.isLoadingMoreYt ? "Loading…" : "+ Load More Playlists" }}
          </button>
        </div>

        <ul role="list" class="grid grid-cols-2 lg:grid-cols-4 gap-4">
          <li
            v-for="pl in playlistItems"
            :key="`playlist-${pl.videoId}`"
            class="group relative flex flex-col rounded-2xl bg-zinc-900/70 hover:bg-zinc-800/80 border border-zinc-800/80 hover:border-emerald-500/40 p-3 transition-all"
          >
            <div
              class="relative aspect-square w-full rounded-xl overflow-hidden bg-zinc-950 mb-3 cursor-pointer"
              @click="handleOpenCollection(pl)"
            >
              <img
                v-if="pl.thumbnailUrl"
                :src="pl.thumbnailUrl"
                :alt="`Artwork for playlist ${pl.title}`"
                class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
              />
              <span
                class="absolute top-2 left-2 px-2 py-0.5 rounded-md bg-zinc-950/85 border border-zinc-700/70 text-[10px] font-semibold uppercase tracking-wide text-emerald-300"
              >
                Playlist
              </span>
              <span
                class="absolute bottom-2 left-2 px-1.5 py-0.5 rounded bg-zinc-950/85 text-[10px] font-mono text-zinc-200"
              >
                {{ pl.duration }}
              </span>

              <button
                type="button"
                :disabled="!store.selectedIp || store.streamingVideoId === pl.videoId"
                class="absolute bottom-2 right-2 w-10 h-10 rounded-full bg-amber-500 text-zinc-950 shadow-lg flex items-center justify-center hover:bg-amber-400 hover:scale-105 transition-all cursor-pointer disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-white"
                @click.stop="store.streamYouTubeTrack(pl, false)"
              >
                <span class="visually-hidden">Play playlist {{ pl.title }}</span>
                <svg
                  v-if="store.streamingVideoId === pl.videoId"
                  aria-hidden="true"
                  class="w-4 h-4 animate-spin"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.5"
                >
                  <path d="M21 12a9 9 0 1 1-6.219-8.56" />
                </svg>
                <svg
                  v-else
                  aria-hidden="true"
                  class="w-5 h-5 translate-x-0.5"
                  viewBox="0 0 24 24"
                  fill="currentColor"
                >
                  <path d="M8 5v14l11-7z" />
                </svg>
              </button>
            </div>

            <button
              type="button"
              class="text-left text-xs font-semibold text-zinc-100 hover:text-emerald-300 line-clamp-1 cursor-pointer"
              :title="pl.title"
              @click="handleOpenCollection(pl)"
            >
              {{ pl.title }}
            </button>
            <div class="flex items-center justify-between gap-1.5 mt-1">
              <p class="text-[11px] text-zinc-400 truncate">
                {{ pl.artist }}
              </p>
              <div class="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  class="text-[10px] font-medium text-emerald-300 hover:text-emerald-200 px-1.5 py-0.5 rounded bg-emerald-500/10 border border-emerald-500/30 cursor-pointer"
                  @click="handleOpenCollection(pl)"
                >
                  Tracks
                </button>
                <button
                  type="button"
                  class="text-[10px] font-medium text-zinc-400 hover:text-amber-300 px-1.5 py-0.5 rounded bg-zinc-950/60 border border-zinc-800 cursor-pointer"
                  @click="store.addToQueue(pl)"
                >
                  + Queue
                </button>
              </div>
            </div>
          </li>
        </ul>
      </div>

      <!-- Bottom Pagination / Load More Footer -->
      <div class="pt-4 pb-6 flex flex-col items-center justify-center gap-2">
        <button
          type="button"
          :disabled="store.isLoadingMoreYt"
          class="inline-flex items-center gap-2 px-6 py-2.5 min-h-10 rounded-full text-xs font-semibold text-zinc-100 bg-zinc-900 hover:bg-zinc-800 border border-zinc-700/80 shadow-md transition-all cursor-pointer disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-amber-500"
          @click="store.loadMoreYouTubeResults(selectedGroupFilter)"
        >
          <svg
            v-if="store.isLoadingMoreYt"
            aria-hidden="true"
            class="w-4 h-4 animate-spin text-amber-400"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
          >
            <path d="M21 12a9 9 0 1 1-6.219-8.56" />
          </svg>
          <span>
            {{
              store.isLoadingMoreYt
                ? "Loading More Results…"
                : "Load More Results"
            }}
          </span>
        </button>
        <p class="text-[11px] text-zinc-500">
          Showing {{ store.ytResults.length }} results · Scroll down or click to load more
        </p>
      </div>
    </template>

    <!-- Empty State -->
    <div
      v-else
      class="flex-1 flex flex-col items-center justify-center text-center py-16 text-zinc-500"
    >
      <p class="text-sm font-medium text-zinc-300 mb-1">
        Search YouTube Music or Pick a Mood Above
      </p>
      <p class="text-xs text-zinc-500 max-w-md">
        Use the search bar in the top header or click any genre chip to browse Singles, Albums, and Playlists on YouTube Music.
      </p>
    </div>
  </section>
</template>
