"use client";

import type { TacticalMap, TacticalPhase } from "../lib/types";
import { TacticalRadar } from "./TacticalRadar";

type PhasedPlan = {
  id: string;
  side: "CT" | "T";
  title: string;
  goal: string;
  evidence?: { historicalScore: number; sampleRounds: number; winRate?: number | null };
  phases?: TacticalPhase[];
};

export function SquadMapPlan({
  report,
  planId,
  onSelectPlan,
}: {
  report: { map: string; mapLabel: string; tactical?: TacticalMap; playbook: { roundPlans: PhasedPlan[] } };
  planId: string;
  onSelectPlan: (id: string) => void;
}) {
  const tactical = report.tactical;
  if (!tactical) return null;
  const plans = report.playbook.roundPlans.filter((plan) => plan.side === "T" && plan.phases?.length);
  const selected = plans.find((plan) => plan.id === planId) || plans[0] || null;
  return (
    <div className="squad-map-layout">
      <section className="squad-map-radar">
        <header>
          <span>RAKİP CT TUTUŞLARI · {tactical.holdRounds} ROUND · {tactical.matches} MAÇ</span>
          <h2>{report.mapLabel}: CT nerede bekliyor, siz nereden gideceksiniz?</h2>
        </header>
        <TacticalRadar mapName={report.map} holds={tactical.holds} phases={selected?.phases || []} />
        <div className="radar-legend">
          <span className="hold">CT tutuşu (20. sn, % round)</span>
          <span className="step">Plan adımı</span>
          <span className="threat">Temizlenecek açı</span>
          <span className="plant">Kurulum / post-plant</span>
        </div>
      </section>
      <section className="squad-map-plans">
        <div className="site-summary-row">
          {(["A", "B"] as const).map((key) => {
            const site = tactical.sites[key];
            return (
              <article key={key}>
                <b>{key} sitesi</b>
                <span>{site.samples} takım girişi · %{site.winRate ?? "—"} kazanma</span>
                <span>20. saniyede ort. {site.avgCtSetup ?? "—"} CT</span>
                <span>Giriş medyanı {site.hitSecond ?? "—"} sn</span>
              </article>
            );
          })}
        </div>
        {plans.length === 0 ? (
          <p className="squad-empty">Site başına en az 3 takım girişi olunca aşamalı plan üretilir.</p>
        ) : (
          <>
            <div className="plan-picker">
              {plans.map((plan) => (
                <button key={plan.id} className={selected?.id === plan.id ? "selected" : ""} onClick={() => onSelectPlan(plan.id)}>
                  <b>{plan.title}</b>
                  <small>%{plan.evidence?.winRate ?? plan.evidence?.historicalScore ?? "—"} kazanma · {plan.evidence?.sampleRounds ?? 0} round</small>
                </button>
              ))}
            </div>
            {selected && (
              <>
                <p className="plan-goal">{selected.goal}</p>
                <ol className="phase-stepper static">
                  {selected.phases!.map((phase, index) => (
                    <li key={phase.id}>
                      <div className="phase-head"><span>{index + 1}</span><b>{phase.label}</b><small>{phase.window[0]}–{phase.window[1]} sn</small></div>
                      <p>{phase.text}</p>
                      {phase.assignments.length > 0 && (
                        <ul>{phase.assignments.map((item, assignmentIndex) => <li key={`${item.playerName}-${assignmentIndex}`}><b>{item.playerName}</b>{item.text}</li>)}</ul>
                      )}
                    </li>
                  ))}
                </ol>
              </>
            )}
          </>
        )}
        <div className="hold-list">
          <h3>En sık CT pozisyonları</h3>
          {tactical.holds.slice(0, 8).map((hold) => (
            <div key={hold.zone}>
              <b>{hold.zone}</b>
              <i><em style={{ width: `${hold.share}%` }} /></i>
              <span>%{hold.share} · ort. {hold.avgPlayers} CT · {hold.kills} T öldürüldü</span>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
