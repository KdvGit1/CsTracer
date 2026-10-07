"use client";

import { useCallback, useEffect, useState } from "react";
import { COMPANION_URL } from "../lib/config";

type Installer = { running: boolean; message: string; error: string; finishedAt: number; available: boolean; modelPercent: number | null };
type CoachStatus = { available?: boolean; modelFound?: boolean; binaryFound?: boolean; desktop?: boolean; installer?: Installer };

// Model ve llama.cpp dosyaları yoksa tek tıkla indirme kartı. Dosyalar hazırsa görünmez.
export function AiInstallCard({ onReady }: { onReady?: () => void }) {
  const [status, setStatus] = useState<CoachStatus | null>(null);
  const [error, setError] = useState("");

  const refresh = useCallback(async () => {
    try {
      const response = await fetch(`${COMPANION_URL}/coach/status`, { cache: "no-store" });
      setStatus(await response.json() as CoachStatus);
    } catch {
      setError("Yerel servis yanıt vermedi.");
    }
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => { void refresh(); }, 0);
    return () => window.clearTimeout(timer);
  }, [refresh]);

  const running = Boolean(status?.installer?.running);
  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => {
      void fetch(`${COMPANION_URL}/coach/status`, { cache: "no-store" })
        .then((response) => response.json() as Promise<CoachStatus>)
        .then((next) => {
          setStatus(next);
          if (!next.installer?.running && next.available) onReady?.();
        })
        .catch(() => { /* bir sonraki yoklamada tekrar denenir */ });
    }, 1500);
    return () => window.clearInterval(timer);
  }, [running, onReady]);

  async function install() {
    setError("");
    try {
      const response = await fetch(`${COMPANION_URL}/coach/install`, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" });
      const payload = await response.json() as { installer?: Installer; error?: string };
      if (!response.ok) throw new Error(payload.error || "Kurulum başlatılamadı.");
      setStatus((current) => ({ ...(current || {}), installer: payload.installer }));
    } catch (installError) {
      setError(installError instanceof Error ? installError.message : "Kurulum başlatılamadı.");
    }
  }

  if (!status || status.available || !status.installer?.available) return null;
  const installer = status.installer;
  const percent = installer.modelPercent;
  return (
    <div className="ai-install-card">
      <div>
        <b>Yerel koç dosyaları henüz yok</b>
        <p>Koç modeli (Qwen3 1.7B) ve llama.cpp motoru resmî kaynaklarından bir kez indirilir (yaklaşık 2,4 GB, NVIDIA kartın varsa GPU desteğiyle). Güncellemelerde yeniden indirilmez.</p>
        {running && <p className="ai-install-progress">{installer.message}{percent !== null ? ` · %${percent}` : ""}</p>}
        {running && percent !== null && <i className="ai-install-bar"><em style={{ width: `${percent}%` }} /></i>}
        {(installer.error || error) && <p className="ai-install-error">{installer.error || error}</p>}
      </div>
      <button className="upload-button" disabled={running} onClick={() => void install()}>{running ? "İndiriliyor…" : installer.error ? "Tekrar dene" : "Yerel koçu indir"}</button>
    </div>
  );
}
