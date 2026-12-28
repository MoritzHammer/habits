use crate::{backfill, datacare};
use axum::{
    extract::{Query, State},
    middleware,
    routing::{delete, get, post, put},
    Extension, Json, Router,
};
use chrono::Datelike;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{require_user, CurrentUser},
    error::{AppError, AppResult},
    habits::{self},
    account, achievements, calsub, crew, proof, daytypes, effort, goals, healthsync, hooks, library, mood, motivation, ntfy, onboarding, pauses, portability, public, push, review, routine, sharing,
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
        .route("/api/habits/{id}/proof", put(proof::upload).layer(axum::extract::DefaultBodyLimit::max(proof::MAX_BYTES + 1024)))
        .route("/api/habits/{id}/proof-mode", put(proof::put_mode))
        .route("/api/proofs/settings", get(proof::settings))
        .route("/api/proofs/{id}/image", get(proof::image))
        .route("/api/proofs/{id}/flag", put(proof::flag))
        .route("/api/crews", get(crew::list).post(crew::create))
        .route("/api/crews/join", post(crew::join))
        .route("/api/crews/{id}", put(crew::update).delete(crew::leave))
        .route("/api/crews/{id}/feed", get(crew::feed))
        .route("/api/crews/{id}/ranking", get(crew::ranking))
        .route("/api/crews/{id}/paid/{month}", put(crew::mark_paid))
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
        .route("/api/settings/caldav-diagnose", get(caldav_diagnose))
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
    if cfg.auth_mode == crate::config::AuthMode::Demo {
        return false;
    }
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
            crate::config::AuthMode::Demo => "demo",
        },
        "is_admin": is_admin(&s.config, &u),
        "timezone": tz,
        "tz_offset_min": tz_off,
        "today": habits::fmt(now),
        "weekday": now.weekday().num_days_from_monday(),
        "demo": s.config.auth_mode == crate::config::AuthMode::Demo,
        "demo_home_url": s.config.demo_home_url,
        "demo_ttl_hours": s.config.demo_ttl_hours,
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

mod habits_api;
mod settings_api;
mod taxonomy;
pub(crate) use habits_api::*;
pub(crate) use settings_api::*;
use taxonomy::*;
