//! Local library: finds media files in the configured folders, reads what their names say and
//! matches them to known titles.
//!
//! [`LibraryService`] implements [`acheron_core::ports::Library`]. A scan walks the folders
//! (`walk`), compares them with the stored files (`plan`), reads the technical facts of new files
//! and looks up unmatched ones (`matching`) by the names from `parser`.

mod matching;
mod names;
mod parser;
mod plan;
mod scan;
mod service;
mod walk;

pub use service::LibraryService;
