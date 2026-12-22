import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

const isNativeTauriShell =
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || window.location.hostname === "tauri.localhost");

if ("serviceWorker" in navigator && import.meta.env.PROD) {
  window.addEventListener("load", () => {
    if (isNativeTauriShell) {
      // Service Worker Android mem-bypass WebViewClient.shouldInterceptRequest (OtaWebViewClient)
      // sehingga harus dilepas agar pembaruan OTA langsung aktif.
      navigator.serviceWorker
        .getRegistrations()
        .then((regs) => Promise.all(regs.map((r) => r.unregister())))
        .catch(() => {});
      if ("caches" in window) {
        window.caches
          .keys()
          .then((keys) => Promise.all(keys.map((k) => window.caches.delete(k))))
          .catch(() => {});
      }
      return;
    }
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  });
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
