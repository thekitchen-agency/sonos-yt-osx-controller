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

export interface YtTrackResult {
  videoId: string;
  title: string;
  artist: string;
  duration: string;
  thumbnailUrl: string | null;
  category?: YtResultCategory;
  playlistId?: string | null;
}

export type ActiveTab = "now-playing" | "favorites" | "youtube";
