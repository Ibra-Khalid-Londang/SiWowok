-- Skema Awal Database Wowok (SQLite Mode WAL, Siap Migrasi PostgreSQL & Offline-First Sync)

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY NOT NULL,
    phone_number TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL DEFAULT 'Bosku',
    default_wallet_id TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS otp_codes (
    id TEXT PRIMARY KEY NOT NULL,
    phone_number TEXT NOT NULL,
    code_hash TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    expires_at TEXT NOT NULL,
    used INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_otp_phone ON otp_codes(phone_number, used);

CREATE TABLE IF NOT EXISTS wallets (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    wallet_type TEXT NOT NULL DEFAULT 'CASH', -- CASH, BANK, EWALLET
    balance INTEGER NOT NULL DEFAULT 0,       -- Disimpan dalam satuan Rupiah penuh (i64) agar akurat tanpa error desimal
    icon TEXT NOT NULL DEFAULT 'wallet',
    color TEXT NOT NULL DEFAULT '#10b981',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_wallets_user ON wallets(user_id, updated_at);

CREATE TABLE IF NOT EXISTS categories (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL, -- EXPENSE atau INCOME
    icon TEXT NOT NULL DEFAULT 'tag',
    color TEXT NOT NULL DEFAULT '#6366f1',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_categories_user ON categories(user_id, kind);

CREATE TABLE IF NOT EXISTS transactions (
    id TEXT PRIMARY KEY NOT NULL,              -- UUID (bisa dibuat dari HP/Web saat Offline tanpa bentrok)
    user_id TEXT NOT NULL,
    wallet_id TEXT NOT NULL,
    target_wallet_id TEXT,                     -- Diisi hanya jika tx_type = 'TRANSFER'
    category_id TEXT,                          -- Opsional untuk TRANSFER
    tx_type TEXT NOT NULL,                     -- EXPENSE, INCOME, TRANSFER
    amount INTEGER NOT NULL,                   -- Nominal Rupiah positif (> 0)
    description TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL DEFAULT 'APP',        -- APP, WA, OFFLINE_SYNC
    tx_date TEXT NOT NULL,                     -- Tanggal transaksi (ISO-8601)
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,                           -- Soft-delete agar perangkat offline tahu jika ada data yang dihapus
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY (wallet_id) REFERENCES wallets(id),
    FOREIGN KEY (target_wallet_id) REFERENCES wallets(id),
    FOREIGN KEY (category_id) REFERENCES categories(id)
);

CREATE INDEX IF NOT EXISTS idx_tx_user_date ON transactions(user_id, tx_date DESC);
CREATE INDEX IF NOT EXISTS idx_tx_user_updated ON transactions(user_id, updated_at);

-- Tabel Antrean Draft Konfirmasi Bertumpuk (Mendukung fitur: "Eh, catatan yang sebelumnya tadi jadi dicatat juga gak?")
CREATE TABLE IF NOT EXISTS pending_confirmations (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL,
    channel TEXT NOT NULL,                     -- WA atau APP
    raw_input TEXT NOT NULL,                   -- Pesan asli pengguna (atau '[Foto Struk]')
    items_json TEXT NOT NULL,                  -- Array JSON draft transaksi hasil tangkapan Wowok
    wowok_comment TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'PENDING',    -- PENDING, CONFIRMED, CANCELLED, EXPIRED
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_pending_user_status ON pending_confirmations(user_id, status, created_at);

CREATE TABLE IF NOT EXISTS chat_logs (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL,
    channel TEXT NOT NULL,                     -- WA atau APP
    sender TEXT NOT NULL,                      -- USER atau WOWOK
    message TEXT NOT NULL,
    metadata_json TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_chat_user_time ON chat_logs(user_id, created_at DESC);
