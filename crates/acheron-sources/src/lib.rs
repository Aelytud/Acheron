//! Clients of the upstream services: title data from Stremio addons ([`StremioMetadata`]) and
//! playable sources from an AIOStreams instance ([`AioStreams`]).
//!
//! Upstream URLs carry credentials. They are never logged and never part of an error.

mod aiostreams;
mod cache;
mod http;
mod json;
mod stremio;
mod text;

pub use aiostreams::AioStreams;
pub use http::http_client;
pub use stremio::StremioMetadata;
