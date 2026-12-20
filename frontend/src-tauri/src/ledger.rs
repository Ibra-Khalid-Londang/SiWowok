use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRuntimeInfo {
    pub app_name: String,
    pub version: String,
    pub identifier: String,
    pub os: String,
    pub arch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeValidationResult {
    pub valid: bool,
    pub error: Option<String>,
}

/// Memformat nominal integer Rupiah secara native di Rust (`1250000` -> `Rp1.250.000`).
pub fn format_rupiah(amount: i64) -> String {
    let neg = amount < 0;
    let digits = amount.unsigned_abs().to_string();
    let mut reversed = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            reversed.push('.');
        }
        reversed.push(ch);
    }
    let body: String = reversed.chars().rev().collect();
    if neg {
        format!("-Rp{}", body)
    } else {
        format!("Rp{}", body)
    }
}

/// Validasi aturan dasar entri ledger sebelum dikirim/disimpan.
pub fn validate_ledger_entry(
    tx_type: &str,
    amount: i64,
    wallet_id: &str,
    target_wallet_id: Option<&str>,
) -> NativeValidationResult {
    let normalized_type = tx_type.trim().to_uppercase();
    if !matches!(normalized_type.as_str(), "EXPENSE" | "INCOME" | "TRANSFER") {
        return NativeValidationResult {
            valid: false,
            error: Some("Tipe transaksi harus EXPENSE, INCOME, atau TRANSFER".into()),
        };
    }
    if amount <= 0 {
        return NativeValidationResult {
            valid: false,
            error: Some("Nominal transaksi harus lebih dari 0".into()),
        };
    }
    if wallet_id.trim().is_empty() {
        return NativeValidationResult {
            valid: false,
            error: Some("Dompet asal wajib dipilih".into()),
        };
    }
    if normalized_type == "TRANSFER" {
        match target_wallet_id.map(str::trim).filter(|s| !s.is_empty()) {
            None => {
                return NativeValidationResult {
                    valid: false,
                    error: Some("Dompet tujuan wajib dipilih untuk transfer".into()),
                };
            }
            Some(target) if target == wallet_id.trim() => {
                return NativeValidationResult {
                    valid: false,
                    error: Some("Dompet asal dan tujuan transfer tidak boleh sama".into()),
                };
            }
            Some(_) => {}
        }
    }
    NativeValidationResult {
        valid: true,
        error: None,
    }
}

#[tauri::command]
pub fn get_runtime_info() -> AppRuntimeInfo {
    AppRuntimeInfo {
        app_name: "SiWowok".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        identifier: "id.siwowok.wallet".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
    }
}

#[tauri::command]
pub fn format_rupiah_native(amount: i64) -> String {
    format_rupiah(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rupiah_edge_cases() {
        assert_eq!(format_rupiah(0), "Rp0");
        assert_eq!(format_rupiah(999), "Rp999");
        assert_eq!(format_rupiah(1_000), "Rp1.000");
        assert_eq!(format_rupiah(12_345_678), "Rp12.345.678");
        assert_eq!(format_rupiah(-150_000), "-Rp150.000");
    }

    #[test]
    fn validates_ledger_entries_strictly() {
        assert!(validate_ledger_entry("EXPENSE", 50_000, "w1", None).valid);
        assert!(validate_ledger_entry("TRANSFER", 100_000, "w1", Some("w2")).valid);
        assert!(!validate_ledger_entry("EXPENSE", 0, "w1", None).valid);
        assert!(!validate_ledger_entry("INCOME", -10, "w1", None).valid);
        assert!(!validate_ledger_entry("TRANSFER", 10_000, "w1", None).valid);
        assert!(!validate_ledger_entry("TRANSFER", 10_000, "w1", Some("w1")).valid);
        assert!(!validate_ledger_entry("INVALID", 10_000, "w1", None).valid);
    }
}
