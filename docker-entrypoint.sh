#!/bin/sh
set -e

mkdir -p /data/auth_session

# Jalankan Jembatan WhatsApp (Baileys) di latar belakang
node /app/wa-bridge/index.mjs &
WA_PID=$!

# Pastikan proses WA ikut berhenti rapi saat container dimatikan
trap 'kill "$WA_PID" 2>/dev/null || true' TERM INT

# Jalankan Server Utama Wowok (Rust) di foreground
exec /app/wowok-backend
