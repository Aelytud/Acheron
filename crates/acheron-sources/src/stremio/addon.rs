//! One Stremio addon: its manifest and requests to its resources.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};
use reqwest::Client;
use serde_json::Value;
use url::Url;

use super::manifest::Manifest;
use super::meta;
use crate::aiostreams::{Instance, envelope_failure};
use crate::http::{Failure, Upstream};

/// Pause before a failed manifest is asked for again, so that a dead addon does not slow down
/// every page.
const RETRY_AFTER: Duration = Duration::from_secs(15);
/// Pages wait for manifests, so they get less time than other requests.
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(4);

type ManifestResult = Result<Arc<Manifest>, Failure>;
type Loading = Shared<BoxFuture<'static, ManifestResult>>;

enum Origin {
    Manifest(Url),
    /// The path contains a token of the instance, which can change.
    AioStreams(Box<Instance>),
}

pub struct Addon {
    origin: Origin,
    upstream: Upstream,
    manifest_upstream: Upstream,
    manifest_ttl: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    cached: Option<Cached>,
    loading: Option<Loading>,
}

struct Cached {
    result: ManifestResult,
    valid_until: Instant,
}

impl Addon {
    pub fn new(client: &Client, manifest: Url, timeout: Duration, manifest_ttl: Duration) -> Self {
        let label = manifest.host_str().unwrap_or("addon").to_owned();
        Self::with_origin(
            client,
            Origin::Manifest(manifest),
            (&label, timeout),
            manifest_ttl,
        )
    }

    pub fn aiostreams(
        client: &Client,
        instance: Instance,
        timeout: Duration,
        manifest_ttl: Duration,
    ) -> Self {
        Self::with_origin(
            client,
            Origin::AioStreams(Box::new(instance)),
            ("aiostreams", timeout),
            manifest_ttl,
        )
    }

    fn with_origin(
        client: &Client,
        origin: Origin,
        (label, timeout): (&str, Duration),
        manifest_ttl: Duration,
    ) -> Self {
        Self {
            origin,
            upstream: Upstream::new(client, label, timeout),
            manifest_upstream: Upstream::new(client, label, timeout.min(MANIFEST_TIMEOUT)),
            manifest_ttl,
            state: Mutex::default(),
        }
    }

    /// Name for messages.
    pub fn name(&self) -> &str {
        match self.origin {
            Origin::Manifest(_) => self.upstream.label(),
            Origin::AioStreams(_) => "AIOStreams",
        }
    }

    /// Manifest from the cache. An outdated one stays in use while a new one is loaded and while
    /// the addon is down.
    ///
    /// Loading happens in a task of its own that all callers share: its result is recorded even
    /// if every caller gives up waiting.
    pub async fn manifest(self: &Arc<Self>) -> ManifestResult {
        let loading = {
            let mut state = self.state();
            if let Some(cached) = &state.cached
                && cached.valid_until > Instant::now()
            {
                return cached.result.clone();
            }
            // Only a task that died leaves a finished future behind.
            state.loading.take_if(|loading| loading.peek().is_some());
            let loading = state.loading.get_or_insert_with(|| self.start()).clone();
            if let Some(Ok(outdated)) = state.cached.as_ref().map(|cached| &cached.result) {
                return Ok(Arc::clone(outdated));
            }
            loading
        };
        loading.await
    }

    fn start(self: &Arc<Self>) -> Loading {
        let addon = Arc::clone(self);
        let task = tokio::spawn(async move { addon.load_manifest().await });
        async move { task.await.unwrap_or(Err(Failure::Unreachable)) }
            .boxed()
            .shared()
    }

    async fn load_manifest(&self) -> ManifestResult {
        let fresh = self
            .get_from(&self.manifest_upstream, "manifest.json")
            .await
            .and_then(|body| Manifest::parse(&body));
        let mut state = self.state();
        let (result, ttl) = match fresh {
            Ok(manifest) => (Ok(Arc::new(manifest)), self.manifest_ttl),
            Err(failure) => {
                tracing::warn!(addon = self.name(), error = %failure, "addon manifest failed");
                let old = state.cached.take().and_then(|cached| cached.result.ok());
                (old.ok_or(failure), RETRY_AFTER)
            }
        };
        *state = State {
            cached: Some(Cached {
                result: result.clone(),
                valid_until: Instant::now() + ttl,
            }),
            loading: None,
        };
        result
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Requests a path below the addon. `path` is already encoded.
    pub async fn get(&self, path: &str) -> Result<Value, Failure> {
        self.get_from(&self.upstream, path).await
    }

    async fn get_from(&self, upstream: &Upstream, path: &str) -> Result<Value, Failure> {
        match &self.origin {
            Origin::Manifest(manifest) => request(upstream, manifest, path).await,
            Origin::AioStreams(instance) => {
                let (manifest, token) = instance.manifest_url().await?;
                match request(upstream, &manifest, path).await {
                    Err(Failure::Unauthorized) => {
                        instance.forget_token(&token).await;
                        let (manifest, _) = instance.manifest_url().await?;
                        request(upstream, &manifest, path).await
                    }
                    result => result,
                }
            }
        }
    }
}

async fn request(upstream: &Upstream, manifest: &Url, path: &str) -> Result<Value, Failure> {
    let mut url = manifest.clone();
    let base = manifest
        .path()
        .rsplit_once('/')
        .map_or("", |(base, _)| base);
    url.set_path(&format!("{base}/{path}"));
    upstream
        .send(upstream.get(url), |status, body| {
            if !(200..300).contains(&status) {
                return Err(envelope_failure(status, &body));
            }
            match meta::refusal(&body) {
                Some(failure) => Err(failure),
                None => Ok(body),
            }
        })
        .await
}
