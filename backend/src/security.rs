use axum::{
    extract::{Request, State},
    http::{header, HeaderName, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

/// Perbandingan string konstan-waktu (anti timing-attack)
pub fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    ab.ct_eq(bb).into()
}

/// Sliding-window rate limiter ringan di memori (anti-DDoS & brute-force OTP)
/// Otomatis memangkas entri kedaluwarsa agar RAM tidak pernah bocor.
#[derive(Clone, Default)]
pub struct RateLimiter {
    buckets: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allow(&self, key: String, max_requests: usize, window: Duration) -> bool {
        let now = Instant::now();
        let cutoff = now.checked_sub(window).unwrap_or(now);

        let Ok(mut map) = self.buckets.lock() else {
            return true;
        };

        // Pangkas bucket lama secara berkala bila ukuran map mulai besar
        if map.len() > 2048 {
            map.retain(|_, q| q.back().map(|t| *t > cutoff).unwrap_or(false));
        }

        let queue = map.entry(key).or_default();
        while let Some(&front) = queue.front() {
            if front <= cutoff {
                queue.pop_front();
            } else {
                break;
            }
        }

        if queue.len() >= max_requests {
            return false;
        }

        queue.push_back(now);
        true
    }
}

fn extract_client_ip(req: &Request) -> String {
    if let Some(xff) = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
    {
        if let Some(first) = xff.split(',').next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }

    if let Some(xri) = req.headers().get("x-real-ip").and_then(|v| v.to_str().ok()) {
        let trimmed = xri.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    "local".to_string()
}

/// Middleware Rate Limit berdasarkan kategori endpoint:
/// - OTP auth (`/api/auth/request-otp`, `/api/auth/verify-otp`): 5 req / 60s
/// - AI Chat (`/api/chat/`): 20 req / 60s
/// - API Umum (`/api/`): 120 req / 60s
pub async fn rate_limit_middleware(
    State(limiter): State<RateLimiter>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if !path.starts_with("/api/") {
        return next.run(req).await;
    }

    // Jangan rate-limit webhook internal local WA bridge & health check
    if path == "/api/health" || path == "/api/wa-bridge/incoming" {
        return next.run(req).await;
    }

    let ip = extract_client_ip(&req);
    let (bucket, limit) = if path == "/api/auth/request-otp" || path == "/api/auth/verify-otp" {
        ("otp", 5)
    } else if path.starts_with("/api/chat/") {
        ("chat", 20)
    } else {
        ("api", 120)
    };

    let key = format!("{}:{}", bucket, ip);
    if !limiter.allow(key, limit, Duration::from_secs(60)) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "ok": false,
                "code": "RATE_LIMITED",
                "error": "Terlalu banyak permintaan dalam waktu singkat. Tunggu sebentar lalu coba lagi ya!"
            })),
        )
            .into_response();
    }

    next.run(req).await
}

/// Middleware Header Keamanan standar OWASP
pub async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();

    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        HeaderName::from_static("x-xss-protection"),
        HeaderValue::from_static("0"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("geolocation=(), microphone=()"),
    );

    resp
}
