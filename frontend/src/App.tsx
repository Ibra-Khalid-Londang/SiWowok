import React, { startTransition, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeftRight,
  ArrowUpRight,
  ArrowDownLeft,
  Camera,
  CheckCircle2,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  CloudOff,
  Download,
  Eye,
  EyeOff,
  FileSpreadsheet,
  History,
  LogOut,
  MessageSquareText,
  Moon,
  Pencil,
  Plus,
  Printer,
  RefreshCw,
  Search,
  Send,
  ShieldCheck,
  Smartphone,
  Star,
  Sun,
  Tag,
  Trash2,
  Wallet as WalletIcon,
  Wifi,
  X,
} from "lucide-react";
import {
  APP_VERSION,
  clearSession,
  createCategory,
  createNewWallet,
  createTransactionOfflineFirst,
  deleteCategory,
  deleteTransactionOfflineFirst,
  deleteWallet,
  fetchChatHistory,
  fetchLatestAppVersion,
  fetchSyncVersion,
  getSavedToken,
  getSavedUser,
  isNewerSemver,
  isVersionAtLeast,
  requestOtp,
  resolveApiUrl,
  saveSession,
  sendWowokChat,
  sendWowokConfirm,
  setDefaultWallet,
  syncWithServer,
  updateTransactionOfflineFirst,
  updateUserProfile,
  updateWallet,
  uploadReceiptToWowok,
  verifyOtp,
  type AppVersionInfo,
} from "./api";
import {
  exportTransactionsToCsv,
  exportTransactionsToPrintablePdf,
} from "./exportReport";
import { formatRupiah, localDb } from "./offlineDb";
import { GlassDock } from "./GlassDock";
import {
  LiquidGlassDatePicker,
  LiquidGlassSelect,
} from "./LiquidGlassPickers";
import { triggerGlassRipple, updateGlassGlare } from "./touchFx";
import {
  WALLET_BRANDS,
  WALLET_GROUP_LABELS,
  WalletBrandBadge,
  resolveWalletBrand,
  type WalletBrand,
  type WalletBrandGroup,
} from "./walletBrands";
import type {
  Category,
  ChatMessage,
  QuickAction,
  Transaction,
  TxType,
  UserProfile,
  Wallet,
} from "./types";

type ActiveTab = "dashboard" | "chat" | "transactions" | "export";
type UiStyle = "aurora" | "clean" | "violet";

const THEME_OPTIONS: {
  id: UiStyle;
  name: string;
  desc: string;
  lightBg: string;
  darkBg: string;
  lightCard: string;
  darkCard: string;
  lightAccent: string;
  darkAccent: string;
  themeColorLight: string;
  themeColorDark: string;
}[] = [
  {
    id: "aurora",
    name: "Crystal Glass",
    desc: "Gradasi kaca",
    lightBg: "linear-gradient(135deg, #B8DBFF 0%, #D4C5FF 50%, #F6C8E8 100%)",
    darkBg: "radial-gradient(circle at 80% 20%, #1D4ED8 0%, #0B1120 62%, #06070B 100%)",
    lightCard: "rgba(255, 255, 255, 0.56)",
    darkCard: "rgba(255, 255, 255, 0.14)",
    lightAccent: "#1E3A8A",
    darkAccent: "#3B82F6",
    themeColorLight: "#BDD8FF",
    themeColorDark: "#06070B",
  },
  {
    id: "clean",
    name: "Clean Minimal",
    desc: "Bersih & tenang",
    lightBg: "linear-gradient(180deg, #F6F8FB 0%, #E8EDF4 100%)",
    darkBg: "#0B0D12",
    lightCard: "#FFFFFF",
    darkCard: "#181D28",
    lightAccent: "#0F172A",
    darkAccent: "#3B82F6",
    themeColorLight: "#F2F4F8",
    themeColorDark: "#0B0D12",
  },
  {
    id: "violet",
    name: "Velvet Violet",
    desc: "Ungu elegan",
    lightBg: "linear-gradient(135deg, #EDE9FE 0%, #DDD6FE 48%, #FCE7F3 100%)",
    darkBg: "radial-gradient(circle at 80% 20%, #6D28D9 0%, #170C2B 62%, #08060F 100%)",
    lightCard: "rgba(255, 255, 255, 0.58)",
    darkCard: "rgba(255, 255, 255, 0.13)",
    lightAccent: "#6D28D9",
    darkAccent: "#8B5CF6",
    themeColorLight: "#E6DEFF",
    themeColorDark: "#08060F",
  },
];

const VALID_STYLES = new Set<UiStyle>(["aurora", "clean", "violet"]);

const COLOR_SWATCHES = [
  "#111318", // Obsidian
  "#2563EB", // Cobalt
  "#059669", // Emerald
  "#D97706", // Amber
  "#DC2626", // Crimson
  "#7C3AED", // Violet
];

function shiftYearMonth(ym: string, deltaMonths: number): string {
  const [y, m] = ym.split("-").map(Number);
  const dt = new Date(y, m - 1 + deltaMonths, 1);
  return `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, "0")}`;
}

function formatMonthLabel(ym: string): string {
  const [y, m] = ym.split("-").map(Number);
  const dt = new Date(y, m - 1, 1);
  return dt.toLocaleDateString("id-ID", { month: "short", year: "numeric" });
}

function getGreeting(): string {
  const h = new Date().getHours();
  if (h < 11) return "Selamat pagi";
  if (h < 15) return "Selamat siang";
  if (h < 18) return "Selamat sore";
  return "Selamat malam";
}

function formatWalletTypeLabel(t: string): string {
  if (t === "BANK") return "Rekening Bank";
  if (t === "EWALLET") return "E-Wallet";
  if (t === "CASH") return "Tunai";
  return t;
}

const WALLET_GROUP_ORDER: WalletBrandGroup[] = ["BANK", "DIGITAL", "EWALLET", "CASH"];

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("Gagal membaca file gambar"));
    reader.onload = () => resolve(String(reader.result));
    reader.readAsDataURL(file);
  });
}

interface InAppUpdateProgress {
  state:
    | "idle"
    | "downloading"
    | "verifying"
    | "extracting"
    | "reloading"
    | "permission_required"
    | "installing"
    | "error";
  percent: number;
  downloadedBytes: number;
  totalBytes: number;
  message: string;
}

interface SiWowokNativeBridge {
  openExternalUrl?: (target: string) => void;
  supportsInAppUpdate?: () => boolean;
  startInAppUpdate?: (target: string) => void;
  supportsOtaUpdate?: () => boolean;
  getNativeVersion?: () => string;
  getActiveOtaVersion?: () => string;
  confirmOtaLoaded?: () => void;
  applyOtaUpdate?: (bundleUrl: string, expectedSha256: string, version: string) => void;
}

function getSiWowokNative(): SiWowokNativeBridge | undefined {
  return (window as unknown as { SiWowokNative?: SiWowokNativeBridge })
    .SiWowokNative;
}

function isNativeAndroid(): boolean {
  return Boolean(getSiWowokNative()?.openExternalUrl);
}

function supportsOtaUpdate(): boolean {
  const native = getSiWowokNative();
  try {
    return Boolean(
      native?.applyOtaUpdate &&
        (native.supportsOtaUpdate ? native.supportsOtaUpdate() : true)
    );
  } catch {
    return false;
  }
}

function getInstalledNativeVersion(): string {
  const native = getSiWowokNative();
  try {
    const v = native?.getNativeVersion?.()?.trim();
    if (v) return v;
  } catch {
    // Fallback ke APP_VERSION
  }
  return APP_VERSION;
}

function canUseOtaUpdate(info: AppVersionInfo): boolean {
  const ota = info.ota;
  if (!supportsOtaUpdate() || !ota || !ota.available) return false;
  if (!ota.sha256 || !ota.bundle_url || !ota.version) return false;
  if (!/^[0-9a-fA-F]{64}$/.test(ota.sha256)) return false;
  if (!ota.bundle_url.startsWith("/api/app/ota/")) return false;
  if (!isNewerSemver(APP_VERSION, ota.version)) return false;
  return isVersionAtLeast(getInstalledNativeVersion(), ota.min_native_version);
}

function supportsInAppUpdate(): boolean {
  const native = getSiWowokNative();
  try {
    return Boolean(
      native?.startInAppUpdate &&
        (native.supportsInAppUpdate ? native.supportsInAppUpdate() : true)
    );
  } catch {
    return false;
  }
}

function formatBytesCompact(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 KB";
  if (bytes < 1024 * 1024) {
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function startNativeInAppUpdate(url: string): boolean {
  const safeUrl = sanitizeReleaseUrl(url);
  const native = getSiWowokNative();
  if (native?.startInAppUpdate) {
    native.startInAppUpdate(safeUrl);
    return true;
  }
  return false;
}

async function forceReloadWebApp() {
  if (navigator.onLine) {
    try {
      if ("caches" in window) {
        const keys = await window.caches.keys();
        await Promise.all(keys.map((k) => window.caches.delete(k)));
      }
      if ("serviceWorker" in navigator) {
        const regs = await navigator.serviceWorker.getRegistrations();
        await Promise.all(regs.map((r) => r.update()));
      }
    } catch {
      // Abaikan error cache cleanup dan tetap muat ulang
    }
  }
  window.location.reload();
}

const ALLOWED_EXTERNAL_ORIGIN = "https://github.com";
const ALLOWED_EXTERNAL_PATH_PREFIX = "/Ibra-Khalid-Londang/SiWowok/";
const SAFE_RELEASES_FALLBACK = "https://github.com/Ibra-Khalid-Londang/SiWowok/releases";

function sanitizeReleaseUrl(raw: string): string {
  try {
    const parsed = new URL(raw);
    if (
      parsed.protocol === "https:" &&
      parsed.origin === ALLOWED_EXTERNAL_ORIGIN &&
      parsed.pathname.startsWith(ALLOWED_EXTERNAL_PATH_PREFIX)
    ) {
      return parsed.toString();
    }
  } catch {
    // URL tidak valid, gunakan fallback resmi
  }
  return SAFE_RELEASES_FALLBACK;
}

function openExternalUrl(url: string) {
  const safeUrl = sanitizeReleaseUrl(url);
  const native = (
    window as unknown as {
      SiWowokNative?: { openExternalUrl?: (target: string) => void };
    }
  ).SiWowokNative;
  if (native?.openExternalUrl) {
    native.openExternalUrl(safeUrl);
    return;
  }
  window.open(safeUrl, "_blank", "noopener,noreferrer");
}

function parseIsoDate(iso: string): Date {
  if (!iso) return new Date(NaN);
  const hasTz = /[zZ]|[+-]\d{2}:?\d{2}$/.test(iso);
  const normalized = hasTz ? iso : `${iso.replace(" ", "T")}Z`;
  return new Date(normalized);
}

function formatLocalTime(iso: string): string {
  const dt = parseIsoDate(iso);
  if (Number.isNaN(dt.getTime())) return iso.slice(11, 16);
  const hh = String(dt.getHours()).padStart(2, "0");
  const mm = String(dt.getMinutes()).padStart(2, "0");
  return `${hh}:${mm}`;
}

function formatLocalDate(iso: string): string {
  const dt = parseIsoDate(iso);
  if (Number.isNaN(dt.getTime())) return iso.slice(0, 10);
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function getLocalDateInputValue(): string {
  const dt = new Date();
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function getLocalYearMonth(): string {
  const dt = new Date();
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  return `${y}-${m}`;
}

function renderFormattedText(text: string) {
  return text.split("\n").map((line, lineIdx) => {
    if (!line.trim()) {
      return <div key={lineIdx} className="h-1.5" />;
    }
    const parts = line.split(/(\*\*[^*]+\*\*|\*[^*\n]+\*|_[^_\n]+_)/g);
    return (
      <p key={lineIdx} className={lineIdx > 0 ? "mt-1" : ""}>
        {parts.map((part, i) => {
          if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
            return (
              <strong key={i} className="font-semibold">
                {part.slice(2, -2)}
              </strong>
            );
          }
          if (part.startsWith("*") && part.endsWith("*") && part.length > 2) {
            return (
              <strong key={i} className="font-semibold">
                {part.slice(1, -1)}
              </strong>
            );
          }
          if (part.startsWith("_") && part.endsWith("_") && part.length > 2) {
            return (
              <em key={i} className="italic opacity-85">
                {part.slice(1, -1)}
              </em>
            );
          }
          return <React.Fragment key={i}>{part}</React.Fragment>;
        })}
      </p>
    );
  });
}

export default function App() {
  const [token, setToken] = useState<string | null>(() => getSavedToken());
  const [user, setUser] = useState<UserProfile | null>(() => getSavedUser());
  const [activeTab, setActiveTabRaw] = useState<ActiveTab>("dashboard");
  const activeTabRef = useRef<ActiveTab>("dashboard");
  useEffect(() => {
    activeTabRef.current = activeTab;
  }, [activeTab]);
  const setActiveTab = useCallback((next: ActiveTab) => {
    startTransition(() => {
      setActiveTabRaw(next);
    });
  }, []);

  // Dark Mode Default (Titanium Obsidian Smoked Glass; tersimpan di localStorage)
  const [darkMode, setDarkMode] = useState<boolean>(() => {
    const saved = localStorage.getItem("wowok_theme");
    return saved === null ? true : saved === "dark";
  });

  // 3 Gaya Tema Tampilan (tersimpan di localStorage, jalan offline)
  const [uiStyle, setUiStyle] = useState<UiStyle>(() => {
    const saved = localStorage.getItem("wowok_style") as UiStyle | null;
    return saved && VALID_STYLES.has(saved) ? saved : "aurora";
  });

  useEffect(() => {
    const isAndroidShell =
      typeof window !== "undefined" &&
      ("__TAURI_INTERNALS__" in window || window.location.hostname === "tauri.localhost") &&
      /Android/i.test(navigator.userAgent);
    if (isAndroidShell) {
      const root = document.documentElement;
      if (!root.style.getPropertyValue("--android-safe-top")) {
        root.style.setProperty("--android-safe-top", "34px");
      }
      if (!root.style.getPropertyValue("--android-safe-bottom")) {
        root.style.setProperty("--android-safe-bottom", "16px");
      }
    }
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", darkMode);
    document.documentElement.dataset.style = uiStyle;
    localStorage.setItem("wowok_theme", darkMode ? "dark" : "light");
    localStorage.setItem("wowok_style", uiStyle);
    const activeTheme = THEME_OPTIONS.find((t) => t.id === uiStyle) || THEME_OPTIONS[0];
    const metaColor = darkMode ? activeTheme.themeColorDark : activeTheme.themeColorLight;
    document.querySelectorAll('meta[name="theme-color"]').forEach((el) => {
      el.setAttribute("content", metaColor);
    });
  }, [darkMode, uiStyle]);

  // Sembunyikan / tampilkan nominal saldo (privasi publik)
  const [hideBalance, setHideBalance] = useState<boolean>(() => {
    return localStorage.getItem("wowok_hide_balance") === "1";
  });

  useEffect(() => {
    localStorage.setItem("wowok_hide_balance", hideBalance ? "1" : "0");
  }, [hideBalance]);

  const maskRupiah = useCallback(
    (amount: number) => (hideBalance ? "Rp ••••••" : formatRupiah(amount)),
    [hideBalance]
  );

  // Status Jaringan & Offline Sync
  const [isOnline, setIsOnline] = useState<boolean>(() => navigator.onLine);
  const [pendingSyncCount, setPendingSyncCount] = useState<number>(0);
  const [isSyncing, setIsSyncing] = useState<boolean>(false);
  const lastVersionRef = useRef<string | null>(null);

  // Cek pembaruan wajib APK/Web dari backend Rust (/api/app/version)
  const [availableUpdate, setAvailableUpdate] = useState<AppVersionInfo | null>(null);
  const [updateDismissed, setUpdateDismissed] = useState<boolean>(false);
  const [checkingUpdate, setCheckingUpdate] = useState<boolean>(false);
  const [inAppUpdate, setInAppUpdate] = useState<InAppUpdateProgress>({
    state: "idle",
    percent: 0,
    downloadedBytes: 0,
    totalBytes: 0,
    message: "",
  });
  const lastUpdateCheckAtRef = useRef<number>(0);
  const notifiedVersionRef = useRef<string | null>(null);

  // Terima event progres OTA & instalasi APK native dari MainActivity.kt
  useEffect(() => {
    try {
      getSiWowokNative()?.confirmOtaLoaded?.();
    } catch {
      // Abaikan jika bukan di shell Android OTA
    }
    const win = window as unknown as {
      __siwowokUpdateEvent?: (payload: Partial<InAppUpdateProgress>) => void;
    };
    win.__siwowokUpdateEvent = (payload) => {
      if (!payload || !payload.state) return;
      setInAppUpdate({
        state: payload.state,
        percent: Math.max(0, Math.min(100, Number(payload.percent ?? 0))),
        downloadedBytes: Number(payload.downloadedBytes ?? 0),
        totalBytes: Number(payload.totalBytes ?? 0),
        message: String(payload.message ?? ""),
      });
    };
    return () => {
      delete win.__siwowokUpdateEvent;
    };
  }, []);

  // Data Lokal (IndexedDB - bekerja 100% saat Offline!)
  const [wallets, setWallets] = useState<Wallet[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [transactions, setTransactions] = useState<Transaction[]>([]);

  // State Auth WA + OTP
  const [phoneInput, setPhoneInput] = useState("");
  const [nameInput, setNameInput] = useState("");
  const [otpInput, setOtpInput] = useState("");
  const [otpStep, setOtpStep] = useState<"PHONE" | "OTP">("PHONE");
  const [devOtpHint, setDevOtpHint] = useState<string | null>(null);
  const [otpWaDelivered, setOtpWaDelivered] = useState<boolean | null>(null);
  const [otpStatusMsg, setOtpStatusMsg] = useState<string | null>(null);
  const [authLoading, setAuthLoading] = useState(false);
  const [authError, setAuthError] = useState<string | null>(null);

  // State Modal Tambah/Edit Transaksi Manual (Jalan Offline & Online)
  const [txModalOpen, setTxModalOpen] = useState(false);
  const [editingTx, setEditingTx] = useState<Transaction | null>(null);
  const [txType, setTxType] = useState<TxType>("EXPENSE");
  const [txAmount, setTxAmount] = useState("");
  const [txDesc, setTxDesc] = useState("");
  const [txWalletId, setTxWalletId] = useState("");
  const [txTargetWalletId, setTxTargetWalletId] = useState("");
  const [txCategoryId, setTxCategoryId] = useState("");
  const [txDate, setTxDate] = useState(() => getLocalDateInputValue());
  const [formError, setFormError] = useState<string | null>(null);

  // State Modal Tambah / Edit Dompet
  const [walletModalOpen, setWalletModalOpen] = useState(false);
  const [editingWallet, setEditingWallet] = useState<Wallet | null>(null);
  const [newWalletName, setNewWalletName] = useState("");
  const [newWalletType, setNewWalletType] = useState("BANK");
  const [newWalletBalance, setNewWalletBalance] = useState("0");
  const [newWalletIcon, setNewWalletIcon] = useState("bca");
  const [newWalletColor, setNewWalletColor] = useState("#0066AE");
  const [newWalletDefault, setNewWalletDefault] = useState(false);
  const [walletBrandSearch, setWalletBrandSearch] = useState("");
  const [walletError, setWalletError] = useState<string | null>(null);

  // UX Skalabel 7+ Dompet: Default 4 dompet + Show More/Hide + Filter + Bottom Sheet
  const [walletsExpanded, setWalletsExpanded] = useState(false);
  const [walletTypeFilter, setWalletTypeFilter] = useState<"ALL" | "BANK" | "EWALLET" | "CASH">("ALL");
  const [activeWalletSheet, setActiveWalletSheet] = useState<Wallet | null>(null);

  // State Modal Kelola Kategori Custom
  const [categoryModalOpen, setCategoryModalOpen] = useState(false);
  const [newCatName, setNewCatName] = useState("");
  const [newCatKind, setNewCatKind] = useState<"EXPENSE" | "INCOME">("EXPENSE");
  const [newCatColor, setNewCatColor] = useState(COLOR_SWATCHES[1]);
  const [categoryError, setCategoryError] = useState<string | null>(null);

  // State Modal Profil Saya & Foto Avatar
  const [profileModalOpen, setProfileModalOpen] = useState(false);
  const [profileName, setProfileName] = useState("");
  const [profileDefaultWallet, setProfileDefaultWallet] = useState("");
  const [profileAvatarDraft, setProfileAvatarDraft] = useState<string | null>(null);
  const [profileSaving, setProfileSaving] = useState(false);
  const [profileError, setProfileError] = useState<string | null>(null);
  const avatarInputRef = useRef<HTMLInputElement | null>(null);

  // Filter Riwayat Transaksi & Pemilih Bulan Dashboard
  const [selectedMonth, setSelectedMonth] = useState<string>(() => getLocalYearMonth());
  const [searchQuery, setSearchQuery] = useState("");
  const [filterWallet, setFilterWallet] = useState("ALL");
  const [filterType, setFilterType] = useState("ALL");

  // Modal Konfirmasi Hapus Kustom (Pengganti window.confirm bawaan Android)
  const [confirmDialog, setConfirmDialog] = useState<{
    title: string;
    message: string;
    confirmLabel: string;
    onConfirm: () => Promise<void> | void;
  } | null>(null);
  const [confirmBusy, setConfirmBusy] = useState(false);

  // Notifikasi Toast Ringan
  const [toast, setToast] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  // State Chat Wowok (Khusus Online + Paginasi Anti-Crash)
  const [chatMessages, setChatMessages] = useState<ChatMessage[]>([]);
  const [hasMoreChat, setHasMoreChat] = useState(false);
  const [loadingMoreChat, setLoadingMoreChat] = useState(false);
  const [quickActions, setQuickActions] = useState<QuickAction[]>([]);
  const [chatInput, setChatInput] = useState("");
  const [chatLoading, setChatLoading] = useState(false);
  const [geminiConfigured, setGeminiConfigured] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const chatListRef = useRef<HTMLDivElement | null>(null);
  const chatBottomRef = useRef<HTMLDivElement | null>(null);

  // Paginasi Riwayat Transaksi Anti-Lemot
  const [visibleTxLimit, setVisibleTxLimit] = useState(50);

  // Cek otomatis rilis terbaru saat buka app, saat online, dan saat app kembali ke layar (throttled 3 mnt)
  const runAutoUpdateCheck = useCallback(async (forceFresh = false) => {
    const now = Date.now();
    if (!forceFresh && now - lastUpdateCheckAtRef.current < 3 * 60 * 1000) {
      return;
    }
    lastUpdateCheckAtRef.current = now;
    const info = await fetchLatestAppVersion(forceFresh);
    if (!info) return;
    const hasOta = canUseOtaUpdate(info);
    const hasApk = isNewerSemver(APP_VERSION, info.latest_version);
    if (hasOta || hasApk) {
      setAvailableUpdate(info);
      const notifyVer = hasOta && info.ota ? info.ota.version : info.latest_version;
      if (
        notifiedVersionRef.current !== notifyVer &&
        "Notification" in window &&
        Notification.permission === "granted"
      ) {
        notifiedVersionRef.current = notifyVer;
        const sizeTxt =
          hasOta && info.ota?.size_label
            ? info.ota.size_label
            : info.apk_size_label || "~6 MB";
        try {
          new Notification(`Pembaruan SiWowok v${notifyVer}`, {
            body: hasOta
              ? `Pembaruan instan (${sizeTxt}) siap dipasang di dalam aplikasi tanpa install ulang.`
              : `Wajib perbarui (${sizeTxt}) untuk fitur AI terbaru, Liquid Glass & perbaikan bug.`,
            icon: "/icon-192.png",
          });
        } catch {
          // Notification API tidak selalu diizinkan di WebView Android
        }
      }
    } else {
      setAvailableUpdate(null);
    }
  }, []);

  useEffect(() => {
    if (!isOnline) return;
    void runAutoUpdateCheck(false);
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        void runAutoUpdateCheck(false);
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [isOnline, runAutoUpdateCheck]);

  const handleManualUpdateCheck = useCallback(async () => {
    if (checkingUpdate) return;
    setCheckingUpdate(true);
    try {
      const info = await fetchLatestAppVersion(true);
      lastUpdateCheckAtRef.current = Date.now();
      if (!info) {
        showToast("Gagal memeriksa pembaruan (cek koneksi internet)");
        return;
      }
      const hasOta = canUseOtaUpdate(info);
      const hasApk = isNewerSemver(APP_VERSION, info.latest_version);
      if (hasOta || hasApk) {
        const targetVer = hasOta && info.ota ? info.ota.version : info.latest_version;
        setAvailableUpdate(info);
        setUpdateDismissed(false);
        showToast(
          hasOta
            ? `Pembaruan instan SiWowok v${targetVer} tersedia!`
            : `Pembaruan wajib SiWowok v${targetVer} tersedia!`
        );
      } else {
        setAvailableUpdate(null);
        showToast(`SiWowok sudah versi terbaru (v${APP_VERSION})`);
      }
    } finally {
      setCheckingUpdate(false);
    }
  }, [checkingUpdate, showToast]);

  const reloadLocalData = useCallback(async () => {
    const [w, c, t, outboxCount] = await Promise.all([
      localDb.wallets.toArray(),
      localDb.categories.toArray(),
      localDb.transactions.orderBy("tx_date").reverse().toArray(),
      localDb.outbox.count(),
    ]);
    setWallets(w);
    setCategories(c);
    setTransactions(t);
    setPendingSyncCount(outboxCount);
  }, []);

  const triggerSync = useCallback(async () => {
    if (!getSavedToken()) return;
    setIsSyncing(true);
    try {
      const res = await syncWithServer();
      setIsOnline(navigator.onLine && res.online);
      if (res.user) {
        setUser(res.user);
      }
      await reloadLocalData();
    } finally {
      setIsSyncing(false);
    }
  }, [reloadLocalData]);

  const chatLoadedRef = useRef(false);
  const chatInFlightRef = useRef(false);

  const loadChat = useCallback(async () => {
    const reqToken = getSavedToken();
    if (!reqToken || !navigator.onLine || chatInFlightRef.current) return;
    chatInFlightRef.current = true;
    try {
      const hist = await fetchChatHistory(undefined, 40);
      if (getSavedToken() !== reqToken) return;
      chatLoadedRef.current = true;
      setChatMessages(hist.messages);
      setHasMoreChat(Boolean(hist.has_more));
      setQuickActions(hist.quick_actions);
      setGeminiConfigured(hist.gemini_configured);
    } catch {
      // Abaikan jika tiba-tiba offline
    } finally {
      chatInFlightRef.current = false;
    }
  }, []);

  const loadOlderChat = useCallback(async () => {
    if (!getSavedToken() || !navigator.onLine || loadingMoreChat || chatMessages.length === 0) {
      return;
    }
    setLoadingMoreChat(true);
    try {
      const oldestTs = chatMessages[0].created_at;
      const hist = await fetchChatHistory(oldestTs, 40);
      setChatMessages((prev) => {
        const seen = new Set(prev.map((m) => m.id));
        const older = hist.messages.filter((m) => !seen.has(m.id));
        return [...older, ...prev];
      });
      setHasMoreChat(Boolean(hist.has_more));
    } catch {
      // Abaikan error sementara
    } finally {
      setLoadingMoreChat(false);
    }
  }, [chatMessages, loadingMoreChat]);

  useEffect(() => {
    if (token) {
      reloadLocalData().then(() => triggerSync());
      fetchSyncVersion().then((v) => {
        if (v !== null) lastVersionRef.current = v;
      });
    }
  }, [token, reloadLocalData, triggerSync]);

  // Muat chat secara lazy saat tab chat dibuka atau ada data baru dari WA
  useEffect(() => {
    if (token && isOnline && activeTab === "chat" && !chatLoadedRef.current) {
      void loadChat();
    }
  }, [token, isOnline, activeTab, loadChat]);

  // Real-Time Auto-Sync Polling (tiap 6 detik saat online & layar aktif; chat hanya di-refresh saat di tab chat)
  useEffect(() => {
    if (!token || !isOnline) return;
    const intervalId = window.setInterval(async () => {
      if (document.visibilityState !== "visible") return;
      const ver = await fetchSyncVersion();
      if (ver === null) return;
      if (lastVersionRef.current === null) {
        lastVersionRef.current = ver;
        return;
      }
      if (ver !== lastVersionRef.current) {
        lastVersionRef.current = ver;
        await triggerSync();
        if (activeTabRef.current === "chat") {
          await loadChat();
        } else {
          chatLoadedRef.current = false;
        }
      }
    }, 6000);
    return () => window.clearInterval(intervalId);
  }, [token, isOnline, triggerSync, loadChat]);

  useEffect(() => {
    const handleOnline = () => {
      setIsOnline(true);
      triggerSync();
      if (activeTabRef.current === "chat") {
        void loadChat();
      } else {
        chatLoadedRef.current = false;
      }
    };
    const handleOffline = () => {
      setIsOnline(false);
    };
    window.addEventListener("online", handleOnline);
    window.addEventListener("offline", handleOffline);
    return () => {
      window.removeEventListener("online", handleOnline);
      window.removeEventListener("offline", handleOffline);
    };
  }, [triggerSync, loadChat]);

  useEffect(() => {
    if (activeTab === "chat" && chatListRef.current) {
      const el = chatListRef.current;
      const raf = window.requestAnimationFrame(() => {
        el.scrollTop = el.scrollHeight;
      });
      return () => window.cancelAnimationFrame(raf);
    }
  }, [chatMessages, chatLoading, activeTab]);

  // Tutup modal / bottom sheet dengan tombol Escape
  useEffect(() => {
    if (!txModalOpen && !walletModalOpen && !categoryModalOpen && !profileModalOpen && !activeWalletSheet && !confirmDialog) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setTxModalOpen(false);
        setWalletModalOpen(false);
        setCategoryModalOpen(false);
        setProfileModalOpen(false);
        setActiveWalletSheet(null);
        if (!confirmBusy) setConfirmDialog(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [txModalOpen, walletModalOpen, categoryModalOpen, profileModalOpen, activeWalletSheet, confirmDialog, confirmBusy]);

  // Handler Login WA OTP
  const handleRequestOtp = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    setAuthError(null);
    setAuthLoading(true);
    try {
      const res = await requestOtp(phoneInput);
      setPhoneInput(res.phone_number);
      setOtpStep("OTP");
      setOtpWaDelivered(
        typeof res.wa_delivered === "boolean" ? res.wa_delivered : null
      );
      setOtpStatusMsg(res.message || null);
      if (res.dev_otp_code) {
        setDevOtpHint(res.dev_otp_code);
        setOtpInput(res.dev_otp_code);
      }
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Gagal meminta kode OTP");
    } finally {
      setAuthLoading(false);
    }
  };

  const handleVerifyOtp = async (e: React.FormEvent) => {
    e.preventDefault();
    setAuthError(null);
    setAuthLoading(true);
    try {
      const res = await verifyOtp(phoneInput, otpInput, nameInput || undefined);
      saveSession(res.token, res.user);
      setToken(res.token);
      setUser(res.user);
      setOtpStep("PHONE");
      setDevOtpHint(null);
      lastVersionRef.current = null;
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Verifikasi OTP gagal");
    } finally {
      setAuthLoading(false);
    }
  };

  const handleLogout = async () => {
    await clearSession();
    setToken(null);
    setUser(null);
    setWallets([]);
    setCategories([]);
    setTransactions([]);
    setChatMessages([]);
    chatLoadedRef.current = false;
    lastVersionRef.current = null;
  };

  // Hitungan Ringkasan Keuangan (sesuai bulan yang dipilih)
  const totalBalance = useMemo(
    () => wallets.reduce((sum, w) => sum + w.balance, 0),
    [wallets]
  );
  const monthlyIncome = useMemo(
    () =>
      transactions
        .filter((t) => t.tx_type === "INCOME" && t.tx_date.startsWith(selectedMonth))
        .reduce((sum, t) => sum + t.amount, 0),
    [transactions, selectedMonth]
  );
  const monthlyExpense = useMemo(
    () =>
      transactions
        .filter((t) => t.tx_type === "EXPENSE" && t.tx_date.startsWith(selectedMonth))
        .reduce((sum, t) => sum + t.amount, 0),
    [transactions, selectedMonth]
  );

  const monthlyNetFlow = monthlyIncome - monthlyExpense;
  const totalFlow = monthlyIncome + monthlyExpense;
  const incomeRatioPct = totalFlow > 0 ? Math.round((monthlyIncome / totalFlow) * 100) : 0;

  const walletMap = useMemo(() => new Map(wallets.map((w) => [w.id, w])), [wallets]);
  const categoryMap = useMemo(
    () => new Map(categories.map((c) => [c.id, c])),
    [categories]
  );

  const expenseBreakdown = useMemo(() => {
    const totals = new Map<string, { name: string; color: string; amount: number }>();
    for (const t of transactions) {
      if (t.tx_type !== "EXPENSE" || !t.tx_date.startsWith(selectedMonth)) continue;
      const cat = t.category_id ? categoryMap.get(t.category_id) : null;
      const key = cat?.id || "__other__";
      const prev = totals.get(key) || {
        name: cat?.name || "Lainnya",
        color: cat?.color || "#64748b",
        amount: 0,
      };
      prev.amount += t.amount;
      totals.set(key, prev);
    }
    return Array.from(totals.values())
      .sort((a, b) => b.amount - a.amount)
      .slice(0, 5);
  }, [transactions, selectedMonth, categoryMap]);

  const filteredWalletBrands = useMemo(() => {
    const q = walletBrandSearch.trim().toLowerCase();
    if (!q) return WALLET_BRANDS;
    return WALLET_BRANDS.filter(
      (b) =>
        b.label.toLowerCase().includes(q) ||
        b.shortName.toLowerCase().includes(q) ||
        b.keywords.some((kw) => kw.includes(q))
    );
  }, [walletBrandSearch]);

  const filteredTransactions = useMemo(() => {
    return transactions.filter((t) => {
      if (
        filterWallet !== "ALL" &&
        t.wallet_id !== filterWallet &&
        t.target_wallet_id !== filterWallet
      ) {
        return false;
      }
      if (filterType !== "ALL" && t.tx_type !== filterType) {
        return false;
      }
      if (searchQuery.trim()) {
        const q = searchQuery.toLowerCase();
        const catName =
          (t.category_id && categoryMap.get(t.category_id)?.name.toLowerCase()) || "";
        if (!t.description.toLowerCase().includes(q) && !catName.includes(q)) {
          return false;
        }
      }
      return true;
    });
  }, [transactions, filterWallet, filterType, searchQuery, categoryMap]);

  useEffect(() => {
    setVisibleTxLimit(50);
  }, [searchQuery, filterWallet, filterType]);

  const displayedTransactions = useMemo(
    () => filteredTransactions.slice(0, visibleTxLimit),
    [filteredTransactions, visibleTxLimit]
  );

  const expenseCategories = useMemo(
    () => categories.filter((c) => c.kind === "EXPENSE"),
    [categories]
  );
  const incomeCategories = useMemo(
    () => categories.filter((c) => c.kind === "INCOME"),
    [categories]
  );

  // Urutkan dompet: dompet utama di posisi pertama, lalu filter tipe & Show More/Hide
  const sortedWallets = useMemo(() => {
    const defId = user?.default_wallet_id;
    return [...wallets].sort((a, b) => {
      const aDef = defId === a.id ? -1 : 0;
      const bDef = defId === b.id ? -1 : 0;
      return aDef - bDef;
    });
  }, [wallets, user?.default_wallet_id]);

  const filteredWallets = useMemo(
    () =>
      sortedWallets.filter(
        (w) => walletTypeFilter === "ALL" || w.wallet_type === walletTypeFilter
      ),
    [sortedWallets, walletTypeFilter]
  );
  const shownWallets = useMemo(
    () => (walletsExpanded ? filteredWallets : filteredWallets.slice(0, 4)),
    [walletsExpanded, filteredWallets]
  );
  const hiddenWalletCount = Math.max(0, filteredWallets.length - 4);
  const { bankWalletCount, ewalletCount, cashWalletCount } = useMemo(() => {
    let bank = 0;
    let ew = 0;
    let cash = 0;
    for (const w of wallets) {
      if (w.wallet_type === "BANK") bank++;
      else if (w.wallet_type === "EWALLET") ew++;
      else if (w.wallet_type === "CASH") cash++;
    }
    return { bankWalletCount: bank, ewalletCount: ew, cashWalletCount: cash };
  }, [wallets]);

  const dockItems = useMemo(
    () => [
      { key: "dashboard" as ActiveTab, label: "Beranda", icon: <WalletIcon className="w-5 h-5" /> },
      { key: "chat" as ActiveTab, label: "Wowok AI", icon: <MessageSquareText className="w-5 h-5" /> },
      { key: "transactions" as ActiveTab, label: "Riwayat", icon: <History className="w-5 h-5" /> },
      { key: "export" as ActiveTab, label: "Laporan", icon: <Download className="w-5 h-5" /> },
    ],
    []
  );

  // Buka modal tambah/edit transaksi manual
  const openCreateTxModal = (presetType: TxType = "EXPENSE") => {
    setEditingTx(null);
    setTxType(presetType);
    setTxAmount("");
    setTxDesc("");
    const defWid = user?.default_wallet_id || wallets[0]?.id || "";
    setTxWalletId(defWid);
    const otherWallet = wallets.find((w) => w.id !== defWid)?.id || "";
    setTxTargetWalletId(otherWallet);
    const matchingCat = categories.find(
      (c) => c.kind === (presetType === "INCOME" ? "INCOME" : "EXPENSE")
    );
    setTxCategoryId(matchingCat?.id || "");
    setTxDate(getLocalDateInputValue());
    setFormError(null);
    setTxModalOpen(true);
  };

  const openEditTxModal = (tx: Transaction) => {
    setEditingTx(tx);
    setTxType(tx.tx_type);
    setTxAmount(String(tx.amount));
    setTxDesc(tx.description);
    setTxWalletId(tx.wallet_id);
    setTxTargetWalletId(tx.target_wallet_id || "");
    setTxCategoryId(tx.category_id || "");
    setTxDate(tx.tx_date.slice(0, 10));
    setFormError(null);
    setTxModalOpen(true);
  };

  const handleSaveTx = async (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    if (!user) return;

    const cleanAmount = Number(txAmount.replace(/[^0-9]/g, ""));
    if (!cleanAmount || cleanAmount <= 0) {
      setFormError("Masukkan nominal Rupiah lebih dari 0");
      return;
    }
    if (!txWalletId) {
      setFormError("Pilih dompet terlebih dahulu");
      return;
    }
    if (txType === "TRANSFER" && (!txTargetWalletId || txTargetWalletId === txWalletId)) {
      setFormError("Pilih dompet tujuan yang berbeda dari dompet asal");
      return;
    }

    const isoDate = `${txDate}T${new Date().toISOString().slice(11)}`;

    if (editingTx) {
      await updateTransactionOfflineFirst(editingTx.id, {
        wallet_id: txWalletId,
        target_wallet_id: txType === "TRANSFER" ? txTargetWalletId : null,
        category_id: txType === "TRANSFER" ? null : txCategoryId || null,
        tx_type: txType,
        amount: cleanAmount,
        description: txDesc.trim() || (txType === "TRANSFER" ? "Pindah Saldo" : "Transaksi"),
        tx_date: isoDate,
      });
    } else {
      await createTransactionOfflineFirst({
        user_id: user.id,
        wallet_id: txWalletId,
        target_wallet_id: txType === "TRANSFER" ? txTargetWalletId : null,
        category_id: txType === "TRANSFER" ? null : txCategoryId || null,
        tx_type: txType,
        amount: cleanAmount,
        description: txDesc.trim() || (txType === "TRANSFER" ? "Pindah Saldo" : "Transaksi"),
        tx_date: isoDate,
      });
    }

    setTxModalOpen(false);
    await reloadLocalData();
    showToast(editingTx ? "Transaksi diperbarui" : "Transaksi tersimpan");
  };

  const handleDeleteTx = (txId: string) => {
    setConfirmDialog({
      title: "Hapus Transaksi?",
      message: "Catatan transaksi ini akan dihapus dan saldo dompet dikembalikan otomatis.",
      confirmLabel: "Hapus",
      onConfirm: async () => {
        await deleteTransactionOfflineFirst(txId);
        await reloadLocalData();
        showToast("Transaksi dihapus");
      },
    });
  };

  // Handler Dompet (Create / Edit + Sesuaikan Saldo / Delete)
  const openCreateWalletModal = () => {
    setEditingWallet(null);
    const defaultBrand = WALLET_BRANDS[0];
    setNewWalletName(defaultBrand.suggestedName);
    setNewWalletType(defaultBrand.walletType);
    setNewWalletBalance("0");
    setNewWalletIcon(defaultBrand.id);
    setNewWalletColor(defaultBrand.primaryColor);
    setNewWalletDefault(false);
    setWalletBrandSearch("");
    setWalletError(null);
    setWalletModalOpen(true);
  };

  const openEditWalletModal = (w: Wallet) => {
    const resolved = resolveWalletBrand(w);
    setEditingWallet(w);
    setNewWalletName(w.name);
    setNewWalletType(w.wallet_type);
    setNewWalletBalance(String(w.balance));
    setNewWalletIcon(resolved.id);
    setNewWalletColor(w.color || resolved.primaryColor);
    setNewWalletDefault(user?.default_wallet_id === w.id);
    setWalletBrandSearch("");
    setWalletError(null);
    setWalletModalOpen(true);
  };

  const handleSelectWalletBrand = (brand: WalletBrand) => {
    setNewWalletIcon(brand.id);
    setNewWalletColor(brand.primaryColor);
    setNewWalletType(brand.walletType);
    if (!editingWallet) {
      setNewWalletName(brand.suggestedName);
    }
  };

  const handleSaveWallet = async (e: React.FormEvent) => {
    e.preventDefault();
    setWalletError(null);
    if (!newWalletName.trim()) {
      setWalletError("Nama dompet tidak boleh kosong");
      return;
    }
    const parsedBal = Number(newWalletBalance.replace(/[^0-9-]/g, ""));
    const finalBal = Number.isNaN(parsedBal) ? 0 : parsedBal;

    try {
      if (editingWallet) {
        await updateWallet(editingWallet.id, {
          name: newWalletName.trim(),
          wallet_type: newWalletType,
          balance: finalBal,
          icon: newWalletIcon,
          color: newWalletColor,
          set_as_default: newWalletDefault,
        });
      } else {
        await createNewWallet({
          name: newWalletName.trim(),
          wallet_type: newWalletType,
          initial_balance: finalBal,
          icon: newWalletIcon,
          color: newWalletColor,
          set_as_default: newWalletDefault,
        });
      }
      setWalletModalOpen(false);
      await reloadLocalData();
      setUser(getSavedUser());
      showToast(editingWallet ? "Dompet diperbarui" : "Dompet baru ditambahkan");
    } catch (err) {
      setWalletError(err instanceof Error ? err.message : "Gagal menyimpan dompet");
    }
  };

  const handleDeleteWallet = (w: Wallet) => {
    if (!isOnline || wallets.length <= 1) return;
    setConfirmDialog({
      title: `Hapus "${w.name}"?`,
      message: "Dompet ini akan disembunyikan dari daftar. Riwayat transaksi lama tetap tersimpan aman.",
      confirmLabel: "Hapus Dompet",
      onConfirm: async () => {
        try {
          await deleteWallet(w.id);
          await reloadLocalData();
          setUser(getSavedUser());
          showToast(`Dompet "${w.name}" dihapus`);
        } catch (err) {
          showToast(err instanceof Error ? err.message : "Gagal menghapus dompet");
        }
      },
    });
  };

  const handleSetDefaultWallet = async (wid: string) => {
    if (!isOnline) return;
    const updatedUser = await setDefaultWallet(wid);
    setUser(updatedUser);
  };

  // Handler Kelola Kategori Custom
  const handleCreateCategory = async (e: React.FormEvent) => {
    e.preventDefault();
    setCategoryError(null);
    if (!newCatName.trim()) {
      setCategoryError("Nama kategori tidak boleh kosong");
      return;
    }
    try {
      await createCategory({
        name: newCatName.trim(),
        kind: newCatKind,
        color: newCatColor,
      });
      setNewCatName("");
      await reloadLocalData();
      showToast("Kategori baru ditambahkan");
    } catch (err) {
      setCategoryError(err instanceof Error ? err.message : "Gagal menambah kategori");
    }
  };

  const handleDeleteCategory = (cat: Category) => {
    if (!isOnline) return;
    setConfirmDialog({
      title: `Hapus kategori "${cat.name}"?`,
      message: "Kategori ini akan dihapus dari pilihan transaksi baru.",
      confirmLabel: "Hapus",
      onConfirm: async () => {
        try {
          await deleteCategory(cat.id);
          await reloadLocalData();
          showToast(`Kategori "${cat.name}" dihapus`);
        } catch (err) {
          setCategoryError(err instanceof Error ? err.message : "Gagal menghapus kategori");
        }
      },
    });
  };

  // Handler Profil & Edit Foto Avatar
  const openProfileModal = () => {
    if (!user) return;
    setProfileName(user.name || "");
    setProfileDefaultWallet(user.default_wallet_id || wallets[0]?.id || "");
    setProfileAvatarDraft(user.avatar_url || null);
    setProfileError(null);
    setProfileModalOpen(true);
  };

  const handleAvatarFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setProfileError(null);
    if (file.size > 5 * 1024 * 1024) {
      setProfileError("Ukuran foto maksimal 5 MB");
      return;
    }
    try {
      const dataUrl = await readFileAsDataUrl(file);
      setProfileAvatarDraft(dataUrl);
    } catch (err) {
      setProfileError(
        err instanceof Error ? err.message : "Gagal memproses foto profil"
      );
    }
  };

  const handleSaveProfile = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!user || !isOnline) return;
    setProfileError(null);
    const trimmedName = profileName.trim();
    if (!trimmedName) {
      setProfileError("Nama panggilan tidak boleh kosong");
      return;
    }
    setProfileSaving(true);
    try {
      const updated = await updateUserProfile({
        name: trimmedName,
        default_wallet_id: profileDefaultWallet || undefined,
        avatar_url: profileAvatarDraft ?? "",
      });
      setUser(updated);
      setProfileModalOpen(false);
      showToast("Profil berhasil disimpan");
    } catch (err) {
      setProfileError(err instanceof Error ? err.message : "Gagal menyimpan profil");
    } finally {
      setProfileSaving(false);
    }
  };

  // Handler Chat dengan Wowok
  const submitChatText = async (rawText: string) => {
    const text = rawText.trim();
    if (!text || !isOnline || chatLoading) return;

    const tempUserMsg: ChatMessage = {
      id: `temp-${Date.now()}`,
      channel: "APP",
      sender: "USER",
      message: text,
      created_at: new Date().toISOString(),
    };
    setChatMessages((prev) => [...prev, tempUserMsg]);
    setChatInput("");
    setChatLoading(true);

    try {
      const res = await sendWowokChat(text);
      setQuickActions(res.quick_actions);
      await loadChat();
      await reloadLocalData();
    } catch (err) {
      setChatMessages((prev) => [
        ...prev,
        {
          id: `err-${Date.now()}`,
          channel: "APP",
          sender: "WOWOK",
          message:
            err instanceof Error
              ? `Koneksi ke server Wowok terganggu: ${err.message}`
              : "Gagal mengirim pesan ke Wowok.",
          created_at: new Date().toISOString(),
        },
      ]);
    } finally {
      setChatLoading(false);
    }
  };

  const handleSendChat = async (e: React.FormEvent) => {
    e.preventDefault();
    await submitChatText(chatInput);
  };

  const handleQuickAction = async (actionId: string) => {
    if (!isOnline || chatLoading) return;
    setChatLoading(true);
    try {
      const res = await sendWowokConfirm(actionId);
      setQuickActions(res.quick_actions);
      await loadChat();
      await reloadLocalData();
    } finally {
      setChatLoading(false);
    }
  };

  const handleReceiptSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file || !isOnline || chatLoading) return;

    setChatMessages((prev) => [
      ...prev,
      {
        id: `temp-img-${Date.now()}`,
        channel: "APP",
        sender: "USER",
        message: `📷 Mengirim foto struk (${file.name}) — langsung dihapus setelah dibaca...`,
        created_at: new Date().toISOString(),
      },
    ]);
    setChatLoading(true);

    try {
      const res = await uploadReceiptToWowok(file, chatInput);
      setChatInput("");
      setQuickActions(res.result.quick_actions);
      await loadChat();
      await reloadLocalData();
    } catch (err) {
      setChatMessages((prev) => [
        ...prev,
        {
          id: `err-img-${Date.now()}`,
          channel: "APP",
          sender: "WOWOK",
          message:
            err instanceof Error ? err.message : "Gagal membaca foto struk.",
          created_at: new Date().toISOString(),
        },
      ]);
    } finally {
      setChatLoading(false);
    }
  };

  const triggerAndroidUpdate = useCallback((info: AppVersionInfo) => {
    if (canUseOtaUpdate(info) && info.ota) {
      const native = getSiWowokNative();
      if (native?.applyOtaUpdate) {
        try {
          const url = resolveApiUrl(info.ota.bundle_url);
          setInAppUpdate({
            state: "downloading",
            percent: 0,
            downloadedBytes: 0,
            totalBytes: info.ota.size_bytes || 0,
            message: "Mengunduh pembaruan instan...",
          });
          native.applyOtaUpdate(url, info.ota.sha256, info.ota.version);
          return;
        } catch (err) {
          setInAppUpdate({
            state: "error",
            percent: 0,
            downloadedBytes: 0,
            totalBytes: 0,
            message:
              err instanceof Error
                ? err.message
                : "Gagal memulai pembaruan instan.",
          });
          return;
        }
      }
    }
    const targetUrl = info.apk_url || info.release_url;
    if (supportsInAppUpdate() && info.apk_url) {
      setInAppUpdate({
        state: "downloading",
        percent: 0,
        downloadedBytes: 0,
        totalBytes: info.apk_size_bytes || 0,
        message: "Menghubungkan ke server rilis...",
      });
      const started = startNativeInAppUpdate(targetUrl);
      if (started) return;
    }
    openExternalUrl(targetUrl);
  }, []);

  const renderMandatoryUpdateModal = () => {
    if (!availableUpdate || updateDismissed) return null;
    const otaCapable = canUseOtaUpdate(availableUpdate);
    const targetVersion =
      otaCapable && availableUpdate.ota
        ? availableUpdate.ota.version
        : availableUpdate.latest_version;
    const sizeLabel =
      otaCapable && availableUpdate.ota?.size_label
        ? availableUpdate.ota.size_label
        : availableUpdate.apk_size_label || "~6 MB";
    const nativeMode = isNativeAndroid();
    const inAppCapable =
      otaCapable || (supportsInAppUpdate() && Boolean(availableUpdate.apk_url));
    const downloadUrl = availableUpdate.apk_url || availableUpdate.release_url;
    const isBusyUpdating =
      inAppUpdate.state === "downloading" ||
      inAppUpdate.state === "verifying" ||
      inAppUpdate.state === "extracting" ||
      inAppUpdate.state === "reloading" ||
      inAppUpdate.state === "installing";
    // Cegah soft-lock di web jika rilis baru di GitHub hanya berupa APK & bundle server belum naik
    const serverHasNewerWeb = isNewerSemver(
      APP_VERSION,
      availableUpdate.current_server_version
    );
    const isHardLocked =
      availableUpdate.mandatory && (nativeMode || serverHasNewerWeb);
    const rawHighlights =
      otaCapable && availableUpdate.ota && availableUpdate.ota.highlights.length > 0
        ? availableUpdate.ota.highlights
        : availableUpdate.highlights;
    const highlights =
      rawHighlights && rawHighlights.length > 0
        ? rawHighlights
        : [
            "Peningkatan kecerdasan AI Wowok & konteks aplikasi",
            "Tampilan Ultra Hyper Liquid Glass & animasi halus",
            "Perbaikan bug, stabilitas, dan keamanan terbaru",
          ];

    return (
      <div
        style={{
          paddingTop: "calc(var(--safe-top) + 16px)",
          paddingBottom: "calc(var(--safe-bottom) + 16px)",
        }}
        className="fixed inset-0 z-[110] bg-slate-950/65 flex items-center justify-center px-4 liquid-backdrop-enter"
        role="presentation"
      >
        <div
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="mandatory-update-title"
          className="modal-enter glass-modal rounded-[30px] w-full max-w-[380px] p-5 sm:p-6 space-y-4 overflow-hidden"
        >
          {/* Icon + Liquid Pulse Ring */}
          <div className="flex flex-col items-center text-center gap-3">
            <div className="relative w-16 h-16 flex items-center justify-center">
              <span
                aria-hidden="true"
                className="liquid-pulse-ring absolute inset-0 rounded-[22px] border-2 border-blue-400/70"
              />
              <img
                src="/icon-192.png"
                alt="SiWowok"
                className="relative z-10 w-16 h-16 rounded-[20px] object-cover shadow-xl ring-1 ring-white/40"
              />
            </div>

            <div className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full bg-blue-500/15 dark:bg-blue-500/22 border border-blue-500/35 text-[11px] font-bold tracking-wide text-blue-700 dark:text-blue-200 uppercase">
              <Download className="w-3 h-3" />
              {otaCapable
                ? `Pembaruan Instan • v${targetVersion}`
                : `Pembaruan Wajib • v${targetVersion}`}
            </div>

            <div className="space-y-1">
              <h2
                id="mandatory-update-title"
                className="text-lg font-extrabold text-[#0B0E14] dark:text-white leading-tight"
              >
                {otaCapable ? "Perbarui Instan SiWowok" : "Wajib Perbarui SiWowok"}
              </h2>
              <p className="text-xs leading-relaxed text-slate-600 dark:text-slate-300">
                {otaCapable
                  ? "Pembaruan ringan langsung terpasang di dalam aplikasi dalam hitungan detik tanpa perlu install ulang APK."
                  : "Ada beberapa peningkatan penting untuk performa AI, tampilan baru, dan stabilitas aplikasi agar pengalamanmu makin lancar."}
              </p>
            </div>
          </div>

          {/* Highlights list */}
          <div className="glass-inset rounded-2xl p-3.5 space-y-2">
            <div className="text-[11px] font-bold uppercase tracking-wider text-slate-500 dark:text-slate-400">
              Yang Baru di v{targetVersion}
            </div>
            <ul className="space-y-1.5">
              {highlights.slice(0, 4).map((item, idx) => (
                <li
                  key={idx}
                  className="flex items-start gap-2 text-xs text-[#0B0E14] dark:text-slate-100 leading-snug"
                >
                  <CheckCircle2 className="w-3.5 h-3.5 text-emerald-500 shrink-0 mt-0.5" />
                  <span>{item}</span>
                </li>
              ))}
            </ul>
          </div>

          {/* Compact version & size pill */}
          <div className="flex items-center justify-between gap-2 px-3.5 py-2.5 rounded-2xl glass-tile text-[11px] font-semibold">
            <span className="text-slate-600 dark:text-slate-300 tabular-nums">
              v{APP_VERSION} &rarr;{" "}
              <strong className="text-[#0B0E14] dark:text-white">
                v{targetVersion}
              </strong>
            </span>
            <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border border-emerald-500/25 font-bold tabular-nums">
              {otaCapable ? `Super Ringan • ${sizeLabel}` : `Ringan • ${sizeLabel}`}
            </span>
          </div>

          {/* In-app update progress bar (OTA live bundle & native APK fallback) */}
          {inAppUpdate.state !== "idle" && (
            <div className="glass-inset rounded-2xl p-3.5 space-y-2 border border-blue-500/25">
              <div className="flex items-center justify-between gap-2 text-xs">
                <span className="font-bold text-[#0B0E14] dark:text-white truncate">
                  {inAppUpdate.state === "downloading"
                    ? "Mengunduh di dalam aplikasi..."
                    : inAppUpdate.state === "verifying"
                    ? "Memverifikasi integritas SHA-256..."
                    : inAppUpdate.state === "extracting"
                    ? "Menerapkan paket pembaruan..."
                    : inAppUpdate.state === "reloading"
                    ? "Memuat ulang SiWowok..."
                    : inAppUpdate.state === "permission_required"
                    ? "Butuh 1× izin pemasangan"
                    : inAppUpdate.state === "installing"
                    ? "Membuka pemasang Android..."
                    : "Pembaruan gagal"}
                </span>
                {(inAppUpdate.state === "downloading" ||
                  inAppUpdate.state === "verifying" ||
                  inAppUpdate.state === "extracting" ||
                  inAppUpdate.state === "reloading") && (
                  <span className="font-extrabold text-blue-600 dark:text-blue-300 tabular-nums shrink-0">
                    {inAppUpdate.percent}%
                  </span>
                )}
              </div>

              {inAppUpdate.state !== "error" && (
                <div className="w-full h-2.5 rounded-full bg-slate-900/15 dark:bg-white/10 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-blue-500 via-indigo-400 to-cyan-400 transition-[width] duration-200"
                    style={{
                      width: `${
                        inAppUpdate.state === "downloading"
                          ? Math.max(4, inAppUpdate.percent)
                          : inAppUpdate.state === "verifying"
                          ? 90
                          : inAppUpdate.state === "extracting"
                          ? 95
                          : 100
                      }%`,
                    }}
                  />
                </div>
              )}

              <div
                className={`text-[11px] leading-snug tabular-nums ${
                  inAppUpdate.state === "error"
                    ? "text-rose-600 dark:text-rose-400 font-medium"
                    : "text-slate-600 dark:text-slate-300"
                }`}
              >
                {inAppUpdate.state === "downloading" && inAppUpdate.totalBytes > 0
                  ? `${formatBytesCompact(inAppUpdate.downloadedBytes)} / ${formatBytesCompact(
                      inAppUpdate.totalBytes
                    )} • ${
                      otaCapable
                        ? "Langsung aktif tanpa install ulang"
                        : "Otomatis pasang setelah selesai"
                    }`
                  : inAppUpdate.message}
              </div>
            </div>
          )}

          {/* Primary CTAs */}
          <div className="space-y-2 pt-0.5">
            {nativeMode ? (
              <>
                <button
                  type="button"
                  disabled={isBusyUpdating}
                  onPointerDown={triggerGlassRipple}
                  onClick={() => triggerAndroidUpdate(availableUpdate)}
                  className="glass-press glass-btn-primary w-full min-h-[48px] px-4 rounded-2xl text-sm font-bold flex items-center justify-center gap-2 cursor-pointer disabled:opacity-65"
                >
                  {isBusyUpdating ? (
                    <>
                      <RefreshCw className="w-4 h-4 animate-spin" />
                      {inAppUpdate.state === "downloading"
                        ? `Mengunduh ${inAppUpdate.percent}%...`
                        : inAppUpdate.state === "verifying"
                        ? "Memverifikasi..."
                        : inAppUpdate.state === "extracting"
                        ? "Menerapkan..."
                        : inAppUpdate.state === "reloading"
                        ? "Memuat Ulang..."
                        : "Membuka Pemasang..."}
                    </>
                  ) : (
                    <>
                      <Download className="w-4 h-4" />
                      {inAppUpdate.state === "error"
                        ? `Coba Lagi (${sizeLabel})`
                        : otaCapable
                        ? `Perbarui Instan (${sizeLabel})`
                        : inAppCapable
                        ? `Perbarui Sekarang (${sizeLabel})`
                        : `Unduh & Pasang (${sizeLabel})`}
                    </>
                  )}
                </button>
                {inAppUpdate.state === "error" && (
                  <button
                    type="button"
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openExternalUrl(downloadUrl)}
                    className="glass-press glass-btn w-full min-h-[40px] px-4 rounded-2xl text-xs font-semibold text-[#0B0E14] dark:text-slate-200 cursor-pointer"
                  >
                    Unduh lewat Browser (Cadangan)
                  </button>
                )}
              </>
            ) : (
              <>
                <button
                  type="button"
                  onPointerDown={triggerGlassRipple}
                  onClick={() => void forceReloadWebApp()}
                  className="glass-press glass-btn-primary w-full min-h-[48px] px-4 rounded-2xl text-sm font-bold flex items-center justify-center gap-2 cursor-pointer"
                >
                  <RefreshCw className="w-4 h-4" />
                  Muat Ulang Versi Terbaru
                </button>
                {availableUpdate.apk_url && (
                  <button
                    type="button"
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openExternalUrl(downloadUrl)}
                    className="glass-press glass-btn w-full min-h-[42px] px-4 rounded-2xl text-xs font-bold text-[#0B0E14] dark:text-slate-100 flex items-center justify-center gap-1.5 cursor-pointer"
                  >
                    <Download className="w-3.5 h-3.5 text-blue-500" />
                    Unduh APK Android ({sizeLabel})
                  </button>
                )}
              </>
            )}

            <button
              type="button"
              disabled={checkingUpdate || !isOnline}
              onPointerDown={triggerGlassRipple}
              onClick={handleManualUpdateCheck}
              className="glass-press w-full min-h-[38px] rounded-2xl text-xs font-semibold text-slate-600 dark:text-slate-300 hover:text-[#0B0E14] dark:hover:text-white flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-50"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
              {checkingUpdate ? "Memeriksa status..." : "Cek Ulang Status"}
            </button>

            {!isHardLocked && (
              <button
                type="button"
                onPointerDown={triggerGlassRipple}
                onClick={() => setUpdateDismissed(true)}
                className="glass-press w-full min-h-[34px] rounded-2xl text-[11px] font-medium text-slate-500 dark:text-slate-400 hover:text-[#0B0E14] dark:hover:text-white cursor-pointer"
              >
                Lanjutkan dulu (ingatkan nanti)
              </button>
            )}
          </div>
        </div>
      </div>
    );
  };

  // ==================== LAYAR LOGIN LIQUID GLASS ====================
  if (!token || !user) {
    return (
      <div className="min-h-dvh relative flex items-center justify-center p-5">
        <div className="glass-ambient-bg" aria-hidden="true" />
        {renderMandatoryUpdateModal()}

        <div
          className="fixed right-4 z-20"
          style={{ top: "calc(var(--safe-top) + 14px)" }}
        >
          <button
            type="button"
            onPointerDown={triggerGlassRipple}
            onClick={() => setDarkMode((d) => !d)}
            title={darkMode ? "Mode Terang" : "Mode Gelap"}
            aria-label={darkMode ? "Mode Terang" : "Mode Gelap"}
            className="glass-press glass-btn w-10 h-10 flex items-center justify-center rounded-2xl text-slate-700 dark:text-slate-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 cursor-pointer"
          >
            {darkMode ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
          </button>
        </div>

        <div className="relative z-10 w-full max-w-[380px]">
          <div
            onPointerMove={updateGlassGlare}
            className="glass-card glass-glare rounded-[28px] p-7 sm:p-8"
          >
            <div className="text-center mb-7">
              <img
                src="/icon-192.png"
                alt="SiWowok"
                className="w-[74px] h-[74px] rounded-[22px] object-cover shadow-2xl ring-1 ring-white/25 mx-auto"
              />
              <h1 className="mt-4 text-[26px] font-bold tracking-[-0.03em] text-[#0B0E14] dark:text-white leading-tight">
                SiWowok
              </h1>
              <p className="mt-1 text-[13px] text-slate-600 dark:text-slate-300/80">
                Dompet cerdas, terhubung WhatsApp.
              </p>
            </div>

            {otpStep === "PHONE" ? (
              <form onSubmit={handleRequestOtp} className="space-y-3.5">
                <div>
                  <label className="block text-xs font-semibold text-slate-700 dark:text-slate-300 mb-1.5">
                    Nomor WhatsApp
                  </label>
                  <div className="relative">
                    <Smartphone className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
                    <input
                      type="tel"
                      required
                      placeholder="0812 3456 7890"
                      value={phoneInput}
                      onChange={(e) => setPhoneInput(e.target.value)}
                      className="w-full pl-10 pr-4 py-3.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] placeholder:text-slate-400 text-[15px] sm:text-sm tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                    />
                  </div>
                </div>

                <div>
                  <input
                    type="text"
                    placeholder="Nama panggilan (opsional)"
                    aria-label="Nama panggilan opsional"
                    value={nameInput}
                    onChange={(e) => setNameInput(e.target.value)}
                    className="w-full px-4 py-3 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] placeholder:text-slate-400 text-[15px] sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                  />
                </div>

                {authError && (
                  <div className="p-3 rounded-2xl glass-inset text-xs font-medium text-rose-700 dark:text-rose-400">
                    {authError}
                  </div>
                )}

                <button
                  type="submit"
                  disabled={authLoading}
                  className="w-full mt-1 py-3.5 px-4 rounded-2xl text-white text-[15px] font-semibold glass-press glass-btn-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:opacity-50 cursor-pointer"
                >
                  {authLoading ? "Mengirim OTP..." : "Lanjutkan"}
                </button>
              </form>
            ) : (
              <form onSubmit={handleVerifyOtp} className="space-y-4">
                <div className="px-3.5 py-2.5 rounded-2xl glass-inset text-xs text-center text-slate-700 dark:text-slate-300">
                  {otpWaDelivered === false ? (
                    <span className="text-amber-700 dark:text-amber-300 font-medium">
                      Gagal kirim ke <strong>+{phoneInput}</strong>. Cek nomor & coba kirim ulang.
                    </span>
                  ) : (
                    <>
                      Kode OTP dikirim ke{" "}
                      <strong className="text-[#0B0E14] dark:text-white tabular-nums">
                        +{phoneInput}
                      </strong>
                      {otpStatusMsg && (
                        <div className="mt-1 text-[11px] text-slate-500 dark:text-slate-400">
                          {otpStatusMsg}
                        </div>
                      )}
                    </>
                  )}
                  {devOtpHint && (
                    <div className="mt-2 pt-2 border-t glass-divider text-[#111318] dark:text-blue-300 font-medium">
                      OTP Dev:{" "}
                      <span className="font-mono font-bold tabular-nums tracking-wider">
                        {devOtpHint}
                      </span>
                    </div>
                  )}
                </div>

                <div>
                  <input
                    type="text"
                    inputMode="numeric"
                    maxLength={6}
                    required
                    placeholder="• • • • • •"
                    aria-label="Kode OTP 6 digit"
                    value={otpInput}
                    onChange={(e) => setOtpInput(e.target.value)}
                    className="w-full px-4 py-3.5 text-center tracking-[0.4em] font-bold text-xl tabular-nums rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] placeholder:text-slate-400/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                  />
                </div>

                {authError && (
                  <div className="p-3 rounded-2xl glass-inset text-xs font-medium text-rose-700 dark:text-rose-400">
                    {authError}
                  </div>
                )}

                <button
                  type="submit"
                  disabled={authLoading}
                  className="w-full py-3.5 px-4 rounded-2xl text-white text-[15px] font-semibold glass-press glass-btn-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:opacity-50 cursor-pointer"
                >
                  {authLoading ? "Memverifikasi..." : "Masuk"}
                </button>

                <div className="flex items-center justify-center gap-4 pt-1 text-xs font-semibold">
                  <button
                    type="button"
                    disabled={authLoading}
                    onClick={() => handleRequestOtp()}
                    className="text-blue-600 dark:text-blue-400 hover:underline cursor-pointer disabled:opacity-50"
                  >
                    Kirim Ulang
                  </button>
                  <span className="text-slate-400/50">•</span>
                  <button
                    type="button"
                    onClick={() => {
                      setOtpStep("PHONE");
                      setAuthError(null);
                      setOtpWaDelivered(null);
                      setOtpStatusMsg(null);
                    }}
                    className="text-slate-600 dark:text-slate-300 hover:underline cursor-pointer"
                  >
                    Ganti Nomor
                  </button>
                </div>
              </form>
            )}
          </div>

          <p className="text-[11px] font-medium text-slate-600/80 dark:text-slate-400/80 text-center mt-5">
            OTP via WhatsApp • Mode Offline
          </p>
        </div>
      </div>
    );
  }

  // ==================== LAYAR UTAMA: BENTO LIQUID GLASSMORPHISM ====================
  return (
    <div className="min-h-dvh relative text-[#0B0E14] dark:text-[#F4F6FA] flex flex-col pb-28 md:pb-8">
      {/* Lapisan cahaya optik statis zero-cost di belakang kaca */}
      <div className="glass-ambient-bg" aria-hidden="true" />

      {/* Top Header Kaca Tipis (Mobile tenang tanpa tombol Logout terbuka) */}
      <header className="glass-header app-header-safe sticky top-0 z-20">
        <div className="max-w-6xl mx-auto px-4 sm:px-6 h-[58px] md:h-[64px] flex items-center justify-between gap-2.5">
          <button
            type="button"
            onPointerDown={triggerGlassRipple}
            onClick={openProfileModal}
            title="Profil, Kelola Kategori & Keluar"
            className="glass-press flex items-center gap-2.5 min-w-0 text-left rounded-full pr-2.5 py-0.5 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
          >
            {user.avatar_url ? (
              <img
                src={user.avatar_url}
                alt={user.name}
                className="w-9 h-9 rounded-full object-cover ring-1 ring-white/40 shadow-sm shrink-0"
              />
            ) : (
              <>
                <div className="md:hidden w-9 h-9 rounded-full glass-btn-primary font-extrabold text-sm flex items-center justify-center shrink-0">
                  {(user.name || "W").slice(0, 1).toUpperCase()}
                </div>
                <img
                  src="/icon-192.png"
                  alt="SiWowok"
                  className="hidden md:block w-9 h-9 rounded-xl object-cover ring-1 ring-white/25 shadow-sm shrink-0"
                />
              </>
            )}
            <div className="min-w-0 watch-hide">
              <div className="font-bold text-sm text-[#0B0E14] dark:text-[#F4F6FA] leading-tight truncate">
                <span className="md:hidden">Halo, {user.name}</span>
                <span className="hidden md:inline">SiWowok</span>
              </div>
              <div className="hidden md:block text-[11px] text-slate-600 dark:text-slate-300/75 truncate">
                {user.name}
              </div>
            </div>
          </button>

          {/* Navigasi Desktop (Single-Line Liquid Glass Pill Track) */}
          <nav className="hidden md:flex items-center gap-1 p-1 rounded-2xl glass-inset shrink-0">
            {(
              [
                ["dashboard", "Beranda"],
                ["chat", "Wowok AI"],
                ["transactions", "Riwayat"],
                ["export", "Laporan"],
              ] as [ActiveTab, string][]
            ).map(([key, label]) => (
              <button
                key={key}
                onPointerDown={triggerGlassRipple}
                onClick={() => setActiveTab(key)}
                className={`glass-press whitespace-nowrap px-4 py-1.5 rounded-xl text-sm font-semibold cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 ${
                  activeTab === key
                    ? "glass-active-pill text-[#0B0E14] dark:text-white"
                    : "text-slate-600 dark:text-slate-300/75 hover:text-[#0B0E14] dark:hover:text-white"
                }`}
              >
                {label}
              </button>
            ))}
          </nav>

          {/* Kanan: Live Sync Dot/Pill + Dark/Light Toggle (+ Avatar Desktop) */}
          <div className="flex items-center gap-2 shrink-0">
            {isOnline ? (
              <button
                onPointerDown={triggerGlassRipple}
                onClick={triggerSync}
                title="Live Sync aktif — ketuk untuk refresh"
                className="glass-press glass-btn h-10 px-2.5 sm:px-3 rounded-xl flex items-center gap-1.5 text-xs font-semibold text-emerald-700 dark:text-emerald-300 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
              >
                {isSyncing ? (
                  <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <span className="inline-flex rounded-full h-2 w-2 bg-emerald-500 shadow-[0_0_6px_rgba(16,185,129,0.7)]" />
                )}
                <span className="hidden sm:inline">
                  {pendingSyncCount > 0 ? `Sync (${pendingSyncCount})` : "Live Sync"}
                </span>
              </button>
            ) : (
              <div className="glass-btn h-10 px-2.5 sm:px-3 rounded-xl flex items-center gap-1.5 text-amber-700 dark:text-amber-300 text-xs font-semibold">
                <CloudOff className="w-3.5 h-3.5" />
                <span className="hidden sm:inline">
                  Offline{pendingSyncCount > 0 ? ` (${pendingSyncCount})` : ""}
                </span>
              </div>
            )}

            <button
              onPointerDown={triggerGlassRipple}
              onClick={() => setDarkMode((d) => !d)}
              title={darkMode ? "Beralih ke Mode Terang" : "Beralih ke Mode Gelap"}
              aria-label={darkMode ? "Beralih ke Mode Terang" : "Beralih ke Mode Gelap"}
              className="glass-press glass-btn w-10 h-10 rounded-xl flex items-center justify-center text-slate-700 dark:text-slate-200 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
            >
              {darkMode ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
            </button>

            <button
              type="button"
              onPointerDown={triggerGlassRipple}
              onClick={openProfileModal}
              title="Pengaturan Akun & Keluar"
              className="hidden md:flex glass-press glass-btn w-10 h-10 rounded-xl items-center justify-center text-xs font-extrabold text-[#0B0E14] dark:text-white cursor-pointer overflow-hidden"
            >
              {user.avatar_url ? (
                <img src={user.avatar_url} alt={user.name} className="w-full h-full object-cover" />
              ) : (
                (user.name || "W").slice(0, 2).toUpperCase()
              )}
            </button>
          </div>
        </div>
      </header>

      {/* Konten Utama */}
      <main className="relative z-10 flex-1 max-w-6xl w-full mx-auto p-4 sm:p-6">
        {!isOnline && (
          <div className="watch-hide mb-4 px-4 py-3 rounded-2xl glass-card border-amber-400/40 bg-amber-500/10 text-amber-900 dark:text-amber-200 text-xs sm:text-sm">
            <strong>Mode Offline aktif.</strong> Catatan manual tetap tersimpan aman dan
            otomatis tersinkron begitu internet menyala.
          </div>
        )}

        {/* ==================== TAB 1: DASHBOARD BENTO LIQUID GLASS ==================== */}
        {activeTab === "dashboard" && (
          <div key="tab-dashboard" className="page-liquid-enter space-y-3.5 sm:space-y-5">
            {/* BARIS 1 BENTO: HERO SALDO (7) + AKSI CEPAT & ARUS KAS (5) */}
            <div className="grid grid-cols-1 lg:grid-cols-12 gap-3.5 sm:gap-5">
              {/* Hero Balance Glass Card */}
              <div
                onPointerMove={updateGlassGlare}
                className="lg:col-span-7 glass-hero rounded-[24px] p-5 sm:p-7 flex flex-col justify-between"
              >
                <div className="relative flex items-center justify-between gap-2 watch-hero-top">
                  <div className="flex items-center gap-2 text-xs font-semibold text-slate-600 dark:text-slate-300/85">
                    <span>Total Saldo</span>
                    <button
                      type="button"
                      onPointerDown={triggerGlassRipple}
                      onClick={() => setHideBalance((h) => !h)}
                      title={hideBalance ? "Tampilkan saldo" : "Sembunyikan saldo"}
                      aria-label={hideBalance ? "Tampilkan saldo" : "Sembunyikan saldo"}
                      className="glass-press w-6 h-6 rounded-lg glass-inset flex items-center justify-center text-slate-700 dark:text-slate-200 cursor-pointer"
                    >
                      {hideBalance ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                    </button>
                  </div>

                  <div className="inline-flex items-center gap-0.5 px-1 py-0.5 rounded-full glass-inset text-xs font-semibold shrink-0">
                    <button
                      type="button"
                      onClick={() => setSelectedMonth((m) => shiftYearMonth(m, -1))}
                      title="Bulan sebelumnya"
                      aria-label="Bulan sebelumnya"
                      className="w-7 h-7 flex items-center justify-center rounded-full text-slate-600 dark:text-slate-300 hover:text-blue-500 cursor-pointer"
                    >
                      <ChevronLeft className="w-3.5 h-3.5" />
                    </button>
                    <span className="px-1.5 tabular-nums whitespace-nowrap text-[11px] font-bold">
                      {formatMonthLabel(selectedMonth)}
                    </span>
                    <button
                      type="button"
                      onClick={() => setSelectedMonth((m) => shiftYearMonth(m, 1))}
                      title="Bulan berikutnya"
                      aria-label="Bulan berikutnya"
                      className="w-7 h-7 flex items-center justify-center rounded-full text-slate-600 dark:text-slate-300 hover:text-blue-500 cursor-pointer"
                    >
                      <ChevronRight className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                <div className="relative mt-2.5 mb-3 text-[2.05rem] sm:text-[2.65rem] font-extrabold tracking-[-0.03em] leading-[1.08] tabular-nums text-[#0B0E14] dark:text-white watch-balance">
                  {maskRupiah(totalBalance)}
                </div>

                {totalFlow > 0 ? (
                  <div className="relative space-y-2">
                    <div className="hidden lg:flex flex-wrap items-center gap-2 text-xs font-semibold tabular-nums">
                      <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-full glass-inset">
                        <ArrowDownLeft className="w-3.5 h-3.5 text-emerald-500" />
                        Masuk: {maskRupiah(monthlyIncome)}
                      </span>
                      <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-full glass-inset">
                        <ArrowUpRight className="w-3.5 h-3.5 text-rose-500" />
                        Keluar: {maskRupiah(monthlyExpense)}
                      </span>
                      <span className="inline-flex items-center px-2.5 py-1 rounded-full glass-inset text-blue-600 dark:text-blue-300">
                        Selisih: {monthlyNetFlow >= 0 ? "+" : "-"}
                        {hideBalance ? "Rp ••••••" : formatRupiah(Math.abs(monthlyNetFlow))}
                      </span>
                    </div>
                    <div className="w-full h-1.5 rounded-full glass-inset overflow-hidden flex">
                      <div
                        className="h-full transition-[width] duration-300"
                        style={{ width: `${incomeRatioPct}%`, background: "var(--accent-solid)" }}
                      />
                      <div
                        className="h-full bg-slate-400/70 dark:bg-white/30 transition-[width] duration-300"
                        style={{ width: `${100 - incomeRatioPct}%` }}
                      />
                    </div>
                  </div>
                ) : (
                  <div className="relative text-[11.5px] font-medium text-slate-600 dark:text-slate-300/70">
                    {wallets.length} dompet aktif &bull; siap mencatat transaksi bulan {formatMonthLabel(selectedMonth)}
                  </div>
                )}
              </div>

              {/* Mobile Asymmetric Micro-Bento Row (Arus Kas + 2x2 Aksi Cepat) */}
              <div className="grid grid-cols-12 gap-2.5 sm:gap-3 lg:hidden watch-stack">
                <div
                  onPointerMove={updateGlassGlare}
                  className="col-span-5 min-w-0 glass-card glass-glare rounded-[20px] p-3.5 flex flex-col justify-between gap-2.5 watch-flow-row"
                >
                  <div>
                    <div className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300/75 flex items-center gap-1">
                      <ArrowDownLeft className="w-3 h-3 text-emerald-500" /> Masuk
                    </div>
                    <div className="text-sm font-extrabold tabular-nums mt-0.5 truncate">
                      {maskRupiah(monthlyIncome)}
                    </div>
                  </div>
                  <div className="h-px w-full bg-black/[0.07] dark:bg-white/[0.09]" />
                  <div>
                    <div className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300/75 flex items-center gap-1">
                      <ArrowUpRight className="w-3 h-3 text-rose-500" /> Keluar
                    </div>
                    <div className="text-sm font-extrabold tabular-nums mt-0.5 truncate">
                      {maskRupiah(monthlyExpense)}
                    </div>
                  </div>
                </div>

                <div className="col-span-7 min-w-0 glass-card rounded-[20px] p-2.5 grid grid-cols-2 gap-2">
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openCreateTxModal("EXPENSE")}
                    className="glass-press glass-tile rounded-[14px] py-2 px-1 flex flex-col items-center justify-center gap-1 text-[10.5px] font-bold cursor-pointer"
                  >
                    <span className="w-7 h-7 rounded-xl glass-inset flex items-center justify-center text-rose-500 dark:text-rose-400">
                      <ArrowUpRight className="w-4 h-4" />
                    </span>
                    Keluar
                  </button>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openCreateTxModal("INCOME")}
                    className="glass-press glass-tile rounded-[14px] py-2 px-1 flex flex-col items-center justify-center gap-1 text-[10.5px] font-bold cursor-pointer"
                  >
                    <span className="w-7 h-7 rounded-xl glass-inset flex items-center justify-center text-emerald-600 dark:text-emerald-400">
                      <ArrowDownLeft className="w-4 h-4" />
                    </span>
                    Masuk
                  </button>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openCreateTxModal("TRANSFER")}
                    className="glass-press glass-tile rounded-[14px] py-2 px-1 flex flex-col items-center justify-center gap-1 text-[10.5px] font-bold cursor-pointer"
                  >
                    <span className="w-7 h-7 rounded-xl glass-inset flex items-center justify-center text-slate-700 dark:text-slate-200">
                      <ArrowLeftRight className="w-4 h-4" />
                    </span>
                    Transfer
                  </button>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => setActiveTab("chat")}
                    className="glass-press glass-btn-primary rounded-[14px] py-2 px-1 flex flex-col items-center justify-center gap-1 text-[10.5px] font-bold cursor-pointer"
                  >
                    <span className="w-7 h-7 rounded-xl bg-white/20 flex items-center justify-center text-white">
                      <MessageSquareText className="w-4 h-4" />
                    </span>
                    Wowok AI
                  </button>
                </div>
              </div>

              {/* Desktop Side Bento Tile (Aksi Cepat + Ringkasan Arus Kas) */}
              <div
                onPointerMove={updateGlassGlare}
                className="hidden lg:flex lg:col-span-5 glass-card glass-glare rounded-[24px] p-6 flex-col justify-between gap-4"
              >
                <div className="flex items-center justify-between">
                  <h2 className="text-sm font-bold text-[#0B0E14] dark:text-white">Aksi Cepat</h2>
                  <span className="text-[11px] font-semibold text-slate-600 dark:text-slate-300/75 tabular-nums">
                    {formatMonthLabel(selectedMonth)}
                  </span>
                </div>

                <div className="grid grid-cols-4 gap-2.5">
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openCreateTxModal("EXPENSE")}
                    className="glass-press glass-tile rounded-2xl py-3.5 px-2 flex flex-col items-center justify-center gap-1.5 text-xs font-bold cursor-pointer"
                  >
                    <span className="w-8 h-8 rounded-xl glass-inset flex items-center justify-center text-rose-500 dark:text-rose-400">
                      <ArrowUpRight className="w-4 h-4" />
                    </span>
                    Keluar
                  </button>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openCreateTxModal("INCOME")}
                    className="glass-press glass-tile rounded-2xl py-3.5 px-2 flex flex-col items-center justify-center gap-1.5 text-xs font-bold cursor-pointer"
                  >
                    <span className="w-8 h-8 rounded-xl glass-inset flex items-center justify-center text-emerald-600 dark:text-emerald-400">
                      <ArrowDownLeft className="w-4 h-4" />
                    </span>
                    Masuk
                  </button>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => openCreateTxModal("TRANSFER")}
                    className="glass-press glass-tile rounded-2xl py-3.5 px-2 flex flex-col items-center justify-center gap-1.5 text-xs font-bold cursor-pointer"
                  >
                    <span className="w-8 h-8 rounded-xl glass-inset flex items-center justify-center text-slate-700 dark:text-slate-200">
                      <ArrowLeftRight className="w-4 h-4" />
                    </span>
                    Transfer
                  </button>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => setActiveTab("chat")}
                    className="glass-press glass-btn-primary rounded-2xl py-3.5 px-2 flex flex-col items-center justify-center gap-1.5 text-xs font-bold cursor-pointer"
                  >
                    <span className="w-8 h-8 rounded-xl bg-white/20 flex items-center justify-center text-white">
                      <MessageSquareText className="w-4 h-4" />
                    </span>
                    Wowok AI
                  </button>
                </div>

                <div className="flex items-center justify-between pt-3 border-t glass-divider text-xs">
                  <span className="text-slate-600 dark:text-slate-300/75 font-medium">
                    {totalFlow > 0 ? "Rasio tersimpan bulan ini" : "Belum ada transaksi bulan ini"}
                  </span>
                  {totalFlow > 0 && (
                    <strong className="tabular-nums text-blue-600 dark:text-blue-300">
                      {monthlyIncome > 0
                        ? `${Math.max(0, Math.round((monthlyNetFlow / monthlyIncome) * 100))}%`
                        : "—"}
                    </strong>
                  )}
                </div>
              </div>
            </div>

            {/* BARIS 2 BENTO: DOMPET SAYA (SKALABEL 7+ DOMPET, SHOW MORE/HIDE, BOTTOM SHEET) */}
            <section className="glass-card rounded-[24px] p-4 sm:p-6">
              <div className="flex items-center justify-between gap-2 mb-3">
                <h2 className="text-[15px] font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                  Dompet Saya{" "}
                  <span className="text-xs font-semibold text-slate-500 dark:text-slate-400 tabular-nums">
                    ({wallets.length})
                  </span>
                </h2>
                {isOnline && (
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={openCreateWalletModal}
                    className="glass-press glass-btn px-3 py-1.5 rounded-xl text-xs font-bold text-blue-600 dark:text-blue-300 flex items-center gap-1 cursor-pointer"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    Tambah
                  </button>
                )}
              </div>

              {(walletsExpanded || wallets.length > 4) && (
                <div className={`${walletsExpanded ? "flex" : "hidden lg:flex"} flex-wrap items-center gap-1.5 mb-3`}>
                  {(
                    [
                      ["ALL", `Semua (${wallets.length})`],
                      ...(bankWalletCount > 0 ? [["BANK", `Bank (${bankWalletCount})`]] : []),
                      ...(ewalletCount > 0 ? [["EWALLET", `E-Wallet (${ewalletCount})`]] : []),
                      ...(cashWalletCount > 0 ? [["CASH", `Tunai (${cashWalletCount})`]] : []),
                    ] as [typeof walletTypeFilter, string][]
                  ).map(([k, lbl]) => (
                    <button
                      key={k}
                      type="button"
                      onPointerDown={triggerGlassRipple}
                      onClick={() => setWalletTypeFilter(k)}
                      className={`glass-press px-3 py-1 rounded-full text-[11px] font-semibold cursor-pointer ${
                        walletTypeFilter === k
                          ? "glass-btn-primary text-white"
                          : "glass-inset text-slate-600 dark:text-slate-300"
                      }`}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-2 lg:grid-cols-4 gap-2.5 sm:gap-3.5 watch-single-col">
                {shownWallets.map((w) => {
                  const isDefault = user.default_wallet_id === w.id;
                  const brand = resolveWalletBrand(w);
                  return (
                    <button
                      key={w.id}
                      type="button"
                      onPointerDown={(e) => {
                        triggerGlassRipple(e);
                        updateGlassGlare(e);
                      }}
                      onPointerMove={updateGlassGlare}
                      onClick={() => setActiveWalletSheet(w)}
                      className="min-w-0 glass-press glass-tile glass-glare rounded-2xl p-3 sm:p-4 text-left flex flex-col justify-between gap-2.5 min-h-[88px] cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 watch-wallet-card"
                    >
                      <div className="flex items-center justify-between gap-1.5">
                        <WalletBrandBadge brand={brand} size="sm" />
                        {isDefault && (
                          <span
                            title="Dompet Utama WA"
                            className="w-5 h-5 rounded-full bg-blue-500/15 text-blue-600 dark:text-blue-300 flex items-center justify-center shrink-0"
                          >
                            <Star className="w-2.5 h-2.5 fill-current" />
                          </span>
                        )}
                      </div>
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-slate-700 dark:text-slate-300 truncate">
                          {w.name}
                        </div>
                        <div
                          className={`text-sm sm:text-[15px] font-extrabold tabular-nums tracking-tight mt-0.5 truncate ${
                            w.balance < 0
                              ? "text-rose-600 dark:text-rose-400"
                              : "text-[#0B0E14] dark:text-white"
                          }`}
                        >
                          {maskRupiah(w.balance)}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>

              {filteredWallets.length > 4 && (
                <button
                  type="button"
                  onPointerDown={triggerGlassRipple}
                  onClick={() => {
                    setWalletsExpanded((exp) => {
                      if (exp) setWalletTypeFilter("ALL");
                      return !exp;
                    });
                  }}
                  className="glass-press glass-inset w-full mt-3 h-10 rounded-xl text-xs font-bold text-slate-700 dark:text-slate-200 flex items-center justify-center gap-1.5 cursor-pointer hover:border-white/30"
                >
                  {walletsExpanded ? (
                    <>
                      Sembunyikan dompet <ChevronUp className="w-3.5 h-3.5" />
                    </>
                  ) : (
                    <>
                      Lihat {hiddenWalletCount} dompet lainnya ({filteredWallets.length}){" "}
                      <ChevronDown className="w-3.5 h-3.5" />
                    </>
                  )}
                </button>
              )}
            </section>

            {/* BARIS 3 BENTO: TRANSAKSI TERAKHIR (7) + PENGELUARAN BULAN INI (5) */}
            <div className="grid grid-cols-1 lg:grid-cols-12 gap-3.5 sm:gap-5">
              <section className="lg:col-span-7 glass-card rounded-[24px] p-4 sm:p-6">
                <div className="flex items-center justify-between mb-3">
                  <h2 className="text-[15px] font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                    Transaksi Terakhir
                  </h2>
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => setActiveTab("transactions")}
                    className="glass-press glass-btn px-3 py-1 rounded-xl text-xs font-semibold text-blue-600 dark:text-blue-300 cursor-pointer whitespace-nowrap"
                  >
                    Semua ({transactions.length})
                  </button>
                </div>

                {transactions.length === 0 ? (
                  <div className="py-8 px-4 rounded-2xl glass-inset text-center text-slate-600 dark:text-slate-300/75 text-xs sm:text-sm">
                    Belum ada transaksi. Catat lewat chat{" "}
                    <strong className="text-[#0B0E14] dark:text-white">Wowok AI</strong>{" "}
                    atau tombol aksi cepat di atas.
                  </div>
                ) : (
                  <div className="divide-y glass-divider">
                    {transactions.slice(0, 6).map((t) => {
                      const srcWallet = walletMap.get(t.wallet_id);
                      const srcBrand = srcWallet
                        ? resolveWalletBrand(srcWallet)
                        : resolveWalletBrand({ name: "Dompet", wallet_type: "CASH" });
                      const srcW = srcWallet?.name || "Dompet";
                      const dstW =
                        t.target_wallet_id && walletMap.get(t.target_wallet_id)?.name;
                      const catObj = t.category_id ? categoryMap.get(t.category_id) : null;

                      return (
                        <button
                          key={t.id}
                          type="button"
                          onClick={() => openEditTxModal(t)}
                          className="w-full text-left py-2.5 flex items-center justify-between gap-3 rounded-xl px-1 -mx-1 hover:bg-black/[0.03] dark:hover:bg-white/[0.04] transition-colors cursor-pointer"
                        >
                          <div className="min-w-0 flex items-center gap-3">
                            <WalletBrandBadge brand={srcBrand} size="xs" />
                            <div className="min-w-0">
                              <div className="font-semibold text-[#0B0E14] dark:text-[#F4F6FA] text-[13px] truncate">
                                {t.description || "Transaksi"}
                              </div>
                              <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate mt-0.5">
                                {formatLocalDate(t.tx_date)} &bull;{" "}
                                {t.tx_type === "TRANSFER"
                                  ? `${srcW} → ${dstW || "Tujuan"}`
                                  : `${catObj?.name || "Lainnya"} • ${srcW}`}
                                {t.source === "OFFLINE_SYNC" && " • Offline"}
                              </div>
                            </div>
                          </div>

                          <div
                            className={`font-bold text-[13px] whitespace-nowrap tabular-nums shrink-0 ${
                              t.tx_type === "INCOME"
                                ? "text-emerald-600 dark:text-emerald-400"
                                : t.tx_type === "TRANSFER"
                                ? "text-slate-600 dark:text-slate-300"
                                : "text-rose-600 dark:text-rose-400"
                            }`}
                          >
                            {t.tx_type === "INCOME" ? "+" : t.tx_type === "EXPENSE" ? "-" : ""}
                            {maskRupiah(t.amount)}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}
              </section>

              <section className="lg:col-span-5 glass-card rounded-[24px] p-4 sm:p-6 flex flex-col">
                <div className="flex items-center justify-between mb-3">
                  <div>
                    <h2 className="text-[15px] font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                      Pengeluaran Bulan Ini
                    </h2>
                    <p className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5 tabular-nums">
                      {formatMonthLabel(selectedMonth)} &bull; {maskRupiah(monthlyExpense)}
                    </p>
                  </div>
                </div>

                {expenseBreakdown.length === 0 ? (
                  <div className="flex-1 flex items-center justify-center py-8 px-4 rounded-2xl glass-inset text-center text-xs text-slate-500 dark:text-slate-400">
                    Belum ada pengeluaran pada bulan {formatMonthLabel(selectedMonth)}.
                  </div>
                ) : (
                  <div className="space-y-3.5">
                    {expenseBreakdown.map((item) => {
                      const pct =
                        monthlyExpense > 0
                          ? Math.max(4, Math.round((item.amount / monthlyExpense) * 100))
                          : 0;
                      const labelPct =
                        monthlyExpense > 0
                          ? Math.round((item.amount / monthlyExpense) * 100)
                          : 0;
                      return (
                        <div key={item.name} className="space-y-1.5">
                          <div className="flex items-center justify-between gap-2 text-xs">
                            <span className="flex items-center gap-2 min-w-0 font-semibold text-slate-700 dark:text-slate-200">
                              <span
                                className="w-2 h-2 rounded-full shrink-0"
                                style={{ backgroundColor: item.color }}
                              />
                              <span className="truncate">{item.name}</span>
                            </span>
                            <span className="tabular-nums font-bold text-[#0B0E14] dark:text-white whitespace-nowrap">
                              {maskRupiah(item.amount)}{" "}
                              <span className="text-slate-500 dark:text-slate-400 font-medium">
                                ({labelPct}%)
                              </span>
                            </span>
                          </div>
                          <div className="w-full h-1.5 rounded-full glass-inset overflow-hidden">
                            <div
                              className="h-full rounded-full transition-[width] duration-300"
                              style={{ width: `${pct}%`, backgroundColor: item.color }}
                            />
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </section>
            </div>
          </div>
        )}

        {/* ==================== TAB 2: RUANG CHAT WOWOK ==================== */}
        {activeTab === "chat" && (
          <div key="tab-chat" className="page-liquid-enter glass-card rounded-3xl overflow-hidden flex flex-col w-full min-w-0 h-[calc(100dvh-var(--safe-top)-11.4rem)] min-h-[260px] md:h-[calc(100dvh-8.2rem)] md:min-h-[420px]">
            <div className="px-3.5 sm:px-5 py-3 border-b glass-divider flex items-center justify-between gap-2.5 shrink-0">
              <div className="flex items-center gap-3 min-w-0">
                <div className="relative shrink-0">
                  <img
                    src="/icon-192.png"
                    alt="Wowok AI"
                    className="w-10 h-10 rounded-2xl object-cover ring-1 ring-white/25 shadow-sm"
                  />
                  <span
                    className={`w-2.5 h-2.5 rounded-full ring-2 ring-white dark:ring-[#0F131E] absolute -bottom-0.5 -right-0.5 ${
                      isOnline ? "bg-emerald-500" : "bg-amber-500"
                    }`}
                  />
                </div>
                <div className="min-w-0">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="font-bold text-sm text-[#0B0E14] dark:text-[#F4F6FA] truncate">
                      Wowok AI
                    </span>
                    <span className="shrink-0 inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-bold glass-inset text-emerald-700 dark:text-emerald-300">
                      <ShieldCheck className="w-3 h-3" />
                      {geminiConfigured ? "Gemini" : "Lokal"}
                    </span>
                  </div>
                  <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate mt-0.5">
                    Sinkron WA &bull; Struk otomatis dihapus
                  </div>
                </div>
              </div>
            </div>

            {!isOnline ? (
              <div className="flex-1 flex flex-col items-center justify-center p-6 sm:p-8 text-center">
                <div className="w-14 h-14 rounded-2xl glass-inset text-amber-700 dark:text-amber-400 flex items-center justify-center mb-4">
                  <CloudOff className="w-7 h-7" />
                </div>
                <h3 className="text-base sm:text-lg font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                  Wowok Lagi Offline
                </h3>
                <p className="text-xs sm:text-sm text-slate-600 dark:text-slate-400 max-w-sm mt-1.5">
                  Chat AI butuh koneksi internet. Selama offline, kamu tetap bisa mencatat
                  transaksi manual dan datanya aman tersinkron otomatis nanti.
                </p>
                <button
                  onClick={() => openCreateTxModal("EXPENSE")}
                  className="mt-5 px-5 min-h-[44px] rounded-2xl text-white font-semibold text-sm glass-press glass-btn-primary cursor-pointer"
                >
                  Catat Manual (Offline)
                </button>
              </div>
            ) : (
              <>
                <div
                  ref={chatListRef}
                  className="flex-1 min-h-0 overflow-y-auto overflow-x-hidden overscroll-contain p-3 sm:p-4 space-y-3 glass-inset mx-2.5 sm:mx-3 mt-2.5 sm:mt-3 rounded-2xl"
                >
                  {hasMoreChat && (
                    <div className="flex justify-center">
                      <button
                        type="button"
                        disabled={loadingMoreChat}
                        onClick={loadOlderChat}
                        className="px-3.5 py-2 rounded-xl glass-press glass-btn text-xs font-semibold text-blue-600 dark:text-blue-400 cursor-pointer disabled:opacity-50"
                      >
                        {loadingMoreChat ? "Memuat..." : "Muat pesan sebelumnya"}
                      </button>
                    </div>
                  )}
                  {chatMessages.length === 0 && (
                    <div className="glass-tile rounded-2xl p-4 text-sm text-slate-700 dark:text-slate-300 space-y-3">
                      <div>
                        <p className="font-bold text-[#0B0E14] dark:text-[#F4F6FA] mb-1">
                          Halo {user.name}! Aku Wowok.
                        </p>
                        <p className="text-xs sm:text-sm text-slate-600 dark:text-slate-400">
                          Tulis transaksi harian, kirim foto struk, atau langsung cek kondisi dompetmu di bawah.
                        </p>
                      </div>
                      <div className="flex flex-wrap gap-2">
                        {["Cek saldo", "Rekap bulan ini", "Pengeluaran hari ini"].map((chip) => (
                          <button
                            key={chip}
                            type="button"
                            disabled={chatLoading}
                            onClick={() => submitChatText(chip)}
                            className="glass-press glass-btn px-3 py-1.5 rounded-xl text-xs font-semibold text-blue-600 dark:text-blue-300 cursor-pointer disabled:opacity-50"
                          >
                            {chip}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {chatMessages.map((msg) => {
                    const isUser = msg.sender === "USER";
                    return (
                      <div
                        key={msg.id}
                        className={`flex ${isUser ? "justify-end" : "justify-start"}`}
                      >
                        <div
                          className={`max-w-[85%] sm:max-w-[75%] rounded-2xl px-3.5 py-2.5 text-[13.5px] sm:text-sm leading-relaxed break-words ${
                            isUser
                              ? "text-white glass-btn-primary rounded-br-md"
                              : "glass-tile text-[#111318] dark:text-slate-100 rounded-bl-md"
                          }`}
                        >
                          {renderFormattedText(msg.message)}
                          <div
                            className={`text-[10.5px] mt-1 tabular-nums ${
                              isUser
                                ? "text-white/75 text-right"
                                : "text-slate-500 dark:text-slate-400"
                            }`}
                          >
                            {msg.channel === "WA" ? "via WhatsApp • " : ""}
                            {formatLocalTime(msg.created_at)}
                          </div>
                        </div>
                      </div>
                    );
                  })}

                  {chatLoading && (
                    <div className="flex justify-start">
                      <div className="glass-tile rounded-2xl rounded-bl-md px-3.5 py-2.5 text-xs sm:text-sm text-slate-600 dark:text-slate-300 flex items-center gap-2">
                        <span className="w-2 h-2 rounded-full bg-blue-500 animate-pulse" />
                        Wowok sedang memproses...
                      </div>
                    </div>
                  )}
                  <div ref={chatBottomRef} />
                </div>

                {quickActions.length > 0 && (
                  <div className="px-3 sm:px-4 pt-2.5 flex flex-wrap items-center gap-2 shrink-0">
                    <span className="text-[11px] font-bold text-[#111318] dark:text-blue-300">
                      Konfirmasi:
                    </span>
                    {quickActions.map((act) => (
                      <button
                        key={act.id}
                        disabled={chatLoading}
                        onClick={() => handleQuickAction(act.id)}
                        className={`px-3.5 py-2 min-h-[38px] rounded-xl text-xs font-semibold cursor-pointer disabled:opacity-50 ${
                          act.style === "primary"
                            ? "text-white glass-press glass-btn-primary"
                            : act.style === "danger"
                            ? "glass-press glass-btn text-rose-700 dark:text-rose-400"
                            : "glass-press glass-btn text-slate-700 dark:text-slate-200"
                        }`}
                      >
                        {act.label}
                      </button>
                    ))}
                  </div>
                )}

                <form
                  onSubmit={handleSendChat}
                  className="mt-2 px-2.5 sm:px-3.5 py-2.5 sm:py-3 flex items-center gap-2 min-w-0 shrink-0 border-t glass-divider"
                >
                  <input
                    ref={fileInputRef}
                    type="file"
                    accept="image/*"
                    onChange={handleReceiptSelected}
                    className="hidden"
                  />
                  <button
                    type="button"
                    disabled={chatLoading}
                    onClick={() => fileInputRef.current?.click()}
                    title="Kirim foto struk / QRIS"
                    aria-label="Kirim foto struk"
                    className="shrink-0 w-11 h-11 rounded-2xl glass-press glass-btn flex items-center justify-center text-slate-700 dark:text-slate-200 hover:text-blue-600 dark:hover:text-blue-400 cursor-pointer disabled:opacity-50"
                  >
                    <Camera className="w-5 h-5" />
                  </button>

                  <input
                    type="text"
                    value={chatInput}
                    onChange={(e) => setChatInput(e.target.value)}
                    placeholder="Catat atau tanya Wowok..."
                    aria-label="Tulis pesan untuk Wowok"
                    className="min-w-0 flex-1 w-full h-11 px-3.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] placeholder:text-slate-400 text-[15px] sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                  />

                  <button
                    type="submit"
                    disabled={chatLoading || !chatInput.trim()}
                    aria-label="Kirim pesan"
                    className="shrink-0 h-11 w-11 sm:w-auto sm:px-4 rounded-2xl text-white font-semibold text-sm flex items-center justify-center gap-1.5 glass-press glass-btn-primary cursor-pointer disabled:opacity-50"
                  >
                    <Send className="w-4 h-4" />
                    <span className="hidden sm:inline">Kirim</span>
                  </button>
                </form>
              </>
            )}
          </div>
        )}

        {/* ==================== TAB 3: RIWAYAT TRANSAKSI ==================== */}
        {activeTab === "transactions" && (
          <div key="tab-transactions" className="page-liquid-enter space-y-5">
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 px-1">
              <div>
                <h2 className="text-lg font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                  Buku Riwayat Transaksi
                </h2>
                <p className="text-xs text-slate-500 dark:text-slate-400">
                  Bisa dicari, difilter, ditambah, dan diedit kapan saja meskipun tanpa
                  internet.
                </p>
              </div>
              <button
                onClick={() => openCreateTxModal("EXPENSE")}
                className="px-4 py-2.5 rounded-2xl text-white font-semibold text-sm flex items-center justify-center gap-1.5 glass-press glass-btn-primary cursor-pointer"
              >
                <Plus className="w-4 h-4" />
                Tambah Transaksi
              </button>
            </div>

            <div className="glass-card rounded-2xl p-3.5 sm:p-4 grid grid-cols-1 sm:grid-cols-3 gap-2.5 sm:gap-3.5">
              <div className="relative min-w-0">
                <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
                <input
                  type="text"
                  placeholder="Cari transaksi atau kategori..."
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  className="w-full min-w-0 pl-10 pr-3 h-11 rounded-xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] placeholder:text-slate-400 text-[15px] sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                />
              </div>

              <LiquidGlassSelect
                value={filterWallet}
                onChange={setFilterWallet}
                sheetTitle="Filter Dompet"
                ariaLabel="Filter dompet"
                compact
                className="h-11 rounded-xl"
                options={[
                  {
                    value: "ALL",
                    label: "Semua Dompet",
                    icon: (
                      <span className="w-7 h-7 rounded-xl bg-blue-500/15 text-blue-600 dark:text-blue-300 flex items-center justify-center">
                        <WalletIcon className="w-3.5 h-3.5" />
                      </span>
                    ),
                  },
                  ...wallets.map((w) => ({
                    value: w.id,
                    label: w.name,
                    subtitle: formatRupiah(w.balance),
                    badge: user.default_wallet_id === w.id ? "Utama" : undefined,
                    icon: <WalletBrandBadge brand={resolveWalletBrand(w)} size="sm" />,
                  })),
                ]}
              />

              <LiquidGlassSelect
                value={filterType}
                onChange={setFilterType}
                sheetTitle="Filter Jenis Transaksi"
                ariaLabel="Filter jenis transaksi"
                compact
                searchable={false}
                className="h-11 rounded-xl"
                options={[
                  {
                    value: "ALL",
                    label: "Semua Jenis Transaksi",
                    icon: (
                      <span className="w-7 h-7 rounded-xl bg-slate-500/15 text-slate-600 dark:text-slate-300 flex items-center justify-center">
                        <History className="w-3.5 h-3.5" />
                      </span>
                    ),
                  },
                  {
                    value: "EXPENSE",
                    label: "Pengeluaran",
                    icon: (
                      <span className="w-7 h-7 rounded-xl bg-rose-500/15 text-rose-600 dark:text-rose-400 flex items-center justify-center">
                        <ArrowUpRight className="w-3.5 h-3.5" />
                      </span>
                    ),
                  },
                  {
                    value: "INCOME",
                    label: "Pemasukan",
                    icon: (
                      <span className="w-7 h-7 rounded-xl bg-emerald-500/15 text-emerald-600 dark:text-emerald-400 flex items-center justify-center">
                        <ArrowDownLeft className="w-3.5 h-3.5" />
                      </span>
                    ),
                  },
                  {
                    value: "TRANSFER",
                    label: "Pindah Saldo (Transfer)",
                    icon: (
                      <span className="w-7 h-7 rounded-xl bg-blue-500/15 text-blue-600 dark:text-blue-400 flex items-center justify-center">
                        <ArrowLeftRight className="w-3.5 h-3.5" />
                      </span>
                    ),
                  },
                ]}
              />
            </div>

            <div className="glass-card rounded-3xl overflow-hidden">
              {filteredTransactions.length === 0 ? (
                <div className="p-10 text-center text-sm text-slate-500 dark:text-slate-400">
                  Tidak ada transaksi yang cocok dengan filter ini.
                </div>
              ) : (
                <div className="divide-y glass-divider">
                  {displayedTransactions.map((t) => {
                    const srcWallet = walletMap.get(t.wallet_id);
                    const srcBrand = srcWallet
                      ? resolveWalletBrand(srcWallet)
                      : resolveWalletBrand({ name: "Dompet", wallet_type: "CASH" });
                    const srcW = srcWallet?.name || "Dompet";
                    const dstW =
                      t.target_wallet_id && walletMap.get(t.target_wallet_id)?.name;
                    const cat = t.category_id ? categoryMap.get(t.category_id)?.name : null;

                    return (
                      <div
                        key={t.id}
                        className="tx-row-opt p-3.5 sm:px-6 flex flex-col sm:flex-row sm:items-center justify-between gap-2 sm:gap-3"
                      >
                        <div className="flex items-start sm:items-center justify-between gap-2.5 min-w-0 flex-1">
                          <div className="flex items-center gap-2.5 sm:gap-3 min-w-0 flex-1">
                            <WalletBrandBadge brand={srcBrand} size="sm" />

                            <div className="min-w-0 flex-1">
                              <div className="font-semibold text-[13.5px] sm:text-sm text-[#0B0E14] dark:text-[#F4F6FA] truncate">
                                {t.description || "Transaksi"}
                              </div>
                              <div className="text-[11px] sm:text-xs text-slate-500 dark:text-slate-400 mt-0.5 truncate">
                                {formatLocalDate(t.tx_date)} &bull;{" "}
                                {t.tx_type === "TRANSFER"
                                  ? `${srcW} → ${dstW || "-"}`
                                  : `${cat || "Lainnya"} • ${srcW}`}{" "}
                                &bull; <span className="uppercase">{t.source}</span>
                              </div>
                            </div>
                          </div>

                          <div
                            className={`sm:hidden font-bold text-[13.5px] tabular-nums whitespace-nowrap shrink-0 pt-0.5 ${
                              t.tx_type === "INCOME"
                                ? "text-emerald-700 dark:text-emerald-400"
                                : t.tx_type === "TRANSFER"
                                ? "text-slate-800 dark:text-slate-200"
                                : "text-rose-700 dark:text-rose-400"
                            }`}
                          >
                            {t.tx_type === "INCOME"
                              ? "+"
                              : t.tx_type === "EXPENSE"
                              ? "-"
                              : ""}
                            {maskRupiah(t.amount)}
                          </div>
                        </div>

                        <div className="flex items-center justify-end gap-2 sm:gap-3 shrink-0">
                          <div
                            className={`hidden sm:block font-bold text-sm tabular-nums whitespace-nowrap ${
                              t.tx_type === "INCOME"
                                ? "text-emerald-700 dark:text-emerald-400"
                                : t.tx_type === "TRANSFER"
                                ? "text-slate-800 dark:text-slate-200"
                                : "text-rose-700 dark:text-rose-400"
                            }`}
                          >
                            {t.tx_type === "INCOME"
                              ? "+"
                              : t.tx_type === "EXPENSE"
                              ? "-"
                              : ""}
                            {maskRupiah(t.amount)}
                          </div>

                          <div className="flex items-center gap-1.5">
                            <button
                              onClick={() => openEditTxModal(t)}
                              title="Edit transaksi"
                              aria-label="Edit transaksi"
                              className="h-8 px-2.5 sm:w-9 sm:h-9 sm:px-0 flex items-center justify-center gap-1 rounded-xl glass-press glass-btn text-[11px] font-semibold text-slate-600 dark:text-slate-300 hover:text-blue-600 dark:hover:text-blue-400 cursor-pointer"
                            >
                              <Pencil className="w-3.5 h-3.5" />
                              <span className="sm:hidden">Edit</span>
                            </button>
                            <button
                              onClick={() => handleDeleteTx(t.id)}
                              title="Hapus transaksi"
                              aria-label="Hapus transaksi"
                              className="h-8 px-2.5 sm:w-9 sm:h-9 sm:px-0 flex items-center justify-center gap-1 rounded-xl glass-press glass-btn text-[11px] font-semibold text-slate-600 dark:text-slate-300 hover:text-rose-600 dark:hover:text-rose-400 cursor-pointer"
                            >
                              <Trash2 className="w-3.5 h-3.5" />
                              <span className="sm:hidden">Hapus</span>
                            </button>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                  {filteredTransactions.length > displayedTransactions.length && (
                    <div className="p-4 flex justify-center">
                      <button
                        type="button"
                        onClick={() => setVisibleTxLimit((prev) => prev + 50)}
                        className="px-4 py-2 rounded-xl glass-press glass-btn text-xs font-semibold text-blue-600 dark:text-blue-400 cursor-pointer"
                      >
                        Muat 50 transaksi lainnya ({filteredTransactions.length - displayedTransactions.length} tersisa)
                      </button>
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>
        )}

        {/* ==================== TAB 4: EXPORT LAPORAN KEUANGAN ==================== */}
        {activeTab === "export" && (
          <div key="tab-export" className="page-liquid-enter glass-card rounded-3xl p-4 sm:p-7 space-y-5 sm:space-y-6">
            <div>
              <h2 className="text-lg font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                Export & Cetak Laporan Keuangan
              </h2>
              <p className="text-xs sm:text-sm text-slate-600 dark:text-slate-400 mt-1">
                Unduh seluruh catatan keuanganmu ({filteredTransactions.length} transaksi
                aktif sesuai filter) ke format Excel/CSV atau cetak ke dokumen PDF. Fitur
                ini bekerja penuh bahkan saat kamu sedang Offline!
              </p>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5 sm:gap-5">
              <div className="glass-inset rounded-2xl p-5 flex flex-col justify-between">
                <div>
                  <div className="w-11 h-11 rounded-2xl glass-tile text-emerald-700 dark:text-emerald-400 flex items-center justify-center mb-3.5">
                    <FileSpreadsheet className="w-5 h-5" />
                  </div>
                  <h3 className="font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                    Unduh CSV / Microsoft Excel
                  </h3>
                  <p className="text-xs text-slate-500 dark:text-slate-400 mt-1.5">
                    File CSV berformat UTF-8 BOM yang langsung rapi terpisah per kolom saat
                    dibuka di Excel atau Google Sheets.
                  </p>
                </div>
                <button
                  onClick={() =>
                    exportTransactionsToCsv(
                      filteredTransactions,
                      wallets,
                      categories
                    )
                  }
                  className="mt-5 w-full min-h-[44px] py-2.5 px-4 rounded-2xl text-white font-semibold text-sm flex items-center justify-center gap-2 glass-press glass-btn-primary cursor-pointer"
                >
                  <Download className="w-4 h-4" />
                  Download File Excel (.CSV)
                </button>
              </div>

              <div className="glass-inset rounded-2xl p-5 flex flex-col justify-between">
                <div>
                  <div className="w-11 h-11 rounded-2xl glass-tile text-slate-800 dark:text-slate-200 flex items-center justify-center mb-3.5">
                    <Printer className="w-5 h-5" />
                  </div>
                  <h3 className="font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                    Cetak / Simpan Laporan PDF
                  </h3>
                  <p className="text-xs text-slate-500 dark:text-slate-400 mt-1.5">
                    Membuka lembar laporan pembukuan resmi lengkap dengan ringkasan saldo
                    tiap dompet yang siap disimpan sebagai PDF.
                  </p>
                </div>
                <button
                  onClick={() =>
                    exportTransactionsToPrintablePdf(
                      user.name,
                      filteredTransactions,
                      wallets,
                      categories
                    )
                  }
                  className="mt-5 w-full min-h-[44px] py-2.5 px-4 rounded-2xl glass-press glass-btn text-[#0B0E14] dark:text-[#F4F6FA] font-semibold text-sm flex items-center justify-center gap-2 cursor-pointer"
                >
                  <Printer className="w-4 h-4" />
                  Cetak / Simpan PDF
                </button>
              </div>
            </div>
          </div>
        )}
      </main>

      {/* Curved-Notch Floating Liquid Glass Dock untuk Mobile */}
      <GlassDock activeTab={activeTab} onSelect={setActiveTab} items={dockItems} />

      {/* ==================== BOTTOM SHEET AKSI DOMPET ==================== */}
      {activeWalletSheet && (() => {
        const w = activeWalletSheet;
        const brand = resolveWalletBrand(w);
        const isDefault = user.default_wallet_id === w.id;
        return (
          <div
            onClick={() => setActiveWalletSheet(null)}
            className="fixed inset-0 bg-slate-950/60 z-40 flex items-end md:items-center justify-center p-3 sm:p-4"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="sheet-enter glass-sheet w-full max-w-sm rounded-[26px] p-5 pb-[calc(env(safe-area-inset-bottom)+18px)] md:pb-5"
            >
              <div className="w-10 h-1 rounded-full bg-slate-400/40 mx-auto mb-4 md:hidden" />
              <div className="flex items-center justify-between gap-3 mb-4">
                <div className="flex items-center gap-3 min-w-0">
                  <WalletBrandBadge brand={brand} size="md" />
                  <div className="min-w-0">
                    <div className="font-bold text-[#0B0E14] dark:text-white text-sm truncate">
                      {w.name}
                    </div>
                    <div className="text-xs text-slate-600 dark:text-slate-300/80 tabular-nums">
                      {formatWalletTypeLabel(w.wallet_type)} &bull; {maskRupiah(w.balance)}
                    </div>
                  </div>
                </div>
                <button
                  onPointerDown={triggerGlassRipple}
                  onClick={() => setActiveWalletSheet(null)}
                  className="glass-press glass-btn p-2 rounded-xl text-slate-600 dark:text-slate-300 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <div className="space-y-2">
                {isOnline && (
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={() => {
                      setActiveWalletSheet(null);
                      openEditWalletModal(w);
                    }}
                    className="glass-press glass-tile w-full px-4 py-3 rounded-2xl text-sm font-semibold flex items-center justify-between cursor-pointer"
                  >
                    <span className="flex items-center gap-2.5">
                      <Pencil className="w-4 h-4 text-blue-500" />
                      Edit Nama, Icon & Saldo
                    </span>
                    <ChevronRight className="w-4 h-4 opacity-50" />
                  </button>
                )}

                {isOnline && !isDefault && (
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={async () => {
                      await handleSetDefaultWallet(w.id);
                      setActiveWalletSheet(null);
                      showToast(`"${w.name}" jadi dompet utama WA`);
                    }}
                    className="glass-press glass-tile w-full px-4 py-3 rounded-2xl text-sm font-semibold flex items-center justify-between cursor-pointer"
                  >
                    <span className="flex items-center gap-2.5">
                      <Star className="w-4 h-4 text-blue-500" />
                      Jadikan Dompet Utama WA
                    </span>
                    <ChevronRight className="w-4 h-4 opacity-50" />
                  </button>
                )}

                <button
                  onPointerDown={triggerGlassRipple}
                  onClick={() => {
                    setFilterWallet(w.id);
                    setActiveWalletSheet(null);
                    setActiveTab("transactions");
                  }}
                  className="glass-press glass-tile w-full px-4 py-3 rounded-2xl text-sm font-semibold flex items-center justify-between cursor-pointer"
                >
                  <span className="flex items-center gap-2.5">
                    <History className="w-4 h-4 text-slate-400" />
                    Lihat Riwayat Dompet Ini
                  </span>
                  <ChevronRight className="w-4 h-4 opacity-50" />
                </button>

                {isOnline && wallets.length > 1 && (
                  <button
                    onPointerDown={triggerGlassRipple}
                    onClick={async () => {
                      setActiveWalletSheet(null);
                      await handleDeleteWallet(w);
                    }}
                    className="glass-press glass-tile w-full px-4 py-3 rounded-2xl text-sm font-semibold text-rose-600 dark:text-rose-400 flex items-center justify-between cursor-pointer"
                  >
                    <span className="flex items-center gap-2.5">
                      <Trash2 className="w-4 h-4" />
                      Hapus Dompet
                    </span>
                    <ChevronRight className="w-4 h-4 opacity-50" />
                  </button>
                )}
              </div>
            </div>
          </div>
        );
      })()}

      {/* ==================== MODAL TAMBAH / EDIT TRANSAKSI MANUAL ==================== */}
      {txModalOpen && (
        <div
          onClick={() => setTxModalOpen(false)}
          style={{ paddingTop: "calc(var(--safe-top) + 12px)", paddingBottom: "calc(var(--safe-bottom) + 12px)" }}
          className="fixed inset-0 bg-slate-950/60 z-40 flex items-center justify-center px-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="modal-enter glass-modal rounded-3xl w-full max-w-md max-h-[90dvh] overflow-y-auto p-6 sm:p-7"
          >
            <div className="flex items-center justify-between mb-5">
              <h3 className="font-bold text-[#0B0E14] dark:text-[#F4F6FA] text-base">
                {editingTx ? "Edit Catatan Transaksi" : "Catat Transaksi Manual"}
              </h3>
              <button
                onClick={() => setTxModalOpen(false)}
                className="p-2 rounded-xl glass-press glass-btn text-slate-500 hover:text-[#0B0E14] dark:hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleSaveTx} className="space-y-4">
              <div className="grid grid-cols-3 gap-2 p-1.5 glass-inset rounded-2xl">
                {(
                  [
                    ["EXPENSE", "Pengeluaran"],
                    ["INCOME", "Pemasukan"],
                    ["TRANSFER", "Transfer"],
                  ] as [TxType, string][]
                ).map(([typeKey, label]) => (
                  <button
                    key={typeKey}
                    type="button"
                    onClick={() => {
                      setTxType(typeKey);
                      if (typeKey !== "TRANSFER") {
                        const firstCat = categories.find((c) => c.kind === typeKey);
                        setTxCategoryId(firstCat?.id || "");
                      }
                    }}
                    className={`py-2 rounded-xl text-xs font-bold transition-[background-color,color,box-shadow] cursor-pointer ${
                      txType === typeKey
                        ? "glass-tile text-[#111318] dark:text-white"
                        : "text-slate-500 dark:text-slate-400"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                  Nominal (Rp)
                </label>
                <input
                  type="number"
                  min={1}
                  required
                  placeholder="Contoh: 31000"
                  value={txAmount}
                  onChange={(e) => setTxAmount(e.target.value)}
                  className="w-full px-4 py-2.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] text-base font-bold tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                />
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                  {txType === "TRANSFER" ? "Dari Dompet Asal" : "Dompet"}
                </label>
                <LiquidGlassSelect
                  value={txWalletId}
                  onChange={setTxWalletId}
                  sheetTitle={txType === "TRANSFER" ? "Pilih Dompet Asal" : "Pilih Dompet"}
                  options={wallets.map((w) => ({
                    value: w.id,
                    label: w.name,
                    subtitle: formatRupiah(w.balance),
                    badge: user.default_wallet_id === w.id ? "Utama" : undefined,
                    icon: <WalletBrandBadge brand={resolveWalletBrand(w)} size="sm" />,
                  }))}
                />
              </div>

              {txType === "TRANSFER" ? (
                <div>
                  <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                    Ke Dompet Tujuan
                  </label>
                  <LiquidGlassSelect
                    value={txTargetWalletId}
                    onChange={setTxTargetWalletId}
                    placeholder="Pilih dompet tujuan..."
                    sheetTitle="Pilih Dompet Tujuan"
                    options={wallets
                      .filter((w) => w.id !== txWalletId)
                      .map((w) => ({
                        value: w.id,
                        label: w.name,
                        subtitle: formatRupiah(w.balance),
                        icon: <WalletBrandBadge brand={resolveWalletBrand(w)} size="sm" />,
                      }))}
                  />
                </div>
              ) : (
                <div>
                  <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                    Kategori
                  </label>
                  <LiquidGlassSelect
                    value={txCategoryId}
                    onChange={setTxCategoryId}
                    placeholder="Pilih kategori..."
                    sheetTitle="Pilih Kategori"
                    options={categories
                      .filter((c) => c.kind === txType)
                      .map((c) => ({
                        value: c.id,
                        label: c.name,
                        subtitle: c.kind === "INCOME" ? "Pemasukan" : "Pengeluaran",
                        icon: (
                          <span
                            className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0 border border-white/25"
                            style={{ backgroundColor: `${c.color}28` }}
                          >
                            <span
                              className="w-3 h-3 rounded-full"
                              style={{ backgroundColor: c.color }}
                            />
                          </span>
                        ),
                      }))}
                  />
                </div>
              )}

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div>
                  <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                    Keterangan
                  </label>
                  <input
                    type="text"
                    placeholder="Tulis keterangan..."
                    value={txDesc}
                    onChange={(e) => setTxDesc(e.target.value)}
                    className="w-full px-3.5 py-2.5 rounded-2xl min-h-[46px] glass-inset text-[#0B0E14] dark:text-[#F4F6FA] text-base sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                    Tanggal
                  </label>
                  <LiquidGlassDatePicker
                    value={txDate}
                    onChange={setTxDate}
                    sheetTitle="Pilih Tanggal Transaksi"
                  />
                </div>
              </div>

              {formError && (
                <div className="p-3 rounded-2xl glass-inset text-xs font-medium text-rose-700 dark:text-rose-400">
                  {formError}
                </div>
              )}

              <button
                type="submit"
                className="w-full py-3 rounded-2xl text-white font-semibold text-sm glass-press glass-btn-primary cursor-pointer"
              >
                {editingTx
                  ? "Simpan Perubahan"
                  : isOnline
                  ? "Simpan Transaksi"
                  : "Simpan di Perangkat (Offline)"}
              </button>
            </form>
          </div>
        </div>
      )}

      {/* ==================== MODAL TAMBAH / EDIT DOMPET + PILIH BRAND BANK/E-WALLET ==================== */}
      {walletModalOpen && (
        <div
          onClick={() => setWalletModalOpen(false)}
          style={{ paddingTop: "calc(var(--safe-top) + 12px)", paddingBottom: "calc(var(--safe-bottom) + 12px)" }}
          className="fixed inset-0 bg-slate-950/60 z-40 flex items-center justify-center px-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="modal-enter glass-modal rounded-3xl w-full max-w-lg max-h-[88dvh] flex flex-col overflow-hidden"
          >
            <div className="flex items-center justify-between px-4 sm:px-6 py-4 border-b glass-divider shrink-0">
              <h3 className="font-bold text-[#0B0E14] dark:text-[#F4F6FA] text-base">
                {editingWallet ? "Edit Dompet & Koreksi Saldo" : "Tambah Dompet Baru"}
              </h3>
              <button
                onClick={() => setWalletModalOpen(false)}
                aria-label="Tutup modal dompet"
                className="w-9 h-9 flex items-center justify-center rounded-xl glass-press glass-btn text-slate-500 hover:text-[#0B0E14] dark:hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleSaveWallet} className="overflow-y-auto p-4 sm:p-6 space-y-4">
              {/* Pratinjau Mini Kartu Dompet */}
              {(() => {
                const previewBrand = resolveWalletBrand({
                  name: newWalletName || "BCA",
                  icon: newWalletIcon,
                  wallet_type: newWalletType,
                });
                const previewNum = Number(newWalletBalance.replace(/[^0-9-]/g, ""));
                return (
                  <div className="glass-inset rounded-2xl p-3.5 flex items-center justify-between gap-3">
                    <div className="flex items-center gap-3 min-w-0">
                      <WalletBrandBadge brand={previewBrand} size="md" />
                      <div className="min-w-0">
                        <div className="font-bold text-sm text-[#0B0E14] dark:text-[#F4F6FA] truncate">
                          {newWalletName.trim() || previewBrand.suggestedName}
                        </div>
                        <div className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
                          {formatWalletTypeLabel(newWalletType)} &bull; {previewBrand.label}
                        </div>
                      </div>
                    </div>
                    <div className="text-sm font-extrabold tabular-nums text-[#0B0E14] dark:text-[#F4F6FA] shrink-0">
                      {formatRupiah(Number.isNaN(previewNum) ? 0 : previewNum)}
                    </div>
                  </div>
                );
              })()}

              {/* Picker Brand Bank / Bank Digital / E-Wallet / Tunai */}
              <div className="space-y-2.5">
                <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
                  <label className="text-xs font-bold text-slate-700 dark:text-slate-200">
                    Pilih Icon Bank / E-Wallet
                  </label>
                  <div className="relative w-full sm:w-44">
                    <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
                    <input
                      type="text"
                      placeholder="Cari BCA, DANA..."
                      value={walletBrandSearch}
                      onChange={(e) => setWalletBrandSearch(e.target.value)}
                      className="w-full pl-8 pr-2.5 py-2 rounded-xl glass-inset text-xs text-[#0B0E14] dark:text-[#F4F6FA] placeholder:text-slate-400 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                    />
                  </div>
                </div>

                <div className="max-h-48 overflow-y-auto pr-1 space-y-3 rounded-2xl glass-inset p-3">
                  {WALLET_GROUP_ORDER.map((grp) => {
                    const items = filteredWalletBrands.filter((b) => b.group === grp);
                    if (items.length === 0) return null;
                    return (
                      <div key={grp}>
                        <div className="text-[10px] font-bold uppercase tracking-wider text-slate-500 dark:text-slate-400 mb-2">
                          {WALLET_GROUP_LABELS[grp]}
                        </div>
                        <div className="grid grid-cols-4 sm:grid-cols-5 gap-2">
                          {items.map((brand) => {
                            const selected = newWalletIcon === brand.id;
                            return (
                              <button
                                key={brand.id}
                                type="button"
                                onClick={() => handleSelectWalletBrand(brand)}
                                className={`p-2 rounded-xl flex flex-col items-center gap-1 transition-[background-color,box-shadow] cursor-pointer ${
                                  selected
                                    ? "glass-tile ring-2 ring-blue-600 dark:ring-blue-500"
                                    : "hover:bg-black/[0.04] dark:hover:bg-white/[0.06]"
                                }`}
                              >
                                <WalletBrandBadge brand={brand} size="sm" />
                                <span className="text-[10px] font-semibold text-slate-700 dark:text-slate-200 truncate w-full text-center">
                                  {brand.label}
                                </span>
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })}
                  {filteredWalletBrands.length === 0 && (
                    <div className="text-center text-xs text-slate-500 py-4">
                      Brand tidak ditemukan. Kamu tetap bisa ketik nama dompet bebas di bawah!
                    </div>
                  )}
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                <div>
                  <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                    Nama Dompet
                  </label>
                  <input
                    type="text"
                    required
                    placeholder="Contoh: BCA Utama"
                    value={newWalletName}
                    onChange={(e) => setNewWalletName(e.target.value)}
                    className="w-full px-3.5 py-2.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] text-base sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                  />
                </div>

                <div>
                  <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                    Jenis Dompet
                  </label>
                  <LiquidGlassSelect
                    value={newWalletType}
                    onChange={setNewWalletType}
                    sheetTitle="Pilih Jenis Dompet"
                    searchable={false}
                    options={[
                      {
                        value: "CASH",
                        label: "Tunai",
                        subtitle: "Uang fisik / dompet harian",
                        icon: (
                          <span className="w-7 h-7 rounded-xl bg-emerald-500/15 text-emerald-600 dark:text-emerald-400 flex items-center justify-center">
                            <WalletIcon className="w-3.5 h-3.5" />
                          </span>
                        ),
                      },
                      {
                        value: "BANK",
                        label: "Rekening Bank",
                        subtitle: "BCA, BSI, BRI, Mandiri, Jago, dll.",
                        icon: (
                          <span className="w-7 h-7 rounded-xl bg-blue-500/15 text-blue-600 dark:text-blue-400 flex items-center justify-center">
                            <ShieldCheck className="w-3.5 h-3.5" />
                          </span>
                        ),
                      },
                      {
                        value: "EWALLET",
                        label: "E-Wallet",
                        subtitle: "DANA, OVO, GoPay, ShopeePay, dll.",
                        icon: (
                          <span className="w-7 h-7 rounded-xl bg-violet-500/15 text-violet-600 dark:text-violet-400 flex items-center justify-center">
                            <Smartphone className="w-3.5 h-3.5" />
                          </span>
                        ),
                      },
                    ]}
                  />
                </div>
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                  {editingWallet ? "Sesuaikan Saldo Saat Ini (Rp)" : "Saldo Awal (Rp)"}
                </label>
                <input
                  type="number"
                  value={newWalletBalance}
                  onChange={(e) => setNewWalletBalance(e.target.value)}
                  className="w-full px-4 py-2.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] text-base sm:text-sm font-bold tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                />
              </div>

              <label className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={newWalletDefault}
                  onChange={(e) => setNewWalletDefault(e.target.checked)}
                />
                Jadikan dompet default otomatis saat chat di WA
              </label>

              {walletError && (
                <div className="p-3 rounded-2xl glass-inset text-xs font-medium text-rose-700 dark:text-rose-400">
                  {walletError}
                </div>
              )}

              <button
                type="submit"
                className="w-full py-3 rounded-2xl text-white font-semibold text-sm glass-press glass-btn-primary cursor-pointer"
              >
                {editingWallet ? "Simpan Perubahan Dompet" : "Buat Dompet"}
              </button>
            </form>
          </div>
        </div>
      )}

      {/* ==================== MODAL KELOLA KATEGORI CUSTOM ==================== */}
      {categoryModalOpen && (
        <div
          onClick={() => setCategoryModalOpen(false)}
          style={{ paddingTop: "calc(var(--safe-top) + 12px)", paddingBottom: "calc(var(--safe-bottom) + 12px)" }}
          className="fixed inset-0 bg-slate-950/60 z-40 flex items-center justify-center px-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="modal-enter glass-modal rounded-3xl w-full max-w-md max-h-[85dvh] flex flex-col overflow-hidden"
          >
            <div className="flex items-center justify-between px-6 py-4 border-b glass-divider">
              <h3 className="font-bold text-[#0B0E14] dark:text-[#F4F6FA] text-base">
                Kelola Kategori Custom
              </h3>
              <button
                onClick={() => setCategoryModalOpen(false)}
                className="p-2 rounded-xl glass-press glass-btn text-slate-500 hover:text-[#0B0E14] dark:hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form
              onSubmit={handleCreateCategory}
              className="p-5 border-b glass-divider space-y-3"
            >
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                <input
                  type="text"
                  required
                  placeholder="Nama kategori baru..."
                  value={newCatName}
                  onChange={(e) => setNewCatName(e.target.value)}
                  className="sm:col-span-2 px-3.5 py-2.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] text-base sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                />
                <LiquidGlassSelect
                  value={newCatKind}
                  onChange={(val) => setNewCatKind(val as "EXPENSE" | "INCOME")}
                  sheetTitle="Jenis Kategori"
                  searchable={false}
                  compact
                  className="min-h-[44px] rounded-2xl"
                  options={[
                    {
                      value: "EXPENSE",
                      label: "Pengeluaran",
                      icon: (
                        <span className="w-6 h-6 rounded-lg bg-rose-500/15 text-rose-600 dark:text-rose-400 flex items-center justify-center">
                          <ArrowUpRight className="w-3.5 h-3.5" />
                        </span>
                      ),
                    },
                    {
                      value: "INCOME",
                      label: "Pemasukan",
                      icon: (
                        <span className="w-6 h-6 rounded-lg bg-emerald-500/15 text-emerald-600 dark:text-emerald-400 flex items-center justify-center">
                          <ArrowDownLeft className="w-3.5 h-3.5" />
                        </span>
                      ),
                    },
                  ]}
                />
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  {COLOR_SWATCHES.map((swatch) => (
                    <button
                      key={swatch}
                      type="button"
                      onClick={() => setNewCatColor(swatch)}
                      className={`w-6 h-6 rounded-full cursor-pointer transition-transform ${
                        newCatColor === swatch
                          ? "ring-2 ring-offset-1 ring-zinc-800 dark:ring-white dark:ring-offset-[#141720] scale-110"
                          : "opacity-80 hover:opacity-100"
                      }`}
                      style={{ backgroundColor: swatch }}
                      aria-label={`Pilih warna kategori ${swatch}`}
                    />
                  ))}
                </div>

                <button
                  type="submit"
                  className="px-4 py-2 rounded-xl text-white text-xs font-semibold glass-press glass-btn-primary cursor-pointer"
                >
                  + Tambah
                </button>
              </div>

              {categoryError && (
                <div className="p-2.5 rounded-2xl glass-inset text-xs font-medium text-rose-700 dark:text-rose-400">
                  {categoryError}
                </div>
              )}
            </form>

            <div className="p-5 overflow-y-auto space-y-5">
              <div>
                <div className="text-xs font-bold uppercase tracking-wider text-rose-700 dark:text-rose-400 mb-2.5">
                  Pengeluaran ({expenseCategories.length})
                </div>
                <div className="space-y-2.5">
                  {expenseCategories.map((cat) => (
                    <div
                      key={cat.id}
                      className="flex items-center justify-between px-4 py-2.5 rounded-2xl glass-inset"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <span
                          className="w-3 h-3 rounded-full shrink-0"
                          style={{ backgroundColor: cat.color || "#dc2626" }}
                        />
                        <span className="text-sm font-medium text-slate-800 dark:text-slate-200 truncate">
                          {cat.name}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={() => handleDeleteCategory(cat)}
                        title="Hapus kategori"
                        className="p-1.5 rounded-lg glass-press glass-btn text-slate-400 hover:text-rose-600 dark:hover:text-rose-400 cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>

              <div>
                <div className="text-xs font-bold uppercase tracking-wider text-emerald-700 dark:text-emerald-400 mb-2.5">
                  Pemasukan ({incomeCategories.length})
                </div>
                <div className="space-y-2.5">
                  {incomeCategories.map((cat) => (
                    <div
                      key={cat.id}
                      className="flex items-center justify-between px-4 py-2.5 rounded-2xl glass-inset"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <span
                          className="w-3 h-3 rounded-full shrink-0"
                          style={{ backgroundColor: cat.color || "#059669" }}
                        />
                        <span className="text-sm font-medium text-slate-800 dark:text-slate-200 truncate">
                          {cat.name}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={() => handleDeleteCategory(cat)}
                        title="Hapus kategori"
                        className="p-1.5 rounded-lg glass-press glass-btn text-slate-400 hover:text-rose-600 dark:hover:text-rose-400 cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* ==================== MODAL PROFIL SAYA & EDIT FOTO AVATAR ==================== */}
      {profileModalOpen && (
        <div
          onClick={() => setProfileModalOpen(false)}
          style={{ paddingTop: "calc(var(--safe-top) + 12px)", paddingBottom: "calc(var(--safe-bottom) + 12px)" }}
          className="fixed inset-0 bg-slate-950/60 z-40 flex items-center justify-center px-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="modal-enter glass-modal rounded-3xl w-full max-w-md max-h-[88dvh] flex flex-col overflow-hidden"
          >
            <div className="flex items-center justify-between px-6 py-4 border-b glass-divider shrink-0">
              <h3 className="font-bold text-[#0B0E14] dark:text-[#F4F6FA] text-base">
                Profil Saya
              </h3>
              <button
                onClick={() => setProfileModalOpen(false)}
                className="p-2 rounded-xl glass-press glass-btn text-slate-500 hover:text-[#0B0E14] dark:hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleSaveProfile} className="overflow-y-auto p-6 space-y-5">
              {/* Pratinjau Foto Profil Bulat */}
              <div className="flex flex-col items-center gap-3">
                <div className="relative">
                  {profileAvatarDraft ? (
                    <img
                      src={profileAvatarDraft}
                      alt={profileName || user.name}
                      className="w-24 h-24 rounded-full object-cover glass-inset ring-2 ring-slate-200/80 dark:ring-white/15"
                    />
                  ) : (
                    <div className="w-24 h-24 rounded-full glass-inset ring-2 ring-slate-200/80 dark:ring-white/15 flex items-center justify-center text-3xl font-extrabold text-blue-600 dark:text-blue-400">
                      {(profileName || user.name || "W").slice(0, 1).toUpperCase()}
                    </div>
                  )}

                  <input
                    ref={avatarInputRef}
                    type="file"
                    accept="image/*"
                    onChange={handleAvatarFileSelected}
                    className="hidden"
                  />
                  <button
                    type="button"
                    onClick={() => avatarInputRef.current?.click()}
                    title="Ganti foto profil"
                    className="absolute bottom-0 right-0 p-2 rounded-full text-white glass-press glass-btn-primary cursor-pointer"
                  >
                    <Camera className="w-4 h-4" />
                  </button>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => avatarInputRef.current?.click()}
                    className="px-3 py-1.5 rounded-xl glass-press glass-btn text-xs font-semibold text-blue-600 dark:text-blue-400 cursor-pointer"
                  >
                    Ganti Foto
                  </button>
                  {profileAvatarDraft && (
                    <button
                      type="button"
                      onClick={() => setProfileAvatarDraft(null)}
                      className="px-3 py-1.5 rounded-xl glass-press glass-btn text-xs font-semibold text-rose-600 dark:text-rose-400 cursor-pointer"
                    >
                      Hapus Foto
                    </button>
                  )}
                </div>
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                  Nama Panggilan
                </label>
                <input
                  type="text"
                  required
                  value={profileName}
                  onChange={(e) => setProfileName(e.target.value)}
                  className="w-full px-4 py-2.5 rounded-2xl glass-inset text-[#0B0E14] dark:text-[#F4F6FA] text-base sm:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 dark:focus-visible:ring-blue-500"
                />
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                  Nomor WhatsApp Terhubung
                </label>
                <div className="w-full px-4 py-2.5 rounded-2xl glass-inset text-sm text-slate-500 dark:text-slate-400 tabular-nums">
                  +{user.phone_number}
                </div>
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-600 dark:text-slate-300 mb-1.5">
                  Dompet Utama (Default WA)
                </label>
                <LiquidGlassSelect
                  value={profileDefaultWallet}
                  onChange={setProfileDefaultWallet}
                  sheetTitle="Pilih Dompet Utama (Default WA)"
                  options={wallets.map((w) => ({
                    value: w.id,
                    label: w.name,
                    subtitle: formatRupiah(w.balance),
                    badge: profileDefaultWallet === w.id ? "Default" : undefined,
                    icon: <WalletBrandBadge brand={resolveWalletBrand(w)} size="sm" />,
                  }))}
                />
              </div>

              {/* Pemilih 3 Tema Tampilan (Langsung aktif & jalan offline) */}
              <div className="pt-3 border-t glass-divider space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <div className="text-xs font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                      Tema Tampilan
                    </div>
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">
                      Langsung aktif, tersimpan di perangkat
                    </div>
                  </div>
                  <button
                    type="button"
                    onPointerDown={triggerGlassRipple}
                    onClick={() => setDarkMode((d) => !d)}
                    className="glass-press glass-btn px-2.5 py-1.5 rounded-xl text-[11px] font-semibold flex items-center gap-1.5 text-slate-700 dark:text-slate-200 cursor-pointer"
                  >
                    {darkMode ? (
                      <>
                        <Sun className="w-3.5 h-3.5" />
                        Terang
                      </>
                    ) : (
                      <>
                        <Moon className="w-3.5 h-3.5" />
                        Gelap
                      </>
                    )}
                  </button>
                </div>

                <div className="grid grid-cols-3 gap-2">
                  {THEME_OPTIONS.map((t) => {
                    const selected = uiStyle === t.id;
                    const bg = darkMode ? t.darkBg : t.lightBg;
                    const cardBg = darkMode ? t.darkCard : t.lightCard;
                    const accent = darkMode ? t.darkAccent : t.lightAccent;
                    return (
                      <button
                        key={t.id}
                        type="button"
                        onPointerDown={triggerGlassRipple}
                        aria-pressed={selected}
                        onClick={() => {
                          setUiStyle(t.id);
                          showToast(`Tema ${t.name} aktif`);
                        }}
                        className={`glass-press rounded-2xl p-2 text-left transition-[border-color,box-shadow,background-color] cursor-pointer border ${
                          selected
                            ? "border-blue-500 ring-2 ring-blue-500/35 bg-slate-100/80 dark:bg-white/[0.09]"
                            : "border-slate-200/80 dark:border-white/10 hover:border-slate-300 dark:hover:border-white/25 bg-slate-50/60 dark:bg-white/[0.03]"
                        }`}
                      >
                        <div
                          className="h-12 w-full rounded-xl p-1.5 relative overflow-hidden border border-black/5 dark:border-white/15 flex flex-col justify-between"
                          style={{ background: bg }}
                        >
                          <div
                            className="w-full h-5 rounded-md border border-white/60 dark:border-white/20"
                            style={{ background: cardBg }}
                          />
                          <div className="flex items-center justify-between">
                            <span
                              className="h-1.5 w-6 rounded-full"
                              style={{ background: accent }}
                            />
                            {selected && (
                              <CheckCircle2
                                className="w-3.5 h-3.5 shrink-0 drop-shadow-sm"
                                style={{ color: accent }}
                              />
                            )}
                          </div>
                        </div>
                        <div className="mt-1.5 text-[11px] font-bold text-[#0B0E14] dark:text-[#F4F6FA] leading-tight truncate">
                          {t.name}
                        </div>
                        <div className="text-[10px] text-slate-500 dark:text-slate-400 truncate">
                          {t.desc}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {!isOnline && (
                <div className="p-3 rounded-2xl glass-inset text-xs text-amber-700 dark:text-amber-400">
                  Sambungkan internet dulu untuk menyimpan perubahan profil ke server.
                </div>
              )}

              {profileError && (
                <div className="p-3 rounded-2xl glass-inset text-xs font-medium text-rose-700 dark:text-rose-400">
                  {profileError}
                </div>
              )}

              <button
                type="submit"
                disabled={profileSaving || !isOnline}
                onPointerDown={triggerGlassRipple}
                className="glass-press glass-btn-primary w-full py-3 rounded-2xl font-semibold text-sm cursor-pointer disabled:opacity-50"
              >
                {profileSaving ? "Menyimpan..." : "Simpan Profil"}
              </button>

              <div className="pt-3 border-t glass-divider space-y-2">
                {isOnline && (
                  <button
                    type="button"
                    onPointerDown={triggerGlassRipple}
                    onClick={() => {
                      setProfileModalOpen(false);
                      setCategoryError(null);
                      setCategoryModalOpen(true);
                    }}
                    className="glass-press glass-tile w-full py-2.5 px-3.5 rounded-2xl text-xs font-semibold flex items-center justify-between cursor-pointer"
                  >
                    <span className="flex items-center gap-2">
                      <Tag className="w-3.5 h-3.5 text-blue-500" />
                      Kelola Kategori Custom
                    </span>
                    <ChevronRight className="w-4 h-4 opacity-50" />
                  </button>
                )}
                <button
                  type="button"
                  onPointerDown={triggerGlassRipple}
                  onClick={handleManualUpdateCheck}
                  disabled={checkingUpdate || !isOnline}
                  className="glass-press glass-tile w-full py-2.5 px-3.5 rounded-2xl text-xs font-semibold flex items-center justify-between gap-2 cursor-pointer disabled:opacity-50"
                >
                  <span className="flex items-center gap-2 min-w-0">
                    <RefreshCw className={`w-3.5 h-3.5 text-blue-500 shrink-0 ${checkingUpdate ? "animate-spin" : ""}`} />
                    <span className="truncate">Cek Pembaruan (v{APP_VERSION})</span>
                  </span>
                  <span className="flex items-center gap-1.5 shrink-0">
                    {isNativeAndroid() && (
                      <span
                        className={`text-[10px] font-bold px-2 py-0.5 rounded-full border ${
                          supportsOtaUpdate() || supportsInAppUpdate()
                            ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/30"
                            : "bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/30"
                        }`}
                      >
                        {supportsOtaUpdate()
                          ? "OTA Instan Aktif"
                          : supportsInAppUpdate()
                          ? "In-App Native Aktif"
                          : "Mode Browser"}
                      </span>
                    )}
                    <ChevronRight className="w-4 h-4 opacity-50" />
                  </span>
                </button>
                {availableUpdate && (() => {
                  const cardOta = canUseOtaUpdate(availableUpdate);
                  const cardVer =
                    cardOta && availableUpdate.ota
                      ? availableUpdate.ota.version
                      : availableUpdate.latest_version;
                  return (
                    <div className="p-3 rounded-2xl glass-inset border border-blue-500/30 space-y-2">
                      <div className="text-xs font-bold text-[#0B0E14] dark:text-white">
                        {cardOta
                          ? `Pembaruan instan v${cardVer} tersedia`
                          : `Versi baru v${cardVer} tersedia`}
                      </div>
                      <button
                        type="button"
                        onPointerDown={triggerGlassRipple}
                        onClick={() => {
                          setUpdateDismissed(false);
                          if (isNativeAndroid()) {
                            triggerAndroidUpdate(availableUpdate);
                          } else {
                            openExternalUrl(availableUpdate.apk_url || availableUpdate.release_url);
                          }
                        }}
                        className="glass-press glass-btn-primary w-full min-h-[40px] px-3 rounded-xl text-xs font-bold flex items-center justify-center gap-1.5 cursor-pointer"
                      >
                        <Download className="w-3.5 h-3.5" />
                        Perbarui ke v{cardVer}
                      </button>
                    </div>
                  );
                })()}
                <button
                  type="button"
                  onPointerDown={triggerGlassRipple}
                  onClick={handleLogout}
                  className="glass-press glass-tile w-full py-2.5 px-3.5 rounded-2xl text-xs font-semibold text-rose-600 dark:text-rose-400 flex items-center justify-between cursor-pointer"
                >
                  <span className="flex items-center gap-2">
                    <LogOut className="w-3.5 h-3.5" />
                    Keluar Akun
                  </span>
                  <ChevronRight className="w-4 h-4 opacity-50" />
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* ==================== MODAL KONFIRMASI HAPUS LIQUID GLASS ==================== */}
      {confirmDialog && (
        <div
          onClick={() => {
            if (!confirmBusy) setConfirmDialog(null);
          }}
          style={{
            paddingTop: "calc(var(--safe-top) + 16px)",
            paddingBottom: "calc(var(--safe-bottom) + 16px)",
          }}
          className="fixed inset-0 bg-slate-950/60 z-50 flex items-center justify-center px-5"
        >
          <div
            role="alertdialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
            className="modal-enter glass-modal rounded-[26px] w-full max-w-[340px] p-5 text-center space-y-4"
          >
            <div className="w-12 h-12 mx-auto rounded-2xl bg-rose-500/12 dark:bg-rose-500/20 text-rose-600 dark:text-rose-400 flex items-center justify-center">
              <Trash2 className="w-5 h-5" />
            </div>

            <div className="space-y-1.5">
              <h3 className="text-base font-bold text-[#0B0E14] dark:text-white leading-snug">
                {confirmDialog.title}
              </h3>
              <p className="text-xs leading-relaxed text-slate-600 dark:text-slate-300">
                {confirmDialog.message}
              </p>
            </div>

            <div className="grid grid-cols-2 gap-2.5 pt-1">
              <button
                type="button"
                disabled={confirmBusy}
                onPointerDown={triggerGlassRipple}
                onClick={() => setConfirmDialog(null)}
                className="glass-press glass-btn min-h-[44px] rounded-2xl text-xs font-bold text-slate-700 dark:text-slate-200 cursor-pointer disabled:opacity-50"
              >
                Batal
              </button>
              <button
                type="button"
                disabled={confirmBusy}
                onPointerDown={triggerGlassRipple}
                onClick={async () => {
                  const action = confirmDialog.onConfirm;
                  setConfirmBusy(true);
                  try {
                    await action();
                    setConfirmDialog(null);
                  } finally {
                    setConfirmBusy(false);
                  }
                }}
                className="glass-press min-h-[44px] rounded-2xl bg-rose-600 hover:bg-rose-700 text-white text-xs font-bold shadow-lg shadow-rose-600/25 cursor-pointer disabled:opacity-50"
              >
                {confirmBusy ? "Menghapus..." : confirmDialog.confirmLabel}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ==================== MODAL PEMBARUAN WAJIB LIQUID GLASS ==================== */}
      {renderMandatoryUpdateModal()}

      {/* Notifikasi Toast Ringan */}
      {toast && (
        <div
          role="status"
          aria-live="polite"
          className="modal-enter fixed bottom-24 md:bottom-6 left-1/2 -translate-x-1/2 z-[130] px-4 py-2.5 rounded-2xl glass-modal text-sm font-semibold text-[#111318] dark:text-blue-300 flex items-center gap-2 whitespace-nowrap"
        >
          <CheckCircle2 className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
          <span>{toast}</span>
        </div>
      )}
    </div>
  );
}
