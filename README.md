<div align="center">

<img src="frontend/public/icon-192.png" alt="SiWowok Logo" width="84" style="border-radius: 20px;" />

# SiWowok

**Asisten Dompet & Pencatat Keuangan Pintar Multi-Perangkat dengan Bot WhatsApp AI**

[![Rust](https://img.shields.io/badge/Backend-Rust%20%2F%20Axum-000000?style=flat-square&logo=rust&logoColor=white)](backend/)
[![React](https://img.shields.io/badge/Frontend-React%20%2B%20TypeScript-3178C6?style=flat-square&logo=typescript&logoColor=white)](frontend/)
[![SQLite](https://img.shields.io/badge/Database-SQLite%20WAL-003B57?style=flat-square&logo=sqlite&logoColor=white)](backend/migrations/)
[![Tauri](https://img.shields.io/badge/Mobile-Tauri%20v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)](frontend/src-tauri/)
[![CI](https://img.shields.io/github/actions/workflow/status/Ibra-Khalid-Londang/SiWowok/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/Ibra-Khalid-Londang/SiWowok/actions/workflows/ci.yml)
[![Android APK](https://img.shields.io/github/actions/workflow/status/Ibra-Khalid-Londang/SiWowok/build-android-apk.yml?style=flat-square&label=Android%20APK)](https://github.com/Ibra-Khalid-Londang/SiWowok/actions/workflows/build-android-apk.yml)
[![Release](https://img.shields.io/github/v/release/Ibra-Khalid-Londang/SiWowok?style=flat-square&color=2563EB)](https://github.com/Ibra-Khalid-Londang/SiWowok/releases)

Catat pemasukan, pengeluaran, dan transfer cukup dari **WhatsApp**, **Web/PWA**, **HP**, hingga **Smartwatch** — ringan, *offline-first*, dan aman untuk penggunaan pribadi maupun multi-pengguna.

[**Buka Web App (Live Demo)**](http://48.193.41.5) · [**Download Android APK**](https://github.com/Ibra-Khalid-Londang/SiWowok/releases/latest)

</div>

---

## Coba Langsung

- **Web App (tanpa install):** Buka **[http://48.193.41.5](http://48.193.41.5)** langsung dari browser Desktop atau HP — login dengan nomor WhatsApp + OTP, atau install sebagai PWA.
- **Android APK:** Unduh build ARM64 bertanda tangan terbaru melalui **[GitHub Releases](https://github.com/Ibra-Khalid-Londang/SiWowok/releases/latest)**.

---

## Fitur Utama

- **Pencatatan Bahasa Alami via WhatsApp & Chat AI**  
  Tulis pesan singkat sehari-hari tanpa format kaku — sistem memahami singkatan nominal, multi-item dalam satu pesan, pemasukan, hingga transfer antar dompet.
  - Contoh: `35rb makan siang`, `gaji 4,5 juta masuk BCA`, `topup e-wallet 100 ribu dari bank`.
- **Wajib Konfirmasi & Antrean Draft**  
  Tidak ada catatan yang langsung masuk buku tanpa persetujuan pengguna. Jika ada pesan baru saat draft sebelumnya belum dikonfirmasi, keduanya tetap aman dikelola.
- **Scan Foto Struk *Zero-Retention***  
  Foto struk dibaca langsung di RAM menggunakan Gemini multimodal lalu **seketika dihapus** tanpa disimpan ke disk server.
- **Offline-First PWA & Sinkronisasi Otomatis**  
  Saat tanpa koneksi internet, saldo, riwayat, pencarian, serta tambah/edit/hapus transaksi tetap berjalan penuh melalui **IndexedDB (Dexie.js)**. Begitu online, antrean otomatis tersinkron ke server Rust (`/api/sync`).
- **UI Adaptif Multi-Perangkat + 3 Pilihan Tema**  
  Mendukung Desktop (Bento Grid 12 kolom), Tablet, HP *full-screen* dengan Curved-Notch Floating Dock, serta mode ringkas **Smartwatch (`<= 280px`)**. Tersedia 3 tema (*Crystal Glass*, *Clean Minimal*, dan *Velvet Violet*) masing-masing dalam mode Terang & Gelap, lengkap dengan 22+ ikon bank dan e-wallet Indonesia.
- **Profil Multi-Pengguna, Analitik & Ekspor Laporan**  
  Login berbasis OTP WhatsApp, foto profil pengguna, kategori *custom*, dompet utama default, filter & paginasi riwayat, analitik keuangan server-side (`/api/reports/analytics`), ekspor laporan **CSV/Excel (UTF-8 BOM)** anti *formula injection* (`/api/reports/export.csv`), serta **PDF siap cetak**.
- **Notifikasi Pembaruan APK Otomatis**  
  Aplikasi mengecek rilis terbaru melalui endpoint Rust `/api/app/version` (cache 15 menit) dan menampilkan tombol unduh langsung dari GitHub Releases, plus pengecekan manual di menu **Profil Saya**.
- **Keamanan & Pengujian Terotomatisasi**  
  Autentikasi JWT, *prepared statements* SQLite mode WAL, *rate limiting*, header keamanan HTTP, validasi ukuran upload, isolasi kredensial `.env`, serta **22+ unit & integration test Rust** yang dijalankan otomatis di CI.

---

## Arsitektur Sistem

```mermaid
flowchart LR
    U1["Web / PWA / Tauri / Watch"] --> C["Caddy Reverse Proxy"]
    U2["WhatsApp User"] <--> B["WA Bridge (Node.js / Baileys)"]
    C --> R["SiWowok Core Server (Rust / Axum)"]
    B <-->|Internal HTTP + Secret| R
    R --> D[("SQLite (Mode WAL)")]
    R <-->|Text & Vision RAM-only| G["Gemini API"]
```

- **Backend inti (`backend/`)** ditulis dalam **Rust** untuk performa tinggi, jejak memori sangat kecil, dan keamanan tipe.
- **Antarmuka (`frontend/`)** dibangun dengan **React + TypeScript + Tailwind CSS v4**, dioptimalkan hingga hanya **`~119 kB` gzip** (`index.html` + CSS + JS) dan siap dibungkus ke APK Android melalui **Tauri v2**.
- **Bridge WhatsApp (`wa-bridge/`)** menghubungkan bot WhatsApp via Baileys dengan dukungan QR/Pairing Code dan penanganan alamat **LID** WhatsApp modern.

---

## Tech Stack

| Lapisan | Teknologi | Peran |
| --- | --- | --- |
| Core Backend | Rust, Axum, Tokio, SQLx | API ledger, auth OTP/JWT, sinkronisasi offline, parser & orkestrasi AI |
| Database | SQLite (Mode WAL) | Penyimpanan ringan, cepat, dan aman untuk transaksi konkuren |
| AI Engine | Gemini API (Text & Vision) | Ekstraksi transaksi natural, audit keuangan, & pembacaan struk |
| Frontend & PWA | React, TypeScript, Vite, Tailwind CSS v4, Dexie.js | UI responsif lintas perangkat, cache & outbox *offline-first* |
| Mobile Native | Tauri v2 | Wrapper aplikasi Android/iOS ringan berbasis webview + Rust |
| WhatsApp Bridge | Node.js, Baileys | Koneksi sesi WhatsApp Web & pengiriman OTP / balasan bot |
| Infrastruktur | Docker, Docker Compose, Caddy | Kontainerisasi, *gzip/zstd*, dan HTTPS otomatis |

---

## Struktur Proyek

```text
SiWowok/
├── backend/                # Server Rust (Axum, auth, ledger, sync, AI, SQLite)
│   ├── migrations/         # Skema & migrasi SQLite
│   └── src/
├── frontend/               # Aplikasi React + TypeScript + Tailwind v4 + PWA
│   ├── public/             # manifest.webmanifest & Service Worker (sw.js)
│   ├── src/                # Komponen UI, IndexedDB, tema, ekspor CSV/PDF
│   └── src-tauri/          # Konfigurasi aplikasi native Tauri v2
├── wa-bridge/              # Bridge WhatsApp (Baileys, QR/Pairing, cache LID)
├── Dockerfile              # Build multi-stage (Frontend + Rust + WA Bridge)
├── docker-compose.yml      # Orkestrasi container & persistent volume /data
├── docker-entrypoint.sh    # Entrypoint startup Rust + WA Bridge
├── .env.example            # Template konfigurasi environment
└── DEPLOY.md               # Panduan lengkap deployment VPS Linux
```

---

## Menjalankan di Lokal

### Prasyarat
- **Rust** (`cargo` + `rustc` stabil)
- **Node.js** (v20+ LTS) & `npm`
- **Gemini API Key** dari [Google AI Studio](https://aistudio.google.com/apikey) *(opsional, dibutuhkan untuk fitur AI & scan struk)*

### Langkah Cepat
```bash
git clone https://github.com/Ibra-Khalid-Londang/SiWowok.git
cd SiWowok
cp .env.example .env
```

Lengkapi variabel yang diperlukan di `.env`, lalu jalankan masing-masing layanan:

```bash
# 1. Jalankan backend Rust (port 8080)
cargo run --manifest-path backend/Cargo.toml

# 2. Jalankan frontend dev server (terminal baru)
cd frontend && npm install && npm run dev

# 3. (Opsional) Jalankan WhatsApp Bridge (terminal baru)
cd wa-bridge && npm install && node index.mjs
```

> Untuk pengguna Windows, tersedia skrip helper [`start-wowok.ps1`](start-wowok.ps1).

---

## Deployment Produksi (Docker + Caddy)

Proyek ini siap dijalankan di VPS Linux hemat daya (RAM 512 MB – 1 GB sudah memadai berkat Rust + SQLite).

```bash
cp .env.example .env
# Set DEV_EXPOSE_OTP=false, JWT_SECRET acak yang kuat, dan GEMINI_API_KEY
docker compose up -d --build
```

Panduan langkah demi langkah (swap, volume `/data`, pairing WA melalui SSH tunnel, dan konfigurasi reverse proxy Caddy HTTPS) tersedia di [**`DEPLOY.md`**](DEPLOY.md).

---

## Unduh & Build Aplikasi Android (Tauri v2)

### Unduh APK Siap Pasang (GitHub Releases)
Setiap tag rilis (`v*`) otomatis memicu GitHub Actions ([`build-android-apk.yml`](.github/workflows/build-android-apk.yml)) untuk mem-build dan menandatangani APK ARM64 secara gratis di cloud:
- Unduh **`SiWowok-v1.0.8-arm64.apk`** dari halaman [**GitHub Releases**](https://github.com/Ibra-Khalid-Londang/SiWowok/releases).

### Build Manual di Lokal
Pastikan Android Studio SDK & NDK sudah terpasang, lalu jalankan dari folder `frontend/`:

```bash
cd frontend
npx @tauri-apps/cli@2 icon src-tauri/app-icon.png
npx @tauri-apps/cli@2 android init
VITE_API_BASE_URL=https://domain-kamu.com npx @tauri-apps/cli@2 android build --apk --target aarch64
```

---

## Strategi Branching

Repository ini mengikuti alur **GitFlow** agar riwayat rilis dan pengembangan tetap terstruktur:

| Branch | Fungsi |
| --- | --- |
| `main` | Kode stabil produksi (setiap rilis ditandai tag semantik seperti `v1.0.0`) |
| `develop` | Integrasi fitur & pengujian sebelum naik ke rilis |
| `release/*` | Persiapan versi rilis, dokumentasi, dan finalisasi metadata |
| `feat/*` | Pengembangan fitur baru (mis. `feat/mobile-android-apk`) |
| `ci/*` | Konfigurasi otomasi CI/CD & workflow build (mis. `ci/automated-checks`) |

---

## Variabel Environment Utama

Salin dari [`.env.example`](.env.example). Jangan pernah commit file `.env` atau sesi `wa-bridge/auth_session/` ke repository publik.

| Variabel | Fungsi |
| --- | --- |
| `HOST` / `PORT` | Alamat & port server Rust (default `127.0.0.1:8080`) |
| `DATABASE_URL` | Lokasi database SQLite (`sqlite://wowok.db?mode=rwc`) |
| `JWT_SECRET` | Kunci penandatanganan token sesi JWT (wajib diganti di produksi) |
| `DEV_EXPOSE_OTP` | Set `false` saat produksi; `true` hanya untuk pengembangan lokal |
| `GEMINI_API_KEY` | Kunci API Gemini untuk pemrosesan bahasa alami & pembacaan struk |
| `WA_BRIDGE_SECRET` | Token autentikasi internal antara server Rust dan `wa-bridge` |

---

## Lisensi & Kontribusi

Dikembangkan secara mandiri oleh **Ibra Khalid Londang** sebagai proyek aplikasi keuangan pribadi *full-stack* berbasis **Rust + React + AI**.  
*Issue* dan saran pengembangan sangat terbuka melalui tab **Issues** di repository ini.
