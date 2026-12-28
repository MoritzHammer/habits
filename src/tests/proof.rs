use super::*;

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];

async fn upload(app: &Router, id: i64, date: Option<&str>, body: &[u8]) -> (StatusCode, Value) {
    let uri = match date {
        Some(d) => format!("/api/habits/{id}/proof?date={d}"),
        None => format!("/api/habits/{id}/proof"),
    };
    let req = Request::builder().method(Method::PUT).uri(uri).body(Body::from(body.to_vec())).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn proof_habit_needs_a_photo_to_be_done() {
    let (app, db) = app_with_db().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym", "color": "red"}))).await;
    let id = h["id"].as_i64().unwrap();
    // Ohne Modus kein Foto nötig, mit Modus nicht ohne Foto.
    let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{id}/proof-mode"), Some(json!({"mode": "photo"}))).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, e) = call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": true}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{e}");
    let (_, t) = call(&app, Method::POST, "/api/check-all", Some(json!({}))).await;
    assert_eq!(t["summary"]["open"], 1, "Alles erledigt überspringt Beweis-Habits");
    // KI ohne Schlüssel geht nicht.
    let (st, _) = call(&app, Method::PUT, &format!("/api/habits/{id}/proof-mode"), Some(json!({"mode": "photo_ai"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Kein Bild, zu alt, dann gültig.
    assert_eq!(upload(&app, id, None, b"hallo welt, kein bild").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(upload(&app, id, Some(&day(-5)), JPEG).await.0, StatusCode::BAD_REQUEST);
    let (st, t) = upload(&app, id, None, JPEG).await;
    assert_eq!(st, StatusCode::OK, "{t}");
    assert_eq!(t["items"][0]["done"], true);
    let pid = t["items"][0]["proof_id"].as_i64().unwrap();
    // Zurücknehmen löscht das Foto.
    call(&app, Method::PUT, &format!("/api/habits/{id}/check"), Some(json!({"done": false}))).await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM proofs WHERE id = ?").bind(pid).fetch_one(&db).await.unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn photos_are_visible_to_crew_only_and_expire() {
    let (app, db) = app_with_db().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym"}))).await;
    let id = h["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/proof-mode"), Some(json!({"mode": "photo"}))).await;
    let (_, t) = upload(&app, id, None, JPEG).await;
    let pid = t["items"][0]["proof_id"].as_i64().unwrap();
    let anna: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ('anna', 'Anna') RETURNING id").fetch_one(&db).await.unwrap();

    let (st, c) = call(&app, Method::POST, "/api/crews", Some(json!({"name": "Gym-Gang", "penalty": "Döner", "keep_days": 7}))).await;
    assert_eq!(st, StatusCode::CREATED, "{c}");
    let cid = c["id"].as_i64().unwrap();
    let (_, feed) = call(&app, Method::GET, &format!("/api/crews/{cid}/feed"), None).await;
    assert_eq!(feed[0]["habit"], "Gym");
    assert_eq!(feed[0]["has_image"], true);
    assert_eq!(call(&app, Method::GET, "/api/crews/999/feed", None).await.0, StatusCode::NOT_FOUND);
    assert!(crate::proof::can_view(&db, anna, 1).await.is_ok_and(|v| !v), "Anna ist noch nicht dabei");
    sqlx::query("INSERT INTO crew_members (crew_id, user_id) VALUES (?, ?)").bind(cid).bind(anna).execute(&db).await.unwrap();
    assert!(crate::proof::can_view(&db, anna, 1).await.unwrap());

    // Aufbewahrung: nach 8 Tagen bei 7 Tagen Frist ist das Bild weg, die Zeile bleibt.
    sqlx::query("UPDATE proofs SET created_at = datetime('now', '-8 days') WHERE id = ?").bind(pid).execute(&db).await.unwrap();
    assert_eq!(crate::proof::sweep(&db).await.unwrap(), 1);
    let (st, _) = call(&app, Method::GET, &format!("/api/proofs/{pid}/image"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (_, feed) = call(&app, Method::GET, &format!("/api/crews/{cid}/feed"), None).await;
    assert_eq!(feed[0]["has_image"], false);
}

#[tokio::test]
async fn month_ranking_uses_rates_and_names_the_loser() {
    let (app, db) = app_with_db().await;
    let (_, h) = call(&app, Method::POST, "/api/habits", Some(json!({"title": "Gym"}))).await;
    let id = h["id"].as_i64().unwrap();
    call(&app, Method::PUT, &format!("/api/habits/{id}/proof-mode"), Some(json!({"mode": "photo"}))).await;
    let (_, c) = call(&app, Method::POST, "/api/crews", Some(json!({"name": "Crew", "penalty": "Döner"}))).await;
    let cid = c["id"].as_i64().unwrap();
    let anna: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ('anna', 'Anna') RETURNING id").fetch_one(&db).await.unwrap();
    sqlx::query("INSERT INTO crew_members (crew_id, user_id) VALUES (?, ?)").bind(cid).bind(anna).execute(&db).await.unwrap();
    let ah: i64 = sqlx::query_scalar("INSERT INTO habits (user_id, uid, title, start_date) VALUES (?, 'ua', 'Laufen', ?) RETURNING id").bind(anna).bind(day(-3)).fetch_one(&db).await.unwrap();
    sqlx::query("INSERT INTO habit_proof (habit_id, mode) VALUES (?, 'photo')").bind(ah).execute(&db).await.unwrap();
    // Anna hat alle drei vergangenen Tage und heute geschafft, ich nur gestern: ich verliere.
    for off in [-3, -2, -1, 0] {
        sqlx::query("INSERT INTO checks (habit_id, day) VALUES (?, ?)").bind(ah).bind(day(off)).execute(&db).await.unwrap();
    }
    sqlx::query("UPDATE habits SET start_date = ? WHERE id = ?").bind(day(-3)).bind(id).execute(&db).await.unwrap();
    sqlx::query("INSERT INTO checks (habit_id, day) VALUES (?, ?)").bind(id).bind(day(-1)).execute(&db).await.unwrap();
    let month = crate::habits::month_bounds(crate::habits::today()).0.format("%Y-%m").to_string();
    let (st, r) = call(&app, Method::GET, &format!("/api/crews/{cid}/ranking?month={month}"), None).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    // Bei Monatsanfang liegen die Tage ggf. im Vormonat: nur prüfen, wenn alle im Monat liegen.
    if day(-3).starts_with(&month) {
        assert_eq!(r["scores"][0]["username"], "anna");
        assert_eq!(r["losers"], json!(["tester"]));
        assert_eq!(r["penalty"], "Döner");
    }
    assert_eq!(call(&app, Method::GET, "/api/crews/1/ranking?month=2999-01", None).await.0, StatusCode::BAD_REQUEST);
    // Nur der Gründer hakt Strafen ab.
    let (st, _) = call(&app, Method::PUT, &format!("/api/crews/{cid}/paid/{month}"), Some(json!({"username": "tester", "paid": true}))).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}

#[test]
fn losers_and_verdicts() {
    let s = |n: &str, r: f64, d: f64| (n.to_string(), r, d);
    assert!(crate::crew::pick_losers(&[s("a", 1.0, 4.0)]).is_empty());
    assert!(crate::crew::pick_losers(&[s("a", 0.5, 4.0), s("b", 0.5, 2.0)]).is_empty(), "alle gleich");
    assert_eq!(crate::crew::pick_losers(&[s("a", 0.9, 9.0), s("b", 0.4, 4.0), s("c", 0.4, 2.0)]), vec!["c"]);
    assert_eq!(crate::proof::parse_verdict("Hier: {\"verdict\":\"doubtful\",\"note\":\"dunkel\"}"), Some(("doubtful", "dunkel".to_string())));
    assert!(crate::proof::parse_verdict("{\"verdict\":\"super\"}").is_none());
    assert_eq!(crate::proof::sniff(b"GIF89a....."), None);
}
