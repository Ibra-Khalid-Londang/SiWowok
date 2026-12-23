use axum::{
    body::Bytes,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};
use zip::{write::SimpleFileOptions, CompressionMethod, DateTime, ZipWriter};

pub const MIN_NATIVE_VERSION: &str = "1.0.12";
pub const OTA_BUNDLE_ROUTE: &str = "/api/app/ota/bundle.zip";
const MAX_SINGLE_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 25 * 1024 * 1024;
const MAX_TOTAL_COMPRESSED_BYTES: u64 = 15 * 1024 * 1024;
const MAX_TOTAL_FILES: usize = 200;
const MAX_RECURSE_DEPTH: usize = 8;

const ALLOWED_EXTENSIONS: &[&str] = &[
    "html",
    "htm",
    "js",
    "mjs",
    "css",
    "json",
    "webmanifest",
    "svg",
    "png",
    "jpg",
    "jpeg",
    "webp",
    "ico",
    "woff2",
    "woff",
    "wasm",
    "txt",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtaManifestInfo {
    pub ok: bool,
    pub available: bool,
    pub version: String,
    pub min_native_version: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub size_label: String,
    pub bundle_url: String,
    pub file_count: usize,
    pub highlights: Vec<String>,
    pub mandatory: bool,
}

pub struct BuiltOtaBundle {
    pub manifest: OtaManifestInfo,
    pub zip_bytes: Bytes,
}

/// Memformat ukuran bundle OTA menjadi string ringkas (`156 KB` atau `1.2 MB`).
pub fn format_ota_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    if bytes < 1024 * 1024 {
        let kb = ((bytes as f64) / 1024.0).round().max(1.0) as u64;
        return format!("{} KB", kb);
    }
    let mb = (bytes as f64) / (1024.0 * 1024.0);
    format!("{:.1} MB", mb)
}

fn default_ota_highlights() -> Vec<String> {
    vec![
        "Performa super ringan 60fps — hapus blur ganda, SVG grain berat & animasi filter yang bikin lag".into(),
        "Pindah tab, buka Profil Saya & scroll transaksi jauh lebih responsif dengan memoize React & GPU compositor".into(),
        "Paket update OTA makin ramping (~160 KB), langsung aktif di dalam aplikasi tanpa install ulang".into(),
    ]
}

fn is_allowed_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ALLOWED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn collect_dist_files(
    root: &Path,
    current: &Path,
    depth: usize,
    total_bytes: &mut u64,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    if depth > MAX_RECURSE_DEPTH {
        return Err("Kedalaman direktori dist melebihi batas aman".into());
    }

    let entries = fs::read_dir(current)
        .map_err(|e| format!("Gagal membaca direktori dist {}: {}", current.display(), e))?;

    for entry_res in entries {
        let entry = entry_res.map_err(|e| format!("Gagal membaca entri dist: {}", e))?;
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        // Lewati dot-file & sourcemap (case-insensitive)
        if name_str.starts_with('.') || name_str.to_ascii_lowercase().ends_with(".map") {
            continue;
        }

        // Gunakan symlink_metadata agar symlink tidak pernah diikuti
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("Gagal membaca metadata {}: {}", path.display(), e))?;
        let ftype = meta.file_type();
        if ftype.is_symlink() {
            continue;
        }
        if ftype.is_dir() {
            collect_dist_files(root, &path, depth + 1, total_bytes, out)?;
            continue;
        }
        if !ftype.is_file() || !is_allowed_extension(&path) {
            continue;
        }
        let len = meta.len();
        if len > MAX_SINGLE_FILE_BYTES {
            return Err(format!("File OTA {} melebihi batas 8 MB", name_str));
        }
        *total_bytes = total_bytes.saturating_add(len);
        if *total_bytes > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err("Total ukuran file OTA melebihi batas 25 MB".into());
        }
        if out.len() >= MAX_TOTAL_FILES {
            return Err(format!("Jumlah file OTA melebihi batas {}", MAX_TOTAL_FILES));
        }

        let rel = path
            .strip_prefix(root)
            .map_err(|_| "Gagal menghitung path relatif file OTA".to_string())?;
        let mut norm_parts = Vec::new();
        let mut valid = true;
        for comp in rel.components() {
            match comp {
                std::path::Component::Normal(seg) => {
                    let s = seg.to_string_lossy();
                    if s.is_empty() || s.contains('\\') || s.contains("..") {
                        valid = false;
                        break;
                    }
                    norm_parts.push(s.into_owned());
                }
                _ => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid || norm_parts.is_empty() {
            continue;
        }
        out.push((norm_parts.join("/"), path));
    }

    Ok(())
}

/// Membangun bundle ZIP OTA deterministik (timestamp & permissions tetap) dari direktori `dist` frontend.
pub fn build_ota_bundle_from_dir(dist_dir: &Path, version: &str) -> Result<BuiltOtaBundle, String> {
    let index_path = dist_dir.join("index.html");
    let index_meta = fs::symlink_metadata(&index_path)
        .map_err(|_| format!("index.html tidak ditemukan di {}", dist_dir.display()))?;
    if !index_meta.file_type().is_file() {
        return Err("index.html bukan file reguler".into());
    }

    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    collect_dist_files(dist_dir, dist_dir, 0, &mut total_bytes, &mut files)?;
    if !files.iter().any(|(rel, _)| rel == "index.html") {
        return Err("index.html tidak masuk dalam daftar file OTA".into());
    }

    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut buf = Cursor::new(Vec::<u8>::new());
    {
        let mut writer = ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);

        for (rel_path, abs_path) in &files {
            let bytes = fs::read(abs_path)
                .map_err(|e| format!("Gagal membaca file OTA {}: {}", rel_path, e))?;
            writer
                .start_file(rel_path, options)
                .map_err(|e| format!("Gagal menambah entri ZIP {}: {}", rel_path, e))?;
            writer
                .write_all(&bytes)
                .map_err(|e| format!("Gagal menulis entri ZIP {}: {}", rel_path, e))?;
        }
        writer
            .finish()
            .map_err(|e| format!("Gagal menyelesaikan arsip ZIP OTA: {}", e))?;
    }

    let zip_vec = buf.into_inner();
    let size_bytes = zip_vec.len() as u64;
    if size_bytes > MAX_TOTAL_COMPRESSED_BYTES {
        return Err("Ukuran arsip ZIP OTA melebihi batas 15 MB".into());
    }
    let sha256 = hex::encode(Sha256::digest(&zip_vec));
    let version_clean = version.trim().trim_start_matches(['v', 'V']).to_string();

    let manifest = OtaManifestInfo {
        ok: true,
        available: true,
        version: version_clean,
        min_native_version: MIN_NATIVE_VERSION.to_string(),
        sha256,
        size_bytes,
        size_label: format_ota_size(size_bytes),
        bundle_url: OTA_BUNDLE_ROUTE.to_string(),
        file_count: files.len(),
        highlights: default_ota_highlights(),
        mandatory: true,
    };

    Ok(BuiltOtaBundle {
        manifest,
        zip_bytes: Bytes::from(zip_vec),
    })
}

fn ota_bundle_cache() -> &'static Option<BuiltOtaBundle> {
    static CACHE: OnceLock<Option<BuiltOtaBundle>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let dir_raw =
            std::env::var("FRONTEND_DIST_DIR").unwrap_or_else(|_| "frontend/dist".to_string());
        let dir_path = PathBuf::from(&dir_raw);
        match build_ota_bundle_from_dir(&dir_path, env!("CARGO_PKG_VERSION")) {
            Ok(b) => {
                tracing::info!(
                    "📦 OTA bundle siap: v{} ({}, {} file, sha256={})",
                    b.manifest.version,
                    b.manifest.size_label,
                    b.manifest.file_count,
                    &b.manifest.sha256[..12.min(b.manifest.sha256.len())]
                );
                Some(b)
            }
            Err(err) => {
                tracing::warn!("⚠️ OTA bundle tidak aktif: {}", err);
                None
            }
        }
    })
}

/// Panggil saat startup (atau dalam `spawn_blocking`) agar cache terbangun sebelum request pertama.
pub fn warm_ota_bundle() {
    let _ = ota_bundle_cache();
}

pub fn current_ota_manifest() -> Option<OtaManifestInfo> {
    ota_bundle_cache().as_ref().map(|b| b.manifest.clone())
}

/// GET /api/app/ota/manifest
/// Mengembalikan metadata bundle OTA frontend terbaru untuk pembaruan instan dalam aplikasi.
pub async fn get_ota_manifest() -> Response {
    let payload = match current_ota_manifest() {
        Some(m) => serde_json::to_value(m).unwrap_or_else(|_| json!({ "ok": true })),
        None => json!({
            "ok": true,
            "available": false,
            "version": env!("CARGO_PKG_VERSION"),
            "min_native_version": MIN_NATIVE_VERSION,
            "sha256": "",
            "size_bytes": 0,
            "size_label": "0 KB",
            "bundle_url": OTA_BUNDLE_ROUTE,
            "file_count": 0,
            "highlights": default_ota_highlights(),
            "mandatory": false
        }),
    };

    let mut resp = (StatusCode::OK, Json(payload)).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

/// GET /api/app/ota/bundle.zip
/// Melayani arsip ZIP frontend hasil build saat ini beserta header integritas SHA-256.
pub async fn download_ota_bundle(req_headers: HeaderMap) -> Response {
    let Some(bundle) = ota_bundle_cache().as_ref() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({
                "ok": false,
                "error": "OTA bundle belum tersedia di server ini"
            })),
        )
            .into_response();
    };

    let etag_value = format!("\"{}\"", bundle.manifest.sha256);
    if let Some(inm) = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        if inm.trim() == etag_value || inm.trim() == bundle.manifest.sha256 {
            let mut resp = StatusCode::NOT_MODIFIED.into_response();
            if let Ok(etag) = HeaderValue::from_str(&etag_value) {
                resp.headers_mut().insert(header::ETAG, etag);
            }
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store"),
            );
            return resp;
        }
    }

    let mut resp = (StatusCode::OK, bundle.zip_bytes.clone()).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"siwowok-ota.zip\""),
    );
    // Hindari cache skew antara /api/app/ota/manifest (no-store) dan bundle.zip
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    if let Ok(etag) = HeaderValue::from_str(&etag_value) {
        headers.insert(header::ETAG, etag);
    }
    if let Ok(sha) = HeaderValue::from_str(&bundle.manifest.sha256) {
        headers.insert("x-ota-sha256", sha);
    }
    if let Ok(ver) = HeaderValue::from_str(&bundle.manifest.version) {
        headers.insert("x-ota-version", ver);
    }
    resp
}
