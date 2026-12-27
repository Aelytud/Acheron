# HTTP API

Base `/api/v1`, conventions as in the Kronos platform docs (camelCase, `{ "items": [] }`, RFC 9457
problems). Types are those of `acheron-core` unless described here. Auth endpoints, access groups
and API tokens follow the platform.

Permission: `media.watch` for everything, plus the one named in the table.

| Method, path | Permission | Result |
| --- | --- | --- |
| GET `/instance` | | `{ name, version, sourcesConfigured, libraryConfigured, catalog, library }`, the last two: what the person sees |
| GET `/status` | `system.read` | `{ aiostreams: { configured, ok, version, error }, library: ScanStatus, playback: { active, maxSessions, maxTranscodes } }` |
| GET `/home` | | `{ heroes: TitleSummary[], rows: HomeRow[] }` |
| GET `/home/rows/{id}` | | `HomeRow` with up to 120 titles; ids of the recommended rows: `picks`, `because:<title id>`, `theme:<name>`, `with:<person>`, `director:<person>` |
| DELETE `/home/continue/{titleId}` | | 204; hides the title in "Continue watching" until it is watched again, history and watched marks stay |
| GET `/catalogs` | | `{ items: CatalogInfo[] }` |
| GET `/catalogs/{id}?genre=&skip=` | | `CatalogPage` |
| GET `/search?q=` | | `{ items: TitleSummary[] }`, titles of the library first |
| GET `/titles/{kind}/{id}` | | `TitleDetail` + `{ inWatchlist, progress: Progress[], next: NextUp?, libraryVideoIds: string[], files: TitleVideo[], opinion: bool?, editable: bool }` |
| GET `/titles/{kind}/{id}/related` | | `{ rows: HomeRow[] }`: other parts of a series of films, similar titles, the same people, the library. "Show all" of a row is `/home/rows/{id}` |
| PUT `/titles/{kind}/{id}/opinion` | | body `{ liked: bool? }`, 204; null takes it back |
| GET `/titles/{kind}/{id}/images/{slot}` | `library.read` | picture of a library title, slot `poster` or `background` |
| GET `/titles/{kind}/{id}/streams?videoId=` | | `{ items: StreamInfo[], errors: string[] }`, library files first |
| POST `/playback` | | body `OpenPlayback`, 201 `PlaybackSession` |
| GET `/playback/{id}` | | `PlaybackSession` |
| DELETE `/playback/{id}` | | 204 |
| POST `/playback/{id}/progress` | | body `{ positionSecs, durationSecs, paused }`, 204; also keeps the session alive |
| GET `/playback/{id}/file` | | media with range support (`direct`) |
| GET `/playback/{id}/hls/{name}` | | playlist and segments |
| GET `/playback/{id}/subtitles/{track}` | | `text/vtt` |
| GET `/people` | | `{ items: Person[], current, max }`; the first one is the account itself. The cookie `acheron_person` names who watches: progress, watchlist, opinions and preferences are per person |
| POST `/people`, PUT `/people/{id}` | | body `{ name, color }`, `Person` |
| DELETE `/people/{id}` | | 204; with everything the person watched and saved |
| GET `/seen` | | `{ items: SeenTitle[] }`: every title of which something was played, once, played last first |
| GET, PUT `/tiers` | | `Tiers`; body `{ titles: { id, tier }[] }` in the order of the list, 204. Only titles of `/seen` can be placed |
| PUT, DELETE `/tiers/share` | | `Tiers` with the id of the link; DELETE ends it for good, 204 |
| GET `/shared-tiers/{id}` | | `{ name, titles: TierTitle[] }` for everyone who is signed in and has the link |
| GET `/watchlist` | | `{ items: WatchlistEntry[] }` |
| PUT `/watchlist/{kind}/{id}` | | `WatchlistEntry` |
| DELETE `/watchlist/{kind}/{id}` | | 204 |
| GET `/history?limit=&cursor=` | | `{ items: Progress[], nextCursor }` |
| PUT `/titles/{kind}/{id}/watched` | | body `{ videoIds: string[], watched: bool }`, 204 |
| PUT `/titles/{kind}/{id}/import` | | body `{ watchlist?: bool, videos?: ImportVideo[] }`, `{ saved, kept, unknown }`; progress of another app, what is newer here stays |
| DELETE `/history/{titleId}?videoId=` | | 204 |
| GET, PUT `/preferences` | | `Preferences` |
| GET `/library/files?state=all,matched,unmatched` | `library.read` | `{ items: LibraryFile[] }` |
| GET `/library/folders` | `rbac.read` | `{ items: { folder, files, groups }[] }`: the folders, the directories in them, and the groups they are shared with |
| PUT `/library/folders` | `rbac.manage` | body `{ folder, groups }`, 204. Someone in such a group needs no permission: they see and play the videos of the folder, without catalog and streams |
| PUT `/library/files/{id}/match` | `library.manage` | body `FileMatch`, `LibraryFile` |
| GET `/library/files/{id}/frame?at=&slot=` | `library.manage` | JPEG of the video at a second, cut for the slot |
| GET `/library/files/{id}/scenes/{place}` | `library.read` | JPEG of a scene, see `TitleVideo.scenes` |
| GET `/library/titles/{kind}/{id}` | `library.manage` | `{ original: TitleDetail, edit: TitleEdit, poster, background: original, automatic or chosen, files: { id, name, durationSecs }[] }` |
| PUT `/library/titles/{kind}/{id}` | `library.manage` | body `TitleEdit`, 204; empty fields keep the original |
| PUT `/library/titles/{kind}/{id}/images/{slot}` | `library.manage` | body JPEG, PNG or WebP up to `server.body_limit_bytes`, 204 |
| POST `/library/titles/{kind}/{id}/images/{slot}/frame` | `library.manage` | body `{ fileId, atSecs }`, 204 |
| DELETE `/library/titles/{kind}/{id}/images/{slot}` | `library.manage` | 204; back to the picture of the catalog or an automatic one |
| GET `/library/scan` | `library.read` | `ScanStatus` |
| POST `/library/scan` | `library.manage` | 202 |
| GET, POST `/tokens`, DELETE `/tokens/{id}` | | API tokens of the user, JSON of the kit's `ApiTokenManager`: `{ tokens: [] }`, `{ token, record }` |

```ts
type HomeRow = {
  id: string;            // continue, watchlist, library, or the catalog id
  note: string | null;   // why the row is here
  title: string;         // "Continue watching", "Popular movies", ...
  style: 'poster' | 'progress';
  catalogId: string | null;       // set = "Show all" is possible
  items: TitleSummary[];          // style poster
  progress: Progress[];           // style progress
};
type TitleVideo = {               // `files` of a title: what the library has of it
  id: string;                     // library file
  videoId: string;
  name: string; folder: string;
  sizeBytes: number; durationSecs: number | null;
  resolution: string | null; videoCodec: string | null; audioLanguages: string[];
  modifiedAt: string; addedAt: string;
  scenes: Scene[];                // chapters or good places, empty until the server looked for them
};
type Scene = { atSecs: number; title: string | null; picture: string };
type NextUp = { videoId: string; season: number | null; episode: number | null; positionSecs: number };
type OpenPlayback = {
  kind: 'movie' | 'series';
  titleId: string;
  videoId: string;
  streamId: string | null;        // null = the server picks: library, then bingeGroup, then the first
  bingeGroup: string | null;
  startSecs: number | null;       // null = resume
  audioIndex: number | null;
  maxHeight: number | null;       // null = preference
  capabilities: ClientCapabilities;
};
type PlaybackSession = SessionInfo & {
  startSecs: number;              // title second to begin at, resume resolved; >= offsetSecs
  url: string;                    // /api/v1/playback/{id}/file or .../hls/index.m3u8
  stream: StreamInfo;
  title: { id: string; kind: string; name: string; episodeName: string | null;
           season: number | null; episode: number | null; videoId: string;
           poster: string | null; background: string | null };
  nextEpisode: Episode | null;
};
```

A stream of an unmatched library file has the title id `local:<file id>`; title, streams and playback
work with it like with any other title.

`FileMatch` with `automatic: true` undoes a match set by hand and matches the file by its name again.

Error codes besides the platform ones: `stream_expired` (404, list the streams again),
`no_streams` (404), `too_many_sessions` (503), `source_unplayable` (502).
