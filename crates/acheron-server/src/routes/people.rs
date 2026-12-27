//! The people behind one account. Which of them watches is a cookie of the browser, so every
//! request carries it, also those that a closing page sends.

use acheron_core::CoreError;
use acheron_core::user::{MAX_PEOPLE, PERSON_COLORS, Person};
use axum::extract::State;
use axum::http::StatusCode;
use kronos_http::{ApiError, ApiResult, Json, Path};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;

const MAX_NAME_LEN: usize = 30;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct People {
    items: Vec<Person>,
    current: Uuid,
    max: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditPerson {
    name: String,
    color: u8,
}

impl EditPerson {
    fn check(self, id: Uuid) -> ApiResult<Person> {
        let name = self.name.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_LEN
            || name.chars().any(char::is_control)
        {
            return Err(ApiError::validation("the name is not valid")
                .field("name", format!("must be 1 to {MAX_NAME_LEN} characters")));
        }
        if self.color >= PERSON_COLORS {
            return Err(ApiError::validation("the color is not valid")
                .field("color", format!("must be below {PERSON_COLORS}")));
        }
        Ok(Person {
            id,
            name: name.to_owned(),
            color: self.color,
        })
    }
}

pub async fn list(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<People>> {
    Ok(Json(People {
        items: all(&viewer, &state).await?,
        current: viewer.person(),
        max: MAX_PEOPLE,
    }))
}

/// Name of the person who is watching.
pub async fn name_of(viewer: &Viewer, state: &AppState) -> AppResult<String> {
    let people = all(viewer, state).await?;
    let person = people.into_iter().find(|p| p.id == viewer.person());
    Ok(person.map_or_default(|p| p.name))
}

/// The first person comes first, also if only the account knows their name.
async fn all(viewer: &Viewer, state: &AppState) -> AppResult<Vec<Person>> {
    let mut items = state.store.people(viewer.account()).await?;
    let first = items.iter().position(|p| p.id.is_nil()).map_or_else(
        || Person {
            id: Uuid::nil(),
            name: viewer
                .0
                .display_name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| viewer.0.username.clone()),
            color: 0,
        },
        |at| items.remove(at),
    );
    items.insert(0, first);
    Ok(items)
}

pub async fn add(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<EditPerson>,
) -> AppResult<(StatusCode, Json<Person>)> {
    let person = body.check(Uuid::new_v4())?;
    state.store.save_person(viewer.account(), &person).await?;
    Ok((StatusCode::CREATED, Json(person)))
}

pub async fn edit(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<EditPerson>,
) -> AppResult<Json<Person>> {
    let person = body.check(id)?;
    if !id.is_nil() {
        check_known(&viewer, &state, id).await?;
    }
    state.store.save_person(viewer.account(), &person).await?;
    Ok(Json(person))
}

/// With everything the person watched and saved.
pub async fn remove(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    // The first one is the account itself.
    check_known(&viewer, &state, id).await?;
    state.store.remove_person(viewer.account(), id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn check_known(viewer: &Viewer, state: &AppState, id: Uuid) -> AppResult<()> {
    let people = state.store.people(viewer.account()).await?;
    if id.is_nil() || !people.iter().any(|p| p.id == id) {
        return Err(CoreError::NotFound("Person".to_owned()).into());
    }
    Ok(())
}
