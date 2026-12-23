import { applyLocalBalanceDelta, generateId, localDb } from "./offlineDb";
import type {
  Category,
  ChatMessage,
  PendingDraft,
  QuickAction,
  Transaction,
  TxType,
  UserProfile,
  Wallet,
} from "./types";

const IS_NATIVE_SHELL =
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || window.location.hostname === "tauri.localhost");

const API_BASE =
  import.meta.env.VITE_API_BASE_URL || (IS_NATIVE_SHELL ? "http://48.193.41.5" : "");

export function getSavedToken(): string | null {
  return localStorage.getItem("wowok_token");
}

export function getSavedUser(): UserProfile | null {
  const raw = localStorage.getItem("wowok_user");
  if (!raw) return null;
  try {
    return JSON.parse(raw) as UserProfile;
  } catch {
    return null;
  }
}

export function saveSession(token: string, user: UserProfile) {
  localStorage.setItem("wowok_token", token);
  localStorage.setItem("wowok_user", JSON.stringify(user));
}

export async function clearSession() {
  localStorage.removeItem("wowok_token");
  localStorage.removeItem("wowok_user");
  localStorage.removeItem("wowok_last_synced_at");
  await localDb.wallets.clear();
  await localDb.categories.clear();
  await localDb.transactions.clear();
  await localDb.outbox.clear();
}

async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const token = getSavedToken();
  const headers = new Headers(init.headers || {});
  if (token) {
    headers.set("Authorization", `Bearer ${token}`);
  }
  if (!(init.body instanceof FormData) && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }

  let resp: Response;
  try {
    resp = await fetch(`${API_BASE}${path}`, {
      ...init,
      headers,
    });
  } catch {
    throw new Error("Gagal terhubung ke server SiWowok. Periksa koneksi internet lalu coba lagi.");
  }

  const data = await resp.json().catch(() => ({}));
  if (!resp.ok || data.ok === false) {
    throw new Error(data.error || `Gagal menghubungi server (${resp.status})`);
  }
  return data as T;
}

export async function requestOtp(phoneNumber: string) {
  return apiFetch<{
    ok: boolean;
    phone_number: string;
    message: string;
    wa_delivered?: boolean;
    dev_otp_code?: string;
  }>("/api/auth/request-otp", {
    method: "POST",
    body: JSON.stringify({ phone_number: phoneNumber }),
  });
}

export async function verifyOtp(phoneNumber: string, otpCode: string, name?: string) {
  return apiFetch<{
    ok: boolean;
    token: string;
    user: UserProfile;
  }>("/api/auth/verify-otp", {
    method: "POST",
    body: JSON.stringify({ phone_number: phoneNumber, otp_code: otpCode, name }),
  });
}

/**
 * Mesin Sinkronisasi Offline-First <-> Server Rust
 * Mengirim semua antrean Outbox yang dicatat saat Offline,
 * lalu menarik data terbaru (termasuk yang dicatat via WhatsApp!) ke IndexedDB lokal.
 */
export async function syncWithServer(): Promise<{
  online: boolean;
  pendingCount: number;
  user?: UserProfile;
}> {
  const token = getSavedToken();
  if (!token || !navigator.onLine) {
    const count = await localDb.outbox.count();
    return { online: false, pendingCount: count };
  }

  try {
    const outboxItems = await localDb.outbox.orderBy("created_at").toArray();
    const lastSyncedAt = localStorage.getItem("wowok_last_synced_at");

    const resp = await apiFetch<{
      ok: boolean;
      synced_at: string;
      applied_ops: string[];
      user: UserProfile;
      wallets: Wallet[];
      categories: Category[];
      transactions: Transaction[];
    }>("/api/sync", {
      method: "POST",
      body: JSON.stringify({
        last_synced_at: lastSyncedAt,
        mutations: outboxItems,
      }),
    });

    if (resp.applied_ops.length > 0) {
      await localDb.outbox.bulkDelete(resp.applied_ops);
    }

    localStorage.setItem("wowok_user", JSON.stringify(resp.user));
    localStorage.setItem("wowok_last_synced_at", resp.synced_at);

    await localDb.transaction("rw", localDb.wallets, localDb.categories, localDb.transactions, async () => {
      await localDb.wallets.clear();
      await localDb.wallets.bulkPut(resp.wallets);

      await localDb.categories.clear();
      await localDb.categories.bulkPut(resp.categories);

      if (!lastSyncedAt) {
        await localDb.transactions.clear();
        await localDb.transactions.bulkPut(resp.transactions.filter((t) => !t.deleted_at));
      } else {
        for (const tx of resp.transactions) {
          if (tx.deleted_at) {
            await localDb.transactions.delete(tx.id);
          } else {
            await localDb.transactions.put(tx);
          }
        }
      }
    });

    const remaining = await localDb.outbox.count();
    return { online: true, pendingCount: remaining, user: resp.user };
  } catch {
    const count = await localDb.outbox.count();
    return { online: false, pendingCount: count };
  }
}

/**
 * Tambah Transaksi Offline-First:
 * Langsung tersimpan ke IndexedDB & mengupdate saldo dompet di layar seketika (0ms),
 * lalu disinkronkan ke server Rust jika online (atau masuk antrean jika offline!).
 */
export async function createTransactionOfflineFirst(input: {
  user_id: string;
  wallet_id: string;
  target_wallet_id?: string | null;
  category_id?: string | null;
  tx_type: TxType;
  amount: number;
  description: string;
  tx_date: string;
}) {
  const now = new Date().toISOString();
  const txId = generateId();
  const tx: Transaction = {
    id: txId,
    user_id: input.user_id,
    wallet_id: input.wallet_id,
    target_wallet_id: input.tx_type === "TRANSFER" ? input.target_wallet_id || null : null,
    category_id: input.tx_type === "TRANSFER" ? null : input.category_id || null,
    tx_type: input.tx_type,
    amount: input.amount,
    description: input.description,
    source: navigator.onLine ? "APP" : "OFFLINE_SYNC",
    tx_date: input.tx_date || now,
    created_at: now,
    updated_at: now,
    deleted_at: null,
  };

  await localDb.transactions.put(tx);
  await applyLocalBalanceDelta(
    tx.tx_type,
    tx.wallet_id,
    tx.target_wallet_id,
    tx.amount,
    1
  );

  await localDb.outbox.put({
    op_id: generateId(),
    action: "CREATE",
    data: {
      id: tx.id,
      wallet_id: tx.wallet_id,
      target_wallet_id: tx.target_wallet_id,
      category_id: tx.category_id,
      tx_type: tx.tx_type,
      amount: tx.amount,
      description: tx.description,
      source: tx.source,
      tx_date: tx.tx_date,
    },
    created_at: now,
  });

  if (navigator.onLine) {
    await syncWithServer();
  }
}

export async function updateTransactionOfflineFirst(
  txId: string,
  updates: {
    wallet_id: string;
    target_wallet_id?: string | null;
    category_id?: string | null;
    tx_type: TxType;
    amount: number;
    description: string;
    tx_date: string;
  }
) {
  const existing = await localDb.transactions.get(txId);
  if (!existing) return;

  const now = new Date().toISOString();
  // Batalkan efek lama di lokal
  await applyLocalBalanceDelta(
    existing.tx_type,
    existing.wallet_id,
    existing.target_wallet_id,
    existing.amount,
    -1
  );

  const updatedTx: Transaction = {
    ...existing,
    wallet_id: updates.wallet_id,
    target_wallet_id: updates.tx_type === "TRANSFER" ? updates.target_wallet_id || null : null,
    category_id: updates.tx_type === "TRANSFER" ? null : updates.category_id || null,
    tx_type: updates.tx_type,
    amount: updates.amount,
    description: updates.description,
    tx_date: updates.tx_date,
    updated_at: now,
  };

  await localDb.transactions.put(updatedTx);
  await applyLocalBalanceDelta(
    updatedTx.tx_type,
    updatedTx.wallet_id,
    updatedTx.target_wallet_id,
    updatedTx.amount,
    1
  );

  await localDb.outbox.put({
    op_id: generateId(),
    action: "UPDATE",
    tx_id: txId,
    data: {
      wallet_id: updatedTx.wallet_id,
      target_wallet_id: updatedTx.target_wallet_id,
      category_id: updatedTx.category_id,
      tx_type: updatedTx.tx_type,
      amount: updatedTx.amount,
      description: updatedTx.description,
      tx_date: updatedTx.tx_date,
    },
    created_at: now,
  });

  if (navigator.onLine) {
    await syncWithServer();
  }
}

export async function deleteTransactionOfflineFirst(txId: string) {
  const existing = await localDb.transactions.get(txId);
  if (!existing) return;

  await applyLocalBalanceDelta(
    existing.tx_type,
    existing.wallet_id,
    existing.target_wallet_id,
    existing.amount,
    -1
  );
  await localDb.transactions.delete(txId);

  await localDb.outbox.put({
    op_id: generateId(),
    action: "DELETE",
    tx_id: txId,
    created_at: new Date().toISOString(),
  });

  if (navigator.onLine) {
    await syncWithServer();
  }
}

export async function createNewWallet(input: {
  name: string;
  wallet_type: string;
  initial_balance: number;
  icon?: string;
  color?: string;
  set_as_default: boolean;
}) {
  const res = await apiFetch<{ ok: boolean; wallet: Wallet }>("/api/wallets", {
    method: "POST",
    body: JSON.stringify(input),
  });
  await syncWithServer();
  return res.wallet;
}

export async function updateWallet(
  walletId: string,
  input: {
    name?: string;
    wallet_type?: string;
    balance?: number;
    icon?: string;
    color?: string;
    set_as_default?: boolean;
  }
) {
  const res = await apiFetch<{ ok: boolean; wallet: Wallet }>(
    `/api/wallets/${walletId}`,
    {
      method: "PATCH",
      body: JSON.stringify(input),
    }
  );
  await syncWithServer();
  return res.wallet;
}

export async function deleteWallet(walletId: string) {
  const res = await apiFetch<{ ok: boolean; deleted_id: string }>(
    `/api/wallets/${walletId}`,
    {
      method: "DELETE",
    }
  );
  await syncWithServer();
  return res;
}

export async function createCategory(input: {
  name: string;
  kind: "EXPENSE" | "INCOME";
  color?: string;
}) {
  const res = await apiFetch<{ ok: boolean; category: Category }>(
    "/api/categories",
    {
      method: "POST",
      body: JSON.stringify(input),
    }
  );
  await syncWithServer();
  return res.category;
}

export async function deleteCategory(catId: string) {
  const res = await apiFetch<{ ok: boolean; deleted_id: string }>(
    `/api/categories/${catId}`,
    {
      method: "DELETE",
    }
  );
  await syncWithServer();
  return res;
}

export async function fetchSyncVersion(): Promise<string | null> {
  const token = getSavedToken();
  if (!token || !navigator.onLine) return null;
  try {
    const res = await apiFetch<{ ok: boolean; version: string }>("/api/sync/version");
    return res.version || "";
  } catch {
    return null;
  }
}

export async function setDefaultWallet(walletId: string) {
  return updateUserProfile({ default_wallet_id: walletId });
}

export async function updateUserProfile(input: {
  name?: string;
  default_wallet_id?: string;
  avatar_url?: string;
}) {
  const res = await apiFetch<{ ok: boolean; user: UserProfile }>("/api/auth/profile", {
    method: "PATCH",
    body: JSON.stringify(input),
  });
  localStorage.setItem("wowok_user", JSON.stringify(res.user));
  return res.user;
}

export interface ChatTurnResponse {
  reply: string;
  pending_drafts: PendingDraft[];
  quick_actions: QuickAction[];
  saved_transactions: Transaction[];
}

export async function fetchChatHistory(before?: string, limit = 40) {
  const params = new URLSearchParams();
  params.set("limit", String(limit));
  if (before) params.set("before", before);
  return apiFetch<{
    ok: boolean;
    messages: ChatMessage[];
    has_more: boolean;
    pending_drafts: PendingDraft[];
    quick_actions: QuickAction[];
    gemini_configured: boolean;
  }>(`/api/chat/history?${params.toString()}`);
}

export async function sendWowokChat(message: string) {
  const res = await apiFetch<{ ok: boolean; result: ChatTurnResponse }>("/api/chat/message", {
    method: "POST",
    body: JSON.stringify({ message }),
  });
  if (res.result.saved_transactions.length > 0) {
    await syncWithServer();
  }
  return res.result;
}

export async function sendWowokConfirm(action: string) {
  const res = await apiFetch<{ ok: boolean; result: ChatTurnResponse }>("/api/chat/confirm", {
    method: "POST",
    body: JSON.stringify({ action }),
  });
  if (res.result.saved_transactions.length > 0) {
    await syncWithServer();
  }
  return res.result;
}

export async function uploadReceiptToWowok(file: File, caption: string) {
  const form = new FormData();
  form.append("image", file);
  if (caption.trim()) {
    form.append("caption", caption.trim());
  }
  return apiFetch<{
    ok: boolean;
    image_deleted: boolean;
    result: ChatTurnResponse;
  }>("/api/chat/receipt", {
    method: "POST",
    body: form,
  });
}

export const APP_VERSION = "1.0.13";

export interface OtaManifestInfo {
  ok: boolean;
  available: boolean;
  version: string;
  min_native_version: string;
  sha256: string;
  size_bytes: number;
  size_label: string;
  bundle_url: string;
  file_count: number;
  highlights: string[];
  mandatory: boolean;
}

export interface AppVersionInfo {
  ok: boolean;
  current_server_version: string;
  latest_version: string;
  release_url: string;
  apk_url: string | null;
  apk_name: string | null;
  apk_size_bytes: number | null;
  apk_size_label: string | null;
  release_notes: string | null;
  highlights: string[];
  mandatory: boolean;
  published_at: string | null;
  cached: boolean;
  ota?: OtaManifestInfo | null;
}

export function resolveApiUrl(path: string): string {
  const trimmed = path.trim();
  if (!trimmed || trimmed.startsWith("//") || /^[a-z][a-z0-9+.-]*:/i.test(trimmed)) {
    throw new Error("URL API relatif tidak valid");
  }
  const normalized = trimmed.startsWith("/") ? trimmed : `/${trimmed}`;
  if (normalized.includes("..") || normalized.includes("\\")) {
    throw new Error("Path API tidak aman");
  }
  return `${API_BASE}${normalized}`;
}

export function parseSemverTuple(raw: string): [number, number, number] | null {
  if (typeof raw !== "string") return null;
  const clean = raw.trim().replace(/^[vV]/, "").split(/[-+]/)[0];
  if (!/^[0-9]{1,5}(\.[0-9]{1,5}){0,2}$/.test(clean)) return null;
  const parts = clean.split(".");
  const a = Number(parts[0]);
  const b = Number(parts[1] ?? "0");
  const c = Number(parts[2] ?? "0");
  if (![a, b, c].every((n) => Number.isInteger(n) && n >= 0)) return null;
  return [a, b, c];
}

export function isNewerSemver(current: string, latest: string): boolean {
  const ca = parseSemverTuple(current);
  const cb = parseSemverTuple(latest);
  if (!ca || !cb) return false;
  for (let i = 0; i < 3; i++) {
    if (cb[i] > ca[i]) return true;
    if (cb[i] < ca[i]) return false;
  }
  return false;
}

export function isVersionAtLeast(current: string, minimum: string): boolean {
  const ca = parseSemverTuple(current);
  const cm = parseSemverTuple(minimum);
  if (!ca || !cm) return false;
  for (let i = 0; i < 3; i++) {
    if (ca[i] > cm[i]) return true;
    if (ca[i] < cm[i]) return false;
  }
  return true;
}

function normalizeStringList(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((item): item is string => typeof item === "string" && item.trim().length > 0);
}

export async function fetchLatestAppVersion(
  forceFresh = false
): Promise<AppVersionInfo | null> {
  const ctrl = new AbortController();
  const timer = window.setTimeout(() => ctrl.abort(), 8000);
  try {
    const qs = forceFresh ? "?fresh=true" : "";
    const resp = await fetch(`${API_BASE}/api/app/version${qs}`, {
      cache: "no-store",
      signal: ctrl.signal,
    });
    if (!resp.ok) return null;
    const data = (await resp.json()) as Partial<AppVersionInfo> | null;
    if (!data || data.ok !== true || typeof data.latest_version !== "string") {
      return null;
    }
    const safeOta =
      data.ota &&
      typeof data.ota === "object" &&
      data.ota.available === true &&
      typeof data.ota.version === "string" &&
      typeof data.ota.min_native_version === "string" &&
      typeof data.ota.sha256 === "string" &&
      typeof data.ota.bundle_url === "string"
        ? {
            ...data.ota,
            highlights: normalizeStringList(data.ota.highlights),
          }
        : null;

    return {
      ok: true,
      current_server_version:
        typeof data.current_server_version === "string"
          ? data.current_server_version
          : APP_VERSION,
      latest_version: data.latest_version,
      release_url: typeof data.release_url === "string" ? data.release_url : "",
      apk_url: typeof data.apk_url === "string" ? data.apk_url : null,
      apk_name: typeof data.apk_name === "string" ? data.apk_name : null,
      apk_size_bytes: typeof data.apk_size_bytes === "number" ? data.apk_size_bytes : null,
      apk_size_label: typeof data.apk_size_label === "string" ? data.apk_size_label : null,
      release_notes: typeof data.release_notes === "string" ? data.release_notes : null,
      highlights: normalizeStringList(data.highlights),
      mandatory: Boolean(data.mandatory),
      published_at: typeof data.published_at === "string" ? data.published_at : null,
      cached: Boolean(data.cached),
      ota: safeOta,
    };
  } catch {
    return null;
  } finally {
    window.clearTimeout(timer);
  }
}
