export interface UserProfile {
  id: string;
  phone_number: string;
  name: string;
  default_wallet_id: string | null;
  avatar_url?: string | null;
  created_at?: string;
  updated_at?: string;
}

export interface Wallet {
  id: string;
  user_id: string;
  name: string;
  wallet_type: "CASH" | "BANK" | "EWALLET" | string;
  balance: number;
  icon: string;
  color: string;
  created_at: string;
  updated_at: string;
  deleted_at?: string | null;
}

export interface Category {
  id: string;
  user_id: string;
  name: string;
  kind: "EXPENSE" | "INCOME" | string;
  icon: string;
  color: string;
  created_at: string;
  updated_at: string;
}

export type TxType = "EXPENSE" | "INCOME" | "TRANSFER";

export interface Transaction {
  id: string;
  user_id: string;
  wallet_id: string;
  target_wallet_id?: string | null;
  category_id?: string | null;
  tx_type: TxType;
  amount: number;
  description: string;
  source: string;
  tx_date: string;
  created_at: string;
  updated_at: string;
  deleted_at?: string | null;
}

export interface OutboxMutation {
  op_id: string;
  action: "CREATE" | "UPDATE" | "DELETE";
  tx_id?: string;
  data?: Record<string, unknown>;
  created_at: string;
}

export interface ChatMessage {
  id: string;
  channel: string;
  sender: "USER" | "WOWOK" | string;
  message: string;
  created_at: string;
}

export interface QuickAction {
  id: string;
  label: string;
  style: "primary" | "secondary" | "danger" | string;
}

export interface DraftTxItem {
  tx_type: string;
  amount: number;
  description: string;
  wallet_id: string;
  wallet_name: string;
  target_wallet_id?: string | null;
  target_wallet_name?: string | null;
  category_id?: string | null;
  category_name?: string | null;
}

export interface PendingDraft {
  id: string;
  raw_input: string;
  items: DraftTxItem[];
  wowok_comment: string;
  created_at: string;
}
