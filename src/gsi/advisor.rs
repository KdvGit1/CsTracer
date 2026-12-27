use crate::model::{LiveAdviceCard, LiveGsiState, Severity, TeamSide};
use std::collections::VecDeque;

const RING_CAPACITY: usize = 4;

#[derive(Debug, Clone)]
struct AdviceCandidate {
    key: String,
    category: &'static str,
    headline: String,
    detail: String,
    utility_tip: String,
    tone: Severity,
}

#[derive(Debug, Clone, Default)]
pub struct LiveAdvisor {
    recent_keys: VecDeque<String>,
    consecutive_zero_kill_deaths: u8,
    last_evaluated_round: Option<u16>,
    last_evaluated_phase: String,
    last_bomb_state: String,
}

impl LiveAdvisor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset_match(&mut self) {
        self.recent_keys.clear();
        self.consecutive_zero_kill_deaths = 0;
        self.last_evaluated_round = None;
        self.last_evaluated_phase.clear();
        self.last_bomb_state.clear();
    }

    pub fn recent_keys(&self) -> Vec<String> {
        self.recent_keys.iter().cloned().collect()
    }

    /// Evaluates whether the round state crossed a coaching checkpoint
    /// (freezetime start, round start, bomb plant/defuse, or map change) and
    /// produces a non-repeating `LiveAdviceCard`.
    pub fn evaluate_transition(
        &mut self,
        state: &LiveGsiState,
        recent_mistakes: &[String],
        prev_round_won: Option<bool>,
        prev_round_kills: u8,
        prev_round_died: bool,
    ) -> Option<LiveAdviceCard> {
        let round = state.round;
        let phase = state.round_phase.as_str();
        let bomb = state.bomb_state.as_str();

        let entered_freezetime =
            phase == "freezetime" && self.last_evaluated_phase != "freezetime";
        let entered_new_round = self.last_evaluated_round != Some(round) && !phase.is_empty();
        let bomb_planted_now = bomb == "planted" && self.last_bomb_state != "planted";
        let bomb_defusing_now = bomb == "defusing" && self.last_bomb_state != "defusing";

        if entered_freezetime {
            if prev_round_died && prev_round_kills == 0 {
                self.consecutive_zero_kill_deaths =
                    self.consecutive_zero_kill_deaths.saturating_add(1);
            } else if prev_round_kills > 0 || !prev_round_died {
                self.consecutive_zero_kill_deaths = 0;
            }
        }

        let should_emit = state.advice.is_none()
            || entered_freezetime
            || (entered_new_round && phase == "live")
            || bomb_planted_now
            || bomb_defusing_now;

        self.last_evaluated_round = Some(round);
        self.last_evaluated_phase = phase.to_string();
        self.last_bomb_state = bomb.to_string();

        if !should_emit {
            return None;
        }

        Some(self.generate_card(state, recent_mistakes, prev_round_won))
    }

    /// Generates a tactical `LiveAdviceCard` while avoiding the last 4 tip keys.
    pub fn generate_card(
        &mut self,
        state: &LiveGsiState,
        recent_mistakes: &[String],
        prev_round_won: Option<bool>,
    ) -> LiveAdviceCard {
        let buy_call = compute_buy_call(state, prev_round_won);
        let candidates = self.build_candidates(state, recent_mistakes, prev_round_won);

        let chosen = candidates
            .iter()
            .find(|c| !self.recent_keys.iter().any(|k| k == &c.key))
            .or_else(|| candidates.first())
            .cloned()
            .unwrap_or_else(|| AdviceCandidate {
                key: format!("fallback_{}", state.round),
                category: "Taktik",
                headline: "Pozisyon ve Açı Disiplini".to_string(),
                detail: "Rakibin üstüne tek başına acele koşma; çapraz ateş ve takas mesafesi kur."
                    .to_string(),
                utility_tip: "Temas anında elinde bomba tutma; önce alanı temizle.".to_string(),
                tone: Severity::Info,
            });

        self.push_key(chosen.key);

        LiveAdviceCard {
            round: state.round,
            category: chosen.category.to_string(),
            buy_call,
            headline: chosen.headline,
            detail: chosen.detail,
            utility_tip: chosen.utility_tip,
            tone: chosen.tone,
        }
    }

    fn push_key(&mut self, key: String) {
        self.recent_keys.retain(|existing| existing != &key);
        if self.recent_keys.len() >= RING_CAPACITY {
            self.recent_keys.pop_front();
        }
        self.recent_keys.push_back(key);
    }

    fn build_candidates(
        &self,
        state: &LiveGsiState,
        recent_mistakes: &[String],
        prev_round_won: Option<bool>,
    ) -> Vec<AdviceCandidate> {
        let mut out = Vec::new();
        let round = state.round;
        let side = state.local_team;
        let norm_map = normalize_map_key(&state.map_name);

        // 0. Workshop / Aim training map mode
        if state.is_training_map {
            out.push(AdviceCandidate {
                key: "training_counter_strafe".into(),
                category: "Antrenman".into(),
                headline: "Temiz Durma & İlk Mermi Kalitesi".into(),
                detail: format!(
                    "Antrenman haritası ({}) aktif. Ateş etmeden hemen önce ters yön tuşuna basıp hızı sıfırla.",
                    if state.map_name.is_empty() { "Workshop" } else { &state.map_name }
                ),
                utility_tip: "Önce yavaş ve %100 isabetli kafa vuruşu ritmi kur, sonra tempoyu artır."
                    .into(),
                tone: Severity::Info,
            });
            out.push(AdviceCandidate {
                key: "training_burst".into(),
                category: "Antrenman".into(),
                headline: "2-3 Mermi Burst Disiplini".into(),
                detail: "Her hedefte 10+ mermi sprey atmak yerine 2-3 mermilik kontrollü burst + mikro düzeltme çalış."
                    .into(),
                utility_tip: "Crosshair'i daima kafa yüksekliğinde taşıyarak açı dön.".into(),
                tone: Severity::Info,
            });
            out.push(AdviceCandidate {
                key: "training_flick_reset".into(),
                category: "Antrenman".into(),
                headline: "Hedef Geçişlerinde Aşırı Savurma Önleme".into(),
                detail: "Hedefler arası geçişte bileğini gereksiz savurma; önce crosshair yerleşsin, sonra tetiğe bas."
                    .into(),
                utility_tip: "Hareketli atış sayını düşük tutup duruş yüzdesini %85 üstüne taşı."
                    .into(),
                tone: Severity::Info,
            });
            out.push(AdviceCandidate {
                key: "training_micro_adjust".into(),
                category: "Antrenman".into(),
                headline: "Mikro Düzeltme & Sabırlı Tetik".into(),
                detail: "Kafa hizasını kaçırdığında panik sprey yerine 100 ms mikro düzeltme yapıp tek mermi vur."
                    .into(),
                utility_tip: "Silah değiştirme ve gereksiz reload alışkanlığını antrenmanda sıfırla."
                    .into(),
                tone: Severity::Info,
            });
            return out;
        }

        // 1. Live bomb emergencies
        if state.bomb_state == "defusing" {
            out.push(AdviceCandidate {
                key: format!("bomb_defusing_{round}"),
                category: "Bomba".into(),
                headline: "Çözme Anı: Kit & Süre Takibi".into(),
                detail: if state.defuse_kit {
                    "Defuse kit mevcut (5 sn). Sahte çözme sonrası sesi dinleyip açıyı daralt."
                        .into()
                } else {
                    "Kit yok (10 sn). Süre sınırındaysa takım arkadaşından cover iste.".into()
                },
                utility_tip: "Bomba smoke içindeyse mermi izlerini gizlemek için susturucu/tek atış kullan."
                    .into(),
                tone: Severity::High,
            });
        } else if state.bomb_state == "planted" {
            if side == TeamSide::T {
                out.push(AdviceCandidate {
                    key: "bomb_postplant_t".into(),
                    category: "Post-Plant".into(),
                    headline: "Bomba Kuruldu: Süreye Oyna, Tek Çıkma".into(),
                    detail: "Kurulum sonrası agresif peek atma; pasif çapraz açı tut ve sesi bekle."
                        .into(),
                    utility_tip: "Molotov/HE varsa 15 sn kala çözmeyi geciktirmek için sakla.".into(),
                    tone: Severity::Medium,
                });
                out.push(AdviceCandidate {
                    key: "bomb_postplant_crossfire".into(),
                    category: "Post-Plant".into(),
                    headline: "Çift Açı (Crossfire) Post-Plant".into(),
                    detail: "İki farklı noktadan bombayı gören açı paylaş; ilk temasta gizlenip çift çık."
                        .into(),
                    utility_tip: "Smoke atıldıysa bomba sesine spray atarken pozisyon değiştir."
                        .into(),
                    tone: Severity::Medium,
                });
            } else {
                out.push(AdviceCandidate {
                    key: "bomb_retake_ct".into(),
                    category: "Retake".into(),
                    headline: "Koordineli Retake: Takımı Bekle".into(),
                    detail: "Tek tek site'a koşma; takım arkadaşlarıyla aynı anda iki koldan flash ile gir."
                        .into(),
                    utility_tip: "Defuse kit kontrolü yap; kite sahip oyuncu bombaya ilk yaklaşsın."
                        .into(),
                    tone: Severity::High,
                });
            }
        }

        // 2. Momentum / Tilt guard (3+ consecutive losses or 3+ rapid zero-kill death streak)
        if state.consecutive_losses >= 3 || self.consecutive_zero_kill_deaths >= 3 {
            let reason = if state.consecutive_losses >= 3 {
                format!("Üst üste {} raund kaybedildi", state.consecutive_losses)
            } else {
                format!(
                    "Son {} raundda skor alamadan düşüldü",
                    self.consecutive_zero_kill_deaths
                )
            };

            out.push(AdviceCandidate {
                key: "tilt_guard_reset".into(),
                category: "Mental & Tempo".into(),
                headline: "Momentum Kalkanı: Tempoyu Yavaşlat".into(),
                detail: format!(
                    "{reason}. Bu raund tek başına erken düello arama; 20 sn bilgi toplayıp takımla hareket et."
                ),
                utility_tip: format!(
                    "Mevcut loss bonus ${} — ekonomi toparlarken güvenli açıda ilk teması bekle.",
                    state.loss_bonus
                ),
                tone: Severity::High,
            });
            out.push(AdviceCandidate {
                key: "tilt_guard_buddy".into(),
                category: "Mental & Tempo".into(),
                headline: "İkili Oyun: Kesin Takas Pozisyonu".into(),
                detail: "Seri kayıp sonrası bireysel kahramanlık yerine en yakın takım arkadaşına yapışık oyna."
                    .into(),
                utility_tip: "Önce takım arkadaşının flaşını veya smoke'unu bekle, ardından peek at."
                    .into(),
                tone: Severity::High,
            });
        }

        // 3. Direct telemetry mistakes from previous round
        for mistake in recent_mistakes {
            if mistake.contains("reload") {
                out.push(AdviceCandidate {
                    key: "mistake_reload_discipline".into(),
                    category: "Disiplin".into(),
                    headline: "Şarjör Disiplini: 18+ Mermide Reload Yapma".into(),
                    detail: mistake.clone(),
                    utility_tip: "Şarjör değiştirmeden önce mutlaka tam siper al veya tabancaya geç."
                        .into(),
                    tone: Severity::Medium,
                });
            } else if mistake.contains("Hız") || mistake.contains("koşarak") {
                out.push(AdviceCandidate {
                    key: "mistake_counter_strafe".into(),
                    category: "Mekanik".into(),
                    headline: "Counter-Strafe: Tetiğe Basmadan Önce Dur".into(),
                    detail: mistake.clone(),
                    utility_tip: "A/D tuşuna ters yönde kısa dokunup hızı 65 u/s altına düşür."
                        .into(),
                    tone: Severity::Critical,
                });
            }
        }

        // 4. CT missing defuse kit warning
        if side == TeamSide::CT && state.money >= 400 && !state.defuse_kit && state.money < 5500 {
            out.push(AdviceCandidate {
                key: "econ_defuse_kit".into(),
                category: "Ekonomi".into(),
                headline: "DEFUSE KIT UNUTMA ($400)".into(),
                detail: "CT tarafında $400+ paran var ve defuse kitin yok. Bir ekstra flash yerine kit alman raund kazandırır."
                    .into(),
                utility_tip: "Retake sırasında 5 saniyelik fark smoke içinde çözmeyi mümkün kılar."
                    .into(),
                tone: Severity::High,
            });
        }

        // 5. Economy-specific tactical cue
        if state.round == 1 || state.round == 13 {
            out.push(AdviceCandidate {
                key: format!("pistol_opener_{}", side.label_tr()),
                category: "Tabanca Raundu".into(),
                headline: if side == TeamSide::CT {
                    "Pistol Raundu: Kafa Hizası & Geri Çekilme".into()
                } else {
                    "Pistol Raundu: Yakın Mesafe & Takım İvmesi".into()
                },
                detail: if side == TeamSide::CT {
                    "USP-S ile uzak mesafe tek tek vur; ilk temastan sonra geri düşüp takımı bekle."
                        .into()
                } else {
                    "Glock ile zırhlı oyuncuya yakın mesafede grup halinde bas; bombayı erken kur."
                        .into()
                },
                utility_tip: if side == TeamSide::CT {
                    "En az bir oyuncuda kit veya smoke bulunması A/B savunmasını kilitler.".into()
                } else {
                    "Giriş öncesi kısa bir flash rakip USP pozisyonunu bozar.".into()
                },
                tone: Severity::Medium,
            });
        } else if prev_round_won == Some(true) && (state.round == 2 || state.round == 14) {
            out.push(AdviceCandidate {
                key: "anti_eco_discipline".into(),
                category: "Anti-Eco".into(),
                headline: "Anti-Eco: Silah Düşürme & Uzaktan Oyna".into(),
                detail: "Rakip tabanca/force çıkabilir. Yakın köşelere tek başına kafa uzatıp silah kaptırma."
                    .into(),
                utility_tip: "SMG veya tüfek ile uzun açıdan oyna; köşeleri utility ile temizle."
                    .into(),
                tone: Severity::Medium,
            });
        } else if state.money < 2000 && state.consecutive_losses <= 2 {
            out.push(AdviceCandidate {
                key: "eco_stack_info".into(),
                category: "Ekonomi".into(),
                headline: "Eco Raundu: Tek Bölgeye Yığıl & Silah Çal".into(),
                detail: format!(
                    "Bütçe ${} — sonraki raund tam alım için paranı $2000 altına düşürme.",
                    state.money
                ),
                utility_tip: if side == TeamSide::CT {
                    "Zayıf silahlarla tek site'a yakın stack kurup silah düşürmeyi hedefle.".into()
                } else {
                    "Hızlı 5 kişi tek kapıya baskı kurup en az 1-2 CT silahı düşür.".into()
                },
                tone: Severity::Info,
            });
        }

        // 6. Map-specific opener cues (10 active/classic CS2 maps, multiple rotating tips)
        for (idx, cue) in map_opener_cues(&norm_map, side).iter().enumerate() {
            out.push(AdviceCandidate {
                key: format!("map_{norm_map}_{}_{idx}", side.label_tr()),
                category: "Harita Açılışı",
                headline: cue.headline.to_string(),
                detail: cue.detail.to_string(),
                utility_tip: cue.utility.to_string(),
                tone: Severity::Info,
            });
        }

        // 7. Generic rotating fundamentals so ring buffer never gets stuck
        let fundamentals = [
            (
                "fund_crosshair_placement",
                "Crosshair Yerleşimi",
                "Crosshair'i duvar dibine değil, rakibin çıkış tepkine göre yarım adım açığa koy.",
                "Köşe dönerken sadece tek yön tuşu (A veya D) ile keskin açıl.",
            ),
            (
                "fund_trade_spacing",
                "Takas Mesafesi",
                "Öndeki oyuncunun ne arkasında saklan ne de üstüne yapış; 1.5 saniye takas mesafesinde yürü.",
                "Takım arkadaşın çatışmaya girdiği anda hemen açıyı kapatıp destek ver.",
            ),
            (
                "fund_utility_before_peek",
                "Önce Utility, Sonra Peek",
                "Elinde flash veya smoke varken kuru peek ile ölme; her düelloyu avantajına çevir.",
                "Pop-flash sonrası rakip dönerken ilk mermiyi gövdeye değil kafaya sabitle.",
            ),
            (
                "fund_info_patience",
                "Bilgi ve Sabır",
                "Erken raundda bilgi vermeden ses çıkarma; rakibin rotasyonunu kendi lehine kullan.",
                "Zaman CT lehine işlerken gereksiz agresif hamleden kaçın.",
            ),
        ];

        for (key, headline, detail, util) in fundamentals {
            out.push(AdviceCandidate {
                key: key.to_string(),
                category: "Temel Kural",
                headline: headline.to_string(),
                detail: detail.to_string(),
                utility_tip: util.to_string(),
                tone: Severity::Info,
            });
        }

        out
    }
}

pub fn compute_buy_call(state: &LiveGsiState, prev_round_won: Option<bool>) -> String {
    let money = state.money;
    let side = state.local_team;
    let needs_kit = side == TeamSide::CT && money >= 400 && !state.defuse_kit;
    let is_pistol = state.round == 1 || state.round == 13;

    let base = if is_pistol {
        if needs_kit {
            return "DEFUSE KIT UNUTMA".to_string();
        }
        "TABANCA".to_string()
    } else if prev_round_won == Some(true)
        && (state.round == 2 || state.round == 14)
        && money >= 2200
    {
        "ANTI-ECO".to_string()
    } else {
        let full_threshold = match side {
            TeamSide::CT => 4300,
            TeamSide::T | TeamSide::Unknown => 3900,
        };
        let has_rifle_already = state
            .active_weapon
            .as_ref()
            .is_some_and(|w| w.kind == "rifle" || w.kind == "sniperrifle");

        if money >= full_threshold || (has_rifle_already && money >= 1400) {
            "FULL BUY".to_string()
        } else if money >= 2400 || (money >= 1900 && state.loss_bonus >= 2400) {
            "HALF/FORCE".to_string()
        } else {
            "ECO / SAVE".to_string()
        }
    };

    if needs_kit {
        format!("{base} · DEFUSE KIT UNUTMA")
    } else {
        base
    }
}

struct MapCue {
    headline: &'static str,
    detail: &'static str,
    utility: &'static str,
}

fn normalize_map_key(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("de_")
        .or_else(|| lower.strip_prefix("cs_"))
        .or_else(|| lower.strip_prefix("ar_"))
        .unwrap_or(&lower);
    if stripped.contains("mirage") {
        "mirage".into()
    } else if stripped.contains("inferno") {
        "inferno".into()
    } else if stripped.contains("dust") {
        "dust2".into()
    } else if stripped.contains("ancient") {
        "ancient".into()
    } else if stripped.contains("anubis") {
        "anubis".into()
    } else if stripped.contains("nuke") {
        "nuke".into()
    } else if stripped.contains("cache") {
        "cache".into()
    } else if stripped.contains("overpass") {
        "overpass".into()
    } else if stripped.contains("train") {
        "train".into()
    } else if stripped.contains("vertigo") {
        "vertigo".into()
    } else {
        stripped.to_string()
    }
}

fn map_opener_cues(map_key: &str, side: TeamSide) -> &'static [MapCue] {
    match (map_key, side) {
        ("mirage", TeamSide::T) => &[
            MapCue {
                headline: "Mirage T: Window Smoke & Mid Kontrolü",
                detail: "Açılışta Window smoke ile Mid baskısı kur; Connector ve Short'u aynı anda zorla.",
                utility: "Spawn'dan Window smoke + Catwalk flash ikilisi Mid'i bedava açar.",
            },
            MapCue {
                headline: "Mirage T: A Ramp & Palace Eşzamanlı Giriş",
                detail: "CT + Stairs + Jungle smoke'ları oturmadan A'ya tek başına çıkma.",
                utility: "Palace oyuncusu çıkışta Ramp için yüksek flash bırakmalı.",
            },
            MapCue {
                headline: "Mirage T: Underpass Split & B Baskısı",
                detail: "Mid'den Short'a sarkan oyuncuyla Apartments çıkışı saniye farkıyla birleşmeli.",
                utility: "Short'tan Market Window smoke B retake'i tamamen keser.",
            },
        ],
        ("mirage", _) => &[
            MapCue {
                headline: "Mirage CT: Mid Bilgi & Connector Desteği",
                detail: "Window oyuncusu erken düşerse Connector ve Short oyuncusu hemen çapraz açıya geçsin.",
                utility: "Mid açılışına HE veya molotov T temposunu ilk 10 saniyede kırar.",
            },
            MapCue {
                headline: "Mirage CT: A Site Çapraz Ateş",
                detail: "Ramp ve Palace'a aynı anda açık verme; Ticket/Stairs üzerinden kapalı açı tut.",
                utility: "Ramp ağzı molotov erken execute'u erteler.",
            },
            MapCue {
                headline: "Mirage CT: B Apartments Anti-Rush",
                detail: "Van/Bench üstünden ses aldıktan sonra erken flash ile Apartments çıkışını cezalandır.",
                utility: "Deep Apps molotov + tek smoke B kontrolünü garantiye alır.",
            },
        ],
        ("inferno", TeamSide::T) => &[
            MapCue {
                headline: "Inferno T: Muz (Banana) Kontrolü Şart",
                detail: "Raund başında 2 kişiyle Banana util savaşına gir; Car/Half-wall'ı almadan harita sıkışır.",
                utility: "Car molotov + Anti-flash pozisyonu CT agresifliğini kırar.",
            },
            MapCue {
                headline: "Inferno T: Mid & Apartments Baskısı",
                detail: "Top Mid ve Apps kontrolüyle CT'nin Banana'ya 3 kişi yığmasını engelle.",
                utility: "Moto/Library veya Long smoke A execute'unu çok rahatlatır.",
            },
            MapCue {
                headline: "Inferno T: B Geçişte CT & Coffins Smoke",
                detail: "B'ye girerken hem CT hem Coffins kapanmadan First/Newbox'a kör koşma.",
                utility: "Newbox/Dark köşesini molotov ile temizlemeden bombayı kurma.",
            },
        ],
        ("inferno", _) => &[
            MapCue {
                headline: "Inferno CT: Banana İlk 15 Saniye Util Paylaşımı",
                detail: "B ikilisi tek seferde tüm bombalarını yakmasın; molotov ve HE'yi sırayla kullan.",
                utility: "İlk molotov bittikten sonra derin smoke veya counter-flash ile zaman kazan.",
            },
            MapCue {
                headline: "Inferno CT: A Apps & Short Çapraz Tutuş",
                detail: "Balcony/Pit ile Long oyuncusu birbirini koruyan açılarda dursun.",
                utility: "Kısa mesafe Apps sesi alınca Stairs'ten destek flash iste.",
            },
            MapCue {
                headline: "Inferno CT: Geç Raund Bilgi Tutuşu",
                detail: "35 sn kala 2v2/3v3 durumlarda gereksiz ileri çıkma; smoke arkasında çapraz kal.",
                utility: "Bomba düşmeden son smoke'unu retake için saklamaya çalış.",
            },
        ],
        ("dust2", TeamSide::T) => &[
            MapCue {
                headline: "Dust2 T: Long Kontrolü & Köşe Flash",
                detail: "Long kapısından çıkarken spawn'daki arkadaşından gökyüzü pop-flash iste.",
                utility: "CT Cross smoke atılmadan A site içine çıkma; AWP'ye açık hedef olma.",
            },
            MapCue {
                headline: "Dust2 T: Mid-to-B Split Baskısı",
                detail: "Xbox smoke sonrası Mid kapısından çıkarak B Tünel ile aynı anda B'ye baskı kur.",
                utility: "CT Mid kapısı flash + B Pencere smoke savunmayı dağıtır.",
            },
            MapCue {
                headline: "Dust2 T: Catwalk (Short) Hızlı Ağırlık",
                detail: "Xbox smoke ile Mid keskin nişancısını kapatıp Short merdivenine grupça çık.",
                utility: "Site/Goose için Stairs üstünden flash + molotov kullan.",
            },
        ],
        ("dust2", _) => &[
            MapCue {
                headline: "Dust2 CT: Long Kapısı Erken Takım Oyunu",
                detail: "En iyi spawn ile Long'u util desteğiyle al ya da tamamen bırakıp A Crossfire'a çekil.",
                utility: "Long köşeye erken molotov + deep flash tek başına ölmeyi önler.",
            },
            MapCue {
                headline: "Dust2 CT: Mid Kapı Bilgisi & Short Desteği",
                detail: "Mid oyuncusu Xbox ve Lower Tunnel hareketini anlık bildirsin; Short boş kalmasın.",
                utility: "Short merdivenine tek smoke T split hızını keser.",
            },
            MapCue {
                headline: "Dust2 CT: B Tünel İçi Sabır",
                detail: "B'de tek oyuncu Tünel ağzına çıkmasın; Car veya Window arkasından ilk bilgiyi al.",
                utility: "Tünel ağzına erken molotov + geç smoke rush'ı tamamen durdurur.",
            },
        ],
        ("ancient", TeamSide::T) => &[
            MapCue {
                headline: "Ancient T: Mid & Donut Hızlı Hakimiyet",
                detail: "Red/Mid kontrolünü almak CT rotasyonlarını yarıya böler; Elbow'a util ile çık.",
                utility: "Red/Mid smoke + Elbow molotov açılış düellosunu lehine çevirir.",
            },
            MapCue {
                headline: "Ancient T: B Ramp & Lane Split",
                detail: "Cave (Jaguar) üzerinden çıkan oyuncuyla Ramp ekibi aynı anda B'ye temas etsin.",
                utility: "Long & Short B smoke'ları site içini izole eder.",
            },
        ],
        ("ancient", _) => &[
            MapCue {
                headline: "Ancient CT: Mid İlk Temas Util Savunması",
                detail: "Raund başında Mid kapısına hızlı HE + molotov atıp T'lerin ücretsiz Mid almasını engelle.",
                utility: "Donut desteği gelmeden açık Mid düellosuna tek başına girme.",
            },
            MapCue {
                headline: "Ancient CT: Cave & B Ramp Çiftli Kurgu",
                detail: "B oyuncusu Lane/Cave sesini alır almaz A Donut oyuncusu hızlı rotasyon başlatsın.",
                utility: "Ramp ağzına zamanlı smoke + flash B rush'ını kırar.",
            },
        ],
        ("anubis", TeamSide::T) => &[
            MapCue {
                headline: "Anubis T: Water (Canal) & Connector Kontrolü",
                detail: "Mid ve Canal kontrolü Anubis'te hem A hem B split kapılarını açar.",
                utility: "Mid House smoke + Canal flash ile Connector kapısını zorla.",
            },
            MapCue {
                headline: "Anubis T: B Main & Palace Eşzamanlı Giriş",
                detail: "B'ye girerken Heaven/Alley smoke'larını atıp Connector baskısıyla savunmayı böl.",
                utility: "Back-site sütun arkası için molotov atmadan plant'e oturma.",
            },
        ],
        ("anubis", _) => &[
            MapCue {
                headline: "Anubis CT: Canal & Mid Bilgi Yarışı",
                detail: "T'ler çok hızlı Canal alabilir; erken bilgi sonrası A Main / Connector çaprazına çekil.",
                utility: "Canal suyuna erken HE veya molotov agresif T çıkışını yıpratır.",
            },
            MapCue {
                headline: "Anubis CT: B Site Derin Savunma",
                detail: "B Main ağzında tek başına peekleme; Pillar ve Heaven/CT arasında çapraz açı kur.",
                utility: "B Main smoke bittiğinde flash destekli tekrar bilgi al.",
            },
        ],
        ("nuke", TeamSide::T) => &[
            MapCue {
                headline: "Nuke T: Outside (Dış) Smoke Duvarı & Secret",
                detail: "Outside smoke duvarı ile Garage/Main görüşünü kesip Secret üzerinden B'ye in.",
                utility: "İki doğru dış smoke tüm haritanın savunmasını geriye iter.",
            },
            MapCue {
                headline: "Nuke T: Squeaky & Hut Hızlı A Girişi",
                detail: "Main kapısından ses/flash ile destek verip Hut çıkışıyla Heaven açısını boz.",
                utility: "Heaven veya Main'e smoke/flash atmadan Vent'e atlama.",
            },
        ],
        ("nuke", _) => &[
            MapCue {
                headline: "Nuke CT: Outside Bilgisi & Vent Rotasyonu",
                detail: "Dışarıda smoke duvarı kurulduğunda Garage oyuncusu hemen Secret/Vent uyarısı versin.",
                utility: "Yard/Secret inişine zamanlı molotov veya smoke T splitini yavaşlatır.",
            },
            MapCue {
                headline: "Nuke CT: A Heaven & Hut Çapraz Ateş",
                detail: "Hut ve Squeaky kapıları aynı anda açıldığında Heaven + Main çaprazını koru.",
                utility: "Squeaky kapısı kırılırsa hemen flash veya HE ile yanıt ver.",
            },
        ],
        ("cache", TeamSide::T) => &[
            MapCue {
                headline: "Cache T: Mid Kontrolü & Boost Baskısı",
                detail: "Mid/Garage kontrolünü Whitebox smoke ve Vent desteğiyle almadan iki site da sıkışır.",
                utility: "Z/Connector smoke + Sandbags molotov Mid hakimiyetini verir.",
            },
            MapCue {
                headline: "Cache T: A Main & Squeaky Senkronizasyonu",
                detail: "Forklift ve Quad açıları için util harcayıp Squeaky ile aynı saniyede çık.",
                utility: "Forklift arkasına molotov + Truck smoke A girişini kolaylaştırır.",
            },
        ],
        ("cache", _) => &[
            MapCue {
                headline: "Cache CT: Mid & Vent İletişimi",
                detail: "Mid oyuncusu smoke yerse Whitebox ve Connector arasında kör spam yerine açı tutsun.",
                utility: "A Main ve B Main girişlerine ilk 15 saniye HE/molotov ile bilgi kes.",
            },
            MapCue {
                headline: "Cache CT: A Site Quad & Forklift Paylaşımı",
                detail: "Squeaky ve Main aynı anda patladığında tek kişi Quad'da kilitlenmesin, geri adım at.",
                utility: "A Main ağzı smoke retake penceresini canlı tutar.",
            },
        ],
        ("overpass", TeamSide::T) => &[
            MapCue {
                headline: "Overpass T: Connector & Bathrooms Hakimiyeti",
                detail: "Long ve Toilets kontrolünü erken almak CT'yi A/B arasında kör bırakır.",
                utility: "Toilets içi flash + Divider smoke güvenli Mid kontrolü sağlar.",
            },
            MapCue {
                headline: "Overpass T: B Monster & Short Eşzamanlı Baskı",
                detail: "Monster smoke + Water girişiyle Heaven'ı izole edip Pillar/Default'a kur.",
                utility: "Heaven ve Bridge smoke'ları atılmadan site ortasına koşma.",
            },
        ],
        ("overpass", _) => &[
            MapCue {
                headline: "Overpass CT: B Monster & Short Çiftli Tutuş",
                detail: "Water ve Monster seslerini aynı anda duy; B oyuncusu erken düşerse A hızlı döner.",
                utility: "Monster tünel çıkışına derin molotov + HE rush'ı parçalar.",
            },
            MapCue {
                headline: "Overpass CT: Fountain & Toilets Bilgi Oyunu",
                detail: "Fountain'da agresif bilgi aldıktan sonra Long/Toilets çaprazına güvenli geri çekil.",
                utility: "Toilets çıkışını kesen smoke A savunmasına 18 saniye kazandırır.",
            },
        ],
        ("train", TeamSide::T) => &[
            MapCue {
                headline: "Train T: Ivy & Main Çift Koldan A Girişi",
                detail: "Main çıkışıyla Ivy oyuncusu aynı anda E-box/Old Bomb açısına baskı kurmalı.",
                utility: "Z/Connector ve Hell smoke'ları AWP açılarını tamamen kapatır.",
            },
            MapCue {
                headline: "Train T: B Ramp & Upper Hızlı Baskı",
                detail: "Upper ve Ramp ayrımıyla B'ye inip Olof/Back-6 açısını util ile temizle.",
                utility: "Bomb train arkasına molotov + Lower smoke B kurulumunu korur.",
            },
        ],
        ("train", _) => &[
            MapCue {
                headline: "Train CT: Ivy & Main AWP Açısı Desteği",
                detail: "A'da 2-3 tren arası uzun hatları çapraz tut; Ivy düşerse A Main arkası kapanır.",
                utility: "A Main ağzına erken molotov T çıkışını tek sıraya zorlar.",
            },
            MapCue {
                headline: "Train CT: B Ramp Ses & Geç Rotasyon",
                detail: "Upper sesini aldığında B rampasından aşağı geri çekilip Upper/Lower çaprazı kur.",
                utility: "Ramp ağzına zamanlı smoke + HE erken patlamayı önler.",
            },
        ],
        ("vertigo", TeamSide::T) => &[
            MapCue {
                headline: "Vertigo T: A Ramp Kontrolü & Smoke Duvarı",
                detail: "Ramp kontrolünü alıp A site smoke duvarını kur; Elevator ve Heaven'ı kapat.",
                utility: "Yellow/Sandbags molotov atılmadan A'ya bombayı taşıma.",
            },
            MapCue {
                headline: "Vertigo T: Mid & B Merdiven Split",
                detail: "Mid'den CT Spawn'a sarkan oyuncuyla B Stairs girişi aynı anda patlasın.",
                utility: "B Default/Quad arkasını HE ve molotov ile boşalt.",
            },
        ],
        ("vertigo", _) => &[
            MapCue {
                headline: "Vertigo CT: Ramp Ses & Karşı Util",
                detail: "A Ramp'ta ses verdiğin an duvar spam yersin; bilgiyi sessiz al ve karşı util kullan.",
                utility: "Ramp ağzına molotov + Sandbags arkası flash saldırıyı durdurur.",
            },
            MapCue {
                headline: "Vertigo CT: Mid & B Stairs Denge Tutuşu",
                detail: "Mid boş bırakılırsa her iki site'ın arkası açılır; Mid oyuncusu info odaklı kalsın.",
                utility: "B Stairs üstüne erken smoke T temposunu yavaşlatır.",
            },
        ],
        _ => &[
            MapCue {
                headline: "Harita Kontrolü & Takım İletişimi",
                detail: "Raund başında ana koridor bilgisini güvenli topla ve takım arkadaşınla açı paylaş.",
                utility: "İlk temasta utilini cebinde bırakma; alanı kapatmak için zamanlı kullan.",
            },
            MapCue {
                headline: "Dengeli Rotasyon & Çapraz Ateş",
                detail: "Ses veya bomba bilgisi görmeden erken rotasyon yapma; arka kapıyı koru.",
                utility: "Retake veya execute öncesi en az bir smoke/flash saklamaya özen göster.",
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LiveWeapon;

    #[test]
    fn anti_repetition_rotates_four_distinct_cards() {
        let mut advisor = LiveAdvisor::new();
        let mut state = LiveGsiState {
            map_name: "de_mirage".into(),
            round: 3,
            round_phase: "freezetime".into(),
            local_team: TeamSide::T,
            money: 4500,
            loss_bonus: 1400,
            ..Default::default()
        };

        let mut headlines = Vec::new();
        for r in 3..7 {
            state.round = r;
            let card = advisor.generate_card(&state, &[], None);
            assert!(
                !headlines.contains(&card.headline),
                "Repeated headline on round {r}: {}",
                card.headline
            );
            headlines.push(card.headline);
        }
        assert_eq!(advisor.recent_keys().len(), 4);
    }

    #[test]
    fn buy_calls_cover_mr12_and_defuse_kit_rule() {
        let ct_no_kit = LiveGsiState {
            round: 5,
            local_team: TeamSide::CT,
            money: 4600,
            defuse_kit: false,
            loss_bonus: 1400,
            ..Default::default()
        };
        let call = compute_buy_call(&ct_no_kit, Some(false));
        assert!(call.contains("FULL BUY"));
        assert!(call.contains("DEFUSE KIT UNUTMA"));

        let ct_pistol_no_kit = LiveGsiState {
            round: 1,
            local_team: TeamSide::CT,
            money: 800,
            defuse_kit: false,
            ..Default::default()
        };
        assert!(compute_buy_call(&ct_pistol_no_kit, None).contains("DEFUSE KIT UNUTMA"));

        let anti_eco = LiveGsiState {
            round: 2,
            local_team: TeamSide::T,
            money: 3100,
            ..Default::default()
        };
        assert_eq!(compute_buy_call(&anti_eco, Some(true)), "ANTI-ECO");

        let half_force = LiveGsiState {
            round: 4,
            local_team: TeamSide::T,
            money: 2600,
            loss_bonus: 2400,
            ..Default::default()
        };
        assert_eq!(compute_buy_call(&half_force, Some(false)), "HALF/FORCE");

        let eco = LiveGsiState {
            round: 6,
            local_team: TeamSide::T,
            money: 1500,
            loss_bonus: 1900,
            ..Default::default()
        };
        assert_eq!(compute_buy_call(&eco, Some(false)), "ECO / SAVE");

        let ct_with_rifle_and_kit = LiveGsiState {
            round: 7,
            local_team: TeamSide::CT,
            money: 1600,
            defuse_kit: true,
            active_weapon: Some(LiveWeapon {
                name: "m4a1_silencer".into(),
                kind: "rifle".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(compute_buy_call(&ct_with_rifle_and_kit, Some(true)), "FULL BUY");
    }

    #[test]
    fn tilt_guard_triggers_after_three_consecutive_losses() {
        let mut advisor = LiveAdvisor::new();
        let state = LiveGsiState {
            map_name: "de_ancient".into(),
            round: 8,
            round_phase: "freezetime".into(),
            local_team: TeamSide::CT,
            money: 4400,
            defuse_kit: true,
            consecutive_losses: 3,
            loss_bonus: 2900,
            ..Default::default()
        };
        let card = advisor.generate_card(&state, &[], Some(false));
        assert_eq!(card.category, "Mental & Tempo");
        assert!(card.headline.contains("Momentum"));
    }

    #[test]
    fn map_openers_exist_for_all_ten_maps() {
        for map in [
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
        ] {
            let key = normalize_map_key(map);
            assert!(map_opener_cues(&key, TeamSide::CT).len() >= 2);
            assert!(map_opener_cues(&key, TeamSide::T).len() >= 2);
        }
    }
}
