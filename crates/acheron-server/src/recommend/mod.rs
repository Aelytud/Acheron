//! What to watch next.
//!
//! 1. [`features`] turns every title of the pool into a vector: genres and their pairs, ideas
//!    found in the text ("time travel", "heist"), rarer words, people, origin, era, length.
//! 2. [`taste`] turns what a person did into several interests, because one average of anime and
//!    crime series describes neither of them.
//! 3. [`shelves`] scores the pool against the interests, mixes the best titles so that no row
//!    shows ten times the same, and builds the rows.
//!
//! [`pool`] collects the titles in the background. Everything is computed on the server from its
//! own data; nothing about a person leaves it, and nobody sees what others watch.

mod features;
pub mod pool;
mod shelves;
mod taste;
mod themes;

pub use pool::Pool;
pub use shelves::{Shelf, Shelves};
pub use taste::{Signal, signals};
