import type { ScanStatus } from './library.js';

export interface Instance {
  name: string;
  version: string;
  sourcesConfigured: boolean;
  libraryConfigured: boolean;
  /** What the person sees. */
  catalog: boolean;
  library: boolean;
}

export interface SystemStatus {
  aiostreams: { configured: boolean; ok: boolean; version: string | null; error: string | null };
  library: ScanStatus;
  playback: { active: number; maxSessions: number; maxTranscodes: number };
}

/** With what `auto` stands for. */
export interface OwnPreferences extends Preferences {
  accountLanguage: string;
}

export interface Preferences {
  /** ISO 639-1 codes, most wanted first; `auto` is the language of the account. */
  audioLanguages: string[];
  /** Empty = the same as for the audio. */
  subtitleLanguages: string[];
  /** When subtitles start by themselves: never, if the audio is in none of the languages, always. */
  subtitles: 'off' | 'foreign' | 'always';
  autoplayNext: boolean;
  /** null = no limit. */
  maxHeight: number | null;
}
