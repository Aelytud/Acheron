//! Fake upstream: fixed answers by path, and a record of the requests.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use url::Url;

type Answers = HashMap<String, (u16, String)>;

#[derive(Clone, Default)]
struct Shared {
    answers: Arc<Mutex<Answers>>,
    requests: Arc<Mutex<Vec<Seen>>>,
    delay: Arc<Mutex<Duration>>,
}

#[derive(Clone, Debug)]
pub struct Seen {
    /// Path and query exactly as sent.
    pub target: String,
    pub authorization: Option<String>,
    pub user_agent: Option<String>,
}

pub struct Fake {
    pub url: Url,
    shared: Shared,
}

impl Fake {
    pub async fn start() -> Self {
        let shared = Shared::default();
        let app = Router::new().fallback(answer).with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url: Url::parse(&url).unwrap(),
            shared,
        }
    }

    pub fn at(&self, path: &str) -> Url {
        self.url.join(path).unwrap()
    }

    pub fn json(&self, target: &str, body: &Value) {
        self.answer(target, 200, &body.to_string());
    }

    /// A status in 3xx uses the body as `Location`.
    pub fn answer(&self, target: &str, status: u16, body: &str) {
        self.shared
            .answers
            .lock()
            .unwrap()
            .insert(target.to_owned(), (status, body.to_owned()));
    }

    pub fn delay(&self, delay: Duration) {
        *self.shared.delay.lock().unwrap() = delay;
    }

    pub fn requests(&self, prefix: &str) -> Vec<Seen> {
        let requests = self.shared.requests.lock().unwrap();
        requests
            .iter()
            .filter(|seen| seen.target.starts_with(prefix))
            .cloned()
            .collect()
    }
}

async fn answer(State(shared): State<Shared>, uri: Uri, headers: HeaderMap) -> Response {
    let target = uri.to_string();
    let header = |name: &str| {
        let value = headers.get(name)?;
        Some(value.to_str().unwrap().to_owned())
    };
    shared.requests.lock().unwrap().push(Seen {
        target: target.clone(),
        authorization: header("authorization"),
        user_agent: header("user-agent"),
    });
    let delay = *shared.delay.lock().unwrap();
    tokio::time::sleep(delay).await;
    let found = shared.answers.lock().unwrap().get(&target).cloned();
    let (status, body) = found.unwrap_or((404, String::new()));
    let status = StatusCode::from_u16(status).unwrap();
    if status.is_redirection() {
        (status, [("location", body)]).into_response()
    } else {
        (status, body).into_response()
    }
}
