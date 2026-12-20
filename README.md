# Wowok ("Wok") — Asisten Dompet & Keuangan Pintar (Web, HP & WhatsApp)
Dibangun dari nol mengikuti siklus **SDLC** dengan **Rust (`Axum` + `SQLite Mode WAL`)**, **React + TypeScript + Dexie.js (Offline-First PWA)**, **Tauri v2 Mobile**, **Gemini Multimodal Free Tier**, dan **Meta WhatsApp Business Cloud API Resmi**.

---

## Fitur Utama yang Sudah Aktif
1. **Login Nomor WhatsApp + OTP** (`/api/auth/request-otp` & `/api/auth/verify-otp`) — otomatis membuatkan akun, 3 dompet awal (*Tunai*, *Rekening BCA*, *ShopeePay / GoPay*), dan 9 kategori pintar.
2. **Chatbot AI "Wowok" Bahasa Sehari-hari & Multi-Item** — langsung paham:
   - `"50000 beli anting di shopee"` -> Rp50.000 (*Belanja Online*, *ShopeePay / GoPay*)
   - `"2000 batagor"` -> Rp2.000 (*Makan & Jajan*, *Tunai*)
   - `"31 ribu belanja kebutuhan makan"` -> Rp31.000
   - `"tadi beli batagor 2000 terus es teh 5 ribu sama bensin 20rb"` -> merangkum 3 item sekaligus!
   - `"gajian 5 juta masuk BCA"` & `"topup shopeepay 100 ribu dari BCA"` (Pemasukan & Pindah Saldo).
3. **Wajib Konfirmasi & Antrean Draft Bertumpuk** — selalu menanyakan konfirmasi sebelum masuk pembukuan. Jika kamu lupa konfirmasi transaksi sebelumnya lalu mengirim pesan baru, Wowok mencatat draft baru sekaligus bertanya: *"Eh ngomong-ngomong, catatan yang sebelumnya tadi jadi dicatat juga gak?"* (`[Catat Semua Sekaligus]`, `[Catat yang Baru Aja]`, `[Batalin yang Lama]`).
4. **Audit Keuangan + Guardrails Ketat** — tanya *"ke mana uangku habis, padahal kemarin masih ada 60 ribo"* dan Wowok membeberkan rincian nyata dari SQLite. Tanya luar topik seperti *"siapa nama asli jokowi"* dan Wowok menolak tegas dengan gaya cerewetnya!
5. **Baca Foto Struk Zero-Retention** — foto struk diproses murni di RAM untuk dibaca oleh Gemini Vision (`store: false`) dan **langsung dihapus seketika** setelah terbaca (0 byte tersimpan di disk).
6. **Aplikasi Web & HP Mode Offline-First** — saat tanpa internet, kamu tetap bisa membuka aplikasi, melihat saldo tiap dompet, mencari/memfilter riwayat, menambah/mengedit/menghapus transaksi manual, dan mengekspor laporan Excel/CSV/PDF. Begitu kembali online, antrean otomatis tersinkron ke server Rust (`/api/sync`).

---

## 1. Cara Menjalankan di Laptop Lokal
Cukup jalankan skrip satu klik ini di PowerShell:
```powershell
cd C:\Users\ibrak\.gemini\antigravity\scratch\wowok
.\start-wowok.ps1
```
Lalu buka browser di: **http://127.0.0.1:8080**

*(Saat mode lokal `DEV_EXPOSE_OTP=true`, kode OTP 6 digit akan otomatis muncul di layar login dan terminal agar mudah kamu coba).*

---

## 2. Cara Mengaktifkan Baca Foto Struk Gratis (Gemini API Key)
1. Buka **https://aistudio.google.com/apikey** (Gratis!).
2. Klik **Create API Key**, lalu tempel ke file `.env`:
   ```env
   GEMINI_API_KEY=AIzaSy...
   ```
3. Restart `start-wowok.ps1`. Sekarang tombol kamera di Ruang Chat Wowok maupun kirim foto struk di WhatsApp langsung bisa membaca nominal belanja otomatis!

---

## 3. Cara Menyambungkan ke WhatsApp Business Cloud API Resmi (Meta)
1. Buka **https://developers.facebook.com/** -> **Create App** -> Pilih **Other** -> **Business** -> Tambahkan produk **WhatsApp**.
2. Di menu **WhatsApp > API Setup**, salin **Temporary/System Access Token** dan **Phone Number ID** ke file `.env`:
   ```env
   WA_VERIFY_TOKEN=wowok-webhook-verify
   WA_ACCESS_TOKEN=EAAG...
   WA_PHONE_NUMBER_ID=1234567890...
   ```
3. Untuk mencoba dari laptop lokal tanpa sewa server dulu, jalankan Cloudflare Tunnel gratis:
   ```powershell
   cloudflared tunnel --url http://127.0.0.1:8080
   ```
4. Tempel URL HTTPS yang muncul ditambah `/api/webhook/whatsapp` ke menu **WhatsApp > Configuration > Callback URL** di Meta Dashboard, dengan Verify Token `wowok-webhook-verify`, lalu centang event `messages`.

---

## 4. Cara Build Aplikasi HP (Android APK) dengan Tauri v2
1. Pastikan Android Studio SDK & NDK terpasang, lalu jalankan sekali:
   ```powershell
   cd frontend
   npx @tauri-apps/cli@latest android init
   ```
2. Build APK ringan:
   ```powershell
   npx @tauri-apps/cli@latest android build
   ```
   *(Jangan lupa arahkan `VITE_API_BASE_URL=https://domain-server-wowok-kamu.com` saat membuild APK untuk HP agar aplikasi HP terhubung ke server online kamu).*

---

## 5. Rekomendasi Hosting Gratis / Super Murah untuk Server Rust + SQLite
Karena server Wowok ditulis dengan **Rust + SQLite**, pemakaian RAM-nya hanya **~20 MB**! Kamu bisa menaruhnya di:
- **Fly.io** (punya Persistent Volume 1GB untuk file `wowok.db` SQLite, sangat murah/hemat).
- **VPS Linux Murah (IDCloudHost / Biznet Gio / Hetzner / DigitalOcean)** paket terkecil (RAM 512MB–1GB sudah sanggup melayani ribuan pengguna!). Jangan lupa set `DEV_EXPOSE_OTP=false` dan ganti `JWT_SECRET` saat sudah online untuk publik.
