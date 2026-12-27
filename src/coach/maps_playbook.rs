use crate::model::{
    CoachDomain, JumpTarget, KillEvent, MatchRecord, PlayerMatchStats, Severity, SkillTier,
    TeamSide,
};

#[derive(Debug, Clone)]
pub struct ZoneRuleEvaluation {
    pub rule_id: String,
    pub domain: CoachDomain,
    pub severity: Severity,
    pub base_priority: f32,
    pub title: String,
    pub diagnosis: String,
    pub evidence_rounds: Vec<u8>,
    pub evidence_zone: String,
    pub metric_label: String,
    pub metric_current: f32,
    pub metric_target: f32,
    pub metric_unit: String,
    pub drill_variants: [(String, String); 3],
    pub jump_target: JumpTarget,
}

pub struct MapZoneWatch {
    pub rule_id: &'static str,
    pub zone_label: &'static str,
    pub keywords: &'static [&'static str],
    pub early_cutoff_sec: f32,
    pub ct_tip: &'static str,
    pub t_tip: &'static str,
    pub drill_variants: [(&'static str, &'static str); 3],
}

pub struct MapPlaybook {
    pub key: &'static str,
    pub display_name: &'static str,
    pub timings: &'static [(&'static str, &'static str)],
    pub key_zones: &'static [&'static str],
    pub ct_win_conditions: &'static [&'static str],
    pub t_win_conditions: &'static [&'static str],
    pub zone_watches: &'static [MapZoneWatch],
}

pub fn normalize_map_key(map_name: &str) -> String {
    let mut s = map_name.trim().to_ascii_lowercase();
    for prefix in ["de_", "cs_", "ar_"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    s = s.replace(['_', '-', ' '], "");
    match s.as_str() {
        "dustii" | "dust2" => "dust2".to_string(),
        "ancientnight" | "ancient" => "ancient".to_string(),
        "shootsnight" | "shoots" => "shoots".to_string(),
        other => other.to_string(),
    }
}

static MIRAGE_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "mirage",
    display_name: "Mirage",
    timings: &[
        ("Window / Top Mid", "CT Window ~6.5 sn · T Top Mid ~7.5 sn (ilk AWP düellosu 7–9 sn)"),
        ("A Ramp / Palace", "T Ramp teması ~5 sn · CT Stairs/Ticket ~7 sn"),
        ("B Apartments", "T Van/Pencere ~9 sn · CT B Short/Market ~8 sn"),
        ("Connector / Short", "CT Catwalk ~8 sn · T Underpass ~11 sn"),
    ],
    key_zones: &["Window", "Connector", "Top Mid", "A Ramp", "Palace", "B Apartments", "Short"],
    ct_win_conditions: &[
        "Window ve Short çaprazıyla Mid kontrolünü en az bir utility harcatmadan vermemek.",
        "A Ramp erken smoke/HE döngüsüyle T'nin tek dalgada siteye oturmasını engellemek.",
        "B Apartments erken ses bilgisini alıp hızlı Connector–Short rotasyonunu tetiklemek.",
    ],
    t_win_conditions: &[
        "Top Mid + Window smoke ile AWP'yi düşürüp Connector veya Short üzerinden split kurmak.",
        "A execute'ta CT Ticket ve Jungle/Stairs dumanlarını aynı pencerede indirip takas mesafesini korumak.",
        "B Apartments'ta bilgi vermeden birikip bench-van açısını çift flash ile kırmak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.mirage.mid_window",
            zone_label: "Mid / Window",
            keywords: &["mid", "middle", "top mid", "window", "catwalk", "connector", "short", "underpass"],
            early_cutoff_sec: 22.0,
            ct_tip: "Window/Connector açısını tek başına düz peeklemek yerine smoke arkasından bilgi al veya Short ile çapraz kur.",
            t_tip: "Top Mid'e Window smoke'u oturmadan kuru çıkma; Connector molly veya Catwalk flashı bekle.",
            drill_variants: [
                ("Mirage Mid İlk Temas Disiplini", "Top Mid/Window dumanı açılmadan kuru düello alma; 5 round boyunca yalnız flash veya smoke sonrası çık."),
                ("Window–Connector Çapraz Yenileme", "Aynı piksel açısına ikinci kez peek atma; Underpass veya Catwalk yüksekliğinden açı değiştirerek çık."),
                ("Mirage Mid Prefire & Counter-Strafe Seti", "Özel sunucuda Top Mid'den Window, Connector ve Catwalk açılarına 30 temiz A-D duruşlu prefire tekrarı yap."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.mirage.a_ramp",
            zone_label: "A Ramp / Palace",
            keywords: &["a ramp", "palace", "tetris", "stairs", "firebox", "a site"],
            early_cutoff_sec: 20.0,
            ct_tip: "Ramp ağzına erken çıkıp açıkta yakalanma; Stairs veya Ticket'tan çapraz takas açısı tut.",
            t_tip: "Ramp/Palace çıkışında CT-Jungle smoke gelmeden Tetris'e tek başına atlama.",
            drill_variants: [
                ("A Ramp Utility Zamanlaması", "Tetris çıkışı öncesi CT Ticket ve Jungle dumanlarının düşmesini bekle; ilk teması takım flashıyla aç."),
                ("Palace–Ramp Eşzamanlı Baskı", "Tek koridordan üst üste ölmek yerine Palace ve Ramp temasını aynı 2 saniyelik pencereye bağla."),
                ("A Site Retake & Crosshair Köşe Temizliği", "Tetris, Firebox ve Default köşelerini tek seferde açacak adım adım açı temizleme (slicing the pie) çalış."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.mirage.b_apps",
            zone_label: "B Apartments",
            keywords: &["apartments", "market", "van", "bench", "b short", "b site"],
            early_cutoff_sec: 22.0,
            ct_tip: "Apartments penceresini tek başına sabit açıdan tutma; jiggle ile bilgi alıp Market/Bench çaprazına çekil.",
            t_tip: "Apartments koridorunda yan yana dizilip aynı spray'e kurban gitme; pencereye pop-flash ile çık.",
            drill_variants: [
                ("B Apartments Pop-Flash Çıkışı", "Van ve Bench açısını kırmadan önce pencereden seken pop-flash kullan; ilk oyuncuyla en fazla 2 adım mesafe bırak."),
                ("Sessiz B Teması ve Ses Disiplini", "İlk 20 saniye adım sesi vermeden bilgi al; rakip erken utility attıysa hemen bekle ve patla."),
                ("Van–Bench Açı İzolasyonu", "Aynı anda Bench, Van ve Short'a açık kalma; önce Van üstünü temizleyip sola dön."),
            ],
        },
    ],
};

static INFERNO_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "inferno",
    display_name: "Inferno",
    timings: &[
        ("Banana / Car", "T Car ~8.5 sn · CT Car/Half-wall ~7.5 sn (erken utility savaşı 6–12 sn)"),
        ("Top Mid / Bracket", "CT Mid AWP ~7 sn · T Second Mid ~8 sn"),
        ("Apartments / Balcony", "T Balcony ~12 sn · CT Pit/Boiler ~10 sn"),
    ],
    key_zones: &["Banana", "Car", "Top Mid", "Second Mid", "Boiler", "Arch", "Pit", "Apartments"],
    ct_win_conditions: &[
        "Banana'da erken molly + HE değişimiyle T'yi Car arkasında yıpratıp B'de 1 oyuncuyu serbest bırakmak.",
        "Arch/Library rotasyon hattını kaybetmeden Mid'den gelen ikili baskıyı Pit çaprazıyla kırmak.",
        "B execute sırasında CT ve Coffins dumanlarının içine agresif değil takas odaklı oynamak.",
    ],
    t_win_conditions: &[
        "İlk 20 saniyede Banana kontrolünü alıp CT'yi iki kişi tutmaya zorlamak, sonra split seçeneğini açmak.",
        "Bracket/Short çıkışı öncesi Arch veya Library dumanını netleştirip Pit oyuncusunu izole etmek.",
        "Son 25 saniyeye kalmadan execute kararı verip utility zincirini kesintisiz kullanmak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.inferno.banana",
            zone_label: "Banana",
            keywords: &["banana", "car", "logs", "sandbags", "half wall", "coffins", "construction", "b site"],
            early_cutoff_sec: 20.0,
            ct_tip: "Banana erken molly/HE döngüsünden sonra Car önünde kuru kalma; ilk temastan sonra Sandbags veya Site'a geri basamak kur.",
            t_tip: "İlk 12 saniyede CT HE ve molly'sine koşma; önce anti-rush utility'yi harcat, sonra flashla Car al.",
            drill_variants: [
                ("Inferno Banana Erken Utility Protokolü", "Maçın ilk 15 saniyesinde Banana ağzına kuru yürüme; önce CT yanıcısının sönmesini bekle ve duvar üstü flash ile çık."),
                ("Banana İkili Takas & Geri Basamak", "Car önünü tek başına tutmaya çalışma; bir oyuncu yakın duvarı tutarken diğeri Logs/Half-wall'dan takas veya flash açsın."),
                ("Banana Kademeli Açı Temizleme", "Loglardan Car, Sandbags ve CT köşesine kadar her açıyı tek tek jiggle peek ile yoklayarak ilerle."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.inferno.mid_bracket",
            zone_label: "Mid / Bracket",
            keywords: &["top mid", "second mid", "lower mid", "mid", "middle", "bracket", "arch", "boiler", "library"],
            early_cutoff_sec: 22.0,
            ct_tip: "Top Mid AWP açısını ikinci kez aynı yerden tekrarlama; bir atış veya jiggle sonrası Arch/Boiler içine çekil.",
            t_tip: "Second Mid veya Ramp'tan Bracket'a smoke/flash olmadan çıkma; Arch ve Pit çaprazına düşme.",
            drill_variants: [
                ("Top Mid Kuru Peek Yasağı", "Mid Ramp'tan çıkarken Arch/Moto yönüne smoke veya flash atmadan görünür olma."),
                ("Boiler–Short Split Eşzamanlaması", "Second Mid'den gelen oyuncu Boiler'ı temizlerken Mid grubu aynı saniyede Short'a baskı kursun."),
                ("Arch & Pit Crosshair Yerleşimi", "Bracket çıkışında nişangâhı duvar dibi yerine kafa hizasında Long/Arch açısına kilitli taşı."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.inferno.apps_pit",
            zone_label: "Apartments / Pit",
            keywords: &["apartments", "balcony", "pit", "graveyard", "a site"],
            early_cutoff_sec: 25.0,
            ct_tip: "Balcony veya Boiler'ı tek başına pushlama; Pit derin açısında bilgi bekleyip flash sonrası çık.",
            t_tip: "Apartments balkonundan Short desteği olmadan atlama; Pit oyuncusunu molly veya flashla yerinden oynat.",
            drill_variants: [
                ("Balkon–Short Eşzamanlı A Girişi", "Apartments balkonundan yalnız atlama; Short grubun Pit molly'sini attığı anda çık."),
                ("Pit Oyuncusuna Karşı Flash & Molly", "Site girişinde Pit'i körlemeden veya yakmadan Site'a atlama."),
                ("Inferno A Site Yakın Mesafe Takibi", "Apartments merdiven ve koridor açılarını düşük hassasiyetle kafa hizasında tarayarak ilerle."),
            ],
        },
    ],
};

static DUST2_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "dust2",
    display_name: "Dust II",
    timings: &[
        ("A Long Doors", "T Long Doors ~7 sn · CT Corner/Pit ~9 sn (ilk flash savaşı 7–11 sn)"),
        ("Mid Doors", "AWP ilk görüş ~3.5 sn (spawn'a bağlı anlık)"),
        ("B Tunnels", "T Upper Tunnel ~8.5 sn · CT B Site ~9 sn"),
        ("A Short / Catwalk", "T Xbox–Catwalk ~13 sn · CT Short ~9 sn"),
    ],
    key_zones: &["A Long", "Long Doors", "Pit", "Mid Doors", "Xbox", "A Short", "Upper Tunnels", "B Site"],
    ct_win_conditions: &[
        "A Long kapı kontrolünü erken takım flashı ve ikili çaprazla kaybetmemek.",
        "Mid kapıdan geçiş bilgisini alıp Short/B split zamanlamasını önceden okumak.",
        "B Tünel çıkışında tek açıdan değil Site–Window–Car üçgeninden çapraz ateş kurmak.",
    ],
    t_win_conditions: &[
        "Spawn uygunsa çift flashla Long kontrolünü alıp Pit'i güvenceye bağlamak.",
        "Xbox smoke ile Mid AWP görüşünü kapatıp Catwalk'tan Short split kurmak.",
        "Long ve Short baskısını aynı 3 saniyeye denk getirip A Site savunmasını bölmek.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.dust2.a_long",
            zone_label: "A Long / Doors",
            keywords: &["long", "a long", "long doors", "outside long", "pit", "blue"],
            early_cutoff_sec: 18.0,
            ct_tip: "Long kapıyı erken flash desteği olmadan tek başına tutma; köşe dumanı/yanıcısı atıp Pit'e yerleş.",
            t_tip: "Spawn kötüyken kapıdan kuru çıkma; arkadaşının kapı üstü takım flashını isteyip ikili çık.",
            drill_variants: [
                ("Long Doors Takım Flashı Disiplini", "Spawn 1–2 değilse Long kapıdan ilk çıkan olma; kapı üstü yüksek flashı bekleyip trader ile çift çık."),
                ("Pit Kontrolü & Cross Smoke", "Long açısını aldıktan sonra Pit içinde tek başına kalma; A Cross dumanıyla Short grubuyla bağlan."),
                ("Long Uzak Mesafe İlk Mermi Kontrolü", "Long mesafesinde sprey yerine 2–3 mermilik counter-strafe burst atışları çalış."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.dust2.mid",
            zone_label: "Mid / Doors",
            keywords: &["mid", "middle", "mid doors", "top mid", "xbox", "lower tunnels"],
            early_cutoff_sec: 16.0,
            ct_tip: "Mid kapıdan agresif kuru peek tekrarlama; geçişi smoke veya jiggle ile kapat.",
            t_tip: "Top Mid'de AWP hattına kuru yürüme; Xbox smoke'u kurmadan Catwalk'a yönelme.",
            drill_variants: [
                ("Xbox Smoke & Catwalk Geçişi", "Top Mid'de erken AWP yememek için her defaultta Xbox smoke atıp Mid kapıyı kapat."),
                ("Mid Kapı Sabit Açıdan Kaçınma", "Round başında Mid kapı aralığında 2 saniyeden fazla durma; bilgi aldıysan hemen yön değiştir."),
                ("Lower Tunnels–Mid Split", "Mid baskısını Lower Tunnels zamanlamasıyla birleştirip B kapı veya Short rotasyonunu cezalandır."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.dust2.a_short",
            zone_label: "A Short / Catwalk",
            keywords: &["short", "catwalk", "a ramp", "extended a", "goose", "a site"],
            early_cutoff_sec: 24.0,
            ct_tip: "Short merdivenlerinde tek açıya kilitlenme; Site/Goose yüksekliğinden baş gösterip geri düş.",
            t_tip: "Catwalk köşesini CT smoke ve Goose/Site flashı atmadan zorlama.",
            drill_variants: [
                ("Short Çıkışı Flash & Smoke Seti", "Catwalk dönemecinden çıkmadan A Site üzerine yüksek flash ve CT/Long cross dumanı hazırla."),
                ("Long–Short Eşzamanlı A Sıkıştırması", "Short'tan tek kolla girmek yerine Long veya Mid sesini bekleyip iki açıdan aynı anda bas."),
                ("Goose & Ramp Kafa Hizası", "Short çıkışında yükseklik farkını hesaba katarak nişangâhı Goose ve Ramp kafa çizgisine kaldır."),
            ],
        },
    ],
};

static ANCIENT_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "ancient",
    display_name: "Ancient",
    timings: &[
        ("Mid / Red", "CT Mid ~7.5 sn · T Elbow/Mid ~8 sn (erken HE/molly 6–10 sn)"),
        ("B Cave / Ramp", "T B Ramp ~7.5 sn · CT Cave/Pillar ~9 sn"),
        ("A Main / Donut", "T A Main ~9 sn · CT Donut/Temple ~8.5 sn"),
    ],
    key_zones: &["Mid", "Donut", "Elbow", "Cave", "B Main", "A Main", "Temple"],
    ct_win_conditions: &[
        "Mid erken HE + molly paketini boşa harcamadan Red/Mid hakimiyetini tutmak.",
        "Cave ve Lane arasındaki geçişi kapatıp B'de yakın mesafe takas üçgeni kurmak.",
        "Donut'tan A'ya sarkabilecek splitleri Temple veya CT çaprazıyla engellemek.",
    ],
    t_win_conditions: &[
        "Mid Red smoke ve Elbow flashıyla CT erken utility'sini aşıp Donut veya Cave'e bağlanmak.",
        "B Ramp/Lane girişinde Cave'i molly/smoke ile izole edip Dark–Pillar'ı hızlı temizlemek.",
        "A Main execute'unda Temple ve Donut dumanlarını aynı anda indirip CT'yi site dışına itmek.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.ancient.mid_donut",
            zone_label: "Mid / Donut",
            keywords: &["mid", "middle", "donut", "elbow", "house", "red"],
            early_cutoff_sec: 19.0,
            ct_tip: "Mid başlangıcında T'nin erken HE/molly yağmuruna açık kalma; House/Donut kenarından flashla karşıla.",
            t_tip: "Elbow'dan Mid'e CT Red dumanı oturmadan çıkma; erken CT HE'sine zaman kaybetmeden bekle.",
            drill_variants: [
                ("Ancient Mid Erken HE Hasarından Kaçınma", "Round ilk 8 saniyesinde Mid kapıya koşup bedava hasar yeme; Red smoke + flash sonrası tempoyu kur."),
                ("Donut Split Zamanlaması", "Mid kontrolünü aldıktan sonra Donut içine tek başına dalma; A Main grubunun sesini bekle."),
                ("Mid–Elbow Açı Temizliği", "Red, Cubby ve Donut girişlerini kafa hizasında jiggle peek ile tarayarak ilerle."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.ancient.cave_b",
            zone_label: "Cave / B Main",
            keywords: &["cave", "b main", "lane", "pillar", "pillars", "b site", "ramp"],
            early_cutoff_sec: 22.0,
            ct_tip: "Cave ağzında flashsız tek başına kalma; B Site Pillar/Dark ile sesli çapraz kur.",
            t_tip: "B Ramp/Lane'den Cave kontrolü veya Cave smoke olmadan doğrudan Site'a koşma.",
            drill_variants: [
                ("B Cave İzolasyon Smoke & Molly", "B girişi öncesi Cave veya Dark köşesini yanıcıyla temizle; Pillar etrafında takas mesafesinde kal."),
                ("Lane–Cave İkili Baskı", "Tek koridordan üst üste B zorlamak yerine bir oyuncuyu Lane, iki oyuncuyu Cave hattına bağla."),
                ("B Pillar Yakın Takas Çalışması", "B Site içindeki dar açılarda ilk oyuncunun 2 adım arkasında kalıp Pillar takasını kaçırma."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.ancient.a_main",
            zone_label: "A Main / Temple",
            keywords: &["a main", "temple", "a long", "a site"],
            early_cutoff_sec: 23.0,
            ct_tip: "A Main ağzını erken agresifle kaybedip Temple'ı boş bırakma; site köşesinden bilgi al.",
            t_tip: "A Main'den Temple ve Donut dumanı düşmeden tek başına çıkma.",
            drill_variants: [
                ("A Main Çift Smoke Execute", "A girişinde Temple ve Donut dumanlarını aynı 3 saniyede indirip siteyi ikiye böl."),
                ("A Main–Donut Eşzamanlaması", "A Main'de sıkışıp kalma; Donut tehdidini gösterip CT'nin nişangâhını iki yöne çevir."),
                ("Temple & Boost Açı Hizası", "A Main çıkışında soldaki boost ve Temple kafa açılarını tek tek temizle."),
            ],
        },
    ],
};

static ANUBIS_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "anubis",
    display_name: "Anubis",
    timings: &[
        ("Water / Canal", "T Canal ~8 sn · CT Connector/A ~9 sn"),
        ("Mid / Bridge", "T Bridge ~7 sn · CT Mid Doors ~7.5 sn"),
        ("B Main", "T B Main ~8.5 sn · CT B Pillar/Palace ~8.5 sn"),
    ],
    key_zones: &["Water", "Canal", "Mid", "Connector", "Bridge", "A Main", "B Main", "Heaven"],
    ct_win_conditions: &[
        "Mid ve Water kontrolünü erken bilgiyle tutup A–B arasındaki kısa T rotasyonlarını kesmek.",
        "Connector kapısını tutarak B Main'e gelen ikili baskıları engellemek.",
        "A Site'ta Heaven + Plateau çaprazıyla T'nin açık alana yayılmasını yavaşlatmak.",
    ],
    t_win_conditions: &[
        "Water ve Connector baskısıyla CT'yi iki site arasında erken rotasyona zorlamak.",
        "B Main execute'unda Palace/Street ve Connector dumanlarıyla Pillar arkasını yakmak.",
        "Canal–A Main splitinde su altı ve üstü açılarını eşzamanlı kırmak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.anubis.water_canal",
            zone_label: "Water / Canal",
            keywords: &["water", "canal", "walkway", "street", "boat"],
            early_cutoff_sec: 21.0,
            ct_tip: "Canal/Water içine bilgi almadan atlama; Connector kapısından dinleyip flash ile çık.",
            t_tip: "Suya atladıktan sonra Connector ve A Walkway açılarına aynı anda açık kalma; önce Connector'ı dumanla.",
            drill_variants: [
                ("Water–Connector Duman Disiplini", "Suya indikten sonra A veya B'ye geçmeden önce Connector ağzını smoke veya molly ile mühürle."),
                ("Canal–A Main Çift Kol", "Canal'dan tek başına A'ya zorlamak yerine A Main grubunun utility'siyle eşzamanlı çık."),
                ("Su İçi Ses & Crosshair Kontrolü", "Suya iniş anında ayak sesini kontrol et ve Connector kapı yüksekliğine ön nişan al."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.anubis.mid",
            zone_label: "Mid / Connector",
            keywords: &["mid", "middle", "mid doors", "bridge", "connector"],
            early_cutoff_sec: 18.0,
            ct_tip: "Mid kapıyı tek başına kuru tutma; Bridge üstü flash veya Water desteğiyle bilgi al.",
            t_tip: "Bridge'ten Mid kapıya kuru peek atma; House/Mid smoke sonrası Connector baskısı kur.",
            drill_variants: [
                ("Bridge Üstü Mid Smoke Seti", "Mid düellosunu AWP'ye karşı kuru oynama; Bridge üzerinden CT Mid kapıyı dumanlayıp ilerle."),
                ("Mid–B Connector Sıkıştırması", "Mid kontrolünü aldıktan sonra bekleme; Connector'dan B Main grubunu bağla."),
                ("Mid Çift Kapı Counter-Strafe", "Mid kapı aralığındaki açıları kısa jiggle ve temiz A-D duruşla yokla."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.anubis.b_main",
            zone_label: "B Main",
            keywords: &["b main", "main", "bricks", "pillar", "back of b", "b site"],
            early_cutoff_sec: 22.0,
            ct_tip: "B Main ağzında erken tek kalıp düşme; Pillar arkasında takım arkadaşının takas açısını koru.",
            t_tip: "B Main'den Palace/Street smoke ve Pillar molly olmadan çıkma.",
            drill_variants: [
                ("B Main Pillar Molly & Palace Smoke", "B girişinde Palace/CT dumanını ve Pillar arkasını yakmadan Site'a adım atma."),
                ("Contact B Sessiz Yaklaşım", "Utility azsa B Main ağzına sessiz yaklaş, ilk temasta çift flashla Pillar takasını kır."),
                ("B Site Geniş Açı Tarama", "B Main çıkışında sağdaki yakın köşeden sol Palace'a sırayla kafa hizasında tarama yap."),
            ],
        },
    ],
};

static NUKE_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "nuke",
    display_name: "Nuke",
    timings: &[
        ("Outside / Yard", "CT Garage/Red ~8 sn · T Silo/Outside ~8.5 sn"),
        ("Ramp / Radio", "T Radio ~8.5 sn · CT Ramp ~8 sn"),
        ("Hut / Squeaky (A)", "T Lobby/Squeaky ~7 sn · CT Hut/Heaven ~7.5 sn"),
    ],
    key_zones: &["Outside", "Garage", "Secret", "Ramp", "Hut", "Squeaky", "Heaven", "Main"],
    ct_win_conditions: &[
        "Outside'da Secret geçişini smoke duvarı arkasında tek bir oyuncuyla değil Garage + Heaven bilgisiyle okumak.",
        "A Site'ta Hut ve Squeaky kapı seslerini alıp Main/Heaven çaprazıyla çift kapı patlamasını kırmak.",
        "Ramp oyuncusunu düşürtmeden alt kata geçişleri kontrol altında tutmak.",
    ],
    t_win_conditions: &[
        "Outside 2-smoke duvarıyla Garage görüşünü kesip Secret üzerinden B'de sayı üstünlüğü kurmak.",
        "Hut + Squeaky + Main aynı anda patlatıldığında Heaven ve Rafters'ı yanıcı/flash ile boğmak.",
        "Ramp oyuncusunu yakın flash ve molly ile düşürüp alt site'ı çift koldan almak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.nuke.outside",
            zone_label: "Outside / Secret",
            keywords: &["outside", "yard", "garage", "silo", "secret"],
            early_cutoff_sec: 20.0,
            ct_tip: "Outside'da ilk smoke düştüğünde rastgele açık alana koşma; Garage veya Main'den çapraz bilgi tut.",
            t_tip: "Outside smoke duvarı kurulmadan Garage ve Heaven hattına çıkma.",
            drill_variants: [
                ("Outside 2-Smoke Duvar Disiplini", "Yard geçişinde Garage ve Heaven görüşünü kesen iki dumanı atmadan Secret merdivenine inme."),
                ("Garage–Main Çapraz Bilgi Oyunu", "Outside'da smoke arkası push aramak yerine Garage köşesinden Secret iniş sesini takip et."),
                ("Nuke Outside Uzak Menzil İlk Atış", "Red Box ve Garage mesafesinde tam duruşlu tek/ikili tap atış disiplini çalış."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.nuke.ramp",
            zone_label: "Ramp / Radio",
            keywords: &["ramp", "radio", "trophy", "hell", "b site"],
            early_cutoff_sec: 20.0,
            ct_tip: "Ramp kutusu önünde utility atmadan sabit kalma; ilk temastan sonra Headshot veya B kapısına düş.",
            t_tip: "Radio'dan Ramp'a smoke veya derin flash atmadan çıkma; yakın köşe avantajını CT'ye verme.",
            drill_variants: [
                ("Radio'dan Ramp Temizleme Flashı", "Ramp açısına çıkmadan önce duvar üstü flash ve kutu arkası yanıcıyla CT'yi oynat."),
                ("Ramp İkili Takas Mesafesi", "Ramp agresifliğinde ilk oyuncunun arkasında 2 adım mesafede ikinci silah hazır dursun."),
                ("Yükseklik Farkı Crosshair Kontrolü", "Ramp eğiminde nişangâhın aşağı kaymasını önlemek için kutu üstü ve alt kat seviyelerini ayrı çalış."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.nuke.a_site",
            zone_label: "Hut / Squeaky / A",
            keywords: &["hut", "squeaky", "lobby", "heaven", "rafters", "mini", "main", "a site"],
            early_cutoff_sec: 20.0,
            ct_tip: "Hut üstünde veya Heaven'da tek başına iki kapıya açık kalma; A Main ve Rafters ile çapraz tut.",
            t_tip: "Squeaky veya Hut'tan tek başına A'ya atlama; kapıları Main/Heaven flashıyla aynı saniyede aç.",
            drill_variants: [
                ("Hut–Squeaky Eşzamanlı A Patlaması", "Squeaky kapısı açıldığı an Hut ve Main çıkışlarını tek 2 saniyelik pencerede birleştir."),
                ("Heaven & Rafters Dikey Kontrol", "A girişinde yer seviyesini aldıktan hemen sonra nişangâhı Rafters ve Heaven yüksekliğine kaldır."),
                ("Hut Çıkış Utility Seti", "Lobby'den çatı camı kırıp Heaven/Main üzerine flash veya smoke düşürmeden Hut'a basma."),
            ],
        },
    ],
};

static OVERPASS_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "overpass",
    display_name: "Overpass",
    timings: &[
        ("Water / B Short", "T Water ~9 sn · CT Short/Water ~8 sn (ilk çarpışma 8–12 sn)"),
        ("Bathrooms / Fountain", "T Fountain ~7 sn · CT Bathrooms ~8 sn"),
        ("Monster / B Site", "T Monster ~9 sn · CT B Pillar/Heaven ~8.5 sn"),
    ],
    key_zones: &["Bathrooms", "A Long", "Connector", "Water", "B Short", "Monster", "Heaven"],
    ct_win_conditions: &[
        "Bathrooms ve Connector kontrolünü erken ekipmanla koruyup T'nin A split seçeneğini kısmak.",
        "B Short/Water hattını agresif değil geri basamaklı (Heaven–Site) tutmak.",
        "A Bank ve Long arasındaki görüşü bilgi olmadan kaybetmemek.",
    ],
    t_win_conditions: &[
        "Fountain–Water kontrolünü alıp B'yi Short ve Monster iki kolundan sıkıştırmak.",
        "Bathrooms'u erken alıp A Long'dan gelecek rotasyonu Bank/Truck dumanlarıyla kesmek.",
        "Connector merdiven bilgisini alıp geç roundda zıt site rotasyonunu cezalandırmak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.overpass.connector",
            zone_label: "Connector / Fountain",
            keywords: &["connector", "fountain", "stairs", "party", "playground"],
            early_cutoff_sec: 20.0,
            ct_tip: "Connector alt merdivende tek başına kuru bekleme; Bathrooms takım arkadaşınla aynı anda bilgi al.",
            t_tip: "Fountain ve Connector kapılarını flashsız geçme; CT erken pushunu bekleyip yakala.",
            drill_variants: [
                ("Connector Erken Push Kontrolü", "İlk 15 saniyede Fountain/Party içinde acele etme; CT'nin Bathrooms veya Connector agresifini sesle yakala."),
                ("Fountain–Connector Çiftli Baskı", "Connector kapısını tek başına açma; bir kişi Fountain üstünü tutarken ikili gir."),
                ("Bathrooms–Connector Açı Tarama", "Merdiven ve kapı geçişlerinde yakın köşe açılarını counter-strafe ile tek tek kes."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.overpass.water_b",
            zone_label: "Water / B Short",
            keywords: &["water", "short", "monster", "pillar", "heaven", "b site"],
            early_cutoff_sec: 21.0,
            ct_tip: "Water içine düşüp geri çıkamama hatasına düşme; ilk temasta yanıcı atıp Pillar/Heaven'a dön.",
            t_tip: "Water'a Short dumanı veya Heaven yanıcısı olmadan koşma.",
            drill_variants: [
                ("Water–B Short Çift Smoke & Molly", "Water'ı aldıktan sonra Heaven ve Bridge/CT dumanını atmadan Monster grubuyla siteye basma."),
                ("Monster–Short B Sıkıştırması", "Monster'dan tek kolda ezilmek yerine Short'tan gelecek çapraz ateşi bekle."),
                ("Pillar & Toxic Açı Temizliği", "B Site girişinde Pillar ve Toxic köşelerini tek başına değil trader ile birlikte aç."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.overpass.a_long",
            zone_label: "Bathrooms / A Long",
            keywords: &["bathrooms", "a long", "long", "bank", "truck", "a site"],
            early_cutoff_sec: 23.0,
            ct_tip: "Long/Park'ta AWP veya tüfekle ikinci kez aynı ağaca çıkma; Bathrooms düşerse Bank içine çekil.",
            t_tip: "Bathrooms ve Long çıkışında Bank/Truck smoke düşmeden açık alana yürüme.",
            drill_variants: [
                ("Bathrooms–Long A Split Zamanlaması", "Bathrooms kontrolünden sonra Long'daki arkadaşınla Bank/Truck dumanlarını eşzamanla."),
                ("A Long Park Erken Temas Disiplini", "Park çıkışında CT AWP açısına flashsız bakma; önce Bathroom baskısıyla AWP'yi oynat."),
                ("Bank & Dice Crosshair Yerleşimi", "Bathrooms çıkışında Truck, Bank ve Site açılarına ayrı kafa çizgileriyle pre-aim al."),
            ],
        },
    ],
};

static TRAIN_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "train",
    display_name: "Train",
    timings: &[
        ("Ivy", "CT Ivy ~7 sn · T Ivy ~8 sn"),
        ("A Main / T-Main", "T A Main ~8 sn · CT Olof/E-box ~9 sn"),
        ("Popdog / Ladder", "T Popdog ~10 sn · CT Ladder/A ~9.5 sn"),
        ("B Halls", "T Upper/Lower ~10 sn · CT B Site ~9 sn"),
    ],
    key_zones: &["Ivy", "A Main", "Popdog", "Connector", "B Halls", "Upper", "Lower"],
    ct_win_conditions: &[
        "Ivy uzak hattını erken kaybetmeden A Yard tren aralarıyla çapraz kurmak.",
        "Popdog düşüşünü ses ve utility ile kontrol edip A Main'e odaklanmak.",
        "B Upper ve Lower girişlerini Connector hızlı rotasyonuyla karşılamak.",
    ],
    t_win_conditions: &[
        "Ivy + A Main + Popdog en az iki koldan aynı anda A Yard savunmasını bölmek.",
        "B execute'ta Upper ve Lower çıkışlarını eşzamanlayıp CT/Connector dumanlarını kesintisiz kurmak.",
        "Tren aralarındaki yakın açılarda takas mesafesini 2 adımın içinde tutmak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.train.ivy",
            zone_label: "Ivy",
            keywords: &["ivy", "alley"],
            early_cutoff_sec: 19.0,
            ct_tip: "Ivy köşesinde ilk atıştan sonra aynı pikseli tekrarlama; arka tren veya Hell açısına çekil.",
            t_tip: "Ivy koridorunda CT AWP açısına utility atmadan yürüme.",
            drill_variants: [
                ("Ivy Köşe Flash & Smoke Disiplini", "Ivy çıkışında CT AWP açısını dumanla veya köşe üstü flashla bozmadan kuru peek atma."),
                ("Ivy–A Main Çift Kol Sıkıştırması", "Ivy'de tek başına siteye yürümek yerine A Main grubuyla eşzamanlı temasa gir."),
                ("Ivy Uzak Hat İlk Mermi Kontrolü", "Uzun mesafede sprey yerine kısa counter-strafe burst atışlarıyla köşe kontrolü al."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.train.popdog",
            zone_label: "Popdog / Ladder",
            keywords: &["popdog", "ladder", "ladder room", "a main", "a site"],
            early_cutoff_sec: 21.0,
            ct_tip: "Popdog üstüne utility atmadan kafa gösterme; ses alıp E-box veya tren arkasına düş.",
            t_tip: "Popdog'dan aşağı yalnız atlama; A Main sesini veya flashını bekleyip birlikte in.",
            drill_variants: [
                ("Popdog–A Main Eşzamanlı Giriş", "Popdog inişini A Main çıkışı ve Connector smoke'uyla aynı 2 saniyeye denk getir."),
                ("A Yard Tren Arası Takas Disiplini", "Tren aralarından geçerken arkadaşınla aynı vagon kenarından sırayla değil çapraz açıyla çık."),
                ("Yakın Köşe & E-Box Pre-Aim", "A Main ve Popdog çıkışlarında tren üstü/altı ve E-box açılarını tek tek temizle."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.train.b_halls",
            zone_label: "B Halls / Connector",
            keywords: &["b halls", "upper", "lower", "connector", "b site"],
            early_cutoff_sec: 22.0,
            ct_tip: "B rampasında Upper ve Lower'a aynı anda açık durma; birini smoke/molly ile kapatıp diğerini tut.",
            t_tip: "B execute'ta Lower'dan Upper desteği olmadan çıkma; Connector'ı dumanla kes.",
            drill_variants: [
                ("Upper–Lower Eşzamanlı B Split", "Lower çıkışıyla Upper baskısını aynı saniyeye bağla; Connector ağzını smoke ile kapat."),
                ("B Halls Yakın Mesafe Flash", "B kapılarından çıkmadan önce rampa arkası flashla site tutucuyu geri it."),
                ("B Vagon Arkası Pozisyon Temizliği", "B Site içindeki vagon altları ve arka köşeleri sistematik açı taramasıyla temizle."),
            ],
        },
    ],
};

static VERTIGO_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "vertigo",
    display_name: "Vertigo",
    timings: &[
        ("A Ramp", "T Ramp ~6.5 sn · CT Ramp/Sandbags ~7 sn (ilk ses ve yanıcı 6–10 sn)"),
        ("Mid / Elevator", "CT Mid ~8 sn · T Mid ~8.5 sn"),
        ("B Stairs", "T B Stairs ~8.5 sn · CT B Site ~8 sn"),
    ],
    key_zones: &["A Ramp", "Sandbags", "Side", "Mid", "Elevator", "B Stairs", "CT Spawn"],
    ct_win_conditions: &[
        "A Ramp erken yanıcı/HE rotasyonunu koordine edip Sandbags arkasından düşmemek.",
        "Mid bağlantısını kaybetmeden B ve A arasındaki hızlı rotasyonu korumak.",
        "B Stairs çıkışında smoke arkasından gelenleri Site–Generator çaprazıyla durdurmak.",
    ],
    t_win_conditions: &[
        "A Ramp utility savaşını kazanıp Side/Headshot dumanlarıyla siteye yerleşmek.",
        "Mid kontrolüyle Elevator ve B bağlantısını açıp iki koldan split kurmak.",
        "B Stairs execute'unda tek sıra dizilmeden flashlarla hızlı takas almak.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.vertigo.a_ramp",
            zone_label: "A Ramp",
            keywords: &["a ramp", "ramp", "sandbags", "a site", "side"],
            early_cutoff_sec: 18.0,
            ct_tip: "Ramp kutusu önünde her round aynı timing ile kafa gösterme; Sandbags arkasından smoke/flash ile oyna.",
            t_tip: "A Ramp çıkışında CT yanıcı ve HE yağmuruna kuru koşma; Sandbags üstünü flashla kır.",
            drill_variants: [
                ("A Ramp Erken Utility Sabrı", "İlk 10 saniyede Ramp merdivenine koşup HE/molly yeme; utility sönerken takım flashıyla çık."),
                ("Sandbags–Side Smoke & Takas", "Ramp'ı aldıktan sonra Side/Heaven hattını dumanla kesip ikili takasla siteye otur."),
                ("Vertigo Ramp Yükseklik Pre-Aim", "Ramp eğiminde Sandbags ve Yellow üstü kafa hizalarını özel sunucuda tekrar et."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.vertigo.mid",
            zone_label: "Mid / Elevator",
            keywords: &["mid", "middle", "elevator"],
            early_cutoff_sec: 20.0,
            ct_tip: "Mid pencere/koridorunu tek başına açık tutma; Elevator tarafından flash desteğiyle bilgi al.",
            t_tip: "Mid'e Elevator ve B bağlantısı kontrol edilmeden çıkma.",
            drill_variants: [
                ("Mid Smoke & Elevator Baskısı", "Mid çıkışında B bağlantısını veya Elevator görüşünü dumanla böl."),
                ("Mid–A/B Geçiş Zamanlaması", "Mid kontrolünü aldıktan sonra bekleme; hemen Elevator veya B kapıya bağlan."),
                ("Mid Yakın–Orta Mesafe Counter-Strafe", "Dar Mid duvar çıkışlarında tam duruşlu jiggle ve prefire çalış."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.vertigo.b_stairs",
            zone_label: "B Stairs",
            keywords: &["stairs", "b main", "b site", "generator"],
            early_cutoff_sec: 21.0,
            ct_tip: "Merdiven ağzında düşme riski almadan Generator/Site arkasından çapraz tut.",
            t_tip: "B merdivenlerinden flash veya Mid baskısı olmadan tek dosya halinde çıkma.",
            drill_variants: [
                ("B Merdiven Pop-Flash & Smoke", "B merdiven çıkışında CT/Generator dumanı ve merdiven üstü flash olmadan ilk açıyı zorlama."),
                ("Mid–B Stairs Çapraz Execute", "B merdivenini Mid bağlantısıyla aynı saniyeye denk getirip tek açı savunmasını kır."),
                ("Merdiven Çıkışı 180° Açı Temizliği", "Stairs tepesinde sağ/sol yakın köşeleri tek seferde tarayacak fare hareketini çalış."),
            ],
        },
    ],
};

static CACHE_PLAYBOOK: MapPlaybook = MapPlaybook {
    key: "cache",
    display_name: "Cache",
    timings: &[
        ("Mid / Boost / Vent", "CT Mid/Whitebox ~7.5 sn · T Mid Garage ~8 sn"),
        ("A Main / Squeaky", "T A Main ~8 sn · CT Quad/Forklift ~9 sn"),
        ("B Main / Checkers", "T B Main ~9 sn · CT Checkers/Site ~9 sn"),
    ],
    key_zones: &["Mid", "Vent", "Highway", "A Main", "Squeaky", "Quad", "B Main", "Checkers"],
    ct_win_conditions: &[
        "Mid ve Vent kontrolünü boşa vermeyip A–B rotasyon hızını korumak.",
        "A Main çıkışında Quad ve Forklift çaprazını erken smoke ile desteklemek.",
        "Checkers alt/üst kontrolünü B Site ile sesli iletişimde tutmak.",
    ],
    t_win_conditions: &[
        "Mid Garage smoke/flash ile Whitebox'ı alıp Highway veya Vent split kurmak.",
        "A Main + Squeaky baskısını Forklift/Quad dumanlarıyla eşzamanlamak.",
        "Checkers kontrolünü aldıktan sonra Vent veya B Main'den B'yi ikiye bölmek.",
    ],
    zone_watches: &[
        MapZoneWatch {
            rule_id: "map.cache.mid_vent",
            zone_label: "Mid / Vent",
            keywords: &["mid", "middle", "vent", "vents", "boost", "highway", "whitebox", "garage"],
            early_cutoff_sec: 19.0,
            ct_tip: "Mid Z/Whitebox açısını aynı yerde kalarak tutma; Boost tehdidine karşı Vent veya Highway ile bilgi paylaş.",
            t_tip: "Mid Garage'dan Whitebox ve Boost açılarına smoke/flash olmadan çıkma.",
            drill_variants: [
                ("Mid Garage Utility Çıkışı", "Mid'e çıkarken Z/Whitebox üzerine smoke veya flash düşürmeden kuru peek atma."),
                ("Vent–Highway Split Bağlantısı", "Mid kontrolünü aldıktan sonra açık alanda oyalanma; Vent veya Highway'den bir siteye bağlan."),
                ("Boost & Whitebox Kafa Hizası", "Mid çıkışında Boost yüksekliği ile Whitebox arasındaki dikey hiza farkını çalış."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.cache.a_main",
            zone_label: "A Main / Squeaky",
            keywords: &["a main", "squeaky", "quad", "forklift", "nbk", "a site"],
            early_cutoff_sec: 21.0,
            ct_tip: "A Main ağzında erken tek kalma; Forklift veya Quad arkasından ses alıp flashla çık.",
            t_tip: "A Main'den Quad/Forklift dumanı ve Squeaky eşzamanlaması olmadan tek başına atlama.",
            drill_variants: [
                ("A Main–Squeaky Çift Kapı Girişi", "Squeaky kapısı ve A Main çıkışını aynı 2 saniyelik pencerede flashla birleştir."),
                ("Forklift & Quad Duman Seti", "A execute'ta Truck/Forklift görüşünü kesmeden site ortasına koşma."),
                ("NBK & Quad Yakın Temas Kontrolü", "A Main çıkışında yakın sol NBK ve sağ Quad köşelerini sırayla temizle."),
            ],
        },
        MapZoneWatch {
            rule_id: "map.cache.b_main",
            zone_label: "B Main / Checkers",
            keywords: &["b main", "checkers", "sunroom", "heaven", "b site"],
            early_cutoff_sec: 22.0,
            ct_tip: "Checkers içinde yalnız düşme; Headshot/Heaven ile sesli çapraz oyna.",
            t_tip: "Checkers kontrolünü aldıktan sonra Heaven/Site dumanı olmadan B'ye atlama.",
            drill_variants: [
                ("Checkers–B Main İkili Baskı", "Checkers açısını Vent veya Sunroom flashıyla kır; B Main grubunla aynı anda siteye gir."),
                ("B Heaven & Tree Smoke Disiplini", "B girişinde CT/Heaven görüşünü kapatmadan açık alana çıkma."),
                ("Checkers Yakın Açı Tarama", "Checkers çıkışında yakın kutu ve rampa köşelerini counter-strafe ile kes."),
            ],
        },
    ],
};

static ALL_PLAYBOOKS: [&MapPlaybook; 10] = [
    &MIRAGE_PLAYBOOK,
    &INFERNO_PLAYBOOK,
    &DUST2_PLAYBOOK,
    &ANCIENT_PLAYBOOK,
    &ANUBIS_PLAYBOOK,
    &NUKE_PLAYBOOK,
    &CACHE_PLAYBOOK,
    &OVERPASS_PLAYBOOK,
    &TRAIN_PLAYBOOK,
    &VERTIGO_PLAYBOOK,
];

pub fn all_map_playbooks() -> &'static [&'static MapPlaybook] {
    &ALL_PLAYBOOKS
}

pub fn get_map_playbook(map_name: &str) -> Option<&'static MapPlaybook> {
    let key = normalize_map_key(map_name);
    ALL_PLAYBOOKS.iter().copied().find(|pb| pb.key == key)
}

fn zone_matches(zone: &str, keywords: &[&str]) -> bool {
    let lower = zone.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("bilinmeyen") {
        return false;
    }
    keywords.iter().any(|kw| lower.contains(kw))
}

pub fn evaluate_map_playbook_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    target_tier: SkillTier,
) -> Vec<ZoneRuleEvaluation> {
    let Some(playbook) = get_map_playbook(&record.map_name) else {
        return Vec::new();
    };

    let player_deaths: Vec<&KillEvent> = record
        .kills
        .iter()
        .filter(|k| k.victim_steam_id == player.steam_id)
        .collect();

    if player_deaths.is_empty() {
        return Vec::new();
    }

    let repeat_threshold: usize = match target_tier {
        SkillTier::Developing => 3,
        SkillTier::Intermediate => 3,
        SkillTier::Advanced | SkillTier::ProTarget => 2,
    };

    let mut out = Vec::new();

    for watch in playbook.zone_watches {
        let matching: Vec<&KillEvent> = player_deaths
            .iter()
            .copied()
            .filter(|k| zone_matches(&k.victim_zone, watch.keywords))
            .collect();

        if matching.is_empty() {
            continue;
        }

        let early_deaths: Vec<&KillEvent> = matching
            .iter()
            .copied()
            .filter(|k| k.time_sec <= watch.early_cutoff_sec)
            .collect();

        let total_count = matching.len();
        let early_count = early_deaths.len();

        let triggered = early_count >= 2
            || total_count >= repeat_threshold
            || (early_count >= 1 && total_count >= 2);

        if !triggered {
            continue;
        }

        let mut ct_count = 0usize;
        let mut t_count = 0usize;
        let mut rounds: Vec<u8> = Vec::new();
        for k in &matching {
            match k.victim_side {
                TeamSide::CT => ct_count += 1,
                TeamSide::T => t_count += 1,
                TeamSide::Unknown => {}
            }
            if !rounds.contains(&k.round) {
                rounds.push(k.round);
            }
        }
        rounds.sort_unstable();

        let side_tip = if t_count > ct_count {
            watch.t_tip
        } else if ct_count > t_count {
            watch.ct_tip
        } else {
            watch.t_tip
        };

        let severity = if early_count >= 3 || total_count >= 5 {
            Severity::Critical
        } else if early_count >= 2 || total_count >= 4 {
            Severity::High
        } else {
            Severity::Medium
        };

        let first_round = rounds.first().copied().unwrap_or(1);
        let side_summary = match (ct_count, t_count) {
            (c, t) if c > 0 && t > 0 => format!("{c} CT, {t} T"),
            (c, 0) if c > 0 => format!("{c} CT"),
            (0, t) if t > 0 => format!("{t} T"),
            _ => format!("{total_count}"),
        };

        let diagnosis = format!(
            "{} haritasında {} bölgesinde {} ölüm ({side_summary}) ve ilk {:.0} saniyede {} erken düşüş yaşandı. {}",
            playbook.display_name,
            watch.zone_label,
            total_count,
            watch.early_cutoff_sec,
            early_count,
            side_tip
        );

        let target_deaths = match target_tier {
            SkillTier::Developing | SkillTier::Intermediate => 1.0,
            SkillTier::Advanced | SkillTier::ProTarget => 0.0,
        };

        out.push(ZoneRuleEvaluation {
            rule_id: watch.rule_id.to_string(),
            domain: CoachDomain::MapTactics,
            severity,
            base_priority: 76.0 + (early_count as f32 * 8.0) + (total_count as f32 * 4.0),
            title: format!("{} · {} kontrol kaybı", playbook.display_name, watch.zone_label),
            diagnosis,
            evidence_rounds: rounds,
            evidence_zone: watch.zone_label.to_string(),
            metric_label: format!("{} Erken/Tekrar Ölüm", watch.zone_label),
            metric_current: total_count as f32,
            metric_target: target_deaths,
            metric_unit: "ölüm".to_string(),
            drill_variants: [
                (
                    watch.drill_variants[0].0.to_string(),
                    watch.drill_variants[0].1.to_string(),
                ),
                (
                    watch.drill_variants[1].0.to_string(),
                    watch.drill_variants[1].1.to_string(),
                ),
                (
                    watch.drill_variants[2].0.to_string(),
                    watch.drill_variants[2].1.to_string(),
                ),
            ],
            jump_target: JumpTarget::Radar {
                round: Some(first_round),
                zone: Some(watch.zone_label.to_string()),
            },
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ten_competitive_playbooks_exist() {
        let keys = [
            "de_mirage",
            "de_inferno",
            "de_dust2",
            "de_ancient",
            "de_anubis",
            "de_nuke",
            "de_cache",
            "de_overpass",
            "de_train",
            "de_vertigo",
        ];
        for k in keys {
            let pb = get_map_playbook(k).expect("playbook should exist");
            assert!(!pb.timings.is_empty());
            assert!(!pb.ct_win_conditions.is_empty());
            assert!(!pb.t_win_conditions.is_empty());
            assert!(pb.zone_watches.len() >= 3);
        }
    }

    #[test]
    fn inferno_banana_early_death_rule_fires() {
        let mut record = MatchRecord {
            id: "inf_1".to_string(),
            map_name: "de_inferno".to_string(),
            ..Default::default()
        };
        let player = PlayerMatchStats {
            steam_id: "p1".to_string(),
            name: "Entry".to_string(),
            ..Default::default()
        };
        record.players.push(player.clone());
        record.kills.push(KillEvent {
            round: 2,
            time_sec: 11.4,
            victim_steam_id: "p1".to_string(),
            victim_side: TeamSide::T,
            victim_zone: "Banana".to_string(),
            ..Default::default()
        });
        record.kills.push(KillEvent {
            round: 5,
            time_sec: 14.0,
            victim_steam_id: "p1".to_string(),
            victim_side: TeamSide::T,
            victim_zone: "Car".to_string(),
            ..Default::default()
        });

        let evals = evaluate_map_playbook_rules(&record, &player, SkillTier::Intermediate);
        assert_eq!(evals.len(), 1);
        assert_eq!(evals[0].rule_id, "map.inferno.banana");
        assert_eq!(evals[0].evidence_rounds, vec![2, 5]);
        assert_eq!(evals[0].evidence_zone, "Banana");
        assert!(evals[0].severity >= Severity::High);
    }
}
