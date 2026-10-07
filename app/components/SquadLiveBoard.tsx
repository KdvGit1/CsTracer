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
};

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
}: {
  map: string;
  plan: LivePlan | null;
  clock?: LiveClock | null;
  self?: { x: number; y: number; alive?: boolean } | null;
  holds?: TacticalHold[];
}) {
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
        <TacticalRadar mapName={map} holds={plan?.side === "T" ? holds : []} phases={phases} activePhase={active} self={self} showHolds={plan?.side === "T"} />
        <div className="live-board-clock"><span>{clockState.label}</span>{current && <b>{current.label}</b>}</div>
      </div>
      <div className="live-board-steps">
        {!plan && <p className="live-board-empty">CS2 bağlantısı ve round başlangıcı bekleniyor. GSI&apos;yi Canlı Koç ekranından kurduktan sonra plan otomatik gelir.</p>}
        {plan && <header><span>{plan.side} · R{plan.round} · {plan.buyState}</span><h2>{plan.title}</h2><p>{plan.goal}</p></header>}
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
