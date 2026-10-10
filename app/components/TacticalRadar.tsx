"use client";

import { radarMapFor, worldToRadar } from "../map-data";
import type { TacticalHold, TacticalMarker, TacticalPhase } from "../lib/types";

type Point = { left: number; top: number };

function project(x: number, y: number, map: NonNullable<ReturnType<typeof radarMapFor>>): Point | null {
  if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
  const point = worldToRadar(x, y, map);
  return point.left >= 0 && point.left <= 100 && point.top >= 0 && point.top <= 100 ? point : null;
}

export function TacticalRadar({
  mapName,
  holds = [],
  phases = [],
  activePhase = -1,
  self = null,
  showHolds = true,
  playerPaths = [],
  utility = [],
}: {
  mapName: string;
  holds?: TacticalHold[];
  phases?: TacticalPhase[];
  activePhase?: number;
  self?: { x: number; y: number; alive?: boolean } | null;
  showHolds?: boolean;
  playerPaths?: Array<{ name: string; color: string; points: Array<{ x: number; y: number }> }>;
  utility?: Array<{ kind: string; x: number; y: number; label: string; thrower: string; time: number }>;
}) {
  const map = radarMapFor(mapName);
  if (!map) return <div className="tactical-radar unavailable">Bu harita için radar kalibrasyonu yok.</div>;

  // Rota çizgisi yalnız hedef sitenin koridorunu izler: orta kontrolü ve fake
  // baskısı ayrı görevlerdir, numaralı işaret olarak kalır ama çizgiye girmez.
  const targetLane = phases.find((phase) => phase.id === "plant")?.markers.find((marker) => !marker.post)?.lane;
  const routeMarkers: Array<TacticalMarker & { phase: number }> = [];
  phases.forEach((phase, phaseIndex) => {
    for (const marker of phase.markers) {
      if (marker.threat || marker.post) continue;
      if (targetLane ? marker.lane !== targetLane : marker.lane === "mid") continue;
      if (routeMarkers.some((item) => item.zone === marker.zone)) continue;
      routeMarkers.push({ ...marker, phase: phaseIndex });
    }
  });
  const routePoints = routeMarkers.map((marker) => ({ marker, point: project(marker.x, marker.y, map) })).filter((item) => item.point);
  const selfPoint = self ? project(self.x, self.y, map) : null;

  return (
    <div className="tactical-radar" role="img" aria-label={`${map.label} taktik radarı`}>
      {/* Radar yerel ve kalibre edilmiş bir görseldir; görüntü optimizasyonu uygulanmaz. */}
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img src={map.image} alt="" draggable="false" />
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        <defs>
          <marker id="tactical-arrow" viewBox="0 0 6 6" refX="5" refY="3" markerWidth="4" markerHeight="4" orient="auto-start-reverse">
            <path d="M0,0 L6,3 L0,6 z" fill="currentColor" />
          </marker>
        </defs>
        {playerPaths.map((path, pathIndex) => {
          const points = path.points.map((point) => project(point.x, point.y, map)).filter((point): point is Point => Boolean(point));
          if (points.length < 2) return null;
          const offset = (pathIndex - (playerPaths.length - 1) / 2) * 0.35;
          return (
            <polyline key={`player-${path.name}`} points={points.map((point) => `${point.left + offset},${point.top + offset}`).join(" ")}
              className="player-path" style={{ stroke: path.color }} markerEnd="url(#tactical-arrow)" />
          );
        })}
        {routePoints.slice(1).map((item, index) => {
          const from = routePoints[index].point as Point;
          const to = item.point as Point;
          const done = activePhase >= 0 && item.marker.phase < activePhase;
          const current = item.marker.phase === activePhase;
          return (
            <line key={`${item.marker.zone}-${index}`} x1={from.left} y1={from.top} x2={to.left} y2={to.top}
              className={`route-line ${done ? "done" : ""} ${current ? "current" : ""}`} markerEnd="url(#tactical-arrow)" />
          );
        })}
      </svg>
      {showHolds && holds.map((hold) => {
        const point = project(hold.x, hold.y, map);
        if (!point) return null;
        const size = 14 + Math.min(30, hold.share * 0.45);
        return (
          <span key={`hold-${hold.zone}`} className="ct-hold" style={{ left: `${point.left}%`, top: `${point.top}%`, width: size, height: size }} title={`${hold.zone}: CT'lerin %${hold.share} roundunda 20. saniyede burada`}>
            <i>%{hold.share}</i>
          </span>
        );
      })}
      {phases.flatMap((phase, phaseIndex) => phase.markers.map((marker) => {
        const point = project(marker.x, marker.y, map);
        if (!point) return null;
        const state = activePhase < 0 ? "" : phaseIndex === activePhase ? "active" : phaseIndex < activePhase ? "done" : "later";
        const kind = marker.threat ? "threat" : marker.post ? "post" : phase.id === "plant" && !marker.post ? "plant" : "step";
        return (
          <span key={`${phase.id}-${marker.zone}`} className={`plan-marker ${kind} ${state}`} style={{ left: `${point.left}%`, top: `${point.top}%` }} title={`${phase.label}: ${marker.zone}`}>
            <b>{kind === "threat" ? "!" : kind === "plant" ? "C4" : kind === "post" ? "P" : phaseIndex + 1}</b>
            <small>{marker.zone}</small>
          </span>
        );
      }))}
      {utility.map((item, index) => {
        const point = project(item.x, item.y, map);
        if (!point) return null;
        return (
          <span key={`utility-${index}`} className={`utility-marker ${item.kind}`} style={{ left: `${point.left}%`, top: `${point.top}%` }} title={`${item.time}. sn · ${item.label} · ${item.thrower}`}>
            <b>{item.kind === "smoke" ? "S" : item.kind === "molotov" ? "M" : item.kind === "flash" ? "F" : "H"}</b>
            <small>{item.time} sn · {item.thrower}</small>
          </span>
        );
      })}
      {playerPaths.map((path, pathIndex) => {
        const last = path.points.at(-1);
        const point = last ? project(last.x, last.y, map) : null;
        if (!point) return null;
        return <span key={`player-end-${path.name}`} className="player-end" style={{ left: `${point.left}%`, top: `${point.top}%`, background: path.color }} title={path.name}>{pathIndex + 1}</span>;
      })}
      {selfPoint && <span className={`self-marker ${self?.alive === false ? "dead" : ""}`} style={{ left: `${selfPoint.left}%`, top: `${selfPoint.top}%` }} title="Senin konumun" />}
    </div>
  );
}
