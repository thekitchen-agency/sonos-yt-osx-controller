/// <reference types="vite/client" />
import { acceptHMRUpdate, defineStore } from "pinia";
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type {
  ActiveTab,
  PlaybackStatus,
  SonosDevice,
  SonosFavoriteItem,
  YtTrackResult,
} from "../types/sonos";

const POLL_INTERVAL_MS = 2500;
const VOLUME_DEBOUNCE_MS = 140;
const YT_SEARCH_DEBOUNCE_MS = 380;

export const MOOD_CATEGORIES = [
  { id: "trending", label: "Top Tracks", query: "YouTube Music top hits official audio" },
  { id: "chill", label: "Chill & Lo-Fi", query: "chill lofi beats study relax audio" },
  { id: "focus", label: "Deep Focus", query: "ambient electronic focus music official audio" },
  { id: "indie", label: "Indie & Alt", query: "indie alternative hits official audio" },
  { id: "electronic", label: "Electronic", query: "melodic house electronic official audio" },
  { id: "jazz", label: "Jazz Lounge", query: "modern jazz instrumental trio audio" },
  { id: "rock", label: "Rock Classics", query: "classic rock anthems remastered audio" },
  { id: "rnb", label: "R&B & Soul", query: "modern r&b neo soul official audio" },
] as const;

export const useSonosStore = defineStore("sonos", () => {
  const devices = ref<SonosDevice[]>([]);
  const selectedIp = ref<string | null>(null);
  const playbackStatus = ref<PlaybackStatus | null>(null);
  const isDiscovering = ref<boolean>(false);
  const isControlling = ref<boolean>(false);
  const error = ref<string | null>(null);

  // Navigation, Sonos Favorites & YouTube Music state
  const activeTab = ref<ActiveTab>("youtube");
  const favorites = ref<SonosFavoriteItem[]>([]);
  const isLoadingFavorites = ref<boolean>(false);
  const ytQuery = ref<string>("");
  const lastExecutedQuery = ref<string>("");
  const ytPage = ref<number>(1);
  const activeMoodId = ref<string>("trending");
  const ytResults = ref<YtTrackResult[]>([]);
  const isSearchingYt = ref<boolean>(false);
  const isLoadingMoreYt = ref<boolean>(false);
  const streamingVideoId = ref<string | null>(null);
  const ytCookiesBrowser = ref<string>("auto");

  // Up Next Queue & History for continuous YouTube Music playback
  const ytQueue = ref<YtTrackResult[]>([]);
  const ytHistory = ref<YtTrackResult[]>([]);
  const currentYtTrack = ref<YtTrackResult | null>(null);
  const autoplayEnabled = ref<boolean>(true);
  const isFetchingAutoplay = ref<boolean>(false);

  // Active Album / Playlist tracklist inspection
  const selectedCollection = ref<YtTrackResult | null>(null);
  const collectionTracks = ref<YtTrackResult[]>([]);
  const isLoadingCollection = ref<boolean>(false);

  // Real-time Scrub Bar Position & Duration (in seconds)
  const currentPositionSec = ref<number>(0);
  const currentDurationSec = ref<number>(0);
  const isScrubbing = ref<boolean>(false);

  let pollTimer: ReturnType<typeof setInterval> | null = null;
  let progressTimer: ReturnType<typeof setInterval> | null = null;
  let volumeDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  let ytSearchDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  let isAdjustingVolume = false;
  let ytStreamStartedAt = 0;
  let ytConfirmedPlaying = false;
  let userPaused = false;
  let seekOffsetSec = 0;

  function parseDurationToSeconds(timeStr?: string): number {
    if (!timeStr || timeStr === "NOT_IMPLEMENTED") return 0;
    const clean = timeStr.trim();
    const parts = clean.split(":").map((n) => Number.parseInt(n, 10));
    if (parts.some((n) => Number.isNaN(n))) return 0;
    if (parts.length === 3) {
      return parts[0] * 3600 + parts[1] * 60 + parts[2];
    }
    if (parts.length === 2) {
      return parts[0] * 60 + parts[1];
    }
    return 0;
  }

  function formatSecondsToTime(totalSec: number): string {
    const clamped = Math.max(0, Math.floor(totalSec));
    const hrs = Math.floor(clamped / 3600);
    const mins = Math.floor((clamped % 3600) / 60);
    const secs = clamped % 60;
    if (hrs > 0) {
      return `${hrs}:${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
    }
    return `${mins}:${String(secs).padStart(2, "0")}`;
  }

  const selectedDevice = computed<SonosDevice | null>(() => {
    if (!selectedIp.value) return null;
    return devices.value.find((d) => d.ip === selectedIp.value) ?? null;
  });

  async function setYtCookiesBrowser(browser: string) {
    ytCookiesBrowser.value = browser;
    try {
      await invoke("set_yt_cookies_browser", { browser });
    } catch {
      // Ignore if backend not ready
    }
  }

  async function discoverDevices() {
    isDiscovering.value = true;
    error.value = null;

    try {
      const discovered = await invoke<SonosDevice[]>("discover_devices");
      devices.value = discovered;

      if (discovered.length === 0) {
        stopPolling();
        selectedIp.value = null;
        playbackStatus.value = null;
        favorites.value = [];
        return;
      }

      const stillExists =
        selectedIp.value && discovered.some((d) => d.ip === selectedIp.value);
      if (!stillExists) {
        selectedIp.value = discovered[0].ip;
      }

      await fetchPlaybackStatus();
      startPolling();
      if (activeTab.value === "favorites") {
        void fetchFavorites();
      }
    } catch (err) {
      error.value =
        err instanceof Error ? err.message : String(err || "Discovery failed");
    } finally {
      isDiscovering.value = false;
    }
  }

  async function selectDevice(ip: string) {
    if (selectedIp.value === ip && playbackStatus.value) return;
    selectedIp.value = ip;
    error.value = null;
    await fetchPlaybackStatus();
    startPolling();
    if (activeTab.value === "favorites") {
      void fetchFavorites();
    }
  }

  function setActiveTab(tab: ActiveTab) {
    activeTab.value = tab;
    if (tab === "favorites" && selectedIp.value && favorites.value.length === 0) {
      void fetchFavorites();
    }
  }

  async function fetchPlaybackStatus() {
    const ip = selectedIp.value;
    if (!ip) return;

    try {
      const status = await invoke<PlaybackStatus>("get_playback_status", { ip });
      if (isAdjustingVolume && playbackStatus.value) {
        status.volume = playbackStatus.value.volume;
      }
      if (selectedIp.value === ip) {
        // Keep rich YouTube Music metadata if Sonos is playing our local proxy stream
        if (
          currentYtTrack.value &&
          (status.trackUri?.includes("/stream/") || !status.title)
        ) {
          status.title = currentYtTrack.value.title;
          status.artist = currentYtTrack.value.artist;
          status.album = selectedCollection.value?.title || "YouTube Music";
          if (currentYtTrack.value.thumbnailUrl) {
            status.albumArtUri = currentYtTrack.value.thumbnailUrl;
          }
          const ytDur = parseDurationToSeconds(currentYtTrack.value.duration);
          if (ytDur > 0) {
            currentDurationSec.value = ytDur;
          }
          const sonosRel = parseDurationToSeconds(status.relTime);
          if (!isScrubbing.value && sonosRel > 0) {
            currentPositionSec.value = Math.min(
              currentDurationSec.value || sonosRel + seekOffsetSec,
              seekOffsetSec + sonosRel
            );
          }
          status.duration = formatSecondsToTime(currentDurationSec.value);
          status.relTime = formatSecondsToTime(currentPositionSec.value);
        } else if (!currentYtTrack.value) {
          const sonosDur = parseDurationToSeconds(status.duration);
          const sonosRel = parseDurationToSeconds(status.relTime);
          if (sonosDur > 0) {
            currentDurationSec.value = sonosDur;
          }
          if (!isScrubbing.value) {
            currentPositionSec.value = sonosRel;
          }
        }

        playbackStatus.value = status;

        // Track completion detection for automatic queue & autoplay advancement
        if (
          currentYtTrack.value &&
          !streamingVideoId.value &&
          !isControlling.value
        ) {
          const elapsedSinceStart = Date.now() - ytStreamStartedAt;
          if (status.isPlaying && elapsedSinceStart > 2500) {
            ytConfirmedPlaying = true;
          } else if (
            ytConfirmedPlaying &&
            !userPaused &&
            !status.isPlaying &&
            status.transportState === "STOPPED" &&
            elapsedSinceStart > 4000
          ) {
            ytConfirmedPlaying = false;
            if (ytQueue.value.length > 0 || autoplayEnabled.value) {
              void nextTrack();
            }
          }
        }
      }
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Unable to read speaker status");
    }
  }

  async function togglePlayPause() {
    const ip = selectedIp.value;
    if (!ip || isControlling.value) return;

    const currentlyPlaying = playbackStatus.value?.isPlaying ?? false;
    isControlling.value = true;
    error.value = null;

    if (playbackStatus.value) {
      playbackStatus.value.isPlaying = !currentlyPlaying;
      playbackStatus.value.transportState = !currentlyPlaying
        ? "PLAYING"
        : "PAUSED_PLAYBACK";
    }

    try {
      if (currentlyPlaying) {
        userPaused = true;
        await invoke("pause", { ip });
      } else {
        userPaused = false;
        await invoke("play", { ip });
      }
      await fetchPlaybackStatus();
    } catch (err) {
      if (playbackStatus.value) {
        playbackStatus.value.isPlaying = currentlyPlaying;
      }
      error.value =
        err instanceof Error ? err.message : String(err || "Playback command failed");
    } finally {
      isControlling.value = false;
    }
  }

  async function ensureAutoplayRecommendations(seedOverride?: string) {
    if (!autoplayEnabled.value || isFetchingAutoplay.value) return;
    if (ytQueue.value.length > 2) return;

    const lastQueued = ytQueue.value[ytQueue.value.length - 1];
    const seedId =
      seedOverride ||
      lastQueued?.videoId ||
      currentYtTrack.value?.videoId ||
      "";

    if (
      !seedId ||
      seedId.startsWith("album:") ||
      seedId.startsWith("playlist:")
    ) {
      return;
    }

    isFetchingAutoplay.value = true;
    try {
      const radioTracks = await invoke<YtTrackResult[]>(
        "get_youtube_playlist_tracks",
        {
          playlistId: `RDAMVM${seedId}`,
        }
      );

      const usedIds = new Set<string>([
        seedId,
        ...(currentYtTrack.value ? [currentYtTrack.value.videoId] : []),
        ...ytQueue.value.map((t) => t.videoId),
        ...ytHistory.value.slice(-25).map((t) => t.videoId),
      ]);

      let added = 0;
      for (const item of radioTracks) {
        if (!item.videoId || usedIds.has(item.videoId)) continue;
        usedIds.add(item.videoId);
        ytQueue.value.push(item);
        added++;
        if (added >= 15) break;
      }
    } catch {
      // Ignore transient radio recommendation errors
    } finally {
      isFetchingAutoplay.value = false;
    }
  }

  function toggleAutoplay() {
    autoplayEnabled.value = !autoplayEnabled.value;
    if (autoplayEnabled.value && currentYtTrack.value && ytQueue.value.length <= 2) {
      void ensureAutoplayRecommendations(currentYtTrack.value.videoId);
    }
  }

  async function nextTrack() {
    if (
      ytQueue.value.length === 0 &&
      autoplayEnabled.value &&
      currentYtTrack.value
    ) {
      await ensureAutoplayRecommendations(currentYtTrack.value.videoId);
    }

    // If we have queued YouTube Music tracks, advance to the next track in our YT Queue
    if (ytQueue.value.length > 0 && selectedIp.value) {
      const nextItem = ytQueue.value.shift();
      if (nextItem) {
        await streamYouTubeTrack(nextItem, false);
        return;
      }
    }

    const ip = selectedIp.value;
    if (!ip || isControlling.value) return;

    isControlling.value = true;
    error.value = null;
    try {
      await invoke("next", { ip });
      setTimeout(() => {
        void fetchPlaybackStatus();
      }, 280);
    } catch (err) {
      error.value =
        err instanceof Error ? err.message : String(err || "Failed to skip track");
    } finally {
      isControlling.value = false;
    }
  }

  async function previousTrack() {
    if (ytHistory.value.length > 0 && selectedIp.value) {
      const prevItem = ytHistory.value.pop();
      if (prevItem) {
        if (currentYtTrack.value) {
          ytQueue.value.unshift(currentYtTrack.value);
        }
        await streamYouTubeTrack(prevItem, false);
        return;
      }
    }

    const ip = selectedIp.value;
    if (!ip || isControlling.value) return;

    isControlling.value = true;
    error.value = null;
    try {
      await invoke("previous", { ip });
      setTimeout(() => {
        void fetchPlaybackStatus();
      }, 280);
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to go to previous track");
    } finally {
      isControlling.value = false;
    }
  }

  function setVolumeDebounced(volume: number) {
    const ip = selectedIp.value;
    if (!ip) return;

    const clamped = Math.max(0, Math.min(100, Math.round(volume)));
    if (playbackStatus.value) {
      playbackStatus.value.volume = clamped;
    }

    isAdjustingVolume = true;
    if (volumeDebounceTimer) {
      clearTimeout(volumeDebounceTimer);
    }

    volumeDebounceTimer = setTimeout(async () => {
      try {
        await invoke("set_volume", { ip, volume: clamped });
      } catch (err) {
        error.value =
          err instanceof Error
            ? err.message
            : String(err || "Failed to update volume");
      } finally {
        isAdjustingVolume = false;
      }
    }, VOLUME_DEBOUNCE_MS);
  }

  async function fetchFavorites() {
    const speakerIp = selectedIp.value;
    if (!speakerIp) return;

    isLoadingFavorites.value = true;
    error.value = null;
    try {
      const items = await invoke<SonosFavoriteItem[]>("get_sonos_favorites", {
        speakerIp,
      });
      favorites.value = items;
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to load Sonos Favorites");
    } finally {
      isLoadingFavorites.value = false;
    }
  }

  async function playFavoriteItem(item: SonosFavoriteItem) {
    const speakerIp = selectedIp.value;
    if (!speakerIp || isControlling.value) return;

    isControlling.value = true;
    error.value = null;
    try {
      await invoke("play_sonos_favorite", { speakerIp, item });
      setTimeout(() => {
        void fetchPlaybackStatus();
      }, 300);
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to start Sonos Favorite");
    } finally {
      isControlling.value = false;
    }
  }

  function searchYouTubeDebounced(query: string) {
    ytQuery.value = query;
    activeTab.value = "youtube";
    if (ytSearchDebounceTimer) {
      clearTimeout(ytSearchDebounceTimer);
    }

    const trimmed = query.trim();
    if (!trimmed) {
      isSearchingYt.value = false;
      return;
    }

    activeMoodId.value = "";
    isSearchingYt.value = true;
    ytSearchDebounceTimer = setTimeout(() => {
      void searchYouTubeImmediate(trimmed);
    }, YT_SEARCH_DEBOUNCE_MS);
  }

  async function searchYouTubeImmediate(queryOverride?: string) {
    if (ytSearchDebounceTimer) {
      clearTimeout(ytSearchDebounceTimer);
      ytSearchDebounceTimer = null;
    }
    const query = (queryOverride ?? ytQuery.value).trim();
    if (!query) {
      isSearchingYt.value = false;
      return;
    }

    activeTab.value = "youtube";
    isSearchingYt.value = true;
    ytPage.value = 1;
    lastExecutedQuery.value = query;
    error.value = null;
    try {
      const results = await invoke<YtTrackResult[]>("search_youtube_music", {
        query,
        page: 1,
        category: "all",
      });
      ytResults.value = results;
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "YouTube Music search failed");
    } finally {
      isSearchingYt.value = false;
    }
  }

  async function loadMoreYouTubeResults(
    category: "all" | "single" | "album" | "playlist" = "all"
  ) {
    if (isLoadingMoreYt.value || isSearchingYt.value) return;
    const query =
      lastExecutedQuery.value.trim() ||
      ytQuery.value.trim() ||
      MOOD_CATEGORIES.find((m) => m.id === activeMoodId.value)?.query ||
      "";
    if (!query) return;

    isLoadingMoreYt.value = true;
    error.value = null;
    const nextPage = ytPage.value + 1;

    try {
      const more = await invoke<YtTrackResult[]>("search_youtube_music", {
        query,
        page: nextPage,
        category,
      });
      ytPage.value = nextPage;

      const existingKeys = new Set(
        ytResults.value.map((r) => `${r.category || "single"}:${r.videoId}`)
      );
      for (const item of more) {
        const key = `${item.category || "single"}:${item.videoId}`;
        if (!existingKeys.has(key)) {
          existingKeys.add(key);
          ytResults.value.push(item);
        }
      }
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to load more results");
    } finally {
      isLoadingMoreYt.value = false;
    }
  }

  async function selectMoodCategory(moodId: string) {
    const mood = MOOD_CATEGORIES.find((m) => m.id === moodId);
    if (!mood) return;
    activeMoodId.value = mood.id;
    ytQuery.value = "";
    activeTab.value = "youtube";
    await searchYouTubeImmediate(mood.query);
  }

  async function openCollection(item: YtTrackResult) {
    const pid = item.playlistId || item.videoId;
    if (!pid) return;

    selectedCollection.value = item;
    collectionTracks.value = [];
    isLoadingCollection.value = true;
    error.value = null;

    try {
      const tracks = await invoke<YtTrackResult[]>("get_youtube_playlist_tracks", {
        playlistId: pid,
      });
      collectionTracks.value = tracks.map((t) => ({
        ...t,
        thumbnailUrl: t.thumbnailUrl || item.thumbnailUrl,
      }));
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to load album/playlist tracks");
    } finally {
      isLoadingCollection.value = false;
    }
  }

  function closeCollection() {
    selectedCollection.value = null;
    collectionTracks.value = [];
  }

  async function addToQueue(track: YtTrackResult) {
    const isCollection =
      track.category === "album" ||
      track.category === "playlist" ||
      track.videoId.startsWith("album:") ||
      track.videoId.startsWith("playlist:");

    if (isCollection) {
      try {
        const pid = track.playlistId || track.videoId;
        const tracks = await invoke<YtTrackResult[]>("get_youtube_playlist_tracks", {
          playlistId: pid,
        });
        for (const t of tracks) {
          if (!ytQueue.value.some((q) => q.videoId === t.videoId)) {
            ytQueue.value.push({
              ...t,
              thumbnailUrl: t.thumbnailUrl || track.thumbnailUrl,
            });
          }
        }
      } catch (err) {
        error.value =
          err instanceof Error
            ? err.message
            : String(err || "Failed to queue album/playlist tracks");
      }
      return;
    }

    if (!ytQueue.value.some((t) => t.videoId === track.videoId)) {
      ytQueue.value.push(track);
    }
  }

  function removeFromQueue(index: number) {
    ytQueue.value.splice(index, 1);
  }

  function clearQueue() {
    ytQueue.value = [];
  }

  async function playAllFromIndex(startIndex = 0) {
    const singles = ytResults.value.filter(
      (t) => !t.category || t.category === "single"
    );
    const list = singles.length > 0 ? singles : ytResults.value;
    if (list.length === 0) return;
    const target = list[startIndex];
    if (!target) return;
    ytQueue.value = list.slice(startIndex + 1);
    await streamYouTubeTrack(target, false);
  }

  async function streamYouTubeTrack(track: YtTrackResult, queueRemaining = true) {
    const speakerIp = selectedIp.value;
    if (!speakerIp) {
      error.value = "Select a Sonos speaker in the left sidebar to play audio";
      return;
    }

    const isCollection =
      track.category === "album" ||
      track.category === "playlist" ||
      track.videoId.startsWith("album:") ||
      track.videoId.startsWith("playlist:");

    if (isCollection) {
      streamingVideoId.value = track.videoId;
      error.value = null;
      try {
        const pid = track.playlistId || track.videoId;
        const tracks = await invoke<YtTrackResult[]>("get_youtube_playlist_tracks", {
          playlistId: pid,
        });
        const enriched = tracks.map((t) => ({
          ...t,
          thumbnailUrl: t.thumbnailUrl || track.thumbnailUrl,
        }));
        selectedCollection.value = track;
        collectionTracks.value = enriched;

        const first = enriched[0];
        if (!first) {
          throw new Error("No playable tracks found in this album/playlist");
        }
        ytQueue.value = enriched.slice(1);
        await streamYouTubeTrack(first, false);
      } catch (err) {
        error.value =
          err instanceof Error
            ? err.message
            : String(err || "Failed to play album/playlist on Sonos");
      } finally {
        streamingVideoId.value = null;
      }
      return;
    }

    if (currentYtTrack.value && currentYtTrack.value.videoId !== track.videoId) {
      ytHistory.value.push(currentYtTrack.value);
    }
    currentYtTrack.value = track;
    userPaused = false;
    ytConfirmedPlaying = false;
    ytStreamStartedAt = Date.now();
    seekOffsetSec = 0;
    currentPositionSec.value = 0;
    const parsedDur = parseDurationToSeconds(track.duration);
    currentDurationSec.value = parsedDur > 0 ? parsedDur : 210;

    if (queueRemaining && ytResults.value.length > 1) {
      const singlesOnly = ytResults.value.filter(
        (t) => !t.category || t.category === "single"
      );
      const idx = singlesOnly.findIndex((t) => t.videoId === track.videoId);
      if (idx !== -1 && ytQueue.value.length === 0) {
        ytQueue.value = singlesOnly.slice(idx + 1);
      }
    }

    // If Autoplay is enabled and queue is running low, pre-fetch YouTube Music Radio recommendations
    if (autoplayEnabled.value && ytQueue.value.length <= 2) {
      void ensureAutoplayRecommendations(track.videoId);
    }

    streamingVideoId.value = track.videoId;
    error.value = null;
    try {
      await invoke("stream_youtube_track", {
        speakerIp,
        videoId: track.videoId,
        title: track.title,
        artist: track.artist,
      });

      if (playbackStatus.value) {
        playbackStatus.value.title = track.title;
        playbackStatus.value.artist = track.artist;
        playbackStatus.value.album =
          selectedCollection.value?.title || "YouTube Music";
        playbackStatus.value.albumArtUri = track.thumbnailUrl;
        playbackStatus.value.isPlaying = true;
        playbackStatus.value.transportState = "PLAYING";
        playbackStatus.value.relTime = "0:00";
        playbackStatus.value.duration = formatSecondsToTime(currentDurationSec.value);
      }

      setTimeout(() => {
        void fetchPlaybackStatus();
      }, 600);
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to stream YouTube track to Sonos");
    } finally {
      streamingVideoId.value = null;
    }
  }

  async function seekToSeconds(targetSec: number) {
    const speakerIp = selectedIp.value;
    if (!speakerIp) return;

    const maxDur = currentDurationSec.value > 0 ? currentDurationSec.value : 300;
    const clamped = Math.max(0, Math.min(maxDur, Math.round(targetSec)));

    currentPositionSec.value = clamped;
    seekOffsetSec = clamped;
    ytStreamStartedAt = Date.now();
    isScrubbing.value = false;

    if (playbackStatus.value) {
      playbackStatus.value.relTime = formatSecondsToTime(clamped);
    }

    try {
      await invoke("seek_track", {
        speakerIp,
        positionSecs: clamped,
        videoId: currentYtTrack.value?.videoId ?? null,
        title: currentYtTrack.value?.title ?? null,
        artist: currentYtTrack.value?.artist ?? null,
      });
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to seek track position");
    }
  }

  function startPolling() {
    stopPolling();
    if (!selectedIp.value) return;
    pollTimer = setInterval(() => {
      void fetchPlaybackStatus();
    }, POLL_INTERVAL_MS);

    progressTimer = setInterval(() => {
      if (
        playbackStatus.value?.isPlaying &&
        !isScrubbing.value &&
        !streamingVideoId.value
      ) {
        const maxDur = currentDurationSec.value;
        if (maxDur > 0 && currentPositionSec.value < maxDur) {
          currentPositionSec.value += 1;
          if (playbackStatus.value) {
            playbackStatus.value.relTime = formatSecondsToTime(
              currentPositionSec.value
            );
            playbackStatus.value.duration = formatSecondsToTime(maxDur);
          }
        }
      }
    }, 1000);
  }

  function stopPolling() {
    if (pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
    if (progressTimer) {
      clearInterval(progressTimer);
      progressTimer = null;
    }
  }

  return {
    devices,
    selectedIp,
    selectedDevice,
    playbackStatus,
    isDiscovering,
    isControlling,
    error,
    activeTab,
    favorites,
    isLoadingFavorites,
    ytQuery,
    ytPage,
    activeMoodId,
    ytResults,
    isSearchingYt,
    isLoadingMoreYt,
    streamingVideoId,
    ytCookiesBrowser,
    ytQueue,
    ytHistory,
    currentYtTrack,
    autoplayEnabled,
    isFetchingAutoplay,
    toggleAutoplay,
    ensureAutoplayRecommendations,
    selectedCollection,
    collectionTracks,
    isLoadingCollection,
    openCollection,
    closeCollection,
    currentPositionSec,
    currentDurationSec,
    isScrubbing,
    formatSecondsToTime,
    seekToSeconds,
    setYtCookiesBrowser,
    discoverDevices,
    selectDevice,
    setActiveTab,
    fetchPlaybackStatus,
    togglePlayPause,
    nextTrack,
    previousTrack,
    setVolumeDebounced,
    fetchFavorites,
    playFavoriteItem,
    searchYouTubeDebounced,
    searchYouTubeImmediate,
    loadMoreYouTubeResults,
    selectMoodCategory,
    addToQueue,
    removeFromQueue,
    clearQueue,
    playAllFromIndex,
    streamYouTubeTrack,
    startPolling,
    stopPolling,
  };
});

if (import.meta.hot) {
  import.meta.hot.accept(acceptHMRUpdate(useSonosStore, import.meta.hot));
}
