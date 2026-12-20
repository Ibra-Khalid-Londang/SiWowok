use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/Ibra-Khalid-Londang/SiWowok/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub download_url: Option<String>,
}

/// Memecah string versi semver seperti `v1.0.3` atau `1.2.4-beta` menjadi tuple angka.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Membandingkan dua versi semver secara deterministik.
pub fn compare_versions(current: &str, latest: &str) -> Ordering {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => current.trim().cmp(latest.trim()),
    }
}

/// Memeriksa apakah versi `latest` lebih baru daripada `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    compare_versions(current, latest) == Ordering::Less
}

/// Validasi ketat URL unduhan APK/Release agar hanya mengizinkan origin resmi SiWowok di GitHub.
/// Mencegah pengalihan unduhan ke domain berbahaya (open redirect / supply-chain spoof).
pub fn is_trusted_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    if !trimmed.starts_with(ALLOWED_RELEASE_PREFIX) {
        return false;
    }
    if trimmed.contains("..") || trimmed.contains('\\') || trimmed.contains('@') {
        return false;
    }
    let path = &trimmed[ALLOWED_RELEASE_PREFIX.len()..];
    path.starts_with("releases/")
}

#[tauri::command]
pub fn check_version_newer(latest_version: String, download_url: Option<String>) -> UpdateCheckResult {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let has_update = is_newer_version(&current, &latest_version);
    let safe_url = download_url.filter(|u| is_trusted_release_url(u));
    UpdateCheckResult {
        current_version: current,
        latest_version,
        has_update,
        download_url: safe_url,
    }
}

#[tauri::command]
pub fn validate_release_url(url: String) -> bool {
    is_trusted_release_url(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_semver_accurately() {
        assert_eq!(parse_semver("v1.0.3"), Some((1, 0, 3)));
        assert_eq!(parse_semver("2.1"), Some((2, 1, 0)));
        assert_eq!(parse_semver("1.4.2-rc1"), Some((1, 4, 2)));
        assert_eq!(parse_semver("invalid"), None);

        assert!(is_newer_version("1.0.2", "v1.0.3"));
        assert!(is_newer_version("1.0.9", "1.1.0"));
        assert!(is_newer_version("1.9.9", "2.0.0"));
        assert!(!is_newer_version("1.0.3", "1.0.3"));
        assert!(!is_newer_version("1.0.4", "1.0.3"));
    }

    #[test]
    fn enforces_trusted_github_release_urls() {
        assert!(is_trusted_release_url(
            "https://github.com/Ibra-Khalid-Londang/SiWowok/releases/download/v1.0.3/SiWowok-v1.0.3-arm64.apk"
        ));
        assert!(is_trusted_release_url(
            "https://github.com/Ibra-Khalid-Londang/SiWowok/releases/tag/v1.0.3"
        ));
        assert!(!is_trusted_release_url("http://github.com/Ibra-Khalid-Londang/SiWowok/releases/"));
        assert!(!is_trusted_release_url("https://evil.example/SiWowok.apk"));
        assert!(!is_trusted_release_url(
            "https://github.com/Ibra-Khalid-Londang/SiWowok/releases/../blob/main/foo"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/Ibra-Khalid-Londang/SiWowok/releases@evil.com/x.apk"
        ));
    }
}
