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
    app_with_db().await.0
}

async fn app_with_db() -> (Router, sqlx::SqlitePool) {
    let dir = std::env::temp_dir().join(format!("habits-test-{}", ulid::Ulid::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = open_db(&format!("sqlite://{}", dir.join("t.sqlite").display())).await.unwrap();
    (build_app(AppState::new(db.clone(), Config::test())), db)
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

fn day(offset: i64) -> String {
    crate::habits::fmt(crate::habits::today() + chrono::Duration::days(offset))
}

#[tokio::test]
async fn pause_keeps_streak_alive() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let id = h["id"].as_i64().unwrap();
    // Vor vier Tagen und heute erledigt, dazwischen Pause
    for d in [-4, 0] {
        call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true, "date": day(d)}))).await;
    }
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["items"][0]["streak"], 1);
    let (st, _) = call(&app, Method::POST, "/api/pauses", Some(json!({"start_date": day(-3), "end_date": day(-1), "note": "Urlaub"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["items"][0]["streak"], 2);
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["items"][0]["paused"], false);
    call(&app, Method::POST, "/api/pauses", Some(json!({"habit_id": id, "start_date": day(0), "end_date": day(2)}))).await;
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["items"][0]["paused"], true);
    let (st, _) = call(&app, Method::POST, "/api/pauses", Some(json!({"start_date": day(1), "end_date": day(0)}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, list) = call(&app, Method::GET, "/api/pauses", None).await;
    let pid = list[0]["id"].as_i64().unwrap();
    let (st, _) = call(&app, Method::DELETE, &format!("/api/pauses/{pid}"), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}

async fn hook_at(app: &Router, uri: &str, token: &str) -> (StatusCode, Value) {
    let req = Request::builder().method(Method::GET).uri(uri).header("authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn hook(app: &Router, method: Method, token: &str, body: Option<Value>) -> (StatusCode, Value) {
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

#[tokio::test]
async fn tokens_and_hook() {
    let app = app().await;
    call(&app, Method::POST, "/api/habits", Some(json!({"title": "Wasser trinken"}))).await;
    let (st, t) = call(&app, Method::POST, "/api/tokens", Some(json!({"name": "Home Assistant"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let token = t["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("hbt_"));
    // Der Schlüssel taucht in der Liste nicht auf
    let (_, list) = call(&app, Method::GET, "/api/tokens", None).await;
    assert!(!list.to_string().contains(&token));

    let (st, _) = hook(&app, Method::POST, "hbt_falsch", Some(json!({"habit": "Wasser trinken"}))).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, r) = hook(&app, Method::GET, &token, None).await;
    assert_eq!((st, r["habits"][0]["title"].clone()), (StatusCode::OK, json!("Wasser trinken")));
    let (st, r) = hook(&app, Method::POST, &token, Some(json!({"habit": "wasser TRINKEN"}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(r["done"], true);
    let (st, _) = hook(&app, Method::POST, &token, Some(json!({"habit": "gibt es nicht"}))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // Siri hört ungenau: ein eindeutiger Teiltreffer genügt.
    let (st, r) = hook(&app, Method::POST, &token, Some(json!({"habit": "Wasser"}))).await;
    assert_eq!((st, r["habit"].clone()), (StatusCode::OK, json!("Wasser trinken")));
    // Liste für Kurzbefehle: Zustand und Beschriftung, Filter auf offene Habits, Alles erledigt.
    let (_, r) = hook(&app, Method::GET, &token, None).await;
    assert_eq!((r["habits"][0]["done"].clone(), r["habits"][0]["label"].clone(), r["open"].clone()), (json!(true), json!("Wasser trinken (erledigt)"), json!(0)));
    let (_, r) = hook_at(&app, "/api/hook?open=true", &token).await;
    assert_eq!(r["habits"].as_array().unwrap().len(), 0);
    let (_, today) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(today["summary"]["complete"], 1);
    let (st, r) = hook(&app, Method::POST, &token, Some(json!({"habit": 1, "done": false}))).await;
    assert_eq!((st, r["done"].clone()), (StatusCode::OK, json!(false)));
    let (_, r) = hook_at(&app, "/api/hook?open=true", &token).await;
    assert_eq!(r["habits"].as_array().unwrap().len(), 1);
    let req = Request::builder().method(Method::POST).uri("/api/hook/all").header("authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let (_, r) = hook_at(&app, "/api/hook?open=true", &token).await;
    assert_eq!(r["habits"].as_array().unwrap().len(), 0);

    // increment: +1 auf Zahl-Habits, addiert zum Tageswert.
    call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gläser", "kind": "count", "target": 8}))).await;
    for _ in 0..2 {
        hook(&app, Method::POST, &token, Some(json!({"habit": "Gläser", "increment": true}))).await;
    }
    let (st, r) = hook(&app, Method::POST, &token, Some(json!({"habit": "Gläser", "increment": 3}))).await;
    assert_eq!((st, r["value"].clone()), (StatusCode::OK, json!(5.0)));

    let tid = t["id"].as_i64().unwrap();
    call(&app, Method::DELETE, &format!("/api/tokens/{tid}"), None).await;
    let (st, _) = hook(&app, Method::GET, &token, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn chains_mood_and_achievements() {
    let app = app().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Aufstehen"}))).await;
    let a_id = a["id"].as_i64().unwrap();
    let (st, b) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Dehnen", "after_id": a_id}))).await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(b["after_id"], a_id);
    // Kreis und Selbstbezug werden abgelehnt
    let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{a_id}"), Some(json!({"title": "Aufstehen", "after_id": b["id"]}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{a_id}"), Some(json!({"title": "Aufstehen", "after_id": a_id}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "after_id": 999}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Stimmung
    let (st, m) = call(&app, Method::PUT, "/api/mood", Some(json!({"mood": 4}))).await;
    assert_eq!((st, m["mood"].clone()), (StatusCode::OK, json!(4)));
    call(&app, Method::PUT, "/api/mood", Some(json!({"energy": 2}))).await;
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!((t["mood"]["mood"].clone(), t["mood"]["energy"].clone()), (json!(4), json!(2)));
    let (st, _) = call(&app, Method::PUT, "/api/mood", Some(json!({"mood": 9}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, ms) = call(&app, Method::GET, "/api/mood/stats", None).await;
    assert_eq!(ms["tracked"], 1);

    // Erfolge: erster Eintrag schaltet "first" frei, einmal als neu gemeldet
    let (_, ach) = call(&app, Method::GET, "/api/achievements", None).await;
    assert_eq!(ach["unlocked"], 0);
    call(&app, Method::PUT, &format!("/api/habits/{a_id}/check"), Some(json!({"done": true}))).await;
    let (_, ach) = call(&app, Method::GET, "/api/achievements", None).await;
    let first = ach["badges"].as_array().unwrap().iter().find(|b| b["key"] == "first").unwrap().clone();
    assert_eq!((first["unlocked"].clone(), first["new"].clone()), (json!(true), json!(true)));
    assert_eq!(ach["level"], 1);
    call(&app, Method::POST, "/api/achievements/seen", None).await;
    let (_, ach) = call(&app, Method::GET, "/api/achievements", None).await;
    let first = ach["badges"].as_array().unwrap().iter().find(|b| b["key"] == "first").unwrap();
    assert_eq!(first["new"], false);
}

#[tokio::test]
async fn sharing_and_review() {
    let (app, db) = app_with_db().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen"}))).await;
    let id = h["id"].as_i64().unwrap();
    let (_, s) = call(&app, Method::POST, &format!("/api/habits/{id}/share"), None).await;
    let code = s["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 16);
    let (st, _) = call(&app, Method::POST, "/api/share/join", Some(json!({"code": code}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST); // schon dabei
    let (st, _) = call(&app, Method::POST, "/api/share/join", Some(json!({"code": "0123456789abcdef"}))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = call(&app, Method::POST, "/api/share/join", Some(json!({"code": "zz"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Zweite Person mit eigener Kopie
    let uid: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ('anna', 'Anna') RETURNING id").fetch_one(&db).await.unwrap();
    let hid: i64 = sqlx::query_scalar(
        "INSERT INTO habits (user_id, uid, title, start_date, share_code) VALUES (?, 'u2', 'Laufen', ?, ?) RETURNING id",
    )
    .bind(uid)
    .bind(day(-5))
    .bind(&code)
    .fetch_one(&db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO checks (habit_id, day) VALUES (?, ?)").bind(hid).bind(day(0)).execute(&db).await.unwrap();
    let (_, members) = call(&app, Method::GET, &format!("/api/habits/{id}/members"), None).await;
    assert_eq!(members.as_array().unwrap().len(), 2);
    let anna = members.as_array().unwrap().iter().find(|m| m["name"] == "Anna").unwrap();
    assert_eq!((anna["done_today"].clone(), anna["me"].clone()), (json!(true), json!(false)));
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["items"][0]["members"], 2);
    let (st, _) = call(&app, Method::DELETE, &format!("/api/habits/{id}/share"), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, members) = call(&app, Method::GET, &format!("/api/habits/{id}/members"), None).await;
    assert!(members.as_array().unwrap().is_empty());

    // Rückblick der laufenden Woche
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true}))).await;
    let (st, r) = call(&app, Method::GET, &format!("/api/review?week={}", day(0)), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(r["has_data"], true);
    assert!(r["lines"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().contains("Einträgen geschafft")));
    let (st, _) = call(&app, Method::GET, "/api/review", None).await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn push_key_and_subscription_checks() {
    let app = app().await;
    let (st, k) = call(&app, Method::GET, "/api/push/key", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(k["subscriptions"], 0);
    assert!(k["public_key"].as_str().unwrap().len() > 60);
    let keys = json!({"p256dh": "x", "auth": "y"});
    let (st, _) = call(&app, Method::POST, "/api/push/subscribe", Some(json!({"endpoint": "https://evil.example.com/x", "keys": keys}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/push/subscribe", Some(json!({"endpoint": "https://fcm.googleapis.com/x", "keys": keys}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/push/subscribe", Some(json!({"endpoint": "https://fcm.googleapis.com/x"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn public_profile_is_opt_in_and_leaks_nothing_private() {
    let app = app().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen", "color": "blue"}))).await;
    let (_, b) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Geheim", "color": "red"}))).await;
    let ida = a["id"].as_i64().unwrap();
    let idb = b["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{idb}/check"), Some(json!({"done": true, "note": "privat"}))).await;
    call(&app, Method::PUT, &format!("/api/habits/{ida}/check"), Some(json!({"done": true}))).await;
    // Standard: nicht öffentlich.
    let (st, _) = call(&app, Method::GET, "/api/public/u/tester", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = call(&app, Method::GET, "/api/public/u/gibtsnicht", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    call(&app, Method::PUT, &format!("/api/habits/{ida}/public"), Some(json!({"public": true}))).await;
    let (st, s) = call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true, "bio": "Hallo", "badges": true}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(s["public_habits"], 1);
    let (st, p) = call(&app, Method::GET, "/api/public/u/Tester", None).await;
    assert_eq!(st, StatusCode::OK);
    let text = p.to_string();
    assert_eq!(p["habits"].as_array().unwrap().len(), 1);
    assert_eq!(p["habits"][0]["title"], "Lesen");
    assert!(!text.contains("Geheim") && !text.contains("privat"));
    assert_eq!(p["habits"][0]["strip"].as_str().unwrap().len(), 84);
    let (st, _) = call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true, "bio": "x".repeat(200), "badges": true}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": false, "bio": "", "badges": true}))).await;
    let (st, _) = call(&app, Method::GET, "/api/public/u/tester", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn templates_only_for_shared_habits_and_copy_without_reminders() {
    let (app, db) = app_with_db().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen", "color": "red", "reminder_time": "07:00", "freq": "weekly", "per_week": 3}))).await;
    let id = a["id"].as_i64().unwrap();
    let uid: String = sqlx::query_scalar("SELECT uid FROM habits WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();
    let (st, _) = call(&app, Method::GET, &format!("/api/templates/{uid}"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    call(&app, Method::PUT, &format!("/api/habits/{id}/public"), Some(json!({"public": true}))).await;
    let (st, _) = call(&app, Method::GET, &format!("/api/templates/{uid}"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND, "Profil noch nicht freigegeben");
    call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true, "bio": "", "badges": true}))).await;
    let (st, t) = call(&app, Method::GET, &format!("/api/templates/{uid}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(t["title"], "Laufen");
    assert!(t.get("reminder_time").is_none());
    let (st, c) = call(&app, Method::POST, &format!("/api/templates/{uid}"), None).await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(c["title"], "Laufen");
    assert_eq!(c["per_week"], 3);
    assert!(c["reminder_time"].is_null());
    assert_ne!(c["id"], a["id"]);
}

#[tokio::test]
async fn group_cheers_and_group_streak() {
    let (app, db) = app_with_db().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen", "color": "red"}))).await;
    let id = a["id"].as_i64().unwrap();
    let (_, s) = call(&app, Method::POST, &format!("/api/habits/{id}/share"), None).await;
    let code = s["code"].as_str().unwrap().to_string();
    let anna: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ('anna', 'Anna') RETURNING id").fetch_one(&db).await.unwrap();
    let hid: i64 = sqlx::query_scalar("INSERT INTO habits (user_id, uid, title, start_date, share_code) VALUES (?, 'u2', 'Laufen', ?, ?) RETURNING id")
        .bind(anna).bind(day(-5)).bind(&code).fetch_one(&db).await.unwrap();
    // Anna war gestern und vorgestern dran, ich auch: Gruppenserie 2, heute noch offen.
    for off in [-1, -2] {
        sqlx::query("INSERT INTO checks (habit_id, day) VALUES (?, ?)").bind(hid).bind(day(off)).execute(&db).await.unwrap();
        call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true, "date": day(off)}))).await;
    }
    let (_, g) = call(&app, Method::GET, &format!("/api/habits/{id}/group"), None).await;
    assert_eq!((g["streak"].clone(), g["members"].clone(), g["all_today"].clone()), (json!(2), json!(2), json!(false)));
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true}))).await;
    let (_, g) = call(&app, Method::GET, &format!("/api/habits/{id}/group"), None).await;
    assert_eq!(g["streak"], 2, "Anna fehlt heute");
    sqlx::query("INSERT INTO checks (habit_id, day) VALUES (?, ?)").bind(hid).bind(day(0)).execute(&db).await.unwrap();
    let (_, g) = call(&app, Method::GET, &format!("/api/habits/{id}/group"), None).await;
    assert_eq!((g["streak"].clone(), g["all_today"].clone()), (json!(3), json!(true)));

    // Anfeuern: nur Mitglieder, nicht sich selbst, einmal pro Tag, nur bekannte Arten.
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/cheer"), Some(json!({"to": "anna", "kind": "bogus"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/cheer"), Some(json!({"to": "tester", "kind": "fire"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/cheer"), Some(json!({"to": "fremd", "kind": "fire"}))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/cheer"), Some(json!({"to": "anna", "kind": "fire"}))).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/cheer"), Some(json!({"to": "anna", "kind": "clap"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, m) = call(&app, Method::GET, &format!("/api/habits/{id}/members"), None).await;
    assert_eq!(m.as_array().unwrap().iter().find(|x| x["username"] == "anna").unwrap()["cheered"], true);
    // Meine eigene Liste bleibt leer, die von Anna hat einen Eintrag.
    let (_, mine) = call(&app, Method::GET, "/api/cheers", None).await;
    assert!(mine.as_array().unwrap().is_empty());
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cheers WHERE to_user = ? AND seen = 0").bind(anna).fetch_one(&db).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn routine_slots_follow_day_type() {
    let (app, db) = app_with_db().await;
    let (_, dt) = call(&app, Method::GET, "/api/day-types", None).await;
    let (work, free) = (dt["types"][0]["id"].clone(), dt["types"][1]["id"].clone());
    assert_eq!((dt["types"][0]["name"].clone(), dt["types"][0]["weekdays"].clone(), dt["types"][1]["weekdays"].clone()), (json!("Arbeitstag"), json!(31), json!(96)));
    let (st, h) = call(&app, Method::POST, "/api/habits", Some(json!({
        "title": "Lesen", "windows": [{"day_type_id": work, "from": "18:00", "to": "19:00"}, {"day_type_id": free, "from": "09:00"}],
    }))).await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(h["windows"][0]["from"], "18:00");
    assert!(h["windows"][1]["to"].is_null());
    let bad = |w: Value| json!({"title": "x", "windows": [w]});
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(bad(json!({"day_type_id": work, "from": "19:00", "to": "18:00"})))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(bad(json!({"day_type_id": work, "from": "25:00"})))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(bad(json!({"day_type_id": 99999, "from": "08:00"})))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Alle Tage Arbeitstag: Fenster vom Arbeitstag.
    call(&app, Method::PUT, &format!("/api/day-types/{work}"), Some(json!({"name": "Arbeitstag", "color": "blue", "weekdays": 127}))).await;
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["day_type"]["name"], "Arbeitstag");
    assert_eq!(t["items"][0]["slot"]["from"], "18:00");
    // Alle Tage frei: freies Fenster.
    call(&app, Method::PUT, &format!("/api/day-types/{free}"), Some(json!({"name": "Frei", "color": "yellow", "weekdays": 127}))).await;
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!((t["day_type"]["name"].clone(), t["items"][0]["slot"]["from"].clone()), (json!("Frei"), json!("09:00")));
    // Urlaub für alle Habits geht vor, dann gibt es kein Fenster.
    sqlx::query("INSERT INTO pauses (user_id, habit_id, start_date, end_date) SELECT id, NULL, ?, ? FROM users").bind(day(-1)).bind(day(1)).execute(&db).await.unwrap();
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!((t["day_type"]["system"].clone(), t["items"][0]["slot"].clone()), (json!("vacation"), Value::Null));
    let (st, _) = call(&app, Method::PUT, "/api/routine", Some(json!({"nudge_minutes": 900}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::PUT, "/api/routine", Some(json!({"nudge_minutes": 45}))).await;
    assert_eq!(st, StatusCode::OK);
    let (_, r) = call(&app, Method::GET, "/api/routine", None).await;
    assert_eq!(r["nudge_minutes"], 45);
}

#[tokio::test]
async fn me_reports_user_and_auth_mode() {
    let app = app().await;
    let (st, me) = call(&app, Method::GET, "/api/me", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(me["username"], "tester");
    assert_eq!(me["auth_mode"], "none");
}

#[tokio::test]
async fn calendar_subscription_marks_holiday_and_vacation() {
    let (app, db) = app_with_db().await;
    call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    sqlx::query("UPDATE habits SET start_date = ?").bind(day(-10)).execute(&db).await.unwrap();
    let uid: i64 = sqlx::query_scalar("SELECT id FROM users LIMIT 1").fetch_one(&db).await.unwrap();
    let sub = sqlx::query("INSERT INTO calendar_subs (user_id, url) VALUES (?, 'https://x.example/a.ics')").bind(uid).execute(&db).await.unwrap().last_insert_rowid();
    let ymd = |o: i64| (crate::habits::today() + chrono::Duration::days(o)).format("%Y%m%d").to_string();
    let ics = format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:{}\r\nSUMMARY:Feiertag Test\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\nSUMMARY:Urlaub Meer\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        ymd(0), ymd(-5), ymd(-3));
    let (h, v) = crate::calsub::apply_ics(&db, uid, sub, &ics).await.unwrap();
    assert_eq!((h, v), (1, 2));
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    assert_eq!(t["day_type"]["system"], "holiday");
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={}", day(-4)), None).await;
    assert_eq!(t["day_type"]["system"], "vacation");
    // Urlaub aus dem Kalender pausiert die Habits an diesem Tag.
    assert_eq!(t["items"][0]["paused"], true);
    // Übersicht zeigt Anzahlen, keine Termine.
    let (st, o) = call(&app, Method::GET, "/api/calendar-subs", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!((o["subs"][0]["holidays"].clone(), o["subs"][0]["vacation"].clone()), (json!(1), json!(2)));
    assert!(o["subs"][0].get("title").is_none());
    // Eigene Suchwörter, ungültige Adresse, Abo entfernen.
    let (st, _) = call(&app, Method::PUT, "/api/calendar-subs/words", Some(json!({"holiday_words": "freier tag", "vacation_words": ""}))).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = call(&app, Method::POST, "/api/calendar-subs", Some(json!({"url": "ftp://x/y"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::DELETE, &format!("/api/calendar-subs/{sub}"), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM calendar_days").fetch_one(&db).await.unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn public_fields_are_granular() {
    let (app, db) = app_with_db().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let id = a["id"].as_i64().unwrap();
    let uid: String = sqlx::query_scalar("SELECT uid FROM habits WHERE id = ?").bind(id).fetch_one(&db).await.unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true}))).await;
    call(&app, Method::PUT, &format!("/api/habits/{id}/public"), Some(json!({"public": true}))).await;
    let (_, s) = call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true}))).await;
    // Standard: Kennzahlen, Raster, Name und Übernehmen an, Level aus.
    assert_eq!((s["show"]["stats"].clone(), s["show"]["level"].clone(), s["show"]["adopt"].clone()), (json!(true), json!(false), json!(true)));
    let (_, p) = call(&app, Method::GET, "/api/public/u/tester", None).await;
    assert!(p.get("level").is_none() && p.get("total").is_some() && p.get("days").is_some());
    assert_eq!(p["habits"][0]["adopt"], true);
    // Level an, Kennzahlen und Raster aus, nur der Benutzername.
    call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true, "show": {"level": true, "stats": false, "heatmap": false, "name": false}}))).await;
    let (_, p) = call(&app, Method::GET, "/api/public/u/tester", None).await;
    assert_eq!(p["level"]["level"], 1);
    assert!(p.get("total").is_none() && p.get("best_streak").is_none() && p.get("days").is_none());
    assert_eq!(p["name"], "tester");
    // Je Habit: nur Serie, keine Stärke, keine Aktivität, nicht übernehmbar.
    let (_, f) = call(&app, Method::PUT, &format!("/api/habits/{id}/public"), Some(json!({"fields": {"strength": false, "activity": false, "adopt": false}}))).await;
    assert_eq!((f["public"].clone(), f["fields"]["streak"].clone(), f["fields"]["strength"].clone()), (json!(true), json!(true), json!(false)));
    let (_, p) = call(&app, Method::GET, "/api/public/u/tester", None).await;
    let h = &p["habits"][0];
    assert!(h.get("streak").is_some() && h.get("strength").is_none() && h.get("strip").is_none());
    assert_eq!(h["adopt"], false);
    let (st, _) = call(&app, Method::GET, &format!("/api/templates/{uid}"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (_, g) = call(&app, Method::GET, &format!("/api/habits/{id}/public"), None).await;
    assert_eq!(g["fields"]["adopt"], false);
}

#[tokio::test]
async fn review_month_and_year() {
    let app = app().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let id = a["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true}))).await;
    let at = day(0);
    let (st, m) = call(&app, Method::GET, &format!("/api/review?period=month&at={at}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m["period"], "month");
    let n = m["per_day"].as_array().unwrap().len();
    assert!((28..=31).contains(&n));
    assert_eq!(m["done"], 1.0);
    let (_, y) = call(&app, Method::GET, &format!("/api/review?period=year&at={}", &at[..7]), None).await;
    assert_eq!(y["per_day"].as_array().unwrap().len(), 12);
    assert_eq!(y["week_start"].as_str().unwrap()[5..], *"01-01");
    let (_, w) = call(&app, Method::GET, "/api/review", None).await;
    assert_eq!((w["period"].clone(), w["per_day"].as_array().unwrap().len()), (json!("week"), 7));
    let (st, _) = call(&app, Method::GET, "/api/review?period=decade", None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn jokers_minimal_and_quit_mode() {
    let (app, db) = app_with_db().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Sport", "minimal": "Nur 5 Minuten"}))).await;
    let a_id = a["id"].as_i64().unwrap();
    assert_eq!(a["minimal"], "Nur 5 Minuten");
    // Minimalversion zählt als erledigt und wird markiert.
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{a_id}/check"), Some(json!({"minimal": true, "done": true}))).await;
    assert_eq!((t["items"][0]["done"].clone(), t["items"][0]["minimal_done"].clone()), (json!(true), json!(true)));
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{a_id}/check"), Some(json!({"done": true}))).await;
    assert_eq!(t["items"][0]["minimal_done"], false);
    // Zahl-Habit mit Mindestwert: 3 von 10 reicht als Minimum, 1 nicht.
    let (_, c) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Seiten", "kind": "count", "target": 10, "unit": "S.", "minimal_target": 3}))).await;
    let c_id = c["id"].as_i64().unwrap();
    assert_eq!(c["minimal_target"], 3.0);
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{c_id}/check"), Some(json!({"value": 4}))).await;
    let item = t["items"].as_array().unwrap().iter().find(|i| i["habit"]["id"] == c_id).unwrap();
    assert_eq!((item["done"].clone(), item["minimal_done"].clone()), (json!(true), json!(true)));
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{c_id}/check"), Some(json!({"value": 1}))).await;
    let item = t["items"].as_array().unwrap().iter().find(|i| i["habit"]["id"] == c_id).unwrap();
    assert_eq!(item["done"], false);
    // Abbauen: Ziel ist eine Obergrenze.
    let (_, q) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Kaffee", "kind": "count", "target": 2, "unit": "Tassen", "mode": "quit"}))).await;
    let q_id = q["id"].as_i64().unwrap();
    assert_eq!(q["mode"], "quit");
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{q_id}/check"), Some(json!({"value": 2}))).await;
    let item = t["items"].as_array().unwrap().iter().find(|i| i["habit"]["id"] == q_id).unwrap();
    assert_eq!(item["done"], true);
    let (_, t) = call(&app, Method::PUT, &format!("/api/habits/{q_id}/check"), Some(json!({"value": 3}))).await;
    let item = t["items"].as_array().unwrap().iter().find(|i| i["habit"]["id"] == q_id).unwrap();
    assert_eq!(item["done"], false);
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "x", "mode": "kaputt"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Joker: Standard aus, dann unbegrenzt überspringen. Mit 1 Joker ist der zweite Tag im Monat gesperrt.
    sqlx::query("UPDATE habits SET start_date = ?").bind(day(-40)).execute(&db).await.unwrap();
    let skip = |d: String| json!({"date": d, "skip": true});
    let first = chrono::NaiveDate::parse_from_str(&day(0), "%Y-%m-%d").unwrap().format("%Y-%m-01").to_string();
    let second = chrono::NaiveDate::parse_from_str(&first, "%Y-%m-%d").unwrap() + chrono::Duration::days(1);
    let second = second.format("%Y-%m-%d").to_string();
    if first <= day(0) && second <= day(0) {
        let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{a_id}/check"), Some(skip(first.clone()))).await;
        assert_eq!(st, StatusCode::OK);
        call(&app, Method::PUT, "/api/routine", Some(json!({"workdays": 31, "nudge_minutes": 60, "jokers": 1}))).await;
        let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{a_id}/check"), Some(skip(second.clone()))).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        // Schon übersprungen kostet nichts, und ein anderes Habit hat eigene Joker.
        let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{a_id}/check"), Some(skip(first.clone()))).await;
        assert_eq!(st, StatusCode::OK);
        let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{c_id}/check"), Some(skip(second))).await;
        assert_eq!(st, StatusCode::OK);
    }
    let (st, r) = call(&app, Method::PUT, "/api/routine", Some(json!({"workdays": 31, "nudge_minutes": 60, "jokers": 99}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, r2) = call(&app, Method::GET, "/api/routine", None).await;
    assert!(r2["jokers"].is_number());
    let _ = r;
}

#[tokio::test]
async fn goal_progress_values_and_period_goals() {
    let app = app().await;
    let (st, goal) = call(&app, Method::POST, "/api/goals", Some(json!({
        "title": "Abnehmen", "color": "red", "unit": "kg", "start_value": 90.0, "target_value": 85.0,
        "start_date": "2026-01-01", "target_date": "2099-01-01"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let gid = goal["id"].as_i64().unwrap();
    let (st, _) = call(&app, Method::POST, "/api/goals", Some(json!({"title": "Halb", "start_value": 1.0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "Start ohne Ziel");
    let (st, _) = call(&app, Method::POST, &format!("/api/goals/{gid}/values"), Some(json!({"day": "2026-01-02", "value": 88.0}))).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    call(&app, Method::POST, &format!("/api/goals/{gid}/values"), Some(json!({"day": "2026-01-02", "value": 87.5}))).await;
    let (st, _) = call(&app, Method::POST, &format!("/api/goals/{gid}/values"), Some(json!({"day": "2999-01-01", "value": 1.0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, goals) = call(&app, Method::GET, "/api/goals", None).await;
    let g = &goals[0];
    assert_eq!(g["current"], 87.5);
    assert!((g["progress"].as_f64().unwrap() - 0.5).abs() < 1e-9, "Weg von 90 nach 85, aktuell 87,5");
    assert_eq!(g["values"].as_array().unwrap().len(), 1);
    assert_eq!(g["on_track"], true);
    let (_, _) = call(&app, Method::DELETE, &format!("/api/goals/{gid}/values/2026-01-02"), None).await;
    let (_, goals) = call(&app, Method::GET, "/api/goals", None).await;
    assert_eq!(goals[0]["progress"], 0.0);

    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen"}))).await;
    let today = crate::habits::fmt(crate::habits::today());
    let (st, _) = call(&app, Method::POST, "/api/period-goals", Some(json!({"period": "month", "target": 12, "habit_id": h["id"]}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = call(&app, Method::POST, "/api/period-goals", Some(json!({"period": "year", "target": 100}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = call(&app, Method::POST, "/api/period-goals", Some(json!({"period": "month", "target": 40, "habit_id": h["id"]}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/period-goals", Some(json!({"period": "month", "target": 5, "period_key": "2020-01"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    call(&app, Method::PUT, &format!("/api/habits/{}/check", h["id"]), Some(json!({"date": today, "done": true}))).await;
    let (_, list) = call(&app, Method::GET, "/api/period-goals", None).await;
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2, "das Ziel für 2020-01 ist nicht aktuell");
    assert!(list.iter().all(|p| p["count"] == 1));
    assert_eq!(list.iter().find(|p| p["period"] == "month").unwrap()["remaining"], 11);
}

#[tokio::test]
async fn secrets_are_stored_encrypted() {
    let (app, db) = app_with_db().await;
    call(&app, Method::PUT, "/api/settings", Some(json!({"caldav_url": "https://rad.example.org/u/h/", "caldav_user": "a", "password": "klartext-pw", "default_reminder_time": "08:00", "default_reminder_lead": 0}))).await;
    let stored: String = sqlx::query_scalar("SELECT caldav_password FROM users LIMIT 1").fetch_one(&db).await.unwrap();
    assert!(stored.starts_with("enc:v1:") && !stored.contains("klartext"));
    assert_eq!(crate::secrets::open(&stored).unwrap(), "klartext-pw");
    let (_, st) = call(&app, Method::GET, "/api/settings", None).await;
    assert_eq!(st["has_password"], true);
    // Altbestand im Klartext wird beim Start umgeschrieben.
    sqlx::query("UPDATE users SET caldav_password = 'alt-pw'").execute(&db).await.unwrap();
    crate::secrets::migrate(&db).await.unwrap();
    let stored: String = sqlx::query_scalar("SELECT caldav_password FROM users LIMIT 1").fetch_one(&db).await.unwrap();
    assert!(stored.starts_with("enc:v1:"));
    assert_eq!(crate::secrets::open(&stored).unwrap(), "alt-pw");
}

#[tokio::test]
async fn onboarding_progress_is_per_user_and_reversible() {
    let app = app().await;
    let (_, me) = call(&app, Method::GET, "/api/me", None).await;
    assert_eq!(me["onboarding_state"], "offen");
    assert_eq!(me["onboarding_done"], false);
    assert_eq!(me["tour_done"], false);
    let (_, r) = call(&app, Method::PUT, "/api/me/onboarding", Some(json!({"skipped": true}))).await;
    assert_eq!(r["onboarding_state"], "uebersprungen");
    assert_eq!(r["onboarding_done"], true);
    let (_, r) = call(&app, Method::PUT, "/api/me/onboarding", Some(json!({"onboarding_done": true, "tour_done": true}))).await;
    assert_eq!(r["onboarding_state"], "erledigt");
    assert!(r["onboarding_at"].is_string());
    assert_eq!(r["tour_done"], true);
    // Überspringen ändert einen Abschluss nicht, Wieder-Anbieten öffnet ihn.
    let (_, r) = call(&app, Method::PUT, "/api/me/onboarding", Some(json!({"skipped": true}))).await;
    assert_eq!(r["onboarding_state"], "erledigt");
    let (_, r) = call(&app, Method::PUT, "/api/me/onboarding", Some(json!({"skipped": false}))).await;
    assert_eq!(r["onboarding_state"], "offen");
    let (_, me) = call(&app, Method::GET, "/api/me", None).await;
    assert_eq!(me["onboarding_done"], false);
}

#[tokio::test]
async fn onboarding_migration_skips_users_with_habits() {
    let (app, db) = app_with_db().await;
    call(&app, Method::POST, "/api/habits", Some(json!({"title": "Alt"}))).await;
    sqlx::query("UPDATE users SET onboarding_done_at = NULL").execute(&db).await.unwrap();
    sqlx::query("UPDATE users SET onboarding_done_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id IN (SELECT user_id FROM habits)").execute(&db).await.unwrap();
    let (_, me) = call(&app, Method::GET, "/api/me", None).await;
    assert_eq!(me["onboarding_state"], "erledigt");
}

#[tokio::test]
async fn custom_day_types_calendar_and_strict_windows() {
    let (app, db) = app_with_db().await;
    let (_, dt) = call(&app, Method::GET, "/api/day-types", None).await;
    let (work, free) = (dt["types"][0]["id"].as_i64().unwrap(), dt["types"][1]["id"].as_i64().unwrap());
    // Neuer Typ Homeoffice, nimmt Mittwoch (Bit 4) vom Arbeitstag.
    let (st, dt) = call(&app, Method::POST, "/api/day-types", Some(json!({"name": "Homeoffice", "color": "green", "weekdays": 4, "cal_words": "homeoffice, mobiles arbeiten"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let home = dt["types"][3]["id"].as_i64().unwrap();
    let krank = dt["types"][2]["id"].as_i64().unwrap();
    assert_eq!((dt["types"][2]["name"].clone(), dt["types"][2]["pauses"].clone()), (json!("Krank"), json!(true)));
    assert_eq!(dt["types"][0]["weekdays"], 27, "Mittwoch gehört nur noch einem Typ");
    let (st, _) = call(&app, Method::POST, "/api/day-types", Some(json!({"name": "homeoffice"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "Namen sind eindeutig");
    let (st, _) = call(&app, Method::POST, "/api/day-types", Some(json!({"name": "X", "color": "neon"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Reihenfolge ändern: Homeoffice an den Anfang, unvollständige Listen werden abgelehnt.
    let ids: Vec<i64> = dt["types"].as_array().unwrap().iter().map(|t| t["id"].as_i64().unwrap()).collect();
    let mut flipped = ids.clone();
    flipped.reverse();
    let (st, ord) = call(&app, Method::PUT, "/api/day-types/order", Some(json!({"ids": flipped}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ord["types"][0]["id"].as_i64().unwrap(), *flipped.first().unwrap());
    let (st, _) = call(&app, Method::PUT, "/api/day-types/order", Some(json!({"ids": [ids[0]]}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::PUT, "/api/day-types/order", Some(json!({"ids": ids.iter().map(|_| ids[0]).collect::<Vec<_>>()}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    call(&app, Method::PUT, "/api/day-types/order", Some(json!({"ids": ids}))).await;

    let mk = |title: &str, windows: Value| json!({ "title": title, "windows": windows });
    call(&app, Method::POST, "/api/habits", Some(mk("Büro", json!([{"day_type_id": work, "from": "18:00"}])))).await;
    call(&app, Method::POST, "/api/habits", Some(mk("Zuhause", json!([{"day_type_id": home, "from": "07:00", "to": "08:00"}])))).await;
    call(&app, Method::POST, "/api/habits", Some(mk("Immer", json!([])))).await;
    sqlx::query("UPDATE habits SET start_date = '2020-01-01'").execute(&db).await.unwrap();
    let titles = |t: &Value| t["items"].as_array().unwrap().iter().map(|i| i["habit"]["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let weekday_of = |date: &str| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap().format("%a").to_string();

    // Kalenderansicht: jeder Tag mit seinem Typ.
    let month = crate::habits::today().format("%Y-%m").to_string();
    let (st, cal) = call(&app, Method::GET, &format!("/api/day-types/calendar?month={month}"), None).await;
    assert_eq!(st, StatusCode::OK);
    for d in cal["days"].as_array().unwrap() {
        let name = d["type"]["name"].as_str().unwrap();
        let expect = match weekday_of(d["date"].as_str().unwrap()).as_str() { "Wed" => "Homeoffice", "Sat" | "Sun" => "Frei", _ => "Arbeitstag" };
        assert_eq!(name, expect, "{}", d["date"]);
    }
    let (st, _) = call(&app, Method::GET, "/api/day-types/calendar?month=quatsch", None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Heute im Büro, Homeoffice oder frei: nur passende Habits (strenge Fenster).
    let find = |t: &str| cal["days"].as_array().unwrap().iter().find(|d| d["type"]["name"] == t).map(|d| d["date"].as_str().unwrap().to_string()).unwrap();
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={}", find("Arbeitstag")), None).await;
    assert_eq!(titles(&t), ["Büro", "Immer"]);
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={}", find("Homeoffice")), None).await;
    assert_eq!(titles(&t), ["Zuhause", "Immer"]);
    assert_eq!(t["items"][0]["slot"]["from"], "07:00");
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={}", find("Frei")), None).await;
    assert_eq!(titles(&t), ["Immer"]);

    // Ein ganztägiger Kalender-Termin mit Suchwort macht aus einem Bürotag einen Homeoffice-Tag.
    let uid: i64 = sqlx::query_scalar("SELECT id FROM users LIMIT 1").fetch_one(&db).await.unwrap();
    let sub = sqlx::query("INSERT INTO calendar_subs (user_id, url) VALUES (?, 'https://x.example/a.ics')").bind(uid).execute(&db).await.unwrap().last_insert_rowid();
    let office = find("Arbeitstag").replace('-', "");
    let ics = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:{office}\r\nSUMMARY:Homeoffice heute\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
    crate::calsub::apply_ics(&db, uid, sub, &ics).await.unwrap();
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={}", find("Arbeitstag")), None).await;
    assert_eq!(t["day_type"]["name"], "Homeoffice");

    // Eigener Feiertagskalender: jeder ganztägige Termin ist ein Feiertag, egal wie er heißt.
    let hsub = sqlx::query("INSERT INTO calendar_subs (user_id, url, mode) VALUES (?, 'https://x.example/h.ics', 'holiday')").bind(uid).execute(&db).await.unwrap().last_insert_rowid();
    let free_dashed = find("Frei");
    let free_day = free_dashed.replace('-', "");
    let ics = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:{free_day}\r\nSUMMARY:Schulfrei\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:{free_day}T100000\r\nDTEND:{free_day}T110000\r\nSUMMARY:Termin\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
    let (h, v) = crate::calsub::apply_ics(&db, uid, hsub, &ics).await.unwrap();
    assert_eq!((h, v), (1, 0));
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={free_dashed}"), None).await;
    assert_eq!(t["day_type"]["system"], "holiday");
    let (st, _) = call(&app, Method::PUT, &format!("/api/calendar-subs/{hsub}/mode"), Some(json!({"mode": "quatsch"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Feiertage bekommen den gewählten Typ (hier: Frei).
    let (st, _) = call(&app, Method::PUT, "/api/day-types/holiday", Some(json!({"type_id": free}))).await;
    assert_eq!(st, StatusCode::OK);

    // Der Rhythmus folgt: ein Habit nur für Büro-Tage ist an Mi, Sa und So nicht planmäßig.
    let id: i64 = sqlx::query_scalar("SELECT id FROM habits WHERE title = 'Büro'").fetch_one(&db).await.unwrap();
    let hb = crate::habits::get_habit(&db, uid, id).await.unwrap();
    assert_eq!(hb.schedule().weekdays, 0b0011011);
    assert_eq!(hb.blocked_days, 0b1100100);

    // Einzelnen Tag überschreiben: spontan Homeoffice, krank (pausiert die Habits), zurücksetzen.
    // Ein zweiter Arbeitstag, der nicht schon durch den Kalender-Termin oben Homeoffice ist.
    let day = cal["days"].as_array().unwrap().iter().filter(|d| d["type"]["name"] == "Arbeitstag").nth(1).map(|d| d["date"].as_str().unwrap().to_string()).unwrap();
    let (st, info) = call(&app, Method::PUT, &format!("/api/day-overrides/{day}"), Some(json!({"type_id": home}))).await;
    assert_eq!((st, info["name"].clone(), info["overridden"].clone()), (StatusCode::OK, json!("Homeoffice"), json!(true)));
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={day}"), None).await;
    assert_eq!(titles(&t), ["Zuhause", "Immer"]);
    let (_, cal) = call(&app, Method::GET, &format!("/api/day-types/calendar?month={month}"), None).await;
    assert!(cal["days"].as_array().unwrap().iter().any(|d| d["date"] == day.as_str() && d["type"]["overridden"] == true));
    call(&app, Method::PUT, &format!("/api/day-overrides/{day}"), Some(json!({"type_id": krank}))).await;
    let (_, t) = call(&app, Method::GET, &format!("/api/today?date={day}"), None).await;
    assert_eq!((t["day_type"]["system"].clone(), t["items"][0]["paused"].clone()), (json!("pause"), json!(true)));
    let (st, _) = call(&app, Method::PUT, &format!("/api/day-overrides/{day}"), Some(json!({"type_id": 99999}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::PUT, "/api/day-types/holiday", Some(json!({"type_id": krank}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "Feiertage pausieren nicht");
    let (st, info) = call(&app, Method::DELETE, &format!("/api/day-overrides/{day}"), None).await;
    assert_eq!((st, info["name"].clone(), info["overridden"].clone()), (StatusCode::OK, json!("Arbeitstag"), json!(false)));

    // Löschen: die Wochentage gehen an den ersten anderen Typ, Fenster verschwinden, ein Typ bleibt immer.
    let (st, dt) = call(&app, Method::DELETE, &format!("/api/day-types/{home}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!((dt["types"].as_array().unwrap().len(), dt["types"][0]["weekdays"].clone()), (3, json!(31)));
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habit_windows WHERE day_type_id = ?").bind(home).fetch_one(&db).await.unwrap();
    assert_eq!(n, 0);
    call(&app, Method::DELETE, &format!("/api/day-types/{free}"), None).await;
    let (st, _) = call(&app, Method::DELETE, &format!("/api/day-types/{work}"), None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[test]
fn calendar_type_words_match_whole_day_events_only() {
    use crate::calsub::{classify_type, Ev};
    let ev = |t: &str, whole| Ev { title: t.into(), start: chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(), end: chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(), whole_day: whole };
    let types = vec![(7, vec!["homeoffice".to_string()]), (9, vec!["dienstreise".to_string()])];
    assert_eq!(classify_type(&ev("Mein Homeoffice", true), &types), Some(7));
    assert_eq!(classify_type(&ev("Dienstreise Berlin", true), &types), Some(9));
    assert_eq!(classify_type(&ev("Homeoffice", false), &types), None);
    assert_eq!(classify_type(&ev("Zahnarzt", true), &types), None);
}

#[tokio::test]
async fn library_pages_tick_habits_and_never_undo() {
    let (app, db) = app_with_db().await;
    let (_, check) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let (_, count) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Seiten", "kind": "count", "target": 20}))).await;
    let (_, other) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Sport"}))).await;
    let (cid, nid, oid) = (check["id"].as_i64().unwrap(), count["id"].as_i64().unwrap(), other["id"].as_i64().unwrap());
    for (id, min) in [(cid, 10), (nid, 1)] {
        let (st, _) = call(&app, Method::PUT, "/api/library/habit", Some(json!({"habit_id": id, "enabled": true, "min_pages": min}))).await;
        assert_eq!(st, StatusCode::OK);
    }
    let (st, _) = call(&app, Method::PUT, "/api/library/habit", Some(json!({"habit_id": cid, "enabled": true, "min_pages": 0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let uid: i64 = sqlx::query_scalar("SELECT id FROM users LIMIT 1").fetch_one(&db).await.unwrap();
    let status = |id: i64| {
        let db = db.clone();
        async move { sqlx::query_as::<_, (String, Option<f64>)>("SELECT status, value FROM checks WHERE habit_id = ? AND day = ?").bind(id).bind(crate::habits::fmt(crate::habits::today())).fetch_optional(&db).await.unwrap() }
    };
    // Weniger als die Mindestzahl: Ja/Nein bleibt offen, Zahl bekommt den Wert.
    crate::library::apply(&db, uid, 5).await.unwrap();
    assert!(status(cid).await.is_none());
    assert_eq!(status(nid).await.unwrap().1, Some(5.0));
    // Mehr gelesen: Ja/Nein wird erledigt, Zahl wächst, nicht verknüpftes Habit bleibt unberührt.
    crate::library::apply(&db, uid, 25).await.unwrap();
    assert_eq!(status(cid).await.unwrap().0, "done");
    assert_eq!(status(nid).await.unwrap(), ("done".to_string(), Some(25.0)));
    assert!(status(oid).await.is_none());
    // Ein kleinerer Wert nimmt nie etwas zurück.
    crate::library::apply(&db, uid, 3).await.unwrap();
    assert_eq!(status(nid).await.unwrap().1, Some(25.0));
    // Übersicht ohne Schlüssel, Verknüpfung entfernen.
    let (_, o) = call(&app, Method::GET, "/api/library", None).await;
    assert_eq!((o["linked"].clone(), o["habits"].as_array().unwrap().len()), (json!(false), 2));
    let (st, _) = call(&app, Method::PUT, "/api/library", Some(json!({"base_url": "ftp://x"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::PUT, "/api/library", Some(json!({"base_url": "https://lib.example.org"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "ohne Schlüssel keine Verknüpfung");
}

#[tokio::test]
async fn backfills_count_in_stats_but_not_in_streaks() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym"}))).await;
    let id = h["id"].as_i64().unwrap();
    let day = |off: i64| crate::habits::fmt(crate::habits::today() - chrono::Duration::days(off));
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/backfills"), Some(json!({"from": day(40), "to": day(1), "count": 35, "note": "Jahr bisher"}))).await;
    assert_eq!(st, StatusCode::CREATED);
    // Mehr als einmal pro Tag, umgedrehter Zeitraum, Zukunft: abgelehnt.
    for body in [json!({"from": day(2), "to": day(1), "count": 3}), json!({"from": day(1), "to": day(2), "count": 1}), json!({"from": day(1), "to": crate::habits::fmt(crate::habits::today() + chrono::Duration::days(3)), "count": 1}), json!({"from": day(5), "to": day(1), "count": 0})] {
        let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/backfills"), Some(body)).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    }
    let (_, stats) = call(&app, Method::GET, "/api/stats", None).await;
    assert_eq!(stats["total"], 35);
    assert_eq!(stats["habits"][0]["total"], 35);
    assert_eq!(stats["habits"][0]["streak"], 0, "Serien bleiben unberührt");
    assert_eq!(stats["active_days"], 0, "keine erfundenen Einzeltage");
    let (_, l) = call(&app, Method::GET, &format!("/api/habits/{id}/backfills"), None).await;
    assert_eq!(l["total"], 35);
    let bid = l["items"][0]["id"].as_i64().unwrap();
    let (st, _) = call(&app, Method::DELETE, &format!("/api/backfills/{bid}"), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, stats) = call(&app, Method::GET, "/api/stats", None).await;
    assert_eq!(stats["total"], 0);
}

#[tokio::test]
async fn backfills_count_in_period_goals_by_end_date() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym"}))).await;
    let id = h["id"].as_i64().unwrap();
    let day = |off: i64| crate::habits::fmt(crate::habits::today() - chrono::Duration::days(off));
    // Zeitraum reicht über die Monats- und Jahresgrenze zurück, endet aber gestern.
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/backfills"), Some(json!({"from": day(400), "to": day(1), "count": 30}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = call(&app, Method::POST, "/api/period-goals", Some(json!({"period": "year", "target": 100, "habit_id": id}))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (_, l) = call(&app, Method::GET, "/api/period-goals", None).await;
    let n = l.as_array().unwrap().iter().map(|g| g["count"].as_i64().unwrap()).sum::<i64>();
    // Gestern kann im Vorjahr liegen (1. Januar); sonst zählt die Summe.
    let yesterday_same_year = crate::habits::today().pred_opt().map(|d| chrono::Datelike::year(&d)) == Some(chrono::Datelike::year(&crate::habits::today()));
    assert_eq!(n, if yesterday_same_year { 30 } else { 0 });
}

async fn call_with(app: &Router, method: Method, uri: &str, headers: &[(&str, &str)]) -> StatusCode {
    let mut req = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap().status()
}

#[tokio::test]
async fn csrf_blocks_cross_site_writes_only() {
    let app = app().await;
    let uri = "/api/check-all";
    // Ohne Header (curl, Skripte) und mit passender Origin erlaubt.
    assert_ne!(call_with(&app, Method::POST, uri, &[]).await, StatusCode::FORBIDDEN);
    assert_ne!(call_with(&app, Method::POST, uri, &[("host", "habits.example.org"), ("origin", "https://habits.example.org")]).await, StatusCode::FORBIDDEN);
    assert_ne!(call_with(&app, Method::POST, uri, &[("host", "habits.example.org:443"), ("origin", "https://habits.example.org")]).await, StatusCode::FORBIDDEN);
    assert_ne!(call_with(&app, Method::POST, uri, &[("sec-fetch-site", "same-origin")]).await, StatusCode::FORBIDDEN);
    // Fremde Origin, Sec-Fetch-Site cross-site, Origin null: 403.
    assert_eq!(call_with(&app, Method::POST, uri, &[("host", "habits.example.org"), ("origin", "https://evil.example")]).await, StatusCode::FORBIDDEN);
    assert_eq!(call_with(&app, Method::POST, uri, &[("sec-fetch-site", "cross-site")]).await, StatusCode::FORBIDDEN);
    assert_eq!(call_with(&app, Method::DELETE, "/api/habits/1", &[("host", "a.example"), ("origin", "null")]).await, StatusCode::FORBIDDEN);
    // X-Forwarded-Host zählt nur von einem vertrauenswürdigen Peer (hier kein Peer).
    assert_eq!(call_with(&app, Method::POST, uri, &[("host", "internal:8080"), ("x-forwarded-host", "habits.example.org"), ("origin", "https://habits.example.org")]).await, StatusCode::FORBIDDEN);
    // Lesen bleibt unberührt.
    assert_eq!(call_with(&app, Method::GET, "/api/me", &[("sec-fetch-site", "cross-site")]).await, StatusCode::OK);
}

#[tokio::test]
async fn security_headers_per_path() {
    let app = app().await;
    let get = |uri: &'static str| {
        let app = app.clone();
        async move { app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap() }
    };
    let me = get("/api/me").await;
    assert_eq!(me.headers()["cache-control"], "no-store");
    assert_eq!(me.headers()["cross-origin-opener-policy"], "same-origin");
    assert_eq!(me.headers()["cross-origin-resource-policy"], "same-origin");
    assert!(me.headers()["permissions-policy"].to_str().unwrap().contains("camera=()"));
    assert!(get("/api/health").await.headers().get("cache-control").is_none());
    assert!(get("/widget/x").await.headers().get("cross-origin-resource-policy").is_none());
}

#[tokio::test]
async fn fetching_internal_addresses_is_refused_without_leaking_them() {
    let (_, db) = app_with_db().await;
    let state = AppState::new(db, Config::test());
    let ok = crate::netguard::check_str(&state.allow, "http://169.254.169.254/").await.unwrap_err().to_string();
    assert!(!ok.contains("169.254"));
    assert!(crate::netguard::check_str(&state.allow, "http://127.0.0.1:5232/").await.is_err());
}

#[tokio::test]
async fn group_owner_can_manage_members_and_rotate_code() {
    let (app, db) = app_with_db().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen"}))).await;
    let id = a["id"].as_i64().unwrap();
    let (_, s) = call(&app, Method::POST, &format!("/api/habits/{id}/share"), None).await;
    let code = s["code"].as_str().unwrap().to_string();
    let anna: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ('anna', 'Anna') RETURNING id").fetch_one(&db).await.unwrap();
    let hid: i64 = sqlx::query_scalar("INSERT INTO habits (user_id, uid, title, start_date, share_code) VALUES (?, 'u2', 'Laufen', ?, ?) RETURNING id")
        .bind(anna).bind(day(-5)).bind(&code).fetch_one(&db).await.unwrap();
    sqlx::query("INSERT INTO checks (habit_id, day) VALUES (?, ?)").bind(hid).bind(day(0)).execute(&db).await.unwrap();

    let (st, m) = call(&app, Method::GET, &format!("/api/habits/{id}/manage"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m["is_owner"], true);
    assert_eq!(m["code"].as_str().unwrap(), code);
    assert_eq!(m["summary"]["members"], 2);
    assert_eq!(m["summary"]["done_today"], 1);
    assert_eq!(m["members"][1]["username"], "anna");
    assert_eq!(m["members"][1]["total"], 1);

    // Sich selbst und Unbekannte entfernt man nicht.
    let (st, _) = call(&app, Method::DELETE, &format!("/api/habits/{id}/members/tester"), None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::DELETE, &format!("/api/habits/{id}/members/fremd"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Neuer Code: alle bleiben beisammen, der alte Code ist ungültig.
    let (st, r) = call(&app, Method::POST, &format!("/api/habits/{id}/share/rotate"), None).await;
    assert_eq!(st, StatusCode::OK);
    let new = r["code"].as_str().unwrap().to_string();
    assert_ne!(new, code);
    let (_, m) = call(&app, Method::GET, &format!("/api/habits/{id}/manage"), None).await;
    assert_eq!(m["summary"]["members"], 2);
    let (st, _) = call(&app, Method::POST, "/api/share/join", Some(json!({"code": code}))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Anna wird entfernt: sie behält ihr Habit samt Eintrag, ist aber nicht mehr in der Gruppe.
    let (st, _) = call(&app, Method::DELETE, &format!("/api/habits/{id}/members/anna"), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, m) = call(&app, Method::GET, &format!("/api/habits/{id}/manage"), None).await;
    assert_eq!(m["summary"]["members"], 1);
    let left: (Option<String>, i64) = sqlx::query_as("SELECT share_code, (SELECT COUNT(*) FROM checks WHERE habit_id = habits.id) FROM habits WHERE id = ?").bind(hid).fetch_one(&db).await.unwrap();
    assert_eq!(left, (None, 1));

    // Gehört die Gruppe jemand anderem, darf ich nichts verwalten.
    sqlx::query("UPDATE habits SET share_code = ? WHERE id = ?").bind(&new).bind(hid).execute(&db).await.unwrap();
    sqlx::query("UPDATE habit_groups SET owner_id = ? WHERE code = ?").bind(anna).bind(&new).execute(&db).await.unwrap();
    let (_, m) = call(&app, Method::GET, &format!("/api/habits/{id}/manage"), None).await;
    assert_eq!((m["is_owner"].clone(), m["code"].clone()), (json!(false), json!(null)));
    let (st, _) = call(&app, Method::DELETE, &format!("/api/habits/{id}/members/anna"), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/share/rotate"), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

async fn body_text(app: &Router, uri: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
    let mut req = Request::builder().uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let st = res.status();
    (st, String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned())
}

#[tokio::test]
async fn home_is_the_app_for_signed_in_and_the_overview_for_everyone_else() {
    // Ohne Anmeldung (lokal): die App.
    let local = app().await;
    assert!(body_text(&local, "/", &[]).await.1.contains("/js/app.js"));
    // Hinter Authelia ohne vertrauenswürdigen Proxy oder Benutzer-Header: die öffentliche Übersicht.
    let dir = std::env::temp_dir().join(format!("habits-test-{}", ulid::Ulid::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = open_db(&format!("sqlite://{}", dir.join("t.sqlite").display())).await.unwrap();
    let mut cfg = Config::test();
    cfg.auth_mode = crate::config::AuthMode::Authelia;
    let anon = build_app(AppState::new(db, cfg));
    let (st, html) = body_text(&anon, "/", &[("remote-user", "mallory")]).await;
    assert_eq!(st, StatusCode::OK);
    assert!(html.contains("/js/public.js") && !html.contains("/js/app.js"), "ein gefälschter Header ohne vertrauenswürdigen Proxy zählt nicht");
    assert!(body_text(&local, "/start", &[]).await.1.contains("/js/public.js"), "/start ist immer die Übersicht");
}

#[tokio::test]
async fn public_directory_lists_only_those_who_opted_in() {
    let app = app().await;
    let (_, empty) = call(&app, Method::GET, "/api/public/users", None).await;
    assert_eq!(empty["users"], json!([]));
    // Öffentliches Profil allein reicht nicht, das Auflisten ist ein eigener Schalter.
    call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true, "bio": "Hallo"}))).await;
    let (_, d) = call(&app, Method::GET, "/api/public/users", None).await;
    assert_eq!(d["users"], json!([]));
    call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": true, "show": {"list": true}}))).await;
    let (_, d) = call(&app, Method::GET, "/api/public/users", None).await;
    assert_eq!(d["users"][0]["username"], "tester");
    assert_eq!(d["users"][0]["habits"], 0);
    // Profil wieder aus: verschwindet auch aus der Übersicht.
    call(&app, Method::PUT, "/api/public-settings", Some(json!({"enabled": false}))).await;
    let (_, d) = call(&app, Method::GET, "/api/public/users", None).await;
    assert_eq!(d["users"], json!([]));
}


async fn hook_import(app: &Router, token: &str, body: Value) -> (StatusCode, Value) {
    let req = Request::builder().method(Method::POST).uri("/api/hook/import").header("authorization", format!("Bearer {token}")).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn health_import_maps_workouts_to_habits_and_is_repeatable() {
    let app = app().await;
    let (_, gym) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym"}))).await;
    let (_, run) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen", "kind": "count", "target": 30, "unit": "Min"}))).await;
    let (_, t) = call(&app, Method::POST, "/api/tokens", Some(json!({"name": "Kurzbefehl"}))).await;
    let token = t["token"].as_str().unwrap().to_string();
    let (gid, rid) = (gym["id"].as_i64().unwrap(), run["id"].as_i64().unwrap());
    let (d1, d2) = (day(-5), day(-3));

    // Ohne Zuordnung: nichts geschrieben, die Trainingsarten werden gemeldet.
    let items = json!({"items": [
        {"type": "Traditional Strength Training", "date": format!("{d1}T18:00:00"), "duration": "55 min"},
        {"type": "Traditional Strength Training", "date": d2, "duration": 50},
        {"type": "Running", "date": d2, "duration": "20 min"},
        {"type": "Running", "date": d2, "duration": "15 min"},
    ]});
    let (st, r) = hook_import(&app, "hbt_falsch", items.clone()).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, r) = hook_import(&app, &token, items.clone()).await;
    assert_eq!((st, r["written"].clone()), (StatusCode::OK, json!(0)));
    assert_eq!(r["unmapped"].as_array().unwrap().len(), 2);

    // Zuordnung anlegen (Groß-/Kleinschreibung egal), fremdes Habit geht nicht.
    let (st, _) = call(&app, Method::PUT, "/api/workout-maps", Some(json!({"type": "Traditional Strength Training", "habit_id": gid}))).await;
    assert_eq!(st, StatusCode::CREATED);
    call(&app, Method::PUT, "/api/workout-maps", Some(json!({"type": " running ", "habit_id": rid}))).await;
    let (st, _) = call(&app, Method::PUT, "/api/workout-maps", Some(json!({"type": "Yoga", "habit_id": 9999}))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (_, l) = call(&app, Method::GET, "/api/workout-maps", None).await;
    assert_eq!(l["maps"].as_array().unwrap().len(), 2);
    assert!(l["suggestions"].as_array().unwrap().len() > 5);

    let (_, r) = hook_import(&app, &token, items.clone()).await;
    assert_eq!((r["written"].clone(), r["unmapped"].as_array().unwrap().len()), (json!(3), 0));
    let (_, a) = call(&app, Method::GET, &format!("/api/today?date={d2}"), None).await;
    let it = |id: i64| a["items"].as_array().unwrap().iter().find(|i| i["habit"]["id"] == id).unwrap().clone();
    assert_eq!(it(gid)["done"], true);
    assert_eq!(it(rid)["value"], 35.0);
    // Zweiter Upload ändert nichts.
    let (_, r) = hook_import(&app, &token, items).await;
    assert_eq!((r["written"].clone(), r["unchanged"].clone()), (json!(0), json!(3)));
    // Direkt per Habit mit Wert; zu kleiner Wert senkt nie.
    let (_, r) = hook_import(&app, &token, json!({"items": [{"habit": "Laufen", "date": d2, "value": 10}, {"habit": "Gibt es nicht", "date": d2}]})).await;
    assert_eq!((r["written"].clone(), r["missing"][0]["count"].clone()), (json!(0), json!(1)));
    // Zukunft und fehlende Angaben werden abgelehnt.
    let (st, _) = hook_import(&app, &token, json!({"items": [{"habit": "Gym", "date": day(10)}]})).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = hook_import(&app, &token, json!({"items": [{"date": d2}]})).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Zuordnung löschen.
    let mid = l["maps"][0]["id"].as_i64().unwrap();
    let (st, _) = call(&app, Method::DELETE, &format!("/api/workout-maps/{mid}"), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn health_import_writes_note_effort_and_creates_metric_habits() {
    let app = app().await;
    let (_, gym) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym"}))).await;
    let (_, t) = call(&app, Method::POST, "/api/tokens", Some(json!({"name": "Kurzbefehl"}))).await;
    let token = t["token"].as_str().unwrap().to_string();
    let gid = gym["id"].as_i64().unwrap();
    call(&app, Method::PUT, "/api/workout-maps", Some(json!({"type": "Traditional Strength Training", "habit_id": gid}))).await;
    let d = day(-1);
    let items = json!({"auto_create": true, "items": [
        {"type": "Traditional Strength Training", "date": d, "duration": "52 min", "energy": 310, "heart_rate": 128, "effort": 6},
        {"habit": "Schritte", "date": d, "value": 9500, "unit": "Schritte", "target": 8000},
        {"habit": "Schritte", "date": d, "value": 500},
    ]});
    let (st, r) = hook_import(&app, &token, items.clone()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(r["created"], json!(["Schritte"]));
    let (_, a) = call(&app, Method::GET, &format!("/api/today?date={d}"), None).await;
    let list = a["items"].as_array().unwrap();
    let g = list.iter().find(|i| i["habit"]["id"] == gid).unwrap();
    assert_eq!(g["done"], true);
    assert_eq!(g["note"], "Health: 52 Min, Anstrengung 3/5, Puls 128, 310 kcal");
    assert_eq!(g["effort"], 3);
    let steps = list.iter().find(|i| i["habit"]["title"] == "Schritte").unwrap();
    assert_eq!(steps["value"], 10000.0);
    // Wiederholung ändert nichts und legt nichts doppelt an.
    let (_, r) = hook_import(&app, &token, items).await;
    assert_eq!(r["written"], json!(0));
    assert_eq!(r["created"], json!([]));
    // Ohne auto_create bleibt ein unbekanntes Habit "missing".
    let (_, r) = hook_import(&app, &token, json!({"items": [{"habit": "Stehen", "date": d, "value": 10}]})).await;
    assert_eq!(r["missing"][0]["count"], 1);
}

#[tokio::test]
async fn scriptable_widget_script_is_served() {
    let app = app().await;
    let res = app.oneshot(Request::builder().uri("/widget/habits-widget.js").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(text.contains("Scriptable") && text.contains("/api/hook"));
}

#[tokio::test]
async fn priority_orders_habits_and_only_must_and_should_count_streaks() {
    let app = app().await;
    let mut ids = Vec::new();
    for (title, prio) in [("Schön", "nice"), ("Sollte", "should"), ("Muss", "must")] {
        let (st, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": title, "priority": prio}))).await;
        assert_eq!(st, StatusCode::CREATED);
        ids.push(h["id"].as_i64().unwrap());
    }
    let (st, _) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "X", "priority": "egal"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Standard ist "auf jeden Fall"
    let (_, d) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Standard"}))).await;
    assert_eq!(d["priority"], "must");
    for id in &ids {
        for off in [-1, 0] {
            call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true, "date": day(off)}))).await;
        }
    }
    let (_, t) = call(&app, Method::GET, "/api/today", None).await;
    let items = t["items"].as_array().unwrap();
    let order: Vec<&str> = items.iter().map(|i| i["habit"]["title"].as_str().unwrap()).collect();
    assert_eq!(order, ["Muss", "Standard", "Sollte", "Schön"]);
    let streak = |title: &str| items.iter().find(|i| i["habit"]["title"] == title).unwrap()["streak"].as_i64().unwrap();
    assert_eq!((streak("Muss"), streak("Sollte"), streak("Schön")), (2, 2, 0));
    let (_, s) = call(&app, Method::GET, "/api/stats", None).await;
    assert_eq!(s["best_streak"], 2);
}

#[tokio::test]
async fn delete_account_removes_everything_of_one_person_only() {
    let (app, db) = app_with_db().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen", "color": "blue"}))).await;
    let id = h["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true}))).await;
    let anna: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ('anna', 'Anna') RETURNING id").fetch_one(&db).await.unwrap();
    sqlx::query("INSERT INTO habits (user_id, uid, title, start_date) VALUES (?, 'ua', 'Laufen', '2026-01-01')").bind(anna).execute(&db).await.unwrap();

    // Ohne den richtigen Benutzernamen passiert nichts.
    let (st, _) = call(&app, Method::DELETE, "/api/account", Some(json!({"confirm": "falsch"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, list) = call(&app, Method::GET, "/api/habits", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (st, _) = call(&app, Method::DELETE, "/api/account", Some(json!({"confirm": "tester"}))).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let gone: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE title = 'Lesen'").fetch_one(&db).await.unwrap();
    let checks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks").fetch_one(&db).await.unwrap();
    let others: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE user_id = ?").bind(anna).fetch_one(&db).await.unwrap();
    assert_eq!((gone, checks, others), (0, 0, 1));

    // Die Anmeldung bleibt: der nächste Aufruf legt ein neues, leeres Konto an.
    let (st, list) = call(&app, Method::GET, "/api/habits", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn effort_is_optional_kept_and_cleared() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let id = h["id"].as_i64().unwrap();
    let put = |b: Value| { let app = app.clone(); async move { call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(b)).await } };
    let (_, t) = put(json!({"done": true})).await;
    assert!(t["items"][0]["effort"].is_null());
    let (_, t) = put(json!({"done": true, "effort": 4})).await;
    assert_eq!(t["items"][0]["effort"], 4);
    let (_, t) = put(json!({"done": true})).await;
    assert_eq!(t["items"][0]["effort"], 4, "bleibt erhalten");
    let (st, _) = put(json!({"done": true, "effort": 6})).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, t) = put(json!({"done": true, "effort": 0})).await;
    assert!(t["items"][0]["effort"].is_null());
    put(json!({"done": true, "effort": 2})).await;
    let (_, t) = put(json!({"done": false})).await;
    assert!(t["items"][0]["effort"].is_null(), "offen: keine Anstrengung");
}

#[tokio::test]
async fn effort_stats_average_distribution_and_open_days() {
    let app = app().await;
    let (_, s) = call(&app, Method::GET, "/api/effort/stats", None).await;
    assert_eq!(s["tracked"], 0);
    assert!(s["avg"].is_null());
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen"}))).await;
    let id = h["id"].as_i64().unwrap();
    let today = crate::habits::today();
    for (back, e) in [(0, 2), (1, 4), (2, 4)] {
        let d = crate::habits::fmt(today - chrono::Duration::days(back));
        call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"date": d, "done": true, "effort": e}))).await;
    }
    // Ohne Anstrengung zählt nicht mit.
    let d = crate::habits::fmt(today - chrono::Duration::days(3));
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"date": d, "done": true}))).await;
    let (st, s) = call(&app, Method::GET, "/api/effort/stats", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(s["tracked"], 3);
    assert!((s["avg"].as_f64().unwrap() - 10.0 / 3.0).abs() < 1e-9);
    assert_eq!(s["distribution"], json!([0, 1, 0, 2, 0]));
    assert_eq!(s["habits"][0]["n"], 3);
    assert_eq!(s["habits"][0]["series"].as_array().unwrap().len(), 12);
    assert!(s["habits"][0]["trend"].is_null(), "zu wenig Daten im Vergleichszeitraum");
}

fn back(n: i64) -> String {
    crate::habits::fmt(crate::habits::today() - chrono::Duration::days(n))
}

#[tokio::test]
async fn motivation_fields_reward_claim_and_validation() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Schreiben"}))).await;
    let id = h["id"].as_i64().unwrap();
    let (st, m) = call(&app, Method::GET, &format!("/api/habits/{id}/motivation"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m["why"], "");
    assert_eq!(m["reward_after"], 30);
    let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{id}/motivation"), Some(json!({"reward_after": 0}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, m) = call(&app, Method::PUT, &format!("/api/habits/{id}/motivation"), Some(json!({"why": "Klar im Kopf", "identity": "Ich bin jemand, der schreibt", "reward": "Neues Buch", "reward_after": 2}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m["reward"], "Neues Buch");
    // Noch nichts erreicht.
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/reward/claim"), None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    for d in [0, 1] {
        call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"date": back(d), "done": true}))).await;
    }
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert_eq!(hints["rewards"][0]["reward"], "Neues Buch");
    let (_, ov) = call(&app, Method::GET, "/api/motivation", None).await;
    assert_eq!(ov["habits"][0]["total"], 2);
    assert_eq!(ov["habits"][0]["identity"], "Ich bin jemand, der schreibt");
    assert_eq!(ov["habits"][0]["reward_due"], true);
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/reward/claim"), None).await;
    assert_eq!(st, StatusCode::OK);
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert!(hints["rewards"].as_array().unwrap().is_empty());
    let (st, _) = call(&app, Method::POST, &format!("/api/habits/{id}/reward/claim"), None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "nicht doppelt abholbar");
    let (st, _) = call(&app, Method::GET, "/api/habits/99999/motivation", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn never_miss_twice_hint() {
    let app = app().await;
    let (_, a) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen"}))).await;
    let (_, b) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Laufen"}))).await;
    let (a, b) = (a["id"].as_i64().unwrap(), b["id"].as_i64().unwrap());
    call(&app, Method::PUT, &format!("/api/habits/{a}/motivation"), Some(json!({"why": "Ruhe am Abend"}))).await;
    // Lesen: vorgestern erledigt, gestern ausgelassen. Laufen: gestern erledigt.
    call(&app, Method::PUT, &format!("/api/habits/{a}/check"), Some(json!({"date": back(2), "done": true}))).await;
    call(&app, Method::PUT, &format!("/api/habits/{b}/check"), Some(json!({"date": back(1), "done": true}))).await;
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    let missed = hints["missed"].as_array().unwrap();
    assert_eq!(missed.len(), 1);
    assert_eq!(missed[0]["title"], "Lesen");
    assert_eq!(missed[0]["why"], "Ruhe am Abend");
    // Heute erledigt: der Hinweis verschwindet.
    call(&app, Method::PUT, &format!("/api/habits/{a}/check"), Some(json!({"done": true}))).await;
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert!(hints["missed"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn notes_set_mood_and_are_private_to_delete() {
    let app = app().await;
    let (st, _) = call(&app, Method::POST, "/api/motivation/notes", Some(json!({"text": "  "}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/motivation/notes", Some(json!({"text": "x", "mood": 9}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, n) = call(&app, Method::POST, "/api/motivation/notes", Some(json!({"text": "Heute war schwer, aber ich war da.", "mood": 2}))).await;
    assert_eq!(st, StatusCode::OK);
    let (_, ov) = call(&app, Method::GET, "/api/motivation", None).await;
    assert_eq!(ov["notes"][0]["mood"], 2);
    assert_eq!(ov["moods"][0]["mood"], 2, "Stimmung des Tages gesetzt");
    let id = n["id"].as_i64().unwrap();
    let (st, _) = call(&app, Method::DELETE, &format!("/api/motivation/notes/{id}"), None).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = call(&app, Method::DELETE, &format!("/api/motivation/notes/{id}"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn raise_suggestion_when_effort_stays_low() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Seiten", "kind": "count", "target": 5, "unit": "Seiten"}))).await;
    let id = h["id"].as_i64().unwrap();
    for d in 0..5 {
        call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"date": back(d), "done": true, "value": 5, "effort": 1}))).await;
    }
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert!(hints["raise"].as_array().unwrap().is_empty(), "zu wenige Bewertungen");
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"date": back(5), "done": true, "value": 5, "effort": 2}))).await;
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert_eq!(hints["raise"][0]["to"], 6.0);
    let (st, r) = call(&app, Method::POST, &format!("/api/habits/{id}/raise"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(r["value"], 6.0);
    let (_, list) = call(&app, Method::GET, "/api/habits", None).await;
    assert_eq!(list[0]["target"], 6.0);
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert!(hints["raise"].as_array().unwrap().is_empty(), "nach dem Anheben erst mal Ruhe");
}

#[tokio::test]
async fn anniversary_card_with_first_note() {
    let app = app().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Meditieren"}))).await;
    let id = h["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"date": back(100), "done": true, "note": "Erster Versuch"}))).await;
    let (_, hints) = call(&app, Method::GET, "/api/motivation/hints", None).await;
    assert_eq!(hints["anniversaries"][0]["days"], 100);
    assert_eq!(hints["anniversaries"][0]["note"], "Erster Versuch");
    let (_, hints) = call(&app, Method::GET, &format!("/api/motivation/hints?date={}", back(1)), None).await;
    assert!(hints["anniversaries"].as_array().unwrap().is_empty(), "99 Tage sind kein Jahrestag");
}

#[tokio::test]
async fn own_quotes_and_proud_items() {
    let app = app().await;
    let (st, _) = call(&app, Method::POST, "/api/motivation/items", Some(json!({"kind": "wut", "text": "x"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = call(&app, Method::POST, "/api/motivation/items", Some(json!({"kind": "quote", "text": "  "}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, q) = call(&app, Method::POST, "/api/motivation/items", Some(json!({"kind": "quote", "text": "Einfach anfangen.", "source": "Ich"}))).await;
    assert_eq!(st, StatusCode::OK);
    call(&app, Method::POST, "/api/motivation/items", Some(json!({"kind": "proud", "text": "30 Tage Laufen am Stück"}))).await;
    let (_, ov) = call(&app, Method::GET, "/api/motivation", None).await;
    let items = ov["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["kind"], "proud", "neueste zuerst");
    assert_eq!(items[1]["source"], "Ich");
    let id = q["id"].as_i64().unwrap();
    assert_eq!(call(&app, Method::DELETE, &format!("/api/motivation/items/{id}"), None).await.0, StatusCode::OK);
    assert_eq!(call(&app, Method::DELETE, &format!("/api/motivation/items/{id}"), None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn quiet_hours_and_snooze() {
    let app = app().await;
    let d = crate::habits::today();
    assert!(crate::push::is_quiet(Some("22:00"), Some("07:00"), None, d, 23 * 60));
    assert!(crate::push::is_quiet(Some("22:00"), Some("07:00"), None, d, 6 * 60));
    assert!(!crate::push::is_quiet(Some("22:00"), Some("07:00"), None, d, 12 * 60));
    assert!(crate::push::is_quiet(None, None, Some(&crate::habits::fmt(d)), d, 12 * 60));

    let (st, q) = call(&app, Method::PUT, "/api/notify/quiet", Some(json!({"quiet_from": "22:00", "quiet_to": "07:00", "snooze_today": true}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(q["quiet_from"], "22:00");
    assert_eq!(q["active_now"], true);
    let (st, q2) = call(&app, Method::GET, "/api/notify/quiet", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(q2["quiet_to"], "07:00");
}

#[tokio::test]
async fn today_bundle_bulk_correlations_and_backup() {
    let app = app().await;
    let (_, h1) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Sport", "color": "red"}))).await;
    let (_, h2) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Lesen", "color": "blue"}))).await;
    let (id1, id2) = (h1["id"].as_i64().unwrap(), h2["id"].as_i64().unwrap());

    let (st, bundle) = call(&app, Method::GET, "/api/today/bundle", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bundle["today"]["items"].as_array().unwrap().len(), 2);

    let (st, bulk) = call(&app, Method::POST, "/api/habits/bulk", Some(json!({"ids": [id1, id2], "action": "archive"}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bulk["updated"], 2);

    let (st, corr) = call(&app, Method::GET, "/api/habits/correlations", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(corr["pairs"].is_array());

    let res = app.clone().oneshot(Request::builder().uri("/api/backup").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(body.starts_with(b"SQLite format 3\0"));
}

#[tokio::test]
async fn interval_end_date_and_steps() {
    let app = app().await;
    let d0 = crate::habits::today();
    let d_yesterday = crate::habits::fmt(d0 - chrono::Duration::days(1));
    let d_today = crate::habits::fmt(d0);
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({
        "title": "Pflanzen",
        "freq": "interval",
        "interval_days": 2,
        "steps": ["Wohnzimmer", "Balkon"]
    }))).await;
    let id = h["id"].as_i64().unwrap();
    assert_eq!(h["interval_days"], 2);
    assert_eq!(h["steps"].as_array().unwrap().len(), 2);

    let (_, view) = call(&app, Method::GET, &format!("/api/today?date={d_today}"), None).await;
    assert_eq!(view["items"].as_array().unwrap().len(), 1);
    let (_, view2) = call(&app, Method::GET, &format!("/api/today?date={}", crate::habits::fmt(d0 + chrono::Duration::days(1))), None).await;
    assert_eq!(view2["items"].as_array().unwrap().len(), 0);

    let (st, checked) = call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({
        "date": d_today,
        "done": false,
        "steps_done": [true, false]
    }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(checked["items"][0]["steps_done"], json!([true, false]));

    call(&app, Method::PUT, &format!("/api/habits/{id}"), Some(json!({
        "title": "Pflanzen",
        "freq": "daily",
        "end_date": d_yesterday
    }))).await;
    let (_, ended) = call(&app, Method::GET, &format!("/api/today?date={d_today}"), None).await;
    assert_eq!(ended["items"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn timezone_and_stats_bundle() {
    let app = app().await;
    let (st, tz) = call(&app, Method::PUT, "/api/me/timezone", Some(json!({"timezone": "Europe/Berlin", "offset_min": 60}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tz["timezone"], "Europe/Berlin");
    assert_eq!(tz["tz_offset_min"], 60);

    let (_, me) = call(&app, Method::GET, "/api/me", None).await;
    assert_eq!(me["timezone"], "Europe/Berlin");
    assert_eq!(me["is_admin"], true);

    let (st, sb) = call(&app, Method::GET, "/api/stats/bundle?year=2025", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(sb["stats"]["year"] == 2025);
    assert!(sb["widget"].is_object());
}

fn imp(habits: Value) -> Value {
    json!({ "format": "habits", "habits": habits })
}

#[tokio::test]
async fn import_preview_counts_without_writing() {
    let app = app().await;
    let data = imp(json!([{ "title": "Lesen", "checks": [{"day": "2025-03-01"}, {"day": "2025-03-02", "note": "a"}] }]));
    let mut dry = data.clone();
    dry["dry_run"] = json!(true);
    let (st, p) = call(&app, Method::POST, "/api/import", Some(dry.clone())).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!((p["created"].as_i64(), p["new_checks"].as_i64()), (Some(1), Some(2)));
    let (_, list) = call(&app, Method::GET, "/api/habits", None).await;
    assert_eq!(list.as_array().map(|a| a.len()), Some(0), "die Vorschau legt nichts an");
    call(&app, Method::POST, "/api/import", Some(data)).await;
    // Zweiter Lauf: ein Eintrag gleich, einer geändert, einer neu.
    let again = json!({ "format": "habits", "dry_run": true, "habits": [{ "title": "lesen", "checks": [{"day": "2025-03-01"}, {"day": "2025-03-02", "note": "b"}, {"day": "2025-03-03"}] }] });
    let (_, p) = call(&app, Method::POST, "/api/import", Some(again)).await;
    assert_eq!((p["matched"].as_i64(), p["same"].as_i64(), p["changed"].as_i64(), p["new_checks"].as_i64()), (Some(1), Some(1), Some(1), Some(1)));
}

async fn habit_id(app: &Router, title: &str) -> i64 {
    let (_, list) = call(app, Method::GET, "/api/habits", None).await;
    list.as_array().unwrap().iter().find(|h| h["title"] == title).unwrap()["id"].as_i64().unwrap()
}

#[tokio::test]
async fn merge_combines_entries_and_removes_the_source() {
    let app = app().await;
    call(&app, Method::POST, "/api/import", Some(imp(json!([
        { "title": "Lesen", "checks": [{"day": "2025-03-01", "status": "skip"}, {"day": "2025-03-02"}] },
        { "title": "Lesen!", "checks": [{"day": "2025-03-01", "note": "ja"}, {"day": "2025-03-05"}] },
    ])))).await;
    let (a, b) = (habit_id(&app, "Lesen").await, habit_id(&app, "Lesen!").await);
    let (_, d) = call(&app, Method::GET, "/api/data/duplicates", None).await;
    assert_eq!(d["groups"].as_array().unwrap().len(), 1);
    let (st, _) = call(&app, Method::POST, "/api/data/merge", Some(json!({"from_id": a, "into_id": a}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, r) = call(&app, Method::POST, "/api/data/merge", Some(json!({"from_id": a, "into_id": b}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!((r["moved"].as_i64(), r["merged"].as_i64()), (Some(1), Some(1)));
    let (_, e) = call(&app, Method::GET, &format!("/api/data/entries?habit={b}"), None).await;
    assert_eq!(e["total"], 3);
    let first = e["items"].as_array().unwrap().iter().find(|i| i["day"] == "2025-03-01").unwrap();
    assert_eq!((first["status"].as_str(), first["note"].as_str()), (Some("done"), Some("ja")), "der bessere Status gewinnt, Notizen bleiben");
    let (st, _) = call(&app, Method::GET, &format!("/api/habits/{a}"), None).await;
    assert_ne!(st, StatusCode::OK);
}

#[tokio::test]
async fn bulk_entries_filter_shift_and_delete() {
    let app = app().await;
    call(&app, Method::POST, "/api/import", Some(imp(json!([{ "title": "Lesen", "checks": [{"day": "2025-03-01"}, {"day": "2025-03-02", "note": "x"}, {"day": "2025-03-03"}] }])))).await;
    let id = habit_id(&app, "Lesen").await;
    let (_, e) = call(&app, Method::GET, "/api/data/entries?note=1", None).await;
    assert_eq!(e["total"], 1);
    let (_, e) = call(&app, Method::GET, "/api/data/entries?from=2025-03-02&q=lesen", None).await;
    assert_eq!(e["total"], 2);
    let items = json!([{"habit_id": id, "day": "2025-03-02"}, {"habit_id": id, "day": "2025-03-03"}]);
    let (st, r) = call(&app, Method::POST, "/api/data/entries/bulk", Some(json!({"items": items, "action": "shift", "days": 1}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(r["changed"], 2);
    let (_, e) = call(&app, Method::GET, "/api/data/entries", None).await;
    let days: Vec<&str> = e["items"].as_array().unwrap().iter().map(|i| i["day"].as_str().unwrap()).collect();
    assert_eq!(days, vec!["2025-03-04", "2025-03-03", "2025-03-01"]);
    let (_, r) = call(&app, Method::POST, "/api/data/entries/bulk", Some(json!({"items": [{"habit_id": id, "day": "2025-03-04"}], "action": "delete"}))).await;
    assert_eq!(r["changed"], 1);
    let (st, _) = call(&app, Method::POST, "/api/data/entries/bulk", Some(json!({"items": [], "action": "delete"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn cleanup_lists_candidates_and_only_touches_listed_ids() {
    let (app, db) = app_with_db().await;
    call(&app, Method::POST, "/api/categories", Some(json!({"name": "Leer", "color": "blue"}))).await;
    call(&app, Method::POST, "/api/import", Some(imp(json!([{ "title": "Alt", "archived": true, "checks": [{"day": "2020-01-01"}] }, { "title": "Neu", "checks": [{"day": "2025-01-01"}] }])))).await;
    let (alt, neu) = (habit_id(&app, "Alt").await, habit_id(&app, "Neu").await);
    let (_, c) = call(&app, Method::GET, "/api/data/cleanup", None).await;
    assert_eq!(c["idle_archived"].as_array().unwrap().len(), 1);
    assert_eq!(c["empty_categories"].as_array().unwrap().len(), 1);
    // Ein aktives Habit lässt sich so nicht löschen, auch wenn die ID mitgeschickt wird.
    let (_, r) = call(&app, Method::POST, "/api/data/cleanup", Some(json!({"kind": "idle_archived", "ids": [alt, neu]}))).await;
    assert_eq!(r["affected"], 1);
    assert!(habit_id(&app, "Neu").await == neu);
    let (st, _) = call(&app, Method::POST, "/api/data/cleanup", Some(json!({"kind": "alles"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits").fetch_one(&db).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn data_endpoints_never_touch_other_users_data() {
    let (app, db) = app_with_db().await;
    // Das Konto des Testers entsteht beim ersten Aufruf.
    call(&app, Method::GET, "/api/today", None).await;
    sqlx::query("INSERT INTO users (id, username) VALUES (99, 'mallory')").execute(&db).await.unwrap();
    sqlx::query("INSERT INTO habits (id, user_id, uid, title, start_date) VALUES (900, 99, 'u900', 'Fremd', '2025-01-01'), (901, 99, 'u901', 'Fremd', '2025-01-01')").execute(&db).await.unwrap();
    sqlx::query("INSERT INTO checks (habit_id, day) VALUES (900, '2025-01-02')").execute(&db).await.unwrap();
    call(&app, Method::POST, "/api/import", Some(imp(json!([{ "title": "Meins", "checks": [{"day": "2025-03-01"}] }])))).await;
    let mine = habit_id(&app, "Meins").await;
    for (from, into) in [(900, mine), (mine, 900), (900, 901)] {
        let (st, _) = call(&app, Method::POST, "/api/data/merge", Some(json!({"from_id": from, "into_id": into}))).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "Zusammenführen mit {from} und {into}");
    }
    let (_, r) = call(&app, Method::POST, "/api/data/entries/bulk", Some(json!({"items": [{"habit_id": 900, "day": "2025-01-02"}], "action": "delete"}))).await;
    assert_eq!(r["changed"], 0);
    let (_, e) = call(&app, Method::GET, "/api/data/entries?habit=900", None).await;
    assert_eq!(e["total"], 0);
    let (_, r) = call(&app, Method::POST, "/api/data/cleanup", Some(json!({"kind": "never_used", "ids": [900, 901]}))).await;
    assert_eq!(r["affected"], 0);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE user_id = 99").fetch_one(&db).await.unwrap();
    let c: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = 900").fetch_one(&db).await.unwrap();
    assert_eq!((n, c), (2, 1));
    for uri in ["/api/habits/900", "/api/habits/900/stats", "/api/habits/900/group"] {
        let (st, _) = call(&app, Method::GET, uri, None).await;
        assert!(st == StatusCode::NOT_FOUND || st == StatusCode::FORBIDDEN || st == StatusCode::METHOD_NOT_ALLOWED, "{uri}: {st}");
    }
}

#[tokio::test]
async fn overview_and_status_report_without_secrets() {
    let app = app().await;
    call(&app, Method::POST, "/api/import", Some(imp(json!([{ "title": "Lesen", "checks": [{"day": "2025-03-01", "note": "x"}] }])))).await;
    let (_, o) = call(&app, Method::GET, "/api/data/overview", None).await;
    assert_eq!((o["habits"].as_i64(), o["checks"].as_i64(), o["notes"].as_i64()), (Some(1), Some(1), Some(1)));
    assert!(o["db_bytes"].as_i64().unwrap() > 0, "lokaler Modus ist Admin");
    assert!(o["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("Sicherung")));
    call(&app, Method::GET, "/api/export", None).await;
    let (_, o) = call(&app, Method::GET, "/api/data/overview", None).await;
    assert_eq!(o["last_export"], "heute");
    let (st, s) = call(&app, Method::GET, "/api/data/status", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(s["radicale"]["errors"].as_array().unwrap().is_empty());
}
