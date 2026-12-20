-- Tambah kolom foto profil (Data URL terkompresi 256x256, ~15-25KB, otomatis jalan Offline!)
ALTER TABLE users ADD COLUMN avatar_url TEXT;
