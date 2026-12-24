import type { Episode, MediaKind } from './media.js';

export interface StreamInfo {
  id: string;
  origin: 'library' | 'remote';
  filename: string | null;
  /** `2160p`, `1080p`, ... */
  resolution: string | null;
  quality: string | null;
  encode: string | null;
  visualTags: string[];
  audioTags: string[];
  languages: string[];
  sizeBytes: number | null;
  addon: string | null;
  service: string | null;
  /** Ready at the service, starts at once. */
  cached: boolean | null;
  bingeGroup: string | null;
}

export interface StreamList {
  items: StreamInfo[];
  /** Messages of addons that failed. */
  errors: string[];
}

/** What this browser can decode, in ffmpeg codec names. */
export interface ClientCapabilities {
  videoCodecs: string[];
  audioCodecs: string[];
  hdr: boolean;
  maxHeight: number | null;
}

export interface OpenPlayback {
  kind: MediaKind;
  titleId: string;
  videoId: string;
  /** null = the server picks: library, then bingeGroup, then the first. */
  streamId: string | null;
  bingeGroup: string | null;
  /** null = resume. */
  startSecs: number | null;
  audioIndex: number | null;
  /** null = the limit from the preferences. */
  maxHeight: number | null;
  capabilities: ClientCapabilities;
}

export interface AudioTrack {
  index: number;
  language: string | null;
  label: string;
  codec: string;
  channels: number;
  default: boolean;
}

export interface SubtitleTrack {
  id: number;
  language: string | null;
  label: string;
  forced: boolean;
}

export interface Chapter {
  title: string | null;
  startSecs: number;
  endSecs: number;
}

export interface PlaybackSession {
  id: string;
  mode: 'direct' | 'remux' | 'transcode';
  durationSecs: number | null;
  /** Title second that is second 0 of the media element; 0 for `direct`. */
  offsetSecs: number;
  /** Title second to begin at, never before `offsetSecs`. */
  startSecs: number;
  videoCodec: string | null;
  width: number | null;
  height: number | null;
  hdr: boolean;
  audioIndex: number | null;
  audioTracks: AudioTrack[];
  subtitles: SubtitleTrack[];
  chapters: Chapter[];
  createdAt: string;
  url: string;
  stream: StreamInfo;
  title: {
    id: string;
    kind: MediaKind;
    name: string;
    episodeName: string | null;
    season: number | null;
    episode: number | null;
    videoId: string;
    poster: string | null;
    background: string | null;
  };
  nextEpisode: Episode | null;
}

export interface PlaybackProgress {
  positionSecs: number;
  durationSecs: number;
  paused: boolean;
}
