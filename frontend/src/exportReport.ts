import { formatRupiah } from "./offlineDb";
import type { Category, Transaction, Wallet } from "./types";

export function exportTransactionsToCsv(
  transactions: Transaction[],
  wallets: Wallet[],
  categories: Category[]
) {
  const walletMap = new Map(wallets.map((w) => [w.id, w.name]));
  const catMap = new Map(categories.map((c) => [c.id, c.name]));

  const headers = [
    "Tanggal",
    "Jenis",
    "Deskripsi",
    "Kategori",
    "Dompet Asal",
    "Dompet Tujuan",
    "Nominal (Rp)",
    "Sumber Input",
  ];

  const escapeCsv = (val: string | number) => {
    const str = String(val ?? "");
    if (str.includes(",") || str.includes('"') || str.includes("\n")) {
      return `"${str.replace(/"/g, '""')}"`;
    }
    return str;
  };

  const rows = transactions.map((t) => {
    const jenis =
      t.tx_type === "INCOME"
        ? "Pemasukan"
        : t.tx_type === "TRANSFER"
        ? "Pindah Saldo"
        : "Pengeluaran";
    const kat =
      t.tx_type === "TRANSFER"
        ? "Transfer"
        : (t.category_id && catMap.get(t.category_id)) || "Lainnya";
    const srcWallet = walletMap.get(t.wallet_id) || "-";
    const dstWallet = (t.target_wallet_id && walletMap.get(t.target_wallet_id)) || "-";

    return [
      t.tx_date.slice(0, 10),
      jenis,
      t.description || "-",
      kat,
      srcWallet,
      dstWallet,
      t.amount,
      t.source,
    ]
      .map(escapeCsv)
      .join(",");
  });

  // BOM UTF-8 supaya langsung rapi saat dibuka di Microsoft Excel Indonesia
  const csvContent = "\uFEFF" + [headers.join(","), ...rows].join("\r\n");
  const blob = new Blob([csvContent], { type: "text/csv;charset=utf-8;" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = `laporan-keuangan-wowok-${new Date().toISOString().slice(0, 10)}.csv`;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  URL.revokeObjectURL(url);
}

export function exportTransactionsToPrintablePdf(
  userName: string,
  transactions: Transaction[],
  wallets: Wallet[],
  categories: Category[]
) {
  const walletMap = new Map(wallets.map((w) => [w.id, w.name]));
  const catMap = new Map(categories.map((c) => [c.id, c.name]));

  const totalBalance = wallets.reduce((acc, w) => acc + w.balance, 0);
  const totalIncome = transactions
    .filter((t) => t.tx_type === "INCOME")
    .reduce((acc, t) => acc + t.amount, 0);
  const totalExpense = transactions
    .filter((t) => t.tx_type === "EXPENSE")
    .reduce((acc, t) => acc + t.amount, 0);

  const rowsHtml = transactions
    .map((t) => {
      const jenis =
        t.tx_type === "INCOME"
          ? "Pemasukan"
          : t.tx_type === "TRANSFER"
          ? "Pindah Saldo"
          : "Pengeluaran";
      const kat =
        t.tx_type === "TRANSFER"
          ? "Transfer"
          : (t.category_id && catMap.get(t.category_id)) || "Lainnya";
      const walletInfo =
        t.tx_type === "TRANSFER"
          ? `${walletMap.get(t.wallet_id) || "-"} &rarr; ${
              (t.target_wallet_id && walletMap.get(t.target_wallet_id)) || "-"
            }`
          : walletMap.get(t.wallet_id) || "-";
      const sign = t.tx_type === "INCOME" ? "+" : t.tx_type === "EXPENSE" ? "-" : "";

      return `<tr>
        <td>${t.tx_date.slice(0, 10)}</td>
        <td>${jenis}</td>
        <td>${t.description || "-"}</td>
        <td>${kat}</td>
        <td>${walletInfo}</td>
        <td style="text-align:right;font-weight:600;">${sign}${formatRupiah(t.amount)}</td>
      </tr>`;
    })
    .join("");

  const win = window.open("", "_blank");
  if (!win) return;

  win.document.write(`<!doctype html>
<html lang="id">
<head>
  <meta charset="UTF-8" />
  <title>Laporan Keuangan Wowok - ${userName}</title>
  <style>
    body { font-family: system-ui, -apple-system, sans-serif; color: #1c1917; padding: 32px; }
    h1 { margin: 0 0 4px 0; font-size: 22px; color: #0f766e; }
    .meta { color: #57534e; font-size: 13px; margin-bottom: 20px; }
    .summary { display: flex; gap: 16px; margin-bottom: 24px; }
    .box { border: 1px solid #d6d3d1; border-radius: 8px; padding: 12px 16px; flex: 1; }
    .box-label { font-size: 12px; color: #57534e; }
    .box-val { font-size: 18px; font-weight: 700; margin-top: 4px; }
    table { width: 100%; border-collapse: collapse; font-size: 13px; }
    th, td { border-bottom: 1px solid #e7e5e4; padding: 8px 10px; text-align: left; }
    th { background: #f5f5f4; font-weight: 600; }
  </style>
</head>
<body>
  <h1>Laporan Buku Besar Wowok</h1>
  <div class="meta">Pemilik Dompet: <strong>${userName}</strong> &bull; Dicetak pada: ${new Date().toLocaleString("id-ID")}</div>
  <div class="summary">
    <div class="box"><div class="box-label">Total Saldo Semua Dompet</div><div class="box-val">${formatRupiah(totalBalance)}</div></div>
    <div class="box"><div class="box-label">Total Pemasukan Terfilter</div><div class="box-val" style="color:#047857;">+${formatRupiah(totalIncome)}</div></div>
    <div class="box"><div class="box-label">Total Pengeluaran Terfilter</div><div class="box-val" style="color:#b91c1c;">-${formatRupiah(totalExpense)}</div></div>
  </div>
  <table>
    <thead>
      <tr><th>Tanggal</th><th>Jenis</th><th>Keterangan</th><th>Kategori</th><th>Dompet</th><th style="text-align:right;">Nominal</th></tr>
    </thead>
    <tbody>${rowsHtml}</tbody>
  </table>
  <script>window.onload = () => { window.print(); };</script>
</body>
</html>`);
  win.document.close();
}
