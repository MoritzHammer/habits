use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use crate::{build_app, config::{AuthMode, Config}, open_db, state::AppState};

async fn demo_app(max: i64) -> Router {
    let dir = std::env::temp_dir().join(format!("habits-test-{}", ulid::Ulid::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = open_db(&dir).await.unwrap();
    let mut cfg = Config::test();
    cfg.auth_mode = AuthMode::Demo;
    cfg.demo_max_users = max;
    build_app(AppState::new(db, cfg))
}

/// Antwort mit Status, Set-Cookie (nur "name=wert") und Inhalt.
async fn send(app: &Router, method: Method, uri: &str, cookie: Option<&str>) -> (StatusCode, Option<String>, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let res = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status();
    let set = res.headers().get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).map(|v| v.split(';').next().unwrap().to_string());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, set, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn every_visitor_gets_their_own_seeded_account() {
    let app = demo_app(10).await;
    let (st, a, me_a) = send(&app, Method::GET, "/api/me", None).await;
    assert_eq!(st, StatusCode::OK);
    let a = a.expect("Cookie gesetzt");
    assert_eq!(me_a["demo"], true);
    assert_eq!(me_a["is_admin"], false);
    let (_, none, me_again) = send(&app, Method::GET, "/api/me", Some(&a)).await;
    assert!(none.is_none(), "kein zweites Cookie");
    assert_eq!(me_again["username"], me_a["username"]);
    let (_, b, me_b) = send(&app, Method::GET, "/api/me", None).await;
    assert!(b.is_some());
    assert_ne!(me_b["username"], me_a["username"]);
    let (_, _, habits) = send(&app, Method::GET, "/api/habits", Some(&a)).await;
    assert_eq!(habits.as_array().unwrap().len(), 6);
    // Die Beispieldaten reichen 120 Tage zurück, am Jahresanfang also ins Vorjahr.
    let year = chrono::Datelike::year(&crate::habits::today());
    let mut days = 0;
    for y in [year - 1, year] {
        let (_, _, stats) = send(&app, Method::GET, &format!("/api/stats?year={y}"), Some(&a)).await;
        days += stats["days"].as_object().unwrap().len();
    }
    assert!(days > 50, "{days}");
}

#[tokio::test]
async fn outward_facing_endpoints_are_blocked() {
    let app = demo_app(10).await;
    let (_, c, _) = send(&app, Method::GET, "/api/me", None).await;
    let c = c.unwrap();
    for (m, uri) in [
        (Method::GET, "/api/library"), (Method::POST, "/api/calendar-subs"), (Method::GET, "/api/calendar-subs/discover"),
        (Method::PUT, "/api/ntfy"), (Method::POST, "/api/push/subscribe"), (Method::POST, "/api/tokens"), (Method::GET, "/api/backup"),
        (Method::POST, "/api/import"), (Method::DELETE, "/api/account"), (Method::PUT, "/api/settings"), (Method::POST, "/api/settings/caldav-test"),
        (Method::PUT, "/api/public-settings"), (Method::PUT, "/api/habits/1/public"), (Method::POST, "/api/habits/1/share"), (Method::POST, "/api/share/join"),
    ] {
        let (st, _, _) = send(&app, m.clone(), uri, Some(&c)).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{m} {uri}");
    }
    let (st, _, _) = send(&app, Method::GET, "/api/settings", Some(&c)).await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn limit_and_reset() {
    let app = demo_app(2).await;
    let (_, a, _) = send(&app, Method::GET, "/api/me", None).await;
    let a = a.unwrap();
    let (st, _, _) = send(&app, Method::GET, "/api/me", None).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, _) = send(&app, Method::GET, "/api/me", None).await;
    assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
    // Neu starten gibt einen Platz frei, bekannte Besucher bleiben bedient.
    let (st, _, _) = send(&app, Method::POST, "/api/demo/reset", Some(&a)).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, c, _) = send(&app, Method::GET, "/api/me", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(c.is_some());
}
