use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use acheron_core::media::{
    FileScenes, ImageInfo, ImageSlot, LibraryFile, TitleEdit, TitleExtra, TitleImage, TitleSummary,
};
use acheron_core::ports::Store;
use acheron_core::user::{
    ApiToken, MAX_PEOPLE, Opinion, Person, Preferences, Progress, SeenTitle, TierList, TierTitle,
    WatchlistEntry, person_key,
};
use acheron_core::{CoreError, CoreResult};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::{local_file_id, micros, no_room};

/// Keeps everything in memory; lost on restart.
#[derive(Default)]
pub struct MemoryStore {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    users: HashMap<String, User>,
    files: BTreeMap<Uuid, LibraryFile>,
    tokens: Vec<StoredToken>,
    folder_groups: BTreeSet<(String, String)>,
    people: HashMap<String, Vec<Person>>,
    edits: BTreeMap<String, TitleEdit>,
    images: BTreeMap<(String, ImageSlot), TitleImage>,
    scenes: BTreeMap<Uuid, (FileScenes, Vec<Vec<u8>>)>,
}

#[derive(Default)]
struct User {
    /// Keyed by title and video.
    progress: BTreeMap<(String, String), Progress>,
    /// Time of hiding by title.
    hidden: HashMap<String, DateTime<Utc>>,
    watchlist: BTreeMap<String, WatchlistEntry>,
    preferences: Option<Preferences>,
    opinions: BTreeMap<String, Opinion>,
    tiers: TierList,
}

struct StoredToken {
    user: String,
    hash: String,
    principal: serde_json::Value,
    token: ApiToken,
}

impl State {
    fn extra(&self, title_id: &str) -> TitleExtra {
        TitleExtra {
            title_id: title_id.to_owned(),
            edit: self.edits.get(title_id).cloned().unwrap_or_default(),
            images: ImageSlot::ALL
                .into_iter()
                .filter_map(|slot| {
                    let image = self.images.get(&(title_id.to_owned(), slot))?;
                    Some(ImageInfo {
                        slot,
                        automatic: image.automatic,
                        focus: image.focus,
                        revision: image.revision,
                        updated_at: image.updated_at,
                    })
                })
                .collect(),
        }
    }
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Progress entries of a user, newest first.
    fn progress(&self, user: &str) -> Vec<Progress> {
        let mut entries: Vec<Progress> = self
            .state()
            .users
            .get(user)
            .map_or_default(|u| u.progress.values().cloned().collect());
        // The sort is stable: ties stay ordered by title and video id.
        entries.sort_by_key(|p| Reverse((p.updated_at, p.season, p.episode)));
        entries
    }
}

fn length(limit: u32) -> usize {
    usize::try_from(limit).unwrap_or(usize::MAX)
}

#[async_trait]
impl Store for MemoryStore {
    async fn save_progress(&self, user: &str, progress: &Progress) -> CoreResult<()> {
        let mut progress = progress.clone();
        progress.updated_at = micros(progress.updated_at);
        self.state()
            .users
            .entry(user.to_owned())
            .or_default()
            .progress
            .insert(
                (progress.title_id.clone(), progress.video_id.clone()),
                progress,
            );
        Ok(())
    }

    async fn title_progress(&self, user: &str, title_id: &str) -> CoreResult<Vec<Progress>> {
        let mut entries = self.progress(user);
        entries.retain(|p| p.title_id == title_id);
        Ok(entries)
    }

    async fn recent_progress(&self, user: &str, limit: u32) -> CoreResult<Vec<Progress>> {
        let mut titles = HashSet::new();
        let mut entries = self.progress(user);
        entries.retain(|p| titles.insert(p.title_id.clone()));
        if let Some(user) = self.state().users.get(user) {
            entries.retain(|p| {
                let hidden = user.hidden.get(&p.title_id);
                hidden.is_none_or(|at| p.updated_at > *at)
            });
        }
        entries.truncate(length(limit));
        Ok(entries)
    }

    async fn seen_titles(&self, user: &str) -> CoreResult<Vec<SeenTitle>> {
        let mut seen: Vec<SeenTitle> = Vec::new();
        for entry in self.progress(user) {
            let watched = u32::from(entry.watched);
            let known = seen
                .iter_mut()
                .find(|s| s.latest.title_id == entry.title_id);
            match known {
                Some(title) => title.watched += watched,
                None => seen.push(SeenTitle {
                    latest: entry,
                    watched,
                }),
            }
        }
        Ok(seen)
    }

    async fn tier_list(&self, user: &str) -> CoreResult<TierList> {
        let state = self.state();
        Ok(state.users.get(user).map_or_default(|u| u.tiers.clone()))
    }

    async fn save_tiers(&self, user: &str, titles: &[TierTitle]) -> CoreResult<()> {
        let mut state = self.state();
        state.users.entry(user.to_owned()).or_default().tiers.titles = titles.to_vec();
        Ok(())
    }

    async fn share_tiers(&self, user: &str, share: Option<Uuid>, name: &str) -> CoreResult<()> {
        let mut state = self.state();
        let tiers = &mut state.users.entry(user.to_owned()).or_default().tiers;
        tiers.share = share;
        name.clone_into(&mut tiers.owner_name);
        Ok(())
    }

    async fn shared_tiers(&self, share: Uuid) -> CoreResult<TierList> {
        self.state()
            .users
            .values()
            .find(|u| u.tiers.share == Some(share))
            .map(|u| u.tiers.clone())
            .ok_or_else(|| CoreError::NotFound("Tier list".into()))
    }

    async fn hide_from_continue(
        &self,
        user: &str,
        title_id: &str,
        at: DateTime<Utc>,
    ) -> CoreResult<()> {
        self.state()
            .users
            .entry(user.to_owned())
            .or_default()
            .hidden
            .insert(title_id.to_owned(), micros(at));
        Ok(())
    }

    async fn history(
        &self,
        user: &str,
        before: Option<DateTime<Utc>>,
        limit: u32,
    ) -> CoreResult<Vec<Progress>> {
        let mut entries = self.progress(user);
        if let Some(before) = before.map(micros) {
            entries.retain(|p| p.updated_at < before);
        }
        entries.truncate(length(limit));
        Ok(entries)
    }

    async fn delete_progress(
        &self,
        user: &str,
        title_id: &str,
        video_id: Option<&str>,
    ) -> CoreResult<()> {
        if let Some(user) = self.state().users.get_mut(user) {
            user.progress.retain(|(title, video), _| {
                title != title_id || video_id.is_some_and(|wanted| video != wanted)
            });
        }
        Ok(())
    }

    async fn watchlist(&self, user: &str) -> CoreResult<Vec<WatchlistEntry>> {
        let mut entries: Vec<WatchlistEntry> = self
            .state()
            .users
            .get(user)
            .map_or_default(|u| u.watchlist.values().cloned().collect());
        entries.sort_by_key(|e| Reverse(e.added_at));
        Ok(entries)
    }

    async fn add_to_watchlist(
        &self,
        user: &str,
        title: &TitleSummary,
    ) -> CoreResult<WatchlistEntry> {
        let mut state = self.state();
        let entry = state
            .users
            .entry(user.to_owned())
            .or_default()
            .watchlist
            .entry(title.id.clone())
            .and_modify(|e| e.title = title.clone())
            .or_insert_with(|| WatchlistEntry {
                title: title.clone(),
                added_at: micros(Utc::now()),
            });
        Ok(entry.clone())
    }

    async fn remove_from_watchlist(&self, user: &str, title_id: &str) -> CoreResult<()> {
        if let Some(user) = self.state().users.get_mut(user) {
            user.watchlist.remove(title_id);
        }
        Ok(())
    }

    async fn preferences(&self, user: &str) -> CoreResult<Preferences> {
        Ok(self
            .state()
            .users
            .get(user)
            .and_then(|u| u.preferences.clone())
            .unwrap_or_default())
    }

    async fn save_preferences(&self, user: &str, prefs: &Preferences) -> CoreResult<()> {
        self.state()
            .users
            .entry(user.to_owned())
            .or_default()
            .preferences = Some(prefs.clone());
        Ok(())
    }

    async fn library_files(&self) -> CoreResult<Vec<LibraryFile>> {
        let mut files = self.library_files_with_missing().await?;
        files.retain(|f| f.missing_since.is_none());
        Ok(files)
    }

    async fn library_files_with_missing(&self) -> CoreResult<Vec<LibraryFile>> {
        let mut files: Vec<LibraryFile> = self.state().files.values().cloned().collect();
        files.sort_by(|a, b| (&a.folder, &a.path).cmp(&(&b.folder, &b.path)));
        Ok(files)
    }

    async fn library_file(&self, id: Uuid) -> CoreResult<LibraryFile> {
        self.state()
            .files
            .get(&id)
            .filter(|f| f.missing_since.is_none())
            .cloned()
            .ok_or_else(|| CoreError::NotFound("Library file".into()))
    }

    async fn title_files(&self, title_id: &str) -> CoreResult<Vec<LibraryFile>> {
        let local = local_file_id(title_id);
        let mut files: Vec<LibraryFile> = self
            .state()
            .files
            .values()
            .filter(|f| f.missing_since.is_none())
            .filter(|f| match &f.title_id {
                Some(id) => id == title_id,
                None => local == Some(f.id),
            })
            .cloned()
            .collect();
        files.sort_by(|a, b| {
            let key = |f: &LibraryFile| {
                (
                    f.season.map_or(u64::MAX, u64::from),
                    f.episode.map_or(u64::MAX, u64::from),
                )
            };
            (key(a), &a.folder, &a.path).cmp(&(key(b), &b.folder, &b.path))
        });
        Ok(files)
    }

    async fn upsert_library_file(&self, file: &LibraryFile) -> CoreResult<()> {
        let mut file = file.clone();
        file.modified_at = micros(file.modified_at);
        file.added_at = micros(file.added_at);
        file.missing_since = file.missing_since.map(micros);
        let mut state = self.state();
        state
            .files
            .retain(|_, f| f.folder != file.folder || f.path != file.path);
        state.files.insert(file.id, file);
        Ok(())
    }

    async fn mark_library_files_missing(
        &self,
        ids: &[Uuid],
        since: DateTime<Utc>,
    ) -> CoreResult<()> {
        let mut state = self.state();
        for id in ids {
            if let Some(file) = state.files.get_mut(id) {
                file.missing_since.get_or_insert(micros(since));
            }
        }
        Ok(())
    }

    async fn remove_library_files(&self, ids: &[Uuid]) -> CoreResult<()> {
        let mut state = self.state();
        state.files.retain(|id, _| !ids.contains(id));
        let is_gone = |title: &str| local_file_id(title).is_some_and(|id| ids.contains(&id));
        state.edits.retain(|title, _| !is_gone(title));
        state.images.retain(|(title, _), _| !is_gone(title));
        state.scenes.retain(|id, _| !ids.contains(id));
        Ok(())
    }

    async fn title_extras(&self) -> CoreResult<Vec<TitleExtra>> {
        let state = self.state();
        let ids: BTreeSet<&String> = state
            .edits
            .keys()
            .chain(state.images.keys().map(|(id, _)| id))
            .collect();
        Ok(ids.into_iter().map(|id| state.extra(id)).collect())
    }

    async fn title_extra(&self, title_id: &str) -> CoreResult<TitleExtra> {
        Ok(self.state().extra(title_id))
    }

    async fn save_title_edit(&self, title_id: &str, edit: &TitleEdit) -> CoreResult<()> {
        let mut state = self.state();
        if *edit == TitleEdit::default() {
            state.edits.remove(title_id);
        } else {
            state.edits.insert(title_id.to_owned(), edit.clone());
        }
        Ok(())
    }

    async fn title_image(&self, title_id: &str, slot: ImageSlot) -> CoreResult<TitleImage> {
        self.state()
            .images
            .get(&(title_id.to_owned(), slot))
            .cloned()
            .ok_or_else(|| CoreError::NotFound("Picture".into()))
    }

    async fn save_title_image(
        &self,
        title_id: &str,
        slot: ImageSlot,
        image: &TitleImage,
    ) -> CoreResult<()> {
        let mut state = self.state();
        let key = (title_id.to_owned(), slot);
        if image.automatic && state.images.get(&key).is_some_and(|i| !i.automatic) {
            return Ok(());
        }
        let updated_at = micros(image.updated_at);
        state.images.insert(
            key,
            TitleImage {
                updated_at,
                ..image.clone()
            },
        );
        Ok(())
    }

    async fn remove_title_image(&self, title_id: &str, slot: ImageSlot) -> CoreResult<()> {
        self.state().images.remove(&(title_id.to_owned(), slot));
        Ok(())
    }

    async fn files_with_scenes(&self) -> CoreResult<Vec<(Uuid, DateTime<Utc>)>> {
        let state = self.state();
        Ok(state
            .scenes
            .values()
            .map(|(s, _)| (s.file_id, s.modified_at))
            .collect())
    }

    async fn scenes(&self, files: &[Uuid]) -> CoreResult<Vec<FileScenes>> {
        let state = self.state();
        Ok(files
            .iter()
            .filter_map(|id| state.scenes.get(id).map(|(scenes, _)| scenes.clone()))
            .collect())
    }

    async fn scene_picture(&self, file: Uuid, place: u16) -> CoreResult<Vec<u8>> {
        self.state()
            .scenes
            .get(&file)
            .and_then(|(_, pictures)| pictures.get(usize::from(place)).cloned())
            .ok_or_else(|| CoreError::NotFound("Picture".into()))
    }

    async fn save_scenes(&self, scenes: &FileScenes, pictures: &[Vec<u8>]) -> CoreResult<()> {
        let scenes = FileScenes {
            modified_at: micros(scenes.modified_at),
            ..scenes.clone()
        };
        self.state()
            .scenes
            .insert(scenes.file_id, (scenes, pictures.to_vec()));
        Ok(())
    }

    async fn folder_groups(&self) -> CoreResult<Vec<(String, String)>> {
        Ok(self.state().folder_groups.iter().cloned().collect())
    }

    async fn folders_of(&self, groups: &[String]) -> CoreResult<Vec<String>> {
        let folders: BTreeSet<_> = self
            .state()
            .folder_groups
            .iter()
            .filter(|(_, group)| groups.contains(group))
            .map(|(folder, _)| folder.clone())
            .collect();
        Ok(folders.into_iter().collect())
    }

    async fn save_folder_groups(&self, folder: &str, groups: &[String]) -> CoreResult<()> {
        let mut state = self.state();
        state.folder_groups.retain(|(known, _)| known != folder);
        let new = groups.iter().map(|g| (folder.to_owned(), g.clone()));
        state.folder_groups.extend(new);
        Ok(())
    }

    async fn people(&self, subject: &str) -> CoreResult<Vec<Person>> {
        Ok(self
            .state()
            .people
            .get(subject)
            .cloned()
            .unwrap_or_default())
    }

    async fn save_person(&self, subject: &str, person: &Person) -> CoreResult<()> {
        let mut state = self.state();
        let people = state.people.entry(subject.to_owned()).or_default();
        if let Some(known) = people.iter_mut().find(|p| p.id == person.id) {
            *known = person.clone();
            return Ok(());
        }
        let others = people.iter().filter(|p| !p.id.is_nil()).count();
        if !person.id.is_nil() && others + 1 >= MAX_PEOPLE {
            return Err(no_room());
        }
        people.push(person.clone());
        Ok(())
    }

    async fn remove_person(&self, subject: &str, id: Uuid) -> CoreResult<()> {
        let mut state = self.state();
        if let Some(people) = state.people.get_mut(subject) {
            people.retain(|p| p.id != id);
        }
        state.users.remove(&person_key(subject, id));
        Ok(())
    }

    async fn opinions(&self, user: &str) -> CoreResult<Vec<Opinion>> {
        let mut opinions: Vec<Opinion> = self
            .state()
            .users
            .get(user)
            .map_or_default(|u| u.opinions.values().cloned().collect());
        opinions.sort_by_key(|o| Reverse(o.updated_at));
        Ok(opinions)
    }

    async fn save_opinion(&self, user: &str, opinion: &Opinion) -> CoreResult<()> {
        let updated_at = micros(opinion.updated_at);
        self.state()
            .users
            .entry(user.to_owned())
            .or_default()
            .opinions
            .insert(
                opinion.title_id.clone(),
                Opinion {
                    updated_at,
                    ..opinion.clone()
                },
            );
        Ok(())
    }

    async fn remove_opinion(&self, user: &str, title_id: &str) -> CoreResult<()> {
        if let Some(user) = self.state().users.get_mut(user) {
            user.opinions.remove(title_id);
        }
        Ok(())
    }

    async fn list_tokens(&self, user: &str) -> CoreResult<Vec<ApiToken>> {
        let mut tokens: Vec<ApiToken> = self
            .state()
            .tokens
            .iter()
            .filter(|t| t.user == user)
            .map(|t| t.token.clone())
            .collect();
        tokens.sort_by_key(|t| (Reverse(t.created_at), t.id));
        Ok(tokens)
    }

    async fn create_token(
        &self,
        user: &str,
        token: &ApiToken,
        hash: &str,
        principal: &serde_json::Value,
    ) -> CoreResult<()> {
        let mut state = self.state();
        if state
            .tokens
            .iter()
            .any(|t| t.hash == hash || t.token.id == token.id)
        {
            return Err(CoreError::Conflict("This entry already exists".into()));
        }
        let mut token = token.clone();
        token.created_at = micros(token.created_at);
        token.expires_at = token.expires_at.map(micros);
        token.last_used_at = token.last_used_at.map(micros);
        state.tokens.push(StoredToken {
            user: user.to_owned(),
            hash: hash.to_owned(),
            principal: principal.clone(),
            token,
        });
        Ok(())
    }

    async fn delete_token(&self, user: &str, id: Uuid) -> CoreResult<()> {
        let mut state = self.state();
        let index = state
            .tokens
            .iter()
            .position(|t| t.user == user && t.token.id == id)
            .ok_or_else(|| CoreError::NotFound("API token".into()))?;
        state.tokens.remove(index);
        Ok(())
    }

    async fn find_token(&self, hash: &str) -> CoreResult<Option<serde_json::Value>> {
        let now = micros(Utc::now());
        Ok(self
            .state()
            .tokens
            .iter_mut()
            .find(|t| t.hash == hash && t.token.expires_at.is_none_or(|at| at > now))
            .map(|t| {
                t.token.last_used_at = Some(now);
                t.principal.clone()
            }))
    }
}
