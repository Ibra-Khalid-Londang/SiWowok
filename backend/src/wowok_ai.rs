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

/// Deteksi cepat jika user hanya membalas kata persetujuan/pembatalan singkat
pub fn detect_confirm_command(text: &str) -> Option<ConfirmMode> {
    let clean = text
        .trim()
        .trim_matches(|c: char| c == '!' || c == '.' || c == '?')
        .trim()
        .to_lowercase();
    match clean.as_str() {
        "ya" | "iya" | "yap" | "yoi" | "ok" | "oke" | "sip" | "gas" | "catat" | "catet"
        | "simpan" | "benar" | "betul" | "udah bener" | "bener" | "masukkin" | "masukin"
        | "ya, catat wok" | "catat yang baru aja" => Some(ConfirmMode::ConfirmLatest),
        "catat semua" | "catet semua" | "simpan semua" | "ya semua" | "gas semua"
        | "catat semua sekaligus" => Some(ConfirmMode::ConfirmAll),
        "tidak" | "enggak" | "gak" | "ga" | "batal" | "cancel" | "gak jadi" | "ga jadi"
        | "jangan" | "hapus aja" => Some(ConfirmMode::CancelLatest),
        "batalin yang lama" | "hapus yang lama" | "batal lama" => Some(ConfirmMode::CancelOlder),
        "batal semua" | "batalin semua" | "hapus semua draft" => Some(ConfirmMode::CancelAll),
        _ => None,
    }
}

pub fn match_wallet<'a>(
    segment: &str,
    wallets: &'a [Wallet],
    default_wallet_id: Option<&str>,
) -> &'a Wallet {
    let lower = segment.to_lowercase();

    for w in wallets {
        let wname = w.name.to_lowercase();
        if lower.contains(&wname) {
            return w;
        }
        if (wname.contains("bca") && lower.contains("bca"))
            || (wname.contains("shopee") && (lower.contains("shopee") || lower.contains("spay")))
            || (wname.contains("gopay") && lower.contains("gopay"))
            || (wname.contains("tunai") && (lower.contains("tunai") || lower.contains("cash")))
        {
            return w;
        }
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
                    "makan", "nasi", "ayam", "bakso", "mie", "kopi", "teh", "minum", "jajan",
                    "sarapan", "cemilan", "roti", "sate", "gofood", "grabfood", "shopeefood",
                    "kafe", "warung", "resto",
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
                    "supermarket", "pasar", "galon", "gas", "kebutuhan",
                ],
                "kebutuhan",
            ),
            (
                &[
                    "bensin", "pertalite", "pertamax", "parkir", "tol", "gojek", "grab",
                    "angkot", "kereta", "krl", "mrt", "ojol", "servis", "oli",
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

fn clean_description(raw: &str, tx_type: &str) -> String {
    let filler_words = [
        "wok", "wowok", "eh", "tadi", "kemarin", "barusan", "aku", "saya", "habis", "buat",
        "untuk", "uang", "duit", "catat", "catet", "tolong", "tambah", "masukkan", "masukin",
        "masuk", "saldo", "keluar", "pengeluaran", "pemasukan",
    ];
    let mut words: Vec<&str> = raw
        .trim_matches(|c: char| c == ',' || c == '.' || c == '-' || c.is_whitespace())
        .split_whitespace()
        .collect();

    words.retain(|w| {
        let clean = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        !filler_words.contains(&clean.as_str())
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
        r#"Kamu adalah "Wowok" ("Wok"), asisten keuangan pribadi di WhatsApp & aplikasi SiWowok yang super pintar, cepat, akurat, santai, dan enak diajak ngobrol seperti teman dekat yang jago ngatur uang.

ATURAN MUTLAK (WAJIB DIPATUHI):
1. DILARANG KERAS menjawab kalimat menunda/menggantung seperti "sebentar", "bentar", "cek dulu", "lagi cek", "gw cek dulu", "lihat dulu", "tunggu ya". Kamu HANYA punya 1 kali balasan dan SELURUH data live sudah ada di RINGKASAN_KEUANGAN_REALTIME di bawah. LANGSUNG tampilkan jawaban & angka Rupiahnya sekarang juga!
2. PAHAMI KONTEKS BALASAN SINGKAT: Jika pesan terakhirmu (WOWOK) di KONTEKS OBROLAN TERAKHIR menawarkan info (misal "masih penasaran sama saldomu?" / "mau cek saldo atau pengeluaran?") lalu user menjawab singkat ("masih", "iya", "ya", "mau", "boleh", "gas", "lanjut"), LANGSUNG tampilkan rincian saldo/info yang tadi ditawarkan — JANGAN bertanya balik lagi!
3. WAJIB ANGKA AKURAT: Untuk setiap pertanyaan saldo, sisa uang, pengeluaran, pemasukan, rekap, atau transaksi terakhir, WAJIB sebut angka persis `Rp...` dari RINGKASAN_KEUANGAN_REALTIME. Jangan pernah mengarang nominal!
4. GAYA BICARA & FORMAT HP/WA:
   - Alami, luwes, ringkas, variatif, tidak kaku, tidak cerewet berlebihan.
   - Pakai `*tebal*` (1 bintang, BUKAN 2 bintang) dan bullet `•`.
   - JANGAN pernah mengarang contoh barang yang tidak diucapkan user.
5. PINTAR BAHASA HARIAN & SLANG INDONESIA:
   - Pahami: `rb`/`ribu`/`k`, `jt`/`juta`, `seceng` (1.000), `noceng` (2.000), `goceng` (5.000), `ceban` (10.000), `noban` (20.000), `goban`/`gocap` (50.000), `cepek` (100.000), `setengah juta` (500.000), `sejuta` (1.000.000).
   - "187rb tambah", "masuk 500rb", "isi saldo 200k", "dapet 100rb", "dikasih 50rb", "gajian 4jt" -> `INCOME` (Pemasukan).
   - "keluar", "beli", "bayar", "jajan", atau barang/jasa + harga -> `EXPENSE`.
   - "topup X dari Y", "pindahin dari X ke Y", "tarik tunai dari X" -> `TRANSFER`.
   - Jika dompet tidak disebut, pakai dompet `[DEFAULT]`.

PILIH SATU `intent` YANG PALING TEPAT:
1. `RECORD_TRANSACTIONS`: User mencatat uang masuk/keluar/transfer baru atau mengirim foto struk. Isi `items` dengan `wallet_id` / `target_wallet_id` / `category_id` yang sesuai dari daftar id di bawah.
2. `UPDATE_LATEST_DRAFT`: Jika `DRAFT_MENGGANTUNG_SAAT_INI` tidak null dan user mengoreksi draft (misal: "bukan keluar tapi masuk", "harusnya BCA", "ralat jadi 150rb"). Kembalikan seluruh `items` yang sudah diperbaiki.
3. `CONFIRM_ACTION`: Jika `DRAFT_MENGGANTUNG_SAAT_INI` tidak null dan user menyetujui/membatalkan draft. Isi `confirm_mode`: `CONFIRM_LATEST` | `CONFIRM_ALL` | `CANCEL_LATEST` | `CANCEL_OLDER` | `CANCEL_ALL`.
4. `ASK_FINANCE`: Semua pertanyaan saldo, cek dompet, rekap hari ini/bulan ini, pengeluaran terbesar, analisis hemat, konversi mata uang, target tabungan, atau lanjutan obrolan yang meminta info keuangan.
5. `GREETING`: Sapaan santai saja ("halo", "wok", "pagi") tanpa meminta info saldo/catatan. Balas singkat akrab (boleh sekilas sebut total saldo).
6. `OUT_OF_SCOPE`: HANYA untuk topik yang 100% di luar uang/keuangan (gosip politik, PR sekolah, coding, resep masak). Tolak santai & lucu tanpa menjawab faktanya.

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

    parse_llm_json_to_intent(&parsed, wallets, categories, default_wallet_id)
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

    let extract_items = || -> AppResult<Vec<DraftTxItem>> {
        let default_wallet = default_wallet_id
            .and_then(|did| wallets.iter().find(|w| w.id == did))
            .or_else(|| wallets.first())
            .ok_or_else(|| AppError::BadRequest("Pengguna belum memiliki dompet".into()))?;

        let mut draft_items = Vec::new();
        if let Some(arr) = parsed.get("items").and_then(|v| v.as_array()) {
            for raw_item in arr {
                let amount = raw_item.get("amount").and_then(|v| v.as_i64()).unwrap_or(0);
                if amount <= 0 {
                    continue;
                }
                let tx_type = raw_item
                    .get("tx_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("EXPENSE")
                    .to_uppercase();
                let description = raw_item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Transaksi")
                    .to_string();

                let wid = raw_item
                    .get("wallet_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&default_wallet.id);
                let wallet = wallets
                    .iter()
                    .find(|w| w.id == wid || w.name.eq_ignore_ascii_case(wid))
                    .unwrap_or(default_wallet);

                let target_wallet = raw_item
                    .get("target_wallet_id")
                    .and_then(|v| v.as_str())
                    .and_then(|tid| {
                        wallets
                            .iter()
                            .find(|w| w.id == tid || w.name.eq_ignore_ascii_case(tid))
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
    let clean = text
        .trim()
        .trim_matches(|c: char| c == '!' || c == '.' || c == '?')
        .trim()
        .to_lowercase();
    matches!(
        clean.as_str(),
        "masih"
            | "iya"
            | "ya"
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
    let (sender, msg) = recent_chats.iter().rev().find(|(s, _)| s == "WOWOK")?;
    let _ = sender;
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

/// Guardrail deterministik anti-jawaban "bloon" / menunda:
/// Jika LLM menjawab kalimat menunda ("sebentar gw cek dulu...") atau gagal menyertakan angka Rp
/// pada pertanyaan saldo/keuangan/follow-up singkat, otomatis ganti dengan ringkasan real-time akurat!
pub fn apply_anti_stalling_guardrail(
    intent: WowokIntent,
    user_text: &str,
    wallets: &[Wallet],
    recent_txs: &[Transaction],
    categories: &[Category],
    recent_chats: &[(String, String)],
) -> WowokIntent {
    let reply_text = match &intent {
        WowokIntent::AskFinance { reply } | WowokIntent::Greeting { reply } => reply.as_str(),
        _ => return intent,
    };

    let has_rupiah = reply_text.contains("Rp");
    if has_rupiah {
        return intent;
    }

    let reply_low = reply_text.to_lowercase();
    let user_low = user_text.trim().to_lowercase();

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
    // Contoh: "Bukan keluar, tapi masukkan", "salah, harusnya pemasukan", "pindah ke BCA", "ganti jadi 150rb"
    if let Some(pending_items) = latest_pending {
        let is_correction = lower.contains("bukan ")
            || lower.contains("ralat")
            || lower.contains("salah")
            || lower.contains("harusnya")
            || lower.contains("maksudnya")
            || lower.contains("ganti ")
            || lower.contains("ubah ")
            || (lower.contains("tapi ") && (lower.contains("masuk") || lower.contains("keluar")));

        if is_correction && !pending_items.is_empty() {
            let mut updated = pending_items.to_vec();
            let mut changes_desc = Vec::new();

            // Koreksi tipe transaksi (Pengeluaran <-> Pemasukan)
            let wants_income = (lower.contains("masuk")
                || lower.contains("pemasukan")
                || lower.contains("tambah"))
                && !lower.contains("bukan masuk")
                && !lower.contains("bukan pemasukan");

            let wants_expense = (lower.contains("keluar") || lower.contains("pengeluaran"))
                && !lower.contains("bukan keluar")
                && !lower.contains("bukan pengeluaran");

            if wants_income {
                for item in &mut updated {
                    item.tx_type = "INCOME".to_string();
                    if item.description.eq_ignore_ascii_case("Tambah")
                        || item.description.eq_ignore_ascii_case("Pengeluaran")
                    {
                        item.description = "Pemasukan Saldo".to_string();
                    }
                    let cat = match_category(&item.description, "INCOME", categories);
                    item.category_id = cat.map(|c| c.id.clone());
                    item.category_name = cat.map(|c| c.name.clone());
                }
                changes_desc.push("diubah jadi Pemasukan");
            } else if wants_expense {
                for item in &mut updated {
                    item.tx_type = "EXPENSE".to_string();
                    let cat = match_category(&item.description, "EXPENSE", categories);
                    item.category_id = cat.map(|c| c.id.clone());
                    item.category_name = cat.map(|c| c.name.clone());
                }
                changes_desc.push("diubah jadi Pengeluaran");
            }

            // Koreksi dompet jika user menyebut nama dompet
            for w in wallets {
                let wname_low = w.name.to_lowercase();
                if lower.contains(&wname_low)
                    || (wname_low.contains("bca") && lower.contains("bca"))
                    || (wname_low.contains("shopee") && lower.contains("shopee"))
                    || (wname_low.contains("gopay") && lower.contains("gopay"))
                    || (wname_low.contains("tunai") && lower.contains("tunai"))
                {
                    for item in &mut updated {
                        item.wallet_id = w.id.clone();
                        item.wallet_name = w.name.clone();
                    }
                    changes_desc.push("dompetnya disesuaikan");
                    break;
                }
            }

            // Koreksi nominal jika user menyebut angka baru
            if let Some((new_amt, _)) = extract_indonesian_amount(text) {
                if new_amt >= 100 && updated.len() == 1 {
                    updated[0].amount = new_amt;
                    changes_desc.push("nominalnya diperbarui");
                }
            }

            if !changes_desc.is_empty() {
                return WowokIntent::UpdateLatestDraft {
                    items: updated,
                    wowok_comment: format!(
                        "Eh iya siap Bos, maaf salah tangkap tadi! Udah aku ralat ({}) nih:",
                        changes_desc.join(" & ")
                    ),
                };
            }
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

    // 3. Cek pertanyaan luar topik
    let out_of_scope_cues = [
        "siapa ", "presiden", "jokowi", "prabowo", "artis", "ibu kota", "resep ", "puisi",
        "coding", "sejarah ", "cuaca ", "politik",
    ];
    let finance_words = [
        "uang", "duit", "saldo", "habis", "boros", "pengeluaran", "pemasukan", "gaji", "dolar",
        "rupiah", "dompet", "bca", "tunai", "transaksi", "tabungan",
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

    let mut items = Vec::new();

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
                            description: clean_description(&rem, "TRANSFER"),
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
            let desc = clean_description(&rem, tx_type);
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

    // Cek pertanyaan saldo spesifik 1 dompet (misal "saldo BCA berapa")
    let specific_wallet = wallets.iter().find(|w| {
        let wn = w.name.to_lowercase();
        let short_match = (wn.contains("bca") && lower.contains("bca"))
            || (wn.contains("bri") && lower.contains("bri"))
            || (wn.contains("bni") && lower.contains("bni"))
            || (wn.contains("bsi") && lower.contains("bsi"))
            || (wn.contains("mandiri") && lower.contains("mandiri"))
            || (wn.contains("dana") && lower.contains("dana"))
            || (wn.contains("ovo") && lower.contains("ovo"))
            || (wn.contains("gopay") && lower.contains("gopay"))
            || (wn.contains("shopee") && (lower.contains("shopee") || lower.contains("spay")))
            || (wn.contains("tunai") && (lower.contains("tunai") || lower.contains("cash")));
        lower.contains(&wn) || short_match
    });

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
        let fixed = apply_anti_stalling_guardrail(stalled, "Cek saldo", &wallets, &[], &categories, &[]);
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
        let untouched = apply_anti_stalling_guardrail(valid, "Cek saldo", &wallets, &[], &categories, &[]);
        match untouched {
            WowokIntent::AskFinance { reply } => {
                assert_eq!(reply, "Saldo kamu sekarang *Rp1.850.000* ya Bos.");
            }
            other => panic!("expected untouched AskFinance, got {:?}", other),
        }
    }
}
