# Configuration

Acheron reads one YAML file, `acheron.yaml`. The location comes from `--config` or
`ACHERON_CONFIG` (the Helm chart sets `/etc/acheron/acheron.yaml`). The JSON Schema is
[`acheron.schema.json`](acheron.schema.json).

The platform sections `server`, `auth`, `telemetry` and `database`, the environment overrides
(`ACHERON_<SECTION>__<KEY>`) and the validation rules are shared by every Kronos app:
[KronosUI/docs/platform/configuration.md](https://github.com/Aelytud/KronosUI/blob/main/docs/platform/configuration.md),
[authentication.md](https://github.com/Aelytud/KronosUI/blob/main/docs/platform/authentication.md).

```bash
acheron validate-config --config examples/acheron.yaml
acheron schema --output docs/acheron.schema.json
printf '%s' 'a-password' | acheron hash-password          # for auth.local.users
```

## Examples

| File | Use |
| --- | --- |
| [`examples/acheron.yaml`](../examples/acheron.yaml) | Production: Authentik OIDC, AIOStreams, library |
| [`examples/acheron.forward-auth.yaml`](../examples/acheron.forward-auth.yaml) | Behind the Authentik proxy outpost |
| [`examples/acheron.dev.yaml`](../examples/acheron.dev.yaml) | Local development without an identity provider |

## Secrets (environment only)

| Variable | When |
| --- | --- |
| `ACHERON_AUTH__SESSION__SECRET` | OIDC or local accounts (at least 32 characters, `openssl rand -base64 48`) |
| `ACHERON_AUTH__OIDC__CLIENT_SECRET` | OIDC with a confidential client |
| `ACHERON_AUTH__FORWARD_AUTH__SHARED_SECRET` | optional, additional check for the proxy outpost |
| `ACHERON_AIOSTREAMS__PASSWORD` | `aiostreams.url` is set |
| `ACHERON_SEAFILE__TOKEN` | `seafile.url` is set |
| `ACHERON_DATABASE__URL` | optional; without it everything is lost on restart |

## `aiostreams`

| Key | Default | Meaning |
| --- | --- | --- |
| `url` | none | Address of the instance as the server reaches it. Without it only the library can be played |
| `uuid` | empty | UUID of the AIOStreams configuration, required with `url` |
| `password` | empty | Password of that configuration, required with `url`. Set it through the environment |
| `timeout_secs` | `25` | Limit for a search. `server.request_timeout_secs` must be at least 25 seconds longer, so set it to 60 |
| `cache_secs` | `900` | How long a list of sources is reused |
| `use_catalogs` | `true` | Also offer the catalogs of the AIOStreams configuration |

### UUID and password

AIOStreams stores a configuration under a UUID and protects it with a password you choose. Acheron
uses both to search, as described in the AIOStreams documentation of the search API.

1. Open AIOStreams (`https://aiostreams.example.com/stremio/configure`), add services and addons, set
   filters and sorting. The order of the results is the order in Acheron.
2. On the page **Save & Install** enter a password and create the configuration. The page then shows
   **Your UUID**.
3. Put the UUID in `aiostreams.uuid` and the password in `ACHERON_AIOSTREAMS__PASSWORD`.

The accounts for the AIOStreams dashboard (`AIOSTREAMS_AUTH`, single sign-on) do not work here. The
long text in the addon address (`/stremio/<uuid>/<text>/manifest.json`) is the same password in
encrypted form: treat such an address like a password.

Test from where Acheron runs; curl asks for the password:

```bash
curl -u <uuid> "http://aiostreams.example.com/api/v1/search?type=movie&id=tt0111161"
```

A separate configuration for Acheron is a good idea, because apps on a TV can play formats that a
browser cannot. Preferring H.264 or HEVC, 1080p and AAC, AC3 or EAC3 sound saves conversions.

AIOStreams builds addresses of its own proxy and its usenet engine from its `BASE_URL`. If you use
them, Acheron must be able to reach that address, too, not only `aiostreams.url`.

## `metadata`

| Key | Default | Meaning |
| --- | --- | --- |
| `addons` | Cinemeta | Manifest addresses of Stremio addons with catalogs and title data, asked in this order. Each ends in `/manifest.json` |
| `timeout_secs` | `10` | Limit for one request |
| `cache_secs` | `21600` | How long catalogs and titles are reused (6 hours) |
| `recommendations` | `true` | Load the first pages of every catalog and genre in the background, for the personal and themed rows of the home page |

Setting `addons` replaces the default. Keep `https://v3-cinemeta.strem.io/manifest.json` in the list
unless another addon knows the same titles.

## `library`

| Key | Default | Meaning |
| --- | --- | --- |
| `folders` | none | List of `name` (shown in the app, unique) and `path` (absolute). Acheron only reads them |
| `scan_interval_minutes` | `60` | Time between two scans, also of Seafile, `0` = only by hand |

### Naming files

Title, year, season and episode are read from the file name. These names are matched reliably:

```text
/media/movies/The Third Man (1949)/The Third Man (1949).mkv
/media/series/Dark/Season 01/Dark S01E01.mkv
/media/series/Dark/Season 01/Dark.S01E02.1080p.WEB-DL.x265.mkv
```

- Films: name and year. The year separates films with the same name.
- Series: name and `S01E01`. Specials are season 0 (`S00E01`).
- German names work too (`Der.Pate.1972.German.1080p.BluRay.mkv`, `Staffel 1/Folge 3`). A film with
  a name the metadata addon only knows in English needs the year.
- An IMDb id in the name decides at once: `Der Pate (1972) {imdb-tt0068646}.mkv`.
- Samples, hidden files and unfinished downloads are skipped, trailers and other extras if they lie next to their movie.

A file that a scan no longer finds is hidden, not deleted: when it reappears, also under another
name or in another folder, it has its match and its progress again. Only after 14 days is it removed
from the library, and only if its folder can be read completely. So a disk that is not mounted costs
nothing. The library page reports subfolders that are suddenly empty and links without a target.

Files that are not matched can still be played. Someone with the permission `library.manage` can
set the title on the library page; a scan does not change that match again until it is set back to
automatic.

## `seafile`

One library of a [Seafile](https://www.seafile.com) server (13 or newer) as part of the library.
Its files are found, named and matched like those of a folder and played from Seafile directly.

| Key | Default | Meaning |
| --- | --- | --- |
| `url` | none | Address of Seafile as the server reaches it |
| `token` | empty | API token of the library, required with `url`. Secret: `ACHERON_SEAFILE__TOKEN` |
| `name` | `Seafile` | Shown in the app. Changing it later makes all files new ones |

Create the token in Seafile in the menu of the library under **Advanced → API Token** with the
permission **Read-Only**. It gives access to this library only. Encrypted libraries cannot be read.

## `playback`

| Key | Default | Meaning |
| --- | --- | --- |
| `ffmpeg`, `ffprobe` | `ffmpeg`, `ffprobe` | Programs, by name from the `PATH` or as a path |
| `cache_dir` | `/tmp/acheron` | Segments of running sessions. **Emptied at startup**, so give it a folder of its own. The chart sets `/cache` |
| `max_sessions` | `12` | Sessions at the same time |
| `max_transcodes` | `2` | Of these, sessions that convert the picture. Rule of thumb: one per four CPU cores |
| `idle_timeout_secs` | `90` | A session without a sign of life ends after this time, at least 30 |
| `transcode_preset` | `veryfast` | x264 preset: `ultrafast`, `superfast`, `veryfast`, `faster`, `fast`, `medium`. Slower means a better picture and more CPU |
| `transcode_max_height` | `1080` | Largest height of a converted picture, 240 to 2160 |

## `rbac`

| Key | Default | Meaning |
| --- | --- | --- |
| `group_prefix` | `grp-acheron-` | Groups of the identity provider that belong to Acheron |
| `admin_groups` | `[grp-acheron-admin]` | Groups that may do everything |
| `default_access_group` | `grp-acheron-access` | Group that is created with the permission to watch. The files on the server need `library.read`, see [Permissions](architecture.md#permissions) |
| `default_admin_group` | `grp-acheron-admin` | Group that is created with all permissions |
