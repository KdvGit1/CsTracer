"use client";

import { useEffect, useRef, useState, type FormEvent } from "react";
import { COMPANION_URL } from "../lib/config";
import { IconClose } from "./NavIcons";

export type FaceitStatus = {
  configured: boolean;
  nickname: string;
  hasDownloadToken: boolean;
  autoScanEnabled: boolean;
  lastScanTime: number;
  scan: { running: boolean; finishedAt: number; ok: boolean | null; message: string };
};

export function FaceitConnection({ status, onClose, onSaved }: {
  status: FaceitStatus | null; onClose: () => void; onSaved: () => void;
}) {
  const [nickname, setNickname] = useState(status?.nickname || "");
  const [apiKey, setApiKey] = useState("");
  const [downloadToken, setDownloadToken] = useState("");
  const [clearToken, setClearToken] = useState(false);
  const [autoScan, setAutoScan] = useState(status?.autoScanEnabled !== false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    dialog.current?.querySelector<HTMLInputElement>("input")?.focus();
    return () => previous?.focus();
  }, []);
  useEffect(() => {
    const element = dialog.current;
    const keydown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) onClose();
      if (e.key !== "Tab") return;
      const controls = [...(element?.querySelectorAll<HTMLElement>('input:not(:disabled), button:not(:disabled), a[href], summary') || [])].filter((control) => control.getClientRects().length > 0);
      const first = controls[0], last = controls[controls.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus(); }
    };
    element?.addEventListener("keydown", keydown);
    return () => element?.removeEventListener("keydown", keydown);
  }, [busy, onClose]);
  async function save(event: FormEvent) {
    event.preventDefault(); setBusy(true); setError("");
    try {
      const response = await fetch(`${COMPANION_URL}/faceit/session`, { method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ nickname, apiKey, downloadToken, clearDownloadToken: clearToken, autoScanEnabled: autoScan }), signal: AbortSignal.timeout(8000) });
      const result = await response.json() as { error?: string };
      if (!response.ok) throw new Error(result.error || "FACEIT bağlantısı kaydedilemedi.");
      onSaved(); onClose();
    } catch (e) { setError(e instanceof Error ? e.message : "Yerel servise ulaşılamadı."); }
    finally { setBusy(false); }
  }
  async function disconnect() {
    setBusy(true); setError("");
    try {
      const response = await fetch(`${COMPANION_URL}/faceit/session`, { method: "DELETE", signal: AbortSignal.timeout(8000) });
      if (!response.ok) throw new Error("FACEIT bağlantısı kaldırılamadı.");
      onSaved(); onClose();
    } catch (e) { setError(e instanceof Error ? e.message : "Yerel servise ulaşılamadı."); }
    finally { setBusy(false); }
  }
  return <div className="settings-modal-backdrop" role="presentation" onMouseDown={(e) => { if (e.target === e.currentTarget && !busy) onClose(); }}>
    <div className="settings-modal-card" role="dialog" aria-modal="true" aria-labelledby="faceit-settings-title" ref={dialog}>
      <div className="modal-head"><h3 id="faceit-settings-title">FACEIT Maç Geçmişi Bağlantısı</h3><button className="close-modal-btn" onClick={onClose} disabled={busy} aria-label="FACEIT ayarlarını kapat"><IconClose size={16} /></button></div>
      <form className="settings-form" onSubmit={save}>
        <p className="form-tip">FACEIT maçların Steam maçlarınla birlikte gerçek maç tarihine göre listelenir. Anahtarlar yalnız bu bilgisayarda saklanır.</p>
        <div className="form-group"><label htmlFor="faceit-nickname">FACEIT kullanıcı adı</label><input id="faceit-nickname" value={nickname} onChange={(e) => setNickname(e.target.value)} required maxLength={100} autoComplete="off" /></div>
        <div className="form-group"><label htmlFor="faceit-api-key">Data API key {status?.configured ? "(kayıtlı)" : ""}</label><input id="faceit-api-key" type="password" autoComplete="off" value={apiKey} onChange={(e) => setApiKey(e.target.value)} required={!status?.configured} placeholder={status?.configured ? "Boş bırakırsan kayıtlı anahtar korunur" : "Server side API key"} /></div>
        <p className="form-tip">Maç geçmişi için Data API key yeterli. Downloads API başvurusu bu anahtarı almak için gerekli değil.</p>
        <details className="faceit-setup-guide">
          <summary>Data API anahtarını nasıl alırım?</summary>
          <ol>
            <li><a href="https://developers.faceit.com/" target="_blank" rel="noreferrer">Developer Portal’ı aç</a>, FACEIT hesabınla giriş yap ve geliştirici kaydını tamamla.</li>
            <li><strong>App Studio</strong> bölümünde kendi uygulamanı oluştur. Adına <strong>TRACER</strong> yazabilirsin; açıklama için aşağıdaki örneği kullanabilirsin.</li>
            <li>Oluşturduğun uygulamanın ayrıntılarını aç → <strong>API Keys</strong> → yeni anahtar oluştur. Kendi bilgisayarındaki kişisel kurulum için <strong>Server side</strong> anahtarını yalnız bu yerel servise kaydet.</li>
            <li>Anahtarı yukarıdaki <strong>Data API key</strong> alanına, FACEIT kullanıcı adını da kendi alanına gir. Downloads alanını boş bırakıp <strong>Kaydet ve Maçlarımı Tara</strong> düğmesine basabilirsin.</li>
          </ol>
          <p>Örnek uygulama açıklaması:</p>
          <blockquote lang="en">TRACER is a Windows desktop CS2 demo analysis application. Players view their FACEIT match history alongside Steam matches and analyze demos locally to get personal performance reports.</blockquote>
          <p><strong>Geliştirici olarak başvurmalı mıyım?</strong> Bu adım Developer Portal’a kaydolup bir uygulama açmaktır. Resmî uygulama oluşturma rehberi şirket kurma şartı belirtmiyor. Otomatik demo indirme izni ayrı bir başvurudur.</p>
          <p><strong>Bireyselim; Company name ve Website istiyor:</strong> Resmî rehber bu alanların bireysel geliştiriciler için nasıl doldurulacağını açıklamıyor. Serbest metin kabul ediliyorsa durumunu doğru anlatan <strong>Ad Soyad — Independent Developer</strong> ifadesini kullanabilirsin; kayıtlı şirketin varmış gibi bilgi verme. Website isteğe bağlıysa boş bırak. Zorunluysa sana ait gerçek bir proje/tanıtım sayfası kullan; GitHub proje sayfasının kabul edilip edilmediği formun kurallarına bağlıdır. Bunlar FACEIT tarafından onaylanmış alan değerleri değil, doğru bilgi verme önerileridir. Form yalnız şirket bilgisi kabul ediyorsa <a href="https://support.faceit.com/" target="_blank" rel="noreferrer">FACEIT desteğinden</a> bireysel kayıt yolunu sor.</p>
          <p><strong>Anahtar oluşturamıyorsan:</strong> Dokümantasyon sayfasında değil, Portal’da kendi uygulamanın API Keys panelinde olduğundan emin ol. Anahtarları değiştirmek için uygulamada owner veya admin yetkisi gerekir; watcher yalnız okuyabilir. Hata devam ederse anahtarı paylaşmadan hata metnini not al.</p>
          <p>Bu kurulum kendi anahtarını kendi bilgisayarında kullanır. Geliştirici anahtarını herkese dağıtılan TRACER paketinin içine koyma.</p>
          <p><a href="https://docs.faceit.com/getting-started/Guides/build-faceit-apps/" target="_blank" rel="noreferrer">Uygulama oluşturma</a> · <a href="https://docs.faceit.com/getting-started/authentication/api-keys/" target="_blank" rel="noreferrer">Anahtar türleri</a> · <a href="https://docs.faceit.com/getting-started/Guides/permissions/" target="_blank" rel="noreferrer">Uygulama yetkileri</a></p>
        </details>
        <div className="form-group"><label htmlFor="faceit-download-token">Downloads API tokenı (isteğe bağlı{status?.hasDownloadToken ? " · kayıtlı" : ""})</label><input id="faceit-download-token" type="password" autoComplete="off" value={downloadToken} onChange={(e) => { setDownloadToken(e.target.value); setClearToken(false); }} placeholder="Otomatik demo indirme için" /></div>
        <p className="form-tip">Bu alan yalnız otomatik demo indirme içindir. Data API anahtarını buraya tekrar yapıştırmak indirme izni vermez.</p>
        <details className="faceit-setup-guide">
          <summary>Otomatik indirme izni ve izinsiz analiz seçenekleri</summary>
          <p>FACEIT, Downloads API kapsamına (scope) sahip ayrı bir erişim tokenı ister. <a href="https://fce.gg/downloads-api-application" target="_blank" rel="noreferrer">Downloads API başvuru formunda</a> TRACER’ı ve demo indirme amacını açıkla. Resmî rehber beklenen yanıt süresini 30 gün olarak veriyor; erişim onayı garanti değil.</p>
          <p><strong>Data API anahtarın var, Downloads iznin yoksa:</strong> Maçlar yine listelenir. Karttaki <strong>Maç Odası · Demo İndir</strong> bağlantısından demoyu indir; aynı karttaki <strong>Demo Yükle ve Analiz Et</strong> ile <strong>.dem</strong> veya <strong>.dem.gz</strong> dosyasını seç. Aynı analiz motoru kullanılır.</p>
          <p><strong>Henüz Data API anahtarın da yoksa:</strong> Otomatik FACEIT geçmişi listelenemez. FACEIT’ten indirdiğin demoyu uygulamanın genel demo yükleme alanında analiz edebilirsin; dosya <strong>.dem.gz</strong> ise önce arşivden <strong>.dem</strong> dosyasını çıkar.</p>
          <p><a href="https://docs.faceit.com/getting-started/Guides/download-api/" target="_blank" rel="noreferrer">FACEIT’in resmî Downloads API rehberi</a></p>
        </details>
        {status?.hasDownloadToken && <label className="faceit-checkbox"><input type="checkbox" checked={clearToken} onChange={(e) => setClearToken(e.target.checked)} />Kayıtlı indirme tokenını kaldır</label>}
        <label className="faceit-checkbox"><input type="checkbox" checked={autoScan} onChange={(e) => setAutoScan(e.target.checked)} />FACEIT maçlarını 5 dakikada bir tara</label>
        {error && <p role="alert" className="form-tip">{error}</p>}
        <div className="faceit-settings-actions"><button className="primary-btn" type="submit" disabled={busy}>{busy ? "Kaydediliyor…" : "Kaydet ve Maçlarımı Tara"}</button>{status?.configured && <button className="settings-toggle-btn" type="button" disabled={busy} onClick={() => void disconnect()}>Bağlantıyı kaldır</button>}</div>
      </form>
    </div>
  </div>;
}
