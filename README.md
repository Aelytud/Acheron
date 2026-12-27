# Acheron

Self-hosted streaming app: browse films and series, play them in the browser, and use downloaded
media the same way.

## Features

- Start page with continue watching, watchlist, library and catalogs; search over all of them.
- Recommendations made on the server from what a person watched and liked: "Because you watched", picks and
  about 40 themed rows such as anime or futuristic worlds.
- Titles of the library get pictures out of their video; name, texts, people and pictures can be changed.
- Sources come from an [AIOStreams](https://github.com/Viren070/AIOStreams) instance, which keeps
  the accounts, filters and sorting.
- Media in mounted folders and in a Seafile library is a library: matched to titles, listed first when a title is
  played, never changed.
- Playback in the browser: files are passed on unchanged where possible, otherwise repackaged or
  converted with ffmpeg. Audio tracks, subtitles, chapters, next episode.
- Progress, history, watchlist and preferences per person, up to six people behind one account.
- Statistics in the player (key I): network speed, amount loaded, buffer, picture and sound.
- Import of a Stremio or Nuvio account (library, places, watched films and episodes), of the viewing history of Netflix, Prime Video, AniWorld and SerienStream, and of any other list as CSV or JSON.
- Folders of the library can be shared with a group that sees nothing else.
- Sign-in with Authentik (OIDC or proxy outpost) or local accounts, access groups, API tokens.

## Architecture

Built on the [Kronos platform](https://github.com/Aelytud/KronosUI/tree/main/docs/platform):
Rust (axum) with the shared `kronos-*` crates, SvelteKit SPA with `@aelytud/kronos-ui`.
Details in [docs/architecture.md](docs/architecture.md).

```text
crates/acheron-core      config, types, traits between the crates
crates/acheron-sources   AIOStreams client, metadata addons
crates/acheron-playback  playback sessions, ffmpeg and ffprobe
crates/acheron-library   scan and matching of the media folders
crates/acheron-db        store: memory or PostgreSQL
crates/acheron-server    /api/v1 routes
crates/acheron-cli       the `acheron` binary
web/                     SvelteKit SPA
deploy/charts/acheron    Helm chart
examples/                acheron*.yaml
```

## Quick start

Needs ffmpeg and ffprobe in the `PATH`.

```bash
cargo run --bin acheron -- serve --config examples/acheron.dev.yaml   # API :8080, admin :9090
(cd web && npm install && npm run dev)                                # http://localhost:5173
```

This keeps everything in memory and has no sources. How to add AIOStreams, media and PostgreSQL:
[docs/development.md](docs/development.md).

## Configuration

One file, `acheron.yaml` (snake_case, schema in [docs/acheron.schema.json](docs/acheron.schema.json)),
secrets via `ACHERON_<SECTION>__<KEY>` environment variables. See
[docs/configuration.md](docs/configuration.md) and the
[platform rules](https://github.com/Aelytud/KronosUI/blob/main/docs/platform/configuration.md).

## Deployment

Helm chart `oci://ghcr.io/aelytud/charts/acheron`; images `ghcr.io/aelytud/acheron` and
`ghcr.io/aelytud/acheron-web`, amd64. See [docs/deployment.md](docs/deployment.md).

## Documentation

- [Architecture](docs/architecture.md): crates, data flow, playback modes, limits
- [Configuration](docs/configuration.md): `acheron.yaml`, AIOStreams account, naming library files
- [Deployment](docs/deployment.md): Helm, media, database, Authentik
- [Development](docs/development.md): local setup, checks
- [HTTP API](docs/api.md)

## License

[PolyForm Noncommercial 1.0.0](LICENSE): free to use, not for commercial purposes. The server image also contains ffmpeg and ffprobe as separate programs under the GPL
(build: [wader/static-ffmpeg](https://github.com/wader/static-ffmpeg)).
