use crate::coach::maps_playbook::normalize_map_key;
use crate::db::StratFeedbackEntry;
use crate::model::{PlayerRole, SquadMemberProfile, SquadStrat, SquadZoneCluster};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CtSetupSlot {
    pub id: String,
    pub label: String,
    pub keywords: Vec<String>,
    pub preferred_role: PlayerRole,
}

struct StratTemplate {
    id: &'static str,
    label: &'static str,
    lane: &'static str,
    goal: &'static str,
    steps: &'static [&'static str],
    roles: &'static [PlayerRole],
}

struct MapConfig {
    key: &'static str,
    label: &'static str,
    ct: &'static [(&'static str, &'static str, &'static [&'static str], PlayerRole)],
    t: &'static [StratTemplate],
}

static CONFIGS: &[MapConfig] = &[
    MapConfig {
        key: "dust2",
        label: "Dust II",
        ct: &[
            ("a_long", "A Long / Pit", &["long", "pit"], PlayerRole::Entry),
            ("a_short", "A Short", &["short", "catwalk"], PlayerRole::Rotator),
            ("mid", "Mid / CT", &["mid", "doors", "ct spawn"], PlayerRole::Awper),
            ("b_anchor", "B Anchor", &["b site", "upper tunnel", "tünel"], PlayerRole::Anchor),
            ("rotator", "B-Mid Rotator", &["b doors", "mid", "lower tunnel"], PlayerRole::Support),
        ],
        t: &[
            StratTemplate {
                id: "long_split",
                label: "Long kontrolü → A split",
                lane: "A Long",
                goal: "Long Pit kontrolünü alıp Short ile eşzamanlı A sıkıştırması kurmak.",
                steps: &[
                    "Entry takım flashıyla Long kapısını açar.",
                    "Support (Trader) en fazla iki adım arkada takası korur.",
                    "AWP Cross/CT rotasyon hattını keser.",
                    "Support cross smoke ve site flashını kurulum için saklar.",
                    "Lurker Short baskısını zamanlar.",
                ],
                roles: &[PlayerRole::Entry, PlayerRole::Support, PlayerRole::Awper, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "b_split",
                label: "Mid kontrolü → B split",
                lane: "Mid / B",
                goal: "Mid kapı ve Upper Tunnel baskısını aynı anda B Site'a bağlamak.",
                steps: &[
                    "AWP Mid kapı ilk açısını tutar.",
                    "Support Xbox/Mid dumanını kurar.",
                    "Lurker Upper Tunnels sesini execute anına kadar geciktirir.",
                    "Entry kapıdan B temasını açar.",
                    "Rotator/Anchor site takasını tamamlar.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Lurker, PlayerRole::Entry, PlayerRole::Anchor],
            },
            StratTemplate {
                id: "short_exec",
                label: "Short geç temas → A",
                lane: "A Short",
                goal: "Utility sonrasında kısa mesafe, takaslı A Short girişi.",
                steps: &[
                    "Support Short çıkış flashını atar.",
                    "AWP Long/CT rotasyonunu kilitler.",
                    "Entry ilk site açısını temizler.",
                    "Rotator Entry'nin nişangâhı dışındaki açıyı kapatır.",
                    "Lurker Long geri rotasyonunu dinler.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Awper, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
        ],
    },
    MapConfig {
        key: "mirage",
        label: "Mirage",
        ct: &[
            ("a_anchor", "A Anchor", &["a site", "ticket", "default"], PlayerRole::Anchor),
            ("connector", "Connector / Jungle", &["connector", "jungle"], PlayerRole::Rotator),
            ("window", "Window / Mid", &["window", "mid"], PlayerRole::Awper),
            ("short", "Short Rotator", &["short", "catwalk"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "apartments", "bench"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "a_exec",
                label: "A utility execute",
                lane: "A Ramp / Palace",
                goal: "CT-Jungle-Stairs dumanlarıyla A girişlerini iki kola bölmek.",
                steps: &[
                    "Support CT/Jungle duman setini yönetir.",
                    "Entry Ramp ilk teması açar.",
                    "Rotator Ramp arkasında takası alır.",
                    "AWP Palace/Connector rotasyonunu keser.",
                    "Lurker Mid veya Palace geç zamanlamasını oynar.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "mid_b",
                label: "Mid kontrolü → B split",
                lane: "Mid / Short",
                goal: "Window ve Connector baskısından Short–Apartments B sıkıştırması.",
                steps: &[
                    "AWP Window açısını kilitler.",
                    "Support Window smoke ve Connector molly kullanır.",
                    "Entry Short temasını açar.",
                    "Anchor Apartments grubuyla eşzamanlanır.",
                    "Lurker A rotasyonunu tutar.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "contact_b",
                label: "Sessiz Apartments B",
                lane: "B Apartments",
                goal: "İlk temas utility ile patlayıp siteyi takas mesafesinde almak.",
                steps: &[
                    "Lurker Mid'de erken rotasyonu tutar.",
                    "Support çıkış flashını zamanlar.",
                    "Entry pencere/Van açısını kırar.",
                    "Anchor Bench–Site takasını alır.",
                    "AWP Market rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Lurker, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper],
            },
        ],
    },
    MapConfig {
        key: "inferno",
        label: "Inferno",
        ct: &[
            ("a_pit", "A Pit / Site", &["pit", "a site", "balcony"], PlayerRole::Anchor),
            ("a_short", "A Short / Arch", &["short", "arch", "library"], PlayerRole::Rotator),
            ("mid", "Mid AWP", &["mid", "top mid"], PlayerRole::Awper),
            ("banana", "Banana Rotator", &["banana", "car"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "coffins", "construction"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "banana_exec",
                label: "Banana kontrolü → B",
                lane: "Banana / B",
                goal: "Banana utility üstünlüğünden Coffins–CT izolasyonlu B execute.",
                steps: &[
                    "Support ilk molly/smoke setini koordine eder.",
                    "Entry Car sonrası ilk site açısını alır.",
                    "Anchor yakın takası korur.",
                    "AWP CT/Coffins geçişini kilitler.",
                    "Lurker Mid rotasyonunu tutar.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "bracket_a",
                label: "Bracket kontrolü → A split",
                lane: "Mid / A",
                goal: "Short ve Long'dan A savunmasını iki yöne döndürmek.",
                steps: &[
                    "AWP Top Mid ilk teması tutar.",
                    "Support Arch/Library utility'sini hazırlar.",
                    "Entry Short'tan Pit temasını açar.",
                    "Anchor Site takasını alır.",
                    "Lurker Apartments zamanlamasını oynar.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "apps_pop",
                label: "Apartments pop",
                lane: "Apartments / A",
                goal: "Short baskısıyla eşzamanlı Balkon çıkışı.",
                steps: &[
                    "Support Pit flashını zamanlar.",
                    "Entry Balcony'den ilk açıyı kırar.",
                    "Anchor Short'tan siteye bağlanır.",
                    "AWP Arch rotasyonunu keser.",
                    "Lurker Banana bilgisini tutar.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
        ],
    },
    MapConfig {
        key: "nuke",
        label: "Nuke",
        ct: &[
            ("outside", "Outside / Yard", &["outside", "yard", "garage"], PlayerRole::Awper),
            ("a_anchor", "A Hut / Site", &["a site", "hut", "rafters"], PlayerRole::Anchor),
            ("heaven", "Heaven Rotator", &["heaven", "rafters"], PlayerRole::Rotator),
            ("ramp", "Ramp", &["ramp", "radio"], PlayerRole::Support),
            ("b_anchor", "B / Secret", &["b site", "secret", "decon"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "outside_secret",
                label: "Outside smoke → Secret",
                lane: "Outside / Secret",
                goal: "Yard görüşünü kesip alt kata sayı üstünlüğü taşımak.",
                steps: &[
                    "Support Outside smoke duvarını kurar.",
                    "AWP Garage/Heaven boşluğunu tutar.",
                    "Entry Secret ilk teması açar.",
                    "Anchor alt kat takasını korur.",
                    "Lurker Lobby rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Awper, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "a_pop",
                label: "Hut–Squeaky A pop",
                lane: "Lobby / A",
                goal: "İki kapıdan aynı anda A temasını patlatmak.",
                steps: &[
                    "Support Main/Heaven flashını atar.",
                    "Entry Squeaky'den açar.",
                    "Anchor Hut'tan bağlanır.",
                    "AWP Main rotasyonunu kilitler.",
                    "Lurker Ramp push'u tutar.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "ramp_b",
                label: "Ramp kontrolü → B",
                lane: "Ramp / B",
                goal: "Ramp oyuncusunu düşürüp alt siteye kontrollü inmek.",
                steps: &[
                    "Entry Ramp close açısını temizler.",
                    "Anchor takas mesafesini korur.",
                    "Support molly ve flashla rampayı boşaltır.",
                    "AWP Heaven rotasyonunu keser.",
                    "Lurker Hut sesini korur.",
                ],
                roles: &[PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Support, PlayerRole::Awper, PlayerRole::Lurker],
            },
        ],
    },
    MapConfig {
        key: "ancient",
        label: "Ancient",
        ct: &[
            ("a_anchor", "A Anchor", &["a site", "donut"], PlayerRole::Anchor),
            ("donut", "Donut Rotator", &["donut", "mid"], PlayerRole::Rotator),
            ("mid", "Mid", &["mid", "elbow"], PlayerRole::Awper),
            ("cave", "Cave", &["cave", "lane"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "back site"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "mid_a",
                label: "Mid–Donut A split",
                lane: "Mid / Donut",
                goal: "Donut ve A Main'den A savunmasını çaprazlamak.",
                steps: &[
                    "AWP Mid ilk açıyı tutar.",
                    "Support Donut utility'sini kurar.",
                    "Entry Donut temasını açar.",
                    "Anchor A Main ile eşzamanlanır.",
                    "Lurker B rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "cave_b",
                label: "Cave kontrolü → B",
                lane: "Cave / B",
                goal: "Cave–Lane kontrolünden utility'li B girişi.",
                steps: &[
                    "Support Cave molly/flash kullanır.",
                    "Entry Lane temasını açar.",
                    "Anchor site takasını alır.",
                    "AWP CT rotasyonunu tutar.",
                    "Lurker Mid'i sabitler.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "a_main",
                label: "A Main geç execute",
                lane: "A Main",
                goal: "Donut tehdidi gösterip A Main'den geç utility patlaması.",
                steps: &[
                    "Lurker Mid–Donut baskısını sürdürür.",
                    "Support Temple/CT dumanını kurar.",
                    "Entry Default açısını kırar.",
                    "Anchor siteyi temizler.",
                    "AWP rotasyonu keser.",
                ],
                roles: &[PlayerRole::Lurker, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper],
            },
        ],
    },
    MapConfig {
        key: "anubis",
        label: "Anubis",
        ct: &[
            ("a_anchor", "A Anchor", &["a site", "heaven"], PlayerRole::Anchor),
            ("connector", "Connector", &["connector", "canal"], PlayerRole::Rotator),
            ("mid", "Mid", &["mid", "bridge"], PlayerRole::Awper),
            ("b_rotator", "B Connector Rotator", &["connector", "b site"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "pillar"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "canal_a",
                label: "Canal–Mid A split",
                lane: "Canal / A",
                goal: "Canal ve Main'den A savunmasını çaprazlamak.",
                steps: &[
                    "Support Heaven/Connector utility'sini kurar.",
                    "Entry Canal temasını açar.",
                    "Anchor A Main'den eşzamanlanır.",
                    "AWP rotasyon hattını tutar.",
                    "Lurker B bilgisini sabitler.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "mid_b",
                label: "Mid kontrolü → B",
                lane: "Mid / B",
                goal: "Connector baskısıyla B Main girişini kolaylaştırmak.",
                steps: &[
                    "AWP Mid ilk teması tutar.",
                    "Support Connector dumanını kurar.",
                    "Entry B Main'den açar.",
                    "Anchor Pillar takasını alır.",
                    "Lurker A rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "contact_b",
                label: "B contact",
                lane: "B Main",
                goal: "Bilgi vermeden yaklaş, ilk temas sonrası utility patlat.",
                steps: &[
                    "Lurker Mid rotasyonunu dinler.",
                    "Support ilk temas flashını atar.",
                    "Entry yakın açıyı kırar.",
                    "Anchor Pillar/Site takasını alır.",
                    "AWP CT hattını tutar.",
                ],
                roles: &[PlayerRole::Lurker, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper],
            },
        ],
    },
    MapConfig {
        key: "vertigo",
        label: "Vertigo",
        ct: &[
            ("a_ramp", "A Ramp", &["a ramp", "ramp"], PlayerRole::Awper),
            ("a_anchor", "A Anchor", &["a site", "sandbags"], PlayerRole::Anchor),
            ("mid", "Mid", &["mid", "elevator"], PlayerRole::Rotator),
            ("b_rotator", "B Stairs Rotator", &["stairs", "mid"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "ramp_a",
                label: "Ramp kontrolü → A",
                lane: "A Ramp",
                goal: "Ramp utility üstünlüğünü site execute'a çevirmek.",
                steps: &[
                    "Support Sandbags/Site utility'sini kurar.",
                    "Entry Ramp temasını açar.",
                    "Anchor close takası korur.",
                    "AWP Heaven/Side açısını tutar.",
                    "Lurker Mid rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "mid_b",
                label: "Mid–B split",
                lane: "Mid / B",
                goal: "Mid rotasyonunu sıkıştırıp B girişini iki kola bölmek.",
                steps: &[
                    "AWP Mid ilk teması tutar.",
                    "Support CT dumanını kurar.",
                    "Entry Mid'den B bağlantısını açar.",
                    "Anchor B Stairs ile eşzamanlanır.",
                    "Lurker A Ramp rotasyonunu tutar.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "b_exec",
                label: "B merdiven execute",
                lane: "B Stairs",
                goal: "Utility sonrasında hızlı, takaslı B girişi.",
                steps: &[
                    "Support site flash/smoke kullanır.",
                    "Entry ilk site açısını açar.",
                    "Anchor yakın takası alır.",
                    "AWP CT rotasyonunu keser.",
                    "Lurker Mid'i sabitler.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
        ],
    },
    MapConfig {
        key: "overpass",
        label: "Overpass",
        ct: &[
            ("a_long", "A Long", &["long", "park"], PlayerRole::Awper),
            ("a_anchor", "A Site / Bank", &["a site", "bank"], PlayerRole::Anchor),
            ("connector", "Connector Rotator", &["connector", "stairs"], PlayerRole::Rotator),
            ("short_b", "B Short / Water", &["short", "water"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "monster"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "bathrooms_a",
                label: "Bathrooms–Long A split",
                lane: "Bathrooms / A Long",
                goal: "Bank savunmasını iki yönden sıkıştırmak.",
                steps: &[
                    "AWP Long ilk açıyı tutar.",
                    "Support Bank/Truck utility'sini kurar.",
                    "Entry Bathrooms'tan açar.",
                    "Anchor Long ile eşzamanlanır.",
                    "Lurker Connector rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "water_b",
                label: "Water kontrolü → B",
                lane: "Water / B Short",
                goal: "Short ve Monster'dan B'yi iki kola bölmek.",
                steps: &[
                    "Support Heaven/Bridge dumanını kurar.",
                    "Entry Short'tan açar.",
                    "Anchor Monster grubuyla eşzamanlanır.",
                    "AWP Heaven rotasyonunu tutar.",
                    "Lurker A rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "monster_contact",
                label: "Monster contact",
                lane: "Monster / B",
                goal: "Sessiz yaklaşım sonrası takım flashıyla patlamak.",
                steps: &[
                    "Lurker Connector bilgisini tutar.",
                    "Support Monster flashını zamanlar.",
                    "Entry Pillar açısını kırar.",
                    "Anchor site takasını alır.",
                    "AWP Short rotasyonunu keser.",
                ],
                roles: &[PlayerRole::Lurker, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper],
            },
        ],
    },
    MapConfig {
        key: "train",
        label: "Train",
        ct: &[
            ("ivy", "Ivy", &["ivy"], PlayerRole::Awper),
            ("a_anchor", "A Yard Anchor", &["a site", "yard"], PlayerRole::Anchor),
            ("connector", "Connector", &["connector"], PlayerRole::Rotator),
            ("upper_b", "B Upper", &["upper", "b halls"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "lower"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "a_split",
                label: "Ivy–Main A split",
                lane: "Ivy / A Main",
                goal: "Yard savunmasını iki uçtan sıkıştırmak.",
                steps: &[
                    "AWP Ivy ilk teması tutar.",
                    "Support Connector dumanını kurar.",
                    "Entry A Main'den açar.",
                    "Anchor Ivy ile eşzamanlanır.",
                    "Lurker B rotasyonunu tutar.",
                ],
                roles: &[PlayerRole::Awper, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "b_split",
                label: "Upper–Lower B split",
                lane: "B Halls",
                goal: "İki yükseklikten eşzamanlı B teması.",
                steps: &[
                    "Support Connector/CT utility'sini kurar.",
                    "Entry Lower'dan açar.",
                    "Anchor Upper'dan bağlanır.",
                    "AWP rotasyon hattını tutar.",
                    "Lurker A bilgisini sabitler.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "popdog_a",
                label: "Popdog → A baskı",
                lane: "Popdog / A",
                goal: "Yakın teması alıp Main grubunu siteye sokmak.",
                steps: &[
                    "Entry Popdog temasını kırar.",
                    "Anchor hemen arkasında kalır.",
                    "Support site flashını atar.",
                    "AWP Ivy rotasyonunu tutar.",
                    "Lurker B push'u keser.",
                ],
                roles: &[PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Support, PlayerRole::Awper, PlayerRole::Lurker],
            },
        ],
    },
    MapConfig {
        key: "cache",
        label: "Cache",
        ct: &[
            ("a_anchor", "A Quad / Forklift", &["a site", "quad", "forklift"], PlayerRole::Anchor),
            ("highway", "Highway / Mid", &["highway", "mid", "vent"], PlayerRole::Rotator),
            ("mid_awp", "Mid Whitebox", &["mid", "whitebox"], PlayerRole::Awper),
            ("checkers", "Checkers / B", &["checkers", "b main"], PlayerRole::Support),
            ("b_anchor", "B Anchor", &["b site", "heaven"], PlayerRole::Anchor),
        ],
        t: &[
            StratTemplate {
                id: "mid_a",
                label: "Mid–Highway A split",
                lane: "Mid / A",
                goal: "Whitebox kontrolüyle Highway ve A Main'i birleştirmek.",
                steps: &[
                    "Support Garage/Whitebox smoke'unu atar.",
                    "AWP Mid Boost hattını kilitler.",
                    "Entry Highway çıkışını açar.",
                    "Anchor A Main ile eşzamanlanır.",
                    "Lurker Checkers bilgisini keser.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Awper, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "checkers_b",
                label: "Checkers–Vent B split",
                lane: "B Main / Checkers",
                goal: "Checkers üstünlüğüyle B savunmasını bölmek.",
                steps: &[
                    "Support Heaven/Tree dumanını kurar.",
                    "Entry Checkers açısını kırar.",
                    "Anchor B Main'den bağlanır.",
                    "AWP Mid/Vent rotasyonunu tutar.",
                    "Lurker A Squeaky sesini dinler.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
            StratTemplate {
                id: "a_main_exec",
                label: "A Main–Squeaky execute",
                lane: "A Main",
                goal: "Çift kapı patlamasıyla Forklift ve Quad'ı izole etmek.",
                steps: &[
                    "Support Forklift/Truck dumanını atar.",
                    "Entry Squeaky kapısını açar.",
                    "Anchor A Main takasını alır.",
                    "AWP Highway rotasyonunu keser.",
                    "Lurker Mid geçişini tutar.",
                ],
                roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
            },
        ],
    },
];

static GENERIC_STRATS: &[StratTemplate] = &[
    StratTemplate {
        id: "primary_exec",
        label: "Ana rota utility execute",
        lane: "A / Ana koridor",
        goal: "En güçlü takım rotasını tam utility ve yakın takas mesafesiyle oynamak.",
        steps: &[
            "Support giriş smoke ve flashlarını zamanlar.",
            "Entry ilk açıyı kırar.",
            "Anchor iki adım arkadan takas mesafesini korur.",
            "AWP uzun görüş hattını kilitler.",
            "Lurker rotasyonu keser.",
        ],
        roles: &[PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper, PlayerRole::Lurker],
    },
    StratTemplate {
        id: "alternate_split",
        label: "Alternatif rota split",
        lane: "Mid / B",
        goal: "Ana rota okunursa iki koldan hedefe bağlanmak.",
        steps: &[
            "Lurker zıt tarafta bilgi toplar.",
            "Support görüşü böler.",
            "Entry ilk teması açar.",
            "Anchor ikinci girişi temizler.",
            "AWP rotasyonu keser.",
        ],
        roles: &[PlayerRole::Lurker, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Anchor, PlayerRole::Awper],
    },
    StratTemplate {
        id: "contact_rush",
        label: "Sessiz temas (Contact)",
        lane: "B / İkinci koridor",
        goal: "İlk temasa kadar bilgi vermeden yaklaşıp anlık patlamak.",
        steps: &[
            "Takım takas mesafesini korur.",
            "Support ilk temasta flash kullanır.",
            "Entry yakın açıyı kırar.",
            "AWP geri rotasyonu tutar.",
            "Lurker erken push'u cezalandırır.",
        ],
        roles: &[PlayerRole::Anchor, PlayerRole::Support, PlayerRole::Entry, PlayerRole::Awper, PlayerRole::Lurker],
    },
];

pub fn site_of_zone(zone: &str) -> Option<&'static str> {
    let lower = zone.trim().to_ascii_lowercase();
    if lower.contains("a site") || lower.contains("bombsite a") || lower == "bombsitea" {
        return Some("A");
    }
    if lower.contains("b site") || lower.contains("bombsite b") || lower == "bombsiteb" {
        return Some("B");
    }
    None
}

fn lane_keywords_for_map(map_key: &str) -> &'static [(&'static str, &'static [&'static str])] {
    match map_key {
        "inferno" => &[
            ("A", &["apartments", "balcony", "pit", "graveyard", "library", "arch", "quad", "boiler", "short", "patio", "a site", "bombsite a"]),
            ("B", &["banana", "construction", "coffins", "dark", "new box", "fountain", "b site", "bombsite b", "sandbags", "car"]),
            ("mid", &["second mid", "top mid", "lower mid", "middle", "mid", "underpass", "bridge", "kitchen", "deck"]),
            ("ct", &["ct spawn", "ruins"]),
            ("t", &["t spawn", "tramp", "t ramp", "back alley", "alley", "upstairs"]),
        ],
        "mirage" => &[
            ("A", &["palace", "a ramp", "tetris", "jungle", "stairs", "firebox", "ticket", "sandwich", "a site", "bombsite a"]),
            ("B", &["apartments", "market", "kitchen", "bench", "van", "b site", "bombsite b", "b short", "shop"]),
            ("mid", &["middle", "top mid", "top of mid", "connector", "window", "catwalk", "underpass", "ladder", "short"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn", "tramp", "t ramp"]),
        ],
        "dust2" => &[
            ("A", &["a long", "long doors", "outside long", "pit", "a short", "catwalk", "a ramp", "extended a", "goose", "under a", "a site", "bombsite a"]),
            ("B", &["upper tunnels", "outside tunnel", "tunnel stairs", "tüneller", "b doors", "bdoors", "window", "hole", "b site", "bombsite b"]),
            ("mid", &["middle", "mid doors", "top mid", "lower tunnels", "xbox", "mid"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn", "tramp", "t ramp", "side"]),
        ],
        "nuke" => &[
            ("A", &["hut", "squeaky", "heaven", "rafters", "hell", "a site", "bombsite a", "mini", "roof"]),
            ("B", &["ramp", "secret", "decon", "vents", "b site", "bombsite b", "tüneller", "control"]),
            ("mid", &["lobby", "outside", "garage", "silo", "trophy", "vending"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "ancient" => &[
            ("A", &["a main", "donut", "temple", "a long", "a site", "bombsite a"]),
            ("B", &["b main", "cave", "lane", "pillars", "b site", "bombsite b"]),
            ("mid", &["middle", "mid", "elbow", "house"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "anubis" => &[
            ("A", &["canal", "walkway", "heaven", "a main", "a site", "bombsite a"]),
            ("B", &["main", "bricks", "backof b", "back of b", "pillar", "b site", "bombsite b"]),
            ("mid", &["middle", "mid doors", "bridge", "connector", "water", "street"]),
            ("ct", &["ct spawn", "ctside upper"]),
            ("t", &["t spawn", "tside upper", "tstairs"]),
        ],
        "overpass" => &[
            ("A", &["bathrooms", "a long", "long", "bank", "truck", "a site", "bombsite a"]),
            ("B", &["water", "short", "monster", "heaven", "pillar", "b site", "bombsite b"]),
            ("mid", &["connector", "fountain", "playground", "party"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "train" => &[
            ("A", &["ivy", "a main", "popdog", "a site", "bombsite a", "ladder room"]),
            ("B", &["b halls", "upper", "lower", "b site", "bombsite b"]),
            ("mid", &["connector", "alley"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "vertigo" => &[
            ("A", &["a ramp", "sandbags", "a site", "bombsite a"]),
            ("B", &["stairs", "b site", "bombsite b", "b main"]),
            ("mid", &["mid", "middle", "elevator"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "cache" => &[
            ("A", &["a main", "squeaky", "quad", "forklift", "nbk", "a site", "bombsite a"]),
            ("B", &["b main", "checkers", "sunroom", "heaven", "tree", "b site", "bombsite b"]),
            ("mid", &["mid", "middle", "vent", "vents", "boost", "highway", "whitebox", "garage"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        _ => &[],
    }
}

pub fn zone_lane(map_name: &str, zone: &str) -> &'static str {
    let lower = zone.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("bilinmeyen") {
        return "";
    }
    if let Some(site) = site_of_zone(&lower) {
        return site;
    }

    let map_key = normalize_map_key(map_name);
    let mut best_match: Option<(&'static str, usize)> = None;
    for &(lane, keywords) in lane_keywords_for_map(&map_key) {
        for &kw in keywords {
            if lower == kw || lower.contains(kw) {
                let len = kw.len();
                if best_match.map(|(_, bl)| len > bl).unwrap_or(true) {
                    best_match = Some((lane, len));
                }
            }
        }
    }
    if let Some((lane, _)) = best_match {
        return lane;
    }
    if lower.contains("spawn") {
        if lower.starts_with('t') || lower.contains("t spawn") {
            return "t";
        }
        return "ct";
    }
    ""
}

pub fn ct_default_setups(map_name: &str) -> Vec<CtSetupSlot> {
    let key = normalize_map_key(map_name);
    if let Some(cfg) = CONFIGS.iter().find(|c| c.key == key) {
        return cfg
            .ct
            .iter()
            .map(|(id, label, kws, role)| CtSetupSlot {
                id: (*id).to_string(),
                label: (*label).to_string(),
                keywords: kws.iter().map(|k| (*k).to_string()).collect(),
                preferred_role: *role,
            })
            .collect();
    }
    vec![
        CtSetupSlot {
            id: "a_anchor".to_string(),
            label: "A Anchor".to_string(),
            keywords: vec!["a site".to_string(), "a".to_string()],
            preferred_role: PlayerRole::Anchor,
        },
        CtSetupSlot {
            id: "a_rotator".to_string(),
            label: "A Rotator".to_string(),
            keywords: vec!["a".to_string(), "mid".to_string()],
            preferred_role: PlayerRole::Rotator,
        },
        CtSetupSlot {
            id: "mid".to_string(),
            label: "Orta Alan".to_string(),
            keywords: vec!["mid".to_string(), "middle".to_string()],
            preferred_role: PlayerRole::Awper,
        },
        CtSetupSlot {
            id: "b_rotator".to_string(),
            label: "B Rotator".to_string(),
            keywords: vec!["b".to_string(), "mid".to_string()],
            preferred_role: PlayerRole::Support,
        },
        CtSetupSlot {
            id: "b_anchor".to_string(),
            label: "B Anchor".to_string(),
            keywords: vec!["b site".to_string(), "b".to_string()],
            preferred_role: PlayerRole::Anchor,
        },
    ]
}

fn assign_roles_to_members(
    needed_roles: &[PlayerRole],
    members: &[SquadMemberProfile],
) -> Vec<(PlayerRole, String)> {
    if members.is_empty() {
        return Vec::new();
    }
    let mut used = HashSet::new();
    let mut out = Vec::with_capacity(needed_roles.len().min(members.len()));

    // First pass: exact role matches
    let mut remaining_slots = Vec::new();
    for (idx, &role) in needed_roles.iter().enumerate() {
        if let Some(m) = members
            .iter()
            .find(|m| !used.contains(&m.steam_id) && m.recommended_role == role)
        {
            used.insert(m.steam_id.clone());
            out.push((idx, role, m.name.clone()));
        } else {
            remaining_slots.push((idx, role));
        }
    }

    // Second pass: fill remaining slots with best unassigned member
    for (idx, role) in remaining_slots {
        if let Some(m) = members.iter().find(|m| !used.contains(&m.steam_id)) {
            used.insert(m.steam_id.clone());
            out.push((idx, role, m.name.clone()));
        }
    }

    out.sort_by_key(|(idx, _, _)| *idx);
    out.into_iter().map(|(_, r, n)| (r, n)).collect()
}

pub fn map_display_label(map_name: &str) -> String {
    let key = normalize_map_key(map_name);
    if let Some(cfg) = CONFIGS.iter().find(|c| c.key == key) {
        return cfg.label.to_string();
    }
    if key.is_empty() {
        "Genel".to_string()
    } else {
        let mut chars = key.chars();
        match chars.next() {
            Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
            None => "Genel".to_string(),
        }
    }
}

pub fn build_map_strats(
    map_name: &str,
    members: &[SquadMemberProfile],
    zone_clusters: &[SquadZoneCluster],
    feedback: &[StratFeedbackEntry],
) -> Vec<SquadStrat> {
    let key = normalize_map_key(map_name);
    let templates = CONFIGS
        .iter()
        .find(|c| c.key == key)
        .map(|c| c.t)
        .unwrap_or(GENERIC_STRATS);

    let mut fb_counts: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for entry in feedback {
        let item = fb_counts.entry(entry.strat_id.as_str()).or_insert((0, 0));
        item.0 += 1;
        if entry.worked {
            item.1 += 1;
        }
    }

    let lane_win_bonus = |lane_str: &str| -> f32 {
        let lower = lane_str.to_ascii_lowercase();
        let target_lane = if lower.contains("mid") {
            "mid"
        } else if lower.contains("a ") || lower.ends_with('a') || lower.contains("/ a") {
            "A"
        } else if lower.contains("b ") || lower.ends_with('b') || lower.contains("/ b") {
            "B"
        } else {
            ""
        };
        let matching: Vec<&SquadZoneCluster> = zone_clusters
            .iter()
            .filter(|c| {
                !target_lane.is_empty()
                    && c.lane.eq_ignore_ascii_case(target_lane)
                    && c.kind != "danger"
            })
            .collect();
        if matching.is_empty() {
            0.0
        } else {
            let avg_wr: f32 =
                matching.iter().map(|c| c.win_rate).sum::<f32>() / matching.len() as f32;
            (avg_wr - 50.0) * 0.3
        }
    };

    let mut scored: Vec<(f32, SquadStrat)> = templates
        .iter()
        .enumerate()
        .map(|(idx, tmpl)| {
            let (used, worked) = fb_counts.get(tmpl.id).copied().unwrap_or((0, 0));
            let bayes_wr = ((worked as f32 + 2.0) / (used as f32 + 4.0)) * 100.0;
            let score = bayes_wr + lane_win_bonus(tmpl.lane) - (idx as f32 * 0.5);
            let strat = SquadStrat {
                id: tmpl.id.to_string(),
                map_name: key.clone(),
                label: tmpl.label.to_string(),
                lane: tmpl.lane.to_string(),
                goal: tmpl.goal.to_string(),
                steps: tmpl.steps.iter().map(|s| (*s).to_string()).collect(),
                assigned_roles: assign_roles_to_members(tmpl.roles, members),
                times_used: used,
                times_worked: worked,
            };
            (score, strat)
        })
        .collect();

    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_lane_and_ct_setups_work_across_pool() {
        assert_eq!(zone_lane("de_inferno", "Second Mid"), "mid");
        assert_eq!(zone_lane("de_inferno", "Banana"), "B");
        assert_eq!(zone_lane("de_mirage", "Palace"), "A");
        assert_eq!(zone_lane("de_dust2", "Upper Tunnels"), "B");
        assert_eq!(zone_lane("de_nuke", "Outside"), "mid");
        assert_eq!(zone_lane("de_ancient", "Donut"), "A");
        assert_eq!(zone_lane("de_anubis", "Water"), "mid");
        assert_eq!(zone_lane("de_overpass", "Monster"), "B");
        assert_eq!(zone_lane("de_train", "Ivy"), "A");
        assert_eq!(zone_lane("de_vertigo", "A Ramp"), "A");
        assert_eq!(zone_lane("de_cache", "Checkers"), "B");

        for m in [
            "dust2", "mirage", "inferno", "nuke", "ancient", "anubis", "vertigo", "overpass",
            "train", "cache", "office",
        ] {
            assert_eq!(ct_default_setups(m).len(), 5);
            assert_eq!(build_map_strats(m, &[], &[], &[]).len(), 3);
        }
    }
}
