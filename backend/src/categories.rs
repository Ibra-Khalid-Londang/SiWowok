use axum::{
    extract::{Path, State},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    models::Category,
    AppState,
};

/// GET /api/categories
pub async fn list_categories(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Value>> {
    let categories = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE user_id = ? AND deleted_at IS NULL ORDER BY kind ASC, name ASC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    Ok(Json(json!({
        "ok": true,
        "categories": categories,
    })))
}

#[derive(Debug, Deserialize)]
pub struct CreateCategoryPayload {
    pub name: String,
    pub kind: String, // EXPENSE / INCOME
    pub icon: Option<String>,
    pub color: Option<String>,
}

/// POST /api/categories
pub async fn create_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateCategoryPayload>,
) -> AppResult<Json<Value>> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Nama kategori tidak boleh kosong".into()));
    }

    let kind = payload.kind.trim().to_uppercase();
    if kind != "EXPENSE" && kind != "INCOME" {
        return Err(AppError::BadRequest(
            "Jenis kategori harus EXPENSE atau INCOME".into(),
        ));
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let icon = payload.icon.unwrap_or_else(|| "tag".to_string());
    let color = payload.color.unwrap_or_else(|| "#6366f1".to_string());

    sqlx::query(
        "INSERT INTO categories (id, user_id, name, kind, icon, color, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&auth.user_id)
    .bind(name)
    .bind(&kind)
    .bind(&icon)
    .bind(&color)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await?;

    let category = sqlx::query_as::<_, Category>("SELECT * FROM categories WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.db)
        .await?;

    Ok(Json(json!({
        "ok": true,
        "category": category,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateCategoryPayload {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
}

/// PATCH /api/categories/:id
pub async fn update_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(cat_id): Path<String>,
    Json(payload): Json<UpdateCategoryPayload>,
) -> AppResult<Json<Value>> {
    let existing = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(&cat_id)
    .bind(&auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Kategori tidak ditemukan".into()))?;

    let name = payload
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.name);
    let kind = if let Some(k) = payload.kind {
        let up = k.trim().to_uppercase();
        if up != "EXPENSE" && up != "INCOME" {
            return Err(AppError::BadRequest(
                "Jenis kategori harus EXPENSE atau INCOME".into(),
            ));
        }
        up
    } else {
        existing.kind
    };
    let icon = payload.icon.unwrap_or(existing.icon);
    let color = payload.color.unwrap_or(existing.color);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE categories SET name = ?, kind = ?, icon = ?, color = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&name)
    .bind(&kind)
    .bind(&icon)
    .bind(&color)
    .bind(&now)
    .bind(&cat_id)
    .bind(&auth.user_id)
    .execute(&state.db)
    .await?;

    let updated = sqlx::query_as::<_, Category>("SELECT * FROM categories WHERE id = ?")
        .bind(&cat_id)
        .fetch_one(&state.db)
        .await?;

    Ok(Json(json!({
        "ok": true,
        "category": updated,
    })))
}

/// DELETE /api/categories/:id
pub async fn delete_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(cat_id): Path<String>,
) -> AppResult<Json<Value>> {
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE categories SET deleted_at = ?, updated_at = ?
         WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(&now)
    .bind(&now)
    .bind(&cat_id)
    .bind(&auth.user_id)
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Kategori tidak ditemukan".into()));
    }

    Ok(Json(json!({
        "ok": true,
        "deleted_id": cat_id,
    })))
}
