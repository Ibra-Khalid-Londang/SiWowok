use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Sqlite, Transaction as SqlTransaction};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    models::{Category, Transaction, Wallet},
    AppState,
};

/// Fungsi bantu menerapkan efek saldo transaksi ke dompet (+1 untuk apply baru, -1 untuk revert/hapus)
pub async fn apply_balance_effect(
    db_tx: &mut SqlTransaction<'_, Sqlite>,
    user_id: &str,
    tx_type: &str,
    wallet_id: &str,
    target_wallet_id: Option<&str>,
    amount: i64,
    direction: i64, // +1 = terapkan transaksi, -1 = batalkan efek transaksi lama
    now: &str,
) -> AppResult<()> {
    match tx_type {
        "EXPENSE" => {
            let delta = -amount * direction;
            sqlx::query(
                "UPDATE wallets SET balance = balance + ?, updated_at = ? WHERE id = ? AND user_id = ?",
            )
            .bind(delta)
            .bind(now)
            .bind(wallet_id)
            .bind(user_id)
            .execute(&mut **db_tx)
            .await?;
        }
        "INCOME" => {
            let delta = amount * direction;
            sqlx::query(
                "UPDATE wallets SET balance = balance + ?, updated_at = ? WHERE id = ? AND user_id = ?",
            )
            .bind(delta)
            .bind(now)
            .bind(wallet_id)
            .bind(user_id)
            .execute(&mut **db_tx)
            .await?;
        }
        "TRANSFER" => {
            let target_id = target_wallet_id.ok_or_else(|| {
                AppError::BadRequest("Dompet tujuan wajib diisi untuk transaksi TRANSFER".into())
            })?;
            if target_id == wallet_id {
                return Err(AppError::BadRequest(
                    "Dompet asal dan dompet tujuan transfer tidak boleh sama".into(),
                ));
            }
            let src_delta = -amount * direction;
            let dst_delta = amount * direction;

            sqlx::query(
                "UPDATE wallets SET balance = balance + ?, updated_at = ? WHERE id = ? AND user_id = ?",
            )
            .bind(src_delta)
            .bind(now)
            .bind(wallet_id)
            .bind(user_id)
            .execute(&mut **db_tx)
            .await?;

            sqlx::query(
                "UPDATE wallets SET balance = balance + ?, updated_at = ? WHERE id = ? AND user_id = ?",
            )
            .bind(dst_delta)
            .bind(now)
            .bind(target_id)
            .bind(user_id)
            .execute(&mut **db_tx)
            .await?;
        }
        _ => {
            return Err(AppError::BadRequest(
                "tx_type harus EXPENSE, INCOME, atau TRANSFER".into(),
            ));
        }
    }

    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct ListTxQuery {
    pub wallet_id: Option<String>,
    pub category_id: Option<String>,
    pub tx_type: Option<String>,
    pub search: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<i64>,
}

/// GET /api/transactions
pub async fn list_transactions(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ListTxQuery>,
) -> AppResult<Json<Value>> {
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);

    let mut sql = String::from(
        "SELECT * FROM transactions WHERE user_id = ? AND deleted_at IS NULL",
    );

    if q.wallet_id.is_some() {
        sql.push_str(" AND (wallet_id = ? OR target_wallet_id = ?)");
    }
    if q.category_id.is_some() {
        sql.push_str(" AND category_id = ?");
    }
    if q.tx_type.is_some() {
        sql.push_str(" AND tx_type = ?");
    }
    if q.search.is_some() {
        sql.push_str(" AND LOWER(description) LIKE ?");
    }
    if q.from_date.is_some() {
        sql.push_str(" AND tx_date >= ?");
    }
    if q.to_date.is_some() {
        sql.push_str(" AND tx_date <= ?");
    }

    sql.push_str(" ORDER BY tx_date DESC, created_at DESC LIMIT ?");

    let mut query = sqlx::query_as::<_, Transaction>(&sql).bind(&auth.user_id);

    if let Some(ref wid) = q.wallet_id {
        query = query.bind(wid).bind(wid);
    }
    if let Some(ref cid) = q.category_id {
        query = query.bind(cid);
    }
    if let Some(ref ttype) = q.tx_type {
        query = query.bind(ttype.to_uppercase());
    }
    if let Some(ref s) = q.search {
        query = query.bind(format!("%{}%", s.to_lowercase()));
    }
    if let Some(ref fd) = q.from_date {
        query = query.bind(fd);
    }
    if let Some(ref td) = q.to_date {
        query = query.bind(td);
    }

    let transactions = query.bind(limit).fetch_all(&state.db).await?;

    Ok(Json(json!({
        "ok": true,
        "count": transactions.len(),
        "transactions": transactions,
    })))
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTransactionPayload {
    pub id: Option<String>, // Opsional UUID dari client Offline-First
    pub wallet_id: Option<String>,
    pub target_wallet_id: Option<String>,
    pub category_id: Option<String>,
    pub tx_type: String, // EXPENSE, INCOME, TRANSFER
    pub amount: i64,
    pub description: Option<String>,
    pub source: Option<String>,
    pub tx_date: Option<String>,
}

/// Fungsi inti membuat transaksi secara atomic + update saldo dompet (idempotent untuk Offline Sync)
pub async fn create_transaction_internal(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    payload: CreateTransactionPayload,
) -> AppResult<Transaction> {
    if payload.amount <= 0 {
        return Err(AppError::BadRequest(
            "Nominal transaksi harus lebih dari Rp0".into(),
        ));
    }

    let tx_type = payload.tx_type.trim().to_uppercase();
    if tx_type != "EXPENSE" && tx_type != "INCOME" && tx_type != "TRANSFER" {
        return Err(AppError::BadRequest(
            "Jenis transaksi harus EXPENSE, INCOME, atau TRANSFER".into(),
        ));
    }

    let tx_id = payload
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::now_v7().to_string());

    // Idempotency check: jika UUID dari offline queue sudah pernah masuk, langsung kembalikan data yang ada
    if let Some(existing) = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions WHERE id = ? AND user_id = ?",
    )
    .bind(&tx_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }

    // Ambil wallet_id atau pakai default_wallet_id milik user
    let wallet_id = if let Some(wid) = payload.wallet_id.filter(|s| !s.trim().is_empty()) {
        wid
    } else {
        let def: Option<(Option<String>,)> =
            sqlx::query_as("SELECT default_wallet_id FROM users WHERE id = ?")
                .bind(user_id)
                .fetch_optional(pool)
                .await?;
        def.and_then(|d| d.0).ok_or_else(|| {
            AppError::BadRequest("Dompet belum dipilih dan tidak ada dompet default".into())
        })?
    };

    // Validasi kepemilikan dompet
    let wallet_exists: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM wallets WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(&wallet_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    if wallet_exists.is_none() {
        return Err(AppError::BadRequest("Dompet asal tidak ditemukan".into()));
    }

    if let Some(ref target_id) = payload.target_wallet_id {
        if !target_id.trim().is_empty() {
            let target_exists: Option<(String,)> = sqlx::query_as(
                "SELECT id FROM wallets WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
            )
            .bind(target_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
            if target_exists.is_none() {
                return Err(AppError::BadRequest("Dompet tujuan tidak ditemukan".into()));
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    let tx_date = payload
        .tx_date
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| now.clone());
    let description = payload.description.unwrap_or_default().trim().to_string();
    let source = payload.source.unwrap_or_else(|| "APP".to_string());
    let target_wallet_id = payload.target_wallet_id.filter(|s| !s.trim().is_empty());
    let category_id = payload.category_id.filter(|s| !s.trim().is_empty());

    let mut db_tx = pool.begin().await?;

    sqlx::query(
        "INSERT INTO transactions (
            id, user_id, wallet_id, target_wallet_id, category_id,
            tx_type, amount, description, source, tx_date, created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&tx_id)
    .bind(user_id)
    .bind(&wallet_id)
    .bind(&target_wallet_id)
    .bind(&category_id)
    .bind(&tx_type)
    .bind(payload.amount)
    .bind(&description)
    .bind(&source)
    .bind(&tx_date)
    .bind(&now)
    .bind(&now)
    .execute(&mut *db_tx)
    .await?;

    apply_balance_effect(
        &mut db_tx,
        user_id,
        &tx_type,
        &wallet_id,
        target_wallet_id.as_deref(),
        payload.amount,
        1,
        &now,
    )
    .await?;

    db_tx.commit().await?;

    let created = sqlx::query_as::<_, Transaction>("SELECT * FROM transactions WHERE id = ?")
        .bind(&tx_id)
        .fetch_one(pool)
        .await?;

    Ok(created)
}

/// POST /api/transactions
pub async fn create_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateTransactionPayload>,
) -> AppResult<Json<Value>> {
    let created = create_transaction_internal(&state.db, &auth.user_id, payload).await?;
    Ok(Json(json!({
        "ok": true,
        "transaction": created,
    })))
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateTransactionPayload {
    pub wallet_id: Option<String>,
    pub target_wallet_id: Option<String>,
    pub category_id: Option<String>,
    pub tx_type: Option<String>,
    pub amount: Option<i64>,
    pub description: Option<String>,
    pub tx_date: Option<String>,
}

/// Fungsi inti update transaksi + rekalkulasi saldo dompet secara atomic
pub async fn update_transaction_internal(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    tx_id: &str,
    payload: UpdateTransactionPayload,
) -> AppResult<Transaction> {
    let old_tx = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(tx_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Transaksi tidak ditemukan".into()))?;

    let new_amount = payload.amount.unwrap_or(old_tx.amount);
    if new_amount <= 0 {
        return Err(AppError::BadRequest(
            "Nominal transaksi harus lebih dari Rp0".into(),
        ));
    }

    let new_type = payload
        .tx_type
        .map(|s| s.trim().to_uppercase())
        .unwrap_or_else(|| old_tx.tx_type.clone());
    let new_wallet_id = payload
        .wallet_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| old_tx.wallet_id.clone());
    let new_target_wallet = if new_type == "TRANSFER" {
        payload
            .target_wallet_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| old_tx.target_wallet_id.clone())
    } else {
        None
    };
    let new_category = payload
        .category_id
        .filter(|s| !s.trim().is_empty())
        .or_else(|| old_tx.category_id.clone());
    let new_desc = payload
        .description
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| old_tx.description.clone());
    let new_date = payload
        .tx_date
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| old_tx.tx_date.clone());

    let now = Utc::now().to_rfc3339();
    let mut db_tx = pool.begin().await?;

    // 1. Batalkan efek saldo transaksi lama
    apply_balance_effect(
        &mut db_tx,
        user_id,
        &old_tx.tx_type,
        &old_tx.wallet_id,
        old_tx.target_wallet_id.as_deref(),
        old_tx.amount,
        -1,
        &now,
    )
    .await?;

    // 2. Update baris transaksi
    sqlx::query(
        "UPDATE transactions
         SET wallet_id = ?, target_wallet_id = ?, category_id = ?, tx_type = ?,
             amount = ?, description = ?, tx_date = ?, updated_at = ?
         WHERE id = ? AND user_id = ?",
    )
    .bind(&new_wallet_id)
    .bind(&new_target_wallet)
    .bind(&new_category)
    .bind(&new_type)
    .bind(new_amount)
    .bind(&new_desc)
    .bind(&new_date)
    .bind(&now)
    .bind(tx_id)
    .bind(user_id)
    .execute(&mut *db_tx)
    .await?;

    // 3. Terapkan efek saldo transaksi baru
    apply_balance_effect(
        &mut db_tx,
        user_id,
        &new_type,
        &new_wallet_id,
        new_target_wallet.as_deref(),
        new_amount,
        1,
        &now,
    )
    .await?;

    db_tx.commit().await?;

    let updated = sqlx::query_as::<_, Transaction>("SELECT * FROM transactions WHERE id = ?")
        .bind(tx_id)
        .fetch_one(pool)
        .await?;

    Ok(updated)
}

/// PATCH /api/transactions/:id
pub async fn update_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(tx_id): Path<String>,
    Json(payload): Json<UpdateTransactionPayload>,
) -> AppResult<Json<Value>> {
    let updated = update_transaction_internal(&state.db, &auth.user_id, &tx_id, payload).await?;
    Ok(Json(json!({
        "ok": true,
        "transaction": updated,
    })))
}

/// Fungsi inti soft-delete transaksi + kembalikan saldo dompet
pub async fn delete_transaction_internal(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    tx_id: &str,
) -> AppResult<()> {
    let existing = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions WHERE id = ? AND user_id = ?",
    )
    .bind(tx_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(old_tx) = existing else {
        return Ok(()); // Idempotent untuk offline sync delete
    };

    if old_tx.deleted_at.is_some() {
        return Ok(());
    }

    let now = Utc::now().to_rfc3339();
    let mut db_tx = pool.begin().await?;

    apply_balance_effect(
        &mut db_tx,
        user_id,
        &old_tx.tx_type,
        &old_tx.wallet_id,
        old_tx.target_wallet_id.as_deref(),
        old_tx.amount,
        -1,
        &now,
    )
    .await?;

    sqlx::query(
        "UPDATE transactions SET deleted_at = ?, updated_at = ? WHERE id = ? AND user_id = ?",
    )
    .bind(&now)
    .bind(&now)
    .bind(tx_id)
    .bind(user_id)
    .execute(&mut *db_tx)
    .await?;

    db_tx.commit().await?;
    Ok(())
}

/// DELETE /api/transactions/:id
pub async fn delete_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(tx_id): Path<String>,
) -> AppResult<Json<Value>> {
    delete_transaction_internal(&state.db, &auth.user_id, &tx_id).await?;
    Ok(Json(json!({
        "ok": true,
        "deleted_id": tx_id,
    })))
}

#[derive(Debug, Deserialize)]
pub struct SummaryQuery {
    pub month: Option<String>, // Format: "2026-12"
}

/// GET /api/dashboard/summary
pub async fn dashboard_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<SummaryQuery>,
) -> AppResult<Json<Value>> {
    let wallets = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE user_id = ? AND deleted_at IS NULL ORDER BY created_at ASC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let categories = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE user_id = ? AND deleted_at IS NULL",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let total_balance: i64 = wallets.iter().map(|w| w.balance).sum();
    let month_prefix = q
        .month
        .unwrap_or_else(|| Utc::now().format("%Y-%m").to_string());

    let month_pattern = format!("{}%", month_prefix);

    let income_row: (Option<i64>,) = sqlx::query_as(
        "SELECT SUM(amount) FROM transactions
         WHERE user_id = ? AND deleted_at IS NULL AND tx_type = 'INCOME' AND tx_date LIKE ?",
    )
    .bind(&auth.user_id)
    .bind(&month_pattern)
    .fetch_one(&state.db)
    .await?;

    let expense_row: (Option<i64>,) = sqlx::query_as(
        "SELECT SUM(amount) FROM transactions
         WHERE user_id = ? AND deleted_at IS NULL AND tx_type = 'EXPENSE' AND tx_date LIKE ?",
    )
    .bind(&auth.user_id)
    .bind(&month_pattern)
    .fetch_one(&state.db)
    .await?;

    let recent_transactions = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions
         WHERE user_id = ? AND deleted_at IS NULL
         ORDER BY tx_date DESC, created_at DESC
         LIMIT 15",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    Ok(Json(json!({
        "ok": true,
        "month": month_prefix,
        "total_balance": total_balance,
        "monthly_income": income_row.0.unwrap_or(0),
        "monthly_expense": expense_row.0.unwrap_or(0),
        "wallets": wallets,
        "categories": categories,
        "recent_transactions": recent_transactions,
    })))
}
