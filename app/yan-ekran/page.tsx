"use client";

import { useEffect, useState } from "react";
import "../analysis.css";
import "../tactics.css";
import { COMPANION_URL } from "../lib/config";
import type { TacticalMap } from "../lib/types";
import { SquadLiveBoard, type LiveClock, type LivePlan, type StrategyChoice } from "../components/SquadLiveBoard";

type Session = {
  active: boolean;
  connected: boolean;
  side: string;
  round: number;
  score: { CT: number; T: number };
  statusMessage?: string;
  currentPlan: LivePlan | null;
  clock?: LiveClock | null;
  self?: { x: number; y: number; alive?: boolean } | null;
  strategyChoices?: StrategyChoice[];
};
type Squad = { id: string; name: string; map: string; report: { map: string; mapLabel: string; tactical?: TacticalMap } | null };

// Oyun oynarken ikinci monitörde açık kalan sade canlı plan penceresi.
export default function SecondScreenPage() {
  const [squadId, setSquadId] = useState("");
  const [session, setSession] = useState<Session | null>(null);
  const [squad, setSquad] = useState<Squad | null>(null);
  const [error, setError] = useState("");
  const [discordReady, setDiscordReady] = useState(false);

  useEffect(() => {
    const id = new URLSearchParams(window.location.search).get("squad") || "";
    const timer = window.setTimeout(() => {
      setSquadId(id);
      if (!id) setError("Takım seçilmedi. Takım Koçu > Canlı round ekranından 'Ayrı pencerede aç' ile başlat.");
    }, 0);
    return () => window.clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (!squadId) return;
    let cancelled = false;
    const base = `${COMPANION_URL}/squads/${encodeURIComponent(squadId)}/live`;
    const poll = async () => {
      try {
        let response = await fetch(base, { cache: "no-store" });
        if (response.status === 404) response = await fetch(`${base}/start`, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" });
        const payload = await response.json() as { session?: Session; squad?: Squad; error?: string; discord?: { ready?: boolean } };
        if (cancelled) return;
        if (!response.ok) throw new Error(payload.error || "Canlı plan okunamadı.");
        if (payload.session) setSession(payload.session);
        if (payload.squad) setSquad(payload.squad);
        if (payload.discord) setDiscordReady(Boolean(payload.discord.ready));
        setError("");
      } catch (pollError) {
        if (!cancelled) setError(pollError instanceof Error ? pollError.message : "Yerel servis yanıt vermedi.");
      }
    };
    void poll();
    const timer = window.setInterval(() => { void poll(); }, 1000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [squadId]);

  // Bu round oynanacak taktiği seçer; onayda görselli plan Discord'a gider.
  async function pickStrategy(strategyId: string, { sendDiscord, confirm }: { sendDiscord: boolean; confirm: boolean }) {
    const response = await fetch(`${COMPANION_URL}/squads/${encodeURIComponent(squadId)}/live/strategy`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ strategyId, sendDiscord, confirm }),
    }).catch(() => null);
    const payload = response ? await response.json().catch(() => null) as { session?: Session; error?: string; discordError?: string } | null : null;
    if (payload?.session) setSession(payload.session);
    setError(payload?.error || payload?.discordError || (response ? "" : "Yerel servis yanıt vermedi."));
  }

  async function feedback(outcome: "success" | "failed") {
    if (!squadId) return;
    const response = await fetch(`${COMPANION_URL}/squads/${encodeURIComponent(squadId)}/live/feedback`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ outcome, reason: outcome === "success" ? "Yan ekrandan: plan başarılı." : "Yan ekrandan: rota işlemedi." }),
    }).catch(() => null);
    const payload = response ? await response.json().catch(() => null) as { session?: Session } | null : null;
    if (payload?.session) setSession(payload.session);
  }

  const map = squad?.report?.map || squad?.map || "";
  return (
    <main className="second-screen">
      <header className="second-screen-bar">
        <span className={session?.connected ? "connected" : ""} />
        <b>{squad?.report?.mapLabel || map || "TRACER"}</b>
        <em>{session?.side || "?"} · R{session?.currentPlan?.round || session?.round || 1}</em>
        <strong>CT {session?.score?.CT ?? 0} : {session?.score?.T ?? 0} T</strong>
      </header>
      {error && <p className="second-screen-error">{error}</p>}
      {session?.statusMessage && <p className="second-screen-error">{session.statusMessage}</p>}
      {map && <SquadLiveBoard map={map} plan={session?.currentPlan || null} clock={session?.clock} self={session?.self} holds={squad?.report?.tactical?.holds} choices={session?.strategyChoices} discordReady={discordReady} onPick={pickStrategy} />}
      <footer className="second-screen-actions">
        <button className="success" onClick={() => void feedback("success")}>Plan işledi</button>
        <button className="failed" onClick={() => void feedback("failed")}>Rota işlemedi</button>
      </footer>
    </main>
  );
}
