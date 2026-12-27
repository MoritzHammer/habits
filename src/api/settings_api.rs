use axum::{
    extract::{Query, State},
    Extension, Json,
};
use chrono::Datelike;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    caldav::{self, ReminderHabit},
    error::{AppError, AppResult},
    habits::{self, Filter, Habit}, achievements, effort, mood,
    state::AppState,
    widget,
};


// ------------------------------------------------------------ Statistik und Widgets

#[derive(Deserialize)]
pub(super) struct StatsQuery {
    year: Option<i32>,
    habit: Option<i64>,
    category: Option<i64>,
    goal: Option<i64>,
}

pub(super) async fn stats(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<StatsQuery>) -> AppResult<Json<habits::Stats>> {
    let f = Filter { habit: q.habit, category: q.category, goal: q.goal };
    Ok(Json(habits::stats(&s.db, u.id, q.year, &f).await?))
}

pub(crate) async fn invalidate_stats(s: &AppState, user_id: i64) {
    s.stats_cache.write().await.retain(|k, _| k.0 != user_id);
}

pub(super) async fn stats_bundle(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<StatsQuery>) -> AppResult<Json<Value>> {
    let now_year = habits::today().year();
    let year = q.year.unwrap_or(now_year).clamp(2000, now_year + 1);
    let f = Filter { habit: q.habit, category: q.category, goal: q.goal };
    let filter_key = format!("{:?}:{:?}:{:?}", q.habit, q.category, q.goal);
    let cache_key = (u.id, year, filter_key);
    let cached_stats = if year < now_year {
        s.stats_cache.read().await.get(&cache_key).cloned()
    } else {
        None
    };
    let name = u.display_name.clone().unwrap_or_else(|| u.username.clone());
    let (st_val, widget, cats, goals, habits_list, ach, mood, effort, corr) = tokio::join!(
        async {
            if let Some(v) = cached_stats {
                return Ok::<Value, AppError>(v);
            }
            let st = habits::stats(&s.db, u.id, Some(year), &f).await?;
            let v = serde_json::to_value(&st).map_err(|e| AppError::Internal(e.into()))?;
            if year < now_year {
                s.stats_cache.write().await.insert(cache_key, v.clone());
            }
            Ok(v)
        },
        habits::widget_data(&s.db, u.id, name),
        sqlx::query_as::<_, habits::Category>("SELECT id, name, color, sort FROM categories WHERE user_id = ? ORDER BY sort, id").bind(u.id).fetch_all(&s.db),
        habits::goals(&s.db, u.id),
        habits::list_habits(&s.db, u.id, true),
        achievements::list(State(s.clone()), Extension(u.clone())),
        mood::stats(State(s.clone()), Extension(u.clone()), Query(mood::StatsQuery::default())),
        effort::stats(State(s.clone()), Extension(u.clone()), Query(effort::StatsQuery::default())),
        mood::correlations(State(s.clone()), Extension(u.clone())),
    );
    Ok(Json(json!({
        "stats": st_val?,
        "widget": widget?,
        "categories": cats?,
        "goals": goals?,
        "habits": habits_list?,
        "achievements": ach.ok().map(|j| j.0),
        "mood": mood.ok().map(|j| j.0),
        "effort": effort.ok().map(|j| j.0),
        "correlations": corr.ok().map(|j| j.0),
    })))
}

pub(super) async fn widget_data(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<habits::WidgetData>> {
    let name = u.display_name.clone().unwrap_or_else(|| u.username.clone());
    Ok(Json(habits::widget_data(&s.db, u.id, name).await?))
}

// ------------------------------------------------------------ Einstellungen und Radicale

#[derive(sqlx::FromRow)]
pub(super) struct UserRow {
    caldav_url: Option<String>,
    caldav_user: Option<String>,
    caldav_password: Option<String>,
    widget_key: Option<String>,
    default_reminder_time: Option<String>,
    default_reminder_lead: i64,
    caldav_mode: String,
    caldav_color: String,
}

pub(super) async fn user_row(s: &AppState, id: i64) -> AppResult<UserRow> {
    Ok(sqlx::query_as("SELECT caldav_url, caldav_user, caldav_password, widget_key, default_reminder_time, default_reminder_lead, caldav_mode, caldav_color FROM users WHERE id = ?").bind(id).fetch_one(&s.db).await?)
}

pub(crate) async fn target_for(s: &AppState, u: &CurrentUser) -> AppResult<Option<caldav::Target>> {
    let r = user_row(s, u.id).await?;
    let pass = r.caldav_password.as_deref().map(crate::secrets::open_lossy);
    Ok(caldav::resolve_target(&s.config, &u.username, r.caldav_url.as_deref(), r.caldav_user.as_deref(), pass.as_deref()))
}

pub(super) async fn get_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let r = user_row(&s, u.id).await?;
    let target = target_for(&s, &u).await?;
    Ok(Json(json!({
        "caldav_url": r.caldav_url.unwrap_or_default(),
        "caldav_user": r.caldav_user.unwrap_or_default(),
        "has_password": r.caldav_password.is_some_and(|p| !p.is_empty()),
        "caldav_configured": target.is_some(),
        "caldav_default_url": s.config.caldav_url,
        "widget_key": r.widget_key,
        "default_reminder_time": r.default_reminder_time,
        "default_reminder_lead": r.default_reminder_lead,
        "caldav_mode": r.caldav_mode,
        "caldav_color": r.caldav_color,
    })))
}

#[derive(Deserialize)]
pub(super) struct SettingsInput {
    caldav_url: String,
    caldav_user: String,
    /// `None` keeps the stored password, an empty string removes it.
    password: Option<String>,
    /// Prefilled reminder time for new habits.
    #[serde(default)]
    default_reminder_time: Option<String>,
    #[serde(default)]
    default_reminder_lead: i64,
    /// "event" (Termine) oder "todo" (Erinnerungen). Fehlt das Feld, bleibt es unverändert.
    #[serde(default)]
    caldav_mode: Option<String>,
    #[serde(default)]
    caldav_color: Option<String>,
}

pub(super) fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

pub(super) async fn put_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<SettingsInput>) -> AppResult<Json<Value>> {
    let url = i.caldav_url.trim();
    if !url.is_empty() {
        let parsed = url::Url::parse(url).map_err(|_| AppError::BadRequest("Die Kalender-URL ist ungültig.".into()))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(AppError::BadRequest("Die Kalender-URL muss mit http oder https beginnen.".into()));
        }
    }
    let dtime = i.default_reminder_time.as_deref().map(str::trim).filter(|t| !t.is_empty());
    if dtime.is_some_and(|t| !habits::valid_time(t)) {
        return Err(AppError::BadRequest("Standardzeit im Format HH:MM erwartet.".into()));
    }
    if !(0..=180).contains(&i.default_reminder_lead) {
        return Err(AppError::BadRequest("Die Vorlaufzeit liegt zwischen 0 und 180 Minuten.".into()));
    }
    if let Some(m) = i.caldav_mode.as_deref() {
        if m != "event" && m != "todo" {
            return Err(AppError::BadRequest("Darstellung: event oder todo erwartet.".into()));
        }
        sqlx::query("UPDATE users SET caldav_mode = ? WHERE id = ?").bind(m).bind(u.id).execute(&s.db).await?;
    }
    if let Some(c) = i.caldav_color.as_deref() {
        if !valid_color(c) {
            return Err(AppError::BadRequest("Farbe als #RRGGBB erwartet.".into()));
        }
        sqlx::query("UPDATE users SET caldav_color = ? WHERE id = ?").bind(c).bind(u.id).execute(&s.db).await?;
    }
    sqlx::query("UPDATE users SET default_reminder_time = ?, default_reminder_lead = ? WHERE id = ?")
        .bind(dtime)
        .bind(i.default_reminder_lead)
        .bind(u.id)
        .execute(&s.db)
        .await?;
    sqlx::query("UPDATE users SET caldav_url = ?, caldav_user = ? WHERE id = ?")
        .bind(url)
        .bind(i.caldav_user.trim())
        .bind(u.id)
        .execute(&s.db)
        .await?;
    if let Some(p) = &i.password {
        sqlx::query("UPDATE users SET caldav_password = ? WHERE id = ?").bind(crate::secrets::seal(p)?).bind(u.id).execute(&s.db).await?;
    }
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    spawn_sync(&s, &u, ids);
    get_settings(State(s), Extension(u)).await
}

pub(super) async fn caldav_test(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let Some(t) = target_for(&s, &u).await? else {
        return Err(AppError::BadRequest("Noch kein Kalender eingetragen.".into()));
    };
    caldav::test_connection(&s, &t).await.map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    Ok(Json(json!({ "ok": true })))
}

/// Shows what arrives in Radicale and says per habit why a reminder is missing.
pub(super) async fn caldav_diagnose(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let Some(t) = target_for(&s, &u).await? else {
        return Err(AppError::BadRequest("Noch kein Kalender eingetragen.".into()));
    };
    let mode: String = sqlx::query_scalar("SELECT caldav_mode FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    let todo = mode == "todo";
    let diag = caldav::diagnose(&s, &t).await;
    let today = habits::today();
    let wanted = caldav::wanted_map(&s.db, u.id, today).await?;
    let view = habits::today_view(&s.db, u.id, today).await?;
    let mut rows = Vec::new();
    for h in habits::list_habits(&s.db, u.id, false).await? {
        let (state, text) = if h.reminder_time.is_none() {
            ("skip", "Keine Erinnerungszeit eingetragen.".to_string())
        } else if h.remind_via == "app" {
            ("skip", "Zustellweg ist „App“ (Push und ntfy), nicht Radicale.".to_string())
        } else if h.sync_status == "error" {
            ("error", format!("Fehler beim Schreiben: {}", h.sync_error.clone().unwrap_or_default()))
        } else if !todo {
            ("warn", "Darstellung steht auf „Termine“: in Apple Erinnerungen erscheint nichts, nur im Kalender.".to_string())
        } else if wanted.get(&h.id).is_some_and(|d| d.contains(&today)) {
            match caldav::get_text(&s, &t, &caldav::day_url(&t, &h.uid, today)).await {
                Ok(Some(_)) => ("ok", "Aufgabe für heute liegt in Radicale.".to_string()),
                Ok(None) => ("warn", "Aufgabe für heute fehlt in Radicale. „Erinnerungen neu schreiben“ hilft, sonst die Sammlung prüfen.".to_string()),
                Err(e) => ("error", format!("Radicale nicht lesbar: {e:#}")),
            }
        } else {
            match view.items.iter().find(|i| i.habit.id == h.id) {
                None => ("ok", "Heute nicht fällig (Rhythmus, Tagestyp oder Wochentag der Erinnerung). Die Aufgabe kommt am nächsten fälligen Tag.".to_string()),
                Some(i) if i.paused => ("ok", "Pausiert, es wird keine Aufgabe geschrieben.".to_string()),
                Some(i) if !i.open => ("ok", "Heute schon erledigt, die Aufgabe ist weg.".to_string()),
                Some(_) => ("ok", "Für heute nicht vorgesehen (Wochentage der Erinnerung).".to_string()),
            }
        };
        rows.push(json!({ "id": h.id, "title": h.title, "state": state, "text": text }));
    }
    Ok(Json(json!({ "mode": mode, "collection": diag, "habits": rows })))
}

#[derive(Deserialize)]
pub(super) struct CollectionInput {
    /// "event" oder "todo": bestimmt Name der Adresse und Art der Sammlung.
    mode: String,
    color: String,
}

/// Legt eine eigene Sammlung "Habits" neben der bisherigen an, stellt die Verbindung darauf um,
/// räumt die alten Einträge ab und schreibt alle Erinnerungen neu.
pub(super) async fn caldav_collection(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<CollectionInput>) -> AppResult<Json<Value>> {
    if i.mode != "event" && i.mode != "todo" {
        return Err(AppError::BadRequest("Darstellung: event oder todo erwartet.".into()));
    }
    if !valid_color(&i.color) {
        return Err(AppError::BadRequest("Farbe als #RRGGBB erwartet.".into()));
    }
    let Some(old) = target_for(&s, &u).await? else {
        return Err(AppError::BadRequest("Erst die Adresse eines vorhandenen Kalenders eintragen, die neue Sammlung entsteht daneben.".into()));
    };
    let todo = i.mode == "todo";
    let slug = if todo { "habits-erinnerungen" } else { "habits-termine" };
    let url = caldav::create_collection(&s, &old, slug, "Habits", &i.color, todo).await.map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    // Alte Einträge in der bisherigen Sammlung entfernen, bevor wir umziehen.
    if old.url != url {
        let uids: Vec<(String,)> = sqlx::query_as("SELECT uid FROM habits WHERE user_id = ? AND reminder_time IS NOT NULL").bind(u.id).fetch_all(&s.db).await?;
        for (uid,) in uids {
            let gone = ReminderHabit { uid, title: String::new(), reminder_time: None, reminder_days: 127, extra_times: vec![], lead_minutes: 0, archived: true, icon: String::new(), todo: false, wanted: vec![] };
            let _ = caldav::sync_habit(&s, &old, &gone, habits::today()).await;
        }
    }
    sqlx::query("UPDATE users SET caldav_url = ?, caldav_mode = ?, caldav_color = ? WHERE id = ?").bind(&url).bind(&i.mode).bind(&i.color).bind(u.id).execute(&s.db).await?;
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    sync_habits(&s, &u, &ids).await;
    get_settings(State(s), Extension(u)).await
}

pub(super) async fn rotate_widget_key(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let key = widget::new_key()?;
    sqlx::query("UPDATE users SET widget_key = ? WHERE id = ?").bind(&key).bind(u.id).execute(&s.db).await?;
    Ok(Json(json!({ "widget_key": key })))
}

/// Writes all reminders again, waits for the result and reports the per-habit status.
pub(super) async fn sync_all(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<Habit>>> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    sync_habits(&s, &u, &ids).await;
    Ok(Json(habits::list_habits(&s.db, u.id, true).await?))
}

pub(crate) fn spawn_sync(s: &AppState, u: &CurrentUser, ids: Vec<i64>) {
    let (s, u) = (s.clone(), u.clone());
    tokio::spawn(async move { sync_habits(&s, &u, &ids).await });
}

pub(super) async fn sync_habits(s: &AppState, u: &CurrentUser, ids: &[i64]) {
    let target = match target_for(s, u).await {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("Kalender-Einstellungen nicht lesbar: {e}");
            return;
        }
    };
    let todo = sqlx::query_scalar::<_, String>("SELECT caldav_mode FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await.map(|m| m == "todo").unwrap_or(false);
    let wanted = if todo { caldav::wanted_map(&s.db, u.id, habits::today()).await.unwrap_or_default() } else { Default::default() };
    for id in ids {
        let Ok(h) = habits::get_habit(&s.db, u.id, *id).await else { continue };
        let (status, error) = match (&target, h.reminder_time.is_some() || h.archived) {
            (_, false) if h.sync_status == "off" => ("off", None),
            (None, false) => ("off", None),
            (None, true) => ("nocal", None),
            (Some(t), _) => {
                let rh = caldav::reminder_for(&h, todo, wanted.get(&h.id).cloned().unwrap_or_default());
                match caldav::sync_habit(s, t, &rh, habits::today()).await {
                    Ok(()) if rh.reminder_time.is_none() => ("off", None),
                    Ok(()) => ("ok", None),
                    Err(e) => ("error", Some(format!("{e:#}"))),
                }
            }
        };
        if let Err(e) = sqlx::query("UPDATE habits SET sync_status = ?, sync_error = ? WHERE id = ?").bind(status).bind(error).bind(id).execute(&s.db).await {
            tracing::warn!("Sync-Status nicht gespeichert: {e}");
        }
    }
}

