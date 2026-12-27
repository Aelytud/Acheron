use std::collections::BTreeMap;

use acheron_core::media::{
    FileScenes, Focus, ImageInfo, ImageSlot, LOCAL_PREFIX, LibraryFile, MediaKind, Scene,
    TitleEdit, TitleExtra, TitleImage, TitleSummary,
};
use acheron_core::ports::Store;
use acheron_core::user::{
    ApiToken, MAX_PEOPLE, Opinion, Person, Preferences, Progress, SeenTitle, TierList, TierTitle,
    WatchlistEntry, person_key,
};
use acheron_core::{CoreError, CoreResult};
use anyhow::Context as _;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::{local_file_id, micros, no_room};

/// The schema comes from [`crate::MIGRATIONS`].
#[derive(Clone)]
pub struct PostgresStore {
    pool: PgPool,
}

impl PostgresStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Edits and pictures of one title or of all, ordered by title id.
    async fn extras(&self, title_id: Option<&str>) -> CoreResult<Vec<TitleExtra>> {
        let edits = sqlx::query(
            "SELECT title_id, edit FROM title_edits WHERE $1::TEXT IS NULL OR title_id = $1",
        )
        .bind(title_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let images = sqlx::query(
            "SELECT title_id, slot, automatic, focus_x, focus_y, revision, updated_at
             FROM title_images
             WHERE $1::TEXT IS NULL OR title_id = $1 ORDER BY slot DESC",
        )
        .bind(title_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut extras: BTreeMap<String, TitleExtra> = BTreeMap::new();
        for row in &edits {
            let id: String = row.try_get("title_id").map_err(db_error)?;
            let Json(edit) = row.try_get("edit").map_err(db_error)?;
            extras.entry(id).or_default().edit = edit;
        }
        for row in &images {
            let id: String = row.try_get("title_id").map_err(db_error)?;
            let slot: &str = row.try_get("slot").map_err(db_error)?;
            let slot = ImageSlot::parse(slot).context("unknown picture slot")?;
            extras.entry(id).or_default().images.push(ImageInfo {
                slot,
                automatic: row.try_get("automatic").map_err(db_error)?,
                focus: focus(row)?,
                revision: row.try_get("revision").map_err(db_error)?,
                updated_at: row.try_get("updated_at").map_err(db_error)?,
            });
        }
        Ok(extras
            .into_iter()
            .map(|(title_id, extra)| TitleExtra { title_id, ..extra })
            .collect())
    }
}

fn focus(row: &PgRow) -> CoreResult<Option<Focus>> {
    let part = |name: &str| -> CoreResult<Option<u8>> {
        let value: Option<i16> = row.try_get(name).map_err(db_error)?;
        Ok(value.and_then(|v| u8::try_from(v).ok()))
    };
    Ok(part("focus_x")?
        .zip(part("focus_y")?)
        .map(|(x, y)| Focus { x, y }))
}

macro_rules! progress_columns {
    () => {
        "title_id, video_id, kind, season, episode, name, episode_name, poster, background, \
         position_secs, duration_secs, watched, binge_group, updated_at"
    };
}

/// Newest first; a season marked as watched at once has equal times, there the last episode
/// counts. `COLLATE "C"` is the byte order of Rust.
macro_rules! progress_order {
    () => {
        "updated_at DESC, season DESC NULLS LAST, episode DESC NULLS LAST, \
         title_id COLLATE \"C\", video_id COLLATE \"C\""
    };
}

macro_rules! file_columns {
    () => {
        "id, folder, path, size_bytes, modified_at, added_at, duration_secs, resolution, \
         video_codec, audio_languages, parsed_name, parsed_year, kind, season, episode, title_id, \
         title_name, title_poster, match_locked, missing_since"
    };
}

#[async_trait]
impl Store for PostgresStore {
    async fn save_progress(&self, user: &str, progress: &Progress) -> CoreResult<()> {
        sqlx::query(concat!(
            "INSERT INTO progress (subject, ",
            progress_columns!(),
            ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
             ON CONFLICT (subject, title_id, video_id) DO UPDATE SET
               kind = EXCLUDED.kind,
               season = EXCLUDED.season,
               episode = EXCLUDED.episode,
               name = EXCLUDED.name,
               episode_name = EXCLUDED.episode_name,
               poster = EXCLUDED.poster,
               background = EXCLUDED.background,
               position_secs = EXCLUDED.position_secs,
               duration_secs = EXCLUDED.duration_secs,
               watched = EXCLUDED.watched,
               binge_group = EXCLUDED.binge_group,
               updated_at = EXCLUDED.updated_at"
        ))
        .bind(user)
        .bind(&progress.title_id)
        .bind(&progress.video_id)
        .bind(progress.kind.as_str())
        .bind(progress.season.map(i64::from))
        .bind(progress.episode.map(i64::from))
        .bind(&progress.name)
        .bind(&progress.episode_name)
        .bind(&progress.poster)
        .bind(&progress.background)
        .bind(progress.position_secs)
        .bind(progress.duration_secs)
        .bind(progress.watched)
        .bind(&progress.binge_group)
        .bind(micros(progress.updated_at))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn title_progress(&self, user: &str, title_id: &str) -> CoreResult<Vec<Progress>> {
        let rows = sqlx::query(concat!(
            "SELECT ",
            progress_columns!(),
            " FROM progress WHERE subject = $1 AND title_id = $2 ORDER BY ",
            progress_order!()
        ))
        .bind(user)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(progress).collect()
    }

    async fn recent_progress(&self, user: &str, limit: u32) -> CoreResult<Vec<Progress>> {
        let rows = sqlx::query(concat!(
            "SELECT * FROM (SELECT DISTINCT ON (title_id COLLATE \"C\") ",
            progress_columns!(),
            " FROM progress WHERE subject = $1 ORDER BY title_id COLLATE \"C\", ",
            progress_order!(),
            ") latest
             WHERE NOT EXISTS (
               SELECT 1 FROM hidden_titles h
               WHERE h.subject = $1 AND h.title_id = latest.title_id
                 AND h.hidden_at >= latest.updated_at)
             ORDER BY ",
            progress_order!(),
            " LIMIT $2"
        ))
        .bind(user)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(progress).collect()
    }

    async fn seen_titles(&self, user: &str) -> CoreResult<Vec<SeenTitle>> {
        let rows = sqlx::query(concat!(
            "SELECT * FROM (SELECT DISTINCT ON (title_id COLLATE \"C\") ",
            progress_columns!(),
            ", COUNT(*) FILTER (WHERE watched) OVER (PARTITION BY title_id COLLATE \"C\") AS seen
              FROM progress WHERE subject = $1 ORDER BY title_id COLLATE \"C\", ",
            progress_order!(),
            ") latest ORDER BY ",
            progress_order!(),
        ))
        .bind(user)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter()
            .map(|row| {
                let watched: i64 = row.try_get("seen").map_err(db_error)?;
                Ok(SeenTitle {
                    latest: progress(row)?,
                    watched: u32::try_from(watched).unwrap_or(u32::MAX),
                })
            })
            .collect()
    }

    async fn tier_list(&self, user: &str) -> CoreResult<TierList> {
        sqlx::query("SELECT tiers, share, owner_name FROM tier_lists WHERE subject = $1")
            .bind(user)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .map_or_else(|| Ok(TierList::default()), |row| tier_list(&row))
    }

    async fn save_tiers(&self, user: &str, titles: &[TierTitle]) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO tier_lists (subject, tiers, updated_at) VALUES ($1, $2, NOW())
             ON CONFLICT (subject) DO UPDATE SET tiers = EXCLUDED.tiers, updated_at = NOW()",
        )
        .bind(user)
        .bind(Json(titles))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn share_tiers(&self, user: &str, share: Option<Uuid>, name: &str) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO tier_lists (subject, tiers, share, owner_name, updated_at)
             VALUES ($1, '[]', $2, $3, NOW())
             ON CONFLICT (subject) DO UPDATE SET
               share = EXCLUDED.share, owner_name = EXCLUDED.owner_name",
        )
        .bind(user)
        .bind(share)
        .bind(name)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn shared_tiers(&self, share: Uuid) -> CoreResult<TierList> {
        let row = sqlx::query("SELECT tiers, share, owner_name FROM tier_lists WHERE share = $1")
            .bind(share)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or_else(|| CoreError::NotFound("Tier list".into()))?;
        tier_list(&row)
    }

    async fn hide_from_continue(
        &self,
        user: &str,
        title_id: &str,
        at: DateTime<Utc>,
    ) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO hidden_titles (subject, title_id, hidden_at) VALUES ($1, $2, $3)
             ON CONFLICT (subject, title_id) DO UPDATE SET hidden_at = EXCLUDED.hidden_at",
        )
        .bind(user)
        .bind(title_id)
        .bind(micros(at))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn history(
        &self,
        user: &str,
        before: Option<DateTime<Utc>>,
        limit: u32,
    ) -> CoreResult<Vec<Progress>> {
        let rows = sqlx::query(concat!(
            "SELECT ",
            progress_columns!(),
            " FROM progress
             WHERE subject = $1 AND ($2::timestamptz IS NULL OR updated_at < $2)
             ORDER BY ",
            progress_order!(),
            " LIMIT $3"
        ))
        .bind(user)
        .bind(before.map(micros))
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(progress).collect()
    }

    async fn delete_progress(
        &self,
        user: &str,
        title_id: &str,
        video_id: Option<&str>,
    ) -> CoreResult<()> {
        sqlx::query(
            "DELETE FROM progress
             WHERE subject = $1 AND title_id = $2 AND ($3::text IS NULL OR video_id = $3)",
        )
        .bind(user)
        .bind(title_id)
        .bind(video_id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn watchlist(&self, user: &str) -> CoreResult<Vec<WatchlistEntry>> {
        let rows = sqlx::query(
            "SELECT title, added_at FROM watchlist WHERE subject = $1
             ORDER BY added_at DESC, title_id COLLATE \"C\"",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(watchlist_entry).collect()
    }

    async fn add_to_watchlist(
        &self,
        user: &str,
        title: &TitleSummary,
    ) -> CoreResult<WatchlistEntry> {
        let row = sqlx::query(
            "INSERT INTO watchlist (subject, title_id, title, added_at) VALUES ($1, $2, $3, $4)
             ON CONFLICT (subject, title_id) DO UPDATE SET title = EXCLUDED.title
             RETURNING title, added_at",
        )
        .bind(user)
        .bind(&title.id)
        .bind(Json(title))
        .bind(micros(Utc::now()))
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        watchlist_entry(&row)
    }

    async fn remove_from_watchlist(&self, user: &str, title_id: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM watchlist WHERE subject = $1 AND title_id = $2")
            .bind(user)
            .bind(title_id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn preferences(&self, user: &str) -> CoreResult<Preferences> {
        let stored: Option<Json<Preferences>> =
            sqlx::query_scalar("SELECT preferences FROM preferences WHERE subject = $1")
                .bind(user)
                .fetch_optional(&self.pool)
                .await
                .map_err(db_error)?;
        Ok(stored.map_or_default(|p| p.0))
    }

    async fn save_preferences(&self, user: &str, prefs: &Preferences) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO preferences (subject, preferences) VALUES ($1, $2)
             ON CONFLICT (subject) DO UPDATE SET preferences = EXCLUDED.preferences",
        )
        .bind(user)
        .bind(Json(prefs))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn library_files(&self) -> CoreResult<Vec<LibraryFile>> {
        let rows = sqlx::query(concat!(
            "SELECT ",
            file_columns!(),
            " FROM library_files WHERE missing_since IS NULL
             ORDER BY folder COLLATE \"C\", path COLLATE \"C\""
        ))
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(library_file).collect()
    }

    async fn library_files_with_missing(&self) -> CoreResult<Vec<LibraryFile>> {
        let rows = sqlx::query(concat!(
            "SELECT ",
            file_columns!(),
            " FROM library_files ORDER BY folder COLLATE \"C\", path COLLATE \"C\""
        ))
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(library_file).collect()
    }

    async fn library_file(&self, id: Uuid) -> CoreResult<LibraryFile> {
        let row = sqlx::query(concat!(
            "SELECT ",
            file_columns!(),
            " FROM library_files WHERE id = $1 AND missing_since IS NULL"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or_else(|| CoreError::NotFound("Library file".into()))?;
        library_file(&row)
    }

    async fn title_files(&self, title_id: &str) -> CoreResult<Vec<LibraryFile>> {
        let rows = sqlx::query(concat!(
            "SELECT ",
            file_columns!(),
            " FROM library_files
             WHERE missing_since IS NULL
               AND (title_id = $1 OR (id = $2 AND title_id IS NULL))
             ORDER BY season NULLS LAST, episode NULLS LAST,
                      folder COLLATE \"C\", path COLLATE \"C\""
        ))
        .bind(title_id)
        .bind(local_file_id(title_id))
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(library_file).collect()
    }

    async fn upsert_library_file(&self, file: &LibraryFile) -> CoreResult<()> {
        let size = i64::try_from(file.size_bytes).context("file size out of range")?;
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query("DELETE FROM library_files WHERE id = $1 OR (folder = $2 AND path = $3)")
            .bind(file.id)
            .bind(&file.folder)
            .bind(&file.path)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query(concat!(
            "INSERT INTO library_files (",
            file_columns!(),
            ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                       $17, $18, $19, $20)"
        ))
        .bind(file.id)
        .bind(&file.folder)
        .bind(&file.path)
        .bind(size)
        .bind(micros(file.modified_at))
        .bind(micros(file.added_at))
        .bind(file.duration_secs)
        .bind(&file.resolution)
        .bind(&file.video_codec)
        .bind(&file.audio_languages)
        .bind(&file.parsed_name)
        .bind(file.parsed_year.map(i32::from))
        .bind(file.kind.as_str())
        .bind(file.season.map(i64::from))
        .bind(file.episode.map(i64::from))
        .bind(&file.title_id)
        .bind(&file.title_name)
        .bind(&file.title_poster)
        .bind(file.match_locked)
        .bind(file.missing_since.map(micros))
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn mark_library_files_missing(
        &self,
        ids: &[Uuid],
        since: DateTime<Utc>,
    ) -> CoreResult<()> {
        sqlx::query(
            "UPDATE library_files SET missing_since = $2
             WHERE id = ANY($1) AND missing_since IS NULL",
        )
        .bind(ids)
        .bind(micros(since))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn remove_library_files(&self, ids: &[Uuid]) -> CoreResult<()> {
        sqlx::query("DELETE FROM library_files WHERE id = ANY($1)")
            .bind(ids)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        // Unmatched files are their own titles; what was added to them goes with them.
        let titles: Vec<_> = ids.iter().map(|id| format!("{LOCAL_PREFIX}{id}")).collect();
        for query in [
            "DELETE FROM title_edits WHERE title_id = ANY($1)",
            "DELETE FROM title_images WHERE title_id = ANY($1)",
        ] {
            sqlx::query(query)
                .bind(&titles)
                .execute(&self.pool)
                .await
                .map_err(db_error)?;
        }
        sqlx::query("DELETE FROM scene_files WHERE file_id = ANY($1)")
            .bind(ids)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn title_extras(&self) -> CoreResult<Vec<TitleExtra>> {
        self.extras(None).await
    }

    async fn title_extra(&self, title_id: &str) -> CoreResult<TitleExtra> {
        let found = self.extras(Some(title_id)).await?.into_iter().next();
        Ok(found.unwrap_or_else(|| TitleExtra {
            title_id: title_id.to_owned(),
            ..TitleExtra::default()
        }))
    }

    async fn save_title_edit(&self, title_id: &str, edit: &TitleEdit) -> CoreResult<()> {
        if *edit == TitleEdit::default() {
            sqlx::query("DELETE FROM title_edits WHERE title_id = $1")
                .bind(title_id)
                .execute(&self.pool)
                .await
                .map_err(db_error)?;
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO title_edits (title_id, edit, updated_at) VALUES ($1, $2, NOW())
             ON CONFLICT (title_id) DO UPDATE SET edit = EXCLUDED.edit, updated_at = NOW()",
        )
        .bind(title_id)
        .bind(Json(edit))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn title_image(&self, title_id: &str, slot: ImageSlot) -> CoreResult<TitleImage> {
        let row = sqlx::query(
            "SELECT content_type, bytes, automatic, focus_x, focus_y, revision, updated_at
             FROM title_images WHERE title_id = $1 AND slot = $2",
        )
        .bind(title_id)
        .bind(slot.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or_else(|| CoreError::NotFound("Picture".into()))?;
        Ok(TitleImage {
            content_type: row.try_get("content_type").map_err(db_error)?,
            bytes: row.try_get("bytes").map_err(db_error)?,
            automatic: row.try_get("automatic").map_err(db_error)?,
            focus: focus(&row)?,
            revision: row.try_get("revision").map_err(db_error)?,
            updated_at: row.try_get("updated_at").map_err(db_error)?,
        })
    }

    async fn save_title_image(
        &self,
        title_id: &str,
        slot: ImageSlot,
        image: &TitleImage,
    ) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO title_images (title_id, slot, content_type, bytes, automatic, focus_x,
                                       focus_y, revision, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (title_id, slot) DO UPDATE SET
               content_type = EXCLUDED.content_type,
               bytes = EXCLUDED.bytes,
               automatic = EXCLUDED.automatic,
               focus_x = EXCLUDED.focus_x,
               focus_y = EXCLUDED.focus_y,
               revision = EXCLUDED.revision,
               updated_at = EXCLUDED.updated_at
             WHERE title_images.automatic OR NOT EXCLUDED.automatic",
        )
        .bind(title_id)
        .bind(slot.as_str())
        .bind(&image.content_type)
        .bind(&image.bytes)
        .bind(image.automatic)
        .bind(image.focus.map(|f| i16::from(f.x)))
        .bind(image.focus.map(|f| i16::from(f.y)))
        .bind(image.revision)
        .bind(micros(image.updated_at))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn remove_title_image(&self, title_id: &str, slot: ImageSlot) -> CoreResult<()> {
        sqlx::query("DELETE FROM title_images WHERE title_id = $1 AND slot = $2")
            .bind(title_id)
            .bind(slot.as_str())
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn files_with_scenes(&self) -> CoreResult<Vec<(Uuid, DateTime<Utc>)>> {
        sqlx::query_as("SELECT file_id, modified_at FROM scene_files")
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)
    }

    async fn scenes(&self, files: &[Uuid]) -> CoreResult<Vec<FileScenes>> {
        let found: Vec<(Uuid, DateTime<Utc>)> =
            sqlx::query_as("SELECT file_id, modified_at FROM scene_files WHERE file_id = ANY($1)")
                .bind(files)
                .fetch_all(&self.pool)
                .await
                .map_err(db_error)?;
        let scenes: Vec<(Uuid, f64, Option<String>)> = sqlx::query_as(
            "SELECT file_id, at_secs, title FROM scenes WHERE file_id = ANY($1) ORDER BY place",
        )
        .bind(files)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(found
            .into_iter()
            .map(|(file_id, modified_at)| FileScenes {
                file_id,
                modified_at,
                scenes: scenes
                    .iter()
                    .filter(|(file, ..)| *file == file_id)
                    .map(|(_, at_secs, title)| Scene {
                        at_secs: *at_secs,
                        title: title.clone(),
                    })
                    .collect(),
            })
            .collect())
    }

    async fn scene_picture(&self, file: Uuid, place: u16) -> CoreResult<Vec<u8>> {
        sqlx::query_scalar("SELECT bytes FROM scenes WHERE file_id = $1 AND place = $2")
            .bind(file)
            .bind(i32::from(place))
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or_else(|| CoreError::NotFound("Picture".into()))
    }

    async fn save_scenes(&self, scenes: &FileScenes, pictures: &[Vec<u8>]) -> CoreResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query("DELETE FROM scene_files WHERE file_id = $1")
            .bind(scenes.file_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("INSERT INTO scene_files (file_id, modified_at) VALUES ($1, $2)")
            .bind(scenes.file_id)
            .bind(micros(scenes.modified_at))
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        for (place, (scene, bytes)) in (0_i16..).zip(scenes.scenes.iter().zip(pictures)) {
            sqlx::query(
                "INSERT INTO scenes (file_id, place, at_secs, title, bytes)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(scenes.file_id)
            .bind(place)
            .bind(scene.at_secs)
            .bind(&scene.title)
            .bind(bytes)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        tx.commit().await.map_err(db_error)
    }

    async fn folder_groups(&self) -> CoreResult<Vec<(String, String)>> {
        sqlx::query_as(
            "SELECT folder, group_name FROM folder_groups
             ORDER BY folder COLLATE \"C\", group_name COLLATE \"C\"",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)
    }

    async fn folders_of(&self, groups: &[String]) -> CoreResult<Vec<String>> {
        sqlx::query_scalar(
            "SELECT folder FROM folder_groups WHERE group_name = ANY($1)
             GROUP BY folder ORDER BY folder COLLATE \"C\"",
        )
        .bind(groups)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)
    }

    async fn save_folder_groups(&self, folder: &str, groups: &[String]) -> CoreResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query("DELETE FROM folder_groups WHERE folder = $1")
            .bind(folder)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO folder_groups (folder, group_name)
             SELECT DISTINCT $1, g FROM unnest($2::TEXT[]) g ON CONFLICT DO NOTHING",
        )
        .bind(folder)
        .bind(groups)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn people(&self, subject: &str) -> CoreResult<Vec<Person>> {
        let rows = sqlx::query(
            "SELECT id, name, color FROM people WHERE subject = $1 ORDER BY created_at, id",
        )
        .bind(subject)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter()
            .map(|row| {
                let color: i16 = row.try_get("color").map_err(db_error)?;
                Ok(Person {
                    id: row.try_get("id").map_err(db_error)?,
                    name: row.try_get("name").map_err(db_error)?,
                    color: u8::try_from(color).unwrap_or_default(),
                })
            })
            .collect()
    }

    async fn save_person(&self, subject: &str, person: &Person) -> CoreResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        // Two at once would both see the last free place.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 7))")
            .bind(subject)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        let others: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM people WHERE subject = $1 AND id <> $2 AND id <> $3",
        )
        .bind(subject)
        .bind(person.id)
        .bind(Uuid::nil())
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        let is_known: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM people WHERE subject = $1 AND id = $2)",
        )
        .bind(subject)
        .bind(person.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        let others = usize::try_from(others).unwrap_or(usize::MAX);
        if !is_known && !person.id.is_nil() && others >= MAX_PEOPLE - 1 {
            return Err(no_room());
        }
        sqlx::query(
            "INSERT INTO people (subject, id, name, color) VALUES ($1, $2, $3, $4)
             ON CONFLICT (subject, id) DO UPDATE SET name = EXCLUDED.name, color = EXCLUDED.color",
        )
        .bind(subject)
        .bind(person.id)
        .bind(&person.name)
        .bind(i16::from(person.color))
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn remove_person(&self, subject: &str, id: Uuid) -> CoreResult<()> {
        let key = person_key(subject, id);
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        for delete in [
            "DELETE FROM progress WHERE subject = $1",
            "DELETE FROM hidden_titles WHERE subject = $1",
            "DELETE FROM watchlist WHERE subject = $1",
            "DELETE FROM preferences WHERE subject = $1",
            "DELETE FROM opinions WHERE subject = $1",
            "DELETE FROM tier_lists WHERE subject = $1",
        ] {
            sqlx::query(delete)
                .bind(&key)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
        sqlx::query("DELETE FROM people WHERE subject = $1 AND id = $2")
            .bind(subject)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn opinions(&self, user: &str) -> CoreResult<Vec<Opinion>> {
        let rows = sqlx::query(
            "SELECT title_id, kind, liked, updated_at FROM opinions WHERE subject = $1
             ORDER BY updated_at DESC, title_id COLLATE \"C\"",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter()
            .map(|row| {
                Ok(Opinion {
                    title_id: row.try_get("title_id").map_err(db_error)?,
                    kind: kind(row)?,
                    liked: row.try_get("liked").map_err(db_error)?,
                    updated_at: row.try_get("updated_at").map_err(db_error)?,
                })
            })
            .collect()
    }

    async fn save_opinion(&self, user: &str, opinion: &Opinion) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO opinions (subject, title_id, kind, liked, updated_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (subject, title_id) DO UPDATE SET
               kind = EXCLUDED.kind, liked = EXCLUDED.liked, updated_at = EXCLUDED.updated_at",
        )
        .bind(user)
        .bind(&opinion.title_id)
        .bind(opinion.kind.as_str())
        .bind(opinion.liked)
        .bind(micros(opinion.updated_at))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn remove_opinion(&self, user: &str, title_id: &str) -> CoreResult<()> {
        sqlx::query("DELETE FROM opinions WHERE subject = $1 AND title_id = $2")
            .bind(user)
            .bind(title_id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn list_tokens(&self, user: &str) -> CoreResult<Vec<ApiToken>> {
        let rows = sqlx::query(
            "SELECT id, name, token_prefix, scopes, created_at, expires_at, last_used_at
             FROM api_tokens WHERE subject = $1 ORDER BY created_at DESC, id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(api_token).collect()
    }

    async fn create_token(
        &self,
        user: &str,
        token: &ApiToken,
        hash: &str,
        principal: &serde_json::Value,
    ) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO api_tokens
               (id, subject, name, token_prefix, token_hash, scopes, principal, created_at,
                expires_at, last_used_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(token.id)
        .bind(user)
        .bind(&token.name)
        .bind(&token.token_prefix)
        .bind(hash)
        .bind(&token.scopes)
        .bind(principal)
        .bind(micros(token.created_at))
        .bind(token.expires_at.map(micros))
        .bind(token.last_used_at.map(micros))
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn delete_token(&self, user: &str, id: Uuid) -> CoreResult<()> {
        let deleted = sqlx::query("DELETE FROM api_tokens WHERE id = $1 AND subject = $2")
            .bind(id)
            .bind(user)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        if deleted.rows_affected() == 0 {
            return Err(CoreError::NotFound("API token".into()));
        }
        Ok(())
    }

    async fn find_token(&self, hash: &str) -> CoreResult<Option<serde_json::Value>> {
        sqlx::query_scalar(
            "UPDATE api_tokens SET last_used_at = $2
             WHERE token_hash = $1 AND (expires_at IS NULL OR expires_at > $2)
             RETURNING principal",
        )
        .bind(hash)
        .bind(micros(Utc::now()))
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)
    }
}

fn tier_list(row: &PgRow) -> CoreResult<TierList> {
    let titles: Json<Vec<TierTitle>> = row.try_get("tiers").map_err(db_error)?;
    Ok(TierList {
        titles: titles.0,
        share: row.try_get("share").map_err(db_error)?,
        owner_name: row.try_get("owner_name").map_err(db_error)?,
    })
}

fn db_error(error: sqlx::Error) -> CoreError {
    match &error {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            CoreError::Conflict("This entry already exists".into())
        }
        // Class 22 "data exception", e.g. a NUL character in an id from the URL.
        sqlx::Error::Database(db) if db.code().is_some_and(|c| c.starts_with("22")) => {
            CoreError::Invalid("The request contains characters that cannot be stored".into())
        }
        _ => CoreError::Internal(anyhow::Error::new(error).context("database query failed")),
    }
}

fn number(row: &PgRow, column: &str) -> CoreResult<Option<u32>> {
    let number: Option<i64> = row.try_get(column).map_err(db_error)?;
    Ok(number
        .map(u32::try_from)
        .transpose()
        .with_context(|| format!("{column} out of range"))?)
}

fn kind(row: &PgRow) -> CoreResult<MediaKind> {
    let kind: String = row.try_get("kind").map_err(db_error)?;
    Ok(MediaKind::parse(&kind).context("unknown media kind in the database")?)
}

fn progress(row: &PgRow) -> CoreResult<Progress> {
    Ok(Progress {
        title_id: row.try_get("title_id").map_err(db_error)?,
        kind: kind(row)?,
        video_id: row.try_get("video_id").map_err(db_error)?,
        season: number(row, "season")?,
        episode: number(row, "episode")?,
        name: row.try_get("name").map_err(db_error)?,
        episode_name: row.try_get("episode_name").map_err(db_error)?,
        poster: row.try_get("poster").map_err(db_error)?,
        background: row.try_get("background").map_err(db_error)?,
        position_secs: row.try_get("position_secs").map_err(db_error)?,
        duration_secs: row.try_get("duration_secs").map_err(db_error)?,
        watched: row.try_get("watched").map_err(db_error)?,
        binge_group: row.try_get("binge_group").map_err(db_error)?,
        updated_at: row.try_get("updated_at").map_err(db_error)?,
    })
}

fn watchlist_entry(row: &PgRow) -> CoreResult<WatchlistEntry> {
    let title: Json<TitleSummary> = row.try_get("title").map_err(db_error)?;
    Ok(WatchlistEntry {
        title: title.0,
        added_at: row.try_get("added_at").map_err(db_error)?,
    })
}

fn library_file(row: &PgRow) -> CoreResult<LibraryFile> {
    let size: i64 = row.try_get("size_bytes").map_err(db_error)?;
    let year: Option<i32> = row.try_get("parsed_year").map_err(db_error)?;
    Ok(LibraryFile {
        id: row.try_get("id").map_err(db_error)?,
        folder: row.try_get("folder").map_err(db_error)?,
        path: row.try_get("path").map_err(db_error)?,
        size_bytes: u64::try_from(size).context("size_bytes out of range")?,
        modified_at: row.try_get("modified_at").map_err(db_error)?,
        added_at: row.try_get("added_at").map_err(db_error)?,
        duration_secs: row.try_get("duration_secs").map_err(db_error)?,
        resolution: row.try_get("resolution").map_err(db_error)?,
        video_codec: row.try_get("video_codec").map_err(db_error)?,
        audio_languages: row.try_get("audio_languages").map_err(db_error)?,
        parsed_name: row.try_get("parsed_name").map_err(db_error)?,
        parsed_year: year
            .map(u16::try_from)
            .transpose()
            .context("parsed_year out of range")?,
        kind: kind(row)?,
        season: number(row, "season")?,
        episode: number(row, "episode")?,
        title_id: row.try_get("title_id").map_err(db_error)?,
        title_name: row.try_get("title_name").map_err(db_error)?,
        title_poster: row.try_get("title_poster").map_err(db_error)?,
        match_locked: row.try_get("match_locked").map_err(db_error)?,
        missing_since: row.try_get("missing_since").map_err(db_error)?,
    })
}

fn api_token(row: &PgRow) -> CoreResult<ApiToken> {
    Ok(ApiToken {
        id: row.try_get("id").map_err(db_error)?,
        name: row.try_get("name").map_err(db_error)?,
        token_prefix: row.try_get("token_prefix").map_err(db_error)?,
        scopes: row.try_get("scopes").map_err(db_error)?,
        created_at: row.try_get("created_at").map_err(db_error)?,
        expires_at: row.try_get("expires_at").map_err(db_error)?,
        last_used_at: row.try_get("last_used_at").map_err(db_error)?,
    })
}
