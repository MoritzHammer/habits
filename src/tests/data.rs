use super::*;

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
