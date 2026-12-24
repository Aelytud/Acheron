//! Catalogs and title data from Stremio addons.

mod addon;
mod manifest;
mod meta;
mod picture;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use acheron_core::config::{AioStreamsConfig, MetadataConfig};
use acheron_core::media::{
    CatalogInfo, CatalogPage, CatalogQuery, MediaKind, TitleDetail, TitleSummary,
};
use acheron_core::ports::Metadata;
use acheron_core::{CoreError, CoreResult};
use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::future::join_all;
use futures_util::stream::FuturesUnordered;
use moka::future::Cache;
use reqwest::Client;

use self::addon::Addon;
use self::manifest::{Catalog, Manifest};
use crate::aiostreams::Instance;
use crate::cache;
use crate::http::{Failure, is_http};
use crate::text::encode;

/// How long slow addons may hold up the ones that already answered.
const PATIENCE: Duration = Duration::from_secs(2);
const MANIFEST_TTL: Duration = Duration::from_hours(1);
const SEARCH_TTL: Duration = Duration::from_mins(10);
const MAX_PAGES: u64 = 1000;
const MAX_TITLES: u64 = 500;
const MAX_SEARCHES: u64 = 500;
const MAX_INPUT_BYTES: usize = 512;

type PageKey = (String, CatalogQuery);

/// [`Metadata`] backed by Stremio addons, including the one of the AIOStreams config.
pub struct StremioMetadata {
    addons: Vec<Arc<Addon>>,
    pages: Cache<PageKey, Arc<CatalogPage>>,
    /// Ids of the page before the key, to notice addons that send the same page forever.
    previous: Cache<PageKey, Arc<HashSet<String>>>,
    titles: Cache<(MediaKind, String), Arc<TitleDetail>>,
    searches: Cache<String, Found>,
}

#[derive(Clone)]
struct Found {
    items: Arc<Vec<TitleSummary>>,
    /// Every catalog answered.
    complete: bool,
}

/// A failure and the addon it belongs to.
#[derive(Debug, Clone)]
struct AddonFailure {
    addon: String,
    failure: Failure,
}

impl AddonFailure {
    fn new(addon: &Addon, failure: Failure) -> Self {
        Self {
            addon: addon.name().to_owned(),
            failure,
        }
    }

    fn into_core(self, what: &str) -> CoreError {
        match self.failure {
            Failure::NotFound => CoreError::NotFound(what.to_owned()),
            failure => failure.into_core(&self.addon),
        }
    }
}

type Offer<'a> = (&'a Addon, Arc<Manifest>);

impl StremioMetadata {
    /// The AIOStreams config is asked last, if it is configured and `use_catalogs` is set.
    pub fn new(
        client: &Client,
        config: &MetadataConfig,
        aiostreams: &AioStreamsConfig,
    ) -> CoreResult<Self> {
        if !config.addons.iter().all(is_http) {
            return Err(CoreError::Invalid(
                "Metadata addons need an http(s) URL".into(),
            ));
        }
        let timeout = Duration::from_secs(config.timeout_secs);
        let ttl = Duration::from_secs(config.cache_secs);
        let manifest_ttl = ttl.min(MANIFEST_TTL);
        let mut addons: Vec<_> = config
            .addons
            .iter()
            .map(|url| Arc::new(Addon::new(client, url.clone(), timeout, manifest_ttl)))
            .collect();
        if aiostreams.use_catalogs
            && let Some(instance) = Instance::new(client, aiostreams)
        {
            addons.push(Arc::new(Addon::aiostreams(
                client,
                instance,
                timeout,
                manifest_ttl,
            )));
        }
        Ok(Self {
            addons,
            pages: cache::by_quality(MAX_PAGES, ttl, |page: &Arc<CatalogPage>| {
                page.items.is_empty()
            }),
            previous: cache::plain(MAX_PAGES, ttl.max(SEARCH_TTL)),
            titles: cache::plain(MAX_TITLES, ttl),
            searches: cache::by_quality(MAX_SEARCHES, ttl.min(SEARCH_TTL), |found: &Found| {
                !found.complete || found.items.is_empty()
            }),
        })
    }

    /// Addons that answer, and the first failure of the others.
    ///
    /// Once an addon answered, the others get no more than [`PATIENCE`]; they continue to load in
    /// the background and take part in a later call.
    async fn offers(&self) -> (Vec<Offer<'_>>, Option<AddonFailure>) {
        let mut results: Vec<_> = self.addons.iter().map(|_| Err(Failure::Timeout)).collect();
        let mut pending = self.manifests();
        let mut patience = std::pin::pin!(tokio::time::sleep(PATIENCE));
        let mut hurry = false;
        while !(hurry && results.iter().any(Result::is_ok)) {
            tokio::select! {
                biased;
                next = pending.next() => match next {
                    Some((position, result)) => results[position] = result,
                    None => break,
                },
                () = &mut patience, if !hurry => hurry = true,
            }
        }
        let mut offers = Vec::new();
        let mut failed = None;
        for (addon, manifest) in self.addons.iter().zip(results) {
            match manifest {
                Ok(manifest) => offers.push((&**addon, manifest)),
                Err(failure) => {
                    failed.get_or_insert_with(|| AddonFailure::new(addon, failure));
                }
            }
        }
        (offers, failed)
    }

    /// Manifests with the position of their addon, in the order they arrive.
    fn manifests(
        &self,
    ) -> FuturesUnordered<impl Future<Output = (usize, Result<Arc<Manifest>, Failure>)>> {
        self.addons
            .iter()
            .enumerate()
            .map(|(position, addon)| async move { (position, addon.manifest().await) })
            .collect()
    }

    /// Addon with the catalog, without waiting for the other addons.
    async fn find_catalog(&self, id: &str) -> CoreResult<Offer<'_>> {
        let mut pending = self.manifests();
        let mut failed = None;
        while let Some((position, result)) = pending.next().await {
            let addon = &*self.addons[position];
            match result {
                Ok(manifest) if manifest.catalog(id).is_some() => return Ok((addon, manifest)),
                Ok(_) => {}
                Err(failure) => {
                    failed.get_or_insert_with(|| AddonFailure::new(addon, failure));
                }
            }
        }
        // The catalog may belong to an addon that is down.
        Err(failed.map_or_else(catalog_not_found, |failure| failure.into_core("Catalog")))
    }

    async fn load_page(
        &self,
        addon: &Addon,
        catalog: &Catalog,
        key: &PageKey,
    ) -> Result<Arc<CatalogPage>, AddonFailure> {
        let (id, query) = key;
        let mut extras = Vec::new();
        if let Some(genre) = &query.genre {
            extras.push(("genre", genre.clone()));
        }
        if query.skip > 0 {
            extras.push(("skip", query.skip.to_string()));
        }
        let listing = addon
            .get(&catalog_path(catalog, &extras))
            .await
            .and_then(|body| meta::listing(&body, catalog.info.kind))
            .map_err(|failure| AddonFailure::new(addon, failure))?;

        let previous = self.previous.get(key).await.unwrap_or_default();
        if listing.items.iter().all(|item| previous.contains(&item.id)) {
            return Ok(Arc::new(CatalogPage {
                items: Vec::new(),
                next_skip: None,
            }));
        }
        let next_skip = u32::try_from(listing.received)
            .ok()
            .and_then(|received| query.skip.checked_add(received))
            .filter(|_| catalog.info.paged && !listing.is_last);
        if let Some(skip) = next_skip {
            let next = CatalogQuery {
                genre: query.genre.clone(),
                skip,
            };
            let ids = listing.items.iter().map(|item| item.id.clone()).collect();
            self.previous
                .insert((id.clone(), next), Arc::new(ids))
                .await;
        }
        Ok(Arc::new(CatalogPage {
            items: listing.items,
            next_skip,
        }))
    }

    async fn load_title(
        &self,
        kind: MediaKind,
        id: &str,
    ) -> Result<Arc<TitleDetail>, AddonFailure> {
        let mut failed: Option<AddonFailure> = None;
        for addon in &self.addons {
            let types = match addon.manifest().await {
                Ok(manifest) => manifest.meta_types(kind, id),
                Err(failure) => {
                    failed.get_or_insert_with(|| AddonFailure::new(addon, failure));
                    continue;
                }
            };
            for upstream_type in types {
                let path = format!("meta/{upstream_type}/{}.json", encode(id));
                let title = addon
                    .get(&path)
                    .await
                    .and_then(|body| meta::title(&body, kind));
                match title {
                    Ok(title) => return Ok(Arc::new(title)),
                    Err(Failure::NotFound) => {}
                    Err(failure) => {
                        tracing::warn!(addon = addon.name(), error = %failure, "title data failed");
                        failed.get_or_insert_with(|| AddonFailure::new(addon, failure));
                    }
                }
            }
        }
        Err(failed.unwrap_or_else(|| AddonFailure {
            addon: String::new(),
            failure: Failure::NotFound,
        }))
    }

    async fn load_search(&self, term: &str) -> Result<Found, AddonFailure> {
        let (offers, mut failed) = self.offers().await;
        let requests = offers.iter().flat_map(|(addon, manifest)| {
            manifest
                .catalogs
                .iter()
                .filter(|catalog| catalog.info.searchable)
                .map(move |catalog| async move {
                    addon
                        .get(&catalog_path(catalog, &[("search", term.to_owned())]))
                        .await
                        .and_then(|body| meta::listing(&body, catalog.info.kind))
                        .map_err(|failure| AddonFailure::new(addon, failure))
                })
        });
        let mut lists = Vec::new();
        for result in join_all(requests).await {
            match result {
                Ok(listing) => lists.push(listing.items),
                Err(failure) => {
                    tracing::warn!(addon = failure.addon, error = %failure.failure, "search failed");
                    failed.get_or_insert(failure);
                }
            }
        }
        match failed {
            Some(failure) if lists.is_empty() => Err(failure),
            failed => Ok(Found {
                items: Arc::new(rank(term, lists)),
                complete: failed.is_none(),
            }),
        }
    }
}

#[async_trait]
impl Metadata for StremioMetadata {
    async fn catalogs(&self) -> CoreResult<Vec<CatalogInfo>> {
        let (offers, failed) = self.offers().await;
        if let Some(failure) = failed.filter(|_| offers.is_empty()) {
            return Err(failure.into_core("Catalogs"));
        }
        let mut catalogs: Vec<CatalogInfo> = Vec::new();
        for (_, manifest) in &offers {
            for catalog in manifest.catalogs.iter().filter(|c| c.browsable) {
                let mut info = catalog.info.clone();
                if catalogs.iter().any(|known| known.id == info.id) {
                    continue;
                }
                if catalogs.iter().any(|known| known.name == info.name) {
                    info.name = format!("{} ({})", info.name, manifest.name);
                }
                catalogs.push(info);
            }
        }
        Ok(catalogs)
    }

    async fn catalog(&self, id: &str, query: &CatalogQuery) -> CoreResult<CatalogPage> {
        let (addon, manifest) = self.find_catalog(id).await?;
        let catalog = manifest.catalog(id).ok_or_else(catalog_not_found)?;
        let info = &catalog.info;
        match &query.genre {
            None if info.genre_required => {
                return Err(CoreError::Invalid("This catalog needs a genre".into()));
            }
            Some(genre) if !info.genres.contains(genre) => {
                return Err(CoreError::Invalid(
                    "This catalog does not have the genre".into(),
                ));
            }
            _ => {}
        }
        if query.skip > 0 && !info.paged {
            return Ok(CatalogPage {
                items: Vec::new(),
                next_skip: None,
            });
        }
        let key = (id.to_owned(), query.clone());
        self.pages
            .try_get_with_by_ref(&key, self.load_page(addon, catalog, &key))
            .await
            .map(|page| CatalogPage::clone(&page))
            .map_err(|failure| {
                tracing::warn!(addon = failure.addon, error = %failure.failure, "catalog failed");
                AddonFailure::clone(&failure).into_core("Catalog")
            })
    }

    async fn search(&self, query: &str) -> CoreResult<Vec<TitleSummary>> {
        let term = normalise(query);
        if term.is_empty() {
            return Ok(Vec::new());
        }
        if term.len() > MAX_INPUT_BYTES {
            return Err(CoreError::Invalid("The search term is too long".into()));
        }
        self.searches
            .try_get_with_by_ref(&term, self.load_search(&term))
            .await
            .map(|found| found.items.to_vec())
            .map_err(|failure| AddonFailure::clone(&failure).into_core("Search"))
    }

    async fn title(&self, kind: MediaKind, id: &str) -> CoreResult<TitleDetail> {
        if id.is_empty() || id.len() > MAX_INPUT_BYTES {
            return Err(CoreError::NotFound("Title".into()));
        }
        self.titles
            .try_get_with((kind, id.to_owned()), self.load_title(kind, id))
            .await
            .map(|title| TitleDetail::clone(&title))
            .map_err(|failure| AddonFailure::clone(&failure).into_core("Title"))
    }
}

fn catalog_not_found() -> CoreError {
    CoreError::NotFound("Catalog".into())
}

fn catalog_path(catalog: &Catalog, extras: &[(&str, String)]) -> String {
    let mut path = format!(
        "catalog/{}/{}",
        encode(&catalog.upstream_type),
        encode(&catalog.upstream_id)
    );
    for (position, (name, value)) in extras.iter().enumerate() {
        path.push(if position == 0 { '/' } else { '&' });
        path.push_str(name);
        path.push('=');
        path.push_str(&encode(value));
    }
    path + ".json"
}

fn normalise(value: &str) -> String {
    value
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Merges the lists by position, so that no catalog hides the others, without duplicates. Exact
/// names come first, then names that start with the term.
fn rank(term: &str, lists: Vec<Vec<TitleSummary>>) -> Vec<TitleSummary> {
    let mut entries: Vec<(usize, TitleSummary)> = lists
        .into_iter()
        .flat_map(|list| list.into_iter().enumerate())
        .collect();
    entries.sort_by_key(|(position, item)| {
        let name = normalise(&item.name);
        let class = if name == term {
            0
        } else if name.starts_with(term) {
            1
        } else {
            2
        };
        (class, *position)
    });
    let mut seen = HashSet::new();
    entries
        .into_iter()
        .map(|(_, item)| item)
        .filter(|item| seen.insert(item.id.clone()))
        .collect()
}
