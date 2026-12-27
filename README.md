# TRACER v2.0 — CS2 Performans Analizi & Kural Bazlı Koç

**TRACER v2.0**, tamamen **Rust** ile sıfırdan yazılmış, tek tıklamayla çalışan, düşük bellek tüketimli masaüstü Counter-Strike 2 analiz ve uyarlanabilir kural bazlı koçluk uygulamasıdır.

- **%100 Saf Rust Tek `.exe`**: Node.js, Electron, Chromium, WebView2, PowerShell alt süreçleri veya harici DLL yok.
- **Sıfır Yapay Zeka / LLM**: Her seferinde aynı genel cümleleri tekrarlayan modeller yerine **32 çekirdek + 30 harita taktik kuralı** ve kişisel geçmişe dayalı **anti-tekrar durum makinesi** (`YENİ → GELİŞİYOR → KRONİK → ÖNCELİK ARTTI → ÇÖZÜLDÜ`).
- **Düşük Sistem Tüketimi**: `eframe`/`egui` (`glow` OpenGL), gömülü SQLite (`WAL` + `zlib` sıkıştırma, 4 MB cache sınırı) ve Win32 `K32EmptyWorkingSet` bellek kırpma.

## Temel Özellikler

- **Hızlı Yerel `.dem` Analizi (`source2-demo` 0.7.1)**
  - `147–218 MB` CS2 demolarını **~3–5 sn** içinde analiz eder (`de_anubis`, `de_inferno`, `de_nuke`, `de_dust2`, `de_mirage`, `de_ancient`, `de_overpass`, `de_train`, `de_vertigo`, `de_cache` ve 23 gömülü radar haritası).
  - HLTV **Rating 2.0 / 2.1 / 3.0** yaklaşımı (Passive Save düşümü, Eco-Adjusted ADR/KD, Round Swing), **KAST%**, **ADR**, **Açılış Düelloları**, **Trade (3.5 sn)**, **İzole Ölüm**, **Clutch 1v1–1v5**, otomatik **Rol Sınıflandırması** (`Entry`, `Lurker`, `Support`, `AWPer`, `Anchor`, `Rotator`).
- **Aim, Hitbox & Düello Müfettişi**
  - Silah sınıfına göre **Counter-Strafe** disiplini, **Erken Burst (1–3)** vs **Geç Spray (4+)** isabeti, **Kafa/Gövde açı sapması**, **5-bölgeli anatomik vektör Hitbox** dağılımı.
  - Karşılaşma bazlı **2D Taktiksel Yakınlaştırma** (görüş konileri, smoke, mermi izleri) ve **Crosshair-bağıl POV** projeksiyonu, **TTD** histogramı ve **Silah × Mesafe** matrisi.
- **Harita, MR12 Ekonomi & 10-Kural T-Tarafı Disiplin Matrisi**
  - Tüm 27 gömülü Valve CS2 radar PNG dosyası (`assets/maps/`), kat geçişi (`de_nuke`, `de_train`, `de_vertigo`, `ar_baggage`), ısı haritası, rota çizgileri, utility ve bomba işaretleri.
  - Güncel MR12 kayıp bonusu merdiveni (`$1400–$3400`), solo desync force, kötü reset force, eksik CT defuse kit uyarıları ve 10 maddelik T-tarafı karne.
- **Uyarlanabilir Uzun Dönemli Koç (`src/coach/`)**
  - SQLite geçmişi üzerinden *Son 5 vs Önceki 5* karşılaştırması, oyuncuya göre kademe (`Gelişen`, `Orta`, `İleri`, `Pro Hedef`), tekrar eden hatalarda farklı drill varyantlarına geçme ve çözülen alışkanlıkları kilometre taşı olarak kaydetme.
- **Canlı CS2 GSI Koçu & Mini HUD (`src/gsi/`)**
  - `127.0.0.1:43119/gsi` üzerinde hafif yerel HTTP dinleyici, tek tıkla `gamestate_integration_tracer.cfg` kurulumu, MR12 satın alma çağrıları, atölye antrenman modu ve köşe **Mini HUD**.
- **Takım Koçu & Entegrasyonlar (`src/squad/`, `src/integrations/`)**
  - 5'li kadro rol dağılımı, trade sinerji matrisi, haritaya özel T-tarafı strateji seçici ve canlı geri bildirim (`Plan İşledi / İşlemedi`).
  - Win32 **DPAPI** ile şifrelenmiş **Steam GCPD / Share Code**, **FACEIT API v4** ve **Discord Webhook PNG** rapor gönderimi.

## Kurulum & Derleme

Hazır çalıştırılabilir dosya için doğrudan **`TRACER.exe`** dosyasına çift tıklayın.

Kaynaktan derlemek için (Windows x64 MSVC, Rust 1.85+):

```powershell
cargo test --release
cargo build --release
Copy-Item target\release\tracer.exe TRACER.exe -Force
```

Verileriniz `%LOCALAPPDATA%\TRACER\tracer.db` dosyasında saklanır; yerel demo dosyaları `data\recent_demos\` ve CS2 `game\csgo\replays\` klasörlerinden otomatik keşfedilir.

## Mimari

- `src/demo/` — Akış tabanlı CS2 `.dem` okuyucu, metrikler, düellolar, ekonomi, T-tarafı kuralları.
- `src/coach/` — 32 çekirdek + 30 harita taktik kuralı, uzun dönemli anti-tekrar motoru, Markdown/CSV dışa aktarım.
- `src/squad/` — Kadro tespiti, rol optimizasyonu, sinerji ve strateji önerici.
- `src/gsi/` — CS2 GSI HTTP sunucusu, `.cfg` kurucu, canlı taktik danışman.
- `src/integrations/` — Win32 DPAPI, yerel demo izleyici, Steam, FACEIT ve saf Rust Discord PNG raporlayıcı.
- `src/ui/` — `egui 0.38.1` (`glow`) tabanlı modüler espor telemetri arayüzü.
- `src/db.rs` — Gömülü SQLite (`rusqlite` bundled, `WAL` + `zlib`).
- `src/tray.rs` — Windows sistem tepsisi ve bellek ölçümü / kırpma.
- `assets/` — 27 gömülü CS2 radar PNG haritası, `radar-manifest.json` ve uygulama simgeleri.
