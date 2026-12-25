use acheron_core::user::{ACCOUNT_LANGUAGE, Preferences};
use axum::extract::State;
use kronos_http::{ApiError, ApiResult, Json};
use serde::Serialize;

use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;

const MAX_LANGUAGES: usize = 10;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnPreferences {
    #[serde(flatten)]
    preferences: Preferences,
    /// What `auto` stands for.
    account_language: String,
}

pub async fn get(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<OwnPreferences>> {
    Ok(Json(OwnPreferences {
        preferences: state.store.preferences(viewer.id()).await?,
        account_language: viewer.language(),
    }))
}

pub async fn save(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<Preferences>,
) -> AppResult<Json<OwnPreferences>> {
    check_languages("audioLanguages", &body.audio_languages)?;
    check_languages("subtitleLanguages", &body.subtitle_languages)?;
    if body.max_height.is_some_and(|h| !(144..=4320).contains(&h)) {
        return Err(ApiError::validation("the height is not valid")
            .field("maxHeight", "must be between 144 and 4320")
            .into());
    }
    state.store.save_preferences(viewer.id(), &body).await?;
    Ok(Json(OwnPreferences {
        preferences: body,
        account_language: viewer.language(),
    }))
}

fn check_languages(field: &str, languages: &[String]) -> ApiResult<()> {
    let is_code = |l: &String| {
        l == ACCOUNT_LANGUAGE
            || matches!(l.len(), 2 | 3) && l.bytes().all(|b| b.is_ascii_lowercase())
    };
    if languages.len() > MAX_LANGUAGES || !languages.iter().all(is_code) {
        return Err(ApiError::validation("the languages are not valid").field(
            field,
            format!("must be at most {MAX_LANGUAGES} codes such as de or en"),
        ));
    }
    Ok(())
}
