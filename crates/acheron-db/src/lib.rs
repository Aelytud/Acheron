//! Persistence of Acheron: [`PostgresStore`] and, without a database, [`MemoryStore`].
//!
//! Both behave the same; `tests/contract.rs` runs one suite against each of them. Choices the
//! trait leaves open:
//! - Times have the precision of PostgreSQL (microseconds).
//! - Entries with the same time are ordered by the later episode first.
//! - Adding a title to the watchlist again refreshes its data and keeps its place.
//! - `title_files` also accepts the `local:<file id>` id of an unmatched file.
//! - `upsert_library_file` replaces the row with the same id as well, so a file can move.
//! - Removing something that is not there is fine, except for API tokens (`NotFound`).

mod memory;
mod postgres;
mod rbac;

pub use memory::MemoryStore;
pub use postgres::PostgresStore;
pub use rbac::PostgresRbacStore;

use acheron_core::media::LOCAL_PREFIX;
use chrono::{DateTime, SubsecRound, Utc};
use uuid::Uuid;

/// Schema, applied with `kronos_db::migrate`.
pub static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

fn micros(time: DateTime<Utc>) -> DateTime<Utc> {
    time.trunc_subsecs(6)
}

/// File id of a `local:` title id.
fn local_file_id(title_id: &str) -> Option<Uuid> {
    title_id.strip_prefix(LOCAL_PREFIX)?.parse().ok()
}

fn no_room() -> acheron_core::CoreError {
    let max = acheron_core::user::MAX_PEOPLE;
    acheron_core::CoreError::Conflict(format!("There is room for {max} people"))
}
