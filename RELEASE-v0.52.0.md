# TRACER v0.52.0 — FACEIT maç geçmişi ve analiz

- Son Maçlarım → FACEIT Bağlantısı: Data API key ve kullanıcı adını bir kez kaydet.
- Son 20 tamamlanan FACEIT CS2 maçı Steam geçmişiyle gerçek maç tarihine göre birleşir. Önceki kayıtlar korunur; yeni maçlar otomatik taranır.
- Downloads API izinli ayrı token girildiğinde mevcut indirme/analiz sırası kullanılır.
- Downloads erişimi olmayan kullanıcılar FACEIT maç odasından indirdikleri `.dem` veya `.dem.gz` dosyasını doğrudan maç kartına yükleyebilir.
- Aynı detaylı rapor, gelişim hafızası ve demo saklama sistemi kullanılır. FACEIT için Steam çerezi zorunlu değildir; oyuncu, bağlı SteamID ile doğrulanır.
- API anahtarları yalnız yerel veri klasöründe saklanır; arayüze ve dağıtım paketlerine dahil edilmez. API kesintileri kayıtlı maçları silmez.

FACEIT Data API key, otomatik demo indirme izni sağlamaz. [Downloads API erişimi](https://docs.faceit.com/getting-started/Guides/download-api/) FACEIT tarafından ayrıca onaylanır.
