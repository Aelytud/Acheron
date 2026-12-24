use acheron_core::user::Preferences;
use axum::extract::State;
use kronos_http::{ApiError, ApiResult, Json};

use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;

const MAX_LANGUAGES: usize = 10;

pub async fn get(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<Preferences>> {
    Ok(Json(state.store.preferences(viewer.id()).await?))
}

pub async fn save(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<Preferences>,
) -> AppResult<Json<Preferences>> {
    check_languages("audioLanguages", &body.audio_languages)?;
    check_languages("subtitleLanguages", &body.subtitle_languages)?;
    if body.max_height.is_some_and(|h| !(144..=4320).contains(&h)) {
        return Err(ApiError::validation("the height is not valid")
            .field("maxHeight", "must be between 144 and 4320")
            .into());
    }
    state.store.save_preferences(viewer.id(), &body).await?;
    Ok(Json(body))
}

fn check_languages(field: &str, languages: &[String]) -> ApiResult<()> {
    let is_code =
        |l: &String| matches!(l.len(), 2 | 3) && l.bytes().all(|b| b.is_ascii_lowercase());
    if languages.len() > MAX_LANGUAGES || !languages.iter().all(is_code) {
        return Err(ApiError::validation("the languages are not valid").field(
            field,
            format!("must be at most {MAX_LANGUAGES} codes such as de or en"),
        ));
    }
    Ok(())
}
