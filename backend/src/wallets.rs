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
    models::Wallet,
    AppState,
};

/// GET /api/wallets
pub async fn list_wallets(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Value>> {
    let wallets = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE user_id = ? AND deleted_at IS NULL ORDER BY created_at ASC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let total_balance: i64 = wallets.iter().map(|w| w.balance).sum();

    Ok(Json(json!({
        "ok": true,
        "total_balance": total_balance,
        "wallets": wallets,
    })))
}

#[derive(Debug, Deserialize)]
pub struct CreateWalletPayload {
    pub id: Option<String>,
    pub name: String,
    pub wallet_type: Option<String>,
    pub initial_balance: Option<i64>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub set_as_default: Option<bool>,
}

/// POST /api/wallets
pub async fn create_wallet(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateWalletPayload>,
) -> AppResult<Json<Value>> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Nama dompet tidak boleh kosong".into()));
    }

    let wallet_id = payload
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let wallet_type = payload
        .wallet_type
        .unwrap_or_else(|| "CASH".to_string())
        .to_uppercase();
    let balance = payload.initial_balance.unwrap_or(0);
    let icon = payload.icon.unwrap_or_else(|| "wallet".to_string());
    let color = payload.color.unwrap_or_else(|| "#10b981".to_string());
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO wallets (id, user_id, name, wallet_type, balance, icon, color, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&wallet_id)
    .bind(&auth.user_id)
    .bind(name)
    .bind(&wallet_type)
    .bind(balance)
    .bind(&icon)
    .bind(&color)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await?;

    if payload.set_as_default.unwrap_or(false) {
        sqlx::query("UPDATE users SET default_wallet_id = ?, updated_at = ? WHERE id = ?")
            .bind(&wallet_id)
            .bind(&now)
            .bind(&auth.user_id)
            .execute(&state.db)
            .await?;
    }

    let wallet = sqlx::query_as::<_, Wallet>("SELECT * FROM wallets WHERE id = ?")
        .bind(&wallet_id)
        .fetch_one(&state.db)
        .await?;

    Ok(Json(json!({
        "ok": true,
        "wallet": wallet,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateWalletPayload {
    pub name: Option<String>,
    pub wallet_type: Option<String>,
    pub balance: Option<i64>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub set_as_default: Option<bool>,
}

/// PATCH /api/wallets/:id
pub async fn update_wallet(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wallet_id): Path<String>,
    Json(payload): Json<UpdateWalletPayload>,
) -> AppResult<Json<Value>> {
    let existing = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(&wallet_id)
    .bind(&auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Dompet tidak ditemukan".into()))?;

    let now = Utc::now().to_rfc3339();
    let name = payload
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.name);
    let wallet_type = payload
        .wallet_type
        .map(|s| s.to_uppercase())
        .unwrap_or(existing.wallet_type);
    let balance = payload.balance.unwrap_or(existing.balance);
    let icon = payload.icon.unwrap_or(existing.icon);
    let color = payload.color.unwrap_or(existing.color);

    sqlx::query(
        "UPDATE wallets SET name = ?, wallet_type = ?, balance = ?, icon = ?, color = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&name)
    .bind(&wallet_type)
    .bind(balance)
    .bind(&icon)
    .bind(&color)
    .bind(&now)
    .bind(&wallet_id)
    .bind(&auth.user_id)
    .execute(&state.db)
    .await?;

    if payload.set_as_default.unwrap_or(false) {
        sqlx::query("UPDATE users SET default_wallet_id = ?, updated_at = ? WHERE id = ?")
            .bind(&wallet_id)
            .bind(&now)
            .bind(&auth.user_id)
            .execute(&state.db)
            .await?;
    }

    let updated = sqlx::query_as::<_, Wallet>("SELECT * FROM wallets WHERE id = ?")
        .bind(&wallet_id)
        .fetch_one(&state.db)
        .await?;

    Ok(Json(json!({
        "ok": true,
        "wallet": updated,
    })))
}

/// DELETE /api/wallets/:id
pub async fn delete_wallet(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(wallet_id): Path<String>,
) -> AppResult<Json<Value>> {
    let count: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM wallets WHERE user_id = ? AND deleted_at IS NULL",
    )
    .bind(&auth.user_id)
    .fetch_one(&state.db)
    .await?;

    if count.0 <= 1 {
        return Err(AppError::BadRequest(
            "Minimal harus ada 1 dompet aktif di akunmu!".into(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE wallets SET deleted_at = ?, updated_at = ?
         WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(&now)
    .bind(&now)
    .bind(&wallet_id)
    .bind(&auth.user_id)
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Dompet tidak ditemukan".into()));
    }

    // Jika dompet yang dihapus adalah default_wallet_id, pindahkan default ke dompet aktif lainnya
    let fallback: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM wallets WHERE user_id = ? AND deleted_at IS NULL ORDER BY created_at ASC LIMIT 1",
    )
    .bind(&auth.user_id)
    .fetch_optional(&state.db)
    .await?;

    if let Some((fallback_id,)) = fallback {
        sqlx::query(
            "UPDATE users SET default_wallet_id = ?, updated_at = ?
             WHERE id = ? AND default_wallet_id = ?",
        )
        .bind(&fallback_id)
        .bind(&now)
        .bind(&auth.user_id)
        .bind(&wallet_id)
        .execute(&state.db)
        .await?;
    }

    Ok(Json(json!({
        "ok": true,
        "deleted_id": wallet_id,
    })))
}
