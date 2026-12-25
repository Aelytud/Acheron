//! Acheron domain model and configuration. No HTTP, no database driver, no process handling.
//!
//! The traits in [`ports`] are the seams between the crates: `acheron-sources` implements
//! [`ports::Metadata`] and [`ports::StreamSource`], `acheron-playback` implements
//! [`ports::Player`], `acheron-library` implements [`ports::Library`], `acheron-db` implements
//! [`ports::Store`]. `acheron-server` only knows the traits, `acheron-cli` wires them.

pub mod access;
pub mod config;
pub mod language;
pub mod media;
pub mod playback;
pub mod ports;
pub mod stream;
pub mod user;

pub use config::Config;
pub use ports::{CoreError, CoreResult};
