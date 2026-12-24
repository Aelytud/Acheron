//! One library of a Seafile server, read through its API token (Seafile 13 or newer).
//!
//! The file endpoint checks the token with every request and knows ranges. The usual download links
//! work only once, too little for a player that seeks.

use std::collections::HashSet;
use std::time::Duration;

use acheron_core::config::SeafileConfig;
use acheron_core::playback::PlaybackInput;
use acheron_core::{CoreError, CoreResult};
use chrono::{DateTime, Utc};
use reqwest::Client;
use reqwest::redirect::Policy;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::OnceCell;
use url::Url;

use crate::walk::{FileSource, FolderContent, FoundFile, drop_extras, is_sample, is_skipped};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Seafile walks the whole library for the list.
const TIMEOUT: Duration = Duration::from_secs(60);

pub struct Seafile {
    client: Client,
    url: Url,
    token: String,
    pub name: String,
    /// Id of the library, which the token stands for.
    repo: OnceCell<String>,
}

#[derive(Deserialize)]
struct RepoInfo {
    repo_id: String,
}

#[derive(Deserialize)]
struct Listing {
    dirent_list: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    parent_dir: String,
    #[serde(default)]
    size: u64,
    mtime: DateTime<Utc>,
}

impl Seafile {
    /// `None` without a URL.
    pub fn new(config: &SeafileConfig) -> CoreResult<Option<Self>> {
        let Some(url) = config.url.clone() else {
            return Ok(None);
        };
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TIMEOUT)
            // The token belongs to this server only.
            .redirect(Policy::none())
            .build()
            .map_err(|e| anyhow::Error::new(e).context("HTTP client"))?;
        Ok(Some(Self {
            client,
            url,
            token: config.token.clone(),
            name: config.name.clone(),
            repo: OnceCell::new(),
        }))
    }

    pub async fn list(&self) -> FolderContent {
        match self.entries().await {
            Ok(entries) => {
                let mut files = entries.iter().filter_map(found).collect();
                drop_extras(&mut files, &HashSet::new());
                FolderContent {
                    files,
                    is_complete: true,
                    ..FolderContent::default()
                }
            }
            Err(error) => FolderContent {
                problems: vec![format!(
                    "Library \"{}\": {error}. Its files are kept.",
                    self.name
                )],
                ..FolderContent::default()
            },
        }
    }

    async fn entries(&self) -> CoreResult<Vec<Entry>> {
        self.repo().await?;
        let listing: Listing = self
            .get("dir/", &[("path", "/"), ("recursive", "1")])
            .await?;
        Ok(listing.dirent_list)
    }

    async fn repo(&self) -> CoreResult<&str> {
        self.repo
            .get_or_try_init(|| async {
                let info: RepoInfo = self.get("repo-info/", &[]).await?;
                Ok(info.repo_id)
            })
            .await
            .map(String::as_str)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        endpoint: &str,
        query: &[(&str, &str)],
    ) -> CoreResult<T> {
        let upstream = |text: &str| CoreError::Upstream(text.to_owned());
        let url = self.at(&["api", "v2.1", "via-repo-token"], endpoint)?;
        let response = self
            .client
            .get(url)
            .query(query)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|error| {
                upstream(if error.is_timeout() {
                    "Seafile did not answer in time"
                } else {
                    "Seafile cannot be reached"
                })
            })?;
        match response.status().as_u16() {
            200 => response
                .json()
                .await
                .map_err(|_| upstream("Seafile sent an answer that Acheron does not understand")),
            401 | 403 => Err(upstream("Seafile refused the API token of the library")),
            status => Err(CoreError::Upstream(format!(
                "Seafile answered with error {status}"
            ))),
        }
    }

    /// Escapes the parts of a path; a base URL with a path keeps it.
    fn at(&self, parts: &[&str], rest: &str) -> CoreResult<Url> {
        let mut url = self.url.clone();
        url.path_segments_mut()
            .map_err(|()| anyhow::anyhow!("seafile.url cannot have a path"))?
            .pop_if_empty()
            .extend(parts)
            .extend(rest.split('/'));
        Ok(url)
    }

    /// Where a player reads the file from.
    pub async fn input(&self, path: &str) -> CoreResult<PlaybackInput> {
        if path.split('/').any(|p| matches!(p, "" | "." | "..")) {
            return Err(CoreError::NotFound(format!("File \"{path}\"")));
        }
        let repo = self.repo().await?;
        let mut url = self.at(&["seafhttp", "repos", repo, "files"], path)?;
        url.set_query(Some("op=download"));
        Ok(PlaybackInput::Remote {
            url,
            headers: vec![("Authorization".into(), format!("Token {}", self.token))],
        })
    }
}

/// Files that a scan of a folder would list too.
fn found(entry: &Entry) -> Option<FoundFile> {
    if entry.kind != "file" || entry.size == 0 {
        return None;
    }
    let path = format!("{}/{}", entry.parent_dir, entry.name);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let skipped = parts
        .iter()
        .enumerate()
        .any(|(index, name)| is_skipped(name, index + 1 < parts.len(), index + 1));
    let path = parts.join("/");
    if skipped || is_sample(path.as_ref(), entry.size) {
        return None;
    }
    Some(FoundFile {
        source: FileSource::Seafile(path.clone()),
        path,
        size_bytes: entry.size,
        modified_at: entry.mtime,
    })
}
