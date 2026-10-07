"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { COMPANION_URL } from "../lib/config";

type QrState = {
  status: "idle" | "starting" | "waiting" | "scanned" | "finishing" | "success" | "expired" | "error";
  message: string;
  qrDataUrl: string;
  expiresAt: number;
  steamId: string;
  accountName: string;
};

async function qrRequest(path: string, method: "GET" | "POST" = "GET"): Promise<QrState> {
  const response = await fetch(`${COMPANION_URL}${path}`, {
    method,
    cache: "no-store",
    headers: method === "POST" ? { "Content-Type": "application/json" } : undefined,
    body: method === "POST" ? "{}" : undefined,
  });
  const payload = await response.json() as { qr?: QrState; error?: string };
  if (!response.ok || !payload.qr) throw new Error(payload.error || "Yerel servis yanıt vermedi.");
  return payload.qr;
}

// Steam mobil uygulamasıyla QR okutarak tek adımda bağlanma.
export function SteamQrConnect({ onConnected, autoStart = true }: { onConnected?: (state: QrState) => void; autoStart?: boolean }) {
  const [qr, setQr] = useState<QrState | null>(null);
  const [error, setError] = useState("");
  const connectedRef = useRef(false);

  const start = useCallback(async () => {
    setError("");
    connectedRef.current = false;
    try {
      setQr(await qrRequest("/steam/qr/start", "POST"));
    } catch (startError) {
      setError(startError instanceof Error ? startError.message : "QR kodu alınamadı.");
    }
  }, []);

  useEffect(() => {
    if (!autoStart) return;
    const timer = window.setTimeout(() => { void start(); }, 0);
    return () => {
      window.clearTimeout(timer);
      void qrRequest("/steam/qr/cancel", "POST").catch(() => {});
    };
  }, [autoStart, start]);

  const active = qr?.status === "starting" || qr?.status === "waiting" || qr?.status === "scanned" || qr?.status === "finishing";
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => {
      void qrRequest("/steam/qr").then((next) => {
        setQr(next);
        if (next.status === "success" && !connectedRef.current) {
          connectedRef.current = true;
          onConnected?.(next);
        }
      }).catch(() => { /* geçici servis gecikmesi; sonraki yoklamada tekrar denenir */ });
    }, 1200);
    return () => window.clearInterval(timer);
  }, [active, onConnected]);

  const status = qr?.status || "idle";
  return (
    <div className={`steam-qr-connect ${status}`}>
      <div className="steam-qr-code">
        {qr?.qrDataUrl
          // QR yerel servisin ürettiği data URL'dir; görüntü optimizasyonu gerekmez.
          // eslint-disable-next-line @next/next/no-img-element
          ? <img src={qr.qrDataUrl} alt="Steam giriş QR kodu" width={220} height={220} />
          : <div className="steam-qr-placeholder">{status === "success" ? "✓" : status === "starting" || status === "finishing" ? "…" : "QR"}</div>}
        {status === "scanned" && <span className="steam-qr-badge">Okundu</span>}
      </div>
      <div className="steam-qr-copy">
        <h4>{status === "success" ? "Steam hesabın bağlandı" : "Steam uygulamasıyla QR okut"}</h4>
        {status !== "success" && (
          <ol>
            <li>Telefonunda <b>Steam</b> uygulamasını aç.</li>
            <li>Alttaki <b>kalkan (Steam Guard)</b> simgesine dokun.</li>
            <li><b>QR kodu tara</b> deyip bu kodu okut ve girişi onayla.</li>
          </ol>
        )}
        <p className="steam-qr-message">{error || qr?.message || "QR kodu hazırlanıyor…"}</p>
        {(status === "expired" || status === "error" || error || (!autoStart && status === "idle")) && (
          <button type="button" className="primary-btn" onClick={() => void start()}>{status === "idle" ? "QR kodu göster" : "Yeni QR kodu oluştur"}</button>
        )}
        <small>Şifren TRACER&apos;a girilmez. Oturum anahtarı yalnız bu bilgisayarda, Windows hesabına bağlı şifreyle saklanır ve çerezler süresi dolmadan otomatik yenilenir.</small>
      </div>
    </div>
  );
}
