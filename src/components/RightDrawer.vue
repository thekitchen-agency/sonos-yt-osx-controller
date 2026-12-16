<script setup lang="ts">
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();
</script>

<template>
  <aside
    v-if="store.rightDrawerMode !== 'closed'"
    aria-label="Queue and Lyrics panel"
    class="w-80 border-l border-zinc-800/60 bg-zinc-950/95 flex flex-col min-h-0 shrink-0"
  >
    <!-- Drawer Header Tabs -->
    <div
      class="flex items-center justify-between gap-2 px-4 py-3 border-b border-zinc-800/60 shrink-0"
    >
      <div
        role="group"
        aria-label="Side panel view"
        class="inline-flex items-center p-0.5 rounded-lg bg-zinc-900 border border-zinc-800/80"
      >
        <button
          type="button"
          :aria-pressed="store.rightDrawerMode === 'queue'"
          class="px-3 py-1 min-h-7 rounded-md text-xs font-semibold transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
          :class="
            store.rightDrawerMode === 'queue'
              ? 'bg-zinc-800 text-zinc-100 shadow-sm'
              : 'text-zinc-400 hover:text-zinc-200'
          "
          @click="store.rightDrawerMode = 'queue'"
        >
          Up Next ({{ store.ytQueue.length }})
        </button>
        <button
          type="button"
          :aria-pressed="store.rightDrawerMode === 'lyrics'"
          class="px-3 py-1 min-h-7 rounded-md text-xs font-semibold transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
          :class="
            store.rightDrawerMode === 'lyrics'
              ? 'bg-zinc-800 text-zinc-100 shadow-sm'
              : 'text-zinc-400 hover:text-zinc-200'
          "
          @click="
            () => {
              store.rightDrawerMode = 'lyrics';
              void store.fetchLyricsForCurrentTrack();
            }
          "
        >
          Lyrics
        </button>
      </div>

      <button
        type="button"
        aria-label="Close side panel"
        class="p-1.5 min-w-7 min-h-7 rounded-lg text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800/80 transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
        @click="store.rightDrawerMode = 'closed'"
      >
        <svg
          aria-hidden="true"
          class="w-4 h-4"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
        >
          <path d="M18 6 6 18M6 6l12 12" />
        </svg>
      </button>
    </div>

    <!-- QUEUE PANEL -->
    <div
      v-if="store.rightDrawerMode === 'queue'"
      class="flex-1 flex flex-col min-h-0 p-4 gap-3"
    >
      <!-- Autoplay Radio Switch -->
      <div
        class="flex items-center justify-between gap-2 px-3 py-2.5 rounded-xl bg-zinc-900/70 border border-zinc-800/70 shrink-0"
      >
        <div class="min-w-0">
          <p class="text-xs font-semibold text-zinc-100">Autoplay Radio</p>
          <p class="text-[11px] text-zinc-400 truncate">
            {{
              store.isFetchingAutoplay
                ? "Finding similar tracks…"
                : "Auto-queues similar songs"
            }}
          </p>
        </div>

        <button
          type="button"
          role="switch"
          :aria-checked="store.autoplayEnabled"
          aria-label="Toggle Autoplay Radio"
          class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer rounded-full border-2 border-transparent transition-colors focus-visible:outline-2 focus-visible:outline-amber-500"
          :class="store.autoplayEnabled ? 'bg-amber-500' : 'bg-zinc-700'"
          @click="store.toggleAutoplay()"
        >
          <span
            aria-hidden="true"
            class="pointer-events-none inline-block h-4 w-4 transform rounded-full bg-zinc-950 shadow transition duration-200"
            :class="store.autoplayEnabled ? 'translate-x-4' : 'translate-x-0'"
          />
        </button>
      </div>

      <!-- Queue Toolbar -->
      <div class="flex items-center justify-between px-1 shrink-0">
        <span class="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
          Queued Songs
        </span>
        <div class="flex items-center gap-2">
          <button
            v-if="store.currentYtTrack && store.autoplayEnabled"
            type="button"
            class="text-[11px] font-medium text-amber-400 hover:text-amber-300 cursor-pointer"
            @click="store.ensureAutoplayRecommendations(store.currentYtTrack.videoId)"
          >
            + Radio
          </button>
          <button
            v-if="store.ytQueue.length > 0"
            type="button"
            class="text-[11px] font-medium text-zinc-400 hover:text-rose-300 cursor-pointer"
            @click="store.clearQueue()"
          >
            Clear
          </button>
        </div>
      </div>

      <!-- Queue List -->
      <ul
        v-if="store.ytQueue.length > 0"
        role="list"
        class="flex-1 overflow-y-auto space-y-1 min-h-0 pr-0.5"
      >
        <li
          v-for="(item, idx) in store.ytQueue"
          :key="`drawer-q-${item.videoId}-${idx}`"
          class="group flex items-center gap-2.5 p-2 rounded-xl hover:bg-zinc-900/90 transition-colors"
        >
          <button
            type="button"
            class="flex-1 flex items-center gap-2.5 min-w-0 text-left cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500 rounded-lg"
            @click="
              () => {
                store.removeFromQueue(idx);
                void store.streamYouTubeTrack(item, false);
              }
            "
          >
            <img
              v-if="item.thumbnailUrl"
              :src="item.thumbnailUrl"
              :alt="`${item.title} artwork`"
              class="w-9 h-9 rounded-lg object-cover shrink-0 bg-zinc-900"
              loading="lazy"
            />
            <div class="min-w-0 flex-1">
              <p class="text-xs font-medium text-zinc-100 truncate">
                {{ item.title }}
              </p>
              <p class="text-[11px] text-zinc-400 truncate">
                {{ item.artist }}
              </p>
            </div>
          </button>

          <button
            type="button"
            :aria-label="`Remove ${item.title} from queue`"
            class="p-1 min-w-7 min-h-7 rounded-lg text-zinc-500 hover:text-rose-300 hover:bg-zinc-800 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 transition-all cursor-pointer"
            @click="store.removeFromQueue(idx)"
          >
            ✕
          </button>
        </li>
      </ul>

      <div
        v-else
        class="flex-1 flex flex-col items-center justify-center text-center px-4 text-zinc-500"
      >
        <p class="text-xs font-medium text-zinc-400">Your queue is empty</p>
        <p class="text-[11px] text-zinc-500 mt-1">
          Play any song or mix and Autoplay will line up matching tracks next.
        </p>
      </div>
    </div>

    <!-- LYRICS PANEL -->
    <div
      v-else
      class="flex-1 flex flex-col min-h-0 p-5 overflow-y-auto"
    >
      <div v-if="store.currentYtTrack" class="pb-4 mb-4 border-b border-zinc-800/60">
        <p class="text-sm font-semibold text-zinc-100 truncate">
          {{ store.currentYtTrack.title }}
        </p>
        <p class="text-xs text-zinc-400 truncate mt-0.5">
          {{ store.currentYtTrack.artist }}
        </p>
      </div>

      <div
        v-if="store.isLoadingLyrics"
        class="flex-1 flex flex-col items-center justify-center gap-2.5 text-xs text-zinc-400"
      >
        <span
          class="w-5 h-5 rounded-full border-2 border-amber-500 border-t-transparent animate-spin"
          aria-hidden="true"
        />
        <span>Fetching lyrics from YouTube Music…</span>
      </div>

      <div
        v-else-if="store.currentLyrics"
        class="space-y-6 pb-8"
      >
        <p class="whitespace-pre-line text-sm leading-7 text-zinc-200 font-normal">
          {{ store.currentLyrics.lyrics }}
        </p>
        <p
          v-if="store.currentLyrics.source"
          class="text-[11px] text-zinc-500 pt-3 border-t border-zinc-800/60"
        >
          {{ store.currentLyrics.source }}
        </p>
      </div>

      <div
        v-else
        class="flex-1 flex flex-col items-center justify-center text-center px-3 text-zinc-500"
      >
        <p class="text-xs font-medium text-zinc-300">
          {{ store.lyricsError || "No lyrics available" }}
        </p>
        <button
          v-if="store.currentYtTrack"
          type="button"
          class="mt-3 px-3 py-1.5 rounded-lg text-xs font-medium text-zinc-300 bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 cursor-pointer"
          @click="store.fetchLyricsForCurrentTrack(true)"
        >
          Retry
        </button>
      </div>
    </div>
  </aside>
</template>
