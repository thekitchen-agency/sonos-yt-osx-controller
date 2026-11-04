<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();
const artError = ref(false);
const scrubDraftSec = ref<number>(0);

watch(
  () => store.playbackStatus?.albumArtUri,
  () => {
    artError.value = false;
  }
);

function parseTimeToSeconds(timeStr?: string): number {
  if (!timeStr || timeStr === "NOT_IMPLEMENTED") return 0;
  const parts = timeStr.split(":").map((n) => Number.parseInt(n, 10));
  if (parts.some((n) => Number.isNaN(n))) return 0;
  if (parts.length === 3) {
    return parts[0] * 3600 + parts[1] * 60 + parts[2];
  }
  if (parts.length === 2) {
    return parts[0] * 60 + parts[1];
  }
  return 0;
}

function formatSeconds(sec: number): string {
  const clamped = Math.max(0, Math.floor(sec));
  const hrs = Math.floor(clamped / 3600);
  const mins = Math.floor((clamped % 3600) / 60);
  const secs = clamped % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

const effectiveDurationSec = computed(() => {
  if (store.currentDurationSec > 0) return store.currentDurationSec;
  const fromStatus = parseTimeToSeconds(store.playbackStatus?.duration);
  if (fromStatus > 0) return fromStatus;
  const fromYt = parseTimeToSeconds(store.currentYtTrack?.duration);
  return fromYt > 0 ? fromYt : 0;
});

const effectivePositionSec = computed(() => {
  if (store.isScrubbing) return scrubDraftSec.value;
  if (store.currentPositionSec > 0) return store.currentPositionSec;
  return parseTimeToSeconds(store.playbackStatus?.relTime);
});

const progressPercent = computed(() => {
  const total = effectiveDurationSec.value;
  const current = effectivePositionSec.value;
  if (total <= 0) return 0;
  return Math.min(100, Math.max(0, (current / total) * 100));
});

function onScrubInput(event: Event) {
  const target = event.target as HTMLInputElement;
  const val = Number.parseInt(target.value, 10);
  if (!Number.isNaN(val)) {
    store.isScrubbing = true;
    scrubDraftSec.value = val;
  }
}

async function onScrubCommit(event: Event) {
  const target = event.target as HTMLInputElement;
  const val = Number.parseInt(target.value, 10);
  store.isScrubbing = false;
  if (!Number.isNaN(val)) {
    if (typeof store.seekToSeconds === "function") {
      await store.seekToSeconds(val);
    } else if (store.selectedIp) {
      store.currentPositionSec = val;
      await invoke("seek_track", {
        speakerIp: store.selectedIp,
        positionSecs: val,
        videoId: store.currentYtTrack?.videoId ?? null,
        title: store.currentYtTrack?.title ?? null,
        artist: store.currentYtTrack?.artist ?? null,
      });
    }
  }
}

const hasAlbumArt = computed(() => {
  return Boolean(store.playbackStatus?.albumArtUri && !artError.value);
});
</script>

<template>
  <section class="flex-1 flex flex-col items-center px-8 py-6 min-h-0 overflow-y-auto space-y-6">
    <div
      class="w-full max-w-2xl flex flex-col md:flex-row items-center gap-8 bg-zinc-900/60 border border-zinc-800/80 rounded-3xl p-8 shadow-2xl"
    >
      <!-- Large Album Art Showcase -->
      <div
        class="relative w-56 h-56 rounded-2xl overflow-hidden bg-zinc-950 border border-zinc-800/90 shadow-2xl flex items-center justify-center shrink-0"
      >
        <img
          v-if="hasAlbumArt && store.playbackStatus?.albumArtUri"
          :src="store.playbackStatus.albumArtUri"
          :alt="`Album art for ${store.playbackStatus.album || store.playbackStatus.title}`"
          class="w-full h-full object-cover transition-transform duration-500"
          :class="{ 'scale-[1.03]': store.playbackStatus?.isPlaying }"
          @error="artError = true"
        />
        <div
          v-else
          class="flex flex-col items-center justify-center text-zinc-600 gap-2"
          aria-hidden="true"
        >
          <svg
            class="w-16 h-16 text-zinc-700"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
          >
            <circle cx="12" cy="12" r="10" />
            <circle cx="12" cy="12" r="3" />
            <path d="M6 12a6 6 0 0 1 6-6" />
          </svg>
          <span class="text-xs uppercase tracking-widest text-zinc-600 font-semibold">
            Sonos Audio
          </span>
        </div>
      </div>

      <!-- Track Details & Progress -->
      <div class="flex-1 flex flex-col justify-center min-w-0 w-full text-center md:text-left">
        <div class="inline-flex items-center gap-2 self-center md:self-start mb-3">
          <span
            class="px-2.5 py-0.5 rounded-full text-[10px] font-semibold tracking-wide uppercase border"
            :class="
              store.playbackStatus?.isPlaying
                ? 'bg-amber-500/20 text-amber-300 border-amber-400/40'
                : 'bg-zinc-800 text-zinc-400 border-zinc-700'
            "
          >
            {{ store.playbackStatus?.isPlaying ? "Playing" : "Paused" }}
          </span>
          <span
            v-if="store.selectedDevice"
            class="text-xs text-zinc-400 font-medium"
          >
            on {{ store.selectedDevice.roomName }}
          </span>
        </div>

        <h2
          class="text-2xl font-bold text-zinc-100 line-clamp-2"
          :title="store.playbackStatus?.title"
        >
          {{ store.playbackStatus?.title || "Not Playing" }}
        </h2>
        <p
          class="text-base font-medium text-amber-400/90 truncate mt-1"
          :title="store.playbackStatus?.artist"
        >
          {{ store.playbackStatus?.artist || "Select a track from YouTube Music or Favorites" }}
        </p>
        <p
          v-if="store.playbackStatus?.album"
          class="text-xs text-zinc-400 truncate mt-1"
          :title="store.playbackStatus.album"
        >
          {{ store.playbackStatus.album }}
        </p>

        <!-- Interactive Track Scrub Bar -->
        <div class="w-full mt-6 space-y-1.5">
          <label for="stage-scrub-slider" class="visually-hidden">
            Seek track position
          </label>
          <input
            id="stage-scrub-slider"
            type="range"
            min="0"
            :max="Math.max(1, effectiveDurationSec)"
            step="1"
            :disabled="!store.selectedIp || effectiveDurationSec <= 0"
            :value="effectivePositionSec"
            :aria-valuetext="`${formatSeconds(effectivePositionSec)} of ${formatSeconds(effectiveDurationSec)}`"
            :style="{
              '--attr-min': 0,
              '--attr-max': Math.max(1, effectiveDurationSec),
              '--control-value': effectivePositionSec,
              '--slider-progress': `${progressPercent}%`,
            }"
            class="sonos-slider w-full"
            @input="onScrubInput"
            @change="onScrubCommit"
          />
          <div class="flex justify-between text-xs font-mono text-zinc-400 tabular-nums">
            <span>{{ formatSeconds(effectivePositionSec) }}</span>
            <span>{{ formatSeconds(effectiveDurationSec) }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- Active Album Tracklist on Now Playing Stage -->
    <div
      v-if="store.selectedCollection && store.collectionTracks.length > 0"
      class="w-full max-w-2xl rounded-2xl bg-zinc-900/60 border border-sky-500/30 overflow-hidden"
    >
      <div class="flex items-center justify-between px-5 py-3 bg-sky-500/10 border-b border-zinc-800">
        <div>
          <p class="text-[10px] font-bold uppercase tracking-wider text-sky-300">
            Playing from Album
          </p>
          <h3 class="text-sm font-bold text-zinc-100">
            {{ store.selectedCollection.title }} ({{ store.collectionTracks.length }} tracks)
          </h3>
        </div>
      </div>
      <ul role="list" class="divide-y divide-zinc-800/60 max-h-72 overflow-y-auto">
        <li
          v-for="(track, idx) in store.collectionTracks"
          :key="`np-col-${track.videoId}-${idx}`"
          class="flex items-center gap-3 px-5 py-2.5 hover:bg-zinc-800/60 transition-colors"
          :class="{
            'bg-amber-500/15': store.currentYtTrack?.videoId === track.videoId,
          }"
        >
          <span
            class="w-6 text-center text-xs font-mono shrink-0"
            :class="
              store.currentYtTrack?.videoId === track.videoId
                ? 'text-amber-400 font-bold'
                : 'text-zinc-500'
            "
          >
            {{ store.currentYtTrack?.videoId === track.videoId ? "▶" : idx + 1 }}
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
            <p class="text-[11px] text-zinc-400 truncate">{{ track.artist }}</p>
          </div>
          <span class="text-xs font-mono text-zinc-400 shrink-0">
            {{ track.duration }}
          </span>
          <button
            type="button"
            class="px-2.5 py-1 rounded text-xs font-semibold bg-amber-500 text-zinc-950 hover:bg-amber-400 cursor-pointer"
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
  </section>
</template>
