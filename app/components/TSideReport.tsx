"use client";

import type { TeamTSideSummary, TSideStatus, TSideSummary } from "../lib/types";

const STATUS_LABEL: Record<TSideStatus, string> = {
  good: "İyi",
  watch: "Dikkat",
  problem: "Öncelik",
  nodata: "Veri az",
};

const SHORT_TITLE: Record<string, string> = {
  space: "Alan",
  early: "Erken ölüm",
  default: "Default",
  utility: "Utility",
  trade: "Takas",
  timing: "Geç execute",
  rotation: "Rotasyon",
  tempo: "Tempo",
  numbers: "Sayı üst.",
  postPlant: "Post-plant",
};

export function TSideReport({ summary, team }: { summary: TSideSummary; team?: TeamTSideSummary }) {
  const ordered = [...summary.cards].sort((a, b) => {
    const rank = { problem: 0, watch: 1, good: 2, nodata: 3 } as const;
    return rank[a.status] - rank[b.status] || a.order - b.order;
  });
  return (
    <div className="tside-report">
      <header className="tside-hero">
        <div className={`tside-score ${summary.score === null ? "nodata" : summary.score >= 75 ? "good" : summary.score >= 55 ? "watch" : "problem"}`}>
          <b>{summary.score ?? "—"}</b>
          <small>/100</small>
        </div>
        <div>
          <span>{summary.scope === "team" ? "TAKIM" : "OYUNCU"} · {summary.tRounds} T ROUNDU{summary.tWinRate !== null ? ` · %${summary.tWinRate} KAZANMA` : ""}</span>
          <h3>T tarafı 10 kural</h3>
          <p>Her kural demodaki round zaman çizelgesinden ölçülür: rota noktaları, ölümler, takaslar, site girişi ve bomba kurulumu. Öncelikli kurallar üstte.</p>
          <div className="tside-legend">
            {(["problem", "watch", "good", "nodata"] as TSideStatus[]).map((status) => (
              <em key={status} className={status}>{STATUS_LABEL[status]} · {summary.cards.filter((item) => item.status === status).length}</em>
            ))}
          </div>
        </div>
      </header>
      <div className="tside-grid">
        {ordered.map((item) => (
          <article key={item.id} className={`tside-card ${item.status}`}>
            <header>
              <span>{String(item.order).padStart(2, "0")}</span>
              <div><b>{item.title}</b><small>{item.detail}</small></div>
              <em>{STATUS_LABEL[item.status]}</em>
            </header>
            <strong>{item.value}</strong>
            <p className="tside-rule">{item.videoRule}</p>
            <p><b>Kanıt</b>{item.evidence}</p>
            <p><b>Ne yap</b>{item.action}</p>
          </article>
        ))}
      </div>
      {team && team.players.length > 0 && (
        <div className="tside-player-table" role="table" aria-label="Oyuncu bazında T kuralları">
          <div role="row" className="head"><span>Oyuncu</span>{team.players[0].cards.map((item) => <span key={item.id}>{SHORT_TITLE[item.id] || item.id}</span>)}</div>
          {team.players.map((row) => (
            <div role="row" key={row.player.steamid}>
              <b>{row.player.name}<small>{row.tRounds} T roundu · {row.score ?? "—"} puan</small></b>
              {row.cards.map((item) => <span key={item.id} className={item.status} title={STATUS_LABEL[item.status]}>{item.value}</span>)}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
