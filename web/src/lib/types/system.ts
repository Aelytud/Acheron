import type { ScanStatus } from './library.js';

export interface Instance {
  name: string;
  version: string;
  sourcesConfigured: boolean;
  libraryConfigured: boolean;
}

export interface SystemStatus {
  aiostreams: { configured: boolean; ok: boolean; version: string | null; error: string | null };
  library: ScanStatus;
  playback: { active: number; maxSessions: number; maxTranscodes: number };
}

export interface Preferences {
  /** ISO 639-1 codes, most wanted first. */
  audioLanguages: string[];
  subtitleLanguages: string[];
  /** Show subtitles even if the audio is in a wanted language. */
  subtitlesAlways: boolean;
  autoplayNext: boolean;
  /** null = no limit. */
  maxHeight: number | null;
}
