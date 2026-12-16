<script setup lang="ts">
import { useSonosStore } from "../stores/sonos";
import type { YtTrackResult } from "../types/sonos";

const store = useSonosStore();

function playCollectionTrack(track: YtTrackResult, idx: number) {
  store.ytQueue = store.collectionTracks
    .slice(idx + 1)
    .filter((t) => !store.isDisliked(t.videoId));
  void store.streamYouTubeTrack(track, false);
}
</script>

<template>
  <section
    v-if="store.selectedCollection"
    aria-label="Album or playlist details"
    class="flex-1 flex flex-col min-h-0 overflow-y-auto"
  >
    <!-- Hero Header with Ambient Artwork Wash -->
    <div class="relative overflow-hidden border-b border-zinc-800/60 shrink-0">
      <div
        v-if="store.selectedCollection.thumbnailUrl"
        aria-hidden="true"
        class="pointer-events-none absolute inset-0 bg-cover bg-center scale-125 blur-3xl opacity-20"
        :style="{
          backgroundImage: `url(${store.selectedCollection.thumbnailUrl})`,
        }"
      />
      <div
        aria-hidden="true"
        class="pointer-events-none absolute inset-0 bg-gradient-to-b from-zinc-950/30 via-zinc-950/75 to-zinc-950"
      />

      <div class="relative px-7 pt-5 pb-7 space-y-5">
        <button
          type="button"
          class="inline-flex items-center gap-1.5 px-3 py-1.5 min-h-8 rounded-full text-xs font-medium text-zinc-300 hover:text-zinc-100 bg-zinc-900/75 hover:bg-zinc-800/90 border border-zinc-800/80 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
          @click="store.closeCollection()"
        >
          <svg
            aria-hidden="true"
            class="w-3.5 h-3.5"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
          >
            <path d="m15 18-6-6 6-6" />
          </svg>
          <span>Back</span>
        </button>

        <div class="flex flex-col sm:flex-row sm:items-end gap-6">
          <div
            class="w-40 h-40 rounded-2xl overflow-hidden bg-zinc-900 border border-zinc-700/70 shadow-2xl shrink-0"
          >
            <img
              v-if="store.selectedCollection.thumbnailUrl"
              :src="store.selectedCollection.thumbnailUrl"
              :alt="`${store.selectedCollection.title} cover artwork`"
              class="w-full h-full object-cover"
            />
          </div>

          <div class="min-w-0 flex-1 space-y-2">
            <span
              class="inline-block text-[11px] font-semibold uppercase tracking-widest text-amber-400"
            >
              {{
                store.selectedCollection.category === "playlist"
                  ? "Playlist"
                  : "Album"
              }}
            </span>

            <h1
              class="text-2xl sm:text-3xl font-bold text-zinc-50 tracking-tight leading-tight line-clamp-2"
            >
              {{ store.selectedCollection.title }}
            </h1>

            <p class="text-sm text-zinc-300 truncate">
              {{ store.selectedCollection.artist }}
              <span class="text-zinc-500 mx-1.5">·</span>
              <span class="text-zinc-400">{{
                store.selectedCollection.duration
              }}</span>
              <template v-if="store.collectionTracks.length > 0">
                <span class="text-zinc-500 mx-1.5">·</span>
                <span class="text-zinc-400">
                  {{ store.collectionTracks.length }} songs
                </span>
              </template>
            </p>

            <div class="flex items-center gap-2.5 pt-2">
              <button
                type="button"
                :disabled="!store.selectedIp || store.isLoadingCollection"
                class="inline-flex items-center gap-2 px-5 py-2.5 min-h-10 rounded-full text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 active:scale-[0.98] shadow-lg shadow-amber-500/20 transition-all cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-400"
                @click="store.streamYouTubeTrack(store.selectedCollection, false)"
              >
                <svg
                  aria-hidden="true"
                  class="w-4 h-4"
                  viewBox="0 0 24 24"
                  fill="currentColor"
                >
                  <path d="M8 5v14l11-7z" />
                </svg>
                <span>Play All</span>
              </button>

              <button
                type="button"
                :disabled="store.isLoadingCollection"
                class="inline-flex items-center gap-1.5 px-4 py-2.5 min-h-10 rounded-full text-xs font-medium text-zinc-200 bg-zinc-900/80 hover:bg-zinc-800 border border-zinc-700/80 transition-colors cursor-pointer disabled:opacity-45 focus-visible:outline-2 focus-visible:outline-amber-500"
                @click="store.addToQueue(store.selectedCollection)"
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
                <span>Add to Queue</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Tracklist Body -->
    <div class="px-7 py-5 flex-1">
      <div
        v-if="store.isLoadingCollection"
        class="py-16 flex flex-col items-center justify-center gap-3 text-xs text-zinc-400"
      >
        <span
          class="w-6 h-6 rounded-full border-2 border-amber-500 border-t-transparent animate-spin"
          aria-hidden="true"
        />
        <span>Loading tracks from YouTube Music…</span>
      </div>

      <ul
        v-else-if="store.collectionTracks.length > 0"
        role="list"
        aria-label="Tracks"
        class="divide-y divide-zinc-800/40"
      >
        <li
          v-for="(track, idx) in store.collectionTracks"
          :key="`detail-track-${track.videoId}-${idx}`"
          class="group flex items-center gap-3 px-3 py-2.5 rounded-xl hover:bg-zinc-900/75 transition-colors"
          :class="{
            'bg-amber-500/10': store.currentYtTrack?.videoId === track.videoId,
            'opacity-45': store.getTrackRating(track.videoId) === 'DISLIKE',
          }"
        >
          <button
            type="button"
            :disabled="!store.selectedIp"
            class="flex-1 flex items-center gap-3.5 min-w-0 text-left cursor-pointer disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 rounded-lg"
            :aria-label="`Play ${track.title} by ${track.artist}`"
            @click="playCollectionTrack(track, idx)"
          >
            <span
              class="w-6 text-center text-xs font-mono shrink-0"
              :class="
                store.currentYtTrack?.videoId === track.videoId
                  ? 'text-amber-400 font-bold'
                  : 'text-zinc-500 group-hover:text-zinc-300'
              "
            >
              {{
                store.currentYtTrack?.videoId === track.videoId
                  ? "▶"
                  : idx + 1
              }}
            </span>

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

          <!-- Hover / Active Action Controls -->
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
                  ? 'text-amber-400 bg-amber-500/15'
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
              title="Dislike"
              class="p-1.5 min-w-7 min-h-7 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-rose-500"
              :class="
                store.getTrackRating(track.videoId) === 'DISLIKE'
                  ? 'text-rose-400 bg-rose-500/15'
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
  </section>
</template>
