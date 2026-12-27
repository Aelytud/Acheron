//! `OpenAPI` 3.1 document of the API, built from the endpoint table in `routes`.
//!
//! Types are written like in `docs/api.md`: `name: string, rating: number?, note?: string`.
//! `?` behind a type allows null, behind a name it makes the field optional. Capitalised names
//! refer to [`TYPES`], `...Name` includes the fields of another type.

use acheron_core::access::WATCH;
use serde_json::{Map, Value, json};

use crate::routes::Endpoint;

const TYPES: &[(&str, &str)] = &[
    ("Kind", "movie | series"),
    (
        "Instance",
        "name: string, version: string, sourcesConfigured: bool, libraryConfigured: bool, \
         catalog: bool, library: bool",
    ),
    ("Person", "id: uuid, name: string, color: int"),
    ("EditPerson", "name: string, color: int"),
    ("SeenTitle", "latest: Progress, watched: int"),
    ("Tier", "S | A | B | C | D"),
    (
        "TierTitle",
        "id: string, kind: Kind, name: string, poster: string?, tier: Tier",
    ),
    ("Tiers", "titles: TierTitle[], share: uuid?"),
    ("SharedTiers", "name: string, titles: TierTitle[]"),
    ("Placed", "id: string, tier: Tier"),
    ("SaveTiers", "titles: Placed[]"),
    ("People", "items: Person[], current: uuid, max: int"),
    (
        "SharedFolder",
        "folder: string, files: int, groups: string[]",
    ),
    ("ShareFolder", "folder: string, groups: string[]"),
    (
        "Status",
        "aiostreams: SourceStatus, library: ScanStatus, playback: PlaybackStatus",
    ),
    (
        "SourceStatus",
        "configured: bool, ok: bool, version: string?, error: string?",
    ),
    (
        "PlaybackStatus",
        "active: int, maxSessions: int, maxTranscodes: int",
    ),
    (
        "ScanStatus",
        "running: bool, startedAt: time?, finishedAt: time?, filesSeen: int, filesTotal: int?, \
         added: int, removed: int, unmatched: int, errors: string[]",
    ),
    ("Home", "heroes: TitleSummary[], rows: HomeRow[]"),
    ("RowStyle", "poster | progress"),
    (
        "HomeRow",
        "id: string, title: string, note: string?, style: RowStyle, catalogId: string?, items: TitleSummary[], \
         progress: Progress[]",
    ),
    (
        "CatalogInfo",
        "id: string, kind: Kind, name: string, genres: string[], genreRequired: bool, \
         searchable: bool, paged: bool",
    ),
    ("CatalogPage", "items: TitleSummary[], nextSkip: int?"),
    (
        "TitleSummary",
        "id: string, kind: Kind, name: string, poster: string?, background: string?, \
         logo: string?, description: string?, year: string?, rating: number?, genres: string[]",
    ),
    (
        "Episode",
        "videoId: string, season: int, episode: int, name: string, overview: string?, \
         thumbnail: string?, releasedAt: time?",
    ),
    (
        "TitlePage",
        "...TitleDetail, inWatchlist: bool, progress: Progress[], next: NextUp?, \
         libraryVideoIds: string[], files: TitleVideo[], opinion: bool?, \
         editable: bool",
    ),
    (
        "TitleVideo",
        "id: uuid, videoId: string, name: string, folder: string, sizeBytes: int, \
         durationSecs: number?, resolution: string?, videoCodec: string?, \
         audioLanguages: string[], modifiedAt: time, addedAt: time, scenes: Scene[]",
    ),
    ("Scene", "atSecs: number, title: string?, picture: string"),
    ("Opinion", "liked: bool?"),
    ("ImageSlot", "poster | background"),
    ("PictureState", "original | automatic | chosen"),
    (
        "TitleEdit",
        "name?: string?, year?: string?, description?: string?, rating?: number?, \
         runtime?: string?, country?: string?, genres?: string[], cast?: string[], \
         directors?: string[]",
    ),
    (
        "TitleDetail",
        "...TitleSummary, runtime: string?, cast: string[], directors: string[], \
         writers: string[], country: string?, awards: string?, releasedAt: time?, trailer: string?, episodes: Episode[]",
    ),
    ("TitleFile", "id: uuid, name: string, durationSecs: number?"),
    (
        "LibraryTitle",
        "original: TitleDetail, edit: TitleEdit, poster: PictureState, \
         background: PictureState, files: TitleFile[]",
    ),
    ("TakeFrame", "fileId: uuid, atSecs: number"),
    (
        "NextUp",
        "videoId: string, season: int?, episode: int?, positionSecs: number",
    ),
    (
        "Progress",
        "titleId: string, kind: Kind, videoId: string, season: int?, episode: int?, \
         name: string, episodeName: string?, poster: string?, background: string?, \
         positionSecs: number, durationSecs: number, watched: bool, bingeGroup: string?, \
         updatedAt: time",
    ),
    ("Origin", "library | remote"),
    (
        "StreamInfo",
        "id: string, origin: Origin, filename: string?, resolution: string?, quality: string?, \
         encode: string?, visualTags: string[], audioTags: string[], languages: string[], \
         sizeBytes: int?, addon: string?, service: string?, cached: bool?, bingeGroup: string?",
    ),
    ("Watched", "videoIds: string[], watched: bool"),
    (
        "ImportVideo",
        "videoId: string, positionSecs?: number, durationSecs?: number, watched?: bool, at: time",
    ),
    ("ImportTitle", "watchlist?: bool, videos?: ImportVideo[]"),
    ("Imported", "saved: int, kept: int, unknown: int"),
    (
        "ClientCapabilities",
        "videoCodecs?: string[], audioCodecs?: string[], hdr?: bool, maxHeight?: int?",
    ),
    (
        "OpenPlayback",
        "kind: Kind, titleId: string, videoId: string, streamId?: string?, bingeGroup?: string?, \
         startSecs?: number?, audioIndex?: int?, maxHeight?: int?, \
         capabilities?: ClientCapabilities",
    ),
    ("PlaybackMode", "direct | remux | transcode"),
    (
        "PlaybackSession",
        "id: uuid, mode: PlaybackMode, durationSecs: number?, offsetSecs: number, startSecs: number, \
         videoCodec: string?, width: int?, height: int?, hdr: bool, audioIndex: int?, \
         audioTracks: AudioTrack[], subtitles: SubtitleTrack[], chapters: Chapter[], \
         createdAt: time, url: string, stream: StreamInfo, title: PlayingTitle, \
         nextEpisode: Episode?",
    ),
    (
        "AudioTrack",
        "index: int, language: string?, label: string, codec: string, channels: int, \
         default: bool",
    ),
    (
        "SubtitleTrack",
        "id: int, language: string?, label: string, forced: bool",
    ),
    (
        "Chapter",
        "title: string?, startSecs: number, endSecs: number",
    ),
    (
        "PlayingTitle",
        "id: string, kind: Kind, name: string, episodeName: string?, season: int?, \
         episode: int?, videoId: string, poster: string?, background: string?",
    ),
    (
        "ProgressReport",
        "positionSecs: number, durationSecs: number, paused?: bool",
    ),
    ("WatchlistEntry", "title: TitleSummary, addedAt: time"),
    (
        "Preferences",
        "audioLanguages?: string[], subtitleLanguages?: string[], subtitles?: string, \
         autoplayNext?: bool, maxHeight?: int?",
    ),
    (
        "OwnPreferences",
        "audioLanguages: string[], subtitleLanguages: string[], subtitles: string, \
         autoplayNext: bool, maxHeight: int?, accountLanguage: string",
    ),
    (
        "LibraryFile",
        "id: uuid, folder: string, path: string, sizeBytes: int, modifiedAt: time, \
         addedAt: time, durationSecs: number?, resolution: string?, videoCodec: string?, \
         audioLanguages: string[], parsedName: string, parsedYear: int?, kind: Kind, \
         season: int?, episode: int?, titleId: string?, titleName: string?, \
         titlePoster: string?, matchLocked: bool",
    ),
    ("FileState", "all | matched | unmatched"),
    (
        "FileMatch",
        "kind: Kind, titleId?: string?, season?: int?, episode?: int?, automatic?: bool",
    ),
    (
        "ApiTokenRecord",
        "id: uuid, subject: string, username: string, displayName: string?, groups: string[], \
         name: string, tokenPrefix: string, scopes: string[]?, expiresAt: time?, \
         lastUsedAt: time?, createdAt: time",
    ),
    (
        "CreateToken",
        "name: string, scopes?: string[]?, expiresInDays?: int?",
    ),
    ("FieldError", "field: string, message: string"),
    (
        "Problem",
        "type: string, title: string, status: int, code: string, detail?: string, \
         errors?: FieldError[]",
    ),
];

/// JSON Schema of a type expression.
fn schema(expression: &str) -> Value {
    let expression = expression.trim();
    if let Some(inner) = expression.strip_suffix('?') {
        return json!({ "anyOf": [schema(inner), { "type": "null" }] });
    }
    if let Some(inner) = expression.strip_suffix("[]") {
        return json!({ "type": "array", "items": schema(inner) });
    }
    if let Some(fields) = expression
        .strip_prefix('{')
        .and_then(|e| e.strip_suffix('}'))
    {
        return object(fields);
    }
    if expression.contains('|') {
        let values: Vec<_> = expression.split('|').map(str::trim).collect();
        return json!({ "type": "string", "enum": values });
    }
    match expression {
        "string" | "number" => json!({ "type": expression }),
        "bool" => json!({ "type": "boolean" }),
        "int" => json!({ "type": "integer" }),
        "uuid" => json!({ "type": "string", "format": "uuid" }),
        "time" => json!({ "type": "string", "format": "date-time" }),
        name => json!({ "$ref": format!("#/components/schemas/{name}") }),
    }
}

/// `(name, is required, type)` of every field; `...Name` has no type.
fn fields(text: &str) -> impl Iterator<Item = (&str, bool, &str)> {
    text.split(',')
        .map(str::trim)
        .filter(|field| !field.is_empty())
        .map(|field| {
            let (name, kind) = field.split_once(':').unwrap_or((field, ""));
            let optional = name.strip_suffix('?');
            (optional.unwrap_or(name), optional.is_none(), kind.trim())
        })
}

fn object(text: &str) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    let mut included = Vec::new();
    for (name, is_required, kind) in fields(text) {
        if let Some(other) = name.strip_prefix("...") {
            included.push(schema(other));
            continue;
        }
        properties.insert(name.to_owned(), schema(kind));
        if is_required {
            required.push(name);
        }
    }
    let own = json!({ "type": "object", "properties": properties, "required": required });
    if included.is_empty() {
        return own;
    }
    included.push(own);
    json!({ "allOf": included })
}

fn parameters(endpoint: &Endpoint) -> Vec<Value> {
    let in_path = endpoint.path.split('/').filter_map(|part| {
        let name = part.strip_prefix('{')?.strip_suffix('}')?;
        let kind = match name {
            "kind" => "Kind",
            "track" => "int",
            "slot" => "ImageSlot",
            _ => "string",
        };
        Some(json!({ "name": name, "in": "path", "required": true, "schema": schema(kind) }))
    });
    let in_query = fields(endpoint.query).map(|(name, required, kind)| {
        json!({ "name": name, "in": "query", "required": required, "schema": schema(kind) })
    });
    in_path.chain(in_query).collect()
}

fn operation(endpoint: &Endpoint) -> Value {
    let area = endpoint.path.split('/').nth(1).unwrap_or_default();
    let mut success = json!({ "description": endpoint.summary });
    if endpoint.result.contains('/') {
        // Playlists, segments, subtitles: the result is a media type.
        success["content"] = json!({ endpoint.result: { "schema": { "type": "string" } } });
    } else if !endpoint.result.is_empty() {
        success["content"] = json!({ "application/json": { "schema": schema(endpoint.result) } });
    }
    let permissions: Vec<_> = std::iter::once(WATCH).chain(endpoint.permission).collect();
    let mut operation = json!({
        "tags": [area],
        "summary": endpoint.summary,
        "x-required-permissions": permissions,
        "parameters": parameters(endpoint),
        "responses": {
            endpoint.status.as_str(): success,
            "default": { "$ref": "#/components/responses/Problem" },
        },
    });
    if endpoint.body.contains('/') {
        operation["requestBody"] = json!({
            "required": true,
            "content": { endpoint.body: { "schema": { "type": "string", "format": "binary" } } },
        });
    } else if !endpoint.body.is_empty() {
        operation["requestBody"] = json!({
            "required": true,
            "content": { "application/json": { "schema": schema(endpoint.body) } },
        });
    }
    operation
}

pub fn document(endpoints: &[Endpoint]) -> Value {
    let mut paths = Map::new();
    for endpoint in endpoints {
        let path = paths
            .entry(endpoint.full_path())
            .or_insert_with(|| json!({}));
        path[endpoint.method.as_str().to_lowercase()] = operation(endpoint);
    }
    let types: Map<_, _> = TYPES
        .iter()
        .map(|(name, text)| {
            let is_object = text.contains(':');
            let schema = if is_object {
                object(text)
            } else {
                schema(text)
            };
            ((*name).to_owned(), schema)
        })
        .collect();
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Acheron API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Sign-in (/api/v1/auth) and access groups (/api/v1/rbac) are those of \
                            the Kronos platform. Scripts use a personal API token.",
        },
        "security": [{ "token": [] }],
        "paths": paths,
        "components": {
            "schemas": types,
            "securitySchemes": { "token": { "type": "http", "scheme": "bearer" } },
            "responses": {
                "Problem": {
                    "description": "What went wrong; clients switch on `code`",
                    "content": {
                        "application/problem+json": { "schema": schema("Problem") }
                    },
                },
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_expressions_become_schemas() {
        assert_eq!(
            object("id: uuid, tags?: string[]?"),
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "format": "uuid" },
                    "tags": { "anyOf": [
                        { "type": "array", "items": { "type": "string" } },
                        { "type": "null" },
                    ] },
                },
                "required": ["id"],
            })
        );
        assert_eq!(schema("a | b")["enum"], json!(["a", "b"]));
        assert_eq!(object("...Kind, x: int")["allOf"][0], schema("Kind"));
    }

    #[test]
    fn every_reference_has_a_type() {
        let text = document(&crate::routes::endpoints()).to_string();
        for part in text.split("#/components/schemas/").skip(1) {
            let name = part.split('"').next().unwrap();
            assert!(TYPES.iter().any(|(n, _)| *n == name), "unknown type {name}");
        }
    }
}
