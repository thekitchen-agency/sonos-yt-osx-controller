<script setup lang="ts">
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();
</script>

<template>
  <section class="flex flex-col gap-2.5">
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-2 min-w-0">
        <span
          class="inline-block w-2 h-2 rounded-full shrink-0"
          :class="
            store.devices.length > 0
              ? 'bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.65)]'
              : 'bg-zinc-600'
          "
          aria-hidden="true"
        />
        <h2
          class="text-[11px] font-semibold uppercase tracking-wider text-zinc-400 truncate"
        >
          Sonos Zones ({{ store.devices.length }})
        </h2>
      </div>

      <button
        type="button"
        :disabled="store.isDiscovering"
        class="inline-flex items-center gap-1.5 px-2.5 py-1 min-h-7 rounded-md text-xs font-medium text-zinc-300 bg-zinc-800/90 hover:bg-zinc-700/80 active:bg-zinc-800 border border-zinc-700/70 transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-2"
        @click="store.discoverDevices()"
      >
        <svg
          aria-hidden="true"
          class="w-3.5 h-3.5 text-amber-400"
          :class="{ 'animate-spin': store.isDiscovering }"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
          <path d="M3 3v5h5" />
          <path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" />
          <path d="M16 16h5v5" />
        </svg>
        <span>{{ store.isDiscovering ? "Scanning…" : "Rescan" }}</span>
      </button>
    </div>

    <!-- Speaker Zone List -->
    <ul
      v-if="store.devices.length > 0"
      role="list"
      aria-label="Available Sonos speakers"
      class="space-y-1.5 max-h-48 overflow-y-auto pr-0.5"
    >
      <li v-for="device in store.devices" :key="device.udn">
        <button
          type="button"
          :aria-pressed="store.selectedIp === device.ip"
          class="w-full flex items-center justify-between gap-2 px-3 py-2 rounded-xl text-left transition-all cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500 focus-visible:outline-offset-1"
          :class="
            store.selectedIp === device.ip
              ? 'bg-amber-500/15 text-amber-200 border border-amber-500/40 shadow-xs'
              : 'bg-zinc-900/70 text-zinc-300 border border-zinc-800/80 hover:bg-zinc-800/70 hover:text-zinc-100'
          "
          @click="store.selectDevice(device.ip)"
        >
          <div class="min-w-0">
            <p class="text-xs font-semibold truncate">{{ device.roomName }}</p>
            <p class="text-[10px] text-zinc-400 truncate">
              {{ device.modelName }} · {{ device.ip }}
            </p>
          </div>
          <span
            v-if="store.selectedIp === device.ip"
            class="px-1.5 py-0.5 rounded text-[9px] font-semibold uppercase bg-amber-500/20 text-amber-300 border border-amber-500/30 shrink-0"
          >
            Active
          </span>
        </button>
      </li>
    </ul>

    <div
      v-else
      class="rounded-xl bg-zinc-900/50 border border-zinc-800/70 p-3 text-xs text-zinc-400 space-y-1"
    >
      <p class="font-medium text-zinc-300">No speakers detected</p>
      <p class="text-[11px] text-zinc-500">
        Click Rescan to broadcast SSDP discovery on UDP 239.255.255.250:1900.
      </p>
    </div>
  </section>
</template>
