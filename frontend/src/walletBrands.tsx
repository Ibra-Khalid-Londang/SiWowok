import React from "react";

export type WalletBrandGroup = "BANK" | "DIGITAL" | "EWALLET" | "CASH";

export interface WalletBrand {
  id: string;
  label: string;
  shortName: string;
  group: WalletBrandGroup;
  walletType: "BANK" | "EWALLET" | "CASH";
  primaryColor: string;
  secondaryColor: string;
  textColor: string;
  keywords: string[];
  suggestedName: string;
  renderEmblem: () => React.ReactNode;
}

export const WALLET_BRANDS: WalletBrand[] = [
  // ==================== BANK KONVENSIONAL & SYARIAH ====================
  {
    id: "bca",
    label: "BCA",
    shortName: "BCA",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#0066AE",
    secondaryColor: "#00467A",
    textColor: "#ffffff",
    keywords: ["bca", "central asia"],
    suggestedName: "Bank BCA",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path
          d="M11 21c3.5-4.5 7.5-7 9-7s5.5 2.5 9 7c-3.5-1.2-6-1.5-9-1.5s-5.5.3-9 1.5z"
          fill="#94C0DD"
          opacity="0.85"
        />
        <text
          x="20"
          y="25.5"
          textAnchor="middle"
          fontSize="11.5"
          fontWeight="900"
          fill="#ffffff"
          letterSpacing="-0.4"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          BCA
        </text>
      </svg>
    ),
  },
  {
    id: "bri",
    label: "BRI",
    shortName: "BRI",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#00529C",
    secondaryColor: "#00356B",
    textColor: "#ffffff",
    keywords: ["bri", "brimo", "rakyat indonesia"],
    suggestedName: "Bank BRI",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <rect x="6" y="7" width="28" height="4" rx="2" fill="#EA7815" />
        <text
          x="20"
          y="26.5"
          textAnchor="middle"
          fontSize="12"
          fontWeight="900"
          fill="#ffffff"
          letterSpacing="0.2"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          BRI
        </text>
      </svg>
    ),
  },
  {
    id: "bni",
    label: "BNI",
    shortName: "BNI",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#005E6A",
    secondaryColor: "#003F48",
    textColor: "#ffffff",
    keywords: ["bni", "wondr", "negara indonesia"],
    suggestedName: "Bank BNI",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <circle cx="29" cy="11" r="4" fill="#F15A22" />
        <text
          x="19"
          y="26.5"
          textAnchor="middle"
          fontSize="12"
          fontWeight="900"
          fill="#ffffff"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          BNI
        </text>
      </svg>
    ),
  },
  {
    id: "mandiri",
    label: "Mandiri",
    shortName: "MDR",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#003A70",
    secondaryColor: "#002348",
    textColor: "#ffffff",
    keywords: ["mandiri", "livin"],
    suggestedName: "Bank Mandiri",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path
          d="M6 17c5-4.5 11-5.5 16-2 4.5 3.2 8.5 2 12-1.5v4c-4 3.5-8.5 4.2-13.5 1-4.5-2.8-9.5-2.5-14.5 1.5V17z"
          fill="#FFB700"
        />
        <text
          x="20"
          y="30"
          textAnchor="middle"
          fontSize="7.2"
          fontWeight="800"
          fill="#ffffff"
          letterSpacing="0.2"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          mandiri
        </text>
      </svg>
    ),
  },
  {
    id: "bsi",
    label: "BSI",
    shortName: "BSI",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#00A39D",
    secondaryColor: "#007470",
    textColor: "#ffffff",
    keywords: ["bsi", "syariah indonesia"],
    suggestedName: "Bank BSI",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path d="M26 7l3 5.5 5 1-3.8 3.6.9 5.4-5.1-2.6-5.1 2.6.9-5.4L18 13.5l5-1L26 7z" fill="#F2AB3B" opacity="0.95" transform="scale(0.6) translate(25, 2)" />
        <text
          x="20"
          y="27"
          textAnchor="middle"
          fontSize="12.5"
          fontWeight="900"
          fill="#ffffff"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          BSI
        </text>
      </svg>
    ),
  },
  {
    id: "cimb",
    label: "CIMB Niaga",
    shortName: "CIMB",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#A6192E",
    secondaryColor: "#6B0F1A",
    textColor: "#ffffff",
    keywords: ["cimb", "niaga", "octo"],
    suggestedName: "CIMB Niaga",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path d="M12 13l9 7-9 7 4.5-7L12 13z" fill="#ffffff" opacity="0.92" />
        <path d="M19 13l9 7-9 7 4.5-7L19 13z" fill="#FDE047" opacity="0.9" />
      </svg>
    ),
  },
  {
    id: "btn",
    label: "BTN",
    shortName: "BTN",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#00529B",
    secondaryColor: "#003366",
    textColor: "#ffffff",
    keywords: ["btn", "tabungan negara"],
    suggestedName: "Bank BTN",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path d="M7 29h26v3H7z" fill="#F5A623" />
        <text
          x="20"
          y="25"
          textAnchor="middle"
          fontSize="11.5"
          fontWeight="900"
          fill="#ffffff"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          BTN
        </text>
      </svg>
    ),
  },
  {
    id: "permata",
    label: "Permata",
    shortName: "PMT",
    group: "BANK",
    walletType: "BANK",
    primaryColor: "#008B45",
    secondaryColor: "#005A2B",
    textColor: "#ffffff",
    keywords: ["permata"],
    suggestedName: "PermataBank",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <polygon points="20,8 30,20 20,32 10,20" fill="none" stroke="#ffffff" strokeWidth="2.8" />
        <polygon points="20,14 25,20 20,26 15,20" fill="#A7F3D0" />
      </svg>
    ),
  },

  // ==================== BANK DIGITAL / NEOBANK ====================
  {
    id: "seabank",
    label: "SeaBank",
    shortName: "SEA",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#F97316",
    secondaryColor: "#EA580C",
    textColor: "#ffffff",
    keywords: ["seabank", "sea bank"],
    suggestedName: "SeaBank",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path
          d="M11 21c3-4 6-4 9 0s6 4 9 0"
          fill="none"
          stroke="#ffffff"
          strokeWidth="3.2"
          strokeLinecap="round"
        />
        <text
          x="20"
          y="31"
          textAnchor="middle"
          fontSize="6.8"
          fontWeight="800"
          fill="#ffffff"
          letterSpacing="0.2"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          SeaBank
        </text>
      </svg>
    ),
  },
  {
    id: "jago",
    label: "Bank Jago",
    shortName: "JAGO",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#F59E0B",
    secondaryColor: "#D97706",
    textColor: "#18181B",
    keywords: ["jago"],
    suggestedName: "Bank Jago",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <circle cx="20" cy="20" r="11" fill="#18181B" />
        <text
          x="20"
          y="23.5"
          textAnchor="middle"
          fontSize="8"
          fontWeight="900"
          fill="#FDC056"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          Jago
        </text>
      </svg>
    ),
  },
  {
    id: "blu",
    label: "blu by BCA",
    shortName: "BLU",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#00B4D8",
    secondaryColor: "#0077B6",
    textColor: "#ffffff",
    keywords: ["blu"],
    suggestedName: "blu by BCA",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <text
          x="20"
          y="25.5"
          textAnchor="middle"
          fontSize="13.5"
          fontWeight="900"
          fill="#ffffff"
          letterSpacing="-0.5"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          blu
        </text>
      </svg>
    ),
  },
  {
    id: "jenius",
    label: "Jenius",
    shortName: "JNS",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#00AEEF",
    secondaryColor: "#0284C7",
    textColor: "#ffffff",
    keywords: ["jenius", "btpn", "smbc"],
    suggestedName: "Jenius",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <circle cx="20" cy="20" r="10.5" fill="none" stroke="#ffffff" strokeWidth="2.6" />
        <circle cx="20" cy="20" r="4" fill="#ffffff" />
      </svg>
    ),
  },
  {
    id: "allo",
    label: "Allo Bank",
    shortName: "ALLO",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#FF5A00",
    secondaryColor: "#DC2626",
    textColor: "#ffffff",
    keywords: ["allo"],
    suggestedName: "Allo Bank",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <text
          x="20"
          y="25"
          textAnchor="middle"
          fontSize="11.5"
          fontWeight="900"
          fill="#ffffff"
          letterSpacing="-0.3"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          allo
        </text>
      </svg>
    ),
  },
  {
    id: "neobank",
    label: "Neobank",
    shortName: "NEO",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#FACC15",
    secondaryColor: "#EAB308",
    textColor: "#18181B",
    keywords: ["neobank", "neo ", "bnc"],
    suggestedName: "Neobank",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <text
          x="20"
          y="24.5"
          textAnchor="middle"
          fontSize="10.5"
          fontWeight="900"
          fill="#18181B"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          NEO
        </text>
      </svg>
    ),
  },
  {
    id: "superbank",
    label: "Superbank",
    shortName: "SPB",
    group: "DIGITAL",
    walletType: "BANK",
    primaryColor: "#10B981",
    secondaryColor: "#047857",
    textColor: "#ffffff",
    keywords: ["superbank", "super bank"],
    suggestedName: "Superbank",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path
          d="M22 9l-9 12h7l-2 10 9-12h-7l2-10z"
          fill="#FEF08A"
          stroke="#ffffff"
          strokeWidth="1"
          strokeLinejoin="round"
        />
      </svg>
    ),
  },

  // ==================== E-WALLET ====================
  {
    id: "dana",
    label: "DANA",
    shortName: "DANA",
    group: "EWALLET",
    walletType: "EWALLET",
    primaryColor: "#118EEA",
    secondaryColor: "#0069C0",
    textColor: "#ffffff",
    keywords: ["dana"],
    suggestedName: "DANA",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path
          d="M9 17.5c3.5-2.2 7.5-2.2 11 0s7.5 2.2 11 0v5.5c-3.5 2.2-7.5 2.2-11 0s-7.5-2.2-11 0v-5.5z"
          fill="#ffffff"
          opacity="0.95"
        />
      </svg>
    ),
  },
  {
    id: "ovo",
    label: "OVO",
    shortName: "OVO",
    group: "EWALLET",
    walletType: "EWALLET",
    primaryColor: "#4C2A85",
    secondaryColor: "#2E1065",
    textColor: "#ffffff",
    keywords: ["ovo"],
    suggestedName: "OVO",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <text
          x="20"
          y="25"
          textAnchor="middle"
          fontSize="11.5"
          fontWeight="900"
          fill="#ffffff"
          letterSpacing="0.4"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          OVO
        </text>
      </svg>
    ),
  },
  {
    id: "shopeepay",
    label: "ShopeePay",
    shortName: "SPay",
    group: "EWALLET",
    walletType: "EWALLET",
    primaryColor: "#EE4D2D",
    secondaryColor: "#C83216",
    textColor: "#ffffff",
    keywords: ["shopeepay", "shopee", "spay"],
    suggestedName: "ShopeePay",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <path
          d="M15 15c0-3 2.2-5.5 5-5.5s5 2.5 5 5.5"
          fill="none"
          stroke="#ffffff"
          strokeWidth="2.2"
        />
        <rect x="10" y="14.5" width="20" height="16.5" rx="3.5" fill="#ffffff" />
        <text
          x="20"
          y="27"
          textAnchor="middle"
          fontSize="11.5"
          fontWeight="900"
          fill="#EE4D2D"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          S
        </text>
      </svg>
    ),
  },
  {
    id: "gopay",
    label: "GoPay",
    shortName: "GPy",
    group: "EWALLET",
    walletType: "EWALLET",
    primaryColor: "#00AED6",
    secondaryColor: "#0284C7",
    textColor: "#ffffff",
    keywords: ["gopay", "gojek"],
    suggestedName: "GoPay",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <rect x="9" y="12" width="22" height="16" rx="4.5" fill="#ffffff" />
        <circle cx="24" cy="20" r="3" fill="#00AED6" />
        <rect x="13" y="18.5" width="6" height="3" rx="1.5" fill="#00AED6" />
      </svg>
    ),
  },
  {
    id: "linkaja",
    label: "LinkAja",
    shortName: "LINK",
    group: "EWALLET",
    walletType: "EWALLET",
    primaryColor: "#D90102",
    secondaryColor: "#991B1B",
    textColor: "#ffffff",
    keywords: ["linkaja", "link aja"],
    suggestedName: "LinkAja",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <text
          x="20"
          y="19"
          textAnchor="middle"
          fontSize="8.5"
          fontWeight="900"
          fill="#ffffff"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          Link
        </text>
        <text
          x="20"
          y="28.5"
          textAnchor="middle"
          fontSize="9"
          fontWeight="900"
          fill="#FEF08A"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          Aja!
        </text>
      </svg>
    ),
  },

  // ==================== TUNAI & TABUNGAN ====================
  {
    id: "cash",
    label: "Tunai / Cash",
    shortName: "Rp",
    group: "CASH",
    walletType: "CASH",
    primaryColor: "#059669",
    secondaryColor: "#047857",
    textColor: "#ffffff",
    keywords: ["tunai", "cash", "dompet", "uang"],
    suggestedName: "Tunai",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <rect
          x="7"
          y="12"
          width="26"
          height="16"
          rx="3"
          fill="none"
          stroke="#ffffff"
          strokeWidth="2.4"
        />
        <text
          x="20"
          y="24"
          textAnchor="middle"
          fontSize="10"
          fontWeight="900"
          fill="#ffffff"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          Rp
        </text>
      </svg>
    ),
  },
  {
    id: "savings",
    label: "Celengan",
    shortName: "TAB",
    group: "CASH",
    walletType: "CASH",
    primaryColor: "#D97706",
    secondaryColor: "#92400E",
    textColor: "#ffffff",
    keywords: ["celengan", "tabungan", "simpanan", "emas"],
    suggestedName: "Celengan",
    renderEmblem: () => (
      <svg viewBox="0 0 40 40" className="w-full h-full" aria-hidden="true">
        <circle cx="20" cy="21" r="9.5" fill="none" stroke="#FEF08A" strokeWidth="2.4" />
        <rect x="16" y="13.5" width="8" height="2.4" rx="1.2" fill="#FEF08A" />
        <text
          x="20"
          y="25.5"
          textAnchor="middle"
          fontSize="10"
          fontWeight="900"
          fill="#ffffff"
          fontFamily="Plus Jakarta Sans, system-ui, sans-serif"
        >
          +
        </text>
      </svg>
    ),
  },
];

export const WALLET_BRAND_MAP = new Map(WALLET_BRANDS.map((b) => [b.id, b]));

export const WALLET_GROUP_LABELS: Record<WalletBrandGroup, string> = {
  BANK: "Bank Konvensional & Syariah",
  DIGITAL: "Bank Digital",
  EWALLET: "E-Wallet",
  CASH: "Tunai & Celengan",
};

/**
 * Resolves the authentic Indonesian bank/e-wallet brand from saved `icon` key,
 * or smartly auto-detects it from the wallet's `name` (e.g. "Rekening BCA" -> BCA).
 */
export function resolveWalletBrand(wallet: {
  name: string;
  icon?: string;
  wallet_type?: string;
}): WalletBrand {
  if (wallet.icon) {
    const byId = WALLET_BRAND_MAP.get(wallet.icon.toLowerCase());
    if (byId) return byId;
  }

  const lower = wallet.name.toLowerCase();
  for (const brand of WALLET_BRANDS) {
    if (brand.keywords.some((kw) => lower.includes(kw))) {
      return brand;
    }
  }

  if (wallet.wallet_type === "EWALLET") {
    return WALLET_BRAND_MAP.get("dana")!;
  }
  if (wallet.wallet_type === "BANK") {
    return WALLET_BRAND_MAP.get("bca")!;
  }
  return WALLET_BRAND_MAP.get("cash")!;
}

export function WalletBrandBadge({
  brand,
  size = "md",
  className = "",
}: {
  brand: WalletBrand;
  size?: "xs" | "sm" | "md" | "lg";
  className?: string;
}) {
  const sizeClass =
    size === "xs"
      ? "w-6 h-6 rounded-lg"
      : size === "sm"
      ? "w-9 h-9 rounded-xl"
      : size === "lg"
      ? "w-12 h-12 rounded-2xl"
      : "w-11 h-11 rounded-2xl";

  return (
    <div
      className={`${sizeClass} relative overflow-hidden shrink-0 flex items-center justify-center shadow-[0_6px_14px_-4px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.32)] ring-1 ring-white/20 ${className}`}
      style={{
        background: `linear-gradient(135deg, ${brand.primaryColor} 0%, ${brand.secondaryColor} 100%)`,
      }}
      title={brand.label}
    >
      {/* Subtle glossy corner sheen */}
      <div
        className="pointer-events-none absolute -top-3 -right-3 w-8 h-8 rounded-full opacity-25"
        style={{ background: "#ffffff" }}
      />
      <div className="relative w-full h-full flex items-center justify-center">
        {brand.renderEmblem()}
      </div>
    </div>
  );
}
