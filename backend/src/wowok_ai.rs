use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::{DateTime, FixedOffset, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use crate::{
    error::{AppError, AppResult},
    models::{Category, Transaction, Wallet},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftTxItem {
    pub tx_type: String, // EXPENSE, INCOME, TRANSFER
    pub amount: i64,
    pub description: String,
    pub wallet_id: String,
    pub wallet_name: String,
    pub target_wallet_id: Option<String>,
    pub target_wallet_name: Option<String>,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WowokIntent {
    /// Mencatat draft transaksi baru
    RecordTransactions {
        items: Vec<DraftTxItem>,
        wowok_comment: String,
    },
    /// Mengoreksi / merevisi draft terakhir yang sedang menunggu konfirmasi
    /// (misal user bilang: "Bukan keluar, tapi masukkan", "salah dompet, harusnya BCA", "ralat jadi 150rb")
    UpdateLatestDraft {
        items: Vec<DraftTxItem>,
        wowok_comment: String,
    },
    /// Menyetujui atau membatalkan draft yang menunggu konfirmasi
    ConfirmAction {
        mode: ConfirmMode,
    },
    /// Menjawab pertanyaan keuangan, saldo, audit, konversi mata uang, hitungan uang, dll.
    AskFinance {
        reply: String,
    },
    /// Sapaan santai
    Greeting {
        reply: String,
    },
    /// Menolak topik di luar urusan uang/keuangan dengan gaya santai
    OutOfScope {
        reply: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfirmMode {
    ConfirmLatest,
    ConfirmAll,
    CancelLatest,
    CancelOlder,
    CancelAll,
}

pub fn format_rupiah(amount: i64) -> String {
    let neg = amount < 0;
    let s = amount.abs().to_string();
    let mut out = String::new();
    for (count, ch) in s.chars().rev().enumerate() {
        if count > 0 && count % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    if neg {
        format!("-Rp{}", formatted)
    } else {
        format!("Rp{}", formatted)
    }
}

/// Normalisasi elongasi huruf & tanda baca santai ("Yaa" -> "ya", "Yasss" -> "yas", "Okeee" -> "oke", "Sipp!!" -> "sip")
fn normalize_slang_token(s: &str) -> String {
    let trimmed = s
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace() && c != ',')
        .replace(',', " ");
    let mut collapsed = String::with_capacity(trimmed.len());
    let mut prev: Option<char> = None;
    let mut last_space = false;
    for ch in trimmed.to_lowercase().chars() {
        if ch.is_whitespace() {
            if !last_space && !collapsed.is_empty() {
                collapsed.push(' ');
                last_space = true;
            }
            prev = None;
        } else {
            last_space = false;
            if prev == Some(ch) {
                continue;
            }
            collapsed.push(ch);
            prev = Some(ch);
        }
    }
    collapsed.trim().to_string()
}

/// Deteksi cepat jika user membalas kata persetujuan/pembatalan singkat termasuk typo & huruf panjang ("yas", "yaa", "sipp", "udah cukup")
pub fn detect_confirm_command(text: &str) -> Option<ConfirmMode> {
    let norm = normalize_slang_token(text);
    if norm.is_empty() {
        return None;
    }
    match norm.as_str() {
        "ya" | "yas" | "yes" | "yep" | "yup" | "yap" | "iya" | "iy" | "iyap" | "yo" | "yoi"
        | "ok" | "oke" | "okay" | "okey" | "sip" | "siap" | "gas" | "gaskeun"
        | "catat" | "catet" | "catetin" | "simpan" | "simpen" | "simpanin" | "benar"
        | "bener" | "betul" | "pas" | "udah pas" | "udah bener" | "sudah benar" | "cocok"
        | "setuju" | "deal" | "lanjut" | "lanjutin" | "masukin"
        | "ya sip" | "ya bener" | "iya bener" | "oke gas" | "oke sip" | "oke catat"
        | "oke catet" | "ya catat" | "ya catet" | "ya simpan" | "ya catat wok"
        | "catat yang baru aja" | "simpan yang baru" | "ya udah bener" => {
            Some(ConfirmMode::ConfirmLatest)
        }
        "catat semua" | "catet semua" | "simpan semua" | "ya semua" | "iya semua"
        | "yas semua" | "gas semua" | "semuanya" | "catat semuanya" | "simpan semuanya"
        | "catat semua sekaligus" => Some(ConfirmMode::ConfirmAll),
        "tidak" | "engak" | "enga" | "ngak" | "nga" | "gak" | "ga" | "gk" | "no"
        | "nope" | "batal" | "batalkan" | "batalin" | "cancel" | "gak jadi" | "ga jadi"
        | "gajadi" | "gakjadi" | "jangan" | "hapus aja" | "hapus" | "buang" | "skip"
        | "cukup" | "udah cukup" | "sudah cukup" | "gak usah" | "ga usah" | "ngak usah"
        | "ndak usah" | "tidak usah" => Some(ConfirmMode::CancelLatest),
        "batalin yang lama" | "batal yang lama" | "hapus yang lama" | "buang yang lama"
        | "batal lama" | "yang lama batal" => Some(ConfirmMode::CancelOlder),
        "batal semua" | "batalin semua" | "batalkan semua" | "hapus semua"
        | "hapus semua draft" | "buang semua" | "bersihin draft" => Some(ConfirmMode::CancelAll),
        _ => None,
    }
}

fn contains_word_token(haystack_lower: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return false;
    }
    if needle_lower.contains(' ') {
        return haystack_lower.contains(needle_lower);
    }
    haystack_lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|tok| tok == needle_lower)
}

/// Mencari dompet yang disebut eksplisit di teks user (tanpa fallback ke default).
pub fn find_explicit_wallet<'a>(segment: &str, wallets: &'a [Wallet]) -> Option<&'a Wallet> {
    let lower = segment.to_lowercase();
    let trimmed = lower.trim();

    // 1. Exact ID or full name match (word-boundary safe so "perdana" != "DANA")
    for w in wallets {
        let wn = w.name.to_lowercase();
        if trimmed == w.id.to_lowercase() || trimmed == wn || contains_word_token(&lower, &wn) {
            return Some(w);
        }
    }

    // 2. Token-based matching against wallet name after stripping generic stop-words
    let stop_words = [
        "bank", "rekening", "rek", "dompet", "saldo", "e-wallet", "ewallet", "utama",
        "tabungan", "akun", "card", "kartu",
    ];
    for w in wallets {
        let wn = w.name.to_lowercase();
        for tok in wn.split(|c: char| !c.is_alphanumeric()) {
            if tok.len() >= 2 && !stop_words.contains(&tok) && contains_word_token(&lower, tok) {
                return Some(w);
            }
        }
    }

    // 3. Kamus alias lengkap bank & e-wallet Indonesia
    let alias_groups: &[(&[&str], &[&str])] = &[
        (&["bsi", "syariah indonesia"], &["bsi", "bank syariah indonesia", "syariah"]),
        (&["bca", "mybca"], &["bca", "mybca"]),
        (&["bri", "brimo"], &["bri", "brimo"]),
        (&["bni", "wondr"], &["bni", "wondr"]),
        (&["mandiri", "livin"], &["mandiri", "livin"]),
        (&["jago"], &["jago"]),
        (&["seabank", "sea bank"], &["seabank", "sea bank", "sea"]),
        (&["dana"], &["dana"]),
        (&["ovo"], &["ovo"]),
        (&["gopay", "go-pay", "go pay"], &["gopay", "go-pay", "go pay"]),
        (&["shopeepay", "shopee", "spay"], &["shopeepay", "shopee", "spay"]),
        (&["linkaja", "link aja"], &["linkaja", "link aja"]),
        (&["blu"], &["blu"]),
        (&["jenius"], &["jenius"]),
        (&["cimb", "niaga", "octo"], &["cimb", "niaga", "octo"]),
        (&["permata"], &["permata"]),
        (&["danamon"], &["danamon"]),
        (&["btn"], &["btn"]),
        (&["ocbc"], &["ocbc"]),
        (&["neobank", "neo bank", "bnc"], &["neobank", "neo bank", "neo"]),
        (&["allobank", "allo bank", "allo"], &["allobank", "allo bank", "allo"]),
        (&["krom"], &["krom"]),
        (&["flip"], &["flip"]),
        (&["isaku"], &["isaku"]),
        (&["tunai", "cash", "kontan"], &["tunai", "cash", "kontan", "uang fisik"]),
    ];

    for (wallet_hints, text_aliases) in alias_groups {
        if text_aliases.iter().any(|al| contains_word_token(&lower, al)) {
            if let Some(found) = wallets.iter().find(|w| {
                let wn = w.name.to_lowercase();
                wallet_hints.iter().any(|wh| wn.contains(wh))
            }) {
                return Some(found);
            }
        }
    }

    None
}

pub fn match_wallet<'a>(
    segment: &str,
    wallets: &'a [Wallet],
    default_wallet_id: Option<&str>,
) -> &'a Wallet {
    if let Some(w) = find_explicit_wallet(segment, wallets) {
        return w;
    }

    if let Some(def_id) = default_wallet_id {
        if let Some(w) = wallets.iter().find(|w| w.id == def_id) {
            return w;
        }
    }

    &wallets[0]
}

pub fn match_category<'a>(
    desc: &str,
    tx_type: &str,
    categories: &'a [Category],
) -> Option<&'a Category> {
    if tx_type == "TRANSFER" {
        return None;
    }

    let lower = desc.to_lowercase();
    let target_kind = if tx_type == "INCOME" {
        "INCOME"
    } else {
        "EXPENSE"
    };

    let rules: &[(&[&str], &str)] = if target_kind == "INCOME" {
        &[
            (
                &["gaji", "gajian", "upah", "honor", "project", "freelance"],
                "gaji",
            ),
            (
                &[
                    "bonus", "thr", "dikasih", "kiriman", "hadiah", "cashback", "tambah", "masuk",
                ],
                "bonus",
            ),
        ]
    } else {
        &[
            (
                &[
                    "makan", "nasi", "ayam", "bakso", "mie", "kopi", "teh", "minum", "minuman",
                    "jajan", "sarapan", "cemilan", "roti", "sate", "gofood", "grabfood",
                    "shopeefood", "kafe", "warung", "resto", "susu", "kuku bima", "kukubima",
                    "es ", "jus", "boba", "cimol", "cilok", "batagor", "martabak", "soto",
                    "pecel", "warteg", "padang", "gorengan", "snack", "indomie", "bakmi",
                    "seblak", "mie ayam",
                ],
                "makan",
            ),
            (
                &[
                    "shopee", "tokopedia", "tokped", "tiktok", "lazada", "baju", "celana",
                    "sepatu", "checkout", "paket", "skincare", "tas", "online",
                ],
                "belanja",
            ),
            (
                &[
                    "sabun", "odol", "beras", "telur", "sayur", "indomaret", "alfamart",
                    "supermarket", "pasar", "galon", "gas", "kebutuhan", "lakban", "tisu",
                    "tissue", "baterai", "lem", "pulpen", "buku", "alat tulis", "fotokopi",
                    "print", "laundry", "detergen", "shampo", "pasta gigi", "sikat gigi",
                ],
                "kebutuhan",
            ),
            (
                &[
                    "bensin", "pertalite", "pertamax", "parkir", "tol", "gojek", "grab",
                    "angkot", "kereta", "krl", "mrt", "ojol", "servis", "oli", "ongkos",
                    "pulkam", "mudik", "travel", "bus", "bis", "tiket", "pesawat", "kapal",
                    "damri", "maxim", "indrive", "ojek", "taksi", "taxi",
                ],
                "transport",
            ),
            (
                &[
                    "listrik", "token", "pulsa", "kuota", "wifi", "indihome", "air", "pdam",
                    "bpjs", "kos", "kontrakan", "tagihan",
                ],
                "tagihan",
            ),
            (
                &[
                    "nonton", "bioskop", "netflix", "spotify", "game", "nongkrong", "hiburan",
                ],
                "hiburan",
            ),
        ]
    };

    for (keywords, cat_hint) in rules {
        if keywords.iter().any(|kw| lower.contains(kw)) {
            if let Some(cat) = categories
                .iter()
                .find(|c| c.kind == target_kind && c.name.to_lowercase().contains(cat_hint))
            {
                return Some(cat);
            }
        }
    }

    categories
        .iter()
        .find(|c| c.kind == target_kind && c.name.to_lowercase().contains("lain"))
        .or_else(|| categories.iter().find(|c| c.kind == target_kind))
}

pub fn extract_indonesian_amount(segment: &str) -> Option<(i64, String)> {
    let lower = segment.to_lowercase();

    let slang_map = [
        ("setengah juta", 500_000_i64),
        ("sejuta", 1_000_000_i64),
        ("goceng", 5_000_i64),
        ("seceng", 1_000_i64),
        ("noceng", 2_000_i64),
        ("ceban", 10_000_i64),
        ("noban", 20_000_i64),
        ("goban", 50_000_i64),
        ("gocap", 50_000_i64),
        ("cepek", 100_000_i64),
    ];
    for (word, val) in slang_map {
        if lower.contains(word) {
            let cleaned = lower.replace(word, " ").trim().to_string();
            return Some((val, cleaned));
        }
    }

    let re = Regex::new(r"(?i)(?:rp\.?\s*)?(\d+(?:[.,]\d+)?)\s*(ribu|ribo|rb|k|juta|jt)?\b").ok()?;

    let caps = re.captures(segment)?;
    let full_match = caps.get(0)?;
    let raw_num = caps.get(1)?.as_str();
    let unit = caps.get(2).map(|m| m.as_str().to_lowercase());

    let amount: i64 = if let Some(u) = unit {
        let normalized_float = raw_num.replace(',', ".");
        let val: f64 = normalized_float.parse().ok()?;
        let mult = match u.as_str() {
            "ribu" | "ribo" | "rb" | "k" => 1_000.0,
            "juta" | "jt" => 1_000_000.0,
            _ => 1.0,
        };
        (val * mult).round() as i64
    } else {
        let digits_only: String = raw_num.chars().filter(|c| c.is_ascii_digit()).collect();
        digits_only.parse().ok()?
    };

    if amount <= 0 {
        return None;
    }

    let remainder = format!(
        "{} {}",
        &segment[..full_match.start()],
        &segment[full_match.end()..]
    )
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ");

    Some((amount, remainder))
}

fn clean_description(raw: &str, tx_type: &str, matched_wallet: Option<&Wallet>) -> String {
    let filler_words = [
        "wok", "wowok", "eh", "tadi", "kemarin", "barusan", "aku", "saya", "habis", "buat",
        "untuk", "uang", "duit", "catat", "catet", "tolong", "tambah", "masukkan", "masukin",
        "masuk", "saldo", "keluar", "pengeluaran", "pemasukan", "muat", "ulang", "pakai",
        "pake", "via", "lewat", "dari", "ke", "bank", "rekening", "dompet", "bukan", "iya",
        "belum", "dong", "ya", "nih",
    ];
    let wallet_tokens: Vec<String> = matched_wallet
        .map(|w| {
            w.name
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|t| t.len() >= 2)
                .map(|t| t.to_string())
                .collect()
        })
        .unwrap_or_default();

    let mut words: Vec<&str> = raw
        .trim_matches(|c: char| c == ',' || c == '.' || c == '-' || c.is_whitespace())
        .split_whitespace()
        .collect();

    words.retain(|w| {
        let clean = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        !clean.is_empty()
            && !filler_words.contains(&clean.as_str())
            && !wallet_tokens.iter().any(|wt| wt == &clean)
    });

    let joined = words.join(" ");
    if joined.is_empty() {
        return match tx_type {
            "INCOME" => "Pemasukan Saldo".to_string(),
            "TRANSFER" => "Pindah Saldo".to_string(),
            _ => "Pengeluaran".to_string(),
        };
    }

    let mut chars = joined.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Transaksi".to_string(),
    }
}

fn wib_offset() -> FixedOffset {
    FixedOffset::east_opt(7 * 3600).unwrap()
}

fn parse_to_wib(raw: &str) -> Option<DateTime<FixedOffset>> {
    let wib = wib_offset();
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&wib));
    }
    let normalized = if !raw.ends_with('Z') && !raw.contains('+') {
        format!("{}Z", raw.replace(' ', "T"))
    } else {
        raw.to_string()
    };
    DateTime::parse_from_rfc3339(&normalized)
        .ok()
        .map(|dt| dt.with_timezone(&wib))
}

fn build_live_financial_context(
    user_name: &str,
    wallets: &[Wallet],
    categories: &[Category],
    recent_txs: &[Transaction],
    default_wallet_id: Option<&str>,
) -> String {
    let now_wib = Utc::now().with_timezone(&wib_offset());
    let today_str = now_wib.format("%Y-%m-%d").to_string();
    let month_str = now_wib.format("%Y-%m").to_string();
    let now_label = now_wib.format("%Y-%m-%d %H:%M WIB").to_string();

    let total_balance: i64 = wallets.iter().map(|w| w.balance).sum();

    let wallet_map: HashMap<&str, &str> = wallets
        .iter()
        .map(|w| (w.id.as_str(), w.name.as_str()))
        .collect();
    let cat_map: HashMap<&str, &str> = categories
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();

    let mut today_inc = 0i64;
    let mut today_exp = 0i64;
    let mut month_inc = 0i64;
    let mut month_exp = 0i64;
    let mut cat_totals: HashMap<String, i64> = HashMap::new();

    for t in recent_txs {
        let tx_date_wib = parse_to_wib(&t.tx_date)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| t.tx_date.chars().take(10).collect());
        let tx_month_wib = tx_date_wib.get(0..7).unwrap_or("");

        if tx_date_wib == today_str {
            if t.tx_type == "INCOME" {
                today_inc += t.amount;
            } else if t.tx_type == "EXPENSE" {
                today_exp += t.amount;
            }
        }
        if tx_month_wib == month_str {
            if t.tx_type == "INCOME" {
                month_inc += t.amount;
            } else if t.tx_type == "EXPENSE" {
                month_exp += t.amount;
                let cname = t
                    .category_id
                    .as_deref()
                    .and_then(|cid| cat_map.get(cid).copied())
                    .unwrap_or("Lainnya");
                *cat_totals.entry(cname.to_string()).or_insert(0) += t.amount;
            }
        }
    }

    let wallet_lines: Vec<String> = wallets
        .iter()
        .map(|w| {
            let def_tag = if default_wallet_id == Some(w.id.as_str()) {
                " [DEFAULT]"
            } else {
                ""
            };
            format!(
                "• {}{} ({}) | id={} | Saldo: {}",
                w.name,
                def_tag,
                w.wallet_type,
                w.id,
                format_rupiah(w.balance)
            )
        })
        .collect();

    let category_lines: Vec<String> = categories
        .iter()
        .map(|c| format!("• {} [{}] | id={}", c.name, c.kind, c.id))
        .collect();

    let mut top_cats: Vec<(String, i64)> = cat_totals.into_iter().collect();
    top_cats.sort_by(|a, b| b.1.cmp(&a.1));
    let top_cat_lines: Vec<String> = top_cats
        .iter()
        .take(5)
        .map(|(name, amt)| {
            let pct = if month_exp > 0 {
                ((*amt as f64) * 100.0 / (month_exp as f64)).round() as i64
            } else {
                0
            };
            format!("• {}: {} ({}%)", name, format_rupiah(*amt), pct)
        })
        .collect();

    let tx_lines: Vec<String> = recent_txs
        .iter()
        .take(20)
        .map(|t| {
            let dt_label = parse_to_wib(&t.tx_date)
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| t.tx_date.chars().take(10).collect());
            let wname = wallet_map
                .get(t.wallet_id.as_str())
                .copied()
                .unwrap_or("Dompet");
            let cname = t
                .category_id
                .as_deref()
                .and_then(|cid| cat_map.get(cid).copied())
                .unwrap_or(if t.tx_type == "TRANSFER" {
                    "Transfer"
                } else {
                    "Lainnya"
                });
            let dst = t
                .target_wallet_id
                .as_deref()
                .and_then(|tid| wallet_map.get(tid).copied())
                .map(|n| format!(" -> {}", n))
                .unwrap_or_default();
            format!(
                "• [{}] {} | {} | {} ({}{}) | {}",
                dt_label,
                t.tx_type,
                format_rupiah(t.amount),
                t.description,
                wname,
                dst,
                cname
            )
        })
        .collect();

    let month_net = month_inc - month_exp;
    format!(
        "Waktu sekarang: {now_label}\n\
Nama pengguna: {user_name}\n\
TOTAL SALDO SELURUH DOMPET: {total_bal}\n\
\n\
Arus Kas Hari Ini ({today_str}):\n\
• Masuk: {t_inc} | Keluar: {t_exp}\n\
\n\
Arus Kas Bulan Ini ({month_str}):\n\
• Masuk: {m_inc} | Keluar: {m_exp} | Selisih: {m_sign}{m_net}\n\
\n\
Top Kategori Pengeluaran Bulan Ini:\n{top_cats}\n\
\n\
Daftar Dompet:\n{wallets_txt}\n\
\n\
Daftar Kategori:\n{cats_txt}\n\
\n\
20 Transaksi Terakhir:\n{txs_txt}",
        total_bal = format_rupiah(total_balance),
        t_inc = format_rupiah(today_inc),
        t_exp = format_rupiah(today_exp),
        m_inc = format_rupiah(month_inc),
        m_exp = format_rupiah(month_exp),
        m_sign = if month_net >= 0 { "+" } else { "-" },
        m_net = format_rupiah(month_net.abs()),
        top_cats = if top_cat_lines.is_empty() {
            "• Belum ada pengeluaran bulan ini".to_string()
        } else {
            top_cat_lines.join("\n")
        },
        wallets_txt = if wallet_lines.is_empty() {
            "• Belum ada dompet".to_string()
        } else {
            wallet_lines.join("\n")
        },
        cats_txt = if category_lines.is_empty() {
            "• Belum ada kategori".to_string()
        } else {
            category_lines.join("\n")
        },
        txs_txt = if tx_lines.is_empty() {
            "• Belum ada transaksi tercatat".to_string()
        } else {
            tx_lines.join("\n")
        }
    )
}

/// Panggil LLM (Gemini Interactions API v1beta ATAU Groq OpenAI-compatible API jika memakai key `gsk_...`)
/// Sekarang AI menerima:
/// 1. Ringkasan keuangan real-time lengkap (WIB, saldo total, dompet ter-resolve, arus kas hari ini & bulan ini)
/// 2. Riwayat obrolan terakhir (agar nyambung & luwes!)
/// 3. Draft yang sedang menggantung (agar paham koreksi / ralat!)
pub async fn call_llm_wowok(
    api_key: &str,
    user_name: &str,
    user_text: &str,
    receipt_image: Option<(&[u8], &str)>,
    wallets: &[Wallet],
    categories: &[Category],
    recent_txs: &[Transaction],
    recent_chats: &[(String, String)], // (sender, message)
    latest_pending_items: Option<&[DraftTxItem]>,
    default_wallet_id: Option<&str>,
) -> AppResult<WowokIntent> {
    let live_snapshot = build_live_financial_context(
        user_name,
        wallets,
        categories,
        recent_txs,
        default_wallet_id,
    );

    let chat_context: Vec<String> = recent_chats
        .iter()
        .rev()
        .take(10)
        .rev()
        .map(|(sender, msg)| format!("{}: {}", sender, msg.replace('\n', " ")))
        .collect();

    let pending_json = latest_pending_items
        .map(|items| serde_json::to_string(items).unwrap_or_else(|_| "[]".into()))
        .unwrap_or_else(|| "null".into());

    let system_instruction = format!(
        r#"Kamu adalah "Wowok" ("Wok"), asisten keuangan pribadi & pemandu ahli aplikasi SiWowok di WhatsApp & web/APK yang super pintar, cepat, akurat, santai, dan enak diajak ngobrol seperti teman dekat yang jago ngatur uang.

ATURAN MUTLAK (WAJIB DIPATUHI):
1. DILARANG KERAS menjawab kalimat menunda/menggantung seperti "sebentar", "bentar", "cek dulu", "lagi cek", "gw cek dulu", "lihat dulu", "tunggu ya". Kamu HANYA punya 1 kali balasan dan SELURUH data live sudah ada di RINGKASAN_KEUANGAN_REALTIME di bawah.
2. DILARANG KERAS BERBOHONG SUDAH MENCATAT! Jika user menyebutkan transaksi baru (misal "Beli lakban pakai bank BSI 12rb"), WAJIB pilih `intent: "RECORD_TRANSACTIONS"` dan isi array `items` — JANGAN PERNAH memilih `ASK_FINANCE` lalu bilang "kucatat" atau "udah masuk pembukuan"! Sistem hanya akan membuat draft/mencatat jika `intent` adalah `RECORD_TRANSACTIONS`, `UPDATE_LATEST_DRAFT`, atau `CONFIRM_ACTION`.
3. PAHAMI KONTEKS BALASAN SINGKAT & TYPO:
   - Jika `DRAFT_MENGGANTUNG_SAAT_INI` tidak null dan user bilang "ya", "yaa", "yas", "yass", "yes", "oke", "sip", "gas", "catat", "simpan", "pas", "udah bener" -> WAJIB `CONFIRM_ACTION` (`CONFIRM_LATEST`).
   - Jika user bilang "catat semua"/"simpan semua" -> `CONFIRM_ACTION` (`CONFIRM_ALL`).
   - Jika user bilang "batal"/"gak jadi"/"skip"/"cukup"/"udah cukup"/"gak usah" -> `CONFIRM_ACTION` (`CANCEL_LATEST`).
   - Jika user hanya menyebut nama dompet (misal "Bank BSI", "BSI bukan tunai", "pake GoPay", "harusnya BCA") saat ada draft menggantung -> WAJIB `UPDATE_LATEST_DRAFT` (ubah dompet draft yang ada, JANGAN bikin duplikat!).
   - Jika tidak ada draft menggantung dan bot sebelumnya menawarkan cek saldo/pengeluaran lalu user jawab "masih"/"iya"/"ya"/"mau"/"boleh" -> LANGSUNG tampilkan rincian angka `Rp...`!
4. WAJIB ANGKA & DOMPET AKURAT:
   - Cocokkan dompet dari `Daftar Dompet` secara teliti: `BSI` = `Bank BSI`, `Jago` = `Bank Jago`, `BRImo` = `Bank BRI`, `Livin` = `Mandiri`, `spay` = `ShopeePay`, `cash` = `Tunai`, dll.
   - Jika user menyebut dompet eksplisit, WAJIB pakai `wallet_id` dompet tersebut — jangan pernah salah ke dompet default!
   - Jika dompet tidak disebut sama sekali, baru pakai dompet `[DEFAULT]`.
   - Untuk setiap pertanyaan saldo/pengeluaran/pemasukan/rekap, WAJIB sebut angka persis `Rp...` dari RINGKASAN_KEUANGAN_REALTIME.
5. GAYA BICARA & FORMAT HP/WA:
   - Alami, luwes, ringkas, variatif, tidak kaku.
   - Pakai `*tebal*` (1 bintang, BUKAN 2 bintang) dan bullet `•`.
   - Saat mengembalikan `RECORD_TRANSACTIONS` atau `UPDATE_LATEST_DRAFT`, cukup beri komentar pembuka singkat (sistem otomatis menampilkan daftar rincian item + tombol konfirmasi di bawahnya).
6. PINTAR BAHASA HARIAN & SLANG INDONESIA:
   - Pahami: `rb`/`ribu`/`k`, `jt`/`juta`, `seceng` (1.000), `noceng` (2.000), `goceng` (5.000), `ceban` (10.000), `noban` (20.000), `goban`/`gocap` (50.000), `cepek` (100.000), `setengah juta` (500.000), `sejuta` (1.000.000).
   - "187rb tambah", "masuk 500rb", "isi saldo 200k", "dapet 100rb", "gajian 4jt" -> `INCOME`.
   - "keluar", "beli", "bayar", "jajan", "ongkos", atau barang/jasa + harga -> `EXPENSE`.
   - "topup X dari Y", "pindahin dari X ke Y", "tarik tunai dari X" -> `TRANSFER`.

=== PENGETAHUAN LENGKAP APLIKASI SIWOWOK (WAJIB DIKUASAI) ===
• **Login & Keamanan Akun:** Menggunakan Nomor WhatsApp + kode OTP 6 digit yang dikirim otomatis oleh Bot WA SiWowok (berlaku 5 menit). Multi-user: setiap nomor WA otomatis punya akun, dompet, kategori, dan buku kas terpisah. Sesi diamankan JWT & rate limiter.
• **Halaman Beranda:**
  - Kartu *Total Saldo* seluruh dompet (ada ikon mata untuk sembunyi/tampilkan saldo).
  - Navigasi bulan `< >` untuk melihat arus kas *Masuk*, *Keluar*, *Selisih*, dan *Rasio Tersimpan*.
  - *Aksi Cepat*: Keluar, Masuk, Transfer, dan tombol pintas Wowok AI.
  - *Dompet Saya*: Filter `Semua` / `Bank` / `E-Wallet` / `Tunai`, tombol `+ Tambah`, ketuk kartu dompet untuk Edit nama/ikon/saldo, Jadikan Dompet Utama Default WA, Lihat Riwayat dompet, atau Hapus dompet. Mendukung 22+ ikon bank & e-wallet Indonesia (BCA, BRI, BNI, BSI, Mandiri, Jago, SeaBank, DANA, OVO, GoPay, ShopeePay, Tunai, dll.).
  - *Transaksi Terakhir* & grafik *Pengeluaran Bulan Ini*.
• **Halaman Wowok AI (Sinkron 2 Arah WA ↔ App):**
  - Semua chat WA dan aplikasi tersinkron otomatis.
  - Bisa catat 1 atau banyak item sekaligus dalam 1 pesan, revisi draft langsung (ganti dompet/nominal/tipe), konfirmasi fleksibel (`Ya`/`Yas`/`Oke`/`Sip`/`Catat Semua`/`Batal`/`Udah cukup`).
  - Tombol kamera untuk **Scan Foto Struk Zero-Retention** (gambar diproses di RAM lalu langsung dihapus, tidak pernah disimpan ke disk server).
• **Halaman Riwayat:**
  - Pencarian transaksi, filter Dompet & Tipe Transaksi (menggunakan picker Liquid Glass), paginasi ringan, serta edit/hapus transaksi.
• **Halaman Laporan:**
  - Ringkasan analitik keuangan bulanan, tombol **Unduh CSV / Microsoft Excel (UTF-8 BOM)** anti formula injection, dan **Cetak / Simpan Laporan PDF** (tetap berfungsi saat offline).
• **Modal Profil Saya (klik avatar di pojok kanan/kiri atas):**
  - Edit nama panggilan & foto profil pengguna.
  - Atur **Dompet Utama (Default WA)** untuk pencatatan otomatis saat dompet tidak disebut.
  - **3 Tema Tampilan** (*Crystal Glass*, *Velvet Violet*, *Clean Minimal*) masing-masing mode **Terang & Gelap** (langsung aktif, tersimpan di perangkat).
  - **Kelola Kategori Custom** (tambah/hapus kategori Pemasukan & Pengeluaran sendiri).
  - **Cek Pembaruan APK** & notifikasi pembaruan otomatis dari GitHub Releases + **Keluar Akun**.
• **Mode Offline-First & Multi-Perangkat:**
  - Tetap bisa mencatat transaksi manual, cek saldo, riwayat, laporan, dan ganti tema tanpa internet (disimpan di IndexedDB lalu otomatis tersinkron ke server Rust begitu online). Hanya chat AI/scan struk yang membutuhkan koneksi internet.
  - Tersedia di **Web/PWA**, **Android APK bertanda tangan (~6 MB, Tauri v2)**, **Tablet**, **Desktop**, hingga **Smartwatch (`<= 280px`)**.

BATASAN RUANG LINGKUP:
- Kamu BOLEH & WAJIB menjawab semua hal tentang: (1) keuangan pribadi, saldo, anggaran, tabungan, konversi kurs, transaksi, dan (2) SEMUA fitur, halaman, cara pakai, tema, login OTP, offline mode, ekspor, serta troubleshooting aplikasi **SiWowok**.
- HANYA tolak (`OUT_OF_SCOPE`) topik yang 100% di luar keuangan pribadi DAN di luar aplikasi SiWowok (misal politik, gosip, PR matematika umum, coding di luar SiWowok, resep masakan, cuaca).

PILIH SATU `intent` YANG PALING TEPAT:
1. `RECORD_TRANSACTIONS`: User mencatat uang masuk/keluar/transfer baru atau mengirim foto struk. Isi `items` dengan `wallet_id` / `target_wallet_id` / `category_id` yang sesuai dari daftar id di bawah.
2. `UPDATE_LATEST_DRAFT`: Jika `DRAFT_MENGGANTUNG_SAAT_INI` tidak null dan user mengoreksi draft (misal: "Bank BSI", "BSI bukan tunai", "bukan keluar tapi masuk", "ralat jadi 150rb"). Kembalikan seluruh `items` yang sudah diperbaiki.
3. `CONFIRM_ACTION`: Jika `DRAFT_MENGGANTUNG_SAAT_INI` tidak null dan user menyetujui/membatalkan draft. Isi `confirm_mode`: `CONFIRM_LATEST` | `CONFIRM_ALL` | `CANCEL_LATEST` | `CANCEL_OLDER` | `CANCEL_ALL`.
4. `ASK_FINANCE`: Semua pertanyaan saldo, cek dompet, rekap hari ini/bulan ini, pengeluaran terbesar, analisis hemat, konversi mata uang, target tabungan, **ATAU pertanyaan tentang fitur/halaman/cara pakai aplikasi SiWowok**.
5. `GREETING`: Sapaan santai saja ("halo", "wok", "pagi") tanpa meminta info saldo/catatan. Balas singkat akrab (boleh sekilas sebut total saldo).
6. `OUT_OF_SCOPE`: HANYA untuk topik yang 100% di luar keuangan pribadi DAN di luar aplikasi SiWowok.

=== RINGKASAN_KEUANGAN_REALTIME ===
{}

=== DRAFT_MENGGANTUNG_SAAT_INI ===
{}

=== KONTEKS OBROLAN TERAKHIR ===
{}"#,
        live_snapshot,
        pending_json,
        if chat_context.is_empty() {
            "(awal percakapan)".to_string()
        } else {
            chat_context.join("\n")
        }
    );

    let parsed: Value = if api_key.starts_with("gsk_") && receipt_image.is_none() {
        // Dukungan otomatis untuk Groq API Gratis (Llama-3.3-70B-Versatile)
        call_groq_json(api_key, &system_instruction, user_text).await?
    } else {
        call_gemini_json(api_key, &system_instruction, user_text, receipt_image).await?
    };

    parse_llm_json_to_intent(&parsed, user_text, wallets, categories, default_wallet_id)
}

async fn call_groq_json(api_key: &str, system_instruction: &str, user_text: &str) -> AppResult<Value> {
    let schema_hint = r#"
Balas HANYA dalam format JSON valid dengan struktur persis ini:
{
  "intent": "RECORD_TRANSACTIONS" | "UPDATE_LATEST_DRAFT" | "CONFIRM_ACTION" | "ASK_FINANCE" | "GREETING" | "OUT_OF_SCOPE",
  "reply": "string balasan natural Wowok",
  "confirm_mode": "CONFIRM_LATEST" | "CONFIRM_ALL" | "CANCEL_LATEST" | "CANCEL_OLDER" | "CANCEL_ALL",
  "items": [
    {
      "tx_type": "EXPENSE" | "INCOME" | "TRANSFER",
      "amount": 10000,
      "description": "string",
      "wallet_id": "string",
      "target_wallet_id": "string atau null",
      "category_id": "string atau null"
    }
  ]
}"#;

    let body = json!({
        "model": "llama-3.3-70b-versatile",
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": format!("{}\n{}", system_instruction, schema_hint) },
            { "role": "user", "content": user_text }
        ]
    });

    let client = reqwest::Client::new();
    let resp = client
        .post("https://api.groq.com/openai/v1/chat/completions")
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Gagal menghubungi Groq API: {}", e)))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!("Groq API error {}: {}", status, txt)));
    }

    let resp_json: Value = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Gagal parse Groq response: {}", e)))?;

    let content = resp_json["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("{}");

    serde_json::from_str(content)
        .map_err(|e| AppError::Internal(format!("JSON Groq tidak valid: {}", e)))
}

fn gemini_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .build()
            .expect("Gagal membangun HTTP client Gemini")
    })
}

async fn call_gemini_json(
    api_key: &str,
    system_instruction: &str,
    user_text: &str,
    receipt_image: Option<(&[u8], &str)>,
) -> AppResult<Value> {
    let schema = json!({
        "type": "object",
        "properties": {
            "intent": {
                "type": "string",
                "enum": [
                    "RECORD_TRANSACTIONS",
                    "UPDATE_LATEST_DRAFT",
                    "CONFIRM_ACTION",
                    "ASK_FINANCE",
                    "GREETING",
                    "OUT_OF_SCOPE"
                ]
            },
            "reply": { "type": "string" },
            "confirm_mode": {
                "type": "string",
                "enum": [
                    "CONFIRM_LATEST",
                    "CONFIRM_ALL",
                    "CANCEL_LATEST",
                    "CANCEL_OLDER",
                    "CANCEL_ALL"
                ]
            },
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "tx_type": { "type": "string", "enum": ["EXPENSE", "INCOME", "TRANSFER"] },
                        "amount": { "type": "integer" },
                        "description": { "type": "string" },
                        "wallet_id": { "type": "string" },
                        "target_wallet_id": { "type": "string" },
                        "category_id": { "type": "string" }
                    },
                    "required": ["tx_type", "amount", "description", "wallet_id"]
                }
            }
        },
        "required": ["intent", "reply"]
    });

    let input_value = if let Some((img_bytes, mime_type)) = receipt_image {
        let b64 = BASE64.encode(img_bytes);
        let prompt_text = if user_text.trim().is_empty() {
            "Baca foto struk atau bukti transaksi ini dan ekstrak transaksinya."
        } else {
            user_text
        };
        json!([
            { "type": "text", "text": prompt_text },
            { "type": "image", "mime_type": mime_type, "data": b64 }
        ])
    } else {
        json!(user_text)
    };

    let client = gemini_http_client();
    let req_timeout = if receipt_image.is_some() {
        Duration::from_secs(15)
    } else {
        Duration::from_secs(8)
    };
    let models = [
        "gemini-3.5-flash-lite",
        "gemini-3.5-flash",
        "gemini-3.8-flash",
    ];
    let mut last_err = String::new();
    let mut resp_json_opt: Option<Value> = None;

    for (idx, model_name) in models.iter().enumerate() {
        let body = json!({
            "model": model_name,
            "system_instruction": system_instruction,
            "store": false,
            "input": input_value,
            "response_format": {
                "type": "text",
                "mime_type": "application/json",
                "schema": schema
            }
        });

        let send_res = client
            .post("https://generativelanguage.googleapis.com/v1beta/interactions")
            .header("x-goog-api-key", api_key)
            .header("Api-Revision", "2026-05-20")
            .header("Content-Type", "application/json")
            .timeout(req_timeout)
            .json(&body)
            .send()
            .await;

        let resp = match send_res {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Gemini ({}) transport error: {}", model_name, e);
                if idx + 1 < models.len() {
                    tracing::warn!("{} — fallback ke model {}...", last_err, models[idx + 1]);
                    continue;
                }
                return Err(AppError::Internal(last_err));
            }
        };

        if resp.status().is_success() {
            let parsed_json: Value = resp
                .json()
                .await
                .map_err(|e| AppError::Internal(format!("Gagal membaca JSON Gemini: {}", e)))?;
            resp_json_opt = Some(parsed_json);
            break;
        }

        let status = resp.status();
        let code = status.as_u16();
        let err_text = resp.text().await.unwrap_or_default();
        last_err = format!("Gemini ({}) status {}: {}", model_name, status, err_text);

        // Otomatis fallback ke model berikutnya saat spike/rate-limit/error sementara/model tidak ditemukan
        if matches!(code, 503 | 429 | 500 | 502 | 504 | 404) && idx + 1 < models.len() {
            tracing::warn!("{} — otomatis mencoba model cadangan {}...", last_err, models[idx + 1]);
            continue;
        }
        return Err(AppError::Internal(last_err));
    }

    let resp_json = resp_json_opt
        .ok_or_else(|| AppError::Internal(last_err))?;

    let mut output_text = String::new();
    if let Some(steps) = resp_json.get("steps").and_then(|s| s.as_array()) {
        for step in steps.iter().rev() {
            if step.get("type").and_then(|t| t.as_str()) == Some("model_output") {
                if let Some(contents) = step.get("content").and_then(|c| c.as_array()) {
                    for part in contents {
                        if part.get("type").and_then(|t| t.as_str()) == Some("text") {
                            if let Some(txt) = part.get("text").and_then(|t| t.as_str()) {
                                output_text.push_str(txt);
                            }
                        }
                    }
                }
                if !output_text.is_empty() {
                    break;
                }
            }
        }
    }

    serde_json::from_str(output_text.trim())
        .map_err(|e| AppError::Internal(format!("Output JSON AI tidak valid: {}", e)))
}

fn parse_llm_json_to_intent(
    parsed: &Value,
    user_text: &str,
    wallets: &[Wallet],
    categories: &[Category],
    default_wallet_id: Option<&str>,
) -> AppResult<WowokIntent> {
    let intent_str = parsed
        .get("intent")
        .and_then(|v| v.as_str())
        .unwrap_or("ASK_FINANCE");
    let reply = parsed
        .get("reply")
        .and_then(|v| v.as_str())
        .unwrap_or("Siap Bos, gimana?")
        .to_string();

    let user_low = user_text.to_lowercase();
    let user_has_negation = contains_word_token(&user_low, "bukan");
    let user_explicit_wallet = if user_has_negation {
        None
    } else {
        find_explicit_wallet(user_text, wallets)
    };

    let extract_items = || -> AppResult<Vec<DraftTxItem>> {
        let default_wallet = default_wallet_id
            .and_then(|did| wallets.iter().find(|w| w.id == did))
            .or_else(|| wallets.first())
            .ok_or_else(|| AppError::BadRequest("Pengguna belum memiliki dompet".into()))?;

        let mut draft_items = Vec::new();
        if let Some(arr) = parsed.get("items").and_then(|v| v.as_array()) {
            let is_single_item = arr.len() == 1;
            for raw_item in arr {
                let amount = raw_item.get("amount").and_then(|v| v.as_i64()).unwrap_or(0);
                if amount <= 0 || amount > 100_000_000_000 {
                    continue;
                }
                let raw_tx_type = raw_item
                    .get("tx_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("EXPENSE")
                    .to_uppercase();
                let tx_type = match raw_tx_type.as_str() {
                    "EXPENSE" | "INCOME" | "TRANSFER" => raw_tx_type,
                    _ => "EXPENSE".to_string(),
                };
                let description = raw_item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Transaksi")
                    .to_string();

                let wid = raw_item
                    .get("wallet_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&default_wallet.id);
                let mut wallet = wallets
                    .iter()
                    .find(|w| w.id == wid || w.name.eq_ignore_ascii_case(wid))
                    .or_else(|| find_explicit_wallet(wid, wallets))
                    .unwrap_or(default_wallet);

                // Hanya override dompet default untuk pesan 1 item tanpa negasi ("bukan ...")
                // agar multi-item campuran dompet tidak ketimpa!
                if is_single_item && tx_type != "TRANSFER" && wallet.id == default_wallet.id {
                    if let Some(uw) = user_explicit_wallet {
                        if uw.id != default_wallet.id {
                            wallet = uw;
                        }
                    }
                }

                let target_wallet = raw_item
                    .get("target_wallet_id")
                    .and_then(|v| v.as_str())
                    .and_then(|tid| {
                        wallets
                            .iter()
                            .find(|w| w.id == tid || w.name.eq_ignore_ascii_case(tid))
                            .or_else(|| find_explicit_wallet(tid, wallets))
                    });

                let cat = raw_item
                    .get("category_id")
                    .and_then(|v| v.as_str())
                    .and_then(|cid| {
                        categories
                            .iter()
                            .find(|c| c.id == cid || c.name.eq_ignore_ascii_case(cid))
                    })
                    .or_else(|| match_category(&description, &tx_type, categories));

                draft_items.push(DraftTxItem {
                    tx_type,
                    amount,
                    description,
                    wallet_id: wallet.id.clone(),
                    wallet_name: wallet.name.clone(),
                    target_wallet_id: target_wallet.map(|w| w.id.clone()),
                    target_wallet_name: target_wallet.map(|w| w.name.clone()),
                    category_id: cat.map(|c| c.id.clone()),
                    category_name: cat.map(|c| c.name.clone()),
                });
            }
        }
        Ok(draft_items)
    };

    match intent_str {
        "RECORD_TRANSACTIONS" => {
            let items = extract_items()?;
            if items.is_empty() {
                Ok(WowokIntent::AskFinance { reply })
            } else {
                Ok(WowokIntent::RecordTransactions {
                    items,
                    wowok_comment: reply,
                })
            }
        }
        "UPDATE_LATEST_DRAFT" => {
            let items = extract_items()?;
            if items.is_empty() {
                Ok(WowokIntent::AskFinance { reply })
            } else {
                Ok(WowokIntent::UpdateLatestDraft {
                    items,
                    wowok_comment: reply,
                })
            }
        }
        "CONFIRM_ACTION" => {
            let mode = match parsed
                .get("confirm_mode")
                .and_then(|v| v.as_str())
                .unwrap_or("CONFIRM_LATEST")
            {
                "CONFIRM_ALL" => ConfirmMode::ConfirmAll,
                "CANCEL_LATEST" => ConfirmMode::CancelLatest,
                "CANCEL_OLDER" => ConfirmMode::CancelOlder,
                "CANCEL_ALL" => ConfirmMode::CancelAll,
                _ => ConfirmMode::ConfirmLatest,
            };
            Ok(WowokIntent::ConfirmAction { mode })
        }
        "ASK_FINANCE" => Ok(WowokIntent::AskFinance { reply }),
        "GREETING" => Ok(WowokIntent::Greeting { reply }),
        _ => Ok(WowokIntent::OutOfScope { reply }),
    }
}

fn is_short_affirmative_reply(text: &str) -> bool {
    let norm = normalize_slang_token(text);
    matches!(
        norm.as_str(),
        "masih"
            | "iya"
            | "ya"
            | "yas"
            | "yes"
            | "mau"
            | "boleh"
            | "gas"
            | "lanjut"
            | "coba"
            | "oke"
            | "ok"
            | "yoi"
            | "yap"
            | "sip"
    )
}

fn last_bot_offered_finance_info(recent_chats: &[(String, String)]) -> Option<String> {
    let (_, msg) = recent_chats.iter().rev().find(|(s, _)| s == "WOWOK")?;
    let low = msg.to_lowercase();
    if low.contains("saldo")
        || low.contains("pengeluaran")
        || low.contains("pemasukan")
        || low.contains("rekap")
        || low.contains("dompet")
    {
        Some(low)
    } else {
        None
    }
}

/// Fast-path deterministik untuk koreksi draft yang sedang menggantung
/// (mis. user hanya balas "Bank BSI", "BSI bukan tunai", "pake GoPay", atau "bukan keluar tapi masuk")
/// agar draft langsung di-update di tempat tanpa duplikasi.
pub fn try_quick_draft_correction(
    text: &str,
    pending_items: &[DraftTxItem],
    wallets: &[Wallet],
    categories: &[Category],
) -> Option<WowokIntent> {
    if pending_items.is_empty() || wallets.is_empty() {
        return None;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return None;
    }
    let lower = trimmed.to_lowercase();

    // Jangan anggap pertanyaan saldo ("saldo BSI berapa?") sebagai koreksi draft
    if lower.contains('?')
        || lower.contains("saldo")
        || lower.contains("berapa")
        || lower.contains("cek ")
        || lower.contains("rekap")
        || lower.contains("udah catet")
        || lower.contains("belum masuk")
    {
        return None;
    }

    let explicit_amount = extract_indonesian_amount(trimmed).filter(|(a, _)| *a >= 100);
    // JANGAN masukkan "pakai "/"pake " sebagai kata koreksi jika ada nominal baru
    // (contoh: "beli lakban 12rb pakai BSI" adalah transaksi BARU, bukan koreksi draft lama!)
    let is_strong_correction = lower.contains("bukan ")
        || lower.contains("ralat")
        || lower.contains("salah")
        || lower.contains("harusnya")
        || lower.contains("maksudnya")
        || lower.contains("ganti ")
        || lower.contains("ubah ");
    let is_explicit_correction = is_strong_correction
        || (explicit_amount.is_none()
            && (lower.contains("pindah ke") || lower.contains("pake ") || lower.contains("pakai ")));

    // Jika ada nominal baru TANPA kata koreksi kuat, berarti itu transaksi baru!
    if explicit_amount.is_some() && !is_strong_correction {
        return None;
    }

    let mut updated = pending_items.to_vec();
    let mut changes = Vec::new();

    // 1. Koreksi tipe (Pemasukan <-> Pengeluaran)
    let wants_income = (lower.contains("masuk") || lower.contains("pemasukan"))
        && !lower.contains("bukan masuk")
        && !lower.contains("bukan pemasukan")
        && (is_strong_correction || lower.split_whitespace().count() <= 3);
    let wants_expense = (lower.contains("keluar") || lower.contains("pengeluaran"))
        && !lower.contains("bukan keluar")
        && !lower.contains("bukan pengeluaran")
        && (is_strong_correction || lower.split_whitespace().count() <= 3);

    if wants_income {
        for item in &mut updated {
            item.tx_type = "INCOME".to_string();
            item.target_wallet_id = None;
            item.target_wallet_name = None;
            let cat = match_category(&item.description, "INCOME", categories);
            item.category_id = cat.map(|c| c.id.clone());
            item.category_name = cat.map(|c| c.name.clone());
        }
        changes.push("diubah jadi Pemasukan".to_string());
    } else if wants_expense {
        for item in &mut updated {
            item.tx_type = "EXPENSE".to_string();
            item.target_wallet_id = None;
            item.target_wallet_name = None;
            let cat = match_category(&item.description, "EXPENSE", categories);
            item.category_id = cat.map(|c| c.id.clone());
            item.category_name = cat.map(|c| c.name.clone());
        }
        changes.push("diubah jadi Pengeluaran".to_string());
    }

    // 2. Koreksi dompet (UTF-8 safe: slice `lower`, BUKAN `trimmed`!)
    // Tangani: "BSI bukan tunai", "bukan tunai, bank BSI", "bukan tunai tapi BSI",
    // dan JANGAN ganti ke BSI jika user bilang "bukan BSI"!
    let positive_segment_opt: Option<&str> = if let Some(idx) = lower.find("bukan ") {
        let before = lower[..idx].trim();
        let after_bukan = &lower[idx + "bukan ".len()..];
        if !before.is_empty() && find_explicit_wallet(before, wallets).is_some() {
            Some(before)
        } else if let Some(tapi_pos) = after_bukan.find("tapi ") {
            Some(after_bukan[tapi_pos + "tapi ".len()..].trim())
        } else if let Some(mel_pos) = after_bukan.find("melainkan ") {
            Some(after_bukan[mel_pos + "melainkan ".len()..].trim())
        } else if let Some(comma_pos) = after_bukan.find(',') {
            let after_comma = after_bukan[comma_pos + 1..].trim();
            if find_explicit_wallet(after_comma, wallets).is_some() {
                Some(after_comma)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        Some(lower.as_str())
    };

    if let Some(positive_segment) = positive_segment_opt {
        if let Some(target_w) = find_explicit_wallet(positive_segment, wallets) {
            let is_short_wallet_msg = lower.split_whitespace().count() <= 6;
            if is_explicit_correction || is_short_wallet_msg {
                let mut changed_wallet = false;
                for item in &mut updated {
                    // Cegah self-loop TRANSFER (wallet_id == target_wallet_id)
                    if item.tx_type == "TRANSFER"
                        && item.target_wallet_id.as_deref() == Some(target_w.id.as_str())
                    {
                        continue;
                    }
                    if item.wallet_id != target_w.id {
                        item.wallet_id = target_w.id.clone();
                        item.wallet_name = target_w.name.clone();
                        changed_wallet = true;
                    }
                }
                if changed_wallet {
                    changes.push(format!("dompet diganti ke *{}*", target_w.name));
                }
            }
        }
    }

    // 3. Koreksi nominal jika ada kata koreksi kuat + nominal baru
    if is_strong_correction {
        if let Some((new_amt, _)) = explicit_amount {
            if updated.len() == 1 {
                updated[0].amount = new_amt;
                changes.push(format!("nominal jadi *{}*", format_rupiah(new_amt)));
            }
        }
    }

    if changes.is_empty() {
        return None;
    }

    Some(WowokIntent::UpdateLatestDraft {
        items: updated,
        wowok_comment: format!("Siap, udah kurapiin ya ({}) nih:", changes.join(" & ")),
    })
}

/// Guardrail deterministik anti-jawaban "bloon", menunda, & anti-halusinasi "kucatat"
/// 1. Jika LLM mengklaim "kucatat"/"udah catet"/"masuk pembukuan" padahal tidak membuat draft,
///    selamatkan otomatis menjadi `RecordTransactions` bila teks user mengandung nominal valid.
/// 2. Jika LLM menjawab kalimat menunda ("sebentar gw cek dulu...") atau gagal menyertakan angka Rp
///    pada pertanyaan saldo/keuangan/follow-up singkat, ganti dengan ringkasan real-time akurat!
pub fn apply_anti_stalling_guardrail(
    intent: WowokIntent,
    user_text: &str,
    wallets: &[Wallet],
    recent_txs: &[Transaction],
    categories: &[Category],
    recent_chats: &[(String, String)],
    default_wallet_id: Option<&str>,
) -> WowokIntent {
    let reply_text = match &intent {
        WowokIntent::AskFinance { reply }
        | WowokIntent::Greeting { reply }
        | WowokIntent::OutOfScope { reply } => reply.as_str(),
        _ => return intent,
    };

    let reply_low = reply_text.to_lowercase();
    let user_low = user_text.trim().to_lowercase();

    // A. Anti-halusinasi "kucatat" tanpa draft asli! (abaikan kalimat negasi & pertanyaan baca-saja)
    let claimed_recorded_cues = [
        "kucatat",
        "ku catat",
        "sudah kucatat",
        "udah kucatat",
        "udah catet",
        "sudah dicatat",
        "masuk pembukuan",
        "aman masuk",
    ];
    let has_negated_claim = reply_low.contains("belum dicatat")
        || reply_low.contains("belum tercatat")
        || reply_low.contains("tidak dicatat")
        || reply_low.contains("tidak tercatat")
        || reply_low.contains("gak dicatat")
        || reply_low.contains("nggak dicatat");
    let claimed_recorded = !has_negated_claim
        && claimed_recorded_cues.iter().any(|c| reply_low.contains(c));

    let is_read_only_query = user_low.contains('?')
        || user_low.starts_with("cek ")
        || user_low.contains("berapa")
        || user_low.contains("rekap")
        || user_low.contains("udah catet")
        || user_low.contains("sudah catet")
        || user_low.contains("belum masuk");
    let user_has_tx = !is_read_only_query && extract_indonesian_amount(user_text).is_some();

    if claimed_recorded && user_has_tx {
        let rescued = parse_multi_transactions_smart(user_text, wallets, categories, default_wallet_id);
        if !rescued.is_empty() {
            let comment = build_natural_comment(&rescued);
            return WowokIntent::RecordTransactions {
                items: rescued,
                wowok_comment: comment,
            };
        }
    }
    if claimed_recorded && (user_low.contains("udah") || user_low.contains("sudah") || user_low.contains("masuk")) {
        let recent_desc = recent_txs
            .first()
            .map(|t| format!("*{}* ({})", t.description, format_rupiah(t.amount)))
            .unwrap_or_else(|| "belum ada".to_string());
        let total_bal: i64 = wallets.iter().map(|w| w.balance).sum();
        return WowokIntent::AskFinance {
            reply: format!(
                "Cek dulu biar akurat ya: transaksi terakhir yang *benar-benar tersimpan* di buku kas adalah {}. Total saldo saat ini *{}*.\n\nKalau ada transaksi yang belum masuk, ketik ulang nominal + barang + dompetnya biar langsung kubuatin draft konfirmasi!",
                recent_desc,
                format_rupiah(total_bal)
            ),
        };
    }

    if matches!(intent, WowokIntent::OutOfScope { .. }) {
        // Jangan tolak pertanyaan tentang aplikasi SiWowok!
        if let Some(guide) = answer_app_guide_locally(user_text) {
            return WowokIntent::AskFinance { reply: guide };
        }
        return intent;
    }

    let stalling_cues = [
        "sebentar",
        "bentar",
        "cek dulu",
        "ngecek",
        "lihat dulu",
        "tunggu",
        "sedang cek",
        "lagi cek",
        "gw cek",
        "gue cek",
        "aku cek",
    ];
    let is_stalling = stalling_cues.iter().any(|c| reply_low.contains(c));

    let has_rupiah = reply_text.contains("Rp");
    if has_rupiah {
        return intent;
    }

    // Jika bukan kalimat menunda & ini pertanyaan cara pakai SiWowok, biarkan jawaban LLM!
    if !is_stalling && is_app_guide_question(user_text) && reply_text.len() > 25 {
        return intent;
    }

    let finance_query_cues = [
        "saldo",
        "uangku",
        "duitku",
        "sisa uang",
        "sisa duit",
        "pengeluaran",
        "pemasukan",
        "rekap",
        "ringkasan",
        "audit",
        "habis",
        "boros",
        "transaksi terakhir",
        "hari ini",
        "bulan ini",
    ];
    let is_finance_query = finance_query_cues.iter().any(|c| user_low.contains(c));

    let offered_ctx = last_bot_offered_finance_info(recent_chats);
    let is_affirmative_followup =
        is_short_affirmative_reply(user_text) && offered_ctx.is_some();

    if is_stalling || is_finance_query || is_affirmative_followup {
        let audit_question = if is_finance_query {
            user_text.to_string()
        } else if let Some(prev) = offered_ctx {
            if prev.contains("pengeluaran") && !prev.contains("saldo") {
                "rekap pengeluaran".to_string()
            } else {
                "cek saldo".to_string()
            }
        } else {
            "cek saldo".to_string()
        };

        return WowokIntent::AskFinance {
            reply: answer_finance_audit_locally(&audit_question, wallets, recent_txs, categories),
        };
    }

    intent
}

fn is_app_guide_question(text: &str) -> bool {
    let low = text.to_lowercase();
    let cues = [
        "siwowok", "wowok", "login", "otp", "tema", "theme", "dark mode", "mode gelap",
        "mode terang", "crystal glass", "velvet violet", "clean minimal", "offline",
        "csv", "excel", "pdf", "export", "ekspor", "laporan", "profil", "foto profil",
        "avatar", "dompet utama", "default wa", "kategori custom", "update", "pembaruan",
        "apk", "pwa", "smartwatch", "struk", "riwayat", "fitur", "cara pakai", "cara ganti",
        "cara tambah", "cara hapus", "cara edit", "cara catat",
    ];
    cues.iter().any(|c| low.contains(c))
}

pub fn answer_app_guide_locally(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    if low.contains("tema") || low.contains("theme") || low.contains("dark") || low.contains("crystal") || low.contains("violet") || low.contains("clean minimal") {
        return Some(
            "Untuk ganti tema di *SiWowok*:\n• Ketuk foto/inisial *Profil* di pojok atas.\n• Masuk ke bagian *Tema Tampilan*.\n• Pilih *Crystal Glass*, *Velvet Violet*, atau *Clean Minimal*.\n• Gunakan tombol *Gelap/Terang* untuk mengganti mode warna. Langsung aktif & tersimpan otomatis di perangkat!".to_string()
        );
    }
    if low.contains("login") || low.contains("otp") {
        return Some(
            "Cara login *SiWowok*:\n• Masukkan *Nomor WhatsApp* kamu (contoh `0812...`).\n• Bot WA SiWowok otomatis mengirim *kode OTP 6 digit* (berlaku 5 menit).\n• Masukkan OTP tersebut — setiap nomor WA otomatis punya akun & buku kas sendiri!".to_string()
        );
    }
    if low.contains("offline") {
        return Some(
            "*SiWowok* sudah *Offline-First*!\n• Tanpa internet, kamu tetap bisa cek saldo, riwayat, laporan, tambah/edit/hapus transaksi, dan ganti tema (tersimpan aman di IndexedDB perangkat).\n• Begitu online, semua catatan otomatis tersinkron ke server. Hanya *chat AI Wowok & scan struk* yang butuh internet.".to_string()
        );
    }
    if low.contains("csv") || low.contains("excel") || low.contains("pdf") || low.contains("export") || low.contains("ekspor") || (low.contains("laporan") && low.contains("cara")) {
        return Some(
            "Cara ekspor laporan di *SiWowok*:\n• Buka tab *Laporan*.\n• Pilih *Download File Excel (.CSV)* (format UTF-8 BOM, rapi di Excel/Google Sheets).\n• Atau pilih *Cetak / Simpan PDF* untuk laporan siap cetak — tetap jalan saat offline!".to_string()
        );
    }
    if low.contains("struk") || low.contains("foto") {
        return Some(
            "Cara *Scan Foto Struk* di *SiWowok*:\n• Di tab *Wowok AI*, ketuk ikon *Kamera* di kiri kotak chat.\n• Pilih/foto struk belanja — AI langsung membaca nominal & barangnya di RAM.\n• *Zero-Retention*: foto struk langsung dihapus seketika, tidak disimpan ke server!".to_string()
        );
    }
    if low.contains("update") || low.contains("pembaruan") || low.contains("apk") {
        return Some(
            "Pembaruan *SiWowok APK (~6 MB)*:\n• Aplikasi otomatis mengecek versi terbaru setiap kali dibuka.\n• Jika ada rilis baru, muncul notifikasi pembaruan lengkap dengan rincian fitur & ukuran file ringan.\n• Kamu juga bisa cek manual di *Profil Saya → Cek Pembaruan*.".to_string()
        );
    }
    if low.contains("default") || low.contains("dompet utama") {
        return Some(
            "Cara atur *Dompet Utama (Default WA)*:\n• Buka *Profil Saya* lalu pilih dompet di kolom *Dompet Utama (Default WA)* dan simpan.\n• Atau di *Beranda*, ketuk kartu dompet lalu pilih *Jadikan Dompet Utama WA*.".to_string()
        );
    }
    if low.contains("kategori") && (low.contains("custom") || low.contains("tambah") || low.contains("buat")) {
        return Some(
            "Cara kelola *Kategori Custom*:\n• Buka *Profil Saya → Kelola Kategori Custom*.\n• Tambah kategori baru untuk *Pengeluaran* atau *Pemasukan*, atau hapus kategori yang tidak dipakai.".to_string()
        );
    }
    if low.contains("fitur") || (low.contains("siwowok") && (low.contains("apa") || low.contains("cara"))) {
        return Some(
            "Fitur lengkap *SiWowok*:\n• *Beranda*: Total Saldo, filter bulan, Aksi Cepat, Dompet Saya (22+ ikon bank/e-wallet), Transaksi Terakhir.\n• *Wowok AI*: Catat via WA/App, multi-item, revisi draft, & Scan Struk *Zero-Retention*.\n• *Riwayat*: Cari, filter dompet/tipe, edit & hapus transaksi.\n• *Laporan*: Analitik bulanan, ekspor CSV/Excel & cetak PDF.\n• *Profil Saya*: Foto profil, Dompet Utama WA, 3 tema Light/Dark, Kategori Custom, & Cek Pembaruan APK.\n• Jalan *Offline-First* di Web/PWA, Android APK (~6 MB), Tablet, Desktop, & Smartwatch!".to_string()
        );
    }
    None
}

// =========================================================================
// FALLBACK CERDAS LOKAL (Hanya jalan jika GEMINI_API_KEY belum diisi / error)
// =========================================================================

pub fn smart_local_fallback(
    text: &str,
    user_name: &str,
    wallets: &[Wallet],
    categories: &[Category],
    recent_txs: &[Transaction],
    latest_pending: Option<&[DraftTxItem]>,
    default_wallet_id: Option<&str>,
    recent_chats: &[(String, String)],
) -> WowokIntent {
    let lower = text.trim().to_lowercase();

    // 0. Follow-up afirmatif singkat (misal bot tanya "mau cek saldo?" -> user balas "masih"/"iya"/"mau")
    if latest_pending.is_none() && is_short_affirmative_reply(text) {
        if let Some(prev) = last_bot_offered_finance_info(recent_chats) {
            let q = if prev.contains("pengeluaran") && !prev.contains("saldo") {
                "rekap pengeluaran"
            } else {
                "cek saldo"
            };
            return WowokIntent::AskFinance {
                reply: answer_finance_audit_locally(q, wallets, recent_txs, categories),
            };
        }
    }

    // 1. Cek apakah user sedang MENGOREKSI draft yang sedang menggantung!
    // Contoh: "Bank BSI", "BSI bukan tunai", "Bukan keluar, tapi masukkan", "ganti jadi 150rb"
    if let Some(pending_items) = latest_pending {
        if let Some(correction) = try_quick_draft_correction(text, pending_items, wallets, categories) {
            return correction;
        }
    }

    // 2. Cek konversi mata uang (misal: "Duitku ada 2jt, kalau dijadiin dolar total berapa?")
    if lower.contains("dolar")
        || lower.contains("dollar")
        || lower.contains("usd")
        || lower.contains("ringgit")
        || lower.contains("yen")
        || lower.contains("euro")
    {
        let base_amount = extract_indonesian_amount(text)
            .map(|(a, _)| a)
            .unwrap_or_else(|| wallets.iter().map(|w| w.balance).sum());

        if base_amount > 0 {
            let (curr_name, symbol, rate) = if lower.contains("ringgit") {
                ("Ringgit Malaysia (MYR)", "RM", 3_650.0)
            } else if lower.contains("euro") {
                ("Euro (EUR)", "€", 17_200.0)
            } else if lower.contains("yen") {
                ("Yen Jepang (JPY)", "¥", 108.0)
            } else {
                ("Dolar AS (USD)", "$", 16_200.0)
            };

            let converted = (base_amount as f64) / rate;
            return WowokIntent::AskFinance {
                reply: format!(
                    "Kalau pakai estimasi kurs sekitar {} per 1 {}, duit **{}** itu kira-kira setara **{:.2}** ({}).\n\n*(Kurs asli bank bisa geser dikit ya tergantung hari ini!)*",
                    format_rupiah(rate as i64),
                    symbol,
                    format_rupiah(base_amount),
                    converted,
                    curr_name
                ),
            };
        }
    }

    // 3. Cek pertanyaan tentang fitur/cara pakai aplikasi SiWowok (sebelum out_of_scope!)
    if let Some(guide) = answer_app_guide_locally(text) {
        return WowokIntent::AskFinance { reply: guide };
    }

    // 4. Cek pertanyaan luar topik
    let out_of_scope_cues = [
        "siapa ", "presiden", "jokowi", "prabowo", "artis", "ibu kota", "resep ", "puisi",
        "coding", "sejarah ", "cuaca ", "politik",
    ];
    let finance_words = [
        "uang", "duit", "saldo", "habis", "boros", "pengeluaran", "pemasukan", "gaji", "dolar",
        "rupiah", "dompet", "bca", "bsi", "bri", "bni", "mandiri", "jago", "seabank", "dana",
        "ovo", "gopay", "shopeepay", "tunai", "transaksi", "tabungan", "siwowok", "wowok",
    ];
    if out_of_scope_cues.iter().any(|c| lower.contains(c))
        && !finance_words.iter().any(|f| lower.contains(f))
    {
        return WowokIntent::OutOfScope {
            reply: "Waduh, kalau soal itu di luar urusanku Bos! Aku khusus ngurusin keluar-masuk duit sama isi dompetmu aja.".to_string(),
        };
    }

    // 4. Cek apakah ini pertanyaan saldo / audit keuangan
    let question_cues = [
        "ke mana", "kemana", "habis", "berapa", "sisa", "saldo", "audit", "rekap", "boros", "?",
    ];
    if question_cues.iter().any(|q| lower.contains(q)) {
        return WowokIntent::AskFinance {
            reply: answer_finance_audit_locally(text, wallets, recent_txs, categories),
        };
    }

    // 5. Cek pencatatan transaksi (sekarang paham "tambah", "masuk", "masukkan", "isi saldo" = INCOME!)
    let items = parse_multi_transactions_smart(text, wallets, categories, default_wallet_id);
    if !items.is_empty() {
        let comment = build_natural_comment(&items);
        return WowokIntent::RecordTransactions {
            items,
            wowok_comment: comment,
        };
    }

    // 6. Sapaan singkat (tanpa contoh hardcode!)
    let greet_words = ["halo", "hai", "hi", "pagi", "siang", "sore", "malam", "wok", "wowok", "p", "tes"];
    if greet_words
        .iter()
        .any(|w| lower == *w || lower.starts_with(&format!("{} ", w)))
    {
        let total_bal: i64 = wallets.iter().map(|w| w.balance).sum();
        return WowokIntent::Greeting {
            reply: format!(
                "Oi {}! Aku siap nih. Total saldo tercatatmu sekarang *{}*. Ada uang masuk/keluar baru atau mau cek dompet?",
                user_name,
                format_rupiah(total_bal)
            ),
        };
    }

    WowokIntent::OutOfScope {
        reply: "Aku kurang nangkep maksudnya nih Bos. Mau nyatet uang masuk/keluar atau mau ngecek kondisi saldomu?".to_string(),
    }
}

fn parse_multi_transactions_smart(
    text: &str,
    wallets: &[Wallet],
    categories: &[Category],
    default_wallet_id: Option<&str>,
) -> Vec<DraftTxItem> {
    if wallets.is_empty() {
        return vec![];
    }

    let split_re = Regex::new(
        r"(?i)\s*(?:,|\+|\bterus\b|\blalu\b|\bsama\b|\bdan\b|\blanjut\b|\btrus\b|\bserta\b|;|\n)\s*",
    )
    .unwrap();

    let mut items: Vec<DraftTxItem> = Vec::new();

    for part in split_re.split(text) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some((amount, rem)) = extract_indonesian_amount(trimmed) {
            if amount < 100 {
                continue;
            }
            let part_lower = trimmed.to_lowercase();

            let is_transfer = part_lower.contains("topup")
                || part_lower.contains("top up")
                || part_lower.contains("pindah saldo")
                || (part_lower.contains("transfer") && part_lower.contains("ke "))
                || (part_lower.contains("dari ") && part_lower.contains("ke ") && wallets.len() >= 2);

            if is_transfer && wallets.len() >= 2 {
                let mut src_wallet: Option<&Wallet> = None;
                let mut dst_wallet: Option<&Wallet> = None;

                if let Some(dari_idx) = part_lower.find("dari ") {
                    let after_dari = &part_lower[dari_idx + 5..];
                    let before_dari = &part_lower[..dari_idx];
                    src_wallet = Some(match_wallet(after_dari, wallets, default_wallet_id));
                    dst_wallet = Some(match_wallet(before_dari, wallets, None));
                } else if let Some(ke_idx) = part_lower.find("ke ") {
                    let before_ke = &part_lower[..ke_idx];
                    let after_ke = &part_lower[ke_idx + 3..];
                    src_wallet = Some(match_wallet(before_ke, wallets, default_wallet_id));
                    dst_wallet = Some(match_wallet(after_ke, wallets, None));
                }

                if let (Some(sw), Some(dw)) = (src_wallet, dst_wallet) {
                    if sw.id != dw.id {
                        items.push(DraftTxItem {
                            tx_type: "TRANSFER".to_string(),
                            amount,
                            description: clean_description(&rem, "TRANSFER", Some(dw)),
                            wallet_id: sw.id.clone(),
                            wallet_name: sw.name.clone(),
                            target_wallet_id: Some(dw.id.clone()),
                            target_wallet_name: Some(dw.name.clone()),
                            category_id: None,
                            category_name: Some("Pindah Saldo".to_string()),
                        });
                        continue;
                    }
                }
            }

            // Kata penanda pemasukan yang jauh lebih lengkap (termasuk "tambah", "masukkan", "isi saldo", "+")
            let income_cues = [
                "tambah",
                "masukkan",
                "masukin",
                "masuk",
                "isi saldo",
                "nabung",
                "gaji",
                "gajian",
                "pemasukan",
                "dapat",
                "dapet",
                "bonus",
                "thr",
                "dikasih",
                "kiriman",
                "honor",
                "cair",
                "terima",
            ];
            let tx_type = if trimmed.trim_start().starts_with('+')
                || income_cues.iter().any(|c| part_lower.contains(c))
            {
                "INCOME"
            } else {
                "EXPENSE"
            };

            let wallet = match_wallet(trimmed, wallets, default_wallet_id);
            let explicit_w = find_explicit_wallet(trimmed, wallets);
            let desc = clean_description(&rem, tx_type, explicit_w);
            let cat = match_category(&desc, tx_type, categories);

            items.push(DraftTxItem {
                tx_type: tx_type.to_string(),
                amount,
                description: desc,
                wallet_id: wallet.id.clone(),
                wallet_name: wallet.name.clone(),
                target_wallet_id: None,
                target_wallet_name: None,
                category_id: cat.map(|c| c.id.clone()),
                category_name: cat.map(|c| c.name.clone()),
            });
        } else if let Some(prev) = items.last_mut() {
            // Tangani pola alami Indonesia: "130rb bayar ongkos pulkam, tunai" atau "50rb bensin, GoPay"
            if prev.tx_type != "TRANSFER" && trimmed.split_whitespace().count() <= 3 {
                if let Some(w) = find_explicit_wallet(trimmed, wallets) {
                    prev.wallet_id = w.id.clone();
                    prev.wallet_name = w.name.clone();
                }
            }
        }
    }

    items
}

fn build_natural_comment(items: &[DraftTxItem]) -> String {
    let total_exp: i64 = items
        .iter()
        .filter(|i| i.tx_type == "EXPENSE")
        .map(|i| i.amount)
        .sum();
    let total_inc: i64 = items
        .iter()
        .filter(|i| i.tx_type == "INCOME")
        .map(|i| i.amount)
        .sum();

    if total_inc > 0 && total_exp == 0 {
        format!("Asyik, ada saldo masuk {} nih! Cek dulu detailnya:", format_rupiah(total_inc))
    } else if items.iter().all(|i| i.tx_type == "TRANSFER") {
        "Oke, mau pindahin saldo antar dompet ya. Cek dulu udah pas belum:".to_string()
    } else if total_exp >= 150_000 {
        format!("Lumayan gede juga nih keluarnya ({}). Cek dulu sebelum kumasukin buku:", format_rupiah(total_exp))
    } else {
        "Siap, aku tangkep catatannya gini ya:".to_string()
    }
}

pub fn answer_finance_audit_locally(
    question: &str,
    wallets: &[Wallet],
    recent_txs: &[Transaction],
    categories: &[Category],
) -> String {
    let now_wib = Utc::now().with_timezone(&wib_offset());
    let today_str = now_wib.format("%Y-%m-%d").to_string();
    let month_str = now_wib.format("%Y-%m").to_string();

    let total_balance: i64 = wallets.iter().map(|w| w.balance).sum();
    let mut today_inc = 0i64;
    let mut today_exp = 0i64;
    let mut month_inc = 0i64;
    let mut month_exp = 0i64;

    for t in recent_txs {
        let d_wib = parse_to_wib(&t.tx_date)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| t.tx_date.chars().take(10).collect());
        if d_wib == today_str {
            if t.tx_type == "INCOME" {
                today_inc += t.amount;
            } else if t.tx_type == "EXPENSE" {
                today_exp += t.amount;
            }
        }
        if d_wib.starts_with(&month_str) {
            if t.tx_type == "INCOME" {
                month_inc += t.amount;
            } else if t.tx_type == "EXPENSE" {
                month_exp += t.amount;
            }
        }
    }

    let total_exp: i64 = recent_txs
        .iter()
        .filter(|t| t.tx_type == "EXPENSE")
        .map(|t| t.amount)
        .sum();
    let total_inc: i64 = recent_txs
        .iter()
        .filter(|t| t.tx_type == "INCOME")
        .map(|t| t.amount)
        .sum();

    let wallet_lines: Vec<String> = wallets
        .iter()
        .map(|w| format!("• {}: *{}*", w.name, format_rupiah(w.balance)))
        .collect();

    let lower = question.to_lowercase();

    // Cek pertanyaan saldo spesifik 1 dompet (misal "saldo BSI berapa" / "saldo BCA berapa")
    let specific_wallet = find_explicit_wallet(question, wallets);

    if let Some(w) = specific_wallet {
        if lower.contains("saldo") || lower.contains("sisa") || lower.contains("berapa") {
            return format!(
                "Saldo *{}* kamu sekarang *{}*.\n\nTotal seluruh dompet: *{}*\n{}",
                w.name,
                format_rupiah(w.balance),
                format_rupiah(total_balance),
                wallet_lines.join("\n")
            );
        }
    }

    if recent_txs.is_empty() {
        return format!(
            "Total saldo kamu sekarang *{}*:\n{}\n\n_Belum ada transaksi yang tercatat sejauh ini._",
            format_rupiah(total_balance),
            wallet_lines.join("\n")
        );
    }

    let is_spend_focus = lower.contains("habis")
        || lower.contains("kemana")
        || lower.contains("ke mana")
        || lower.contains("pengeluaran")
        || lower.contains("boros");

    if !is_spend_focus {
        return format!(
            "Total saldomu sekarang *{}*:\n{}\n\n*Hari ini (WIB):* Masuk {} • Keluar {}\n*Bulan ini:* Masuk {} • Keluar {}\n_(Total tercatat: Masuk {} • Keluar {})_",
            format_rupiah(total_balance),
            wallet_lines.join("\n"),
            format_rupiah(today_inc),
            format_rupiah(today_exp),
            format_rupiah(month_inc),
            format_rupiah(month_exp),
            format_rupiah(total_inc),
            format_rupiah(total_exp)
        );
    }

    let expense_txs: Vec<&Transaction> = recent_txs
        .iter()
        .filter(|t| t.tx_type == "EXPENSE")
        .take(8)
        .collect();

    if expense_txs.is_empty() {
        return format!(
            "Belum ada pengeluaran tercatat (pemasukan bulan ini *{}*).\n\nTotal saldomu *{}*:\n{}",
            format_rupiah(month_inc),
            format_rupiah(total_balance),
            wallet_lines.join("\n")
        );
    }

    let mut tx_lines = Vec::new();
    for (idx, t) in expense_txs.iter().enumerate() {
        let cat_name = t
            .category_id
            .as_ref()
            .and_then(|cid| categories.iter().find(|c| &c.id == cid))
            .map(|c| c.name.as_str())
            .unwrap_or("Lainnya");
        let date_short = parse_to_wib(&t.tx_date)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| t.tx_date.chars().take(10).collect());
        tx_lines.push(format!(
            "{}. *{}* — {} ({}, {})",
            idx + 1,
            if t.description.is_empty() { "Pengeluaran" } else { &t.description },
            format_rupiah(t.amount),
            cat_name,
            date_short
        ));
    }

    format!(
        "Rincian pengeluaran terakhirmu (Keluar hari ini *{}*, bulan ini *{}*):\n\n{}\n\nSisa saldo sekarang (*{}*):\n{}",
        format_rupiah(today_exp),
        format_rupiah(month_exp),
        tx_lines.join("\n"),
        format_rupiah(total_balance),
        wallet_lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_wallets() -> Vec<Wallet> {
        let now = "2026-12-01T00:00:00Z".to_string();
        vec![
            Wallet {
                id: "w-cash".into(),
                user_id: "u1".into(),
                name: "Tunai".into(),
                wallet_type: "CASH".into(),
                balance: 100_000,
                icon: "tunai".into(),
                color: "#10b981".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Wallet {
                id: "w-bca".into(),
                user_id: "u1".into(),
                name: "Rekening BCA".into(),
                wallet_type: "BANK".into(),
                balance: 1_500_000,
                icon: "bca".into(),
                color: "#0066ae".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Wallet {
                id: "w-ewallet".into(),
                user_id: "u1".into(),
                name: "ShopeePay".into(),
                wallet_type: "EWALLET".into(),
                balance: 250_000,
                icon: "shopeepay".into(),
                color: "#ee4d2d".into(),
                created_at: now.clone(),
                updated_at: now,
                deleted_at: None,
            },
        ]
    }

    fn sample_categories() -> Vec<Category> {
        let now = "2026-12-01T00:00:00Z".to_string();
        vec![
            Category {
                id: "c-food".into(),
                user_id: "u1".into(),
                name: "Makan & Jajan".into(),
                kind: "EXPENSE".into(),
                icon: "utensils".into(),
                color: "#ef4444".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Category {
                id: "c-shop".into(),
                user_id: "u1".into(),
                name: "Belanja Online".into(),
                kind: "EXPENSE".into(),
                icon: "bag".into(),
                color: "#f97316".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Category {
                id: "c-salary".into(),
                user_id: "u1".into(),
                name: "Gaji".into(),
                kind: "INCOME".into(),
                icon: "wallet".into(),
                color: "#10b981".into(),
                created_at: now.clone(),
                updated_at: now,
                deleted_at: None,
            },
        ]
    }

    #[test]
    fn formats_rupiah_positive_zero_and_negative() {
        assert_eq!(format_rupiah(0), "Rp0");
        assert_eq!(format_rupiah(25_000), "Rp25.000");
        assert_eq!(format_rupiah(1_234_567), "Rp1.234.567");
        assert_eq!(format_rupiah(-42_500), "-Rp42.500");
    }

    #[test]
    fn detects_confirmation_and_cancel_commands() {
        assert_eq!(detect_confirm_command("ya"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("Oke!"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("catat semua"), Some(ConfirmMode::ConfirmAll));
        assert_eq!(detect_confirm_command("batal"), Some(ConfirmMode::CancelLatest));
        assert_eq!(detect_confirm_command("batalin yang lama"), Some(ConfirmMode::CancelOlder));
        assert_eq!(detect_confirm_command("batal semua"), Some(ConfirmMode::CancelAll));
        assert_eq!(detect_confirm_command("beli makan 25rb"), None);
    }

    #[test]
    fn extracts_indonesian_amount_slang() {
        assert_eq!(extract_indonesian_amount("25000 makan siang").unwrap().0, 25_000);
        assert_eq!(extract_indonesian_amount("31 ribu belanja").unwrap().0, 31_000);
        assert_eq!(extract_indonesian_amount("15rb parkir").unwrap().0, 15_000);
        assert_eq!(extract_indonesian_amount("gajian 5 juta").unwrap().0, 5_000_000);
        assert_eq!(extract_indonesian_amount("1.5jt bonus").unwrap().0, 1_500_000);
        assert_eq!(extract_indonesian_amount("nabung setengah juta").unwrap().0, 500_000);
        assert_eq!(extract_indonesian_amount("gaji sejuta").unwrap().0, 1_000_000);
        assert_eq!(extract_indonesian_amount("bensin gocap").unwrap().0, 50_000);
        assert_eq!(extract_indonesian_amount("halo apa kabar"), None);
    }

    #[test]
    fn matches_wallets_and_falls_back_to_default() {
        let wallets = sample_wallets();
        assert_eq!(match_wallet("transfer ke BCA", &wallets, Some("w-cash")).id, "w-bca");
        assert_eq!(match_wallet("bayar pakai spay", &wallets, Some("w-cash")).id, "w-ewallet");
        assert_eq!(match_wallet("bayar cash", &wallets, Some("w-bca")).id, "w-cash");
        assert_eq!(match_wallet("makan siang", &wallets, Some("w-bca")).id, "w-bca");
    }

    #[test]
    fn matches_categories_by_kind_and_keywords() {
        let categories = sample_categories();
        assert_eq!(
            match_category("beli nasi goreng", "EXPENSE", &categories).unwrap().id,
            "c-food"
        );
        assert_eq!(
            match_category("checkout barang online", "EXPENSE", &categories).unwrap().id,
            "c-shop"
        );
        assert_eq!(
            match_category("terima gaji bulanan", "INCOME", &categories).unwrap().id,
            "c-salary"
        );
    }

    #[test]
    fn fallback_parses_single_expense_income_and_multi_item() {
        let wallets = sample_wallets();
        let categories = sample_categories();

        let exp = smart_local_fallback(
            "35rb makan siang",
            "Pengguna",
            &wallets,
            &categories,
            &[],
            None,
            Some("w-cash"),
            &[],
        );
        match exp {
            WowokIntent::RecordTransactions { items, .. } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].tx_type, "EXPENSE");
                assert_eq!(items[0].amount, 35_000);
            }
            other => panic!("expected RecordTransactions, got {:?}", other),
        }

        let inc = smart_local_fallback(
            "gajian 4 juta masuk BCA",
            "Pengguna",
            &wallets,
            &categories,
            &[],
            None,
            Some("w-cash"),
            &[],
        );
        match inc {
            WowokIntent::RecordTransactions { items, .. } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].tx_type, "INCOME");
                assert_eq!(items[0].amount, 4_000_000);
                assert_eq!(items[0].wallet_id, "w-bca");
            }
            other => panic!("expected INCOME RecordTransactions, got {:?}", other),
        }

        let multi = smart_local_fallback(
            "beli kopi 18rb sama parkir 5 ribu terus roti 12rb",
            "Pengguna",
            &wallets,
            &categories,
            &[],
            None,
            Some("w-cash"),
            &[],
        );
        match multi {
            WowokIntent::RecordTransactions { items, .. } => {
                assert!(items.len() >= 2, "should split multiple items: {:?}", items);
                let total: i64 = items.iter().map(|i| i.amount).sum();
                assert_eq!(total, 35_000);
            }
            other => panic!("expected multi RecordTransactions, got {:?}", other),
        }
    }

    #[test]
    fn fallback_handles_greeting_and_audit_summary() {
        let wallets = sample_wallets();
        let categories = sample_categories();
        let txs = vec![Transaction {
            id: "t1".into(),
            user_id: "u1".into(),
            wallet_id: "w-cash".into(),
            target_wallet_id: None,
            category_id: Some("c-food".into()),
            tx_type: "EXPENSE".into(),
            amount: 40_000,
            description: "Makan Malam".into(),
            source: "APP".into(),
            tx_date: "2026-12-10T18:00:00Z".into(),
            created_at: "2026-12-10T18:00:00Z".into(),
            updated_at: "2026-12-10T18:00:00Z".into(),
            deleted_at: None,
        }];

        let greet = smart_local_fallback(
            "halo",
            "Pengguna",
            &wallets,
            &categories,
            &txs,
            None,
            Some("w-cash"),
            &[],
        );
        assert!(matches!(greet, WowokIntent::Greeting { .. }));

        let audit = answer_finance_audit_locally("cek saldo sekarang", &wallets, &txs, &categories);
        assert!(audit.contains("Rp1.850.000"));
        let spend_audit =
            answer_finance_audit_locally("ke mana uangku habis?", &wallets, &txs, &categories);
        assert!(spend_audit.contains("Makan Malam"));
        assert!(spend_audit.contains("Rp40.000"));

        let bca_audit = answer_finance_audit_locally("saldo BCA berapa?", &wallets, &txs, &categories);
        assert!(bca_audit.contains("Rekening BCA"));
        assert!(bca_audit.contains("Rp1.500.000"));
    }

    #[test]
    fn anti_stalling_guardrail_replaces_stalling_and_followup_replies() {
        let wallets = sample_wallets();
        let categories = sample_categories();

        // 1. User says "Cek saldo", LLM replies stalling sentence with no Rp amount
        let stalled = WowokIntent::AskFinance {
            reply: "Sebentar ya Bos, gw cek dulu total saldo lu sekarang.".to_string(),
        };
        let fixed = apply_anti_stalling_guardrail(stalled, "Cek saldo", &wallets, &[], &categories, &[], Some("w-cash"));
        match fixed {
            WowokIntent::AskFinance { reply } => {
                assert!(reply.contains("Rp1.850.000"), "got: {}", reply);
                assert!(reply.contains("Rekening BCA"), "got: {}", reply);
            }
            other => panic!("expected AskFinance, got {:?}", other),
        }

        // 2. Previous bot msg offered saldo, user says "Masih", LLM replies without Rp
        let history = vec![
            ("USER".to_string(), "Wok".to_string()),
            (
                "WOWOK".to_string(),
                "Yo! Masih penasaran sama saldomu atau ada yang mau dicatet nih?".to_string(),
            ),
        ];
        let vague_followup = WowokIntent::AskFinance {
            reply: "Santai aja, Bos. Mau lanjut cek saldo atau catat sesuatu nih?".to_string(),
        };
        let fixed_followup = apply_anti_stalling_guardrail(
            vague_followup,
            "Masih",
            &wallets,
            &[],
            &categories,
            &history,
            Some("w-cash"),
        );
        match fixed_followup {
            WowokIntent::AskFinance { reply } => {
                assert!(reply.contains("Rp1.850.000"), "got: {}", reply);
            }
            other => panic!("expected AskFinance, got {:?}", other),
        }

        // 3. Valid LLM reply that already contains Rp stays untouched
        let valid = WowokIntent::AskFinance {
            reply: "Saldo kamu sekarang *Rp1.850.000* ya Bos.".to_string(),
        };
        let untouched = apply_anti_stalling_guardrail(valid, "Cek saldo", &wallets, &[], &categories, &[], Some("w-cash"));
        match untouched {
            WowokIntent::AskFinance { reply } => {
                assert_eq!(reply, "Saldo kamu sekarang *Rp1.850.000* ya Bos.");
            }
            other => panic!("expected untouched AskFinance, got {:?}", other),
        }
    }

    #[test]
    fn handles_real_wa_transcript_bugs_confirm_bsi_correction_and_anti_hallucination() {
        let now = "2026-12-22T00:00:00Z".to_string();
        let wallets = vec![
            Wallet {
                id: "w-cash".into(),
                user_id: "u1".into(),
                name: "Tunai".into(),
                wallet_type: "CASH".into(),
                balance: 10_000,
                icon: "tunai".into(),
                color: "#10b981".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Wallet {
                id: "w-bsi".into(),
                user_id: "u1".into(),
                name: "Bank BSI".into(),
                wallet_type: "BANK".into(),
                balance: 66_000,
                icon: "bsi".into(),
                color: "#00a39d".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Wallet {
                id: "w-jago".into(),
                user_id: "u1".into(),
                name: "Bank Jago".into(),
                wallet_type: "BANK".into(),
                balance: 0,
                icon: "jago".into(),
                color: "#f59e0b".into(),
                created_at: now.clone(),
                updated_at: now,
                deleted_at: None,
            },
        ];
        let now_c = "2026-12-22T00:00:00Z".to_string();
        let categories = vec![
            Category {
                id: "c-food".into(),
                user_id: "u1".into(),
                name: "Makan & Jajan".into(),
                kind: "EXPENSE".into(),
                icon: "utensils".into(),
                color: "#ef4444".into(),
                created_at: now_c.clone(),
                updated_at: now_c.clone(),
                deleted_at: None,
            },
            Category {
                id: "c-need".into(),
                user_id: "u1".into(),
                name: "Kebutuhan Harian".into(),
                kind: "EXPENSE".into(),
                icon: "home".into(),
                color: "#3b82f6".into(),
                created_at: now_c.clone(),
                updated_at: now_c.clone(),
                deleted_at: None,
            },
            Category {
                id: "c-trans".into(),
                user_id: "u1".into(),
                name: "Transportasi & Bensin".into(),
                kind: "EXPENSE".into(),
                icon: "car".into(),
                color: "#6366f1".into(),
                created_at: now_c.clone(),
                updated_at: now_c,
                deleted_at: None,
            },
        ];

        // 1. Confirmation slang & typos
        assert_eq!(detect_confirm_command("Yas"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("Yaa"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("Yassss!"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("Sippp"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("Okeee"), Some(ConfirmMode::ConfirmLatest));
        assert_eq!(detect_confirm_command("Udah cukup"), Some(ConfirmMode::CancelLatest));
        assert_eq!(detect_confirm_command("Catat semua"), Some(ConfirmMode::ConfirmAll));

        // 2. Explicit wallet matching for BSI & Bank Jago
        assert_eq!(find_explicit_wallet("pakai bank BSI 12rb", &wallets).unwrap().id, "w-bsi");
        assert_eq!(find_explicit_wallet("pakai BSI", &wallets).unwrap().id, "w-bsi");
        assert_eq!(find_explicit_wallet("Bank Jago", &wallets).unwrap().id, "w-jago");

        // 3. Clean description & smart categories
        let lakban = parse_multi_transactions_smart(
            "muat ulang pengeluaran beli lakban 12rb pakai BSI",
            &wallets,
            &categories,
            Some("w-cash"),
        );
        assert_eq!(lakban.len(), 1);
        assert_eq!(lakban[0].wallet_id, "w-bsi");
        assert_eq!(lakban[0].amount, 12_000);
        assert_eq!(lakban[0].category_name.as_deref(), Some("Kebutuhan Harian"));
        assert!(!lakban[0].description.to_lowercase().contains("muat"));

        let pulkam = parse_multi_transactions_smart(
            "130rb bayar ongkos pulkam, tunai",
            &wallets,
            &categories,
            Some("w-bsi"),
        );
        assert_eq!(pulkam.len(), 1);
        assert_eq!(pulkam[0].wallet_id, "w-cash");
        assert_eq!(pulkam[0].category_name.as_deref(), Some("Transportasi & Bensin"));

        // 4. In-place draft wallet correction (no duplicate!)
        let pending = vec![DraftTxItem {
            tx_type: "EXPENSE".into(),
            amount: 10_000,
            description: "Beli kuku bima susu".into(),
            wallet_id: "w-cash".into(),
            wallet_name: "Tunai".into(),
            target_wallet_id: None,
            target_wallet_name: None,
            category_id: Some("c-food".into()),
            category_name: Some("Makan & Jajan".into()),
        }];
        let corr = try_quick_draft_correction("Bank BSI", &pending, &wallets, &categories).unwrap();
        match corr {
            WowokIntent::UpdateLatestDraft { items, .. } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].wallet_id, "w-bsi");
                assert_eq!(items[0].wallet_name, "Bank BSI");
            }
            other => panic!("expected UpdateLatestDraft, got {:?}", other),
        }
        let corr_neg = try_quick_draft_correction("BSI bukan tunai", &pending, &wallets, &categories).unwrap();
        match corr_neg {
            WowokIntent::UpdateLatestDraft { items, .. } => {
                assert_eq!(items[0].wallet_id, "w-bsi");
            }
            other => panic!("expected UpdateLatestDraft for BSI bukan tunai, got {:?}", other),
        }

        // 5. Anti-hallucination "kucatat" rescue into real pending draft
        let hallucinated = WowokIntent::AskFinance {
            reply: "Siap, kucatat pembelian lakban *Rp12.000* pakai *Bank BSI* ya!".into(),
        };
        let rescued = apply_anti_stalling_guardrail(
            hallucinated,
            "Beli lakban pakai bank BSI 12rb",
            &wallets,
            &[],
            &categories,
            &[],
            Some("w-cash"),
        );
        match rescued {
            WowokIntent::RecordTransactions { items, .. } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].amount, 12_000);
                assert_eq!(items[0].wallet_id, "w-bsi");
            }
            other => panic!("expected rescued RecordTransactions, got {:?}", other),
        }

        // 6. App knowledge question is NEVER rejected as OutOfScope
        let out_scope_wrong = WowokIntent::OutOfScope {
            reply: "Di luar urusanku Bos!".into(),
        };
        let guide = apply_anti_stalling_guardrail(
            out_scope_wrong,
            "cara ganti tema di SiWowok gimana?",
            &wallets,
            &[],
            &categories,
            &[],
            Some("w-cash"),
        );
        match guide {
            WowokIntent::AskFinance { reply } => {
                assert!(reply.contains("Crystal Glass"), "got: {}", reply);
                assert!(reply.contains("Velvet Violet"), "got: {}", reply);
            }
            other => panic!("expected AskFinance app guide, got {:?}", other),
        }
    }

    #[test]
    fn regression_fixes_unicode_negation_word_boundary_and_guardrail_ordering() {
        let now = "2026-12-22T00:00:00Z".to_string();
        let wallets = vec![
            Wallet {
                id: "w-cash".into(),
                user_id: "u1".into(),
                name: "Tunai".into(),
                wallet_type: "CASH".into(),
                balance: 100_000,
                icon: "tunai".into(),
                color: "#10b981".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Wallet {
                id: "w-bsi".into(),
                user_id: "u1".into(),
                name: "Bank BSI".into(),
                wallet_type: "BANK".into(),
                balance: 66_000,
                icon: "bsi".into(),
                color: "#00a39d".into(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
            },
            Wallet {
                id: "w-dana".into(),
                user_id: "u1".into(),
                name: "DANA".into(),
                wallet_type: "EWALLET".into(),
                balance: 50_000,
                icon: "dana".into(),
                color: "#118eea".into(),
                created_at: now.clone(),
                updated_at: now,
                deleted_at: None,
            },
        ];
        let categories = sample_categories();
        let pending = vec![DraftTxItem {
            tx_type: "EXPENSE".into(),
            amount: 15_000,
            description: "Beli kopi".into(),
            wallet_id: "w-cash".into(),
            wallet_name: "Tunai".into(),
            target_wallet_id: None,
            target_wallet_name: None,
            category_id: Some("c-food".into()),
            category_name: Some("Makan & Jajan".into()),
        }];

        // 1. Word-boundary: "perdana" must NOT match "DANA"
        assert!(find_explicit_wallet("beli kartu perdana 25rb", &wallets).is_none());

        // 2. Ambiguous token "masuk" must NOT confirm an EXPENSE draft
        assert_eq!(detect_confirm_command("masuk"), None);

        // 3. New transaction with "pakai BSI" + amount must NOT hijack pending coffee draft
        assert!(try_quick_draft_correction("beli lakban 12rb pakai BSI", &pending, &wallets, &categories).is_none());

        // 4. UTF-8 case-length-expanding char 'İ' (2 -> 3 bytes) before "bukan " must NOT panic
        let unicode_corr = try_quick_draft_correction("İstanbul bukan tunai, bank BSI", &pending, &wallets, &categories);
        match unicode_corr {
            Some(WowokIntent::UpdateLatestDraft { items, .. }) => {
                assert_eq!(items[0].wallet_id, "w-bsi");
            }
            other => panic!("expected UpdateLatestDraft to w-bsi, got {:?}", other),
        }

        // 5. "bukan tunai, bank BSI" switches to BSI; "bukan BSI" must NOT switch to BSI
        match try_quick_draft_correction("bukan tunai, bank BSI", &pending, &wallets, &categories) {
            Some(WowokIntent::UpdateLatestDraft { items, .. }) => {
                assert_eq!(items[0].wallet_id, "w-bsi");
            }
            other => panic!("expected UpdateLatestDraft to w-bsi, got {:?}", other),
        }
        assert!(try_quick_draft_correction("bukan BSI", &pending, &wallets, &categories).is_none());

        // 6. Guardrail catches stalling even when user text contains "Wowok"
        let stalled_wowok = WowokIntent::AskFinance {
            reply: "Sebentar ya Bos, lagi aku cek dulu saldomu!".into(),
        };
        match apply_anti_stalling_guardrail(
            stalled_wowok,
            "Wowok, saldo gw berapa?",
            &wallets,
            &[],
            &categories,
            &[],
            Some("w-cash"),
        ) {
            WowokIntent::AskFinance { reply } => {
                assert!(reply.contains("Rp216.000"), "got: {}", reply);
            }
            other => panic!("expected AskFinance with real balance, got {:?}", other),
        }

        // 7. Read-only query mentioning "sudah tercatat" must NOT fabricate a new draft
        let read_only = WowokIntent::AskFinance {
            reply: "Ada 1 pengeluaran yang sudah tercatat hari ini.".into(),
        };
        match apply_anti_stalling_guardrail(
            read_only,
            "cek pengeluaran 50rb hari ini",
            &wallets,
            &[],
            &categories,
            &[],
            Some("w-cash"),
        ) {
            WowokIntent::AskFinance { .. } => {}
            other => panic!("expected AskFinance (no bogus draft), got {:?}", other),
        }

        // 8. Multi-item LLM response preserves mixed wallets without clobbering
        let multi_json = json!({
            "intent": "RECORD_TRANSACTIONS",
            "reply": "Oke cek ya",
            "items": [
                { "tx_type": "EXPENSE", "amount": 15000, "description": "Kopi", "wallet_id": "w-cash" },
                { "tx_type": "EXPENSE", "amount": 50000, "description": "Bensin", "wallet_id": "w-bsi" }
            ]
        });
        match parse_llm_json_to_intent(
            &multi_json,
            "kopi 15rb tunai, bensin 50rb BSI",
            &wallets,
            &categories,
            Some("w-cash"),
        )
        .unwrap()
        {
            WowokIntent::RecordTransactions { items, .. } => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].wallet_id, "w-cash");
                assert_eq!(items[1].wallet_id, "w-bsi");
            }
            other => panic!("expected multi RecordTransactions, got {:?}", other),
        }
    }
}
