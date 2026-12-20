use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{ensure_user_with_defaults, normalize_phone},
    chat::{execute_pending_confirmation, process_wowok_turn, QuickActionButton},
    error::{AppError, AppResult},
    security::ct_eq,
    wowok_ai::ConfirmMode,
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct WebhookVerifyQuery {
    #[serde(rename = "hub.mode")]
    pub mode: Option<String>,
    #[serde(rename = "hub.verify_token")]
    pub verify_token: Option<String>,
    #[serde(rename = "hub.challenge")]
    pub challenge: Option<String>,
}

/// GET /api/webhook/whatsapp
/// Endpoint resmi verifikasi Webhook Meta WhatsApp Business Cloud API
pub async fn verify_whatsapp_webhook(
    State(state): State<AppState>,
    Query(q): Query<WebhookVerifyQuery>,
) -> impl IntoResponse {
    if q.mode.as_deref() == Some("subscribe")
        && q.verify_token
            .as_deref()
            .map(|t| ct_eq(t, &state.config.wa_verify_token))
            .unwrap_or(false)
    {
        let challenge = q.challenge.unwrap_or_default();
        tracing::info!("✅ Meta WhatsApp Webhook berhasil diverifikasi!");
        (StatusCode::OK, challenge)
    } else {
        (StatusCode::FORBIDDEN, "Token verifikasi tidak cocok".to_string())
    }
}

/// POST /api/webhook/whatsapp
/// Menerima pesan teks, klik tombol interaktif konfirmasi, dan foto struk (zero-retention) dari WhatsApp Resmi!
pub async fn receive_whatsapp_webhook(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> AppResult<Json<Value>> {
    let entries = payload
        .get("entry")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    for entry in entries {
        let changes = entry
            .get("changes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        for change in changes {
            let value = &change["value"];
            let profile_name = value["contacts"][0]["profile"]["name"].as_str();
            let messages = value
                .get("messages")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            for msg in messages {
                let Some(raw_from) = msg.get("from").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Ok(phone) = normalize_phone(raw_from) else {
                    continue;
                };

                // Otomatis hubungkan nomor pengirim WA ke akun pengguna Wowok
                let user = ensure_user_with_defaults(&state.db, &phone, profile_name).await?;
                let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("text");

                let turn_res = match msg_type {
                    "interactive" => {
                        // Klik tombol interaktif WA ([Ya, Catat Wok], [Catat Semua], [Gak Jadi])
                        let btn_id = msg["interactive"]["button_reply"]["id"]
                            .as_str()
                            .unwrap_or("CONFIRM_LATEST");
                        let mode = match btn_id {
                            "CONFIRM_ALL" => ConfirmMode::ConfirmAll,
                            "CANCEL_LATEST" => ConfirmMode::CancelLatest,
                            "CANCEL_OLDER" => ConfirmMode::CancelOlder,
                            "CANCEL_ALL" => ConfirmMode::CancelAll,
                            _ => ConfirmMode::ConfirmLatest,
                        };
                        Some(execute_pending_confirmation(&state, &user.id, "WA", mode).await?)
                    }
                    "image" => {
                        // Foto struk dikirim via WA -> unduh ke RAM, ekstrak dengan Gemini Vision, langsung hapus dari RAM!
                        let media_id = msg["image"]["id"].as_str().unwrap_or("");
                        let caption = msg["image"]["caption"].as_str().unwrap_or("");
                        if let Some((img_bytes, mime)) =
                            download_wa_media_ephemeral(&state, media_id).await
                        {
                            let res = process_wowok_turn(
                                &state,
                                &user.id,
                                "WA",
                                caption,
                                Some((&img_bytes, &mime)),
                            )
                            .await?;
                            drop(img_bytes); // Langsung hapus foto struk dari memori!
                            Some(res)
                        } else {
                            Some(
                                process_wowok_turn(&state, &user.id, "WA", caption, None).await?,
                            )
                        }
                    }
                    "text" => {
                        let body_text = msg["text"]["body"].as_str().unwrap_or("");
                        if !body_text.trim().is_empty() {
                            Some(
                                process_wowok_turn(&state, &user.id, "WA", body_text, None).await?,
                            )
                        } else {
                            None
                        }
                    }
                    _ => None,
                };

                if let Some(chat_res) = turn_res {
                    send_whatsapp_reply(&state, &phone, &chat_res.reply, &chat_res.quick_actions)
                        .await;
                }
            }
        }
    }

    Ok(Json(json!({ "status": "EVENT_RECEIVED" })))
}

/// Unduh media gambar dari Meta Graph API langsung ke RAM tanpa pernah menyentuh disk
async fn download_wa_media_ephemeral(
    state: &AppState,
    media_id: &str,
) -> Option<(Vec<u8>, String)> {
    let token = state.config.wa_access_token.as_ref()?;
    if media_id.is_empty() {
        return None;
    }

    let client = reqwest::Client::new();
    let meta_url = format!("https://graph.facebook.com/v21.0/{}", media_id);
    let info: Value = client
        .get(&meta_url)
        .bearer_auth(token)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;

    let download_url = info.get("url")?.as_str()?;
    let mime_type = info
        .get("mime_type")
        .and_then(|m| m.as_str())
        .unwrap_or("image/jpeg")
        .to_string();

    let bytes = client
        .get(download_url)
        .bearer_auth(token)
        .send()
        .await
        .ok()?
        .bytes()
        .await
        .ok()?;

    Some((bytes.to_vec(), mime_type))
}

/// Kirim balasan teks atau Tombol Interaktif Resmi WhatsApp Cloud API (maks 3 tombol di WA)
async fn send_whatsapp_reply(
    state: &AppState,
    to_phone: &str,
    reply_text: &str,
    actions: &[QuickActionButton],
) {
    let (Some(token), Some(phone_id)) = (
        state.config.wa_access_token.as_ref(),
        state.config.wa_phone_number_id.as_ref(),
    ) else {
        tracing::info!(
            "📱 [SIMULASI BALASAN WA ke {}]: {}",
            to_phone,
            reply_text.replace('\n', " ")
        );
        return;
    };

    let url = format!("https://graph.facebook.com/v21.0/{}/messages", phone_id);
    let clean_text = reply_text.replace("**", "*"); // Format tebal WhatsApp memakai 1 bintang *teks*

    let body = if actions.is_empty() {
        json!({
            "messaging_product": "whatsapp",
            "to": to_phone,
            "type": "text",
            "text": { "body": clean_text }
        })
    } else {
        let buttons: Vec<Value> = actions
            .iter()
            .take(3)
            .map(|a| {
                // Batas judul tombol WA Cloud API adalah 20 karakter
                let short_title: String = a.label.chars().take(20).collect();
                json!({
                    "type": "reply",
                    "reply": {
                        "id": a.id,
                        "title": short_title
                    }
                })
            })
            .collect();

        json!({
            "messaging_product": "whatsapp",
            "to": to_phone,
            "type": "interactive",
            "interactive": {
                "type": "button",
                "body": { "text": clean_text },
                "action": { "buttons": buttons }
            }
        })
    };

    let client = reqwest::Client::new();
    if let Err(err) = client.post(&url).bearer_auth(token).json(&body).send().await {
        tracing::error!("Gagal mengirim pesan ke WhatsApp Cloud API: {}", err);
    }
}

// =====================================================================
// JEMBATAN WHATSAPP QR / PAIRING CODE LOKAL (TANPA META DEVELOPER!)
// =====================================================================

#[derive(Debug, Deserialize)]
pub struct LocalBridgeIncomingPayload {
    pub from_phone: String,
    pub push_name: Option<String>,
    pub text: Option<String>,
    pub image_base64: Option<String>,
    pub image_mime: Option<String>,
}

/// Format teks balasan WhatsApp agar enak dibaca & mudah dibalas dengan angka/kata singkat
fn format_wa_bridge_reply(reply_text: &str, actions: &[QuickActionButton]) -> String {
    let mut wa_text = reply_text.replace("**", "*");

    if actions.len() > 1 {
        // Jika ada banyak pilihan (misal draft bertumpuk: Catat Semua / Catat Baru / Batal Lama)
        let has_stacked = actions.iter().any(|a| a.id == "CONFIRM_ALL");
        if has_stacked {
            wa_text.push_str(
                "\n\n👉 *Cara balas cepat:*\n• Ketik *Catat Semua* (simpan semua antrean)\n• Ketik *Ya* (simpan yang barusan aja)\n• Ketik *Batalin yang Lama* (buang antrean lama)\n• Ketik *Batal* (gak jadi yang barusan)",
            );
        }
    }

    wa_text
}

/// POST /api/wa-bridge/incoming
/// Dipanggil oleh proses `wa-bridge` (Baileys) setiap kali ada pesan/foto struk masuk ke nomor bot Wowok (6285922550014)
pub async fn receive_local_bridge_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LocalBridgeIncomingPayload>,
) -> AppResult<Json<Value>> {
    let secret = headers
        .get("x-wowok-bridge-secret")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if !ct_eq(secret, &state.config.wa_bridge_secret) {
        return Err(AppError::Unauthorized(
            "Bridge secret tidak cocok".to_string(),
        ));
    }

    let phone = normalize_phone(&payload.from_phone)?;
    let user =
        ensure_user_with_defaults(&state.db, &phone, payload.push_name.as_deref()).await?;

    let text = payload.text.unwrap_or_default();

    let chat_res = if let Some(b64) = payload.image_base64 {
        let mime = payload
            .image_mime
            .unwrap_or_else(|| "image/jpeg".to_string());
        let img_bytes = BASE64
            .decode(b64.trim())
            .map_err(|_| AppError::BadRequest("Base64 foto struk tidak valid".into()))?;

        // Proses foto struk murni di RAM & langsung hapus seketika (Zero-Retention)!
        let res =
            process_wowok_turn(&state, &user.id, "WA", &text, Some((&img_bytes, &mime))).await?;
        drop(img_bytes);
        res
    } else {
        if text.trim().is_empty() {
            return Ok(Json(json!({ "ok": true, "skip": true })));
        }
        process_wowok_turn(&state, &user.id, "WA", &text, None).await?
    };

    let formatted_reply = format_wa_bridge_reply(&chat_res.reply, &chat_res.quick_actions);

    Ok(Json(json!({
        "ok": true,
        "reply": formatted_reply,
        "quick_actions": chat_res.quick_actions,
    })))
}

/// Mengirim pesan keluar (misal Kode OTP Login Web) lewat WA Bridge lokal jika sedang terhubung
pub async fn try_send_via_local_bridge(state: &AppState, to_phone: &str, text: &str) -> bool {
    let url = format!("{}/send", state.config.wa_bridge_url.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build();

    let Ok(client) = client else {
        return false;
    };

    let resp = client
        .post(&url)
        .header("x-wowok-bridge-secret", &state.config.wa_bridge_secret)
        .json(&json!({
            "to": to_phone,
            "text": text
        }))
        .send()
        .await;

    matches!(resp, Ok(r) if r.status().is_success())
}
