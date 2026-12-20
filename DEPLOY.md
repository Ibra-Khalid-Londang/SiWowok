# Panduan Deploy **Wowok** Online 24 Jam (Gratis & Aman)

Paket Docker ini menggabungkan **Server Rust (`wowok-backend`) + Web PWA (`frontend/dist`) + Bot WhatsApp (`wa-bridge`)** ke dalam **1 container ringan** (~60–90 MB RAM) dengan volume permanen `/data` untuk menyimpan database `wowok.db` dan sesi login WhatsApp `auth_session/`.

---

## Opsi 1 (Paling Direkomendasikan): **Oracle Cloud Always Free VPS** — Gratis Selamanya, 24 Jam Nonstop!
> Catatan: Registrasi Oracle Cloud meminta kartu debit berlogo Visa/Mastercard (misal Bank Jago / Jenius / Blu / SeaBank / Mandiri) hanya untuk verifikasi identitas (tidak ada tagihan bulanan pada tier **Always Free**).

### Langkah 1: Buat VM Ubuntu Gratis
1. Daftar/login ke **https://cloud.oracle.com/**.
2. Masuk ke **Compute → Instances → Create Instance**.
3. Pilih Image **Ubuntu 24.04 Minimal / Standard** dan Shape yang berlabel **`Always Free-eligible`** (AMD 1 GB RAM atau Ampere A1 ARM).
4. Unduh **SSH Private Key** (`ssh-key.key`) dan catat **Public IP** servermu.
5. Di menu **Subnet → Security List → Ingress Rules**, buka port **TCP `80`**, **`443`** (untuk HTTPS), dan **`8080`** (jika tes tanpa domain dulu). *Jangan buka port `3001` ke publik!*

### Langkah 2: Install Docker di VPS
Hubungkan lewat terminal laptopmu:
```bash
ssh -i ssh-key.key ubuntu@IP_VPS_KAMU
```
Lalu jalankan:
```bash
curl -fsSL https://get.docker.com | sh
sudo usermod -aG docker $USER
newgrp docker
```

### Langkah 3: Upload Proyek & Siapkan `.env` Produksi
Upload folder `c:\wowok` ke server (lewat GitHub private repo / `scp`), lalu masuk ke folder proyek:
```bash
cd wowok
cp .env.example .env
nano .env
```
Pastikan nilai produksi di `.env` sudah aman:
```env
JWT_SECRET=ganti-dengan-string-acak-minimal-32-karakter
DEV_EXPOSE_OTP=false
GEMINI_API_KEY=ISI_GEMINI_API_KEY_KAMU
WA_BRIDGE_SECRET=ganti-dengan-secret-acak-kuat
```
*(Tips generate string acak kuat di Linux: `openssl rand -hex 32`)*

### Langkah 4: Jalankan 24 Jam Nonstop!
```bash
docker compose up -d --build
```
Cek log untuk memastikan server & bot WA hidup:
```bash
docker compose logs -f
```

### Langkah 5: Tautkan Nomor Bot WhatsApp Sekali Saja (Aman lewat SSH Tunnel)
Karena port `3001` sengaja dikunci di `127.0.0.1` VPS agar orang asing tidak bisa membajak QR bot-mu, buka tunnel dari PowerShell di laptopmu:
```powershell
ssh -i ssh-key.key -L 3001:127.0.0.1:3001 ubuntu@IP_VPS_KAMU
```
Lalu buka **http://127.0.0.1:3001** di browser laptopmu dan **Scan QR / masukkan Kode 8-Digit** untuk nomor bot (`6285922550014`). Sesi tersimpan permanen di volume Docker `/data/auth_session` — setelah ini laptopmu boleh dimatikan dan **Bot Wowok tetap aktif 24 jam nonstop!**

---

## Opsi 2: VPS Linux Murah Lainnya (IDCloudHost / Biznet Gio / Hetzner / DigitalOcean)
Langkahnya **100% sama persis** dengan Langkah 2–5 di atas! Paket paling kecil (1 GB RAM) sudah sangat lega untuk Rust + Baileys.

---

## Bonus: Pasang HTTPS Otomatis (Wajib untuk Production & PWA Install!)
Jika sudah punya domain (misal `wowok.domainmu.com` diarahkan ke IP VPS via Cloudflare Proxy **Orange Cloud** untuk proteksi DDoS gratis!), pasang **Caddy** di VPS:
```bash
sudo apt install -y caddy
echo "wowok.domainmu.com {
    reverse_proxy 127.0.0.1:8080
}" | sudo tee /etc/caddy/Caddyfile
sudo systemctl reload caddy
```
Caddy otomatis mengurus sertifikat SSL/HTTPS gratis selamanya!

---

## Checklist Keamanan Sebelum Publik
- [ ] `JWT_SECRET` sudah diganti dengan `openssl rand -hex 32`
- [ ] `WA_BRIDGE_SECRET` sudah diganti dengan string acak kuat
- [ ] `DEV_EXPOSE_OTP=false` (kode OTP dikirim langsung ke WhatsApp pengguna, tidak tampil di layar!)
- [ ] Port `3001` (Panel Scan QR) **tidak** dibuka ke internet publik
- [ ] Server berada di balik HTTPS (Caddy / Cloudflare Proxy)
- [ ] Rutin backup database `/data/wowok.db`
