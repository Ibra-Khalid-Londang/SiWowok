use axum::{extract::State, Json};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{Category, Transaction, User, Wallet},
    transactions::{
        create_transaction_internal, delete_transaction_internal, update_transaction_internal,
        CreateTransactionPayload, UpdateTransactionPayload,
    },
    AppState,
};

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "UPPERCASE")]
pub enum OfflineMutation {
    Create {
        op_id: String,
        data: CreateTransactionPayload,
    },
    Update {
        op_id: String,
        tx_id: String,
        data: UpdateTransactionPayload,
    },
    Delete {
        op_id: String,
        tx_id: String,
    },
}

#[derive(Debug, Deserialize)]
pub struct SyncRequestPayload {
    pub last_synced_at: Option<String>,
    #[serde(default)]
    pub mutations: Vec<OfflineMutation>,
}

/// POST /api/sync
/// Menerima antrean perubahan saat perangkat HP/Web Offline (Outbox Queue),
/// menerapkannya secara berurutan & idempotent, lalu mengembalikan snapshot/delta terbaru
/// (termasuk transaksi yang dicatat lewat WhatsApp saat HP sedang offline!).
pub async fn sync_offline_data(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<SyncRequestPayload>,
) -> AppResult<Json<Value>> {
    let mut applied_ops = Vec::new();
    let mut failed_ops = Vec::new();

    for mutation in payload.mutations {
        match mutation {
            OfflineMutation::Create { op_id, mut data } => {
                if data.source.is_none() {
                    data.source = Some("OFFLINE_SYNC".to_string());
                }
                match create_transaction_internal(&state.db, &auth.user_id, data).await {
                    Ok(_) => applied_ops.push(op_id),
                    Err(e) => failed_ops.push(json!({ "op_id": op_id, "error": e.to_string() })),
                }
            }
            OfflineMutation::Update { op_id, tx_id, data } => {
                match update_transaction_internal(&state.db, &auth.user_id, &tx_id, data).await {
                    Ok(_) => applied_ops.push(op_id),
                    Err(e) => failed_ops.push(json!({ "op_id": op_id, "error": e.to_string() })),
                }
            }
            OfflineMutation::Delete { op_id, tx_id } => {
                match delete_transaction_internal(&state.db, &auth.user_id, &tx_id).await {
                    Ok(_) => applied_ops.push(op_id),
                    Err(e) => failed_ops.push(json!({ "op_id": op_id, "error": e.to_string() })),
                }
            }
        }
    }

    let server_time = Utc::now().to_rfc3339();

    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&auth.user_id)
        .fetch_one(&state.db)
        .await?;

    let wallets = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE user_id = ? AND deleted_at IS NULL ORDER BY created_at ASC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let categories = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE user_id = ? AND deleted_at IS NULL ORDER BY kind ASC, name ASC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let transactions = if let Some(ref since) = payload.last_synced_at {
        // Kembalikan delta transaksi (termasuk yang soft-deleted agar lokal ikut terhapus)
        sqlx::query_as::<_, Transaction>(
            "SELECT * FROM transactions WHERE user_id = ? AND updated_at >= ? ORDER BY updated_at ASC",
        )
        .bind(&auth.user_id)
        .bind(since)
        .fetch_all(&state.db)
        .await?
    } else {
        // Initial sync: ambil seluruh transaksi aktif
        sqlx::query_as::<_, Transaction>(
            "SELECT * FROM transactions WHERE user_id = ? AND deleted_at IS NULL ORDER BY tx_date DESC LIMIT 2000",
        )
        .bind(&auth.user_id)
        .fetch_all(&state.db)
        .await?
    };

    Ok(Json(json!({
        "ok": true,
        "synced_at": server_time,
        "applied_ops": applied_ops,
        "failed_ops": failed_ops,
        "user": user,
        "wallets": wallets,
        "categories": categories,
        "transactions": transactions,
    })))
}

/// GET /api/sync/version
/// Mengembalikan timestamp perubahan terbaru untuk real-time polling ringan dari Web/HP.
pub async fn sync_version(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Value>> {
    let row: (Option<String>,) = sqlx::query_as(
        "SELECT MAX(ts) FROM (
            SELECT MAX(updated_at) AS ts FROM transactions WHERE user_id = ?
            UNION ALL
            SELECT MAX(updated_at) AS ts FROM wallets WHERE user_id = ?
            UNION ALL
            SELECT MAX(updated_at) AS ts FROM categories WHERE user_id = ?
            UNION ALL
            SELECT MAX(created_at) AS ts FROM chat_logs WHERE user_id = ?
        )",
    )
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .bind(&auth.user_id)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(json!({
        "ok": true,
        "version": row.0.unwrap_or_default(),
    })))
}
