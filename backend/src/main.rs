mod auth;
mod categories;
mod chat;
mod config;
mod db;
mod error;
mod models;
mod ota;
mod reports;
mod security;
mod sync;
mod transactions;
mod wallets;
mod whatsapp;
mod wowok_ai;

#[cfg(test)]
mod tests;

use axum::{
    http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, ORIGIN},
    middleware,
    routing::{get, patch, post},
    Json, Router,
};
use config::AppConfig;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::net::SocketAddr;
use tower_http::{
    cors::{Any, CorsLayer},
    limit::RequestBodyLimitLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: AppConfig,
}

async fn health_check() -> Json<Value> {
    Json(json!({
        "ok": true,
        "app": "Wowok Core Server (Rust)",
        "phase": "SDLC Phase 1 - Core Ledger & Offline Sync Ready",
        "status": "healthy"
    }))
}

pub fn build_router(state: AppState, rate_limiter: security::RateLimiter) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers([AUTHORIZATION, CONTENT_TYPE, ACCEPT, ORIGIN]);

    Router::new()
        .route("/api/health", get(health_check))
        .route("/api/app/version", get(reports::get_app_version))
        .route("/api/app/ota/manifest", get(ota::get_ota_manifest))
        .route("/api/app/ota/bundle.zip", get(ota::download_ota_bundle))
        // Autentikasi Nomor WA + OTP
        .route("/api/auth/request-otp", post(auth::request_otp))
        .route("/api/auth/verify-otp", post(auth::verify_otp))
        .route("/api/auth/me", get(auth::get_me))
        .route("/api/auth/profile", patch(auth::update_profile))
        // Multi-Dompet
        .route(
            "/api/wallets",
            get(wallets::list_wallets).post(wallets::create_wallet),
        )
        .route(
            "/api/wallets/:id",
            patch(wallets::update_wallet).delete(wallets::delete_wallet),
        )
        // Kategori Pintar
        .route(
            "/api/categories",
            get(categories::list_categories).post(categories::create_category),
        )
        .route(
            "/api/categories/:id",
            patch(categories::update_category).delete(categories::delete_category),
        )
        // Transaksi (Pengeluaran, Pemasukan, Transfer Antar Dompet)
        .route(
            "/api/transactions",
            get(transactions::list_transactions).post(transactions::create_transaction),
        )
        .route(
            "/api/transactions/:id",
            patch(transactions::update_transaction).delete(transactions::delete_transaction),
        )
        // Dashboard, Analitik, Ekspor CSV & Sinkronisasi Offline-First
        .route("/api/dashboard/summary", get(transactions::dashboard_summary))
        .route("/api/reports/analytics", get(reports::get_analytics))
        .route("/api/reports/export.csv", get(reports::export_csv))
        .route("/api/sync", post(sync::sync_offline_data))
        .route("/api/sync/version", get(sync::sync_version))
        // Otak AI Chatbot Wowok (Teks Multi-Item, Konfirmasi Draft Bertumpuk, Audit, & Foto Struk Zero-Retention)
        .route("/api/chat/history", get(chat::get_chat_history))
        .route("/api/chat/message", post(chat::send_chat_message))
        .route("/api/chat/confirm", post(chat::confirm_pending_action))
        .route("/api/chat/receipt", post(chat::upload_receipt_ephemeral))
        // Webhook Resmi Meta WhatsApp Business Cloud API
        .route(
            "/api/webhook/whatsapp",
            get(whatsapp::verify_whatsapp_webhook).post(whatsapp::receive_whatsapp_webhook),
        )
        // Endpoint Jembatan WhatsApp QR Lokal (Tanpa Meta Developer)
        .route(
            "/api/wa-bridge/incoming",
            post(whatsapp::receive_local_bridge_message),
        )
        // Sajikan Aplikasi Web PWA Offline-First langsung dari 1 binary Rust!
        .fallback_service(
            ServeDir::new("frontend/dist")
                .not_found_service(ServeFile::new("frontend/dist/index.html")),
        )
        // Batas ukuran upload 12MB (untuk foto struk sekali baca langsung hapus)
        .layer(RequestBodyLimitLayer::new(12 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(
            rate_limiter,
            security::rate_limit_middleware,
        ))
        .layer(middleware::from_fn(security::security_headers_middleware))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "wowok_backend=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env();
    if config.jwt_secret.to_lowercase().contains("dev") || config.jwt_secret.len() < 24 {
        tracing::warn!(
            "⚠️ [KEAMANAN] JWT_SECRET masih memakai nilai dev/pendek. Wajib diganti dengan string acak kuat sebelum deploy ke publik!"
        );
    }
    let db = db::init_db(&config.database_url)
        .await
        .expect("Gagal menginisialisasi database SQLite Wowok");

    tracing::info!("✅ Database SQLite (WAL Mode) siap digunakan!");

    let _ = tokio::task::spawn_blocking(ota::warm_ota_bundle).await;

    let rate_limiter = security::RateLimiter::new();
    let state = AppState {
        db,
        config: config.clone(),
    };

    let app = build_router(state, rate_limiter);

    let addr: SocketAddr = format!("{}:{}", config.host, config.port)
        .parse()
        .expect("Format HOST:PORT tidak valid");

    tracing::info!("🚀 Server Wowok berjalan di http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Gagal membuka port server");

    axum::serve(listener, app)
        .await
        .expect("Server Wowok berhenti secara tidak terduga");
}
