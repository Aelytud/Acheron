//! Sources found by an AIOStreams instance.

mod instance;
mod results;

use std::sync::Arc;
use std::time::Duration;

use acheron_core::config::AioStreamsConfig;
use acheron_core::media::MediaKind;
use acheron_core::ports::StreamSource;
use acheron_core::stream::{ResolvedStream, StreamList};
use acheron_core::{CoreError, CoreResult};
use async_trait::async_trait;
use moka::future::Cache;
use reqwest::Client;

pub use instance::{Instance, envelope_failure};

use crate::cache;
use crate::http::{Failure, is_http};

const NAME: &str = "AIOStreams";
const MAX_LISTS: u64 = 256;
const MAX_STREAMS: u64 = 50_000;
/// A list may be handed out at the end of its lifetime; its streams have to outlive it.
const STREAM_GRACE: Duration = Duration::from_mins(30);
const MAX_ID_BYTES: usize = 512;

type ListKey = (MediaKind, String);

/// [`StreamSource`] backed by the search API of AIOStreams.
pub struct AioStreams {
    instance: Option<Instance>,
    lists: Cache<ListKey, Arc<StreamList>>,
    /// Stream id to its list and the position in it.
    streams: Cache<String, (Arc<StreamList>, usize)>,
}

impl AioStreams {
    /// Without URL and credentials the source is created but not configured.
    pub fn new(client: &Client, config: &AioStreamsConfig) -> CoreResult<Self> {
        if config.url.as_ref().is_some_and(|url| !is_http(url)) {
            return Err(CoreError::Invalid(
                "The URL of AIOStreams must be an http(s) URL".into(),
            ));
        }
        let ttl = Duration::from_secs(config.cache_secs);
        Ok(Self {
            instance: Instance::new(client, config),
            lists: cache::by_quality(MAX_LISTS, ttl, |list: &Arc<StreamList>| {
                list.streams.is_empty()
            }),
            streams: cache::plain(MAX_STREAMS, ttl + STREAM_GRACE),
        })
    }

    fn instance(&self) -> CoreResult<&Instance> {
        self.instance
            .as_ref()
            .ok_or_else(|| CoreError::Unavailable("AIOStreams is not configured".into()))
    }

    async fn list(&self, instance: &Instance, key: &ListKey) -> CoreResult<Arc<StreamList>> {
        self.lists
            .try_get_with_by_ref(key, self.search(instance, key))
            .await
            .map_err(|failure| {
                tracing::warn!(error = %failure, "AIOStreams search failed");
                explain(Failure::clone(&failure))
            })
    }

    async fn search(
        &self,
        instance: &Instance,
        (kind, video_id): &ListKey,
    ) -> Result<Arc<StreamList>, Failure> {
        let (data, public) =
            futures_util::join!(instance.search(*kind, video_id), instance.public_url());
        let list = Arc::new(results::stream_list(&data?, |raw| {
            instance.reachable_url(raw, public.as_ref())
        }));
        for (position, stream) in list.streams.iter().enumerate() {
            self.streams
                .insert(stream.info.id.clone(), (Arc::clone(&list), position))
                .await;
        }
        Ok(list)
    }

    fn is_resolvable(&self, list: &StreamList) -> bool {
        list.streams
            .iter()
            .all(|stream| self.streams.contains_key(&stream.info.id))
    }
}

#[async_trait]
impl StreamSource for AioStreams {
    fn is_configured(&self) -> bool {
        self.instance.is_some()
    }

    async fn streams(&self, kind: MediaKind, video_id: &str) -> CoreResult<StreamList> {
        let instance = self.instance()?;
        if video_id.is_empty() || video_id.len() > MAX_ID_BYTES {
            return Err(CoreError::Invalid("The video id is not valid".into()));
        }
        let key = (kind, video_id.to_owned());
        let mut list = self.list(instance, &key).await?;
        if !self.is_resolvable(&list) {
            // Streams were pushed out by newer lists.
            self.lists.invalidate(&key).await;
            list = self.list(instance, &key).await?;
        }
        Ok(StreamList::clone(&list))
    }

    async fn resolve(&self, stream_id: &str) -> CoreResult<ResolvedStream> {
        self.streams
            .get(stream_id)
            .await
            .and_then(|(list, position)| list.streams.get(position).cloned())
            .ok_or_else(|| CoreError::NotFound("Source".into()))
    }

    async fn check(&self) -> CoreResult<String> {
        let instance = self.instance()?;
        let status = instance.status().await.map_err(explain)?;
        if status.search_disabled {
            return Err(CoreError::Upstream(
                "The search API of AIOStreams is disabled (ENABLE_SEARCH_API)".into(),
            ));
        }
        instance.verify_credentials().await.map_err(explain)?;
        Ok(status.version)
    }
}

fn explain(failure: Failure) -> CoreError {
    match failure {
        Failure::Unauthorized => CoreError::Upstream(
            "AIOStreams refused the credentials, check the UUID and the password".into(),
        ),
        Failure::NotFound => CoreError::Upstream(
            "AIOStreams does not offer the expected API, check the URL and the version".into(),
        ),
        other => other.into_core(NAME),
    }
}
