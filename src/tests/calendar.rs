use super::*;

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
