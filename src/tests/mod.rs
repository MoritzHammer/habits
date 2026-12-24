use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::{build_app, config::Config, open_db, state::AppState};

pub(super) async fn app() -> Router {
    app_with_db().await.0
}

pub(super) async fn app_with_db() -> (Router, sqlx::SqlitePool) {
    let dir = std::env::temp_dir().join(format!("habits-test-{}", ulid::Ulid::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = open_db(&format!("sqlite://{}", dir.join("t.sqlite").display())).await.unwrap();
    (build_app(AppState::new(db.clone(), Config::test())), db)
}

pub(super) async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(b) => {
            req = req.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

pub(super) fn day(offset: i64) -> String {
    crate::habits::fmt(crate::habits::today() + chrono::Duration::days(offset))
}

pub(super) async fn hook_at(app: &Router, uri: &str, token: &str) -> (StatusCode, Value) {
    let req = Request::builder().method(Method::GET).uri(uri).header("authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

pub(super) async fn hook(app: &Router, method: Method, token: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri("/api/hook").header("authorization", format!("Bearer {token}"));
    let body = match body {
        Some(b) => {
            req = req.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

pub(super) async fn call_with(app: &Router, method: Method, uri: &str, headers: &[(&str, &str)]) -> StatusCode {
    let mut req = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap().status()
}

pub(super) async fn body_text(app: &Router, uri: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
    let mut req = Request::builder().uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let st = res.status();
    (st, String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned())
}

pub(super) async fn hook_import(app: &Router, token: &str, body: Value) -> (StatusCode, Value) {
    let req = Request::builder().method(Method::POST).uri("/api/hook/import").header("authorization", format!("Bearer {token}")).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

pub(super) fn back(n: i64) -> String {
    crate::habits::fmt(crate::habits::today() - chrono::Duration::days(n))
}

pub(super) fn imp(habits: Value) -> Value {
    json!({ "format": "habits", "habits": habits })
}

pub(super) async fn habit_id(app: &Router, title: &str) -> i64 {
    let (_, list) = call(app, Method::GET, "/api/habits", None).await;
    list.as_array().unwrap().iter().find(|h| h["title"] == title).unwrap()["id"].as_i64().unwrap()
}

mod basics;
mod sharing;
mod calendar;
mod data;
