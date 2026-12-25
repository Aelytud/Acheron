# Architecture

Acheron is one Rust binary with the API and the playback, plus a SvelteKit SPA. Platform concerns
(HTTP stack, sign-in, access groups, config loading, telemetry, error format, database pool) come
from the shared Kronos crates; see
[KronosUI/docs/platform](https://github.com/Aelytud/KronosUI/tree/main/docs/platform).

```text
             ┌──────────── ingress (same host) ─────────────┐
   browser ──┤  /api/*  → acheron (server :8080)            │
             │  /*      → acheron-web (nginx :8080, SPA)    │
             └──────────────────────────────────────────────┘
   acheron ──► AIOStreams         sources of a title
           ──► metadata addons    catalogs, titles, episodes
           ──► media hosts        the video itself, through ffmpeg or the relay
           ──► /media (read only) library
           ──► Seafile            library, its files through ffmpeg or the relay
           ──► PostgreSQL         progress, watchlist, preferences, library matches, tokens
   Prometheus ──► acheron :9090 /metrics, kubelet ──► :9090 /healthz /readyz
```

## Crates

| Crate | Responsibility |
| --- | --- |
| `acheron-core` | `Config` with validation, domain types, permissions, the traits below |
| `acheron-sources` | AIOStreams client (`StreamSource`), Stremio addons (`Metadata`) |
| `acheron-playback` | Playback sessions, ffmpeg and ffprobe, relay of unchanged files (`Player`) |
| `acheron-library` | Scan of the folders and of Seafile, file names, matching (`Library`) |
| `acheron-db` | `Store` in memory and in PostgreSQL |
| `acheron-server` | `/api/v1` routes, picks the source, maps errors |
| `acheron-cli` | `acheron` binary: puts the parts together, subcommands |

The crates know each other only through the traits in `acheron-core/src/ports.rs`. Sources, library,
playback and store can be tested on their own.

## From the click to the picture

1. The title page loads the title from the metadata addons, with progress and the episodes that are
   in the library.
2. Play sends `POST /api/v1/playback` with the video id and what the browser can decode, measured in
   the browser. Without a chosen source the server picks one: a library file, then a source of the
   same kind as last time, then the first of AIOStreams.
3. The server looks up the address of the source, reads the file with ffprobe and chooses the mode.
4. The answer contains the address of the session (`/api/v1/playback/{id}/...`), audio tracks,
   subtitles, chapters and the next episode.
5. The browser reports the position regularly. That saves the progress and keeps the session alive.
   Without a sign of life it ends after `playback.idle_timeout_secs`, ffmpeg stops and its segments
   are deleted.

### Playback modes

| Mode | When | What happens | Load |
| --- | --- | --- | --- |
| `direct` | The browser can play the file as it is | Bytes are passed on, with range requests | very low |
| `remux` | The browser can decode the picture, but not the container or the sound, or another audio track is wanted | HLS, picture copied, sound converted if needed | low |
| `transcode` | The browser cannot decode the picture, or the height is limited | HLS, picture converted to H.264, HDR to SDR | several cores |

An HLS session starts at the position where playback begins. Seeking outside the part that is
already there opens a new session at the new position; `offsetSecs` tells the player where second 0
of the media is in the title.

## Recommendations

`acheron-server/src/recommend` builds the rows of the home page from its own data; nothing about a
person is sent anywhere.

1. **Pool.** In the background the first pages of every catalog and genre are loaded, some thousand
   titles, and again after `metadata.cache_secs`.
2. **Features.** Every title becomes a vector: genres and their pairs, some 35 ideas found in the
   text (time travel, heist, court), rarer words, directors, cast, origin with anime of its own,
   era, length. Rare features count more.
3. **Taste.** Finished films, episodes seen, the watchlist and "Like" count for a title; what was
   given up, removed from "Continue watching" or marked "Not for me" counts against it. Recent things
   count more. Similar titles form up to six interests.
4. **Rows.** Titles are scored by the closest interest, rating, popularity and a little chance that
   changes daily. Titles too similar to their neighbours move back, and none appears twice.
   There are rows for single titles ("Because you watched"), for people, and about 40 themes, the
   ones closest to the taste first and every fourth from further away.

More anime comes from an addon such as Kitsu in `metadata.addons` or in the AIOStreams config.

## Titles of the library

What people add to a library title (name, texts, people, pictures) is stored next to the match and
laid over the data of the catalog. A scan never changes it.

Titles without a poster get their pictures out of the video. After a scan the server looks at up to
three pictures of each chapter, or of eight equal parts if there are no chapters. Black bars that all
of them share are cut off. A picture counts more if it is sharp, bright enough, rich in contrast and
shows a face. The best ones become background, poster and scenes. Faces are found with the decision
trees of [pico](https://github.com/nenadmarkus/pico) (MIT), which are part of the program. The place
to look at is part of the address of a picture (`focus=60-20`, percent from the left and the top), so
that a page can cut the picture without cutting off a head.

`title_images.revision` says which version of this search took a picture. Pictures of an older
version are taken again once, after the first scan. A picture that a person chose is never replaced.

## Why addresses stay on the server

The address of a source usually contains the credentials of the debrid or usenet account, or gives
access to the file without any login. The browser therefore only gets an opaque stream id and the
address of its own session. All video passes through Acheron:

- Nobody can copy an account out of the browser, and addresses are not logged or shown in errors.
- The service sees one address, that of the server, no matter who is watching from where.
- A session belongs to the person who opened it. For everyone else it does not exist.
- The price is bandwidth: every stream uses the connection of the server in both directions.

## What the browser loads from elsewhere

- Posters, backgrounds and logos of the catalog come from the address in the catalog data, usually
  `images.metahub.space`. Wide screens take the `large` background of the same host. The logo is
  read once more with CORS to measure whether it stands out from the page.
- A trailer opens `www.youtube-nocookie.com` in a frame, only after a click on Trailer. The content
  security policy allows frames from this address alone.

## Storage

Without `database.url` everything is kept in memory and lost on restart, which is meant for
development. With PostgreSQL the migrations run at startup. Media files are only read; what Acheron
knows about them, including corrected matches, is in the database.

## Permissions

| Permission | Allows |
| --- | --- |
| `media.watch` | Browse, play, watchlist |
| `library.read` | See and play the files on the server |
| `library.manage` | Start scans, correct matches |
| `system.read` | State of sources, scans and playback |
| `rbac.read`, `rbac.manage` | See and change access groups |

Members of `grp-acheron-access` start with `media.watch`: the catalog, not the files on the server.
Those need `library.read`, which the group `grp-acheron-seafile` has. Members of
`grp-acheron-admin` may do everything.

## Limits

- **One replica.** Sessions are ffmpeg processes with files on a local volume. A second replica would
  not know them. An update interrupts running playback.
- **Picture conversion in software.** Conversions use the CPU, one 1080p stream needs several cores.
  `playback.max_transcodes` limits them. There is no GPU support.
- **Bitmap subtitles.** Subtitles are delivered as text (WebVTT). PGS and VobSub are pictures and are
  not offered.
- **Styled subtitles** (ASS) lose their fonts and positions for the same reason.
- **amd64 only**, like the other Kronos images.

## HTTP API

[api.md](api.md). Sign-in endpoints and the error format:
[KronosUI/docs/platform/api.md](https://github.com/Aelytud/KronosUI/blob/main/docs/platform/api.md).
