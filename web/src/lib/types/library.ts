import type { MediaKind, TitleDetail } from './media.js';

export interface LibraryFile {
  id: string;
  /** Name of the configured folder. */
  folder: string;
  /** Relative to the folder. */
  path: string;
  sizeBytes: number;
  modifiedAt: string;
  addedAt: string;
  durationSecs: number | null;
  resolution: string | null;
  videoCodec: string | null;
  audioLanguages: string[];
  /** What the file name says. */
  parsedName: string;
  parsedYear: number | null;
  kind: MediaKind;
  season: number | null;
  episode: number | null;
  /** null while unmatched. */
  titleId: string | null;
  titleName: string | null;
  titlePoster: string | null;
  /** Set by a person: a scan never changes the match again. */
  matchLocked: boolean;
}

export type LibraryFilter = 'all' | 'matched' | 'unmatched';

export interface ScanStatus {
  running: boolean;
  startedAt: string | null;
  finishedAt: string | null;
  filesSeen: number;
  filesTotal: number | null;
  added: number;
  removed: number;
  unmatched: number;
  errors: string[];
}

export interface FileMatch {
  kind: MediaKind;
  /** null removes the match. */
  titleId: string | null;
  season: number | null;
  episode: number | null;
  /** Undoes a match set by hand: matched by the file name again, the other fields are ignored. */
  automatic?: boolean;
}

/** What a person changed about a title; null and empty keep the original. */
export interface TitleEdit {
  name: string | null;
  year: string | null;
  description: string | null;
  rating: number | null;
  runtime: string | null;
  country: string | null;
  genres: string[];
  cast: string[];
  directors: string[];
}

export type ImageSlot = 'poster' | 'background';
/** `automatic`: taken out of the video by a scan. */
export type PictureState = 'original' | 'automatic' | 'chosen';

export interface TitleFile {
  id: string;
  name: string;
  durationSecs: number | null;
}

export interface LibraryTitle {
  /** Without the edit. */
  original: TitleDetail;
  edit: TitleEdit;
  poster: PictureState;
  background: PictureState;
  files: TitleFile[];
}

export interface SharedFolder {
  folder: string;
  files: number;
  groups: string[];
}
