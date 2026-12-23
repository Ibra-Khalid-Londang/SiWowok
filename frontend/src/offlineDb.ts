import Dexie, { type Table } from "dexie";
import type { Category, OutboxMutation, Transaction, Wallet } from "./types";

export class WowokOfflineDB extends Dexie {
  wallets!: Table<Wallet, string>;
  categories!: Table<Category, string>;
  transactions!: Table<Transaction, string>;
  outbox!: Table<OutboxMutation, string>;

  constructor() {
    super("WowokOfflineDB");
    this.version(1).stores({
      wallets: "id, user_id, name",
      categories: "id, user_id, kind, name",
      transactions: "id, user_id, wallet_id, category_id, tx_type, tx_date, updated_at",
      outbox: "op_id, action, created_at",
    });
  }
}

export const localDb = new WowokOfflineDB();

export function generateId(): string {
  if (typeof crypto !== "undefined" && crypto.randomUUID) {
    return crypto.randomUUID();
  }
  return `offline-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

const IDR_FORMATTER = new Intl.NumberFormat("id-ID");

export function formatRupiah(amount: number): string {
  const neg = amount < 0;
  const formatted = IDR_FORMATTER.format(Math.abs(amount));
  return neg ? `-Rp${formatted}` : `Rp${formatted}`;
}

/**
 * Terapkan efek saldo secara instan di database lokal (IndexedDB)
 * sehingga aplikasi bekerja 100% akurat saat tanpa sinyal internet!
 */
export async function applyLocalBalanceDelta(
  txType: string,
  walletId: string,
  targetWalletId: string | null | undefined,
  amount: number,
  direction: 1 | -1
) {
  const wallet = await localDb.wallets.get(walletId);
  if (wallet) {
    let delta = 0;
    if (txType === "EXPENSE" || txType === "TRANSFER") {
      delta = -amount * direction;
    } else if (txType === "INCOME") {
      delta = amount * direction;
    }
    await localDb.wallets.update(walletId, {
      balance: wallet.balance + delta,
      updated_at: new Date().toISOString(),
    });
  }

  if (txType === "TRANSFER" && targetWalletId) {
    const target = await localDb.wallets.get(targetWalletId);
    if (target) {
      await localDb.wallets.update(targetWalletId, {
        balance: target.balance + amount * direction,
        updated_at: new Date().toISOString(),
      });
    }
  }
}
