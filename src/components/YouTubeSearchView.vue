<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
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

type GroupFilter = "all" | "single" | "album" | "playlist";
const selectedGroupFilter = ref<GroupFilter>("all");
const showAllRecommended = ref<boolean>(false);

const displayedRecommended = computed<YtTrackResult[]>(() =>
  showAllRecommended.value
    ? store.recommendedPlaylists
    : store.recommendedPlaylists.slice(0, 4)
);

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

    <!-- RECOMMENDED PLAYLISTS & CURATED MIXES -->
    <section
      v-if="
        !store.ytQuery.trim() &&
        (selectedGroupFilter === 'all' || selectedGroupFilter === 'playlist') &&
        store.recommendedPlaylists.length > 0
      "
      aria-label="Recommended Playlists and Mixes"
      class="space-y-3"
    >
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <span
            class="px-2 py-0.5 rounded-md text-[10px] font-bold uppercase tracking-wider bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
          >
            For You
          </span>
          <h2 class="text-base font-bold tracking-tight text-zinc-100">
            Recommended Playlists &amp; Mixes
          </h2>
        </div>

        <button
          v-if="store.recommendedPlaylists.length > 4"
          type="button"
          class="px-3 py-1 min-h-7 rounded-lg text-xs font-medium text-emerald-300 bg-emerald-500/10 hover:bg-emerald-500/20 border border-emerald-500/30 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-emerald-400"
          @click="showAllRecommended = !showAllRecommended"
        >
          {{
            showAllRecommended
              ? "Show Fewer"
              : `Show All (${store.recommendedPlaylists.length})`
          }}
        </button>
      </div>

      <ul role="list" class="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <li
          v-for="mix in displayedRecommended"
          :key="`rec-mix-${mix.videoId}`"
          class="group relative flex flex-col rounded-2xl bg-zinc-900/70 hover:bg-zinc-800/80 border border-zinc-800/80 hover:border-emerald-500/40 p-3 transition-all"
        >
          <div class="relative aspect-square w-full rounded-xl overflow-hidden bg-zinc-950 mb-3">
            <button
              type="button"
              class="block w-full h-full cursor-pointer focus-visible:outline-2 focus-visible:outline-emerald-400"
              :aria-label="`Inspect tracks for ${mix.title}`"
              @click="handleOpenCollection(mix)"
            >
              <img
                v-if="mix.thumbnailUrl"
                :src="mix.thumbnailUrl"
                :alt="`Artwork for ${mix.title}`"
                class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
                loading="lazy"
              />
            </button>

            <span
              class="pointer-events-none absolute top-2 left-2 px-2 py-0.5 rounded-md bg-zinc-950/85 border border-zinc-700/70 text-[10px] font-semibold uppercase tracking-wide text-emerald-300"
            >
              Mix
            </span>

            <button
              type="button"
              :disabled="!store.selectedIp || store.streamingVideoId === mix.videoId"
              class="absolute bottom-2 right-2 w-10 h-10 rounded-full bg-amber-500 text-zinc-950 shadow-lg flex items-center justify-center hover:bg-amber-400 hover:scale-105 transition-all cursor-pointer disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-white"
              :aria-label="`Play ${mix.title} on Sonos`"
              @click="store.streamYouTubeTrack(mix, false)"
            >
              <svg
                v-if="store.streamingVideoId === mix.videoId"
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
            class="text-left text-xs font-semibold text-zinc-100 hover:text-emerald-300 line-clamp-1 cursor-pointer focus-visible:outline-2 focus-visible:outline-emerald-400 rounded"
            :title="mix.title"
            @click="handleOpenCollection(mix)"
          >
            {{ mix.title }}
          </button>
          <div class="flex items-center justify-between gap-1.5 mt-1">
            <p class="text-[11px] text-zinc-400 truncate">
              {{ mix.artist }}
            </p>
            <button
              type="button"
              class="text-[10px] font-medium text-emerald-300 hover:text-emerald-200 px-1.5 py-0.5 min-h-6 rounded bg-emerald-500/10 border border-emerald-500/30 cursor-pointer shrink-0 focus-visible:outline-2 focus-visible:outline-emerald-400"
              @click="handleOpenCollection(mix)"
            >
              Tracks
            </button>
          </div>
        </li>
      </ul>
    </section>

    <!-- Loading Skeleton State -->
    <div
      v-if="store.isSearchingYt && store.ytResults.length === 0"
      class="flex-1 flex flex-col items-center justify-center py-12 text-center"
    >
      <div
        class="w-10 h-10 rounded-full border-2 border-amber-500 border-t-transparent animate-spin mb-3"
        aria-hidden="true"
      />
      <p class="text-sm font-medium text-zinc-200">
        Searching YouTube Music Singles, Albums &amp; Playlists…
      </p>
    </div>

    <template v-else-if="store.ytResults.length > 0">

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
          class="divide-y divide-zinc-800/40"
        >
          <li
            v-for="(track, index) in singleTracks"
            :key="`single-${track.videoId}`"
            class="flex items-center gap-3 px-3 py-2 rounded-xl hover:bg-zinc-900/80 transition-colors group"
            :class="{
              'bg-amber-500/10': store.currentYtTrack?.videoId === track.videoId,
              'opacity-45': store.getTrackRating(track.videoId) === 'DISLIKE',
            }"
          >
            <button
              type="button"
              :disabled="!store.selectedIp || store.streamingVideoId === track.videoId"
              class="flex-1 flex items-center gap-3.5 min-w-0 text-left cursor-pointer disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 rounded-lg"
              :aria-label="`Play ${track.title} by ${track.artist}`"
              @click="store.streamYouTubeTrack(track, true)"
            >
              <span
                class="w-6 text-center text-xs font-mono shrink-0"
                :class="
                  store.currentYtTrack?.videoId === track.videoId
                    ? 'text-amber-400 font-bold'
                    : 'text-zinc-500 group-hover:text-zinc-300'
                "
              >
                <svg
                  v-if="store.streamingVideoId === track.videoId"
                  aria-hidden="true"
                  class="w-3.5 h-3.5 animate-spin mx-auto text-amber-400"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.5"
                >
                  <path d="M21 12a9 9 0 1 1-6.219-8.56" />
                </svg>
                <template v-else>
                  {{
                    store.currentYtTrack?.videoId === track.videoId
                      ? "▶"
                      : index + 1
                  }}
                </template>
              </span>

              <div
                class="relative w-11 h-11 rounded-lg bg-zinc-900 overflow-hidden shrink-0"
              >
                <img
                  v-if="track.thumbnailUrl"
                  :src="track.thumbnailUrl"
                  :alt="`Thumbnail for ${track.title}`"
                  class="w-full h-full object-cover"
                  loading="lazy"
                />
              </div>

              <div class="flex-1 min-w-0">
                <p
                  class="text-sm font-medium truncate"
                  :class="[
                    store.currentYtTrack?.videoId === track.videoId
                      ? 'text-amber-300'
                      : 'text-zinc-100',
                    store.getTrackRating(track.videoId) === 'DISLIKE'
                      ? 'line-through text-zinc-400'
                      : '',
                  ]"
                >
                  {{ track.title }}
                </p>
                <p class="text-xs text-zinc-400 truncate mt-0.5">
                  {{ track.artist }}
                </p>
              </div>
            </button>

            <div
              class="flex items-center gap-1 shrink-0 transition-opacity"
              :class="
                store.getTrackRating(track.videoId) !== 'NONE'
                  ? 'opacity-100'
                  : 'opacity-0 group-hover:opacity-100 group-focus-within:opacity-100'
              "
            >
              <button
                type="button"
                :aria-pressed="store.getTrackRating(track.videoId) === 'LIKE'"
                :aria-label="`Like ${track.title}`"
                title="Like"
                class="p-1.5 min-w-7 min-h-7 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
                :class="
                  store.getTrackRating(track.videoId) === 'LIKE'
                    ? 'bg-amber-500/20 text-amber-300'
                    : 'text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800'
                "
                @click="store.toggleLikeTrack(track)"
              >
                <svg
                  aria-hidden="true"
                  class="w-3.5 h-3.5"
                  viewBox="0 0 24 24"
                  :fill="
                    store.getTrackRating(track.videoId) === 'LIKE'
                      ? 'currentColor'
                      : 'none'
                  "
                  stroke="currentColor"
                  stroke-width="2"
                >
                  <path
                    d="M7 10v12M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z"
                  />
                </svg>
              </button>

              <button
                type="button"
                :aria-pressed="store.getTrackRating(track.videoId) === 'DISLIKE'"
                :aria-label="`Dislike ${track.title}`"
                title="Dislike & exclude from Autoplay"
                class="p-1.5 min-w-7 min-h-7 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-rose-500"
                :class="
                  store.getTrackRating(track.videoId) === 'DISLIKE'
                    ? 'bg-rose-500/20 text-rose-300'
                    : 'text-zinc-400 hover:text-rose-300 hover:bg-rose-500/15'
                "
                @click="store.toggleDislikeTrack(track)"
              >
                <svg
                  aria-hidden="true"
                  class="w-3.5 h-3.5"
                  viewBox="0 0 24 24"
                  :fill="
                    store.getTrackRating(track.videoId) === 'DISLIKE'
                      ? 'currentColor'
                      : 'none'
                  "
                  stroke="currentColor"
                  stroke-width="2"
                >
                  <path
                    d="M17 14V2M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88Z"
                  />
                </svg>
              </button>

              <button
                type="button"
                :aria-label="`Add ${track.title} to queue`"
                title="Add to Up Next"
                class="p-1.5 min-w-7 min-h-7 rounded-lg text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
                @click="store.addToQueue(track)"
              >
                <svg
                  aria-hidden="true"
                  class="w-3.5 h-3.5"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                >
                  <path d="M12 5v14M5 12h14" />
                </svg>
              </button>
            </div>

            <span class="text-xs font-mono text-zinc-500 w-10 text-right shrink-0">
              {{ track.duration }}
            </span>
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
      v-else-if="store.recommendedPlaylists.length === 0"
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
