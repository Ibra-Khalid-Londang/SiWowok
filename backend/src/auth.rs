use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts, State},
    http::{header, request::Parts},
    Json,
};
use chrono::{Duration, Utc};
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::{rngs::OsRng, Rng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::User,
    security::ct_eq,
    AppState,
};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String, // user_id
    pub phone: String,
    pub exp: usize,
    pub iat: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: String,
}

#[async_trait]
impl<S> FromRequestParts<S> for AuthUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("Header Authorization tidak ditemukan".into()))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("Format token harus Bearer <token>".into()))?;

        let decoded = decode::<Claims>(
            token,
            &DecodingKey::from_secret(app_state.config.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| AppError::Unauthorized("Token sesi tidak valid atau sudah kedaluwarsa".into()))?;

        Ok(AuthUser {
            user_id: decoded.claims.sub,
        })
    }
}

/// Normalisasi nomor WA Indonesia (misal "0812-3456-789" atau "+62812..." -> "628123456789")
pub fn normalize_phone(raw: &str) -> AppResult<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 9 || digits.len() > 16 {
        return Err(AppError::BadRequest(
            "Nomor WhatsApp tidak valid (harus 9-16 digit angka)".into(),
        ));
    }

    let normalized = if let Some(rest) = digits.strip_prefix("08") {
        format!("628{}", rest)
    } else if let Some(rest) = digits.strip_prefix('0') {
        format!("62{}", rest)
    } else if digits.starts_with('8') {
        format!("62{}", digits)
    } else {
        digits
    };

    Ok(normalized)
}

/// Hash OTP dengan HMAC-SHA256 menggunakan secret server (`jwt_secret`)
/// sehingga meskipun file SQLite bocor, kode 6 digit tidak bisa di-crack dengan Hashcat!
fn hash_otp(secret: &str, phone: &str, code: &str) -> String {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC menerima panjang key berapa pun");
    mac.update(format!("wowok-otp:{}:{}", phone, code).as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

#[derive(Debug, Deserialize)]
pub struct RequestOtpPayload {
    pub phone_number: String,
}

#[derive(Debug, Deserialize)]
pub struct VerifyOtpPayload {
    pub phone_number: String,
    pub otp_code: String,
    pub name: Option<String>,
}

/// POST /api/auth/request-otp
pub async fn request_otp(
    State(state): State<AppState>,
    Json(payload): Json<RequestOtpPayload>,
) -> AppResult<Json<Value>> {
    let phone = normalize_phone(&payload.phone_number)?;
    let otp_code = format!("{:06}", OsRng.gen_range(0..1_000_000));
    let code_hash = hash_otp(&state.config.jwt_secret, &phone, &otp_code);

    let now = Utc::now();
    let expires_at = (now + Duration::minutes(5)).to_rfc3339();
    let now_str = now.to_rfc3339();
    let otp_id = Uuid::now_v7().to_string();

    // Tandai OTP sebelumnya untuk nomor ini sebagai sudah tidak berlaku
    sqlx::query("UPDATE otp_codes SET used = 1 WHERE phone_number = ? AND used = 0")
        .bind(&phone)
        .execute(&state.db)
        .await?;

    sqlx::query(
        "INSERT INTO otp_codes (id, phone_number, code_hash, attempts, expires_at, used, created_at)
         VALUES (?, ?, ?, 0, ?, 0, ?)",
    )
    .bind(&otp_id)
    .bind(&phone)
    .bind(&code_hash)
    .bind(&expires_at)
    .bind(&now_str)
    .execute(&state.db)
    .await?;

    tracing::info!(
        "🔑 [WOWOK OTP] Nomor WA: {} | Kode OTP: {} (berlaku 5 menit)",
        phone,
        otp_code
    );

    // Kirim kode OTP langsung ke WhatsApp pengguna lewat WA Bridge lokal jika sedang aktif!
    let wa_sent = crate::whatsapp::try_send_via_local_bridge(
        &state,
        &phone,
        &format!(
            "🔑 *Kode Login Dompet Wowok*\n\nKode OTP kamu adalah: *{}*\n_(Berlaku 5 menit. Jangan kasih tahu siapa-siapa ya Bosku!)_",
            otp_code
        ),
    )
    .await;

    let mut resp = json!({
        "ok": true,
        "phone_number": phone,
        "wa_delivered": wa_sent,
        "expires_in_seconds": 300,
        "message": if wa_sent {
            "Kode OTP sudah dikirim langsung ke chat WhatsApp kamu!"
        } else {
            "Kode OTP telah dibuat! Silakan cek WhatsApp kamu (atau kode dev di bawah)."
        }
    });

    if state.config.dev_expose_otp {
        resp["dev_otp_code"] = json!(otp_code);
    }

    Ok(Json(resp))
}

/// Siapkan akun baru beserta Dompet Bawaan (Tunai, Bank, E-Wallet) & Kategori Pintar
pub async fn ensure_user_with_defaults(
    pool: &sqlx::SqlitePool,
    phone: &str,
    name_opt: Option<&str>,
) -> AppResult<User> {
    if let Some(existing) = sqlx::query_as::<_, User>("SELECT * FROM users WHERE phone_number = ?")
        .bind(phone)
        .fetch_optional(pool)
        .await?
    {
        return Ok(existing);
    }

    let mut tx = pool.begin().await?;
    let now = Utc::now().to_rfc3339();
    let user_id = Uuid::now_v7().to_string();
    let cash_wallet_id = Uuid::now_v7().to_string();
    let bank_wallet_id = Uuid::now_v7().to_string();
    let ewallet_id = Uuid::now_v7().to_string();

    let display_name = name_opt
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Bosku");

    sqlx::query(
        "INSERT INTO users (id, phone_number, name, default_wallet_id, created_at, updated_at)
         VALUES (?, ?, ?, NULL, ?, ?)",
    )
    .bind(&user_id)
    .bind(phone)
    .bind(display_name)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let default_wallets = [
        (&cash_wallet_id, "Tunai", "CASH", "wallet", "#10b981"),
        (&bank_wallet_id, "Rekening BCA", "BANK", "landmark", "#3b82f6"),
        (&ewallet_id, "ShopeePay / GoPay", "EWALLET", "smartphone", "#f97316"),
    ];

    for (wid, wname, wtype, icon, color) in default_wallets {
        sqlx::query(
            "INSERT INTO wallets (id, user_id, name, wallet_type, balance, icon, color, created_at, updated_at)
             VALUES (?, ?, ?, ?, 0, ?, ?, ?, ?)",
        )
        .bind(wid)
        .bind(&user_id)
        .bind(wname)
        .bind(wtype)
        .bind(icon)
        .bind(color)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE users SET default_wallet_id = ? WHERE id = ?")
        .bind(&cash_wallet_id)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;

    let default_categories = [
        ("Makan & Jajan", "EXPENSE", "utensils", "#ef4444"),
        ("Belanja Online", "EXPENSE", "shopping-bag", "#ec4899"),
        ("Kebutuhan Harian", "EXPENSE", "shopping-cart", "#f59e0b"),
        ("Transportasi & Bensin", "EXPENSE", "car", "#06b6d4"),
        ("Tagihan & Kuota", "EXPENSE", "zap", "#8b5cf6"),
        ("Hiburan & Nongkrong", "EXPENSE", "coffee", "#14b8a6"),
        ("Lainnya", "EXPENSE", "more-horizontal", "#64748b"),
        ("Gaji & Penghasilan", "INCOME", "briefcase", "#10b981"),
        ("Bonus & Kiriman", "INCOME", "gift", "#22c55e"),
    ];

    for (cname, kind, icon, color) in default_categories {
        sqlx::query(
            "INSERT INTO categories (id, user_id, name, kind, icon, color, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::now_v7().to_string())
        .bind(&user_id)
        .bind(cname)
        .bind(kind)
        .bind(icon)
        .bind(color)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&user_id)
        .fetch_one(pool)
        .await?;

    Ok(user)
}

/// POST /api/auth/verify-otp
pub async fn verify_otp(
    State(state): State<AppState>,
    Json(payload): Json<VerifyOtpPayload>,
) -> AppResult<Json<Value>> {
    let phone = normalize_phone(&payload.phone_number)?;
    let code = payload.otp_code.trim();

    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest("Kode OTP harus 6 digit angka".into()));
    }

    let row: Option<(String, String, i64, String)> = sqlx::query_as(
        "SELECT id, code_hash, attempts, expires_at
         FROM otp_codes
         WHERE phone_number = ? AND used = 0
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(&phone)
    .fetch_optional(&state.db)
    .await?;

    let (otp_id, saved_hash, attempts, expires_at) = row.ok_or_else(|| {
        AppError::Unauthorized("Kode OTP tidak ditemukan atau sudah dipakai, minta OTP baru ya!".into())
    })?;

    if attempts >= 5 {
        sqlx::query("UPDATE otp_codes SET used = 1 WHERE id = ?")
            .bind(&otp_id)
            .execute(&state.db)
            .await?;
        return Err(AppError::Unauthorized(
            "Terlalu banyak percobaan salah. Silakan minta kode OTP baru.".into(),
        ));
    }

    let expires_dt = chrono::DateTime::parse_from_rfc3339(&expires_at)
        .map_err(|_| AppError::Internal("Format waktu OTP tidak valid".into()))?;
    if Utc::now() > expires_dt.with_timezone(&Utc) {
        sqlx::query("UPDATE otp_codes SET used = 1 WHERE id = ?")
            .bind(&otp_id)
            .execute(&state.db)
            .await?;
        return Err(AppError::Unauthorized(
            "Kode OTP sudah kedaluwarsa (lewat 5 menit). Minta OTP baru yuk!".into(),
        ));
    }

    let expected_hash = hash_otp(&state.config.jwt_secret, &phone, code);
    if !ct_eq(&expected_hash, &saved_hash) {
        sqlx::query("UPDATE otp_codes SET attempts = attempts + 1 WHERE id = ?")
            .bind(&otp_id)
            .execute(&state.db)
            .await?;
        return Err(AppError::Unauthorized("Kode OTP salah, coba cek lagi ya!".into()));
    }

    sqlx::query("UPDATE otp_codes SET used = 1 WHERE id = ?")
        .bind(&otp_id)
        .execute(&state.db)
        .await?;

    let user = ensure_user_with_defaults(&state.db, &phone, payload.name.as_deref()).await?;

    let now_ts = Utc::now().timestamp() as usize;
    let exp_ts = (Utc::now() + Duration::days(30)).timestamp() as usize;

    let claims = Claims {
        sub: user.id.clone(),
        phone: user.phone_number.clone(),
        iat: now_ts,
        exp: exp_ts,
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(state.config.jwt_secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("Gagal membuat token JWT: {}", e)))?;

    Ok(Json(json!({
        "ok": true,
        "token": token,
        "user": user,
    })))
}

/// GET /api/auth/me
pub async fn get_me(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Value>> {
    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&auth.user_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Pengguna tidak ditemukan".into()))?;

    Ok(Json(json!({
        "ok": true,
        "user": user,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfilePayload {
    pub name: Option<String>,
    pub default_wallet_id: Option<String>,
    pub avatar_url: Option<String>,
}

/// PATCH /api/auth/profile
pub async fn update_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpdateProfilePayload>,
) -> AppResult<Json<Value>> {
    let now = Utc::now().to_rfc3339();

    if let Some(ref wid) = payload.default_wallet_id {
        let exists: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM wallets WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
        )
        .bind(wid)
        .bind(&auth.user_id)
        .fetch_optional(&state.db)
        .await?;
        if exists.is_none() {
            return Err(AppError::BadRequest("Dompet default tidak ditemukan".into()));
        }
        sqlx::query("UPDATE users SET default_wallet_id = ?, updated_at = ? WHERE id = ?")
            .bind(wid)
            .bind(&now)
            .bind(&auth.user_id)
            .execute(&state.db)
            .await?;
    }

    if let Some(ref name) = payload.name {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            sqlx::query("UPDATE users SET name = ?, updated_at = ? WHERE id = ?")
                .bind(trimmed)
                .bind(&now)
                .bind(&auth.user_id)
                .execute(&state.db)
                .await?;
        }
    }

    if let Some(ref avatar_url) = payload.avatar_url {
        let trimmed = avatar_url.trim();
        if trimmed.len() > 8_000_000 {
            return Err(AppError::BadRequest(
                "Ukuran foto profil maksimal 5 MB".into(),
            ));
        }
        let val: Option<&str> = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        sqlx::query("UPDATE users SET avatar_url = ?, updated_at = ? WHERE id = ?")
            .bind(val)
            .bind(&now)
            .bind(&auth.user_id)
            .execute(&state.db)
            .await?;
    }

    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&auth.user_id)
        .fetch_one(&state.db)
        .await?;

    Ok(Json(json!({
        "ok": true,
        "user": user,
    })))
}
