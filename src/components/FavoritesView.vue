<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();
const brokenImages = ref<Record<string, boolean>>({});

onMounted(() => {
  if (store.selectedIp && store.favorites.length === 0) {
    void store.fetchFavorites();
  }
});

function markImageBroken(id: string) {
  brokenImages.value[id] = true;
}
</script>

<template>
  <section class="flex-1 flex flex-col px-6 py-5 min-h-0 overflow-y-auto">
    <div class="flex items-center justify-between mb-4 shrink-0">
      <div>
        <h2 class="text-lg font-bold tracking-tight text-zinc-100">
          Sonos Favorites ({{ store.favorites.length }})
        </h2>
        <p class="text-xs text-zinc-400">
          Saved playlists, stations, and albums from your Sonos library (`FV:2`)
        </p>
      </div>
      <button
        type="button"
        :disabled="!store.selectedIp || store.isLoadingFavorites"
        class="inline-flex items-center gap-1.5 px-3 py-1.5 min-h-8 rounded-lg text-xs font-medium text-zinc-200 bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
        @click="store.fetchFavorites()"
      >
        <svg
          aria-hidden="true"
          class="w-3.5 h-3.5 text-amber-400"
          :class="{ 'animate-spin': store.isLoadingFavorites }"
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
        <span>{{ store.isLoadingFavorites ? "Loading…" : "Refresh Favorites" }}</span>
      </button>
    </div>

    <!-- Favorites Card Grid -->
    <ul
      v-if="store.favorites.length > 0"
      role="list"
      class="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-4 gap-4"
    >
      <li v-for="fav in store.favorites" :key="fav.id">
        <button
          type="button"
          :disabled="store.isControlling"
          class="w-full flex flex-col p-3 rounded-2xl bg-zinc-900/70 hover:bg-zinc-800/80 border border-zinc-800/80 hover:border-amber-500/40 text-left transition-all group cursor-pointer disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
          @click="store.playFavoriteItem(fav)"
        >
          <div
            class="relative aspect-square w-full rounded-xl bg-zinc-950 border border-zinc-800 overflow-hidden flex items-center justify-center mb-3"
          >
            <img
              v-if="fav.albumArtUri && !brokenImages[fav.id]"
              :src="fav.albumArtUri"
              :alt="`Artwork for ${fav.title}`"
              class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
              @error="markImageBroken(fav.id)"
            />
            <svg
              v-else
              aria-hidden="true"
              class="w-10 h-10 text-zinc-700"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
            >
              <path
                d="M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z"
              />
            </svg>

            <span
              aria-hidden="true"
              class="absolute bottom-2.5 right-2.5 w-10 h-10 rounded-full bg-amber-500 text-zinc-950 shadow-lg flex items-center justify-center opacity-90 group-hover:opacity-100 group-hover:scale-105 transition-all"
            >
              <svg class="w-5 h-5 translate-x-0.5" viewBox="0 0 24 24" fill="currentColor">
                <path d="M8 5v14l11-7z" />
              </svg>
            </span>
          </div>

          <p class="text-sm font-semibold text-zinc-100 truncate w-full">
            {{ fav.title }}
          </p>
          <p class="text-xs text-zinc-400 truncate w-full mt-0.5">
            {{ fav.description || "Sonos Favorite" }}
          </p>
        </button>
      </li>
    </ul>

    <!-- Empty / Loading State -->
    <div
      v-else
      class="flex-1 flex flex-col items-center justify-center text-center px-4 text-zinc-500"
    >
      <p class="text-sm font-medium text-zinc-300 mb-1">
        {{
          store.isLoadingFavorites
            ? "Loading Sonos Favorites…"
            : "No Sonos Favorites Found"
        }}
      </p>
      <p class="text-xs text-zinc-500 max-w-sm">
        Save playlists, tracks, or YouTube Music stations to Sonos Favorites in the Sonos app to access them here with one click.
      </p>
    </div>
  </section>
</template>
