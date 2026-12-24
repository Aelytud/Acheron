# Development

Requirements: the Rust toolchain from `rust-toolchain.toml` (rustup installs it), Node 24, ffmpeg and
ffprobe with libx264 and zscale in the `PATH`: version 6.1 or newer, tested with 6.1.1 and the 9.1 of the
image. The Kronos crates and `@aelytud/kronos-ui` come from the
KronosUI release. Changes to the platform itself: see KronosUI `docs/platform/delivery.md` (local path
dependencies, never committed).

```bash
cargo run --bin acheron -- serve --config examples/acheron.dev.yaml   # API :8080, admin :9090
(cd web && npm install && npm run dev)                                # http://localhost:5173
```

`acheron.dev.yaml` enables `auth.dev`: every request is the admin `alex`. The Vite dev server passes
`/api` on to `127.0.0.1:8080`. Data is kept in memory.

Optional parts, as comments in `acheron.dev.yaml` or through the environment:

```bash
# AIOStreams (set aiostreams.url and aiostreams.uuid in the file)
export ACHERON_AIOSTREAMS__PASSWORD=...
# PostgreSQL
podman run --rm -d --name acheron-pg -p 5432:5432 \
  -e POSTGRES_USER=acheron -e POSTGRES_PASSWORD=acheron -e POSTGRES_DB=acheron postgres:17-alpine
export ACHERON_DATABASE__URL=postgres://acheron:acheron@127.0.0.1:5432/acheron
```

## Checks (same as CI)

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cargo run --bin acheron -- schema --output docs/acheron.schema.json   # commit when changed
(cd web && npm run check && npm run lint:kronos && npm test && npm run build)
helm lint --strict deploy/charts/acheron
```

The tests of the PostgreSQL store need `ACHERON_TEST_DATABASE_URL`, the address of a database that may
be changed. Tests start their own fake servers and never use the internet.

`validate-config` for the production examples needs values for `ACHERON_AUTH__SESSION__SECRET` and
`ACHERON_AIOSTREAMS__PASSWORD`; any text works, the first with at least 32 characters.

## Images

```bash
podman build -t acheron .
podman build -t acheron-web web
```

## Layout

| Path | Content |
| --- | --- |
| `crates/acheron-core` | `Config`, types, permissions, traits (`ports.rs`) |
| `crates/acheron-sources` | AIOStreams and metadata addons |
| `crates/acheron-playback` | Sessions, ffmpeg, relay |
| `crates/acheron-library` | Scan, file names, matching |
| `crates/acheron-db` | Store in memory and PostgreSQL |
| `crates/acheron-server` | `/api/v1` routes |
| `crates/acheron-cli` | `acheron` binary |
| `migrations/` | sqlx migrations |
| `web/` | SvelteKit SPA |

## Adding things

- Types, config sections and permissions belong in `acheron-core`, validation in
  `AppConfig::validate`. Document a new key in [configuration.md](configuration.md).
- A new route is described in [api.md](api.md) first.
- Addresses of sources are secrets: they never appear in answers, errors or logs.
