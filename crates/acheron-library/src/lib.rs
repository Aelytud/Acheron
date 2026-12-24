//! Local library: finds media files in the configured folders and in Seafile, reads what their names say and
//! matches them to known titles.
//!
//! [`LibraryService`] implements [`acheron_core::ports::Library`]. A scan walks the folders
//! (`walk`), compares them with the stored files (`plan`), reads the technical facts of new files
//! and looks up unmatched ones (`matching`) by the names from `parser`.

mod matching;
mod names;
mod parser;
mod pictures;
mod plan;
mod scan;
mod seafile;
mod service;
mod walk;

pub use seafile::Seafile;
pub use service::LibraryService;
