use axum::{
    extract::{Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    models::{Category, Transaction, Wallet},
    wowok_ai::format_rupiah,
    AppState,
};

const REPO_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Ibra-Khalid-Londang/SiWowok/releases/latest";
const RELEASES_PAGE_URL: &str = "https://github.com/Ibra-Khalid-Londang/SiWowok/releases";
const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/Ibra-Khalid-Londang/SiWowok/";
const VERSION_CACHE_TTL: Duration = Duration::from_secs(3 * 60);
const VERSION_FRESH_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyTrendPoint {
    pub month: String,
    pub income: i64,
    pub expense: i64,
    pub net: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryShare {
    pub category_id: Option<String>,
    pub name: String,
    pub color: String,
    pub total: i64,
    pub percentage: f64,
    pub tx_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletDistribution {
    pub wallet_id: String,
    pub name: String,
    pub wallet_type: String,
    pub balance: i64,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialInsight {
    pub level: String, // "info" | "positive" | "warning"
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsResponse {
    pub ok: bool,
    pub month: String,
    pub total_balance: i64,
    pub monthly_income: i64,
    pub monthly_expense: i64,
    pub monthly_net: i64,
    pub savings_rate_pct: f64,
    pub transaction_count: usize,
    pub expense_by_category: Vec<CategoryShare>,
    pub wallet_distribution: Vec<WalletDistribution>,
    pub monthly_trend: Vec<MonthlyTrendPoint>,
    pub insights: Vec<FinancialInsight>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppVersionInfo {
    pub ok: bool,
    pub current_server_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub apk_url: Option<String>,
    pub apk_name: Option<String>,
    pub apk_size_bytes: Option<u64>,
    pub apk_size_label: Option<String>,
    pub release_notes: Option<String>,
    pub highlights: Vec<String>,
    pub mandatory: bool,
    pub published_at: Option<String>,
    pub cached: bool,
    pub ota: Option<crate::ota::OtaManifestInfo>,
}

#[derive(Debug, Deserialize)]
pub struct VersionQuery {
    pub fresh: Option<String>,
}

fn is_fresh_requested(raw: Option<&str>) -> bool {
    matches!(
        raw.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("1") | Some("true") | Some("yes")
    )
}

fn github_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(8))
            .pool_idle_timeout(Duration::from_secs(90))
            .user_agent("SiWowok-Core-Server/1.0")
            .build()
            .expect("Gagal membangun HTTP client GitHub")
    })
}

#[derive(Debug, Deserialize)]
pub struct AnalyticsQuery {
    /// Format YYYY-MM (default bulan UTC saat ini)
    pub month: Option<String>,
    /// Jumlah bulan histori tren (1..=12, default 6)
    pub trend_months: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct ExportCsvQuery {
    /// Filter bulan opsional (YYYY-MM)
    pub month: Option<String>,
    /// Filter tipe transaksi opsional (EXPENSE | INCOME | TRANSFER)
    pub tx_type: Option<String>,
    /// Filter dompet opsional
    pub wallet_id: Option<String>,
}

#[allow(dead_code)]
fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Membandingkan dua string semver (`1.0.2` vs `v1.0.3`).
#[allow(dead_code)]
pub fn compare_semver(current: &str, latest: &str) -> Ordering {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => current.trim().cmp(latest.trim()),
    }
}

/// Mengembalikan `true` jika `latest` lebih baru dari `current`.
#[allow(dead_code)]
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    compare_semver(current, latest) == Ordering::Less
}

/// Escaping RFC-4180 + netralisasi *CSV Formula Injection* untuk Excel/Sheets.
/// Mencegah cell yang diawali `=`, `+`, `-`, `@`, `\t`, atau `\r` dieksekusi sebagai rumus.
pub fn escape_csv_cell(value: &str) -> String {
    let trimmed_start = value.trim_start_matches(' ');
    let needs_formula_guard = trimmed_start
        .chars()
        .next()
        .map(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
        .unwrap_or(false);

    let safe = if needs_formula_guard {
        format!("'{}", value)
    } else {
        value.to_string()
    };

    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Menghitung rasio tabungan bulan berjalan (0..100, atau negatif jika defisit).
pub fn compute_savings_rate(income: i64, expense: i64) -> f64 {
    if income <= 0 {
        return if expense > 0 { -100.0 } else { 0.0 };
    }
    let ratio = ((income - expense) as f64 / income as f64) * 100.0;
    (ratio * 10.0).round() / 10.0
}

fn validate_year_month(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() != 7 {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if bytes[4] != b'-' {
        return None;
    }
    let year = trimmed[0..4].parse::<i32>().ok()?;
    let month = trimmed[5..7].parse::<u32>().ok()?;
    if (2000..=2100).contains(&year) && (1..=12).contains(&month) {
        Some(format!("{:04}-{:02}", year, month))
    } else {
        None
    }
}

fn build_month_window(target_ym: &str, count: usize) -> Vec<String> {
    let count = count.clamp(1, 12);
    let year = target_ym[0..4].parse::<i32>().unwrap_or(2026);
    let month = target_ym[5..7].parse::<i32>().unwrap_or(1);
    let mut months = Vec::with_capacity(count);
    for offset in (0..count).rev() {
        let total = year * 12 + (month - 1) - offset as i32;
        let y = total.div_euclid(12);
        let m = total.rem_euclid(12) + 1;
        months.push(format!("{:04}-{:02}", y, m));
    }
    months
}

fn month_days_elapsed(target_ym: &str) -> (u32, u32) {
    let year = target_ym[0..4].parse::<i32>().unwrap_or(2026);
    let month = target_ym[5..7].parse::<u32>().unwrap_or(1);
    let next_first = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    let total_days = next_first
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(30);

    let now = Utc::now().date_naive();
    let current_ym = format!("{:04}-{:02}", now.year(), now.month());
    let elapsed = if current_ym == target_ym {
        now.day().max(1)
    } else {
        total_days
    };
    (elapsed, total_days)
}

/// Menghasilkan ringkasan *insight* keuangan deterministik & akurat langsung di Rust.
pub fn generate_insights(
    target_ym: &str,
    monthly_income: i64,
    monthly_expense: i64,
    savings_rate: f64,
    expense_by_category: &[CategoryShare],
) -> Vec<FinancialInsight> {
    let mut insights = Vec::new();

    if monthly_income == 0 && monthly_expense == 0 {
        insights.push(FinancialInsight {
            level: "info".into(),
            title: "Belum ada arus kas tercatat".into(),
            detail: format!(
                "Catat pemasukan atau pengeluaran pertama di bulan {} lewat chat WhatsApp atau form manual.",
                target_ym
            ),
        });
        return insights;
    }

    if monthly_income > 0 {
        if savings_rate >= 30.0 {
            insights.push(FinancialInsight {
                level: "positive".into(),
                title: format!("Rasio tabungan sehat ({:.1}%)", savings_rate),
                detail: format!(
                    "Arus kas bersih positif {} dari total pemasukan {}.",
                    format_rupiah(monthly_income - monthly_expense),
                    format_rupiah(monthly_income)
                ),
            });
        } else if savings_rate >= 0.0 {
            insights.push(FinancialInsight {
                level: "info".into(),
                title: format!("Sisa pemasukan tipis ({:.1}%)", savings_rate),
                detail: format!(
                    "Pengeluaran menyerap {:.1}% pemasukan bulan {}.",
                    100.0 - savings_rate,
                    target_ym
                ),
            });
        } else {
            insights.push(FinancialInsight {
                level: "warning".into(),
                title: "Defisit arus kas bulan ini".into(),
                detail: format!(
                    "Pengeluaran melebihi pemasukan sebesar {}.",
                    format_rupiah(monthly_expense - monthly_income)
                ),
            });
        }
    } else if monthly_expense > 0 {
        insights.push(FinancialInsight {
            level: "warning".into(),
            title: "Pengeluaran tanpa pemasukan tercatat".into(),
            detail: format!(
                "Tercatat pengeluaran {} pada bulan {} tanpa pemasukan.",
                format_rupiah(monthly_expense),
                target_ym
            ),
        });
    }

    if let Some(top) = expense_by_category.first() {
        if top.total > 0 {
            insights.push(FinancialInsight {
                level: "info".into(),
                title: format!("Pos terbesar: {} ({:.1}%)", top.name, top.percentage),
                detail: format!(
                    "Total {} dari {} transaksi pada kategori ini.",
                    format_rupiah(top.total),
                    top.tx_count
                ),
            });
        }
    }

    if monthly_expense > 0 {
        let (elapsed, total_days) = month_days_elapsed(target_ym);
        let daily_avg = monthly_expense / i64::from(elapsed.max(1));
        let projected = daily_avg.saturating_mul(i64::from(total_days));
        insights.push(FinancialInsight {
            level: "info".into(),
            title: "Proyeksi laju belanja".into(),
            detail: format!(
                "Rata-rata {}/hari — estimasi akhir bulan {}.",
                format_rupiah(daily_avg),
                format_rupiah(projected)
            ),
        });
    }

    insights
}

/// GET /api/reports/analytics?month=YYYY-MM&trend_months=6
/// Menghitung ringkasan keuangan, distribusi dompet, proporsi kategori, tren bulanan,
/// dan *insights* sepenuhnya di sisi server Rust.
pub async fn get_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AnalyticsQuery>,
) -> AppResult<Json<Value>> {
    let target_ym = match query.month {
        Some(ref raw) if !raw.trim().is_empty() => validate_year_month(raw).ok_or_else(|| {
            AppError::BadRequest("Format parameter month harus YYYY-MM (contoh: 2026-12)".into())
        })?,
        _ => Utc::now().format("%Y-%m").to_string(),
    };

    let trend_count = query.trend_months.unwrap_or(6).clamp(1, 12);
    let month_window = build_month_window(&target_ym, trend_count);

    let wallets = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE user_id = ? AND deleted_at IS NULL ORDER BY balance DESC, created_at ASC",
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

    let transactions = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions WHERE user_id = ? AND deleted_at IS NULL ORDER BY tx_date DESC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let total_balance: i64 = wallets.iter().map(|w| w.balance).sum();
    let positive_balance_sum: i64 = wallets.iter().filter(|w| w.balance > 0).map(|w| w.balance).sum();

    let wallet_distribution: Vec<WalletDistribution> = wallets
        .iter()
        .map(|w| {
            let share_pct = if positive_balance_sum > 0 && w.balance > 0 {
                ((w.balance as f64 / positive_balance_sum as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            WalletDistribution {
                wallet_id: w.id.clone(),
                name: w.name.clone(),
                wallet_type: w.wallet_type.clone(),
                balance: w.balance,
                share_pct,
            }
        })
        .collect();

    let cat_map: HashMap<&str, &Category> =
        categories.iter().map(|c| (c.id.as_str(), c)).collect();

    let mut trend_map: HashMap<String, (i64, i64)> = month_window
        .iter()
        .map(|m| (m.clone(), (0_i64, 0_i64)))
        .collect();

    let mut monthly_income: i64 = 0;
    let mut monthly_expense: i64 = 0;
    let mut monthly_tx_count: usize = 0;
    let mut expense_buckets: HashMap<Option<String>, (i64, usize)> = HashMap::new();

    for tx in &transactions {
        let tx_ym = tx.tx_date.get(0..7).unwrap_or("");
        if let Some(slot) = trend_map.get_mut(tx_ym) {
            match tx.tx_type.as_str() {
                "INCOME" => slot.0 = slot.0.saturating_add(tx.amount),
                "EXPENSE" => slot.1 = slot.1.saturating_add(tx.amount),
                _ => {}
            }
        }

        if tx_ym == target_ym {
            monthly_tx_count += 1;
            match tx.tx_type.as_str() {
                "INCOME" => monthly_income = monthly_income.saturating_add(tx.amount),
                "EXPENSE" => {
                    monthly_expense = monthly_expense.saturating_add(tx.amount);
                    let entry = expense_buckets
                        .entry(tx.category_id.clone())
                        .or_insert((0, 0));
                    entry.0 = entry.0.saturating_add(tx.amount);
                    entry.1 += 1;
                }
                _ => {}
            }
        }
    }

    let mut expense_by_category: Vec<CategoryShare> = expense_buckets
        .into_iter()
        .map(|(cat_id, (total, tx_count))| {
            let (name, color) = cat_id
                .as_deref()
                .and_then(|id| cat_map.get(id))
                .map(|c| (c.name.clone(), c.color.clone()))
                .unwrap_or_else(|| ("Lainnya".to_string(), "#64748B".to_string()));
            let percentage = if monthly_expense > 0 {
                ((total as f64 / monthly_expense as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            CategoryShare {
                category_id: cat_id,
                name,
                color,
                total,
                percentage,
                tx_count,
            }
        })
        .collect();

    expense_by_category.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.name.cmp(&b.name)));

    let monthly_trend: Vec<MonthlyTrendPoint> = month_window
        .into_iter()
        .map(|m| {
            let (income, expense) = trend_map.get(&m).copied().unwrap_or((0, 0));
            MonthlyTrendPoint {
                month: m,
                income,
                expense,
                net: income - expense,
            }
        })
        .collect();

    let savings_rate_pct = compute_savings_rate(monthly_income, monthly_expense);
    let insights = generate_insights(
        &target_ym,
        monthly_income,
        monthly_expense,
        savings_rate_pct,
        &expense_by_category,
    );

    let resp = AnalyticsResponse {
        ok: true,
        month: target_ym,
        total_balance,
        monthly_income,
        monthly_expense,
        monthly_net: monthly_income - monthly_expense,
        savings_rate_pct,
        transaction_count: monthly_tx_count,
        expense_by_category,
        wallet_distribution,
        monthly_trend,
        insights,
    };

    Ok(Json(serde_json::to_value(resp).unwrap_or_else(|_| json!({ "ok": true }))))
}

/// GET /api/reports/export.csv?month=YYYY-MM&tx_type=EXPENSE&wallet_id=...
/// Mengalirkan file CSV ber-BOM UTF-8 yang aman dari *formula injection* untuk Excel/Sheets.
pub async fn export_csv(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ExportCsvQuery>,
) -> AppResult<Response> {
    let month_filter = match query.month {
        Some(ref raw) if !raw.trim().is_empty() => Some(validate_year_month(raw).ok_or_else(|| {
            AppError::BadRequest("Format parameter month harus YYYY-MM".into())
        })?),
        _ => None,
    };

    let wallets = sqlx::query_as::<_, Wallet>(
        "SELECT * FROM wallets WHERE user_id = ? AND deleted_at IS NULL",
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

    let transactions = sqlx::query_as::<_, Transaction>(
        "SELECT * FROM transactions WHERE user_id = ? AND deleted_at IS NULL ORDER BY tx_date DESC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let wallet_map: HashMap<&str, &str> = wallets
        .iter()
        .map(|w| (w.id.as_str(), w.name.as_str()))
        .collect();
    let cat_map: HashMap<&str, &str> = categories
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();

    let mut csv = String::with_capacity(2048);
    // UTF-8 BOM agar Excel langsung membaca karakter & kolom dengan benar
    csv.push('\u{FEFF}');
    csv.push_str("Tanggal,Tipe,Dompet,Dompet Tujuan,Kategori,Nominal (Rp),Sumber,Keterangan\r\n");

    let type_filter = query
        .tx_type
        .as_deref()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty() && s != "ALL");
    let wallet_filter = query
        .wallet_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "ALL");

    for tx in &transactions {
        let tx_ym = tx.tx_date.get(0..7).unwrap_or("");
        if let Some(ref mf) = month_filter {
            if tx_ym != mf.as_str() {
                continue;
            }
        }
        if let Some(ref tf) = type_filter {
            if &tx.tx_type != tf {
                continue;
            }
        }
        if let Some(wf) = wallet_filter {
            if tx.wallet_id != wf && tx.target_wallet_id.as_deref() != Some(wf) {
                continue;
            }
        }

        let date_cell = tx.tx_date.get(0..10).unwrap_or(&tx.tx_date);
        let wallet_name = wallet_map.get(tx.wallet_id.as_str()).copied().unwrap_or("Dompet");
        let target_name = tx
            .target_wallet_id
            .as_deref()
            .and_then(|id| wallet_map.get(id).copied())
            .unwrap_or("");
        let category_name = tx
            .category_id
            .as_deref()
            .and_then(|id| cat_map.get(id).copied())
            .unwrap_or("");

        let row = [
            escape_csv_cell(date_cell),
            escape_csv_cell(&tx.tx_type),
            escape_csv_cell(wallet_name),
            escape_csv_cell(target_name),
            escape_csv_cell(category_name),
            tx.amount.to_string(),
            escape_csv_cell(&tx.source),
            escape_csv_cell(&tx.description),
        ];
        csv.push_str(&row.join(","));
        csv.push_str("\r\n");
    }

    let filename = match month_filter {
        Some(m) => format!("siwowok-laporan-{}.csv", m),
        None => "siwowok-laporan.csv".to_string(),
    };

    let mut resp = (StatusCode::OK, csv).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    if let Ok(val) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", filename)) {
        headers.insert(header::CONTENT_DISPOSITION, val);
    }
    Ok(resp)
}

fn version_cache() -> &'static Mutex<Option<(Instant, AppVersionInfo)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, AppVersionInfo)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn format_apk_size_mb(bytes: u64) -> String {
    let mb = (bytes as f64) / (1024.0 * 1024.0);
    if mb < 0.1 {
        "< 0.1 MB".to_string()
    } else {
        format!("{:.1} MB", mb)
    }
}

pub fn parse_release_highlights(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in body.lines() {
        let trimmed = raw_line.trim();
        let cleaned = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
            .map(str::trim);
        if let Some(item) = cleaned {
            let plain = item.replace("**", "").replace('`', "").trim().to_string();
            if !plain.is_empty() && plain.chars().count() <= 140 {
                out.push(plain);
                if out.len() >= 4 {
                    break;
                }
            }
        }
    }
    if out.is_empty() {
        return default_release_highlights();
    }
    out
}

fn default_release_highlights() -> Vec<String> {
    vec![
        "Peningkatan kecerdasan AI Wowok & pemahaman konteks aplikasi".into(),
        "Tampilan Ultra Hyper Liquid Glass & animasi halus lintas layar".into(),
        "Perbaikan bug, stabilitas sinkronisasi, dan keamanan terbaru".into(),
    ]
}

fn fallback_version_info() -> AppVersionInfo {
    let ver = env!("CARGO_PKG_VERSION").to_string();
    AppVersionInfo {
        ok: true,
        current_server_version: ver.clone(),
        latest_version: ver,
        release_url: RELEASES_PAGE_URL.to_string(),
        apk_url: None,
        apk_name: None,
        apk_size_bytes: None,
        apk_size_label: Some("~6 MB".to_string()),
        release_notes: None,
        highlights: default_release_highlights(),
        mandatory: false,
        published_at: None,
        cached: false,
        ota: crate::ota::current_ota_manifest(),
    }
}

/// GET /api/app/version?fresh=true (atau ?fresh=1)
/// Mengecek rilis terbaru dari GitHub Releases dengan cache memori 3 menit + cooldown 60 detik
/// agar manual check tetap responsif tanpa menghabiskan kuota GitHub API.
pub async fn get_app_version(Query(q): Query<VersionQuery>) -> Response {
    let bypass_cache = is_fresh_requested(q.fresh.as_deref());
    let mut result_info: Option<AppVersionInfo> = None;

    if let Ok(guard) = version_cache().lock() {
        if let Some((ts, ref info)) = *guard {
            let elapsed = ts.elapsed();
            let can_serve_cache =
                (!bypass_cache && elapsed < VERSION_CACHE_TTL) || elapsed < VERSION_FRESH_COOLDOWN;
            if can_serve_cache {
                let mut cloned = info.clone();
                cloned.cached = true;
                cloned.ota = crate::ota::current_ota_manifest();
                result_info = Some(cloned);
            }
        }
    }

    let info = match result_info {
        Some(cached_info) => cached_info,
        None => match fetch_latest_github_release().await {
            Some(v) => {
                if let Ok(mut guard) = version_cache().lock() {
                    *guard = Some((Instant::now(), v.clone()));
                }
                v
            }
            None => fallback_version_info(),
        },
    };

    let payload = serde_json::to_value(info).unwrap_or_else(|_| json!({ "ok": true }));
    let mut resp = (StatusCode::OK, Json(payload)).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

async fn fetch_latest_github_release() -> Option<AppVersionInfo> {
    let resp = github_http_client()
        .get(REPO_LATEST_RELEASE_URL)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let body: Value = resp.json().await.ok()?;
    let tag_name = body.get("tag_name")?.as_str()?.trim();
    let latest_version = tag_name.trim_start_matches(['v', 'V']).to_string();
    let release_url = body
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with(ALLOWED_RELEASE_PREFIX))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();
    let published_at = body
        .get("published_at")
        .and_then(Value::as_str)
        .map(str::to_string);
    let raw_notes = body
        .get("body")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let highlights = raw_notes
        .as_deref()
        .map(parse_release_highlights)
        .unwrap_or_else(default_release_highlights);

    let mut apk_url = None;
    let mut apk_name = None;
    let mut apk_size_bytes = None;
    let mut apk_size_label = None;
    if let Some(assets) = body.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
            if name.to_lowercase().ends_with(".apk") {
                if let Some(dl) = asset.get("browser_download_url").and_then(Value::as_str) {
                    if dl.starts_with(ALLOWED_RELEASE_PREFIX) {
                        apk_url = Some(dl.to_string());
                        apk_name = Some(name.to_string());
                        if let Some(sz) = asset.get("size").and_then(Value::as_u64) {
                            apk_size_bytes = Some(sz);
                            apk_size_label = Some(format_apk_size_mb(sz));
                        }
                        break;
                    }
                }
            }
        }
    }

    if apk_size_label.is_none() {
        apk_size_label = Some("~6 MB".to_string());
    }

    // Biarkan latest_version tetap mengikuti tag rilis APK GitHub agar klien lama non-OTA
    // tidak terjebak loop wajib update ketika ada rilis OTA web-only di server.
    Some(AppVersionInfo {
        ok: true,
        current_server_version: env!("CARGO_PKG_VERSION").to_string(),
        latest_version,
        release_url,
        apk_url,
        apk_name,
        apk_size_bytes,
        apk_size_label,
        release_notes: raw_notes,
        highlights,
        mandatory: true,
        published_at,
        cached: false,
        ota: crate::ota::current_ota_manifest(),
    })
}
