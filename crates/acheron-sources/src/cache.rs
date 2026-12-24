//! Caches that keep poor results only for a moment.

use std::hash::Hash;
use std::time::{Duration, Instant};

use moka::Expiry;
use moka::future::Cache;
use moka::policy::EvictionPolicy;

/// Lifetime of empty or incomplete results.
const POOR_TTL: Duration = Duration::from_secs(20);

struct ByQuality<V> {
    ttl: Duration,
    is_poor: fn(&V) -> bool,
}

impl<K, V> Expiry<K, V> for ByQuality<V> {
    fn expire_after_create(&self, _: &K, value: &V, _: Instant) -> Option<Duration> {
        Some(if (self.is_poor)(value) {
            self.ttl.min(POOR_TTL)
        } else {
            self.ttl
        })
    }
}

/// Cache whose entries live for `ttl`, or [`POOR_TTL`] if `is_poor` says so.
pub fn by_quality<K, V>(capacity: u64, ttl: Duration, is_poor: fn(&V) -> bool) -> Cache<K, V>
where
    K: Hash + Eq + Send + Sync + 'static,
    V: Clone + Send + Sync + 'static,
{
    Cache::builder()
        .max_capacity(capacity)
        .eviction_policy(EvictionPolicy::lru())
        .expire_after(ByQuality { ttl, is_poor })
        .build()
}

/// Cache with one lifetime for all entries. New entries always win over old ones.
pub fn plain<K, V>(capacity: u64, ttl: Duration) -> Cache<K, V>
where
    K: Hash + Eq + Send + Sync + 'static,
    V: Clone + Send + Sync + 'static,
{
    Cache::builder()
        .max_capacity(capacity)
        .eviction_policy(EvictionPolicy::lru())
        .time_to_live(ttl)
        .build()
}
