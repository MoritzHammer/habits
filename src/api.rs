use crate::{backfill, datacare};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    middleware,
    routing::{delete, get, post, put},
    Extension, Json, Router,
};
use chrono::Datelike;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{require_user, CurrentUser},
    caldav::{self, ReminderHabit},
    error::{AppError, AppResult},
    habits::{self, Filter, Habit, HabitInput, COLORS},
    account, achievements, calsub, daytypes, effort, goals, healthsync, hooks, library, mood, motivation, ntfy, onboarding, pauses, portability, public, push, review, routine, sharing,
    state::AppState,
    widget,
};

pub fn router(state: AppState) -> Router<AppState> {
    let private = Router::new()
        .route("/api/me", get(me))
        .route("/api/me/onboarding", put(onboarding::put_onboarding))
        .route("/api/me/timezone", put(put_timezone))
        .route("/api/today", get(today))
        .route("/api/today/bundle", get(today_bundle))
        .route("/api/check-all", post(check_all))
        .route("/api/habits", get(list_habits).post(create_habit))
        .route("/api/habits/order", put(order_habits))
        .route("/api/habits/bulk", post(bulk_habits))
        .route("/api/habits/correlations", get(mood::correlations))
        .route("/api/habits/{id}", put(update_habit).delete(delete_habit))
        .route("/api/habits/{id}/check", put(check_habit))
        .route("/api/habits/{id}/backfills", get(backfill::list).post(backfill::create))
        .route("/api/backfills/{id}", delete(backfill::delete))
        .route("/api/categories", get(list_categories).post(create_category))
        .route("/api/categories/{id}", put(update_category).delete(delete_category))
        .route("/api/goals", get(list_goals).post(create_goal))
        .route("/api/goals/{id}", put(update_goal).delete(delete_goal))
        .route("/api/goals/{id}/values", post(goals::add_value))
        .route("/api/goals/{id}/values/{day}", delete(goals::delete_value))
        .route("/api/period-goals", get(goals::list_period).post(goals::create_period))
        .route("/api/period-goals/{id}", delete(goals::delete_period))
        .route("/api/stats", get(stats))
        .route("/api/stats/bundle", get(stats_bundle))
        .route("/api/routine", get(routine::get).put(routine::put))
        .route("/api/library", get(library::get).put(library::put).delete(library::delete))
        .route("/api/library/sync", post(library::sync))
        .route("/api/library/habit", axum::routing::put(library::put_habit))
        .route("/api/day-types", get(daytypes::list).post(daytypes::create))
        .route("/api/day-types/{id}", axum::routing::put(daytypes::update).delete(daytypes::remove))
        .route("/api/day-types/order", axum::routing::put(daytypes::put_order))
        .route("/api/day-types/holiday", axum::routing::put(daytypes::put_holiday))
        .route("/api/day-types/calendar", get(daytypes::calendar))
        .route("/api/day-overrides/{day}", axum::routing::put(daytypes::put_override).delete(daytypes::delete_override))
        .route("/api/calendar-subs", get(calsub::list).post(calsub::add))
        .route("/api/calendar-subs/{id}", axum::routing::delete(calsub::remove))
        .route("/api/calendar-subs/sync", post(calsub::sync))
        .route("/api/calendar-subs/{id}/mode", axum::routing::put(calsub::put_mode))
        .route("/api/calendar-subs/words", axum::routing::put(calsub::put_words))
        .route("/api/calendar-subs/discover", get(calsub::discover))
        .route("/api/pauses", get(pauses::list).post(pauses::create))
        .route("/api/pauses/{id}", axum::routing::delete(pauses::delete))
        .route("/api/workout-maps", get(healthsync::list_maps).put(healthsync::put_map))
        .route("/api/workout-maps/{id}", axum::routing::delete(healthsync::delete_map))
        .route("/api/tokens", get(hooks::list).post(hooks::create))
        .route("/api/tokens/{id}", axum::routing::delete(hooks::delete))
        .route("/api/mood", put(mood::put))
        .route("/api/mood/stats", get(mood::stats))
        .route("/api/effort/stats", get(effort::stats))
        .route("/api/motivation", get(motivation::overview))
        .route("/api/motivation/hints", get(motivation::hints))
        .route("/api/motivation/notes", post(motivation::add_note))
        .route("/api/motivation/items", post(motivation::add_item))
        .route("/api/motivation/items/{id}", delete(motivation::delete_item))
        .route("/api/motivation/notes/{id}", delete(motivation::delete_note))
        .route("/api/habits/{id}/motivation", get(motivation::get_habit).put(motivation::put_habit))
        .route("/api/habits/{id}/reward/claim", post(motivation::claim))
        .route("/api/habits/{id}/raise", post(motivation::apply_raise))
        .route("/api/habits/{id}/raise/dismiss", post(motivation::dismiss_raise))
        .route("/api/achievements", get(achievements::list))
        .route("/api/achievements/seen", post(achievements::seen))
        .route("/api/review", get(review::review))
        .route("/api/ntfy", get(ntfy::get).put(ntfy::put))
        .route("/api/ntfy/test", post(ntfy::test))
        .route("/api/push/key", get(push::key))
        .route("/api/push/subscribe", post(push::subscribe))
        .route("/api/push/unsubscribe", post(push::unsubscribe))
        .route("/api/push/test", post(push::test))
        .route("/api/notify/quiet", get(push::get_quiet).put(push::put_quiet))
        .route("/api/habits/{id}/share", post(sharing::share).delete(sharing::leave))
        .route("/api/habits/{id}/members", get(sharing::members))
        .route("/api/habits/{id}/members/{username}", delete(sharing::remove_member))
        .route("/api/habits/{id}/manage", get(sharing::manage))
        .route("/api/habits/{id}/share/rotate", post(sharing::rotate_code))
        .route("/api/habits/{id}/cheer", post(sharing::cheer))
        .route("/api/habits/{id}/group", get(sharing::group))
        .route("/api/cheers", get(sharing::cheers))
        .route("/api/cheers/seen", post(sharing::cheers_seen))
        .route("/api/share/join", post(sharing::join))
        .route("/api/habits/{id}/public", get(public::get_habit_public).put(public::set_habit_public))
        .route("/api/templates/{uid}", get(public::template).post(public::adopt))
        .route("/api/public-settings", get(public::get_settings).put(public::put_settings))
        .route("/api/calendar", get(portability::calendar))
        .route("/api/account", delete(account::delete))
        .route("/api/export", get(portability::export))
        .route("/api/data/overview", get(datacare::overview))
        .route("/api/data/status", get(datacare::status))
        .route("/api/data/duplicates", get(datacare::duplicates))
        .route("/api/data/merge", post(datacare::merge))
        .route("/api/data/cleanup", get(datacare::cleanup_list).post(datacare::cleanup_run))
        .route("/api/data/entries", get(datacare::entries))
        .route("/api/data/entries/bulk", post(datacare::entries_bulk))
        .route("/api/backup", get(portability::backup))
        .route("/api/import", post(portability::import).layer(axum::extract::DefaultBodyLimit::max(5 * 1024 * 1024)))
        .route("/api/widget-data", get(widget_data))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/settings/caldav-test", post(caldav_test))
        .route("/api/settings/caldav-collection", post(caldav_collection))
        .route("/api/settings/widget-key", post(rotate_widget_key))
        .route("/api/sync", post(sync_all))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_user))
        .route_layer(middleware::from_fn_with_state(state, csrf_guard));
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") })) }))
        .route("/api/widget", get(widget::widget_json))
        .route("/api/ntfy/done/{token}", post(ntfy::done))
        .route("/api/public/u/{username}", get(public::profile))
        .route("/u/{username}", get(public::page))
        .route("/api/public/users", get(public::users))
        .route("/", get(public::home))
        .route("/start", get(public::start))
        .route("/app", get(public::app_entry))
        .route("/api/hook", get(hooks::hook_list).post(hooks::hook_check))
        .route("/api/hook/all", post(hooks::hook_all))
        .route("/api/hook/import", post(healthsync::import))
        .route("/widget/{*rest}", get(widget::widget_route))
        .merge(private)
}

/// Authority (Host und Port ohne Standardport) einer Origin, kleingeschrieben.
fn origin_authority(origin: &str) -> Option<String> {
    let u = url::Url::parse(origin).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    Some(match u.port() {
        Some(p) => format!("{host}:{p}"),
        None => host,
    })
}

/// Host-Header ohne Standardport für das Schema, kleingeschrieben.
fn normalize_host(host: &str, scheme: &str) -> String {
    let h = host.trim().to_ascii_lowercase();
    let default = if scheme == "https" { ":443" } else { ":80" };
    h.strip_suffix(default).map(str::to_string).unwrap_or(h)
}

/// Schutz vor Cross-Site-Anfragen: schreibende Methoden werden abgelehnt, wenn der Browser
/// `Sec-Fetch-Site: cross-site` meldet oder die Origin nicht zum Host passt. Ohne beide Header
/// (curl, Skripte) bleibt die Anfrage erlaubt.
async fn csrf_guard(State(state): State<AppState>, req: axum::extract::Request, next: middleware::Next) -> Result<axum::response::Response, AppError> {
    use axum::http::Method;
    if !matches!(*req.method(), Method::POST | Method::PUT | Method::DELETE | Method::PATCH) {
        return Ok(next.run(req).await);
    }
    let deny = || AppError::Forbidden("Anfrage von einer fremden Seite abgelehnt.".into());
    let h = req.headers();
    if h.get("sec-fetch-site").and_then(|v| v.to_str().ok()).is_some_and(|v| v.trim().eq_ignore_ascii_case("cross-site")) {
        return Err(deny());
    }
    if let Some(origin) = h.get("origin") {
        let origin = origin.to_str().map_err(|_| deny())?.trim();
        let trusted_peer = crate::ratelimit::peer_ip(req.extensions()).is_some_and(|ip| crate::ratelimit::is_trusted(&state.config.trusted_proxies, ip));
        let forwarded = trusted_peer.then(|| h.get("x-forwarded-host").and_then(|v| v.to_str().ok())).flatten().and_then(|v| v.split(',').next());
        let host = forwarded.or_else(|| h.get("host").and_then(|v| v.to_str().ok()));
        let scheme = url::Url::parse(origin).map(|u| u.scheme().to_string()).unwrap_or_default();
        let ok = match (origin_authority(origin), host) {
            (Some(o), Some(host)) => o == normalize_host(host, &scheme),
            _ => false,
        };
        if !ok {
            return Err(deny());
        }
    }
    Ok(next.run(req).await)
}

#[derive(Deserialize)]
struct DateQuery {
    date: Option<String>,
}

pub fn is_admin(cfg: &crate::config::Config, u: &CurrentUser) -> bool {
    cfg.auth_mode == crate::config::AuthMode::None
        || (!cfg.admin_users.is_empty() && cfg.admin_users.iter().any(|a| a == &u.username))
        || (cfg.admin_users.is_empty() && u.id == 1)
}

#[derive(Deserialize)]
struct TimezoneInput {
    timezone: Option<String>,
    offset_min: i32,
}

async fn put_timezone(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<TimezoneInput>) -> AppResult<Json<Value>> {
    let tz = i.timezone.map(|v| v.trim().chars().take(64).collect::<String>()).filter(|v| !v.is_empty());
    let off = i.offset_min.clamp(-14 * 60, 14 * 60);
    sqlx::query("UPDATE users SET timezone = ?, tz_offset_min = ? WHERE id = ?").bind(&tz).bind(off).bind(u.id).execute(&s.db).await?;
    Ok(Json(json!({ "timezone": tz, "tz_offset_min": off })))
}

async fn me(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> Json<Value> {
    let (tz, tz_off): (Option<String>, Option<i32>) = sqlx::query_as("SELECT timezone, tz_offset_min FROM users WHERE id = ?")
        .bind(u.id)
        .fetch_one(&s.db)
        .await
        .unwrap_or((None, None));
    let now = habits::today_for(tz_off);
    let mut out = json!({
        "username": u.username,
        "display_name": u.display_name.clone().unwrap_or_else(|| u.username.clone()),
        "logout_url": s.config.logout_url,
        "auth_mode": match s.config.auth_mode {
            crate::config::AuthMode::Authelia => "authelia",
            crate::config::AuthMode::None => "none",
        },
        "is_admin": is_admin(&s.config, &u),
        "timezone": tz,
        "tz_offset_min": tz_off,
        "today": habits::fmt(now),
        "weekday": now.weekday().num_days_from_monday(),
    });
    if let (Some(o), Value::Object(extra)) = (out.as_object_mut(), onboarding::json_for(&onboarding::progress(&s.db, u.id).await)) {
        o.extend(extra);
    }
    Json(out)
}

async fn today(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<DateQuery>) -> AppResult<Json<habits::Today>> {
    let date = habits::checked_day(q.date.as_deref())?;
    Ok(Json(habits::today_view(&s.db, u.id, date).await?))
}

async fn today_bundle(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<DateQuery>) -> AppResult<Json<Value>> {
    let date = habits::checked_day(q.date.as_deref())?;
    let is_today = date == habits::today();
    let cats_fut = sqlx::query_as::<_, habits::Category>("SELECT id, name, color, sort FROM categories WHERE user_id = ? ORDER BY sort, id")
        .bind(u.id)
        .fetch_all(&s.db);
    let (view, cats) = tokio::try_join!(
        habits::today_view(&s.db, u.id, date),
        async { cats_fut.await.map_err(AppError::from) }
    )?;
    if !is_today {
        return Ok(Json(json!({
            "today": view,
            "categories": cats,
            "review": Value::Null,
            "periods": [],
            "goals": [],
            "mood": Value::Null,
            "hints": Value::Null,
        })));
    }
    let (rev, periods, goals, mood, hints) = tokio::join!(
        review::review(State(s.clone()), Extension(u.clone()), Query(review::ReviewQuery::default())),
        goals::period_progress(&s, u.id, date),
        habits::goals(&s.db, u.id),
        mood::stats(State(s.clone()), Extension(u.clone()), Query(mood::StatsQuery::default())),
        motivation::hints(State(s.clone()), Extension(u.clone()), Query(motivation::HintsQuery { date: Some(habits::fmt(date)) })),
    );
    Ok(Json(json!({
        "today": view,
        "categories": cats,
        "review": rev.ok().map(|j| j.0),
        "periods": periods.unwrap_or_default(),
        "goals": goals.unwrap_or_default(),
        "mood": mood.ok().map(|j| j.0),
        "hints": hints.ok().map(|j| j.0),
    })))
}

// ------------------------------------------------------------ Habits

async fn list_habits(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<Habit>>> {
    Ok(Json(habits::list_habits(&s.db, u.id, true).await?))
}

async fn create_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(mut input): Json<HabitInput>) -> AppResult<(StatusCode, Json<Habit>)> {
    input.validate()?;
    habits::check_refs(&s.db, u.id, input.category_id, input.goal_id).await?;
    habits::check_chain(&s.db, u.id, None, input.after_id).await?;
    let id = habits::insert_habit(&s.db, u.id, &input, &habits::fmt(habits::today())).await?;
    spawn_sync(&s, &u, vec![id]);
    Ok((StatusCode::CREATED, Json(habits::get_habit(&s.db, u.id, id).await?)))
}

async fn update_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(mut input): Json<HabitInput>) -> AppResult<Json<Habit>> {
    habits::get_habit(&s.db, u.id, id).await?;
    input.validate()?;
    habits::check_refs(&s.db, u.id, input.category_id, input.goal_id).await?;
    habits::check_chain(&s.db, u.id, Some(id), input.after_id).await?;
    let steps_json = serde_json::to_string(&input.steps).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "UPDATE habits SET title = ?, icon = ?, color = ?, category_id = ?, goal_id = ?, freq = ?, per_week = ?,
            weekdays = ?, reminder_time = ?, reminder_days = ?, archived = ?, kind = ?, target = ?, unit = ?, reminder_extra = ?, reminder_lead = ?, after_id = ?, nudge = ?, mode = ?, minimal = ?, minimal_target = ?, priority = ?, interval_days = ?, end_date = ?, steps = ?, sync_status = 'pending', sync_error = NULL
         WHERE id = ? AND user_id = ?",
    )
    .bind(&input.title)
    .bind(&input.icon)
    .bind(&input.color)
    .bind(input.category_id)
    .bind(input.goal_id)
    .bind(&input.freq)
    .bind(input.per_week)
    .bind(input.weekdays)
    .bind(&input.reminder_time)
    .bind(input.reminder_days)
    .bind(input.archived)
    .bind(&input.kind)
    .bind(input.target)
    .bind(&input.unit)
    .bind(&input.reminder_extra)
    .bind(input.reminder_lead)
    .bind(input.after_id)
    .bind(input.nudge)
    .bind(&input.mode)
    .bind(&input.minimal)
    .bind(input.minimal_target)
    .bind(&input.priority)
    .bind(input.interval_days)
    .bind(&input.end_date)
    .bind(&steps_json)
    .bind(id)
    .bind(u.id)
    .execute(&s.db)
    .await?;
    habits::save_windows(&s.db, u.id, id, &input.windows).await?;
    spawn_sync(&s, &u, vec![id]);
    Ok(Json(habits::get_habit(&s.db, u.id, id).await?))
}

/// Entfernt das Kalenderereignis eines gelöschten Habits im Hintergrund.
pub(crate) fn remove_calendar_event(s: &AppState, u: &CurrentUser, uid: String, title: String) {
    let reminder = ReminderHabit { uid, title, reminder_time: None, reminder_days: 127, extra_times: vec![], lead_minutes: 0, archived: true, icon: String::new(), todo: false };
    let (state, user) = (s.clone(), u.clone());
    tokio::spawn(async move {
        if let Ok(Some(t)) = target_for(&state, &user).await {
            if let Err(e) = caldav::sync_habit(&state, &t, &reminder, habits::today()).await {
                tracing::warn!("Kalenderereignis konnte nicht gelöscht werden: {e:#}");
            }
        }
    });
}

async fn delete_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    sqlx::query("DELETE FROM habits WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    remove_calendar_event(&s, &u, h.uid, h.title);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Order {
    ids: Vec<i64>,
}

async fn order_habits(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(o): Json<Order>) -> AppResult<StatusCode> {
    let mut tx = s.db.begin().await?;
    for (i, id) in o.ids.iter().enumerate() {
        sqlx::query("UPDATE habits SET sort = ? WHERE id = ? AND user_id = ?").bind(i as i64 + 1).bind(id).bind(u.id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct BulkInput {
    ids: Vec<i64>,
    action: String,
    target_id: Option<i64>,
}

async fn bulk_habits(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<BulkInput>) -> AppResult<Json<Value>> {
    if b.ids.is_empty() || b.ids.len() > 200 {
        return Err(AppError::BadRequest("Bitte 1 bis 200 Habits auswählen.".into()));
    }
    match b.action.as_str() {
        "category" => habits::check_refs(&s.db, u.id, b.target_id, None).await?,
        "goal" => habits::check_refs(&s.db, u.id, None, b.target_id).await?,
        "archive" | "unarchive" => {}
        _ => return Err(AppError::BadRequest("Unbekannte Aktion.".into())),
    }
    let mut tx = s.db.begin().await?;
    let mut updated = 0u64;
    for id in &b.ids {
        let res = match b.action.as_str() {
            "archive" => sqlx::query("UPDATE habits SET archived = 1 WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&mut *tx).await?,
            "unarchive" => sqlx::query("UPDATE habits SET archived = 0 WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&mut *tx).await?,
            "category" => sqlx::query("UPDATE habits SET category_id = ? WHERE id = ? AND user_id = ?").bind(b.target_id).bind(id).bind(u.id).execute(&mut *tx).await?,
            "goal" => sqlx::query("UPDATE habits SET goal_id = ? WHERE id = ? AND user_id = ?").bind(b.target_id).bind(id).bind(u.id).execute(&mut *tx).await?,
            _ => unreachable!(),
        };
        updated += res.rows_affected();
    }
    tx.commit().await?;
    Ok(Json(json!({ "updated": updated })))
}

#[derive(Deserialize)]
struct CheckBody {
    date: Option<String>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    skip: bool,
    value: Option<f64>,
    note: Option<String>,
    #[serde(default)]
    minimal: bool,
    /// 1 bis 5, 0 löscht, fehlt: bleibt.
    effort: Option<i64>,
    steps_done: Option<Vec<bool>>,
}

async fn check_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(b): Json<CheckBody>) -> AppResult<Json<habits::Today>> {
    let date = habits::checked_day(b.date.as_deref())?;
    let habit = habits::get_habit(&s.db, u.id, id).await?;
    habits::apply_check(&s.db, &habit, date, habits::CheckChange { done: b.done, skip: b.skip, value: b.value, note: b.note, minimal: b.minimal, effort: b.effort, steps_done: b.steps_done }).await?;
    invalidate_stats(&s, u.id).await;
    Ok(Json(habits::today_view(&s.db, u.id, date).await?))
}

/// Marks everything that is still open on that day as done.
async fn check_all(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<DateQuery>) -> AppResult<Json<habits::Today>> {
    let date = habits::checked_day(b.date.as_deref())?;
    let view = habits::today_view(&s.db, u.id, date).await?;
    for item in view.items.iter().filter(|i| i.open) {
        habits::set_check(&s.db, &item.habit, date, true).await?;
    }
    invalidate_stats(&s, u.id).await;
    Ok(Json(habits::today_view(&s.db, u.id, date).await?))
}

// ------------------------------------------------------------ Kategorien und Ziele

#[derive(Deserialize)]
struct NameInput {
    name: Option<String>,
    title: Option<String>,
    #[serde(default = "red")]
    color: String,
    target_date: Option<String>,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    unit: String,
    start_value: Option<f64>,
    target_value: Option<f64>,
    start_date: Option<String>,
}

/// Prüft Einheit, Start- und Zielwert sowie Startdatum eines Ziels.
fn clean_measure(i: &NameInput) -> AppResult<(String, Option<f64>, Option<f64>, Option<String>)> {
    let unit = i.unit.trim().to_string();
    if unit.chars().count() > 20 {
        return Err(AppError::BadRequest("Die Einheit ist zu lang.".into()));
    }
    for v in [i.start_value, i.target_value].into_iter().flatten() {
        if !v.is_finite() || v.abs() > 1e9 {
            return Err(AppError::BadRequest("Ungültiger Wert.".into()));
        }
    }
    if i.start_value.is_some() != i.target_value.is_some() {
        return Err(AppError::BadRequest("Bitte Start- und Zielwert angeben.".into()));
    }
    let start = match i.start_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => Some(habits::fmt(habits::parse_day(d)?)),
        None => None,
    };
    Ok((unit, i.start_value, i.target_value, start))
}

fn red() -> String {
    "red".into()
}

fn clean_name(v: &Option<String>) -> AppResult<String> {
    let v = v.as_deref().unwrap_or("").trim().to_string();
    if v.is_empty() || v.chars().count() > 60 {
        return Err(AppError::BadRequest("Der Name braucht 1 bis 60 Zeichen.".into()));
    }
    Ok(v)
}

fn clean_color(c: &str) -> AppResult<()> {
    COLORS.contains(&c).then_some(()).ok_or_else(|| AppError::BadRequest("Unbekannte Farbe.".into()))
}

async fn list_categories(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<habits::Category>>> {
    Ok(Json(sqlx::query_as("SELECT id, name, color, sort FROM categories WHERE user_id = ? ORDER BY sort, id").bind(u.id).fetch_all(&s.db).await?))
}

async fn create_category(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<NameInput>) -> AppResult<(StatusCode, Json<habits::Category>)> {
    let name = clean_name(&i.name)?;
    clean_color(&i.color)?;
    let row = sqlx::query_as(
        "INSERT INTO categories (user_id, name, color, sort) VALUES (?, ?, ?, (SELECT COALESCE(MAX(sort), 0) + 1 FROM categories WHERE user_id = ?))
         RETURNING id, name, color, sort",
    )
    .bind(u.id)
    .bind(name)
    .bind(&i.color)
    .bind(u.id)
    .fetch_one(&s.db)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update_category(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<NameInput>) -> AppResult<Json<habits::Category>> {
    let name = clean_name(&i.name)?;
    clean_color(&i.color)?;
    let row = sqlx::query_as("UPDATE categories SET name = ?, color = ? WHERE id = ? AND user_id = ? RETURNING id, name, color, sort")
        .bind(name)
        .bind(&i.color)
        .bind(id)
        .bind(u.id)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Kategorie nicht gefunden.".into()))?;
    Ok(Json(row))
}

async fn delete_category(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM categories WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_goals(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<habits::GoalOut>>> {
    Ok(Json(habits::goals(&s.db, u.id).await?))
}

fn clean_target(i: &NameInput) -> AppResult<Option<String>> {
    match i.target_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => Ok(Some(habits::fmt(habits::parse_day(d)?))),
        None => Ok(None),
    }
}

async fn create_goal(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<NameInput>) -> AppResult<(StatusCode, Json<Value>)> {
    let title = clean_name(&i.title)?;
    clean_color(&i.color)?;
    let target = clean_target(&i)?;
    let (unit, sv, tv, sd) = clean_measure(&i)?;
    let sd = sd.or_else(|| tv.map(|_| habits::fmt(habits::today())));
    let id: i64 = sqlx::query_scalar("INSERT INTO goals (user_id, title, color, target_date, unit, start_value, target_value, start_date) VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(u.id)
        .bind(title)
        .bind(&i.color)
        .bind(target)
        .bind(unit)
        .bind(sv)
        .bind(tv)
        .bind(sd)
        .fetch_one(&s.db)
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

async fn update_goal(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<NameInput>) -> AppResult<StatusCode> {
    let title = clean_name(&i.title)?;
    clean_color(&i.color)?;
    let target = clean_target(&i)?;
    let (unit, sv, tv, sd) = clean_measure(&i)?;
    let sd = sd.or_else(|| tv.map(|_| habits::fmt(habits::today())));
    let r = sqlx::query("UPDATE goals SET title = ?, color = ?, target_date = ?, archived = ?, unit = ?, start_value = ?, target_value = ?, start_date = ? WHERE id = ? AND user_id = ?")
        .bind(title)
        .bind(&i.color)
        .bind(target)
        .bind(i.archived)
        .bind(unit)
        .bind(sv)
        .bind(tv)
        .bind(sd)
        .bind(id)
        .bind(u.id)
        .execute(&s.db)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Ziel nicht gefunden.".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_goal(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM goals WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------ Statistik und Widgets

#[derive(Deserialize)]
struct StatsQuery {
    year: Option<i32>,
    habit: Option<i64>,
    category: Option<i64>,
    goal: Option<i64>,
}

async fn stats(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<StatsQuery>) -> AppResult<Json<habits::Stats>> {
    let f = Filter { habit: q.habit, category: q.category, goal: q.goal };
    Ok(Json(habits::stats(&s.db, u.id, q.year, &f).await?))
}

pub(crate) async fn invalidate_stats(s: &AppState, user_id: i64) {
    s.stats_cache.write().await.retain(|k, _| k.0 != user_id);
}

async fn stats_bundle(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<StatsQuery>) -> AppResult<Json<Value>> {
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

async fn widget_data(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<habits::WidgetData>> {
    let name = u.display_name.clone().unwrap_or_else(|| u.username.clone());
    Ok(Json(habits::widget_data(&s.db, u.id, name).await?))
}

// ------------------------------------------------------------ Einstellungen und Radicale

#[derive(sqlx::FromRow)]
struct UserRow {
    caldav_url: Option<String>,
    caldav_user: Option<String>,
    caldav_password: Option<String>,
    widget_key: Option<String>,
    default_reminder_time: Option<String>,
    default_reminder_lead: i64,
    caldav_mode: String,
    caldav_color: String,
}

async fn user_row(s: &AppState, id: i64) -> AppResult<UserRow> {
    Ok(sqlx::query_as("SELECT caldav_url, caldav_user, caldav_password, widget_key, default_reminder_time, default_reminder_lead, caldav_mode, caldav_color FROM users WHERE id = ?").bind(id).fetch_one(&s.db).await?)
}

pub(crate) async fn target_for(s: &AppState, u: &CurrentUser) -> AppResult<Option<caldav::Target>> {
    let r = user_row(s, u.id).await?;
    let pass = r.caldav_password.as_deref().map(crate::secrets::open_lossy);
    Ok(caldav::resolve_target(&s.config, &u.username, r.caldav_url.as_deref(), r.caldav_user.as_deref(), pass.as_deref()))
}

async fn get_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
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
struct SettingsInput {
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

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

async fn put_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<SettingsInput>) -> AppResult<Json<Value>> {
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

async fn caldav_test(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let Some(t) = target_for(&s, &u).await? else {
        return Err(AppError::BadRequest("Noch kein Kalender eingetragen.".into()));
    };
    caldav::test_connection(&s, &t).await.map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct CollectionInput {
    /// "event" oder "todo": bestimmt Name der Adresse und Art der Sammlung.
    mode: String,
    color: String,
}

/// Legt eine eigene Sammlung "Habits" neben der bisherigen an, stellt die Verbindung darauf um,
/// räumt die alten Einträge ab und schreibt alle Erinnerungen neu.
async fn caldav_collection(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<CollectionInput>) -> AppResult<Json<Value>> {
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
            let gone = ReminderHabit { uid, title: String::new(), reminder_time: None, reminder_days: 127, extra_times: vec![], lead_minutes: 0, archived: true, icon: String::new(), todo: false };
            let _ = caldav::sync_habit(&s, &old, &gone, habits::today()).await;
        }
    }
    sqlx::query("UPDATE users SET caldav_url = ?, caldav_mode = ?, caldav_color = ? WHERE id = ?").bind(&url).bind(&i.mode).bind(&i.color).bind(u.id).execute(&s.db).await?;
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    sync_habits(&s, &u, &ids).await;
    get_settings(State(s), Extension(u)).await
}

async fn rotate_widget_key(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let key = widget::new_key()?;
    sqlx::query("UPDATE users SET widget_key = ? WHERE id = ?").bind(&key).bind(u.id).execute(&s.db).await?;
    Ok(Json(json!({ "widget_key": key })))
}

/// Writes all reminders again, waits for the result and reports the per-habit status.
async fn sync_all(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<Habit>>> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    sync_habits(&s, &u, &ids).await;
    Ok(Json(habits::list_habits(&s.db, u.id, true).await?))
}

pub(crate) fn spawn_sync(s: &AppState, u: &CurrentUser, ids: Vec<i64>) {
    let (s, u) = (s.clone(), u.clone());
    tokio::spawn(async move { sync_habits(&s, &u, &ids).await });
}

async fn sync_habits(s: &AppState, u: &CurrentUser, ids: &[i64]) {
    let target = match target_for(s, u).await {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("Kalender-Einstellungen nicht lesbar: {e}");
            return;
        }
    };
    let todo = sqlx::query_scalar::<_, String>("SELECT caldav_mode FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await.map(|m| m == "todo").unwrap_or(false);
    for id in ids {
        let Ok(h) = habits::get_habit(&s.db, u.id, *id).await else { continue };
        let (status, error) = match (&target, h.reminder_time.is_some() || h.archived) {
            (_, false) if h.sync_status == "off" => ("off", None),
            (None, false) => ("off", None),
            (None, true) => ("nocal", None),
            (Some(t), _) => {
                // Zeitfenster nur für bestimmte Tagestypen: die Erinnerung kommt nur an den passenden Wochentagen.
                let days = (h.reminder_days & 127) as u8 & !h.blocked_days;
                let rh = ReminderHabit {
                    uid: h.uid.clone(),
                    title: h.title.clone(),
                    reminder_time: if days == 0 { None } else { h.reminder_time.clone() },
                    reminder_days: days,
                    extra_times: h.reminder_extra.split(',').filter(|t| !t.is_empty()).map(String::from).collect(),
                    lead_minutes: h.reminder_lead,
                    archived: h.archived,
                    icon: h.icon.clone(),
                    todo,
                };
                match caldav::sync_habit(s, t, &rh, habits::today()).await {
                    Ok(()) if h.reminder_time.is_none() || h.archived => ("off", None),
                    Ok(()) => ("ok", None),
                    Err(e) => ("error", Some(format!("{e:#}"))),
                }
            }
        };
        let _ = sqlx::query("UPDATE habits SET sync_status = ?, sync_error = ? WHERE id = ?").bind(status).bind(error).bind(id).execute(&s.db).await;
    }
}
