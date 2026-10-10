"use client";

import { useEffect, useState } from "react";
import type { TacticalHold, TacticalPhase } from "../lib/types";
import { TacticalRadar } from "./TacticalRadar";

const ROUND_SECONDS = 115;

export type LiveClock = { phase: string; endsIn: number | null; bomb?: string; at: number };
export type LivePlan = {
  id: string;
  side: "CT" | "T";
  title: string;
  lane: string;
  goal: string;
  round: number;
  buyState: string;
  adaptation: string;
  tasks: Array<{ role: string; playerName: string; text: string }>;
  phases?: TacticalPhase[];
  // Onaylanabilir T taktiği: oyuncu rotaları ve utility noktaları.
  strategyId?: string;
  confirmed?: boolean;
  playerPaths?: Array<{ name: string; color: string; points: Array<{ x: number; y: number }> }>;
  utility?: Array<{ kind: string; x: number; y: number; label: string; thrower: string; time: number }>;
};

export type StrategyChoice = { id: string; title: string; site: string; summary: string; winRate: number | null; samples: number };

export type RoundClockState = { elapsed: number | null; label: string; bombPlanted: boolean };

export function readRoundClock(clock: LiveClock | null | undefined, now: number): RoundClockState {
  if (!clock || clock.endsIn === null || !Number.isFinite(clock.endsIn)) return { elapsed: null, label: "Round saati bekleniyor", bombPlanted: false };
  const remaining = Math.max(0, clock.endsIn - Math.max(0, now - clock.at) / 1000);
  const seconds = Math.ceil(remaining);
  const clockText = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  if (clock.phase === "freezetime") return { elapsed: 0, label: `Freeze · ${clockText}`, bombPlanted: false };
  if (clock.phase === "bomb" || clock.bomb === "planted") return { elapsed: null, label: `Bomba kurulu · ${clockText}`, bombPlanted: true };
  if (clock.phase === "over") return { elapsed: null, label: "Round bitti", bombPlanted: false };
  if (clock.phase === "live") return { elapsed: Math.max(0, ROUND_SECONDS - remaining), label: clockText, bombPlanted: false };
  return { elapsed: null, label: clock.phase || "Bekleniyor", bombPlanted: false };
}

export function activePhaseIndex(phases: TacticalPhase[] | undefined, state: RoundClockState): number {
  if (!phases?.length) return -1;
  if (state.bombPlanted) return Math.max(0, phases.findIndex((phase) => phase.id === "plant"));
  if (state.elapsed === null) return -1;
  const index = phases.findIndex((phase) => state.elapsed! >= phase.window[0] && state.elapsed! < phase.window[1]);
  return index >= 0 ? index : phases.length - 1;
}

export function SquadLiveBoard({
  map,
  plan,
  clock,
  self,
  holds,
  choices = [],
  discordReady = false,
  onPick,
}: {
  map: string;
  plan: LivePlan | null;
  clock?: LiveClock | null;
  self?: { x: number; y: number; alive?: boolean } | null;
  holds?: TacticalHold[];
  choices?: StrategyChoice[];
  discordReady?: boolean;
  onPick?: (strategyId: string, options: { sendDiscord: boolean; confirm: boolean }) => Promise<void> | void;
}) {
  const [picking, setPicking] = useState("");
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, []);
  const clockState = readRoundClock(clock, now);
  const phases = plan?.phases || [];
  const active = activePhaseIndex(phases, clockState);
  const current = active >= 0 ? phases[active] : null;

  return (
    <div className="squad-live-board">
      <div className="live-board-radar">
        <TacticalRadar mapName={map} holds={plan?.side === "T" && !plan.playerPaths ? holds : []} phases={phases} activePhase={active} self={self} showHolds={plan?.side === "T" && !plan.playerPaths} playerPaths={plan?.playerPaths} utility={plan?.utility} />
        <div className="live-board-clock"><span>{clockState.label}</span>{current && <b>{current.label}</b>}</div>
      </div>
      <div className="live-board-steps">
        {!plan && <p className="live-board-empty">CS2 bağlantısı ve round başlangıcı bekleniyor. GSI&apos;yi Canlı Koç ekranından kurduktan sonra plan otomatik gelir.</p>}
        {plan && <header><span>{plan.side} · R{plan.round} · {plan.buyState}{plan.strategyId ? (plan.confirmed ? " · ONAYLANDI" : " · ÖNERİ") : ""}</span><h2>{plan.title}</h2><p>{plan.goal}</p></header>}
        {plan?.side === "T" && choices.length > 0 && onPick && (
          <div className="round-strategy-picker">
            <div className="round-strategy-choices">
              {choices.map((choice, index) => (
                <button key={choice.id} className={choice.id === plan.strategyId ? "selected" : ""} disabled={Boolean(picking)} onClick={async () => { setPicking(choice.id); try { await onPick(choice.id, { sendDiscord: false, confirm: false }); } finally { setPicking(""); } }}>
                  <span>{index === 0 ? "ÖNERİLEN" : "ALTERNATİF"}</span>
                  <b>{choice.title}</b>
                  <small>%{choice.winRate ?? "—"} · {choice.samples} giriş</small>
                </button>
              ))}
            </div>
            <button className="round-strategy-confirm" disabled={Boolean(picking) || !plan.strategyId} onClick={async () => { setPicking("confirm"); try { await onPick(plan.strategyId || "", { sendDiscord: discordReady, confirm: true }); } finally { setPicking(""); } }}>
              {picking === "confirm" ? "Gönderiliyor…" : discordReady ? (plan.confirmed ? "Tekrar Discord'a gönder" : "Onayla ve Discord'a gönder") : (plan.confirmed ? "Onaylandı" : "Onayla")}
            </button>
          </div>
        )}
        {plan && phases.length > 0 && (
          <ol className="phase-stepper">
            {phases.map((phase, index) => (
              <li key={phase.id} className={index === active ? "active" : active >= 0 && index < active ? "done" : ""}>
                <div className="phase-head"><span>{index + 1}</span><b>{phase.label}</b><small>{phase.window[0]}–{phase.window[1]} sn</small></div>
                <p>{phase.text}</p>
                {phase.assignments.length > 0 && (index === active || active < 0) && (
                  <ul>{phase.assignments.map((item, assignmentIndex) => <li key={`${item.playerName}-${assignmentIndex}`}><b>{item.playerName}</b>{item.text}</li>)}</ul>
                )}
              </li>
            ))}
          </ol>
        )}
        {plan && phases.length === 0 && (
          <div className="live-task-grid">{plan.tasks.map((task, index) => <article key={`${task.playerName}-${index}`}><span>{task.role}</span><b>{task.playerName}</b><p>{task.text}</p></article>)}</div>
        )}
        {plan && <small className="adaptation-note">{plan.adaptation}</small>}
      </div>
    </div>
  );
}
