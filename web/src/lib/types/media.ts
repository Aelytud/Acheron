export type MediaKind = 'movie' | 'series';

export interface TitleSummary {
  /** Id of the metadata addon, or `local:<file id>` for an unmatched library file. */
  id: string;
  kind: MediaKind;
  name: string;
  poster: string | null;
  background: string | null;
  logo: string | null;
  description: string | null;
  /** `2011` or `2011-2019`. */
  year: string | null;
  rating: number | null;
  genres: string[];
}

export interface Episode {
  videoId: string;
  /** 0 = specials. */
  season: number;
  episode: number;
  name: string;
  overview: string | null;
  thumbnail: string | null;
  releasedAt: string | null;
}

export interface TitleDetail extends TitleSummary {
  runtime: string | null;
  cast: string[];
  directors: string[];
  writers: string[];
  country: string | null;
  awards: string | null;
  releasedAt: string | null;
  /** YouTube id. */
  trailer: string | null;
  /** Empty for movies; ordered by season, specials last. */
  episodes: Episode[];
}

export interface NextUp {
  videoId: string;
  season: number | null;
  episode: number | null;
  positionSecs: number;
}

/** `GET /titles/{kind}/{id}`: the title and what the signed-in person did with it. */
export interface TitlePage extends TitleDetail {
  inWatchlist: boolean;
  progress: Progress[];
  next: NextUp | null;
  libraryVideoIds: string[];
  /** Files of the library, only for people who may see it. */
  files: TitleVideo[];
  /** Liked, not for me, or nothing said. */
  opinion: boolean | null;
  /** The person may change name, texts and pictures of this title. */
  editable: boolean;
}

export interface TitleVideo {
  id: string;
  videoId: string;
  name: string;
  folder: string;
  sizeBytes: number;
  durationSecs: number | null;
  resolution: string | null;
  videoCodec: string | null;
  audioLanguages: string[];
  modifiedAt: string;
  addedAt: string;
  /** Chapters, or good places of the video; empty until the server looked for them. */
  scenes: Scene[];
}

export interface Scene {
  atSecs: number;
  title: string | null;
  picture: string;
}

export interface CatalogInfo {
  id: string;
  kind: MediaKind;
  name: string;
  genres: string[];
  genreRequired: boolean;
  searchable: boolean;
  paged: boolean;
}

export interface CatalogPage {
  items: TitleSummary[];
  nextSkip: number | null;
}

export interface HomeRow {
  /** `continue`, `watchlist`, `library`, a catalog id, or a recommended row (see `isRecommended`). */
  id: string;
  title: string;
  /** Why the row is here. */
  note: string | null;
  style: 'poster' | 'progress';
  catalogId: string | null;
  items: TitleSummary[];
  progress: Progress[];
}

export interface Home {
  /** Turned through by the banner, most popular first. */
  heroes: TitleSummary[];
  rows: HomeRow[];
}

export interface Progress {
  titleId: string;
  kind: MediaKind;
  /** Equal to `titleId` for movies. */
  videoId: string;
  season: number | null;
  episode: number | null;
  name: string;
  episodeName: string | null;
  poster: string | null;
  background: string | null;
  positionSecs: number;
  durationSecs: number;
  watched: boolean;
  bingeGroup: string | null;
  updatedAt: string;
}

export interface WatchlistEntry {
  title: TitleSummary;
  addedAt: string;
}

export interface HistoryPage {
  items: Progress[];
  nextCursor: string | null;
}
