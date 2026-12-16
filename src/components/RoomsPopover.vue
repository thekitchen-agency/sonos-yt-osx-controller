<script setup lang="ts">
import { computed } from "vue";
import { useSonosStore } from "../stores/sonos";

const store = useSonosStore();

const activeGroupMemberIps = computed<Set<string>>(() => {
  const g = store.activeGroup;
  if (!g) {
    return new Set(store.selectedIp ? [store.selectedIp] : []);
  }
  return new Set(g.members.map((m) => m.ip));
});

const groupedExtraCount = computed(() => {
  const count = activeGroupMemberIps.value.size;
  return count > 1 ? count - 1 : 0;
});

function getMemberVolume(ip: string): number {
  for (const g of store.zoneGroups) {
    const found = g.members.find((m) => m.ip === ip);
    if (found) return found.volume;
  }
  if (ip === store.selectedIp && store.playbackStatus) {
    return store.playbackStatus.volume;
  }
  return 25;
}

function onOpenPopover() {
  void store.fetchZoneGroups();
}
</script>

<template>
  <div class="relative shrink-0">
    <button
      type="button"
      popovertarget="sonos-rooms-popover"
      class="inline-flex items-center gap-2 px-3 py-1.5 min-h-8 rounded-full text-xs font-medium border transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500"
      :class="
        store.selectedDevice
          ? 'bg-zinc-800/80 hover:bg-zinc-800 text-zinc-100 border-zinc-700/80'
          : 'bg-zinc-900 text-zinc-400 border-zinc-800 hover:text-zinc-200'
      "
      @click="onOpenPopover"
    >
      <span
        class="w-1.5 h-1.5 rounded-full shrink-0"
        :class="
          store.selectedDevice
            ? 'bg-emerald-400'
            : 'bg-zinc-600'
        "
        aria-hidden="true"
      />
      <span class="max-w-28 truncate">
        {{ store.selectedDevice?.roomName || "No Speaker" }}
      </span>
      <span
        v-if="groupedExtraCount > 0"
        class="px-1.5 py-0.2 rounded-full text-[10px] font-mono bg-amber-500/20 text-amber-300"
      >
        +{{ groupedExtraCount }}
      </span>
    </button>

    <!-- Native Top-Layer Popover for Multi-Room Grouping & Per-Room Volume -->
    <div
      id="sonos-rooms-popover"
      popover="auto"
      class="m-0 fixed bottom-24 right-6 top-auto left-auto w-80 rounded-2xl bg-zinc-900/98 text-zinc-100 border border-zinc-700/80 shadow-2xl p-4 backdrop-blur-xl"
    >
      <div class="flex items-center justify-between pb-3 mb-3 border-b border-zinc-800">
        <div>
          <h2 class="text-xs font-semibold uppercase tracking-wider text-zinc-300">
            Sonos Rooms &amp; Grouping
          </h2>
          <p class="text-[11px] text-zinc-500 mt-0.5">
            Select active room or group multiple speakers
          </p>
        </div>
        <button
          type="button"
          :disabled="store.isDiscovering || store.isLoadingGroups"
          class="px-2 py-1 min-h-7 rounded-lg text-[11px] font-medium text-zinc-300 hover:text-zinc-100 bg-zinc-800 hover:bg-zinc-700 transition-colors cursor-pointer disabled:opacity-50"
          @click="
            () => {
              void store.discoverDevices();
              void store.fetchZoneGroups();
            }
          "
        >
          {{ store.isDiscovering || store.isLoadingGroups ? "…" : "Refresh" }}
        </button>
      </div>

      <div
        v-if="store.devices.length === 0"
        class="py-6 text-center text-xs text-zinc-400"
      >
        No Sonos speakers found on your local Wi-Fi.
      </div>

      <ul v-else role="list" class="space-y-2.5 max-h-72 overflow-y-auto pr-0.5">
        <li
          v-for="dev in store.devices"
          :key="dev.ip"
          class="p-2.5 rounded-xl border transition-colors space-y-2"
          :class="
            dev.ip === store.selectedIp
              ? 'bg-amber-500/10 border-amber-500/40'
              : activeGroupMemberIps.has(dev.ip)
              ? 'bg-zinc-800/70 border-zinc-700/80'
              : 'bg-zinc-950/60 border-zinc-800/70'
          "
        >
          <div class="flex items-center justify-between gap-2">
            <button
              type="button"
              class="flex-1 min-w-0 text-left cursor-pointer focus-visible:outline-2 focus-visible:outline-amber-500 rounded"
              @click="store.selectDevice(dev.ip)"
            >
              <p class="text-xs font-semibold text-zinc-100 truncate">
                {{ dev.roomName }}
              </p>
              <p class="text-[10px] text-zinc-500 truncate">
                {{ dev.modelName }}
                <template v-if="dev.ip === store.selectedIp">
                  · Active
                </template>
              </p>
            </button>

            <button
              v-if="store.devices.length > 1 && dev.ip !== store.selectedIp"
              type="button"
              :aria-pressed="activeGroupMemberIps.has(dev.ip)"
              class="px-2.5 py-1 min-h-7 rounded-lg text-[11px] font-semibold transition-colors cursor-pointer shrink-0 focus-visible:outline-2 focus-visible:outline-amber-500"
              :class="
                activeGroupMemberIps.has(dev.ip)
                  ? 'bg-amber-500 text-zinc-950 hover:bg-amber-400'
                  : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'
              "
              @click="
                store.toggleSpeakerInActiveGroup(
                  dev.ip,
                  activeGroupMemberIps.has(dev.ip)
                )
              "
            >
              {{ activeGroupMemberIps.has(dev.ip) ? "Grouped ✓" : "+ Group" }}
            </button>
          </div>

          <!-- Per-room Volume Slider -->
          <div class="flex items-center gap-2.5">
            <svg
              aria-hidden="true"
              class="w-3.5 h-3.5 text-zinc-500 shrink-0"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
            >
              <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
              <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
            </svg>
            <input
              type="range"
              min="0"
              max="100"
              :value="getMemberVolume(dev.ip)"
              :aria-label="`Volume for ${dev.roomName}`"
              class="flex-1 h-1 accent-amber-500 cursor-pointer"
              @input="
                (e) =>
                  store.setRoomVolumeDebounced(
                    dev.ip,
                    Number((e.target as HTMLInputElement).value)
                  )
              "
            />
            <span class="w-7 text-right text-[10px] font-mono text-zinc-400">
              {{ getMemberVolume(dev.ip) }}%
            </span>
          </div>
        </li>
      </ul>
    </div>
  </div>
</template>
