use axum::{
    extract::{Multipart, Query, State},
    Json,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    models::{Category, Transaction, User, Wallet},
    transactions::{create_transaction_internal, CreateTransactionPayload},
    wowok_ai::{
        apply_anti_stalling_guardrail, call_llm_wowok, detect_confirm_command,
        extract_indonesian_amount, format_rupiah, smart_local_fallback,
        try_quick_draft_correction, ConfirmMode, DraftTxItem, WowokIntent,
    },
    AppState,
};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PendingDraftRow {
    pub id: String,
    pub user_id: String,
    pub channel: String,
    pub raw_input: String,
    pub items_json: String,
    pub wowok_comment: String,
    pub status: String,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingDraftView {
    pub id: String,
    pub raw_input: String,
    pub items: Vec<DraftTxItem>,
    pub wowok_comment: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuickActionButton {
    pub id: String,
    pub label: String,
    pub style: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WowokChatResult {
    pub reply: String,
    pub pending_drafts: Vec<PendingDraftView>,
    pub quick_actions: Vec<QuickActionButton>,
    pub saved_transactions: Vec<Transaction>,
}

async fn save_chat_log(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    channel: &str,
    sender: &str,
    message: &str,
    metadata: Option<&Value>,
) -> AppResult<()> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let meta_str = metadata.map(|m| m.to_string());

    sqlx::query(
        "INSERT INTO chat_logs (id, user_id, channel, sender, message, metadata_json, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(user_id)
    .bind(channel)
    .bind(sender)
    .bind(message)
    .bind(meta_str)
    .bind(now)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn fetch_active_pending_drafts(
    pool: &sqlx::SqlitePool,
    user_id: &str,
) -> AppResult<Vec<PendingDraftView>> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE pending_confirmations SET status = 'EXPIRED'
         WHERE user_id = ? AND status = 'PENDING' AND expires_at < ?",
    )
    .bind(user_id)
    .bind(&now)
    .execute(pool)
    .await?;

    let rows = sqlx::query_as::<_, PendingDraftRow>(
        "SELECT * FROM pending_confirmations
         WHERE user_id = ? AND status = 'PENDING'
         ORDER BY created_at ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut views = Vec::new();
    for r in rows {
        let items: Vec<DraftTxItem> = serde_json::from_str(&r.items_json).unwrap_or_default();
        views.push(PendingDraftView {
            id: r.id,
            raw_input: r.raw_input,
            items,
            wowok_comment: r.wowok_comment,
            created_at: r.created_at,
        });
    }

    Ok(views)
}

fn format_draft_items_summary(items: &[DraftTxItem]) -> String {
    let mut lines = Vec::new();
    for item in items {
        let badge = match item.tx_type.as_str() {
            "INCOME" => "🟢 Pemasukan",
            "TRANSFER" => "🔄 Pindah Saldo",
            _ => "🔴 Pengeluaran",
        };
        let detail = if item.tx_type == "TRANSFER" {
            format!(
                "{} -> {}",
                item.wallet_name,
                item.target_wallet_name
                    .as_deref()
                    .unwrap_or("Dompet Tujuan")
            )
        } else {
            format!(
                "{} • {}",
                item.category_name.as_deref().unwrap_or("Lainnya"),
                item.wallet_name
            )
        };
        lines.push(format!(
            "• *{}* — *{}* ({} | {})",
            item.description,
            format_rupiah(item.amount),
            badge,
            detail
        ));
    }
    lines.join("\n")
}

fn build_actions_for_pending(pending: &[PendingDraftView]) -> Vec<QuickActionButton> {
    if pending.is_empty() {
        return vec![];
    }

    if pending.len() == 1 {
        vec![
            QuickActionButton {
                id: "CONFIRM_LATEST".into(),
                label: "✅ Ya, Simpan".into(),
                style: "primary".into(),
            },
            QuickActionButton {
                id: "CANCEL_LATEST".into(),
                label: "❌ Batal".into(),
                style: "danger".into(),
            },
        ]
    } else {
        vec![
            QuickActionButton {
                id: "CONFIRM_ALL".into(),
                label: format!("✅ Catat Semua ({})", pending.len()),
                style: "primary".into(),
            },
            QuickActionButton {
                id: "CONFIRM_LATEST".into(),
                label: "☑️ Catat yang Baru Aja".into(),
                style: "secondary".into(),
            },
            QuickActionButton {
                id: "CANCEL_OLDER".into(),
                label: "🗑️ Batalin yang Lama".into(),
                style: "danger".into(),
            },
        ]
    }
}

pub async fn execute_pending_confirmation(
    state: &AppState,
    user_id: &str,
    channel: &str,
    mode: ConfirmMode,
) -> AppResult<WowokChatResult> {
    let active = fetch_active_pending_drafts(&state.db, user_id).await?;
    if active.is_empty() {
        let reply =
            "Belum ada catatan yang lagi nunggu dikonfirmasi nih Bos. Langsung ketik aja kalau ada transaksi baru!".to_string();
        save_chat_log(&state.db, user_id, channel, "WOWOK", &reply, None).await?;
        return Ok(WowokChatResult {
            reply,
            pending_drafts: vec![],
            quick_actions: vec![],
            saved_transactions: vec![],
        });
    }

    let mut saved_transactions = Vec::new();
    let reply: String;

    match mode {
        ConfirmMode::ConfirmLatest => {
            let latest = active.last().unwrap();
            for item in &latest.items {
                let tx = create_transaction_internal(
                    &state.db,
                    user_id,
                    CreateTransactionPayload {
                        id: None,
                        wallet_id: Some(item.wallet_id.clone()),
                        target_wallet_id: item.target_wallet_id.clone(),
                        category_id: item.category_id.clone(),
                        tx_type: item.tx_type.clone(),
                        amount: item.amount,
                        description: Some(item.description.clone()),
                        source: Some(channel.to_string()),
                        tx_date: None,
                    },
                )
                .await?;
                saved_transactions.push(tx);
            }

            sqlx::query("UPDATE pending_confirmations SET status = 'CONFIRMED' WHERE id = ?")
                .bind(&latest.id)
                .execute(&state.db)
                .await?;

            let total_saved: i64 = latest.items.iter().map(|i| i.amount).sum();
            let remaining = fetch_active_pending_drafts(&state.db, user_id).await?;

            if remaining.is_empty() {
                reply = format!(
                    "Sip, udah kumasukin ke pembukuan ya (*{}*)! 📒",
                    format_rupiah(total_saved)
                );
            } else {
                let older_summary: Vec<String> = remaining
                    .iter()
                    .flat_map(|d| d.items.iter())
                    .map(|i| format!("{} ({})", i.description, format_rupiah(i.amount)))
                    .collect();
                reply = format!(
                    "Sip, yang barusan (*{}*) udah tersimpan!\n\nBtw masih ada catatan sebelumnya yang belum diputusin: *{}*. Mau ikut dicatat juga?",
                    format_rupiah(total_saved),
                    older_summary.join(", ")
                );
            }
        }
        ConfirmMode::ConfirmAll => {
            let mut total_items = 0usize;
            let mut total_nominal = 0i64;
            for draft in &active {
                for item in &draft.items {
                    let tx = create_transaction_internal(
                        &state.db,
                        user_id,
                        CreateTransactionPayload {
                            id: None,
                            wallet_id: Some(item.wallet_id.clone()),
                            target_wallet_id: item.target_wallet_id.clone(),
                            category_id: item.category_id.clone(),
                            tx_type: item.tx_type.clone(),
                            amount: item.amount,
                            description: Some(item.description.clone()),
                            source: Some(channel.to_string()),
                            tx_date: None,
                        },
                    )
                    .await?;
                    saved_transactions.push(tx);
                    total_items += 1;
                    total_nominal += item.amount;
                }
                sqlx::query("UPDATE pending_confirmations SET status = 'CONFIRMED' WHERE id = ?")
                    .bind(&draft.id)
                    .execute(&state.db)
                    .await?;
            }
            reply = format!(
                "Beres! Semuanya (*{} catatan*, total *{}*) udah masuk ke pembukuanmu.",
                total_items,
                format_rupiah(total_nominal)
            );
        }
        ConfirmMode::CancelLatest => {
            let latest = active.last().unwrap();
            sqlx::query("UPDATE pending_confirmations SET status = 'CANCELLED' WHERE id = ?")
                .bind(&latest.id)
                .execute(&state.db)
                .await?;

            let remaining = fetch_active_pending_drafts(&state.db, user_id).await?;
            if remaining.is_empty() {
                reply = "Oke, dibatalin ya, gak jadi dicatat.".to_string();
            } else {
                let older_summary: Vec<String> = remaining
                    .iter()
                    .flat_map(|d| d.items.iter())
                    .map(|i| format!("{} ({})", i.description, format_rupiah(i.amount)))
                    .collect();
                reply = format!(
                    "Oke yang barusan dibatalin. Tinggal catatan sebelumnya (*{}*), mau dicatat gak?",
                    older_summary.join(", ")
                );
            }
        }
        ConfirmMode::CancelOlder => {
            if active.len() > 1 {
                for draft in &active[..active.len() - 1] {
                    sqlx::query(
                        "UPDATE pending_confirmations SET status = 'CANCELLED' WHERE id = ?",
                    )
                    .bind(&draft.id)
                    .execute(&state.db)
                    .await?;
                }
            }
            let remaining = fetch_active_pending_drafts(&state.db, user_id).await?;
            if let Some(latest) = remaining.last() {
                reply = format!(
                    "Oke catatan lama udah dibuang. Tinggal yang terbaru ini aja, jadi disimpan?\n\n{}",
                    format_draft_items_summary(&latest.items)
                );
            } else {
                reply = "Antrean lama udah dibersihin!".to_string();
            }
        }
        ConfirmMode::CancelAll => {
            sqlx::query(
                "UPDATE pending_confirmations SET status = 'CANCELLED'
                 WHERE user_id = ? AND status = 'PENDING'",
            )
            .bind(user_id)
            .execute(&state.db)
            .await?;
            reply = "Siap, semua antrean draft udah dibatalin.".to_string();
        }
    }

    let updated_pending = fetch_active_pending_drafts(&state.db, user_id).await?;
    let quick_actions = build_actions_for_pending(&updated_pending);
    save_chat_log(&state.db, user_id, channel, "WOWOK", &reply, None).await?;

    Ok(WowokChatResult {
        reply,
        pending_drafts: updated_pending,
        quick_actions,
        saved_transactions,
    })
}

pub async fn process_wowok_turn(
    state: &AppState,
    user_id: &str,
    channel: &str,
    text: &str,
    receipt_image: Option<(&[u8], &str)>,
) -> AppResult<WowokChatResult> {
    let trimmed = text.trim();
    let user_log_msg = if receipt_image.is_some() {
        if trimmed.is_empty() {
            "📷 [Foto Struk]".to_string()
        } else {
            format!("📷 [Foto Struk] {}", trimmed)
        }
    } else {
        trimmed.to_string()
    };

    if user_log_msg.is_empty() {
        return Err(AppError::BadRequest(
            "Pesan atau foto struk tidak boleh kosong".into(),
        ));
    }

    if user_log_msg.chars().count() > 2000 {
        return Err(AppError::BadRequest(
            "Pesan terlalu panjang (maksimal 2.000 karakter)".into(),
        ));
    }

    // Ambil riwayat chat terakhir SEBELUM pesan baru disimpan, untuk konteks obrolan AI
    let recent_chat_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT sender, message FROM chat_logs WHERE user_id = ? ORDER BY created_at DESC LIMIT 8",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    let mut recent_chats = recent_chat_rows;
    recent_chats.reverse();

    save_chat_log(&state.db, user_id, channel, "USER", &user_log_msg, None).await?;

    let active_drafts = fetch_active_pending_drafts(&state.db, user_id).await?;

    // 1. Jika ADA draft menggantung & balasan singkat persis "Ya" / "Batal" / "Catat Semua", langsung eksekusi cepat
    if receipt_image.is_none() && !active_drafts.is_empty() {
        if let Some(cmd_mode) = detect_confirm_command(trimmed) {
            return execute_pending_confirmation(state, user_id, channel, cmd_mode).await;
        }
    }

    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_one(&state.db)
        .await?;

    let wallets = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE user_id = ? AND deleted_at IS NULL ORDER BY created_at ASC",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;

    let categories = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE user_id = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;

    let recent_txs = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions WHERE user_id = ? AND deleted_at IS NULL ORDER BY tx_date DESC, created_at DESC LIMIT 30",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;

    let latest_pending_items = active_drafts.last().map(|d| d.items.as_slice());

    // 1b. Fast-path deterministik: jika ADA draft menggantung & user hanya mengoreksi dompet/tipe/nominal
    // (mis. "Bank BSI", "BSI bukan tunai", "pake GoPay"), update draft di tempat TANPA duplikasi!
    let quick_correction = if receipt_image.is_none() {
        latest_pending_items
            .and_then(|pending| try_quick_draft_correction(trimmed, pending, &wallets, &categories))
    } else {
        None
    };

    // 2. AI-FIRST BRAIN: Jika API Key tersedia (Gemini atau Groq), SEMUA pesan dipikirkan oleh LLM beneran!
    // Ditambah guardrail deterministik anti-jawaban menunda/bloon/halusinasi.
    let intent: WowokIntent = if let Some(correction_intent) = quick_correction {
        correction_intent
    } else if let Some(ref api_key) = state.config.gemini_api_key {
        let raw_intent = match call_llm_wowok(
            api_key,
            &user.name,
            trimmed,
            receipt_image,
            &wallets,
            &categories,
            &recent_txs,
            &recent_chats,
            latest_pending_items,
            user.default_wallet_id.as_deref(),
        )
        .await
        {
            Ok(ai_intent) => ai_intent,
            Err(err) => {
                tracing::warn!("LLM error, fallback ke mesin lokal: {}", err);
                smart_local_fallback(
                    trimmed,
                    &user.name,
                    &wallets,
                    &categories,
                    &recent_txs,
                    latest_pending_items,
                    user.default_wallet_id.as_deref(),
                    &recent_chats,
                )
            }
        };
        apply_anti_stalling_guardrail(
            raw_intent,
            trimmed,
            &wallets,
            &recent_txs,
            &categories,
            &recent_chats,
            user.default_wallet_id.as_deref(),
        )
    } else if receipt_image.is_some() {
        WowokIntent::AskFinance {
            reply: "Foto struknya udah diterima dan langsung dihapus demi privasi, tapi fitur baca struk & AI pintar butuh `GEMINI_API_KEY` di file `.env` dulu ya Bos!".to_string(),
        }
    } else {
        smart_local_fallback(
            trimmed,
            &user.name,
            &wallets,
            &categories,
            &recent_txs,
            latest_pending_items,
            user.default_wallet_id.as_deref(),
            &recent_chats,
        )
    };

    // 3. Eksekusi hasil intent
    match intent {
        WowokIntent::RecordTransactions {
            items,
            wowok_comment,
        } => {
            // Anti-duplikasi hanya bila user jelas TIDAK menyebut nominal digit maupun terbilang baru
            // (mis. koreksi dompet/tipe), dan wajib state-guard user_id + status = 'PENDING'
            let low_trim = trimmed.to_lowercase();
            let has_spelled_amount = [
                "ribu", "juta", "ratus", "puluh", "belas", "seribu", "sejuta", "goceng",
                "ceban", "noban", "gocap", "goban", "cepek", "seceng", "noceng",
            ]
            .iter()
            .any(|w| low_trim.contains(w));

            if !active_drafts.is_empty()
                && receipt_image.is_none()
                && extract_indonesian_amount(trimmed).is_none()
                && !has_spelled_amount
            {
                let latest = active_drafts.last().unwrap();
                let items_json = serde_json::to_string(&items)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
                let res = sqlx::query(
                    "UPDATE pending_confirmations SET items_json = ?, wowok_comment = ?
                     WHERE id = ? AND user_id = ? AND status = 'PENDING'",
                )
                .bind(&items_json)
                .bind(&wowok_comment)
                .bind(&latest.id)
                .bind(user_id)
                .execute(&state.db)
                .await?;

                if res.rows_affected() > 0 {
                    let reply = format!(
                        "{}\n\n{}\n\nSekarang udah bener? Balas *Ya* buat simpan ya!",
                        wowok_comment,
                        format_draft_items_summary(&items)
                    );

                    let all_pending = fetch_active_pending_drafts(&state.db, user_id).await?;
                    let quick_actions = build_actions_for_pending(&all_pending);
                    save_chat_log(&state.db, user_id, channel, "WOWOK", &reply, None).await?;

                    return Ok(WowokChatResult {
                        reply,
                        pending_drafts: all_pending,
                        quick_actions,
                        saved_transactions: vec![],
                    });
                }
            }

            let older_drafts = active_drafts;

            let draft_id = Uuid::now_v7().to_string();
            let now = Utc::now();
            let expires = (now + Duration::hours(24)).to_rfc3339();
            let items_json =
                serde_json::to_string(&items).map_err(|e| AppError::Internal(e.to_string()))?;

            sqlx::query(
                "INSERT INTO pending_confirmations
                 (id, user_id, channel, raw_input, items_json, wowok_comment, status, created_at, expires_at)
                 VALUES (?, ?, ?, ?, ?, ?, 'PENDING', ?, ?)",
            )
            .bind(&draft_id)
            .bind(user_id)
            .bind(channel)
            .bind(&user_log_msg)
            .bind(&items_json)
            .bind(&wowok_comment)
            .bind(now.to_rfc3339())
            .bind(expires)
            .execute(&state.db)
            .await?;

            let mut reply = format!(
                "{}\n\n{}\n\nUdah pas belum? Balas *Ya* buat simpan atau *Batal* kalau gak jadi.",
                wowok_comment,
                format_draft_items_summary(&items)
            );

            if !older_drafts.is_empty() {
                let older_items: Vec<String> = older_drafts
                    .iter()
                    .flat_map(|d| d.items.iter())
                    .map(|i| format!("*{}* ({})", i.description, format_rupiah(i.amount)))
                    .collect();

                reply.push_str(&format!(
                    "\n\n_(Eh btw, catatan sebelumnya tadi: {} jadi dicatat juga gak?)_",
                    older_items.join(", ")
                ));
            }

            let all_pending = fetch_active_pending_drafts(&state.db, user_id).await?;
            let quick_actions = build_actions_for_pending(&all_pending);
            save_chat_log(&state.db, user_id, channel, "WOWOK", &reply, None).await?;

            Ok(WowokChatResult {
                reply,
                pending_drafts: all_pending,
                quick_actions,
                saved_transactions: vec![],
            })
        }
        WowokIntent::UpdateLatestDraft {
            items,
            wowok_comment,
        } => {
            if let Some(latest) = active_drafts.last() {
                let items_json = serde_json::to_string(&items)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
                sqlx::query(
                    "UPDATE pending_confirmations SET items_json = ?, wowok_comment = ?
                     WHERE id = ? AND user_id = ? AND status = 'PENDING'",
                )
                .bind(&items_json)
                .bind(&wowok_comment)
                .bind(&latest.id)
                .bind(user_id)
                .execute(&state.db)
                .await?;
            } else {
                // Jika ternyata tidak ada draft aktif, buat draft baru
                let draft_id = Uuid::now_v7().to_string();
                let now = Utc::now();
                let expires = (now + Duration::hours(24)).to_rfc3339();
                let items_json = serde_json::to_string(&items)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
                sqlx::query(
                    "INSERT INTO pending_confirmations
                     (id, user_id, channel, raw_input, items_json, wowok_comment, status, created_at, expires_at)
                     VALUES (?, ?, ?, ?, ?, ?, 'PENDING', ?, ?)",
                )
                .bind(&draft_id)
                .bind(user_id)
                .bind(channel)
                .bind(&user_log_msg)
                .bind(&items_json)
                .bind(&wowok_comment)
                .bind(now.to_rfc3339())
                .bind(expires)
                .execute(&state.db)
                .await?;
            }

            let reply = format!(
                "{}\n\n{}\n\nSekarang udah bener? Balas *Ya* buat simpan ya!",
                wowok_comment,
                format_draft_items_summary(&items)
            );

            let all_pending = fetch_active_pending_drafts(&state.db, user_id).await?;
            let quick_actions = build_actions_for_pending(&all_pending);
            save_chat_log(&state.db, user_id, channel, "WOWOK", &reply, None).await?;

            Ok(WowokChatResult {
                reply,
                pending_drafts: all_pending,
                quick_actions,
                saved_transactions: vec![],
            })
        }
        WowokIntent::ConfirmAction { mode } => {
            execute_pending_confirmation(state, user_id, channel, mode).await
        }
        WowokIntent::AskFinance { mut reply }
        | WowokIntent::Greeting { mut reply }
        | WowokIntent::OutOfScope { mut reply } => {
            let pending = fetch_active_pending_drafts(&state.db, user_id).await?;
            if !pending.is_empty() {
                let pending_desc: Vec<String> = pending
                    .iter()
                    .flat_map(|d| d.items.iter())
                    .map(|i| format!("{} {}", i.description, format_rupiah(i.amount)))
                    .collect();
                reply.push_str(&format!(
                    "\n\n_(Catatan menggantung: *{}* — balas *Ya* buat simpan atau *Batal* buat hapus)_",
                    pending_desc.join(", ")
                ));
            }
            let quick_actions = build_actions_for_pending(&pending);
            save_chat_log(&state.db, user_id, channel, "WOWOK", &reply, None).await?;

            Ok(WowokChatResult {
                reply,
                pending_drafts: pending,
                quick_actions,
                saved_transactions: vec![],
            })
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ChatMessagePayload {
    pub message: String,
}

pub async fn send_chat_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<ChatMessagePayload>,
) -> AppResult<Json<Value>> {
    let result = process_wowok_turn(&state, &auth.user_id, "APP", &payload.message, None).await?;
    Ok(Json(json!({
        "ok": true,
        "result": result,
    })))
}

#[derive(Debug, Deserialize)]
pub struct ConfirmActionPayload {
    pub action: String,
}

pub async fn confirm_pending_action(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<ConfirmActionPayload>,
) -> AppResult<Json<Value>> {
    let mode = match payload.action.trim().to_uppercase().as_str() {
        "CONFIRM_ALL" => ConfirmMode::ConfirmAll,
        "CANCEL_LATEST" => ConfirmMode::CancelLatest,
        "CANCEL_OLDER" => ConfirmMode::CancelOlder,
        "CANCEL_ALL" => ConfirmMode::CancelAll,
        _ => ConfirmMode::ConfirmLatest,
    };

    let usr_text = match mode {
        ConfirmMode::ConfirmLatest => "Ya, Simpan",
        ConfirmMode::ConfirmAll => "Catat Semua",
        ConfirmMode::CancelLatest => "Batal",
        ConfirmMode::CancelOlder => "Batalin yang Lama",
        ConfirmMode::CancelAll => "Batal Semua",
    };
    save_chat_log(&state.db, &auth.user_id, "APP", "USER", usr_text, None).await?;

    let result = execute_pending_confirmation(&state, &auth.user_id, "APP", mode).await?;
    Ok(Json(json!({
        "ok": true,
        "result": result,
    })))
}

pub async fn upload_receipt_ephemeral(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<Value>> {
    let mut image_bytes: Option<Vec<u8>> = None;
    let mut mime_type = String::from("image/jpeg");
    let mut caption = String::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Gagal membaca form upload: {}", e)))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "image" || field_name == "file" || field_name == "receipt" {
            if let Some(ct) = field.content_type() {
                mime_type = ct.to_string();
            }
            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Gagal membaca byte gambar: {}", e)))?;
            if data.len() > 10 * 1024 * 1024 {
                return Err(AppError::BadRequest(
                    "Ukuran foto struk maksimal 10 MB".into(),
                ));
            }
            image_bytes = Some(data.to_vec());
        } else if field_name == "caption" || field_name == "message" {
            caption = field.text().await.unwrap_or_default();
        }
    }

    let bytes = image_bytes
        .ok_or_else(|| AppError::BadRequest("File foto struk (`image`) tidak ditemukan".into()))?;

    let result = process_wowok_turn(
        &state,
        &auth.user_id,
        "APP",
        &caption,
        Some((&bytes, &mime_type)),
    )
    .await?;
    drop(bytes);

    Ok(Json(json!({
        "ok": true,
        "image_deleted": true,
        "result": result,
    })))
}

#[derive(Debug, Serialize, FromRow)]
pub struct ChatLogRow {
    pub id: String,
    pub channel: String,
    pub sender: String,
    pub message: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatHistoryQuery {
    pub limit: Option<i64>,
    pub before: Option<String>, // created_at ISO timestamp pesan paling lama yang sudah tampil
}

pub async fn get_chat_history(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ChatHistoryQuery>,
) -> AppResult<Json<Value>> {
    let limit = q.limit.unwrap_or(40).clamp(1, 100);
    let fetch_limit = limit + 1;

    let mut logs = if let Some(ref before_ts) = q.before.filter(|s| !s.trim().is_empty()) {
        sqlx::query_as::<_, ChatLogRow>(
            "SELECT id, channel, sender, message, created_at
             FROM chat_logs
             WHERE user_id = ? AND created_at < ?
             ORDER BY created_at DESC
             LIMIT ?",
        )
        .bind(&auth.user_id)
        .bind(before_ts)
        .bind(fetch_limit)
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query_as::<_, ChatLogRow>(
            "SELECT id, channel, sender, message, created_at
             FROM chat_logs
             WHERE user_id = ?
             ORDER BY created_at DESC
             LIMIT ?",
        )
        .bind(&auth.user_id)
        .bind(fetch_limit)
        .fetch_all(&state.db)
        .await?
    };

    let has_more = logs.len() as i64 > limit;
    if has_more {
        logs.truncate(limit as usize);
    }

    logs.reverse();
    let pending = fetch_active_pending_drafts(&state.db, &auth.user_id).await?;
    let quick_actions = build_actions_for_pending(&pending);

    Ok(Json(json!({
        "ok": true,
        "messages": logs,
        "has_more": has_more,
        "pending_drafts": pending,
        "quick_actions": quick_actions,
        "gemini_configured": state.config.gemini_api_key.is_some(),
    })))
}
