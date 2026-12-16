<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import RoomsPopover from "./RoomsPopover.vue";
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();
const sliderRef = ref<HTMLInputElement | null>(null);
const previousVolumeBeforeMute = ref<number>(25);
const scrubDraftSec = ref<number>(0);

const currentVolume = computed(() => store.playbackStatus?.volume ?? 0);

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

function onScrubStart() {
  scrubDraftSec.value = effectivePositionSec.value;
  store.isScrubbing = true;
}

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

function syncSliderCssVars(value: number) {
  const el = sliderRef.value;
  if (!el) return;
  el.style.setProperty("--attr-min", el.min || "0");
  el.style.setProperty("--attr-max", el.max || "100");
  el.style.setProperty("--control-value", String(value));
}

watch(
  currentVolume,
  (val) => {
    syncSliderCssVars(val);
  },
  { immediate: true }
);

onMounted(() => {
  syncSliderCssVars(currentVolume.value);
});

function onVolumeInput(event: Event) {
  const target = event.target as HTMLInputElement;
  const numericValue = Number.parseInt(target.value, 10);
  if (!Number.isNaN(numericValue)) {
    syncSliderCssVars(numericValue);
    store.setVolumeDebounced(numericValue);
  }
}

function toggleMute() {
  if (!store.selectedIp) return;
  if (currentVolume.value > 0) {
    previousVolumeBeforeMute.value = currentVolume.value;
    syncSliderCssVars(0);
    store.setVolumeDebounced(0);
  } else {
    const restore = previousVolumeBeforeMute.value || 25;
    syncSliderCssVars(restore);
    store.setVolumeDebounced(restore);
  }
}
</script>

<template>
  <footer
    class="h-22 px-6 bg-zinc-900/95 border-t border-zinc-800/90 flex items-center justify-between gap-6 shrink-0"
  >
    <!-- Left Column: Mini Now Playing Track Info + Quick Ratings -->
    <div class="w-80 flex items-center gap-3 min-w-0">
      <div
        class="relative w-13 h-13 rounded-xl bg-zinc-950 border border-zinc-800 overflow-hidden flex items-center justify-center shrink-0"
      >
        <img
          v-if="store.playbackStatus?.albumArtUri"
          :src="store.playbackStatus.albumArtUri"
          :alt="`Album art for ${store.playbackStatus.title}`"
          class="w-full h-full object-cover"
        />
        <svg
          v-else
          aria-hidden="true"
          class="w-6 h-6 text-zinc-700"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
        >
          <circle cx="12" cy="12" r="10" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      </div>

      <div class="min-w-0 flex-1">
        <p
          class="text-sm font-semibold text-zinc-100 truncate"
          :title="store.playbackStatus?.title"
        >
          {{ store.playbackStatus?.title || "Not Playing" }}
        </p>
        <p
          class="text-xs text-zinc-400 truncate"
          :title="store.playbackStatus?.artist"
        >
          {{ store.playbackStatus?.artist || "Select a track to play on Sonos" }}
        </p>
      </div>

      <div
        v-if="store.currentYtTrack"
        role="group"
        aria-label="Rate currently playing track"
        class="flex items-center gap-1 shrink-0"
      >
        <button
          type="button"
          :aria-pressed="store.getTrackRating(store.currentYtTrack.videoId) === 'LIKE'"
          :aria-label="`Like ${store.currentYtTrack.title}`"
          title="Like song"
          class="p-1.5 min-w-7 min-h-7 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
          :class="
            store.getTrackRating(store.currentYtTrack.videoId) === 'LIKE'
              ? 'bg-amber-500/20 text-amber-300'
              : 'text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800'
          "
          @click="store.toggleLikeTrack(store.currentYtTrack)"
        >
          <svg
            aria-hidden="true"
            class="w-4 h-4"
            viewBox="0 0 24 24"
            :fill="
              store.getTrackRating(store.currentYtTrack.videoId) === 'LIKE'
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
          :aria-pressed="store.getTrackRating(store.currentYtTrack.videoId) === 'DISLIKE'"
          :aria-label="`Dislike ${store.currentYtTrack.title} and skip track`"
          title="Dislike & skip"
          class="p-1.5 min-w-7 min-h-7 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-rose-500"
          :class="
            store.getTrackRating(store.currentYtTrack.videoId) === 'DISLIKE'
              ? 'bg-rose-500/20 text-rose-300'
              : 'text-zinc-400 hover:text-rose-300 hover:bg-rose-500/15'
          "
          @click="store.toggleDislikeTrack(store.currentYtTrack)"
        >
          <svg
            aria-hidden="true"
            class="w-4 h-4"
            viewBox="0 0 24 24"
            :fill="
              store.getTrackRating(store.currentYtTrack.videoId) === 'DISLIKE'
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
      </div>
    </div>

    <!-- Center Column: Transport Controls + Progress Bar -->
    <div class="flex-1 max-w-xl flex flex-col items-center gap-1.5">
      <div
        role="group"
        aria-label="Playback transport controls"
        class="flex items-center justify-center gap-5"
      >
        <!-- Previous Track -->
        <button
          type="button"
          :disabled="!store.selectedIp || store.isControlling"
          class="p-2 min-w-9 min-h-9 rounded-full text-zinc-300 hover:text-zinc-100 hover:bg-zinc-800 active:scale-95 transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
          @click="store.previousTrack()"
        >
          <span class="visually-hidden">Previous track</span>
          <svg
            aria-hidden="true"
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
          </svg>
        </button>

        <!-- Play / Pause Toggle -->
        <button
          type="button"
          :disabled="!store.selectedIp || store.isControlling"
          class="p-2.5 min-w-11 min-h-11 rounded-full bg-amber-500 text-zinc-950 hover:bg-amber-400 active:scale-95 shadow-[0_0_20px_rgba(245,158,11,0.35)] transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-400 focus-visible:outline-offset-2"
          @click="store.togglePlayPause()"
        >
          <span class="visually-hidden">
            {{ store.playbackStatus?.isPlaying ? "Pause playback" : "Play" }}
          </span>
          <svg
            v-if="store.playbackStatus?.isPlaying"
            aria-hidden="true"
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path d="M6 19h4V5H6v14zm8-14v14h4V5h-4z" />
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

        <!-- Next Track -->
        <button
          type="button"
          :disabled="!store.selectedIp || store.isControlling"
          class="p-2 min-w-9 min-h-9 rounded-full text-zinc-300 hover:text-zinc-100 hover:bg-zinc-800 active:scale-95 transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
          @click="store.nextTrack()"
        >
          <span class="visually-hidden">Next track</span>
          <svg
            aria-hidden="true"
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" />
          </svg>
        </button>
      </div>

      <!-- Interactive Scrub Bar Row -->
      <div class="w-full flex items-center gap-2.5">
        <span class="w-10 text-right text-[10px] font-mono text-zinc-400 tabular-nums">
          {{ formatSeconds(effectivePositionSec) }}
        </span>
        <label for="bottom-scrub-slider" class="visually-hidden">
          Seek track position
        </label>
        <input
          id="bottom-scrub-slider"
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
          class="sonos-slider flex-1"
          @pointerdown="onScrubStart"
          @input="onScrubInput"
          @change="onScrubCommit"
        />
        <span class="w-10 text-[10px] font-mono text-zinc-400 tabular-nums">
          {{ formatSeconds(effectiveDurationSec) }}
        </span>
      </div>
    </div>

    <!-- Right Column: Lyrics/Queue Drawer Toggles, Rooms Popover & Master Volume -->
    <div class="flex items-center justify-end gap-2.5 shrink-0">
      <!-- Lyrics Drawer Toggle -->
      <button
        type="button"
        :aria-pressed="store.rightDrawerMode === 'lyrics'"
        aria-label="Toggle lyrics panel"
        title="Lyrics"
        class="p-2 min-w-8 min-h-8 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
        :class="
          store.rightDrawerMode === 'lyrics'
            ? 'bg-amber-500/20 text-amber-400'
            : 'text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800'
        "
        @click="store.toggleRightDrawer('lyrics')"
      >
        <svg
          aria-hidden="true"
          class="w-4 h-4"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <path d="M9 18V5l12-2v13" />
          <circle cx="6" cy="18" r="3" />
          <circle cx="18" cy="16" r="3" />
        </svg>
      </button>

      <!-- Queue Drawer Toggle -->
      <button
        type="button"
        :aria-pressed="store.rightDrawerMode === 'queue'"
        aria-label="Toggle Up Next queue panel"
        title="Up Next Queue"
        class="relative p-2 min-w-8 min-h-8 rounded-lg transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
        :class="
          store.rightDrawerMode === 'queue'
            ? 'bg-amber-500/20 text-amber-400'
            : 'text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800'
        "
        @click="store.toggleRightDrawer('queue')"
      >
        <svg
          aria-hidden="true"
          class="w-4 h-4"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <line x1="8" y1="6" x2="21" y2="6" />
          <line x1="8" y1="12" x2="21" y2="12" />
          <line x1="8" y1="18" x2="21" y2="18" />
          <line x1="3" y1="6" x2="3.01" y2="6" />
          <line x1="3" y1="12" x2="3.01" y2="12" />
          <line x1="3" y1="18" x2="3.01" y2="18" />
        </svg>
        <span
          v-if="store.ytQueue.length > 0"
          class="absolute -top-0.5 -right-0.5 min-w-4 h-4 px-1 rounded-full bg-amber-500 text-zinc-950 text-[9px] font-bold flex items-center justify-center"
        >
          {{ store.ytQueue.length > 99 ? "99+" : store.ytQueue.length }}
        </span>
      </button>

      <!-- Multi-Room Grouping & Per-Room Volume Popover -->
      <RoomsPopover />

      <!-- Mute + Master Volume -->
      <div class="flex items-center gap-2 pl-1">
        <button
          type="button"
          :disabled="!store.selectedIp"
          class="p-1.5 min-w-7 min-h-7 rounded-md text-zinc-400 hover:text-zinc-200 hover:bg-zinc-800 transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
          @click="toggleMute"
        >
          <span class="visually-hidden">
            {{ currentVolume === 0 ? "Unmute speaker" : "Mute speaker" }}
          </span>
          <svg
            v-if="currentVolume === 0"
            aria-hidden="true"
            class="w-4 h-4 text-rose-400"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
            <line x1="23" y1="9" x2="17" y2="15" />
            <line x1="17" y1="9" x2="23" y2="15" />
          </svg>
          <svg
            v-else
            aria-hidden="true"
            class="w-4 h-4"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
            <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
            <path
              v-if="currentVolume >= 50"
              d="M19.07 4.93a10 10 0 0 1 0 14.14"
            />
          </svg>
        </button>

        <label for="volume-slider" class="visually-hidden">Master Volume</label>
        <input
          id="volume-slider"
          ref="sliderRef"
          type="range"
          min="0"
          max="100"
          step="1"
          :disabled="!store.selectedIp"
          :value="currentVolume"
          :aria-valuetext="`${currentVolume}% volume`"
          :style="{ '--slider-progress': `${currentVolume}%` }"
          class="sonos-slider w-24"
          @input="onVolumeInput"
        />

        <span
          class="w-8 text-right text-[11px] font-mono font-medium text-zinc-400 tabular-nums"
        >
          {{ currentVolume }}%
        </span>
      </div>
    </div>
  </footer>
</template>
