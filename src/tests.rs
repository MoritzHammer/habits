use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::{build_app, config::Config, open_db, state::AppState};

async fn app() -> Router {
    let dir = std::env::temp_dir().join(format!("habits-test-{}", ulid::Ulid::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = open_db(&format!("sqlite://{}", dir.join("t.sqlite").display())).await.unwrap();
    build_app(AppState::new(db, Config::test()))
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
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

#[tokio::test]
async fn habit_lifecycle_check_and_stats() {
    let app = app().await;
    let (st, h1) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen", "color": "blue"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (_, h2) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen", "freq": "weekly", "per_week": 2, "color": "green"}))).await;

    let (_, today) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(today["summary"]["total"], 2);
    assert_eq!(today["summary"]["open"], 2);

    let id1 = h1["id"].as_i64().unwrap();
    let (st, today) = call(&app, Method::PUT, &format!("/api/habits/{id1}/check"), Some(json!({"done": true}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(today["summary"]["complete"], 1);
    assert_eq!(today["items"][0]["streak"], 1);

    // Alle erledigt: weekly habit needs 2 per week, one check does not complete it
    let (_, today) = call(&app, Method::POST, "/api/check-all", Some(json!({}))).await;
    assert_eq!(today["summary"]["open"], 0);
    assert_eq!(today["items"][1]["week_done"], 1);
    assert_eq!(today["items"][1]["done"], true);
    let _ = h2;

    let (_, stats) = call(&app, Method::GET, "/api/stats", None).await;
    assert_eq!(stats["total"], 2);
    assert_eq!(stats["active_days"], 1);
    assert_eq!(stats["max"], 2);

    // Undo
    let (_, today) = call(&app, Method::PUT, &format!("/api/habits/{id1}/check"), Some(json!({"done": false}))).await;
    assert_eq!(today["summary"]["complete"], 1);
}

#[tokio::test]
async fn validation_and_future_dates() {
    let app = app().await;
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "  "}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "freq": "weekdays", "weekdays": 0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "reminder_time": "25:00"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::GET, "/api/today?date=2099-01-01", None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "category_id": 999}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn categories_goals_and_widget_key() {
    let app = app().await;
    let (_, cat) = call(&app, Method::POST, "/api/categories", Some(json!({"name": "Gesundheit", "color": "green"}))).await;
    let (_, goal) = call(&app, Method::POST, "/api/goals", Some(json!({"title": "Halbmarathon", "color": "red", "target_date": "2027-04-01"}))).await;
    let (st, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen", "category_id": cat["id"], "goal_id": goal["id"]}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (_, goals) = call(&app, Method::GET, "/api/goals", None).await;
    assert_eq!(goals[0]["habit_ids"][0], h["id"]);

    let (_, stats) = call(&app, Method::GET, &format!("/api/stats?goal={}", goal["id"]), None).await;
    assert_eq!(stats["habits"].as_array().unwrap().len(), 1);
    let (_, stats) = call(&app, Method::GET, "/api/stats?goal=9999", None).await;
    assert_eq!(stats["habits"].as_array().unwrap().len(), 0);

    let (st, _) = call(&app, Method::GET, "/api/widget?key=nope-nope-nope-nope-nope", None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (_, k) = call(&app, Method::POST, "/api/settings/widget-key", None).await;
    let key = k["widget_key"].as_str().unwrap();
    let (st, w) = call(&app, Method::GET, &format!("/api/widget?key={key}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(w["total"], 1);
}

#[tokio::test]
async fn health_and_shell_are_served() {
    let app = app().await;
    let (st, v) = call(&app, Method::GET, "/api/health", None).await;
    assert_eq!((st, v["ok"].clone()), (StatusCode::OK, json!(true)));
    let res = app.clone().oneshot(Request::builder().uri("/").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers().get("content-security-policy").is_some());
}

#[tokio::test]
async fn counting_skip_and_notes() {
    let app = app().await;
    let (st, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Wasser", "kind": "count", "target": 2.0, "unit": "l"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let id = h["id"].as_i64().unwrap();
    let put = format!("/api/habits/{id}/check");

    let (_, t) = call(&app, Method::PUT, &put, Some(json!({"value": 0.5}))).await;
    assert_eq!(t["items"][0]["done"], false);
    assert_eq!(t["items"][0]["value"], 0.5);
    assert_eq!(t["items"][0]["open"], true);

    let (_, t) = call(&app, Method::PUT, &put, Some(json!({"value": 2.0, "note": "Nach dem Sport"}))).await;
    assert_eq!(t["items"][0]["done"], true);
    assert_eq!(t["items"][0]["note"], "Nach dem Sport");

    // Notiz bleibt beim Zurücksetzen erhalten
    let (_, t) = call(&app, Method::PUT, &put, Some(json!({"done": false}))).await;
    assert_eq!(t["items"][0]["done"], false);
    assert_eq!(t["items"][0]["note"], "Nach dem Sport");

    let (_, t) = call(&app, Method::PUT, &put, Some(json!({"skip": true}))).await;
    assert_eq!(t["items"][0]["skipped"], true);
    assert_eq!(t["items"][0]["open"], false);
    assert_eq!(t["summary"]["complete"], 1);

    let (st, _) = call(&app, Method::PUT, &put, Some(json!({"value": -1.0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "kind": "count", "target": 0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Ja/Nein-Habit: erledigt ohne Wert
    let (_, h2) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{}/check", h2["id"]), Some(json!({"done": true}))).await;
    assert_eq!(t["items"][1]["done"], true);
    assert!(t["items"][1]["strength"].as_f64().unwrap() > 0.0);
}

#[tokio::test]
async fn reminder_options() {
    let app = app().await;
    let (st, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen", "reminder_time": "07:30", "reminder_extra": "20:00, 12:00,07:30,20:00", "reminder_lead": 10}))).await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(h["reminder_extra"], "12:00,20:00");
    assert_eq!(h["reminder_lead"], 10);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "reminder_time": "07:30", "reminder_extra": "1:00"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "reminder_time": "07:30", "reminder_extra": "08:00,09:00,10:00,11:00"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "reminder_lead": 500}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Ohne Hauptzeit keine Zusatzzeiten
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "y", "reminder_extra": "08:00"}))).await;
    assert_eq!(h["reminder_extra"], "");

    let (st, s) = call(&app, Method::PUT, "/api/settings", Some(json!({"caldav_url": "", "caldav_user": "", "default_reminder_time": "08:15", "default_reminder_lead": 5}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(s["default_reminder_time"], "08:15");
    let (st, _) = call(&app, Method::PUT, "/api/settings", Some(json!({"caldav_url": "", "caldav_user": "", "default_reminder_time": "99:99"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn calendar_export_and_import() {
    let app = app().await;
    let (_, cat) = call(&app, Method::POST, "/api/categories", Some(json!({"name": "Gesundheit", "color": "green"}))).await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Wasser", "kind": "count", "target": 2.0, "unit": "l", "category_id": cat["id"]}))).await;
    let id = h["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"value": 2.5, "note": "=SUMME(A1)"}))).await;

    let month = crate::habits::fmt(crate::habits::today())[..7].to_string();
    let (st, cal) = call(&app, Method::GET, &format!("/api/calendar?month={month}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cal["habits"], 1);
    let day = crate::habits::fmt(crate::habits::today());
    assert_eq!(cal["days"][&day]["done"], 1);
    assert_eq!(cal["days"][&day]["note"], true);
    let (_, cal) = call(&app, Method::GET, &format!("/api/calendar?month={month}&habit={id}"), None).await;
    assert_eq!(cal["days"][&day]["value"], 2.5);
    let (st, _) = call(&app, Method::GET, "/api/calendar?month=abc", None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::GET, &format!("/api/calendar?month={month}&habit=999"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // CSV schützt vor Formeln
    let res = app.clone().oneshot(Request::builder().uri("/api/export?format=csv").body(Body::empty()).unwrap()).await.unwrap();
    let csv = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(csv.contains("'=SUMME(A1)"));

    let (st, export) = call(&app, Method::GET, "/api/export", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(export["habits"][0]["category"], "Gesundheit");

    // In eine frische Instanz importieren, danach nochmal (Titel wird erkannt)
    let other = self::app().await;
    let (st, r) = call(&other, Method::POST, "/api/import", Some(export.clone())).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!((r["created"].clone(), r["checks"].clone()), (json!(1), json!(1)));
    let (_, r) = call(&other, Method::POST, "/api/import", Some(export)).await;
    assert_eq!((r["created"].clone(), r["matched"].clone()), (json!(0), json!(1)));
    let (_, today) = call(&other, Method::GET, "/api/today", None).await;
    assert_eq!(today["items"][0]["value"], 2.5);
    assert_eq!(today["summary"]["total"], 1);
    let (_, cats) = call(&other, Method::GET, "/api/categories", None).await;
    assert_eq!(cats.as_array().unwrap().len(), 1);

    let bad = json!({"habits": [{"title": "x", "checks": [{"day": "2099-01-01"}]}]});
    let (st, _) = call(&other, Method::POST, "/api/import", Some(bad)).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&other, Method::POST, "/api/import", Some(json!({"format": "andere", "habits": []}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}
