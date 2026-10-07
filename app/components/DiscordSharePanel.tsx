"use client";

export type SquadDiscordStatus = {
  enabled: boolean;
  ready: boolean;
  planPostedAt: number;
  lastSentAt: number;
  lastError: string;
};

function timeText(value: number) {
  return value ? new Date(value).toLocaleTimeString("tr-TR", { hour: "2-digit", minute: "2-digit" }) : "—";
}

// Takım planını arkadaşlarla Discord kanalı üzerinden paylaşma kontrolü.
export function DiscordSharePanel({
  status,
  busy,
  compact = false,
  onToggle,
  onSendPlan,
}: {
  status: SquadDiscordStatus | null;
  busy: boolean;
  compact?: boolean;
  onToggle: (enabled: boolean) => void;
  onSendPlan: () => void;
}) {
  const ready = Boolean(status?.ready);
  return (
    <section className={`discord-share-panel ${compact ? "compact" : ""} ${status?.enabled ? "on" : ""}`}>
      <div className="discord-share-head">
        <span className="discord-dot" />
        <div>
          <h3>Arkadaşlarınla Discord&apos;da paylaş</h3>
          <p>
            {!ready
              ? "Önce sağ alttaki Bildirimler > Depolama ve Otomasyon ekranından takım kanalının Discord webhook adresini ekleyip gönderimi aç."
              : status?.enabled
                ? "Canlı yayın açık: plan kanala gönderildi, oyun sırasında tek bir mesaj her round ve aşamada güncelleniyor."
                : "Açınca harita görselli plan kanala düşer; oyun sırasında round planı tek mesajda canlı güncellenir. Arkadaşların Discord overlay'inden takip eder."}
          </p>
        </div>
      </div>
      <div className="discord-share-actions">
        <button className={status?.enabled ? "active" : "primary"} disabled={!ready || busy} onClick={() => onToggle(!status?.enabled)}>
          {busy ? "Gönderiliyor…" : status?.enabled ? "Canlı yayını kapat" : "Canlı yayını aç"}
        </button>
        <button disabled={!ready || busy} onClick={onSendPlan}>Planı yeniden gönder</button>
      </div>
      {status && (status.planPostedAt > 0 || status.lastSentAt > 0) && (
        <small>Plan {timeText(status.planPostedAt)} · son güncelleme {timeText(status.lastSentAt)}</small>
      )}
      {status?.lastError && <small className="discord-share-error">{status.lastError}</small>}
    </section>
  );
}
