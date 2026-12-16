export interface SonosDevice {
  ip: string;
  friendlyName: string;
  roomName: string;
  modelName: string;
  udn: string;
  location: string;
}

export interface PlaybackStatus {
  ip: string;
  transportState: string;
  isPlaying: boolean;
  title: string;
  artist: string;
  album: string;
  albumArtUri: string | null;
  trackUri: string;
  duration: string;
  relTime: string;
  volume: number;
}

export interface SonosFavoriteItem {
  id: string;
  title: string;
  description: string;
  albumArtUri: string | null;
  uri: string;
  metadata: string;
}

export type YtResultCategory = "single" | "album" | "playlist";

export type TrackRating = "LIKE" | "DISLIKE" | "NONE";

export interface YtTrackResult {
  videoId: string;
  title: string;
  artist: string;
  duration: string;
  thumbnailUrl: string | null;
  category?: YtResultCategory;
  playlistId?: string | null;
}

export interface SonosZoneMember {
  uuid: string;
  ip: string;
  roomName: string;
  isCoordinator: boolean;
  volume: number;
}

export interface SonosZoneGroup {
  coordinatorUuid: string;
  coordinatorIp: string;
  coordinatorName: string;
  members: SonosZoneMember[];
}

export interface YtLyricsResult {
  lyrics: string;
  source: string | null;
}

export type CookieCheckState =
  | "valid"
  | "not_signed_in"
  | "permission_error"
  | "not_installed"
  | "unconfigured"
  | "error";

export interface YtCookieStatus {
  browser: string;
  status: CookieCheckState;
  message: string;
}

export type ActiveTab = "youtube" | "liked" | "favorites";

export type RightDrawerMode = "closed" | "queue" | "lyrics";
