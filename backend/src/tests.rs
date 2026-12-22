use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::{str::FromStr, time::Duration};
use tower::ServiceExt;

use crate::{
    auth::normalize_phone,
    build_router,
    config::AppConfig,
    reports::{
        compare_semver, compute_savings_rate, escape_csv_cell, format_apk_size_mb,
        is_newer_version, parse_release_highlights,
    },
    security::{ct_eq, RateLimiter},
    AppState,
};

async fn setup_test_app() -> Router {
    let connect_options = SqliteConnectOptions::from_str("sqlite::memory:")
        .expect("valid sqlite memory URL")
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(connect_options)
        .await
        .expect("create in-memory sqlite pool");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run migrations");

    let config = AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        database_url: "sqlite::memory:".into(),
        jwt_secret: "test-secret-key-at-least-32-chars-long-2026".into(),
        dev_expose_otp: true,
        gemini_api_key: None,
        wa_verify_token: "test-verify".into(),
        wa_access_token: None,
        wa_phone_number_id: None,
        // Port tak aktif agar OTP test tidak pernah mengirim pesan keluar
        wa_bridge_url: "http://127.0.0.1:9".into(),
        wa_bridge_secret: "test-bridge-secret".into(),
    };

    let state = AppState { db: pool, config };
    build_router(state, RateLimiter::new())
}

async fn send_request(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {}", tok));
    }

    let req = if let Some(json_body) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json_body.to_string()))
            .expect("build json request")
    } else {
        builder.body(Body::empty()).expect("build empty request")
    };

    let resp = app.clone().oneshot(req).await.expect("dispatch request");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes();
    let text = String::from_utf8_lossy(&bytes).to_string();
    (status, headers, text)
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, _, text) = send_request(app, method, uri, token, body).await;
    let parsed: Value = serde_json::from_str(&text)
        .unwrap_or_else(|_| json!({ "raw": text }));
    (status, parsed)
}

async fn register_and_login(app: &Router, phone: &str, name: &str) -> (String, Value) {
    let (req_status, req_body) = send_json(
        app,
        Method::POST,
        "/api/auth/request-otp",
        None,
        Some(json!({ "phone_number": phone })),
    )
    .await;
    assert_eq!(req_status, StatusCode::OK, "request-otp failed: {}", req_body);
    let otp = req_body["dev_otp_code"]
        .as_str()
        .expect("dev_otp_code should be present in test config");

    let (ver_status, ver_body) = send_json(
        app,
        Method::POST,
        "/api/auth/verify-otp",
        None,
        Some(json!({ "phone_number": phone, "otp_code": otp, "name": name })),
    )
    .await;
    assert_eq!(ver_status, StatusCode::OK, "verify-otp failed: {}", ver_body);

    let token = ver_body["token"]
        .as_str()
        .expect("JWT token returned")
        .to_string();
    (token, ver_body["user"].clone())
}

#[tokio::test]
async fn health_check_and_owasp_security_headers() {
    let app = setup_test_app().await;
    let (status, headers, text) =
        send_request(&app, Method::GET, "/api/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        headers
            .get(header::X_FRAME_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        headers
            .get(header::REFERRER_POLICY)
            .and_then(|v| v.to_str().ok()),
        Some("no-referrer")
    );
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["status"], "healthy");
}

#[test]
fn phone_normalization_handles_indonesian_formats() {
    assert_eq!(normalize_phone("0812-3456-7890").unwrap(), "6281234567890");
    assert_eq!(normalize_phone("+62 813 9999 0000").unwrap(), "6281399990000");
    assert_eq!(normalize_phone("8123456789").unwrap(), "628123456789");
    assert_eq!(normalize_phone("6285100001111").unwrap(), "6285100001111");
    assert!(normalize_phone("1234").is_err());
    assert!(normalize_phone("abc-def").is_err());
}

#[tokio::test]
async fn auth_otp_registration_creates_starter_wallets_and_categories() {
    let app = setup_test_app().await;
    let (token, user) = register_and_login(&app, "081200000001", "Pengguna Uji").await;
    assert_eq!(user["phone_number"], "6281200000001");
    assert_eq!(user["name"], "Pengguna Uji");
    assert!(user["default_wallet_id"].is_string());

    let (w_status, w_body) =
        send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_status, StatusCode::OK);
    let wallets = w_body["wallets"].as_array().unwrap();
    assert_eq!(wallets.len(), 3, "starter account should have 3 wallets");
    assert_eq!(w_body["total_balance"], 0);

    let (c_status, c_body) =
        send_json(&app, Method::GET, "/api/categories", Some(&token), None).await;
    assert_eq!(c_status, StatusCode::OK);
    assert!(c_body["categories"].as_array().unwrap().len() >= 6);
}

#[tokio::test]
async fn auth_rejects_invalid_otp_and_forged_jwt() {
    let app = setup_test_app().await;
    let (req_status, _) = send_json(
        &app,
        Method::POST,
        "/api/auth/request-otp",
        None,
        Some(json!({ "phone_number": "081200000002" })),
    )
    .await;
    assert_eq!(req_status, StatusCode::OK);

    let (bad_otp_status, bad_otp_body) = send_json(
        &app,
        Method::POST,
        "/api/auth/verify-otp",
        None,
        Some(json!({ "phone_number": "081200000002", "otp_code": "000000" })),
    )
    .await;
    assert_ne!(bad_otp_status, StatusCode::OK);
    assert_eq!(bad_otp_body["ok"], false);

    let (no_auth, _) = send_json(&app, Method::GET, "/api/wallets", None, None).await;
    assert_eq!(no_auth, StatusCode::UNAUTHORIZED);

    let (bad_jwt, _) =
        send_json(&app, Method::GET, "/api/wallets", Some("forged.jwt.token"), None).await;
    assert_eq!(bad_jwt, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn auth_profile_update_persists_name_and_avatar() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000003", "Nama Awal").await;

    let (status, body) = send_json(
        &app,
        Method::PATCH,
        "/api/auth/profile",
        Some(&token),
        Some(json!({
            "name": "Nama Baru",
            "avatar_url": "data:image/png;base64,iVBORw0KGgo="
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "profile update failed: {}", body);
    assert_eq!(body["user"]["name"], "Nama Baru");

    let (me_status, me_body) =
        send_json(&app, Method::GET, "/api/auth/me", Some(&token), None).await;
    assert_eq!(me_status, StatusCode::OK);
    assert_eq!(me_body["user"]["name"], "Nama Baru");
    assert_eq!(
        me_body["user"]["avatar_url"],
        "data:image/png;base64,iVBORw0KGgo="
    );
}

#[tokio::test]
async fn wallet_crud_default_switch_and_soft_delete() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000004", "Dompet Uji").await;

    let (c_status, c_body) = send_json(
        &app,
        Method::POST,
        "/api/wallets",
        Some(&token),
        Some(json!({
            "name": "Bank Mandiri",
            "wallet_type": "BANK",
            "initial_balance": 2500000,
            "icon": "mandiri",
            "color": "#003D79",
            "set_as_default": true
        })),
    )
    .await;
    assert_eq!(c_status, StatusCode::OK, "create wallet failed: {}", c_body);
    let new_wallet_id = c_body["wallet"]["id"].as_str().unwrap().to_string();

    let (_, me_body) = send_json(&app, Method::GET, "/api/auth/me", Some(&token), None).await;
    assert_eq!(me_body["user"]["default_wallet_id"], new_wallet_id);

    let (u_status, u_body) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/wallets/{}", new_wallet_id),
        Some(&token),
        Some(json!({ "name": "Mandiri Payroll", "balance": 3000000 })),
    )
    .await;
    assert_eq!(u_status, StatusCode::OK);
    assert_eq!(u_body["wallet"]["name"], "Mandiri Payroll");
    assert_eq!(u_body["wallet"]["balance"], 3000000);

    let (d_status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/wallets/{}", new_wallet_id),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(d_status, StatusCode::OK);

    let (_, list_after) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(list_after["wallets"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn transaction_expense_income_and_atomic_transfer_balance_invariants() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000005", "Ledger Uji").await;

    let (_, w_body) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    let wallets = w_body["wallets"].as_array().unwrap();
    let w1 = wallets[0]["id"].as_str().unwrap().to_string();
    let w2 = wallets[1]["id"].as_str().unwrap().to_string();

    // Pemasukan Rp1.000.000 ke dompet 1
    let (s1, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "tx_type": "INCOME",
            "amount": 1000000,
            "description": "Pemasukan Bulanan",
            "tx_date": "2026-12-01T09:00:00Z"
        })),
    )
    .await;
    assert_eq!(s1, StatusCode::OK);

    // Pengeluaran Rp150.000 dari dompet 1
    let (s2, tx_exp) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "tx_type": "EXPENSE",
            "amount": 150000,
            "description": "Belanja Harian",
            "tx_date": "2026-12-05T12:00:00Z"
        })),
    )
    .await;
    assert_eq!(s2, StatusCode::OK);
    let exp_id = tx_exp["transaction"]["id"].as_str().unwrap().to_string();

    // Transfer atomik Rp300.000 dari dompet 1 ke dompet 2
    let (s3, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "target_wallet_id": w2,
            "tx_type": "TRANSFER",
            "amount": 300000,
            "description": "Pindah ke rekening",
            "tx_date": "2026-12-08T15:00:00Z"
        })),
    )
    .await;
    assert_eq!(s3, StatusCode::OK);

    // Cek invarian saldo: w1 = 550.000, w2 = 300.000, total = 850.000
    let (_, w_after) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_after["total_balance"], 850000);
    let bal1 = w_after["wallets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == w1)
        .unwrap()["balance"]
        .as_i64()
        .unwrap();
    let bal2 = w_after["wallets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == w2)
        .unwrap()["balance"]
        .as_i64()
        .unwrap();
    assert_eq!(bal1, 550000);
    assert_eq!(bal2, 300000);

    // Edit pengeluaran menjadi Rp200.000 -> total harus turun Rp50.000 ke 800.000
    let (s4, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/transactions/{}", exp_id),
        Some(&token),
        Some(json!({ "amount": 200000 })),
    )
    .await;
    assert_eq!(s4, StatusCode::OK);

    let (_, w_edited) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_edited["total_balance"], 800000);

    // Hapus pengeluaran -> saldo kembali Rp1.000.000
    let (s5, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/transactions/{}", exp_id),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(s5, StatusCode::OK);

    let (_, w_deleted) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_deleted["total_balance"], 1000000);
}

#[tokio::test]
async fn transaction_rejects_invalid_amounts_and_self_transfer() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000006", "Validasi Uji").await;

    let (_, w_body) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    let w1 = w_body["wallets"][0]["id"].as_str().unwrap().to_string();

    let (zero_status, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "tx_type": "EXPENSE",
            "amount": 0,
            "description": "Tidak valid"
        })),
    )
    .await;
    assert_eq!(zero_status, StatusCode::BAD_REQUEST);

    let (neg_status, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "tx_type": "INCOME",
            "amount": -5000,
            "description": "Negatif"
        })),
    )
    .await;
    assert_eq!(neg_status, StatusCode::BAD_REQUEST);

    let (self_tx, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "target_wallet_id": w1,
            "tx_type": "TRANSFER",
            "amount": 25000,
            "description": "Transfer ke diri sendiri"
        })),
    )
    .await;
    assert_eq!(self_tx, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn offline_sync_applies_create_update_delete_and_bumps_version() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000007", "Sync Uji").await;

    let (_, v_before) =
        send_json(&app, Method::GET, "/api/sync/version", Some(&token), None).await;
    let (_, w_body) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    let w1 = w_body["wallets"][0]["id"].as_str().unwrap().to_string();

    let tx_id = "offline-tx-001";
    let (sync_status, sync_body) = send_json(
        &app,
        Method::POST,
        "/api/sync",
        Some(&token),
        Some(json!({
            "last_synced_at": null,
            "mutations": [
                {
                    "action": "CREATE",
                    "op_id": "op-1",
                    "data": {
                        "id": tx_id,
                        "wallet_id": w1,
                        "tx_type": "INCOME",
                        "amount": 500000,
                        "description": "Catatan Offline"
                    }
                },
                {
                    "action": "UPDATE",
                    "op_id": "op-2",
                    "tx_id": tx_id,
                    "data": {
                        "amount": 600000
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(sync_status, StatusCode::OK, "sync failed: {}", sync_body);
    assert_eq!(sync_body["applied_ops"].as_array().unwrap().len(), 2);
    assert_eq!(sync_body["failed_ops"].as_array().unwrap().len(), 0);

    let (_, v_after) =
        send_json(&app, Method::GET, "/api/sync/version", Some(&token), None).await;
    assert_ne!(v_before["version"], v_after["version"]);

    let (_, w_after) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_after["total_balance"], 600000);

    let (del_status, del_body) = send_json(
        &app,
        Method::POST,
        "/api/sync",
        Some(&token),
        Some(json!({
            "mutations": [
                { "action": "DELETE", "op_id": "op-3", "tx_id": tx_id }
            ]
        })),
    )
    .await;
    assert_eq!(del_status, StatusCode::OK);
    assert_eq!(del_body["applied_ops"].as_array().unwrap().len(), 1);

    let (_, w_final) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_final["total_balance"], 0);
}

#[tokio::test]
async fn custom_category_crud_and_validation() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000008", "Kategori Uji").await;

    let (bad_kind, _) = send_json(
        &app,
        Method::POST,
        "/api/categories",
        Some(&token),
        Some(json!({ "name": "Aneh", "kind": "UNKNOWN" })),
    )
    .await;
    assert_eq!(bad_kind, StatusCode::BAD_REQUEST);

    let (c_status, c_body) = send_json(
        &app,
        Method::POST,
        "/api/categories",
        Some(&token),
        Some(json!({ "name": "Langganan Cloud", "kind": "EXPENSE", "color": "#2563EB" })),
    )
    .await;
    assert_eq!(c_status, StatusCode::OK);
    let cat_id = c_body["category"]["id"].as_str().unwrap().to_string();

    let (d_status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/categories/{}", cat_id),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(d_status, StatusCode::OK);
}

#[tokio::test]
async fn reports_analytics_computes_cashflow_categories_and_insights() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000009", "Analitik Uji").await;

    let (_, w_body) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    let w1 = w_body["wallets"][0]["id"].as_str().unwrap().to_string();
    let (_, c_body) = send_json(&app, Method::GET, "/api/categories", Some(&token), None).await;
    let exp_cat = c_body["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "EXPENSE")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "tx_type": "INCOME",
            "amount": 2000000,
            "description": "Pemasukan Proyek",
            "tx_date": "2026-12-02T09:00:00Z"
        })),
    )
    .await;

    send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "category_id": exp_cat,
            "tx_type": "EXPENSE",
            "amount": 500000,
            "description": "Kebutuhan Bulanan",
            "tx_date": "2026-12-10T10:00:00Z"
        })),
    )
    .await;

    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/reports/analytics?month=2026-12&trend_months=4",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "analytics failed: {}", body);
    assert_eq!(body["monthly_income"], 2000000);
    assert_eq!(body["monthly_expense"], 500000);
    assert_eq!(body["monthly_net"], 1500000);
    assert_eq!(body["total_balance"], 1500000);
    assert_eq!(body["savings_rate_pct"], 75.0);
    assert_eq!(body["monthly_trend"].as_array().unwrap().len(), 4);
    assert!(!body["insights"].as_array().unwrap().is_empty());

    let (bad_month, _) = send_json(
        &app,
        Method::GET,
        "/api/reports/analytics?month=invalid",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(bad_month, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reports_csv_export_includes_bom_and_neutralizes_formula_injection() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000010", "CSV Uji").await;

    let (_, w_body) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    let w1 = w_body["wallets"][0]["id"].as_str().unwrap().to_string();

    send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(&token),
        Some(json!({
            "wallet_id": w1,
            "tx_type": "EXPENSE",
            "amount": 10000,
            "description": "=CMD|' /C calc'!A0",
            "tx_date": "2026-12-12T10:00:00Z"
        })),
    )
    .await;

    let (status, headers, csv) = send_request(
        &app,
        Method::GET,
        "/api/reports/export.csv?month=2026-12",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .contains("text/csv"));
    assert!(csv.starts_with('\u{FEFF}'), "CSV must begin with UTF-8 BOM");
    assert!(
        csv.contains("'=CMD|' /C calc'!A0"),
        "formula injection must be neutralized with leading single quote: {}",
        csv
    );
}

#[test]
fn csv_escape_and_semver_and_savings_rate_helpers() {
    assert_eq!(escape_csv_cell("normal text"), "normal text");
    assert_eq!(escape_csv_cell("a,b"), "\"a,b\"");
    assert_eq!(escape_csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(escape_csv_cell("=SUM(A1:A2)"), "'=SUM(A1:A2)");
    assert_eq!(escape_csv_cell("+1+2"), "'+1+2");
    assert_eq!(escape_csv_cell("@cmd"), "'@cmd");

    assert_eq!(compare_semver("1.0.2", "v1.0.2"), std::cmp::Ordering::Equal);
    assert!(is_newer_version("1.0.2", "v1.0.3"));
    assert!(is_newer_version("1.0.9", "1.1.0"));
    assert!(!is_newer_version("1.0.3", "1.0.2"));
    assert!(!is_newer_version("2.0.0", "1.9.9"));

    assert_eq!(compute_savings_rate(0, 0), 0.0);
    assert_eq!(compute_savings_rate(0, 50000), -100.0);
    assert_eq!(compute_savings_rate(1000000, 250000), 75.0);
}

#[tokio::test]
async fn security_constant_time_eq_and_rate_limiter_enforces_429() {
    assert!(ct_eq("siwowok-secret", "siwowok-secret"));
    assert!(!ct_eq("siwowok-secret", "siwowok-secrex"));
    assert!(!ct_eq("short", "longer-string"));

    let limiter = RateLimiter::new();
    for _ in 0..3 {
        assert!(limiter.allow("otp:1.2.3.4".into(), 3, Duration::from_secs(60)));
    }
    assert!(!limiter.allow("otp:1.2.3.4".into(), 3, Duration::from_secs(60)));

    let app = setup_test_app().await;
    for i in 0..5 {
        let (st, _) = send_json(
            &app,
            Method::POST,
            "/api/auth/request-otp",
            None,
            Some(json!({ "phone_number": format!("08129999000{}", i) })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let (limited_status, limited_body) = send_json(
        &app,
        Method::POST,
        "/api/auth/request-otp",
        None,
        Some(json!({ "phone_number": "081299990099" })),
    )
    .await;
    assert_eq!(limited_status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited_body["code"], "RATE_LIMITED");
}

#[tokio::test]
async fn sql_injection_payloads_remain_harmless() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000011", "Sec Uji").await;

    let payload = "' OR 1=1; DROP TABLE transactions; --";
    let (w_status, _) = send_json(
        &app,
        Method::POST,
        "/api/wallets",
        Some(&token),
        Some(json!({ "name": payload, "wallet_type": "CASH", "initial_balance": 50000 })),
    )
    .await;
    assert_eq!(w_status, StatusCode::OK);

    let (search_status, search_body) = send_json(
        &app,
        Method::GET,
        "/api/transactions?search=%27%20OR%201%3D1%20--",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(search_status, StatusCode::OK);
    assert_eq!(search_body["count"], 0);

    // Pastikan tabel tetap utuh dan saldo terbaca normal
    let (w_check, w_body) = send_json(&app, Method::GET, "/api/wallets", Some(&token), None).await;
    assert_eq!(w_check, StatusCode::OK);
    assert_eq!(w_body["total_balance"], 50000);
}

#[tokio::test]
async fn cors_preflight_allows_tauri_origin_and_authorization_header() {
    let app = setup_test_app().await;
    let req = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/sync")
        .header("Origin", "http://tauri.localhost")
        .header("Access-Control-Request-Method", "POST")
        .header("Access-Control-Request-Headers", "authorization, content-type")
        .body(Body::empty())
        .expect("build cors preflight request");

    let resp = app.clone().oneshot(req).await.expect("dispatch preflight");
    assert_eq!(resp.status(), StatusCode::OK);

    let acao = resp
        .headers()
        .get("access-control-allow-origin")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(acao, "*");

    let acah = resp
        .headers()
        .get("access-control-allow-headers")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    assert!(
        acah.contains("authorization"),
        "expected authorization in access-control-allow-headers, got: {}",
        acah
    );
    assert!(
        acah.contains("content-type"),
        "expected content-type in access-control-allow-headers, got: {}",
        acah
    );
}

#[tokio::test]
async fn affirmative_without_pending_draft_does_not_return_confirm_error() {
    let app = setup_test_app().await;
    let (token, _) = register_and_login(&app, "081200000022", "Uji AI").await;

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/chat/message",
        Some(&token),
        Some(json!({ "message": "Ya" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "chat failed: {}", body);
    let reply = body["result"]["reply"].as_str().unwrap_or("");
    assert!(
        !reply.contains("Belum ada catatan yang lagi nunggu dikonfirmasi"),
        "should not hijack conversational Ya when no pending draft exists, got: {}",
        reply
    );
}

#[test]
fn version_metadata_helpers_format_size_and_parse_highlights() {
    assert_eq!(format_apk_size_mb(6_340_000), "6.0 MB");
    assert_eq!(format_apk_size_mb(50_000), "< 0.1 MB");
    assert_eq!(format_apk_size_mb(6_815_744), "6.5 MB");

    let notes = "## SiWowok v1.0.9\n- AI Wowok paham **BSI**, `yas`, dan anti-duplikasi\n* Ultra Hyper Liquid Glass UI\n• Notifikasi pembaruan wajib\n- Item keempat\n- Item kelima";
    let parsed = parse_release_highlights(notes);
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed[0], "AI Wowok paham BSI, yas, dan anti-duplikasi");
    assert_eq!(parsed[1], "Ultra Hyper Liquid Glass UI");
    assert_eq!(parsed[2], "Notifikasi pembaruan wajib");

    let fallback = parse_release_highlights("");
    assert!(!fallback.is_empty());
}

#[tokio::test]
async fn app_version_endpoint_accepts_fresh_1_and_true() {
    let app = setup_test_app().await;
    for uri in ["/api/app/version?fresh=1", "/api/app/version?fresh=true", "/api/app/version"] {
        let (st, body) = send_json(&app, Method::GET, uri, None, None).await;
        assert_eq!(st, StatusCode::OK, "uri {} returned {}", uri, st);
        assert_eq!(body["ok"], true);
        assert!(body["highlights"].is_array());
        assert!(body.get("ota").is_some(), "expected ota field in /api/app/version");
    }
}

#[test]
fn ota_bundle_builder_is_deterministic_and_excludes_sourcemaps() {
    use crate::ota::{build_ota_bundle_from_dir, format_ota_size};
    use sha2::{Digest, Sha256};

    assert_eq!(format_ota_size(512), "512 B");
    assert_eq!(format_ota_size(156_000), "152 KB");
    assert_eq!(format_ota_size(1_572_864), "1.5 MB");

    let unique = format!("siwowok_ota_test_{}", uuid::Uuid::now_v7());
    let temp_dir = std::env::temp_dir().join(unique);
    let assets_dir = temp_dir.join("assets");
    std::fs::create_dir_all(&assets_dir).expect("create temp dist/assets");

    // Tanpa index.html harus return Err
    assert!(build_ota_bundle_from_dir(&temp_dir, "1.0.12").is_err());

    std::fs::write(
        temp_dir.join("index.html"),
        "<!doctype html><html><body>SiWowok</body></html>",
    )
    .expect("write index.html");
    std::fs::write(assets_dir.join("app.js"), "console.log('siwowok');").expect("write app.js");
    std::fs::write(assets_dir.join("app.js.map"), "{\"version\":3}").expect("write map");
    std::fs::write(assets_dir.join("app.js.MAP"), "{\"version\":3}").expect("write uppercase map");
    std::fs::write(temp_dir.join("stray.bak"), "backup").expect("write bak file");
    std::fs::write(temp_dir.join(".hidden"), "secret").expect("write hidden file");

    let b1 = build_ota_bundle_from_dir(&temp_dir, "v1.0.12").expect("build bundle 1");
    let b2 = build_ota_bundle_from_dir(&temp_dir, "1.0.12").expect("build bundle 2");

    assert_eq!(b1.manifest.version, "1.0.12");
    assert_eq!(b1.manifest.file_count, 2, "must exclude .map/.MAP/.bak/.hidden files");
    assert_eq!(b1.manifest.sha256, b2.manifest.sha256, "zip must be deterministic");
    assert_eq!(b1.zip_bytes, b2.zip_bytes);

    let computed_sha = hex::encode(Sha256::digest(&b1.zip_bytes));
    assert_eq!(b1.manifest.sha256, computed_sha);

    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(&b1.zip_bytes)).expect("open built zip");
    let names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_string())
        .collect();
    assert_eq!(names, vec!["assets/app.js", "index.html"]);

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn ota_endpoints_return_valid_json_and_cache_headers() {
    let app = setup_test_app().await;
    let (st, headers, body_txt) =
        send_request(&app, Method::GET, "/api/app/ota/manifest", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        headers
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let body: Value = serde_json::from_str(&body_txt).unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["bundle_url"], "/api/app/ota/bundle.zip");

    let (bundle_st, bundle_headers, _) =
        send_request(&app, Method::GET, "/api/app/ota/bundle.zip", None, None).await;
    if body["available"] == true {
        assert_eq!(bundle_st, StatusCode::OK);
        assert_eq!(
            bundle_headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/zip")
        );
        assert_eq!(
            bundle_headers
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        assert!(bundle_headers.get("x-ota-sha256").is_some());
        assert!(bundle_headers.get(header::ETAG).is_some());
    } else {
        assert_eq!(bundle_st, StatusCode::NOT_FOUND);
    }
}
