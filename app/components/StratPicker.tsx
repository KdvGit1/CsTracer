"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { COMPANION_URL } from "../lib/config";
import { useToast } from "./Toast";

type StratPlayer = { slot: string; role: string; steamid: string; name: string; color: string; task: string; why: string; path: Array<{ zone: string }> };
type StratUtility = { kind: string; label: string; thrower: string; time: number };
type Strategy = {
  id: string;
  title: string;
  summary: string;
  site: string;
  fakeFrom: string | null;
  recommended: boolean;
  timing: { utility: number; execute: number; plantBy: number };
  players: StratPlayer[];
  utility: StratUtility[];
  evidence: { winRate: number | null; samples: number; avgCtSetup: number | null; angles: Array<{ zone: string; side: string; share: number }> };
};
type StratPayload = { strategies: Strategy[]; roster: Array<{ steamid: string; name: string }>; mapLabel: string; discordReady: boolean };

const UTILITY_WORD: Record<string, string> = { smoke: "Smoke", molotov: "Molotov", flash: "Flash", he: "HE" };

async function request<T>(path: string, body?: unknown): Promise<T> {
  const response = await fetch(`${COMPANION_URL}${path}`, {
    method: body === undefined ? "GET" : "POST",
    cache: "no-store",
    headers: body === undefined ? undefined : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const payload = await response.json() as T & { error?: string };
  if (!response.ok) throw new Error(payload.error || "İstek başarısız.");
  return payload;
}

// Önerilen T taktiğini seç, rolleri gerekirse değiştir, onaylayınca Discord'a gönder.
export function StratPicker({ squadId }: { squadId: string }) {
  const toast = useToast();
  const [data, setData] = useState<StratPayload | null>(null);
  const [selectedId, setSelectedId] = useState("");
  const [assignments, setAssignments] = useState<Record<string, string>>({});
  const [image, setImage] = useState("");
  const [loading, setLoading] = useState(true);
  const [previewing, setPreviewing] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void request<StratPayload>(`/squads/${encodeURIComponent(squadId)}/strats`)
        .then((payload) => {
          if (cancelled) return;
          setData(payload);
          setSelectedId(payload.strategies[0]?.id || "");
        })
        .catch((loadError) => { if (!cancelled) setError(loadError instanceof Error ? loadError.message : "Taktikler yüklenemedi."); })
        .finally(() => { if (!cancelled) setLoading(false); });
    }, 0);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [squadId]);

  const base = data?.strategies.find((item) => item.id === selectedId) || null;
  // Rol değişikliği: seçilen oyuncu o role geçer, eski sahibi onun rolünü alır.
  const strategy = useMemo(() => {
    if (!base) return null;
    const players = base.players.map((player) => ({ ...player }));
    for (const [slot, steamid] of Object.entries(assignments)) {
      const target = players.find((player) => player.slot === slot);
      const source = players.find((player) => player.steamid === steamid);
      if (!target || !source || target === source) continue;
      [target.steamid, source.steamid] = [source.steamid, target.steamid];
      [target.name, source.name] = [source.name, target.name];
      target.why = "Rol elle seçildi.";
      source.why = "Rol elle seçildi.";
    }
    const slotByName = new Map(base.players.map((player) => [player.name, player.slot]));
    const utility = base.utility.map((item) => ({ ...item, thrower: players.find((player) => player.slot === slotByName.get(item.thrower))?.name || item.thrower }));
    return { ...base, players, utility };
  }, [base, assignments]);

  const preview = useCallback(async () => {
    if (!selectedId) return;
    setPreviewing(true);
    try {
      const payload = await request<{ image: string }>(`/squads/${encodeURIComponent(squadId)}/strats/preview`, { strategyId: selectedId, assignments });
      setImage(payload.image);
    } catch (previewError) {
      setError(previewError instanceof Error ? previewError.message : "Önizleme oluşturulamadı.");
    } finally {
      setPreviewing(false);
    }
  }, [assignments, selectedId, squadId]);

  useEffect(() => {
    const timer = window.setTimeout(() => { void preview(); }, 250);
    return () => window.clearTimeout(timer);
  }, [preview]);

  async function send() {
    setSending(true);
    try {
      await request(`/squads/${encodeURIComponent(squadId)}/strats/send`, { strategyId: selectedId, assignments });
      toast.success("Taktik Discord kanalına gönderildi.");
    } catch (sendError) {
      toast.error(sendError instanceof Error ? sendError.message : "Discord'a gönderilemedi.");
    } finally {
      setSending(false);
    }
  }

  if (loading) return <p className="squad-empty">Taktikler oyuncu geçmişinden hazırlanıyor…</p>;
  if (error && !data) return <div className="squad-message">{error}</div>;
  if (!data?.strategies.length || !strategy) {
    return <div className="squad-message">Bu harita için site başına en az 3 takım girişi gerekli. Daha fazla maç analiz edildikçe taktik önerileri gelir.</div>;
  }

  return (
    <div className="strat-layout">
      <aside className="strat-list">
        <h3>Önerilen taktikler</h3>
        {data.strategies.map((item) => (
          <button key={item.id} className={item.id === selectedId ? "selected" : ""} onClick={() => { setSelectedId(item.id); setAssignments({}); setImage(""); }}>
            <span>{item.recommended ? "ÖNERİLEN" : "ALTERNATİF"}</span>
            <b>{item.title}</b>
            <small>%{item.evidence.winRate ?? "—"} kazanma · {item.evidence.samples} giriş · 20. sn&apos;de ort. {item.evidence.avgCtSetup ?? "—"} CT</small>
          </button>
        ))}
      </aside>
      <section className="strat-detail">
        <header>
          <div>
            <h2>{strategy.title}</h2>
            <p>{strategy.summary}</p>
          </div>
          <div className="strat-actions">
            <button className="ghost-button" onClick={() => void preview()} disabled={previewing}>{previewing ? "Hazırlanıyor…" : "Görseli yenile"}</button>
            <button className="upload-button" onClick={() => void send()} disabled={sending || !data.discordReady}>{sending ? "Gönderiliyor…" : "Onayla ve Discord'a gönder"}</button>
          </div>
        </header>
        {!data.discordReady && <p className="strat-hint">Discord&apos;a göndermek için sağ alttaki Bildirimler &gt; Depolama ve Otomasyon ekranından kanal webhook adresini ekle.</p>}
        <div className="strat-body">
          <div className="strat-image">
            {image
              // Önizleme yerel servisin ürettiği PNG'dir (Discord'a giden görselin aynısı).
              // eslint-disable-next-line @next/next/no-img-element
              ? <img src={image} alt={`${strategy.title} taktik haritası`} />
              : <div className="strat-image-placeholder">{previewing ? "Harita çiziliyor…" : "Önizleme yok"}</div>}
          </div>
          <div className="strat-roles">
            <h3>Kim ne yapacak</h3>
            {strategy.players.map((player, index) => (
              <article key={player.slot} style={{ borderLeftColor: player.color }}>
                <header>
                  <i style={{ background: player.color }}>{index + 1}</i>
                  <b>{player.role}</b>
                  <select value={player.steamid} onChange={(event) => setAssignments((current) => ({ ...current, [player.slot]: event.target.value }))} aria-label={`${player.role} oyuncusu`}>
                    {base?.players.map((option) => <option key={option.steamid} value={option.steamid}>{option.name}</option>)}
                  </select>
                </header>
                <p>{player.task}</p>
                <small>{player.path.map((step) => step.zone).filter(Boolean).join(" → ")}{player.why ? ` · ${player.why}` : ""}</small>
              </article>
            ))}
            <h3>Utility</h3>
            <ul className="strat-utility">
              {[...strategy.utility].sort((a, b) => a.time - b.time).map((item, index) => (
                <li key={`${item.kind}-${index}`}><em className={item.kind}>{UTILITY_WORD[item.kind] || item.kind}</em><span>{item.time}. sn · {item.label}</span><b>{item.thrower}</b></li>
              ))}
            </ul>
            <p className="strat-timing">0–20 sn alanı al · {strategy.timing.utility}. sn utility · <b>{strategy.timing.execute}. sn giriş</b> · en geç {strategy.timing.plantBy}. sn kurulum</p>
          </div>
        </div>
      </section>
    </div>
  );
}
