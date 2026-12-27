//! Permission checks of the handlers.

use std::collections::HashSet;

use acheron_core::access::{LIBRARY_READ, WATCH};
use acheron_core::media::LibraryFile;
use acheron_core::{CoreResult, language};
use axum::extract::FromRequestParts;
use axum::http::header::ACCEPT_LANGUAGE;
use axum::http::request::Parts;
use kronos_auth::Principal;
use kronos_http::ApiResult;

use crate::error::AppError;
use crate::state::AppState;
use crate::titles::{is_local, local_id, shown_id};

/// What a person sees of the library.
#[derive(Debug, Clone)]
enum Reads {
    Nothing,
    /// Only these, as `folder/directory` at any depth or a whole folder.
    Folders(Vec<String>),
    All,
}

/// A signed-in person with `media.watch`, the base permission of every endpoint, or with a folder
/// of the library shared with one of their groups. The latter sees that folder and no catalog.
#[derive(Debug, Clone)]
pub struct Viewer(pub Principal, Option<String>, Reads);

/// Which titles a person may see in lists.
pub struct Seen {
    catalog: bool,
    library: bool,
    own: HashSet<String>,
}

impl Seen {
    /// Lists saved earlier may still name what is no longer open to the person.
    pub fn has(&self, title_id: &str) -> bool {
        let open = if is_local(title_id) {
            self.library
        } else {
            self.catalog
        };
        open || self.own.contains(title_id)
    }
}

impl Viewer {
    /// Key of everything stored for the person.
    pub fn id(&self) -> &str {
        &self.0.subject
    }

    /// Language of the account, else the first one of the browser.
    pub fn language(&self) -> String {
        [self.0.locale.as_deref(), self.1.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(|l| l.split([',', ';']).next())
            .find_map(|l| language::normalize(l).filter(|l| l != "*"))
            .unwrap_or_else(|| "en".to_owned())
    }

    /// The catalog with everything that can be streamed.
    pub fn browses(&self) -> bool {
        self.0.has_permission(WATCH)
    }

    /// At least a part of the library.
    pub fn reads_library(&self) -> bool {
        !matches!(self.2, Reads::Nothing)
    }

    pub fn may_read(&self, file: &LibraryFile) -> bool {
        match &self.2 {
            Reads::Nothing => false,
            Reads::Folders(folders) => folders.iter().any(|f| is_inside(file, f)),
            Reads::All => true,
        }
    }

    /// Like [`Self::require`] with `library.read`, but a shared folder is enough.
    pub fn require_library(&self) -> ApiResult<()> {
        if self.reads_library() {
            return Ok(());
        }
        self.require(LIBRARY_READ)
    }

    /// Files of the library the person may see.
    pub async fn library(&self, state: &AppState) -> CoreResult<Vec<LibraryFile>> {
        if !self.reads_library() {
            return Ok(Vec::new());
        }
        let mut files = state.store.library_files().await?;
        files.retain(|f| self.may_read(f));
        Ok(files)
    }

    pub async fn seen(&self, state: &AppState) -> CoreResult<Seen> {
        let own = match self.2 {
            Reads::Folders(_) => {
                let files = self.library(state).await?;
                let ids = files.iter().flat_map(|f| [shown_id(f), local_id(f)]);
                ids.collect()
            }
            _ => HashSet::new(),
        };
        Ok(Seen {
            catalog: self.browses(),
            library: matches!(self.2, Reads::All),
            own,
        })
    }

    pub fn require(&self, permission: &str) -> ApiResult<()> {
        self.0.require_permission(permission)
    }
}

fn is_inside(file: &LibraryFile, shared: &str) -> bool {
    let Some(rest) = shared.strip_prefix(file.folder.as_str()) else {
        return false;
    };
    rest.is_empty()
        || rest
            .strip_prefix('/')
            .and_then(|directory| file.path.strip_prefix(directory))
            .is_some_and(|path| path.starts_with('/'))
}

impl FromRequestParts<AppState> for Viewer {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let principal =
            <Principal as FromRequestParts<AppState>>::from_request_parts(parts, state).await?;
        let browses = principal.has_permission(WATCH);
        let reads = if browses && principal.has_permission(LIBRARY_READ) {
            Reads::All
        } else if principal.token_scopes.is_some() || principal.groups.is_empty() {
            // A token with limits only does what they name.
            Reads::Nothing
        } else {
            match state.store.folders_of(&principal.groups).await? {
                folders if folders.is_empty() => Reads::Nothing,
                folders => Reads::Folders(folders),
            }
        };
        if matches!(reads, Reads::Nothing) {
            principal.require_permission(WATCH)?;
        }
        let browser = parts
            .headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        Ok(Self(principal, browser, reads))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_folder_ends_at_its_name() {
        let file: LibraryFile = serde_json::from_value(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000000", "folder": "", "path": "", "sizeBytes": 1,
            "modifiedAt": "2026-01-01T00:00:00Z", "addedAt": "2026-01-01T00:00:00Z",
            "durationSecs": null, "resolution": null, "videoCodec": null, "audioLanguages": [],
            "parsedName": "", "parsedYear": null, "kind": "movie", "season": null, "episode": null,
            "titleId": null, "titleName": null, "titlePoster": null, "matchLocked": false
        }))
        .unwrap();
        let file = |folder: &str, path: &str| LibraryFile {
            folder: folder.into(),
            path: path.into(),
            ..file.clone()
        };
        for (folder, path, shared, expected) in [
            ("Media", "ATG/Trailer.mp4", "Media/ATG", true),
            ("Media", "ATG/2025/Trailer.mp4", "Media/ATG", true),
            ("Media", "ATG/Trailer.mp4", "Media", true),
            ("Media", "Movies/ATG/Trailer.mp4", "Media/Movies/ATG", true),
            ("Media", "Movies/Trailer.mp4", "Media/Movies/ATG", false),
            ("Media", "ATG 2/Trailer.mp4", "Media/ATG", false),
            ("Media", "ATG.mp4", "Media/ATG", false),
            ("Media", "Movies/ATG/Trailer.mp4", "Media/ATG", false),
            ("Media 2", "ATG/Trailer.mp4", "Media", false),
            ("Media", "ATG/Trailer.mp4", "Media 2", false),
            ("Media", "ATG/Trailer.mp4", "", false),
        ] {
            let inside = is_inside(&file(folder, path), shared);
            assert_eq!(inside, expected, "{folder}/{path} in {shared}");
        }
    }
}
