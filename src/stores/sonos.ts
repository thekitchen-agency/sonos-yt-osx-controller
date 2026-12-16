/// <reference types="vite/client" />
import { acceptHMRUpdate, defineStore } from "pinia";
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type {
  ActiveTab,
  PlaybackStatus,
  RightDrawerMode,
  SonosDevice,
  SonosFavoriteItem,
  SonosZoneGroup,
  TrackRating,
  YtCookieStatus,
  YtLyricsResult,
  YtTrackResult,
} from "../types/sonos";

const POLL_INTERVAL_MS = 2500;
const VOLUME_DEBOUNCE_MS = 140;
const YT_SEARCH_DEBOUNCE_MS = 380;
const LIKED_TRACKS_STORAGE_KEY = "sonos_yt_liked_tracks_v1";
const DISLIKED_IDS_STORAGE_KEY = "sonos_yt_disliked_ids_v1";
const COOKIES_BROWSER_STORAGE_KEY = "sonos_yt_cookies_browser_v1";

function loadStoredJson<T>(key: string, fallback: T): T {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function persistStoredJson<T>(key: string, value: T): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Ignore storage quota / restricted context errors
  }
}

export const MOOD_CATEGORIES = [
  { id: "trending", label: "Top Tracks", query: "top hits" },
  { id: "chill", label: "Chill & Lo-Fi", query: "chill lofi beats" },
  { id: "focus", label: "Deep Focus", query: "ambient electronic focus" },
  { id: "indie", label: "Indie & Alt", query: "indie alternative" },
  { id: "electronic", label: "Electronic", query: "melodic house electronic" },
  { id: "jazz", label: "Jazz Lounge", query: "modern jazz" },
  { id: "rock", label: "Rock Classics", query: "classic rock" },
  { id: "rnb", label: "R&B & Soul", query: "modern r&b neo soul" },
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
  const ytCookiesBrowser = ref<string>(
    loadStoredJson<string>(COOKIES_BROWSER_STORAGE_KEY, "auto")
  );
  const ytCookieStatus = ref<YtCookieStatus | null>(null);
  const isCheckingCookies = ref<boolean>(false);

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

  // Recommended Mixes & Liked/Disliked Tracks (persisted in localStorage)
  const recommendedPlaylists = ref<YtTrackResult[]>([]);
  const isLoadingRecommended = ref<boolean>(false);
  const likedTracks = ref<YtTrackResult[]>(
    loadStoredJson<YtTrackResult[]>(LIKED_TRACKS_STORAGE_KEY, [])
  );
  const dislikedVideoIds = ref<string[]>(
    loadStoredJson<string[]>(DISLIKED_IDS_STORAGE_KEY, [])
  );
  const isSyncingLikes = ref<boolean>(false);

  const likedIds = computed(
    () => new Set(likedTracks.value.map((t) => t.videoId))
  );
  const dislikedIds = computed(() => new Set(dislikedVideoIds.value));

  function isDisliked(videoId?: string | null): boolean {
    return Boolean(videoId && dislikedIds.value.has(videoId));
  }

  function getTrackRating(videoId?: string | null): TrackRating {
    if (!videoId) return "NONE";
    if (likedIds.value.has(videoId)) return "LIKE";
    if (dislikedIds.value.has(videoId)) return "DISLIKE";
    return "NONE";
  }

  function toggleLikeTrack(track: YtTrackResult) {
    if (
      !track.videoId ||
      track.videoId.startsWith("album:") ||
      track.videoId.startsWith("playlist:")
    ) {
      return;
    }

    if (dislikedIds.value.has(track.videoId)) {
      dislikedVideoIds.value = dislikedVideoIds.value.filter(
        (id) => id !== track.videoId
      );
      persistStoredJson(DISLIKED_IDS_STORAGE_KEY, dislikedVideoIds.value);
    }

    if (likedIds.value.has(track.videoId)) {
      likedTracks.value = likedTracks.value.filter(
        (t) => t.videoId !== track.videoId
      );
    } else {
      likedTracks.value = [
        { ...track, category: "single" },
        ...likedTracks.value.filter((t) => t.videoId !== track.videoId),
      ];
    }
    persistStoredJson(LIKED_TRACKS_STORAGE_KEY, likedTracks.value);
  }

  async function toggleDislikeTrack(track: YtTrackResult) {
    if (
      !track.videoId ||
      track.videoId.startsWith("album:") ||
      track.videoId.startsWith("playlist:")
    ) {
      return;
    }

    if (dislikedIds.value.has(track.videoId)) {
      dislikedVideoIds.value = dislikedVideoIds.value.filter(
        (id) => id !== track.videoId
      );
      persistStoredJson(DISLIKED_IDS_STORAGE_KEY, dislikedVideoIds.value);
      return;
    }

    dislikedVideoIds.value = [...dislikedVideoIds.value, track.videoId];
    persistStoredJson(DISLIKED_IDS_STORAGE_KEY, dislikedVideoIds.value);

    if (likedIds.value.has(track.videoId)) {
      likedTracks.value = likedTracks.value.filter(
        (t) => t.videoId !== track.videoId
      );
      persistStoredJson(LIKED_TRACKS_STORAGE_KEY, likedTracks.value);
    }

    ytQueue.value = ytQueue.value.filter((t) => t.videoId !== track.videoId);

    if (currentYtTrack.value?.videoId === track.videoId) {
      await nextTrack();
    }
  }

  async function fetchRecommendedPlaylists() {
    isLoadingRecommended.value = true;
    try {
      const mixes = await invoke<YtTrackResult[]>("get_youtube_recommended");
      recommendedPlaylists.value = mixes;
    } catch {
      // Quietly degrade if offline on startup
    } finally {
      isLoadingRecommended.value = false;
    }
  }

  async function syncYouTubeLikedMusic() {
    isSyncingLikes.value = true;
    error.value = null;
    try {
      const remoteTracks = await invoke<YtTrackResult[]>(
        "get_youtube_liked_music"
      );
      const localMap = new Map(likedTracks.value.map((t) => [t.videoId, t]));
      const merged: YtTrackResult[] = [];
      const seen = new Set<string>();

      for (const track of remoteTracks) {
        if (
          !track.videoId ||
          isDisliked(track.videoId) ||
          seen.has(track.videoId)
        ) {
          continue;
        }
        seen.add(track.videoId);
        merged.push({ ...track, category: "single" });
      }

      for (const [vid, localTrack] of localMap.entries()) {
        if (!seen.has(vid) && !isDisliked(vid)) {
          seen.add(vid);
          merged.push(localTrack);
        }
      }

      likedTracks.value = merged;
      persistStoredJson(LIKED_TRACKS_STORAGE_KEY, likedTracks.value);
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to sync YouTube Music Liked Songs");
    } finally {
      isSyncingLikes.value = false;
    }
  }

  async function playLikedSongs(startIndex = 0) {
    const playable = likedTracks.value.filter((t) => !isDisliked(t.videoId));
    const target = playable[startIndex];
    if (!target) return;
    ytQueue.value = playable.slice(startIndex + 1);
    await streamYouTubeTrack(target, false);
  }

  // Multi-room Sonos Zone Groups, Right Drawer (Queue/Lyrics) & Live Lyrics
  const zoneGroups = ref<SonosZoneGroup[]>([]);
  const isLoadingGroups = ref<boolean>(false);
  const rightDrawerMode = ref<RightDrawerMode>("closed");
  const currentLyrics = ref<YtLyricsResult | null>(null);
  const lyricsVideoId = ref<string | null>(null);
  const isLoadingLyrics = ref<boolean>(false);
  const lyricsError = ref<string | null>(null);
  const roomVolumeTimers = new Map<string, ReturnType<typeof setTimeout>>();
  let lastTraySignature = "";

  const activeGroup = computed<SonosZoneGroup | null>(() => {
    if (!selectedIp.value) return null;
    return (
      zoneGroups.value.find((g) =>
        g.members.some((m) => m.ip === selectedIp.value)
      ) ?? null
    );
  });

  function toggleRightDrawer(mode: "queue" | "lyrics") {
    if (rightDrawerMode.value === mode) {
      rightDrawerMode.value = "closed";
      return;
    }
    rightDrawerMode.value = mode;
    if (mode === "lyrics") {
      void fetchLyricsForCurrentTrack();
    }
  }

  async function fetchZoneGroups() {
    const ip = selectedIp.value || devices.value[0]?.ip;
    if (!ip) {
      zoneGroups.value = [];
      return;
    }
    isLoadingGroups.value = true;
    try {
      const groups = await invoke<SonosZoneGroup[]>("get_zone_groups", {
        speakerIp: ip,
      });
      zoneGroups.value = groups;
    } catch {
      // Quietly keep previous zone topology on transient network blip
    } finally {
      isLoadingGroups.value = false;
    }
  }

  async function toggleSpeakerInActiveGroup(
    memberIp: string,
    currentlyInActiveGroup: boolean
  ) {
    const coord = activeGroup.value;
    const coordUuid =
      coord?.coordinatorUuid ||
      devices.value
        .find((d) => d.ip === selectedIp.value)
        ?.udn?.replace(/^uuid:/, "") ||
      "";

    if (!coordUuid) return;
    error.value = null;
    try {
      if (currentlyInActiveGroup) {
        await invoke("leave_speaker_group", { memberIp });
      } else {
        await invoke("join_speaker_group", {
          memberIp,
          coordinatorUuid: coordUuid,
        });
      }
      await fetchZoneGroups();
    } catch (err) {
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to update Sonos speaker group");
    }
  }

  function setRoomVolumeDebounced(ip: string, volume: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(volume)));
    for (const group of zoneGroups.value) {
      for (const member of group.members) {
        if (member.ip === ip) {
          member.volume = clamped;
        }
      }
    }
    if (ip === selectedIp.value && playbackStatus.value) {
      playbackStatus.value.volume = clamped;
    }

    const existing = roomVolumeTimers.get(ip);
    if (existing) clearTimeout(existing);
    const timer = setTimeout(async () => {
      try {
        await invoke("set_volume", { ip, volume: clamped });
      } catch (err) {
        error.value =
          err instanceof Error
            ? err.message
            : String(err || "Failed to adjust room volume");
      }
    }, VOLUME_DEBOUNCE_MS);
    roomVolumeTimers.set(ip, timer);
  }

  async function fetchLyricsForCurrentTrack(force = false) {
    const vid = currentYtTrack.value?.videoId;
    if (!vid || vid.startsWith("album:") || vid.startsWith("playlist:")) {
      currentLyrics.value = null;
      lyricsVideoId.value = null;
      lyricsError.value = "Play a YouTube Music song to view lyrics.";
      return;
    }
    if (!force && lyricsVideoId.value === vid && (currentLyrics.value || lyricsError.value)) {
      return;
    }
    isLoadingLyrics.value = true;
    lyricsError.value = null;
    lyricsVideoId.value = vid;
    try {
      const res = await invoke<YtLyricsResult>("get_youtube_lyrics", {
        videoId: vid,
      });
      if (lyricsVideoId.value === vid) {
        currentLyrics.value = res;
      }
    } catch (err) {
      if (lyricsVideoId.value === vid) {
        currentLyrics.value = null;
        lyricsError.value =
          err instanceof Error
            ? err.message
            : String(err || "Lyrics are not available for this track.");
      }
    } finally {
      if (lyricsVideoId.value === vid) {
        isLoadingLyrics.value = false;
      }
    }
  }

  function syncMacMenuBarTray() {
    const title = playbackStatus.value?.title || "Not Playing";
    const artist = playbackStatus.value?.artist || "";
    const isPlaying = playbackStatus.value?.isPlaying ?? false;
    const rooms = devices.value.map((d) => ({
      ip: d.ip,
      name: d.roomName,
      active: d.ip === selectedIp.value,
    }));
    const sig = JSON.stringify({ title, artist, isPlaying, rooms });
    if (sig === lastTraySignature) return;
    lastTraySignature = sig;
    void invoke("update_tray_state", {
      title,
      artist,
      isPlaying,
      rooms,
    }).catch(() => {
      // Ignore outside Tauri runtime
    });
  }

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
  let seekSettleUntil = 0;
  let consecutiveStreamFailures = 0;
  let stagedNextVideoId: string | null = null;
  let stagingInFlightId: string | null = null;
  let autoplayInFlightPromise: Promise<void> | null = null;

  async function prefetchAndStageNextTrack() {
    const speakerIp = selectedIp.value;
    const first = ytQueue.value[0];
    const second = ytQueue.value[1];

    if (
      speakerIp &&
      first &&
      first.videoId &&
      !first.videoId.startsWith("album:") &&
      !first.videoId.startsWith("playlist:") &&
      stagedNextVideoId !== first.videoId &&
      stagingInFlightId !== first.videoId
    ) {
      stagingInFlightId = first.videoId;
      try {
        await invoke("queue_next_youtube_track", {
          speakerIp,
          videoId: first.videoId,
          title: first.title,
          artist: first.artist,
        });
        stagedNextVideoId = first.videoId;
      } catch {
        // Fallback: still prefetch URL so manual/STOPPED advance is near-instant
        void invoke("prefetch_youtube_track", { videoId: first.videoId }).catch(
          () => {}
        );
      } finally {
        if (stagingInFlightId === first.videoId) {
          stagingInFlightId = null;
        }
      }
    }

    if (
      second &&
      second.videoId &&
      !second.videoId.startsWith("album:") &&
      !second.videoId.startsWith("playlist:")
    ) {
      void invoke("prefetch_youtube_track", { videoId: second.videoId }).catch(
        () => {}
      );
    }
  }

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

  async function checkYtCookiesStatus(browserOverride?: string) {
    const target = (browserOverride ?? ytCookiesBrowser.value).trim();
    isCheckingCookies.value = true;
    try {
      ytCookieStatus.value = await invoke<YtCookieStatus>(
        "check_yt_cookies_status",
        { browser: target }
      );
    } catch (err) {
      ytCookieStatus.value = {
        browser: target,
        status: "error",
        message:
          err instanceof Error
            ? err.message
            : String(err || "Unable to verify browser session"),
      };
    } finally {
      isCheckingCookies.value = false;
    }
  }

  async function setYtCookiesBrowser(browser: string, verify = true) {
    ytCookiesBrowser.value = browser;
    persistStoredJson(COOKIES_BROWSER_STORAGE_KEY, browser);
    try {
      await invoke("set_yt_cookies_browser", { browser });
    } catch {
      // Ignore if backend not ready
    }
    if (verify) {
      await checkYtCookiesStatus(browser);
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
      void fetchZoneGroups();
      syncMacMenuBarTray();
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
        // Detect seamless hardware transition when Sonos auto-advances via SetNextAVTransportURI
        if (
          stagedNextVideoId &&
          !streamingVideoId.value &&
          status.trackUri?.includes(`/stream/${stagedNextVideoId}.mp3`) &&
          currentYtTrack.value?.videoId !== stagedNextVideoId
        ) {
          const nextIdx = ytQueue.value.findIndex(
            (t) => t.videoId === stagedNextVideoId
          );
          const promoted =
            nextIdx !== -1 ? ytQueue.value.splice(nextIdx, 1)[0] : null;
          if (promoted) {
            if (currentYtTrack.value) {
              ytHistory.value.push(currentYtTrack.value);
            }
            currentYtTrack.value = promoted;
            stagedNextVideoId = null;
            ytConfirmedPlaying = true;
            consecutiveStreamFailures = 0;
            ytStreamStartedAt = Date.now();
            seekOffsetSec = 0;
            currentPositionSec.value = parseDurationToSeconds(status.relTime);
            const parsedDur = parseDurationToSeconds(promoted.duration);
            currentDurationSec.value = parsedDur > 0 ? parsedDur : 210;
            if (rightDrawerMode.value === "lyrics") {
              void fetchLyricsForCurrentTrack(true);
            }
            if (autoplayEnabled.value && ytQueue.value.length <= 2) {
              void ensureAutoplayRecommendations(promoted.videoId);
            }
            void prefetchAndStageNextTrack();
          }
        }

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
          if (
            !isScrubbing.value &&
            Date.now() > seekSettleUntil &&
            sonosRel > 0
          ) {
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
        syncMacMenuBarTray();

        // Track completion & stalled-stream detection for automatic queue & autoplay advancement
        if (
          currentYtTrack.value &&
          !streamingVideoId.value &&
          !isControlling.value
        ) {
          const elapsedSinceStart = Date.now() - ytStreamStartedAt;
          const isStopped =
            status.transportState === "STOPPED" ||
            status.transportState === "NO_MEDIA_PRESENT";

          if (status.isPlaying && elapsedSinceStart > 2000) {
            ytConfirmedPlaying = true;
            consecutiveStreamFailures = 0;
          } else if (
            ytConfirmedPlaying &&
            !userPaused &&
            !status.isPlaying &&
            isStopped &&
            elapsedSinceStart > 3500
          ) {
            ytConfirmedPlaying = false;
            if (ytQueue.value.length > 0 || autoplayEnabled.value) {
              void nextTrack(true);
            }
          } else if (
            !ytConfirmedPlaying &&
            !userPaused &&
            !status.isPlaying &&
            isStopped &&
            elapsedSinceStart > 12000 &&
            consecutiveStreamFailures < 3 &&
            (ytQueue.value.length > 0 || autoplayEnabled.value)
          ) {
            // Stream never reached PLAYING (e.g. Sonos rejected or upstream dropped); auto-recover
            consecutiveStreamFailures += 1;
            ytStreamStartedAt = Date.now();
            void nextTrack(true);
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
    const previousTransportState = playbackStatus.value?.transportState ?? "";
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
        await fetchPlaybackStatus();
      } else {
        userPaused = false;
        const wasStopped =
          previousTransportState === "STOPPED" ||
          previousTransportState === "NO_MEDIA_PRESENT";

        let resumedOk = false;
        if (!wasStopped) {
          try {
            await invoke("play", { ip });
            await new Promise((r) => setTimeout(r, 400));
            const check = await invoke<PlaybackStatus>("get_playback_status", {
              ip,
            });
            resumedOk =
              check.isPlaying ||
              check.transportState === "PLAYING" ||
              check.transportState === "TRANSITIONING";
          } catch {
            resumedOk = false;
          }
        }

        // If Sonos dropped the idle HTTP proxy stream after a long pause, re-open it at the saved position
        if (!resumedOk && currentYtTrack.value) {
          const resumeAt = Math.max(0, Math.floor(currentPositionSec.value));
          isControlling.value = false;
          await seekToSeconds(resumeAt);
          return;
        }

        await fetchPlaybackStatus();
      }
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

  async function ensureAutoplayRecommendations(
    seedOverride?: string,
    force = false
  ) {
    if (!force && !autoplayEnabled.value) return;
    if (autoplayInFlightPromise) {
      await autoplayInFlightPromise;
      return;
    }
    if (!force && ytQueue.value.length > 2) return;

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
    autoplayInFlightPromise = (async () => {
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
          if (
            !item.videoId ||
            usedIds.has(item.videoId) ||
            isDisliked(item.videoId)
          ) {
            continue;
          }
          usedIds.add(item.videoId);
          ytQueue.value.push(item);
          added++;
          if (added >= 15) break;
        }
        if (added > 0 && currentYtTrack.value) {
          void prefetchAndStageNextTrack();
        }
      } catch {
        // Ignore transient radio recommendation errors
      } finally {
        isFetchingAutoplay.value = false;
        autoplayInFlightPromise = null;
      }
    })();

    await autoplayInFlightPromise;
  }

  function toggleAutoplay() {
    autoplayEnabled.value = !autoplayEnabled.value;
    if (autoplayEnabled.value && currentYtTrack.value && ytQueue.value.length <= 2) {
      void ensureAutoplayRecommendations(currentYtTrack.value.videoId);
    }
  }

  async function nextTrack(isAutoAdvance = false) {
    if (!isAutoAdvance) {
      consecutiveStreamFailures = 0;
    }

    if (ytQueue.value.length === 0 && currentYtTrack.value) {
      // Wait for in-flight radio recommendations or force-fetch on manual Next click
      if (autoplayEnabled.value || !isAutoAdvance) {
        await ensureAutoplayRecommendations(
          currentYtTrack.value.videoId,
          !isAutoAdvance
        );
      }
    }

    // If we have queued YouTube Music tracks, advance to the next track in our YT Queue
    if (ytQueue.value.length > 0 && selectedIp.value) {
      const nextItem = ytQueue.value.shift();
      if (nextItem) {
        await streamYouTubeTrack(nextItem, false, isAutoAdvance, true);
        return;
      }
    }

    // Do not send raw UPnP Next on a single ad-hoc HTTP YouTube stream (Sonos rejects with 701)
    if (currentYtTrack.value) {
      return;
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
    // Standard player behavior on YouTube tracks: >3s in or no history restarts current track at 0:00
    if (currentYtTrack.value && selectedIp.value) {
      if (currentPositionSec.value > 3 || ytHistory.value.length === 0) {
        await seekToSeconds(0);
        return;
      }
      const prevItem = ytHistory.value.pop();
      if (prevItem) {
        ytQueue.value.unshift(currentYtTrack.value);
        // Pass recordHistory=false so we don't push the current track right back onto ytHistory
        await streamYouTubeTrack(prevItem, false, false, false);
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
      (t) => (!t.category || t.category === "single") && !isDisliked(t.videoId)
    );
    const list =
      singles.length > 0
        ? singles
        : ytResults.value.filter((t) => !isDisliked(t.videoId));
    if (list.length === 0) return;
    const target = list[startIndex];
    if (!target) return;
    ytQueue.value = list.slice(startIndex + 1);
    await streamYouTubeTrack(target, false);
  }

  async function streamYouTubeTrack(
    track: YtTrackResult,
    queueRemaining = true,
    isAutoAdvance = false,
    recordHistory = true
  ) {
    const speakerIp = selectedIp.value;
    if (!speakerIp) {
      error.value = "Select a Sonos speaker in the left sidebar to play audio";
      return;
    }

    if (!isAutoAdvance) {
      consecutiveStreamFailures = 0;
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

        const playable = enriched.filter((t) => !isDisliked(t.videoId));
        const first = playable[0] ?? enriched[0];
        if (!first) {
          throw new Error("No playable tracks found in this album/playlist");
        }
        ytQueue.value = (playable.length > 0 ? playable : enriched).slice(1);
        await streamYouTubeTrack(first, false, false);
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

    if (
      recordHistory &&
      currentYtTrack.value &&
      currentYtTrack.value.videoId !== track.videoId
    ) {
      ytHistory.value.push(currentYtTrack.value);
    }
    currentYtTrack.value = track;
    userPaused = false;
    ytConfirmedPlaying = false;
    stagedNextVideoId = null;
    stagingInFlightId = null;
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
      if (idx !== -1) {
        ytQueue.value = singlesOnly
          .slice(idx + 1)
          .filter((t) => !isDisliked(t.videoId));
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

      // Anchor playback grace timer AFTER Sonos receives SetAVTransportURI + Play
      ytStreamStartedAt = Date.now();
      if (rightDrawerMode.value === "lyrics") {
        void fetchLyricsForCurrentTrack(true);
      }
      syncMacMenuBarTray();
      void prefetchAndStageNextTrack();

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
      consecutiveStreamFailures += 1;
      error.value =
        err instanceof Error
          ? err.message
          : String(err || "Failed to stream YouTube track to Sonos");

      // If a track fails mid-queue/autoplay, skip past it automatically instead of going silent
      if (
        consecutiveStreamFailures <= 3 &&
        (ytQueue.value.length > 0 || autoplayEnabled.value)
      ) {
        setTimeout(() => {
          if (!userPaused && !streamingVideoId.value) {
            void nextTrack(true);
          }
        }, 450);
      }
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
    // Block poll relTime overwrites while Sonos switches to the new ffmpeg -ss stream
    seekSettleUntil = Date.now() + 3500;
    userPaused = false;
    ytConfirmedPlaying = false;
    stagedNextVideoId = null;
    stagingInFlightId = null;
    ytStreamStartedAt = Date.now();
    isScrubbing.value = false;

    if (playbackStatus.value) {
      playbackStatus.value.relTime = formatSecondsToTime(clamped);
      playbackStatus.value.isPlaying = true;
      playbackStatus.value.transportState = "PLAYING";
    }

    try {
      await invoke("seek_track", {
        speakerIp,
        positionSecs: clamped,
        videoId: currentYtTrack.value?.videoId ?? null,
        title: currentYtTrack.value?.title ?? null,
        artist: currentYtTrack.value?.artist ?? null,
      });
      ytStreamStartedAt = Date.now();
      seekSettleUntil = Date.now() + 2500;
      void prefetchAndStageNextTrack();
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
    ytCookieStatus,
    isCheckingCookies,
    checkYtCookiesStatus,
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
    recommendedPlaylists,
    isLoadingRecommended,
    likedTracks,
    dislikedVideoIds,
    isSyncingLikes,
    isDisliked,
    getTrackRating,
    toggleLikeTrack,
    toggleDislikeTrack,
    fetchRecommendedPlaylists,
    syncYouTubeLikedMusic,
    playLikedSongs,
    zoneGroups,
    activeGroup,
    isLoadingGroups,
    rightDrawerMode,
    currentLyrics,
    isLoadingLyrics,
    lyricsError,
    toggleRightDrawer,
    fetchZoneGroups,
    toggleSpeakerInActiveGroup,
    setRoomVolumeDebounced,
    fetchLyricsForCurrentTrack,
    syncMacMenuBarTray,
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
