use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, COLORS},
    state::AppState,
};


// ------------------------------------------------------------ Kategorien und Ziele

#[derive(Deserialize)]
pub(super) struct NameInput {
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
pub(super) fn clean_measure(i: &NameInput) -> AppResult<(String, Option<f64>, Option<f64>, Option<String>)> {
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

pub(super) fn red() -> String {
    "red".into()
}

pub(super) fn clean_name(v: &Option<String>) -> AppResult<String> {
    let v = v.as_deref().unwrap_or("").trim().to_string();
    if v.is_empty() || v.chars().count() > 60 {
        return Err(AppError::BadRequest("Der Name braucht 1 bis 60 Zeichen.".into()));
    }
    Ok(v)
}

pub(super) fn clean_color(c: &str) -> AppResult<()> {
    COLORS.contains(&c).then_some(()).ok_or_else(|| AppError::BadRequest("Unbekannte Farbe.".into()))
}

pub(super) async fn list_categories(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<habits::Category>>> {
    Ok(Json(sqlx::query_as("SELECT id, name, color, sort FROM categories WHERE user_id = ? ORDER BY sort, id").bind(u.id).fetch_all(&s.db).await?))
}

pub(super) async fn create_category(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<NameInput>) -> AppResult<(StatusCode, Json<habits::Category>)> {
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

pub(super) async fn update_category(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<NameInput>) -> AppResult<Json<habits::Category>> {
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

pub(super) async fn delete_category(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM categories WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn list_goals(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<habits::GoalOut>>> {
    Ok(Json(habits::goals(&s.db, u.id).await?))
}

pub(super) fn clean_target(i: &NameInput) -> AppResult<Option<String>> {
    match i.target_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => Ok(Some(habits::fmt(habits::parse_day(d)?))),
        None => Ok(None),
    }
}

pub(super) async fn create_goal(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<NameInput>) -> AppResult<(StatusCode, Json<Value>)> {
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

pub(super) async fn update_goal(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<NameInput>) -> AppResult<StatusCode> {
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

pub(super) async fn delete_goal(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM goals WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

