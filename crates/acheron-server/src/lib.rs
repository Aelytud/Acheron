//! Acheron HTTP API (`/api/v1/*`), see `docs/api.md`. Middleware, auth endpoints, health and
//! metrics come from `kronos-http` / `kronos-auth`.
//!
//! `domain` holds the decisions (what to continue, which source to play) as pure functions,
//! `routes` one module per resource.

mod access;
mod domain;
mod error;
mod media;
mod openapi;
mod recommend;
mod routes;
mod sessions;
mod source_check;
mod state;
mod titles;
mod tokens;

pub use recommend::Pool;
pub use routes::router;
pub use sessions::Sessions;
pub use source_check::SourceCheck;
pub use state::{AppState, Canvases};
pub use tokens::StoreTokenVerifier;
