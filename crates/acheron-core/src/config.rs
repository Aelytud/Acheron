use std::path::PathBuf;

use kronos_auth::AuthConfig;
use kronos_config::Validator;
use kronos_db::DatabaseConfig;
use kronos_http::ServerConfig;
use kronos_rbac::RbacConfig;
use kronos_telemetry::TelemetryConfig;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

/// Root configuration (`acheron.yaml`). See `docs/configuration.md`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: ServerConfig,
    pub auth: AuthConfig,
    pub telemetry: TelemetryConfig,
    /// Without `database.url` everything is kept in memory and lost on restart.
    pub database: DatabaseConfig,
    pub rbac: RbacConfig,
    pub aiostreams: AioStreamsConfig,
    pub metadata: MetadataConfig,
    pub library: LibraryConfig,
    pub seafile: SeafileConfig,
    pub playback: PlaybackConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            auth: AuthConfig::default(),
            telemetry: TelemetryConfig::default(),
            database: DatabaseConfig::default(),
            rbac: RbacConfig::for_app("acheron"),
            aiostreams: AioStreamsConfig::default(),
            metadata: MetadataConfig::default(),
            library: LibraryConfig::default(),
            seafile: SeafileConfig::default(),
            playback: PlaybackConfig::default(),
        }
    }
}

/// The AIOStreams instance that finds the sources. Filters, sorting and accounts are set there.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AioStreamsConfig {
    /// Base URL, e.g. `http://aiostreams.aiostreams.svc`. Empty = only the library can be played.
    pub url: Option<Url>,
    /// UUID of the AIOStreams user config.
    pub uuid: String,
    /// Password of that config. Secret: `ACHERON_AIOSTREAMS__PASSWORD`.
    pub password: String,
    /// A search asks many addons, so it may take a while.
    pub timeout_secs: u64,
    /// How long a result list may be reused.
    pub cache_secs: u64,
    /// Also offer the catalogs and title data of the AIOStreams config (e.g. anime).
    pub use_catalogs: bool,
}

impl Default for AioStreamsConfig {
    fn default() -> Self {
        Self {
            url: None,
            uuid: String::new(),
            password: String::new(),
            timeout_secs: 25,
            cache_secs: 900,
            use_catalogs: true,
        }
    }
}

impl AioStreamsConfig {
    pub fn is_configured(&self) -> bool {
        self.url.is_some() && !self.uuid.is_empty() && !self.password.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct MetadataConfig {
    /// Manifest URLs of Stremio addons with catalogs and title data, asked in this order.
    pub addons: Vec<Url>,
    pub timeout_secs: u64,
    pub cache_secs: u64,
    /// Load the first pages of every catalog and genre in the background, for the personal and
    /// themed rows of the home page. Without it the home page shows the catalogs as they are.
    pub recommendations: bool,
}

impl Default for MetadataConfig {
    fn default() -> Self {
        Self {
            addons: Url::parse("https://v3-cinemeta.strem.io/manifest.json")
                .into_iter()
                .collect(),
            timeout_secs: 10,
            cache_secs: 21_600,
            recommendations: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LibraryConfig {
    /// Folders with downloaded media. Acheron only reads them.
    pub folders: Vec<LibraryFolder>,
    /// Minutes between two scans, 0 = only by hand.
    pub scan_interval_minutes: u64,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            scan_interval_minutes: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LibraryFolder {
    /// Name shown in the app.
    pub name: String,
    pub path: PathBuf,
}

/// A Seafile library with media, part of the library like a folder.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct SeafileConfig {
    /// Base URL of Seafile 13 or newer, e.g. `http://seafile.seafile.svc`.
    pub url: Option<Url>,
    /// Read-only API token of one library that is not encrypted. Secret:
    /// `ACHERON_SEAFILE__TOKEN`.
    pub token: String,
    /// Name shown in the app.
    pub name: String,
}

impl Default for SeafileConfig {
    fn default() -> Self {
        Self {
            url: None,
            token: String::new(),
            name: "Seafile".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct PlaybackConfig {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Segments of running sessions, emptied at the start. Needs a few GB.
    pub cache_dir: PathBuf,
    pub max_sessions: usize,
    /// Conversions of the picture are expensive and limited separately.
    pub max_transcodes: usize,
    pub idle_timeout_secs: u64,
    /// x264 preset.
    pub transcode_preset: String,
    /// Largest height of a converted picture.
    pub transcode_max_height: u32,
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        Self {
            ffmpeg: "ffmpeg".into(),
            ffprobe: "ffprobe".into(),
            cache_dir: "/tmp/acheron".into(),
            max_sessions: 12,
            max_transcodes: 2,
            idle_timeout_secs: 90,
            transcode_preset: "veryfast".into(),
            transcode_max_height: 1080,
        }
    }
}

/// Time to open a source after it was found (ffprobe and title data).
const OPEN_SECS: u64 = 25;

const PRESETS: &[&str] = &[
    "ultrafast",
    "superfast",
    "veryfast",
    "faster",
    "fast",
    "medium",
];

impl kronos_config::AppConfig for Config {
    const APP: &'static str = "acheron";

    fn validate(&self, v: &mut Validator) {
        v.section("server", |v| self.server.validate(v));
        v.section("auth", |v| {
            self.auth.validate(v, self.server.public_url.is_some());
        });
        v.section("database", |v| self.database.validate(v, false));
        v.section("aiostreams", |v| {
            let a = &self.aiostreams;
            if let Some(url) = &a.url {
                v.check(http(url), "url", "must be an http(s) URL");
                v.check(!a.uuid.is_empty(), "uuid", "required when url is set");
                v.check(
                    !a.password.is_empty(),
                    "password",
                    "required when url is set (ACHERON_AIOSTREAMS__PASSWORD)",
                );
            }
            v.check(a.timeout_secs > 0, "timeout_secs", "must be > 0");
            // Opening a title searches, reads the file header and loads title data in one request.
            v.check(
                !a.is_configured()
                    || a.timeout_secs + OPEN_SECS <= self.server.request_timeout_secs,
                "timeout_secs",
                "server.request_timeout_secs must be at least 25 seconds longer",
            );
        });
        v.section("metadata", |v| {
            v.check(
                self.metadata
                    .addons
                    .iter()
                    .all(|u| http(u) && u.path().ends_with("/manifest.json")),
                "addons",
                "every entry must be an http(s) URL ending in /manifest.json",
            );
            v.check(
                self.metadata.timeout_secs > 0,
                "timeout_secs",
                "must be > 0",
            );
        });
        v.section("library", |v| {
            let folders = &self.library.folders;
            v.check(
                folders.iter().all(|f| f.path.is_absolute()),
                "folders",
                "every path must be absolute",
            );
            v.check(
                folders.iter().all(|f| !f.name.trim().is_empty()),
                "folders",
                "every folder needs a name",
            );
            let mut names: Vec<_> = folders.iter().map(|f| f.name.trim()).collect();
            names.sort_unstable();
            names.dedup();
            v.check(
                names.len() == folders.len(),
                "folders",
                "names must be unique",
            );
        });
        v.section("seafile", |v| {
            let Some(url) = &self.seafile.url else { return };
            v.check(http(url), "url", "must be an http(s) URL");
            v.check(
                !self.seafile.token.is_empty(),
                "token",
                "required when url is set (ACHERON_SEAFILE__TOKEN)",
            );
            let name = self.seafile.name.trim();
            v.check(
                !name.is_empty() && self.library.folders.iter().all(|f| f.name.trim() != name),
                "name",
                "must not be empty or the name of a folder",
            );
        });
        v.section("playback", |v| {
            let p = &self.playback;
            v.check(p.cache_dir.is_absolute(), "cache_dir", "must be absolute");
            v.check(p.max_sessions > 0, "max_sessions", "must be > 0");
            v.check(
                p.max_transcodes <= p.max_sessions,
                "max_transcodes",
                "must not be larger than max_sessions",
            );
            v.check(
                p.idle_timeout_secs >= 30,
                "idle_timeout_secs",
                "must be >= 30",
            );
            v.check(
                PRESETS.contains(&p.transcode_preset.as_str()),
                "transcode_preset",
                "must be one of ultrafast, superfast, veryfast, faster, fast, medium",
            );
            v.check(
                (240..=2160).contains(&p.transcode_max_height),
                "transcode_max_height",
                "must be between 240 and 2160",
            );
        });
    }
}

fn http(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}
