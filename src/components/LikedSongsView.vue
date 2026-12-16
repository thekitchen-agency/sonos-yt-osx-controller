<script setup lang="ts">
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();
</script>

<template>
  <section class="p-6 space-y-6" aria-label="Liked Songs">
    <!-- Header Banner -->
    <div
      class="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-5 border-b border-zinc-800/80"
    >
      <div class="flex items-center gap-4">
        <div
          class="w-14 h-14 rounded-xl bg-gradient-to-br from-rose-500/25 via-amber-500/20 to-zinc-900 border border-amber-500/30 flex items-center justify-center shrink-0 shadow-lg"
          aria-hidden="true"
        >
          <svg
            class="w-7 h-7 text-amber-400"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path
              d="M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z"
            />
          </svg>
        </div>
        <div>
          <div class="flex items-center gap-2.5">
            <h2 class="text-xl font-bold text-zinc-100 tracking-tight">
              Liked Songs
            </h2>
            <span
              class="px-2 py-0.5 rounded-full text-[11px] font-mono bg-zinc-800 text-zinc-300 border border-zinc-700"
            >
              {{ store.likedTracks.length }}
              {{ store.likedTracks.length === 1 ? "track" : "tracks" }}
            </span>
          </div>
          <p class="text-xs text-zinc-400 mt-1">
            Tracks you like (`👍`) plus songs synced from your YouTube Music
            Liked Music playlist (<code class="text-zinc-300">LM</code>).
          </p>
        </div>
      </div>

      <div class="flex items-center gap-2.5 flex-wrap">
        <button
          type="button"
          :disabled="store.isSyncingLikes"
          class="inline-flex items-center gap-2 px-3.5 py-2 min-h-9 rounded-full text-xs font-medium bg-zinc-900 text-zinc-200 border border-zinc-700 hover:bg-zinc-800 hover:border-zinc-600 transition-all cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500"
          @click="store.syncYouTubeLikedMusic()"
        >
          <svg
            aria-hidden="true"
            class="w-3.5 h-3.5 text-amber-400"
            :class="store.isSyncingLikes ? 'animate-spin' : ''"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
          >
            <path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
            <path d="M3 3v5h5" />
            <path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" />
            <path d="M16 16h5v5" />
          </svg>
          <span>
            {{ store.isSyncingLikes ? "Syncing YT Likes…" : "Sync YT Likes" }}
          </span>
        </button>

        <button
          type="button"
          :disabled="store.likedTracks.length === 0 || !store.selectedIp"
          class="inline-flex items-center gap-2 px-4 py-2 min-h-9 rounded-full text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 transition-all cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-400"
          @click="store.playLikedSongs(0)"
        >
          <svg
            aria-hidden="true"
            class="w-3.5 h-3.5"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path d="M8 5v14l11-7z" />
          </svg>
          <span>Play All on Sonos</span>
        </button>
      </div>
    </div>

    <!-- Empty State -->
    <div
      v-if="store.likedTracks.length === 0"
      class="flex flex-col items-center justify-center py-16 text-center rounded-xl border border-dashed border-zinc-800 bg-zinc-900/25 px-6"
    >
      <svg
        aria-hidden="true"
        class="w-10 h-10 text-zinc-600 mb-3"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.6"
      >
        <path
          d="M14 9V5a3 3 0 0 0-3-3l-4 9v11h11.28a2 2 0 0 0 2-1.7l1.38-9a2 2 0 0 0-2-2.3H14zM7 22H4a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2h3"
        />
      </svg>
      <p class="text-sm font-semibold text-zinc-200">No liked tracks yet</p>
      <p class="text-xs text-zinc-400 mt-1.5 max-w-md leading-relaxed">
        Click thumbs up on any song while browsing or listening, or choose your
        signed-in browser in the header Cookie selector and click
        <strong class="text-zinc-200">Sync YT Likes</strong> to import your
        YouTube Music library.
      </p>
      <button
        type="button"
        class="mt-5 px-4 py-2 min-h-9 rounded-lg text-xs font-medium bg-zinc-800 hover:bg-zinc-700 text-zinc-100 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
        @click="store.setActiveTab('youtube')"
      >
        Browse Home &amp; Explore
      </button>
    </div>

    <!-- Track Rows -->
    <ul
      v-else
      role="list"
      aria-label="Saved liked songs"
      class="space-y-1.5"
    >
      <li
        v-for="(track, index) in store.likedTracks"
        :key="track.videoId"
        class="group flex items-center gap-3 p-2.5 rounded-xl border transition-all"
        :class="
          store.currentYtTrack?.videoId === track.videoId
            ? 'bg-amber-500/10 border-amber-500/40'
            : 'bg-zinc-900/40 border-zinc-800/70 hover:bg-zinc-900 hover:border-zinc-700'
        "
      >
        <button
          type="button"
          :disabled="!store.selectedIp"
          class="flex-1 flex items-center gap-3 min-w-0 text-left rounded-lg cursor-pointer disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500"
          :aria-label="`Play ${track.title} by ${track.artist} on Sonos`"
          @click="store.playLikedSongs(index)"
        >
          <span
            class="w-6 text-center text-xs font-mono shrink-0"
            :class="
              store.currentYtTrack?.videoId === track.videoId
                ? 'text-amber-400 font-bold'
                : 'text-zinc-500'
            "
          >
            {{ index + 1 }}
          </span>

          <div
            class="relative w-11 h-11 rounded-md overflow-hidden bg-zinc-800 shrink-0"
          >
            <img
              v-if="track.thumbnailUrl"
              :src="track.thumbnailUrl"
              :alt="`${track.title} artwork`"
              class="w-full h-full object-cover"
              loading="lazy"
            />
            <div
              v-else
              class="w-full h-full flex items-center justify-center text-zinc-600"
              aria-hidden="true"
            >
              ♪
            </div>
          </div>

          <div class="flex-1 min-w-0">
            <p
              class="text-sm font-medium truncate"
              :class="
                store.currentYtTrack?.videoId === track.videoId
                  ? 'text-amber-300'
                  : 'text-zinc-100'
              "
            >
              {{ track.title }}
            </p>
            <p class="text-xs text-zinc-400 truncate mt-0.5">
              {{ track.artist }}
            </p>
          </div>
        </button>

        <span
          class="hidden sm:inline-block text-xs font-mono text-zinc-400 shrink-0 px-2"
        >
          {{ track.duration }}
        </span>

        <div class="flex items-center gap-1 shrink-0">
          <button
            type="button"
            class="p-1.5 min-w-7 min-h-7 rounded-lg text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
            :aria-label="`Add ${track.title} to Up Next queue`"
            title="Add to Up Next"
            @click="store.addToQueue(track)"
          >
            <svg
              aria-hidden="true"
              class="w-4 h-4"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
            >
              <path d="M12 5v14M5 12h14" />
            </svg>
          </button>

          <button
            type="button"
            aria-pressed="true"
            :aria-label="`Remove like from ${track.title}`"
            title="Liked (click to remove)"
            class="p-1.5 min-w-7 min-h-7 rounded-lg bg-amber-500/20 text-amber-300 hover:bg-amber-500/30 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
            @click="store.toggleLikeTrack(track)"
          >
            <svg
              aria-hidden="true"
              class="w-4 h-4"
              viewBox="0 0 24 24"
              fill="currentColor"
            >
              <path
                d="M2 20h2c.55 0 1-.45 1-1v-9c0-.55-.45-1-1-1H2v11zm19.83-7.12c.11-.25.17-.52.17-.8V11c0-1.1-.9-2-2-2h-5.5l.92-4.65c.05-.22.02-.46-.08-.66-.23-.45-.52-.86-.88-1.22L14 2 7.59 8.41C7.21 8.79 7 9.3 7 9.83v7.84C7 18.95 8.05 20 9.34 20h8.11c.7 0 1.36-.37 1.72-.97l2.66-6.15z"
              />
            </svg>
          </button>

          <button
            type="button"
            aria-pressed="false"
            :aria-label="`Dislike ${track.title} and exclude from autoplay`"
            title="Dislike & exclude from Autoplay"
            class="p-1.5 min-w-7 min-h-7 rounded-lg text-zinc-400 hover:text-rose-300 hover:bg-rose-500/15 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-rose-500"
            @click="store.toggleDislikeTrack(track)"
          >
            <svg
              aria-hidden="true"
              class="w-4 h-4"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
            >
              <path
                d="M10 15v4a3 3 0 0 0 3 3l4-9V2H5.72a2 2 0 0 0-2 1.7l-1.38 9a2 2 0 0 0 2 2.3H10zM17 2h3a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-3"
              />
            </svg>
          </button>
        </div>
      </li>
    </ul>
  </section>
</template>
