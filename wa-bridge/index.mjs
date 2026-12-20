import makeWASocket, {
  DisconnectReason,
  downloadMediaMessage,
  fetchLatestBaileysVersion,
  useMultiFileAuthState,
} from "@whiskeysockets/baileys";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import pino from "pino";
import QRCode from "qrcode";
import qrcodeTerminal from "qrcode-terminal";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const AUTH_DIR =
  process.env.WA_AUTH_DIR || path.join(__dirname, "auth_session");
const BRIDGE_HOST = process.env.WA_BRIDGE_HOST || "127.0.0.1";
const BRIDGE_PORT = Number(process.env.WA_BRIDGE_PORT || 3001);
const RUST_API_URL = process.env.WOWOK_RUST_URL || "http://127.0.0.1:8080";
const BRIDGE_SECRET =
  process.env.WA_BRIDGE_SECRET || "wowok-local-wa-bridge-secret";
const DEFAULT_BOT_NUMBER = "6285922550014";
const JID_MAP_FILE = path.join(AUTH_DIR, "jid_map.json");

const logger = pino({ level: "silent" });

let sock = null;
let connectionStatus = "starting"; // starting | qr_ready | connected | reconnecting
let latestQrString = null;
let latestQrDataUrl = null;
let connectedBotJid = null;
let lastPairingCode = null;
let jidMap = {};

function loadJidMap() {
  try {
    if (fs.existsSync(JID_MAP_FILE)) {
      const parsed = JSON.parse(fs.readFileSync(JID_MAP_FILE, "utf8"));
      if (parsed && typeof parsed === "object") {
        jidMap = parsed;
      }
    }
  } catch (err) {
    console.warn("⚠️ Gagal memuat jid_map.json:", err?.message || err);
  }
}

function saveJidMapping(phone, jid) {
  if (!phone || !jid) return;
  if (jidMap[phone] === jid) return;
  jidMap[phone] = jid;
  try {
    fs.mkdirSync(AUTH_DIR, { recursive: true });
    fs.writeFileSync(JID_MAP_FILE, JSON.stringify(jidMap, null, 2), "utf8");
  } catch (err) {
    console.warn("⚠️ Gagal menyimpan jid_map.json:", err?.message || err);
  }
}

loadJidMap();

/**
 * Ekstrak teks dari berbagai tipe struktur pesan WhatsApp
 */
function extractMessageText(message) {
  if (!message) return "";
  return (
    message.conversation ||
    message.extendedTextMessage?.text ||
    message.imageMessage?.caption ||
    message.ephemeralMessage?.message?.conversation ||
    message.ephemeralMessage?.message?.extendedTextMessage?.text ||
    message.ephemeralMessage?.message?.imageMessage?.caption ||
    ""
  ).trim();
}

function getImageMessageNode(message) {
  if (!message) return null;
  if (message.imageMessage) return message.imageMessage;
  if (message.ephemeralMessage?.message?.imageMessage) {
    return message.ephemeralMessage.message.imageMessage;
  }
  return null;
}

/**
 * Ambil nomor telepon bersih dari JID WhatsApp (mendukung @s.whatsapp.net maupun @lid dengan senderPn)
 */
function extractSenderPhone(msg) {
  const remoteJid = msg.key?.remoteJid || "";
  // Abaikan grup, newsletter, broadcast/status
  if (
    remoteJid.endsWith("@g.us") ||
    remoteJid.endsWith("@broadcast") ||
    remoteJid.endsWith("@newsletter") ||
    remoteJid === "status@broadcast"
  ) {
    return null;
  }

  const candidate =
    msg.key?.senderPn ||
    (remoteJid.endsWith("@s.whatsapp.net") ? remoteJid : null) ||
    remoteJid;

  const numPart = candidate.split("@")[0].split(":")[0].replace(/\D/g, "");
  if (numPart.length < 9 || numPart.length > 16) return null;
  return numPart;
}

async function startWhatsAppBridge() {
  connectionStatus = "starting";
  const { state, saveCreds } = await useMultiFileAuthState(AUTH_DIR);
  const { version } = await fetchLatestBaileysVersion().catch(() => ({
    version: [2, 3000, 1017531287],
  }));

  sock = makeWASocket({
    version,
    logger,
    auth: state,
    printQRInTerminal: false,
    browser: ["Wowok Finance Bot", "Chrome", "1.0.0"],
    markOnlineOnConnect: false,
    syncFullHistory: false,
  });

  sock.ev.on("creds.update", saveCreds);

  sock.ev.on("connection.update", async (update) => {
    const { connection, lastDisconnect, qr } = update;

    if (qr) {
      latestQrString = qr;
      latestQrDataUrl = await QRCode.toDataURL(qr, { width: 320, margin: 2 });
      connectionStatus = "qr_ready";
      console.log("\n=======================================================");
      console.log("📱 SCAN QR WHATSAPP BOT WOWOK (Nomor 6285922550014)");
      console.log(`👉 Buka di browser: http://127.0.0.1:${BRIDGE_PORT}`);
      console.log("=======================================================\n");
      qrcodeTerminal.generate(qr, { small: true });
    }

    if (connection === "open") {
      connectionStatus = "connected";
      latestQrString = null;
      latestQrDataUrl = null;
      lastPairingCode = null;
      connectedBotJid = sock.user?.id || "Terhubung";
      console.log(
        `✅ [WOWOK WA BOT AKTIF] Terhubung sebagai: ${connectedBotJid}`
      );
    }

    if (connection === "close") {
      const statusCode = lastDisconnect?.error?.output?.statusCode;
      const loggedOut = statusCode === DisconnectReason.loggedOut;

      console.log(
        `⚠️ Koneksi WA terputus (code: ${statusCode}). LoggedOut=${loggedOut}`
      );

      if (loggedOut) {
        fs.rmSync(AUTH_DIR, { recursive: true, force: true });
        connectedBotJid = null;
      }

      connectionStatus = "reconnecting";
      setTimeout(() => startWhatsAppBridge(), 2500);
    }
  });

  sock.ev.on("messages.upsert", async ({ messages, type }) => {
    if (type !== "notify") return;

    for (const msg of messages) {
      try {
        if (!msg.message || msg.key.fromMe) continue;

        const senderPhone = extractSenderPhone(msg);
        if (!senderPhone) continue;

        const replyJid = msg.key.remoteJid;
        if (replyJid) {
          saveJidMapping(senderPhone, replyJid);
        }
        const pushName = msg.pushName || "Bosku";
        const text = extractMessageText(msg.message);
        const imgNode = getImageMessageNode(msg.message);

        let imageBase64 = null;
        let imageMime = null;

        if (imgNode) {
          // Unduh foto struk langsung ke Buffer RAM (TIDAK PERNAH disimpan ke file!)
          const buffer = await downloadMediaMessage(
            msg,
            "buffer",
            {},
            { logger, reuploadRequest: sock.updateMediaMessage }
          );
          imageBase64 = buffer.toString("base64");
          imageMime = imgNode.mimetype || "image/jpeg";
        }

        if (!text && !imageBase64) continue;

        console.log(
          `📩 [WA Masuk dari +${senderPhone} (${pushName})]: ${
            imageBase64 ? "[FOTO STRUK] " : ""
          }${text}`
        );

        const resp = await fetch(`${RUST_API_URL}/api/wa-bridge/incoming`, {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "x-wowok-bridge-secret": BRIDGE_SECRET,
          },
          body: JSON.stringify({
            from_phone: senderPhone,
            push_name: pushName,
            text,
            image_base64: imageBase64,
            image_mime: imageMime,
          }),
        });

        // Buang referensi gambar segera dari memori
        imageBase64 = null;

        const data = await resp.json().catch(() => null);
        if (data?.ok && data?.reply) {
          await sock.sendMessage(
            replyJid,
            { text: data.reply },
            { quoted: msg }
          );
          console.log(`📤 [Wowok Membalas ke +${senderPhone}]`);
        }
      } catch (err) {
        console.error("❌ Gagal memproses pesan WA:", err);
      }
    }
  });
}

// =========================================================================
// HTTP SERVER LOKAL: Panel Scan QR / Pairing Code + Endpoint Kirim OTP (/send)
// =========================================================================
function readJsonBody(req) {
  return new Promise((resolve, reject) => {
    let raw = "";
    req.on("data", (chunk) => (raw += chunk));
    req.on("end", () => {
      try {
        resolve(raw ? JSON.parse(raw) : {});
      } catch (e) {
        reject(e);
      }
    });
    req.on("error", reject);
  });
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url || "/", `http://127.0.0.1:${BRIDGE_PORT}`);

  if (req.method === "GET" && url.pathname === "/status") {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(
      JSON.stringify({
        ok: true,
        status: connectionStatus,
        bot_jid: connectedBotJid,
        qr_data_url: latestQrDataUrl,
        pairing_code: lastPairingCode,
      })
    );
    return;
  }

  if (req.method === "POST" && url.pathname === "/pair-code") {
    try {
      const body = await readJsonBody(req);
      const cleanPhone = String(body.phone || DEFAULT_BOT_NUMBER).replace(
        /\D/g,
        ""
      );
      if (!sock || connectionStatus === "connected") {
        res.writeHead(400, { "Content-Type": "application/json" });
        res.end(
          JSON.stringify({
            ok: false,
            error:
              connectionStatus === "connected"
                ? "Bot sudah terhubung!"
                : "Socket WA sedang bersiap, tunggu 2 detik lalu coba lagi.",
          })
        );
        return;
      }
      const code = await sock.requestPairingCode(cleanPhone);
      lastPairingCode = code?.match(/.{1,4}/g)?.join("-") || code;
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: true, pairing_code: lastPairingCode }));
    } catch (err) {
      res.writeHead(500, { "Content-Type": "application/json" });
      res.end(
        JSON.stringify({
          ok: false,
          error: err?.message || "Gagal meminta kode tautan",
        })
      );
    }
    return;
  }

  if (req.method === "POST" && url.pathname === "/reset") {
    try {
      if (sock) {
        await sock.logout().catch(() => {});
      }
      fs.rmSync(AUTH_DIR, { recursive: true, force: true });
      connectedBotJid = null;
      lastPairingCode = null;
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: true }));
    } catch (err) {
      res.writeHead(500, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: false, error: String(err) }));
    }
    return;
  }

  // Dipanggil oleh Server Rust untuk mengirim OTP Login Website ke WA Pengguna
  if (req.method === "POST" && url.pathname === "/send") {
    const secret = req.headers["x-wowok-bridge-secret"];
    if (secret !== BRIDGE_SECRET) {
      res.writeHead(401, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: false, error: "Unauthorized" }));
      return;
    }

    if (!sock || connectionStatus !== "connected") {
      res.writeHead(503, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: false, error: "WA Bot belum tertaut" }));
      return;
    }

    try {
      const body = await readJsonBody(req);
      const cleanTo = String(body.to || "").replace(/\D/g, "");
      const text = String(body.text || "");
      console.log(`📤 [OTP/Send] Mengirim pesan ke +${cleanTo}...`);

      let cachedJid = jidMap[cleanTo] || null;
      let waInfo = null;
      try {
        const lookup = await sock.onWhatsApp(cleanTo);
        waInfo = Array.isArray(lookup) && lookup.length > 0 ? lookup[0] : null;
        console.log(
          `🔎 [OTP/Send] onWhatsApp(+${cleanTo}):`,
          JSON.stringify(waInfo || null),
          `| cachedJid=${cachedJid}`
        );
      } catch (lookupErr) {
        console.warn(
          `⚠️ [OTP/Send] onWhatsApp(+${cleanTo}) gagal:`,
          lookupErr?.message || lookupErr
        );
      }

      const fallbackJid = waInfo?.jid || `${cleanTo}@s.whatsapp.net`;
      const primaryJid = cachedJid || waInfo?.lid || fallbackJid;
      let usedJid = primaryJid;
      let sent = null;

      try {
        sent = await sock.sendMessage(primaryJid, { text });
      } catch (firstErr) {
        console.warn(
          `⚠️ [OTP/Send] Gagal kirim ke ${primaryJid}:`,
          firstErr?.message || firstErr
        );
        if (fallbackJid !== primaryJid) {
          usedJid = fallbackJid;
          console.log(`🔁 [OTP/Send] Mencoba ulang kirim ke ${fallbackJid}...`);
          sent = await sock.sendMessage(fallbackJid, { text });
        } else {
          throw firstErr;
        }
      }

      saveJidMapping(cleanTo, usedJid);
      console.log(
        `✅ [OTP/Send] Terkirim ke ${usedJid} (msgId=${sent?.key?.id || "-"})`
      );
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(
        JSON.stringify({
          ok: true,
          jid: usedJid,
          message_id: sent?.key?.id || null,
        })
      );
    } catch (err) {
      console.error("❌ [OTP/Send] Error kirim pesan:", err?.message || err);
      res.writeHead(500, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: false, error: String(err) }));
    }
    return;
  }

  // Halaman UI Panel Tautkan Nomor Bot Wowok
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end(`<!doctype html>
<html lang="id">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>Panel Tautkan WhatsApp Bot Wowok</title>
  <style>
    body { font-family: system-ui, -apple-system, sans-serif; background: #f5f5f4; color: #1c1917; margin: 0; padding: 24px; display: flex; justify-content: center; }
    .card { background: #fff; border: 1px solid #e7e5e4; border-radius: 16px; max-width: 500px; width: 100%; padding: 28px; box-shadow: 0 1px 3px rgba(0,0,0,0.05); }
    h1 { margin: 0 0 6px; font-size: 20px; color: #0f766e; }
    p { margin: 0 0 16px; font-size: 14px; color: #57534e; line-height: 1.5; }
    .badge { display: inline-block; padding: 5px 12px; border-radius: 999px; font-size: 12px; font-weight: 700; margin-bottom: 16px; }
    .badge-ok { background: #d1fae5; color: #065f46; }
    .badge-wait { background: #fef3c7; color: #92400e; }
    .qr-box { border: 2px dashed #d6d3d1; border-radius: 14px; padding: 16px; text-align: center; background: #fafaf9; min-height: 240px; display: flex; flex-direction: column; align-items: center; justify-content: center; }
    .qr-box img { width: 260px; height: 260px; border-radius: 8px; }
    .divider { margin: 20px 0; border-top: 1px solid #e7e5e4; position: relative; text-align: center; }
    .divider span { background: #fff; padding: 0 10px; position: relative; top: -10px; font-size: 12px; color: #78716c; }
    .row { display: flex; gap: 8px; }
    input { flex: 1; padding: 10px 12px; border: 1px solid #d6d3d1; border-radius: 10px; font-size: 14px; }
    button { padding: 10px 16px; border: none; border-radius: 10px; background: #0f766e; color: #fff; font-weight: 600; font-size: 14px; cursor: pointer; }
    button:hover { background: #115e59; }
    .btn-danger { background: #fee2e2; color: #991b1b; margin-top: 14px; width: 100%; }
    .btn-danger:hover { background: #fecaca; }
    .pair-result { margin-top: 12px; padding: 14px; border-radius: 10px; background: #f0fdfa; border: 1px solid #99f6e4; text-align: center; font-family: monospace; font-size: 24px; font-weight: 800; letter-spacing: 3px; color: #0f766e; display: none; }
    .steps { background: #fafaf9; border: 1px solid #e7e5e4; border-radius: 12px; padding: 14px 16px; font-size: 13px; color: #44403c; margin-bottom: 18px; }
    .steps ol { margin: 6px 0 0; padding-left: 18px; }
    .steps li { margin-bottom: 5px; }
  </style>
</head>
<body>
  <div class="card">
    <h1>🤖 Panel WhatsApp Bot Wowok</h1>
    <p>Tautkan nomor kartu khusus bot kamu (<strong>6285922550014</strong>) tanpa perlu akun Meta Developer!</p>

    <div id="statusBadge" class="badge badge-wait">Memuat status...</div>

    <div class="steps">
      <strong>Langkah cepat (cuma sekali aja):</strong>
      <ol>
        <li>Pasang & daftarkan nomor kartu baru <strong>0859-2255-0014</strong> di aplikasi <strong>WhatsApp Business</strong> (atau fitur <em>Tambah Akun</em> di WA HP-mu), beri nama profil <strong>Wowok</strong>.</li>
        <li>Di akun WA nomor baru itu, buka <strong>Titik Tiga (⋮) &rarr; Perangkat Tertaut &rarr; Tautkan Perangkat</strong>.</li>
        <li>Scan QR di bawah <strong>ATAU</strong> pakai 8-digit Kode Tautan Nomor Telepon!</li>
      </ol>
    </div>

    <div id="qrContainer" class="qr-box">
      <span id="qrPlaceholder">Menyiapkan QR Code WhatsApp...</span>
      <img id="qrImg" style="display:none;" alt="QR Code WhatsApp Wowok" />
    </div>

    <div id="pairSection">
      <div class="divider"><span>ATAU TAUTKAN PAKAI NOMOR TELEPON</span></div>
      <div class="row">
        <input id="botPhone" type="text" value="${DEFAULT_BOT_NUMBER}" placeholder="6285922550014" />
        <button onclick="requestPairCode()">Minta Kode 8-Digit</button>
      </div>
      <div id="pairBox" class="pair-result"></div>
    </div>

    <button class="btn-danger" onclick="resetSession()">Putuskan / Ganti Nomor Bot</button>
  </div>

  <script>
    async function pollStatus() {
      try {
        const res = await fetch('/status');
        const data = await res.json();
        const badge = document.getElementById('statusBadge');
        const qrImg = document.getElementById('qrImg');
        const qrPlaceholder = document.getElementById('qrPlaceholder');
        const pairSection = document.getElementById('pairSection');

        if (data.status === 'connected') {
          badge.className = 'badge badge-ok';
          badge.textContent = '✅ BOT WOWOK AKTIF (' + (data.bot_jid || '') + ')';
          qrImg.style.display = 'none';
          qrPlaceholder.style.display = 'block';
          qrPlaceholder.innerHTML = '🎉 <strong>Bot Wowok sudah tersambung!</strong><br/><br/>Sekarang langsung buka WA pribadimu lalu chat ke nomor <strong>0859-2255-0014</strong> untuk catat pengeluaran atau pemasukan kamu.';
          pairSection.style.display = 'none';
        } else if (data.qr_data_url) {
          badge.className = 'badge badge-wait';
          badge.textContent = '⏳ Menunggu Scan QR / Kode Tautan';
          qrImg.src = data.qr_data_url;
          qrImg.style.display = 'block';
          qrPlaceholder.style.display = 'none';
          pairSection.style.display = 'block';
        } else {
          badge.className = 'badge badge-wait';
          badge.textContent = '🔄 Menghubungkan ke server WhatsApp...';
          qrImg.style.display = 'none';
          qrPlaceholder.style.display = 'block';
          qrPlaceholder.textContent = 'Menyiapkan sesi WhatsApp...';
        }
      } catch (e) {}
    }

    async function requestPairCode() {
      const phone = document.getElementById('botPhone').value;
      const box = document.getElementById('pairBox');
      box.style.display = 'block';
      box.textContent = 'Meminta kode...';
      const res = await fetch('/pair-code', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ phone })
      });
      const data = await res.json();
      if (data.ok) {
        box.textContent = data.pairing_code;
      } else {
        box.style.fontSize = '13px';
        box.style.letterSpacing = 'normal';
        box.textContent = data.error || 'Gagal meminta kode';
      }
    }

    async function resetSession() {
      if (!confirm('Yakin mau reset sesi tautan nomor bot Wowok?')) return;
      await fetch('/reset', { method: 'POST' });
      location.reload();
    }

    pollStatus();
    setInterval(pollStatus, 2500);
  </script>
</body>
</html>`);
});

server.listen(BRIDGE_PORT, BRIDGE_HOST, () => {
  console.log(
    `🌐 Panel Tautkan WhatsApp Bot Wowok berjalan di http://${BRIDGE_HOST}:${BRIDGE_PORT}`
  );
  startWhatsAppBridge();
});
