use crate::coach::maps_playbook::evaluate_map_playbook_rules;
use crate::model::{
    CoachDomain, DuelOutcome, JumpTarget, LongitudinalBaseline, MatchRecord, PlayerMatchStats,
    PlayerRole, RuleStatus, Severity, SkillTier, TSideRuleScore, TeamSide, UtilityKind,
    WeaponClass,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct CandidateRule {
    pub rule_id: String,
    pub domain: CoachDomain,
    pub severity: Severity,
    pub higher_is_better: bool,
    pub triggered: bool,
    pub evaluable: bool,
    pub base_priority: f32,
    pub title: String,
    pub diagnosis: String,
    pub evidence_rounds: Vec<u8>,
    pub evidence_zone: Option<String>,
    pub metric_label: String,
    pub metric_current: f32,
    pub metric_target: f32,
    pub metric_unit: String,
    pub career_baseline: Option<f32>,
    pub drill_variants: [(String, String); 3],
    pub jump_target: JumpTarget,
}

fn tier_val(tier: SkillTier, vals: [f32; 4]) -> f32 {
    match tier {
        SkillTier::Developing => vals[0],
        SkillTier::Intermediate => vals[1],
        SkillTier::Advanced => vals[2],
        SkillTier::ProTarget => vals[3],
    }
}

fn severity_from_gap(gap: f32, med: f32, high: f32, crit: f32) -> Severity {
    if gap >= crit {
        Severity::Critical
    } else if gap >= high {
        Severity::High
    } else if gap >= med {
        Severity::Medium
    } else {
        Severity::Info
    }
}

fn sorted_unique_rounds(mut rounds: Vec<u8>) -> Vec<u8> {
    rounds.sort_unstable();
    rounds.dedup();
    rounds.truncate(8);
    rounds
}

fn top_zone_from_counts(zones: &[&str]) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for z in zones {
        let trimmed = z.trim();
        if trimmed.is_empty() || trimmed.to_ascii_lowercase().contains("bilinmeyen") {
            continue;
        }
        *counts.entry(trimmed).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(z, _)| z.to_string())
}

fn is_rifle_name(weapon: &str) -> bool {
    let w = weapon.to_ascii_lowercase();
    w.contains("ak47")
        || w.contains("m4a")
        || w.contains("famas")
        || w.contains("galil")
        || w.contains("aug")
        || w.contains("sg556")
}

fn is_sniper_name(weapon: &str) -> bool {
    let w = weapon.to_ascii_lowercase();
    w.contains("awp") || w.contains("ssg08") || w.contains("scar20") || w.contains("g3sg1")
}

fn opt_pos(v: f32) -> Option<f32> {
    if v > 0.0 {
        Some(v)
    } else {
        None
    }
}

pub fn evaluate_all_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    target_tier: SkillTier,
    baseline: &LongitudinalBaseline,
) -> Vec<CandidateRule> {
    let mut out = Vec::with_capacity(36);
    let sid = &player.steam_id;

    evaluate_aim_rules(record, player, sid, target_tier, baseline, &mut out);
    evaluate_duel_rules(record, player, sid, target_tier, baseline, &mut out);
    evaluate_utility_rules(record, player, sid, target_tier, baseline, &mut out);
    evaluate_economy_rules(record, player, sid, target_tier, &mut out);
    evaluate_tside_rules(player, target_tier, &mut out);
    evaluate_role_side_rules(record, player, sid, target_tier, &mut out);

    for z in evaluate_map_playbook_rules(record, player, target_tier) {
        out.push(CandidateRule {
            rule_id: z.rule_id,
            domain: z.domain,
            severity: z.severity,
            higher_is_better: false,
            triggered: true,
            evaluable: true,
            base_priority: z.base_priority,
            title: z.title,
            diagnosis: z.diagnosis,
            evidence_rounds: z.evidence_rounds,
            evidence_zone: Some(z.evidence_zone),
            metric_label: z.metric_label,
            metric_current: z.metric_current,
            metric_target: z.metric_target,
            metric_unit: z.metric_unit,
            career_baseline: None,
            drill_variants: z.drill_variants,
            jump_target: z.jump_target,
        });
    }

    out
}

fn evaluate_aim_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    sid: &str,
    tier: SkillTier,
    baseline: &LongitudinalBaseline,
    out: &mut Vec<CandidateRule>,
) {
    // 1. aim.counter_strafe_rifle
    let rifle_mv = player
        .aim
        .weapon_class_movement
        .iter()
        .find(|w| w.class == WeaponClass::Rifle);
    let (rifle_shots, rifle_cs) = if let Some(rm) = rifle_mv {
        (rm.shots, rm.counter_strafe_pct)
    } else {
        (player.aim.total_shots, player.aim.counter_strafe_pct)
    };
    let cs_target = tier_val(tier, [70.0, 78.0, 84.0, 90.0]);
    let cs_evaluable = rifle_shots >= 15;
    let cs_gap = (cs_target - rifle_cs).max(0.0);
    let rifle_bad_rounds: Vec<u8> = record
        .duels
        .iter()
        .filter(|d| {
            d.shots
                .iter()
                .any(|s| s.shooter_steam_id == sid && is_rifle_name(&s.weapon) && s.speed > 85.0)
        })
        .map(|d| d.round)
        .collect();
    let rifle_rounds = sorted_unique_rounds(rifle_bad_rounds);
    out.push(CandidateRule {
        rule_id: "aim.counter_strafe_rifle".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(cs_gap, 4.0, 10.0, 18.0),
        higher_is_better: true,
        triggered: cs_evaluable && rifle_cs < cs_target,
        evaluable: cs_evaluable,
        base_priority: 82.0 + cs_gap * 1.5,
        title: "Tüfek counter-strafe duruşu aksıyor".to_string(),
        diagnosis: format!(
            "{rifle_shots} tüfek atışında temiz duruş oranı %{rifle_cs:.1} (hedef: %{cs_target:.1}). İlk mermiler hız tamamen düşmeden sıkılıyor."
        ),
        evidence_rounds: rifle_rounds,
        evidence_zone: None,
        metric_label: "Tüfek Counter-Strafe".to_string(),
        metric_current: rifle_cs,
        metric_target: cs_target,
        metric_unit: "%".to_string(),
        career_baseline: opt_pos(baseline.career_counter_strafe),
        drill_variants: [
            (
                "A-D Frenleme & İlk Mermi Disiplini".to_string(),
                "Boş sunucuda duvara karşı 50 kez A-D tam duruş sonrası tek mermi (one-tap) at; nişangâh açılması sıfırlanmadan tetiğe basma.".to_string(),
            ),
            (
                "Prefire Haritasında Counter-Strafe Ritmi".to_string(),
                "Refrag/Prefire antrenmanında her köşe çıkışında tam ters yöne dokunarak (counter-strafe) 100 botu durarak vur; yürüyerek sıkılan her atışı say.".to_string(),
            ),
            (
                "Yüksek Tempo DM'de Stop-Shoot Zorunluluğu".to_string(),
                "10 dakika FFA Deathmatch boyunca sprey yasak: yalnız tam duruşlu 2'li burst at, hareketliyken bastığın an elini klavyeden çek.".to_string(),
            ),
        ],
        jump_target: JumpTarget::AimHitbox,
    });

    // 2. aim.counter_strafe_sniper
    let sniper_mv = player
        .aim
        .weapon_class_movement
        .iter()
        .find(|w| w.class == WeaponClass::Sniper);
    let sniper_target = tier_val(tier, [78.0, 86.0, 92.0, 96.0]);
    if let Some(sm) = sniper_mv {
        let eval = sm.shots >= 5;
        let gap = (sniper_target - sm.counter_strafe_pct).max(0.0);
        let sniper_rounds = sorted_unique_rounds(
            record
                .duels
                .iter()
                .filter(|d| {
                    d.shots.iter().any(|s| {
                        s.shooter_steam_id == sid && is_sniper_name(&s.weapon) && s.speed > 55.0
                    })
                })
                .map(|d| d.round)
                .collect(),
        );
        out.push(CandidateRule {
            rule_id: "aim.counter_strafe_sniper".to_string(),
            domain: CoachDomain::Aim,
            severity: severity_from_gap(gap, 5.0, 12.0, 20.0),
            higher_is_better: true,
            triggered: eval && sm.counter_strafe_pct < sniper_target,
            evaluable: eval,
            base_priority: 74.0 + gap * 1.4,
            title: "Sniper atışlarında erken tetik (hareketli şut)".to_string(),
            diagnosis: format!(
                "{} sniper atışının yalnızca %{:.1}'inde hız duruş sınırının altındaydı (hedef: %{:.1}). Scope açarken hız sıfırlanmadan ateş ediliyor.",
                sm.shots, sm.counter_strafe_pct, sniper_target
            ),
            evidence_rounds: sniper_rounds,
            evidence_zone: None,
            metric_label: "Sniper Counter-Strafe".to_string(),
            metric_current: sm.counter_strafe_pct,
            metric_target: sniper_target,
            metric_unit: "%".to_string(),
            career_baseline: None,
            drill_variants: [
                (
                    "AWP Peek-Stop-Scope Sekansı".to_string(),
                    "Aim_botz'da hareket ederken scope aç, tam duruş anında 40 temiz AWP flick vur; dürbün bulanıklığı bitmeden tetik çekme.".to_string(),
                ),
                (
                    "Ters Tuş Kilitleme & Çıkış".to_string(),
                    "Her AWP peekinde ateş etmeden 150 ms önce ters yön tuşuna dokun ve atıştan sonra bıçak yerine Q/cover adımıyla çekil.".to_string(),
                ),
                (
                    "SSG/AWP Re-Peek Disiplini".to_string(),
                    "AWP DM sunucusunda yalnız açı tutma değil, her peek sonrası tam duruş + atış + açı değiştirme döngüsüyle 50 kill al.".to_string(),
                ),
            ],
            jump_target: JumpTarget::AimHitbox,
        });
    }

    // 3. aim.spray_overcommit
    let late_target = tier_val(tier, [16.0, 22.0, 27.0, 32.0]);
    let spray_eval = player.aim.late_spray_shots >= 8;
    let early = player.aim.early_spray_acc_pct;
    let late = player.aim.late_spray_acc_pct;
    let steep_drop = early >= 25.0 && late < early * 0.55;
    let late_gap = (late_target - late).max(0.0);
    let spray_triggered = spray_eval && (late < late_target || steep_drop);
    out.push(CandidateRule {
        rule_id: "aim.spray_overcommit".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(late_gap.max(if steep_drop { 6.0 } else { 0.0 }), 3.0, 7.0, 13.0),
        higher_is_better: true,
        triggered: spray_triggered,
        evaluable: spray_eval,
        base_priority: 72.0 + late_gap * 1.5,
        title: "4+ mermi sprey kontrolü bozuluyor".to_string(),
        diagnosis: format!(
            "İlk 3 mermide %{early:.1} olan isabet, 4+ mermili spreyde %{late:.1}'e düşüyor (hedef: %{late_target:.1}). İlk burst kaçınca spreyi bırakıp resetlemek yerine uzatıyorsun."
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "4+ Mermi Sprey İsabeti".to_string(),
        metric_current: late,
        metric_target: late_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "10 Mermilik Kısa Sprey & Reset".to_string(),
                "Recoil Master'da AK-47 ve M4 ile 10'ar mermilik kısa spreyleri %80+ göğüs kutusunda topla; 5. mermiden sonra hedef düştüyse spreyi kes.".to_string(),
            ),
            (
                "Burst → A-D Strafe → Burst Döngüsü".to_string(),
                "Orta-uzak mesafe hedeflerde 4 mermi sık, yana 2 adım counter-strafe at ve nişangâhı tekrar oturtup 2. burst'ü ver.".to_string(),
            ),
            (
                "Sprey Transfer & Yatay Recoil Kilidi".to_string(),
                "Recoil Master'da 6–14. mermilerdeki yatay çekişe odaklanarak hareketli hedef üzerinde 3x3 dakikalık transfer seti yap.".to_string(),
            ),
        ],
        jump_target: JumpTarget::AimHitbox,
    });

    // 4. aim.early_burst_acc
    let early_target = tier_val(tier, [26.0, 33.0, 39.0, 45.0]);
    let early_eval = player.aim.early_spray_shots >= 10;
    let early_gap = (early_target - early).max(0.0);
    out.push(CandidateRule {
        rule_id: "aim.early_burst_acc".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(early_gap, 4.0, 9.0, 15.0),
        higher_is_better: true,
        triggered: early_eval && early < early_target,
        evaluable: early_eval,
        base_priority: 76.0 + early_gap * 1.3,
        title: "İlk 3 mermi (burst) isabeti düşük".to_string(),
        diagnosis: format!(
            "{} erken atışta isabet oranı %{early:.1} (hedef: %{early_target:.1}). İlk temas nişangâh oturuşu ve mikro düzeltme tamamlanmadan ateş açılıyor.",
            player.aim.early_spray_shots
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "İlk 3 Mermi İsabeti".to_string(),
        metric_current: early,
        metric_target: early_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "2-Mermilik Kontrollü Burst Alıştırması".to_string(),
                "Aim_botz'da 100 hedefi yalnız 2'li burst ile indir; ilk mermi hedefe tam oturmadan ikinciyi hızlandırma.".to_string(),
            ),
            (
                "Mikro-Düzeltme (Micro-Adjustment) Seti".to_string(),
                "Hareketli botlarda ilk flick sonrası 50 ms mikro düzeltme yapıp tetiğe basma pratiği uygula (3 tur x 50 kill).".to_string(),
            ),
            (
                "Pistol & Rifle İlk Mermi Tutarlılığı".to_string(),
                "HS-only DM'de 10 dakika yalnız ilk 2 mermiye izin ver; ıskalarsan sprey atmak yerine yeniden konumlan.".to_string(),
            ),
        ],
        jump_target: JumpTarget::AimHitbox,
    });

    // 5. aim.crosshair_head_level
    let head_target = tier_val(tier, [4.8, 3.5, 2.6, 1.9]);
    let head_eval = player.aim.head_error_samples >= 5 && player.aim.head_error_deg > 0.0;
    let head_err = player.aim.head_error_deg;
    let head_gap = (head_err - head_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "aim.crosshair_head_level".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(head_gap, 0.5, 1.4, 2.5),
        higher_is_better: false,
        triggered: head_eval && head_err > head_target,
        evaluable: head_eval,
        base_priority: 77.0 + head_gap * 8.0,
        title: "Nişangâh kafa hizasının dışında geziyor".to_string(),
        diagnosis: format!(
            "{} örnekte ortalama kafa açısı sapması {:.2}° (hedef: ≤{:.1}°). Köşe dönüşlerinde ön nişan (pre-aim) kafa çizgisinin altında kalıyor.",
            player.aim.head_error_samples, head_err, head_target
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "Kafa Hizası Sapması".to_string(),
        metric_current: head_err,
        metric_target: head_target,
        metric_unit: "°".to_string(),
        career_baseline: opt_pos(baseline.career_head_error),
        drill_variants: [
            (
                "Köşe Çizgisi Boyunca Kafa Seviyesi Tarama".to_string(),
                "Haritanın kutu/duvar referans çizgilerini kullanarak bir sonraki köşeye nişangâhı yerden değil kafa çizgisinden sürükle.".to_string(),
            ),
            (
                "Yükseklik Değişimlerinde Prefire".to_string(),
                "Yokuş ve merdivenlerde (Ramp, Short, Banana) nişangâh yüksekliğini adımdan önce güncelle; 50 bot prefire yap.".to_string(),
            ),
            (
                "Yalnız Kafa HS-DM Odak Seti".to_string(),
                "10 dakika HS-Only DM oyna; nişangâhın duvardan ayrılmadan doğrudan rakip kafasıyla buluştuğunu doğrula.".to_string(),
            ),
        ],
        jump_target: JumpTarget::AimHitbox,
    });

    // 6. aim.ttd_slow
    let ttd_target = tier_val(tier, [480.0, 390.0, 320.0, 260.0]);
    let ttd_eval = player.aim.ttd_samples >= 4 && player.aim.median_ttd_ms > 0.0;
    let ttd = player.aim.median_ttd_ms;
    let ttd_gap = (ttd - ttd_target).max(0.0);
    let mut slow_duel_round: Option<u8> = None;
    let mut slow_duel_id: Option<String> = None;
    let mut slow_rounds = Vec::new();
    for d in &record.duels {
        let my_ttd = if d.player_a == sid {
            d.ttd_a_ms
        } else if d.player_b == sid {
            d.ttd_b_ms
        } else {
            None
        };
        if let Some(ms) = my_ttd {
            if ms > ttd_target {
                slow_rounds.push(d.round);
                if slow_duel_round.is_none() {
                    slow_duel_round = Some(d.round);
                    slow_duel_id = Some(d.id.clone());
                }
            }
        }
    }
    let slow_rounds = sorted_unique_rounds(slow_rounds);
    out.push(CandidateRule {
        rule_id: "aim.ttd_slow".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(ttd_gap, 35.0, 90.0, 160.0),
        higher_is_better: false,
        triggered: ttd_eval && ttd > ttd_target,
        evaluable: ttd_eval,
        base_priority: 75.0 + ttd_gap * 0.15,
        title: "İlk temasta hasar çıkarma (TTD) yavaş".to_string(),
        diagnosis: format!(
            "Medyan TTD {:.0} ms ({} temas; hedef: ≤{:.0} ms). Rakibi gördükten sonra nişangâhı hedefe oturtup ilk mermiyi çıkarma süresi uzuyor.",
            ttd, player.aim.ttd_samples, ttd_target
        ),
        evidence_rounds: slow_rounds,
        evidence_zone: None,
        metric_label: "Medyan TTD".to_string(),
        metric_current: ttd,
        metric_target: ttd_target,
        metric_unit: "ms".to_string(),
        career_baseline: opt_pos(baseline.career_ttd_ms),
        drill_variants: [
            (
                "Açı Tutma Mesafesi & Reaksiyon Payı".to_string(),
                "CT tutuşlarında köşe kenarına çok yakın (pixel-tight) nişan koymak yerine rakip geniş peek hızına göre 15–20 px boşluk bırak.".to_string(),
            ),
            (
                "Peek Öncesi Pre-Aim Kısaltma".to_string(),
                "Çıkacağın açıyı duvarın arkasından hayal edip fareyi önceden oturt; görüldükten sonraki flick mesafesini yarıya indir.".to_string(),
            ),
            (
                "Hızlı Temas Bot & Reaksiyon Döngüsü".to_string(),
                "Aim training'de 0.25 sn hedef görünme süreli hızlı tepki modunda 3x2 dakikalık set tamamla.".to_string(),
            ),
        ],
        jump_target: match slow_duel_round {
            Some(r) => JumpTarget::Duel {
                round: r,
                encounter_id: slow_duel_id,
            },
            None => JumpTarget::AimHitbox,
        },
    });

    // 7. aim.hitbox_leg_stomach
    let total_hits = player.hitbox.total_hits();
    let leg_stomach_hits = player.hitbox.stomach_hits + player.hitbox.legs_hits;
    let leg_stomach_pct = player.hitbox.pct(leg_stomach_hits);
    let legs_pct = player.hitbox.pct(player.hitbox.legs_hits);
    let hb_target = tier_val(tier, [42.0, 34.0, 27.0, 20.0]);
    let hb_eval = total_hits >= 15;
    let hb_gap = (leg_stomach_pct - hb_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "aim.hitbox_leg_stomach".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(hb_gap, 5.0, 11.0, 19.0),
        higher_is_better: false,
        triggered: hb_eval && leg_stomach_pct > hb_target,
        evaluable: hb_eval,
        base_priority: 70.0 + hb_gap * 1.1,
        title: "İsabetler karın/bacak bölgesine kayıyor".to_string(),
        diagnosis: format!(
            "{total_hits} isabetin %{leg_stomach_pct:.1}'i karın/bacağa gitti (bacak: %{legs_pct:.1}; hedef: ≤%{hb_target:.1}). Sprey aşağı aşırı çekiliyor veya nişangâh alçak başlıyor."
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "Karın/Bacak İsabet Payı".to_string(),
        metric_current: leg_stomach_pct,
        metric_target: hb_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Üst Gövde & Kafa Kilidi".to_string(),
                "Sprey başlangıcında fareyi 3. mermiden önce aşağı çekme; ilk 2 mermiyi omuz–kafa bandında tut.".to_string(),
            ),
            (
                "Çömelerek Sprey Alışkanlığını Kırma".to_string(),
                "Düellonun ilk anında hemen Ctrl basmak yerine ayakta 3 mermi burst at; bacak seviyesine inmeyi kes.".to_string(),
            ),
            (
                "Hitbox Haritasında Kafa–Göğüs Oranı".to_string(),
                "Bot DM'de en az %65 kafa + üst göğüs isabeti yakalayana kadar AK/M4 ile kontrollü 100 kill çıkar.".to_string(),
            ),
        ],
        jump_target: JumpTarget::AimHitbox,
    });

    // 8. aim.panic_reload
    let reload_target = tier_val(tier, [4.0, 2.0, 1.0, 0.0]);
    let reloads = player.aim.unnecessary_reloads;
    let reload_eval = player.rounds_played >= 8;
    let reload_gap = (reloads as f32 - reload_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "aim.panic_reload".to_string(),
        domain: CoachDomain::Aim,
        severity: severity_from_gap(reload_gap, 1.0, 3.0, 5.0),
        higher_is_better: false,
        triggered: reload_eval && (reloads as f32) > reload_target && reloads >= 2,
        evaluable: reload_eval,
        base_priority: 62.0 + reload_gap * 4.5,
        title: "Gereksiz şarjör değiştirme (panik reload)".to_string(),
        diagnosis: format!(
            "Maç içinde şarjörde yeterli mermi varken {reloads} kez gereksiz reload yapıldı (hedef: ≤{reload_target:.0}). Takas anında savunmasız yakalanma riski doğuyor."
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "Gereksiz Reload".to_string(),
        metric_current: reloads as f32,
        metric_target: reload_target,
        metric_unit: "kez".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "12+ Mermi Reload Yasağı".to_string(),
                "Kill aldıktan sonra şarjörde 12 veya üzeri mermi varsa R'ye basma; önce olası ikinci rakibin takasına hazır kal.".to_string(),
            ),
            (
                "Cover Arkası Reload Kuralı".to_string(),
                "Şarjör değiştirmeden önce mutlaka tam siper arkasına geç ve takım arkadaşınla açı paylaşımı yap.".to_string(),
            ),
            (
                "Tek Şarjör Çoklu Hedef DM".to_string(),
                "FFA DM'de mermi 5'in altına inmeden reload yapmadan arka arkaya 2–3 kill çıkarmaya çalış.".to_string(),
            ),
        ],
        jump_target: JumpTarget::AimHitbox,
    });
}

fn evaluate_duel_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    sid: &str,
    tier: SkillTier,
    baseline: &LongitudinalBaseline,
    out: &mut Vec<CandidateRule>,
) {
    // 9. duel.opening_dry_peek
    let open_target = tier_val(tier, [44.0, 50.0, 55.0, 60.0]);
    let open_eval = player.opening_attempts >= 3 && player.opening_deaths >= 2;
    let open_gap = (open_target - player.opening_win_pct).max(0.0);
    let open_loss_kills: Vec<_> = record
        .kills
        .iter()
        .filter(|k| k.is_opening && k.victim_steam_id == sid)
        .collect();
    let open_rounds = sorted_unique_rounds(open_loss_kills.iter().map(|k| k.round).collect());
    let open_zones: Vec<&str> = open_loss_kills
        .iter()
        .map(|k| k.victim_zone.as_str())
        .collect();
    let open_zone = top_zone_from_counts(&open_zones);
    out.push(CandidateRule {
        rule_id: "duel.opening_dry_peek".to_string(),
        domain: CoachDomain::Duels,
        severity: severity_from_gap(open_gap, 5.0, 12.0, 22.0),
        higher_is_better: true,
        triggered: open_eval && player.opening_win_pct < open_target,
        evaluable: open_eval,
        base_priority: 81.0 + open_gap * 1.2,
        title: "Açılış düellolarında kuru peek kayıpları".to_string(),
        diagnosis: format!(
            "{} açılış girişiminde kazanma oranı %{:.1} ({} kill / {} ölüm; hedef: %{open_target:.1}). İlk temaslar utility veya takas desteği olmadan veriliyor.",
            player.opening_attempts, player.opening_win_pct, player.opening_kills, player.opening_deaths
        ),
        evidence_rounds: open_rounds.clone(),
        evidence_zone: open_zone.clone(),
        metric_label: "Opening Kazanma".to_string(),
        metric_current: player.opening_win_pct,
        metric_target: open_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "İlk Temasta Flash veya Jiggle Zorunluluğu".to_string(),
                "Açılış bölgesine kuru yürüme; ya kendi pop-flashını at ya da omuz (shoulder) peek ile AWP/tüfek bilgisini alıp geri çekil.".to_string(),
            ),
            (
                "Spawn Kalitesine Göre İlk Temas Seçimi".to_string(),
                "En iyi 1–2 spawn sende değilse ilk düelloyu zorlama; trader veya destek rolüne geç.".to_string(),
            ),
            (
                "Açılış Düellosu Sonrası İkinci Açıya Kaçış".to_string(),
                "İlk teması kaybetmemek için ateş ettikten hemen sonra bir adım geri basamak açısına düş ve aynı noktadan tekrar bakma.".to_string(),
            ),
        ],
        jump_target: match open_rounds.first().copied() {
            Some(r) => JumpTarget::Duel {
                round: r,
                encounter_id: None,
            },
            None => JumpTarget::Radar {
                round: None,
                zone: open_zone,
            },
        },
    });

    // 10. duel.untraded_solo_t
    let solo_target = tier_val(tier, [45.0, 35.0, 26.0, 18.0]);
    let t_solo_kills: Vec<_> = record
        .kills
        .iter()
        .filter(|k| k.victim_steam_id == sid && k.victim_side == TeamSide::T && k.is_untraded_solo)
        .collect();
    let t_deaths_total = record
        .kills
        .iter()
        .filter(|k| k.victim_steam_id == sid && k.victim_side == TeamSide::T)
        .count();
    let (solo_pct, solo_count, solo_rounds, solo_zones) = if t_deaths_total >= 3 {
        let pct = t_solo_kills.len() as f32 * 100.0 / t_deaths_total as f32;
        let r = sorted_unique_rounds(t_solo_kills.iter().map(|k| k.round).collect());
        let z = top_zone_from_counts(
            &t_solo_kills
                .iter()
                .map(|k| k.victim_zone.as_str())
                .collect::<Vec<_>>(),
        );
        (pct, t_solo_kills.len(), r, z)
    } else {
        let all_solo: Vec<_> = record
            .kills
            .iter()
            .filter(|k| k.victim_steam_id == sid && k.is_untraded_solo)
            .collect();
        let r = sorted_unique_rounds(all_solo.iter().map(|k| k.round).collect());
        let z = top_zone_from_counts(
            &all_solo
                .iter()
                .map(|k| k.victim_zone.as_str())
                .collect::<Vec<_>>(),
        );
        (
            player.untraded_solo_pct,
            player.untraded_solo_deaths as usize,
            r,
            z,
        )
    };
    let solo_eval = player.deaths >= 4;
    let solo_gap = (solo_pct - solo_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "duel.untraded_solo_t".to_string(),
        domain: CoachDomain::Duels,
        severity: severity_from_gap(solo_gap, 6.0, 14.0, 24.0),
        higher_is_better: false,
        triggered: solo_eval && solo_count >= 2 && solo_pct > solo_target,
        evaluable: solo_eval,
        base_priority: 80.0 + solo_gap * 1.1,
        title: "T tarafında takassız yalnız ölümler yüksek".to_string(),
        diagnosis: format!(
            "{solo_count} ölümde en yakın takım arkadaşı takas mesafesinin dışındaydı (%{solo_pct:.1}; hedef: ≤%{solo_target:.1}). 5v5 iken bedava 4v5 veriliyor."
        ),
        evidence_rounds: solo_rounds.clone(),
        evidence_zone: solo_zones.clone(),
        metric_label: "Takassız Yalnız Ölüm".to_string(),
        metric_current: solo_pct,
        metric_target: solo_target,
        metric_unit: "%".to_string(),
        career_baseline: opt_pos(baseline.career_untraded_solo),
        drill_variants: [
            (
                "2 Adım Takas Bağlantısı Kuralı".to_string(),
                "T tarafında temasa çıkmadan önce mini haritadan en yakın takım arkadaşının aynı koridora baktığını kontrol et; yalnızsan 2 sn bekle.".to_string(),
            ),
            (
                "Lurk vs İkili Baskı Ayrımı".to_string(),
                "Lurk yapıyorsan ses verip erken düelloya girme; bilgi topla ve ana grup temasa girdiği anda rotasyonu kes.".to_string(),
            ),
            (
                "İletişimli Entry Çağrısı".to_string(),
                "Açıya çıkmadan 2 saniye önce 'arkamdan gel, burayı çıkıyorum' çağrısı vererek trader'ı peşine bağla.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Radar {
            round: solo_rounds.first().copied(),
            zone: solo_zones,
        },
    });

    // 11. duel.trade_kill_conversion
    let trade_target = tier_val(tier, [14.0, 20.0, 26.0, 32.0]);
    let trade_eval = player.rounds_played >= 10;
    let trade_gap = (trade_target - player.trade_kill_pct).max(0.0);
    out.push(CandidateRule {
        rule_id: "duel.trade_kill_conversion".to_string(),
        domain: CoachDomain::Duels,
        severity: severity_from_gap(trade_gap, 3.0, 8.0, 14.0),
        higher_is_better: true,
        triggered: trade_eval && player.trade_kill_pct < trade_target,
        evaluable: trade_eval,
        base_priority: 73.0 + trade_gap * 1.4,
        title: "Takas kill (trade) dönüşümü düşük".to_string(),
        diagnosis: format!(
            "Ölümlerin sonrası takım arkadaşlarını takaslama oranın %{:.1} ({} trade kill; hedef: %{trade_target:.1}). İlk oyuncu düştüğünde aynı anda açıya çıkılamıyor.",
            player.trade_kill_pct, player.trade_kills
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "Trade Kill Oranı".to_string(),
        metric_current: player.trade_kill_pct,
        metric_target: trade_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Entry Arkası 1.5 Saniye Takibi".to_string(),
                "Takım arkadaşın köşeyi dönerken flash veya bomba çekili bekleme; silahın elde, 2 adım arkasında aynı açıya bas.".to_string(),
            ),
            (
                "Aynı Açıya Farklı Yükseklikten Çıkma".to_string(),
                "Önündeki oyuncu düştüğünde rakibin spreyi bitmeden aynı veya farklı bir yan açıdan (wide swing) çık.".to_string(),
            ),
            (
                "Mini-Harita Ölüm Refleksi".to_string(),
                "Takım arkadaşının can barı düştüğü an beklemeyi bırakıp temas koridoruna doğru ivmelen.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Duel {
            round: 1,
            encounter_id: None,
        },
    });

    // 12. duel.unseen_flank
    let unseen_target = tier_val(tier, [32.0, 24.0, 18.0, 12.0]);
    let my_losses: Vec<_> = record
        .duels
        .iter()
        .filter(|d| d.outcome_for(sid) == DuelOutcome::Loss)
        .collect();
    let unseen_losses: Vec<_> = my_losses
        .iter()
        .copied()
        .filter(|d| d.unseen_death)
        .collect();
    let unseen_eval = my_losses.len() >= 4;
    let unseen_pct = if my_losses.is_empty() {
        0.0
    } else {
        unseen_losses.len() as f32 * 100.0 / my_losses.len() as f32
    };
    let unseen_gap = (unseen_pct - unseen_target).max(0.0);
    let unseen_rounds = sorted_unique_rounds(unseen_losses.iter().map(|d| d.round).collect());
    let unseen_zone = top_zone_from_counts(
        &unseen_losses
            .iter()
            .map(|d| d.zone.as_str())
            .collect::<Vec<_>>(),
    );
    out.push(CandidateRule {
        rule_id: "duel.unseen_flank".to_string(),
        domain: CoachDomain::Duels,
        severity: severity_from_gap(unseen_gap, 5.0, 12.0, 22.0),
        higher_is_better: false,
        triggered: unseen_eval && unseen_losses.len() >= 2 && unseen_pct > unseen_target,
        evaluable: unseen_eval,
        base_priority: 74.0 + unseen_gap * 1.1,
        title: "Göremeden yakalanma / flank ölümleri fazla".to_string(),
        diagnosis: format!(
            "{} düello kaybının {} tanesinde rakibi hiç görmeden düştün (%{unseen_pct:.1}; hedef: ≤%{unseen_target:.1}). Arka hat kontrolü ve açı temizliği eksik kalıyor.",
            my_losses.len(), unseen_losses.len()
        ),
        evidence_rounds: unseen_rounds.clone(),
        evidence_zone: unseen_zone,
        metric_label: "Görmeden Ölüm Oranı".to_string(),
        metric_current: unseen_pct,
        metric_target: unseen_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Radar & Arka Hat Kontrol Alışkanlığı".to_string(),
                "Siteye girmeden veya yeni bölgeye geçerken arka bağlantıyı (flank) kapatacak smoke/oyuncu olup olmadığını mini haritadan doğrula.".to_string(),
            ),
            (
                "Off-Angle & Yakın Köşe Tarama Sırası".to_string(),
                "Bir odaya girerken iki açıya aynı anda açık kalma; her birini sırayla kapatarak ilerle.".to_string(),
            ),
            (
                "Utility Elde Çıkışları Sonlandırma".to_string(),
                "Köşe dönerken elinde flash/smoke varken açık alana adım atma; önce siperde çekip fırlat.".to_string(),
            ),
        ],
        jump_target: match unseen_losses.first() {
            Some(d) => JumpTarget::Duel {
                round: d.round,
                encounter_id: Some(d.id.clone()),
            },
            None => JumpTarget::Radar {
                round: unseen_rounds.first().copied(),
                zone: None,
            },
        },
    });

    // 13. duel.mutual_duel_loss
    let mutual_target = tier_val(tier, [44.0, 51.0, 57.0, 63.0]);
    let mutual_eval = player.aim.mutual_duels >= 4;
    let mutual_win = player.aim.mutual_duel_win_pct;
    let mutual_gap = (mutual_target - mutual_win).max(0.0);
    let mutual_loss_duels: Vec<_> = record
        .duels
        .iter()
        .filter(|d| {
            d.outcome_for(sid) == DuelOutcome::Loss
                && d.ttd_a_ms.is_some()
                && d.ttd_b_ms.is_some()
        })
        .collect();
    let mutual_rounds = sorted_unique_rounds(mutual_loss_duels.iter().map(|d| d.round).collect());
    out.push(CandidateRule {
        rule_id: "duel.mutual_duel_loss".to_string(),
        domain: CoachDomain::Duels,
        severity: severity_from_gap(mutual_gap, 5.0, 12.0, 20.0),
        higher_is_better: true,
        triggered: mutual_eval && mutual_win < mutual_target,
        evaluable: mutual_eval,
        base_priority: 76.0 + mutual_gap * 1.2,
        title: "Karşılıklı adil düellolarda kazanma oranı düşük".to_string(),
        diagnosis: format!(
            "İki tarafın da birbirini gördüğü {} adil düelloda kazanma oranın %{mutual_win:.1} ({} galibiyet; hedef: %{mutual_target:.1}).",
            player.aim.mutual_duels, player.aim.mutual_duels_won
        ),
        evidence_rounds: mutual_rounds,
        evidence_zone: None,
        metric_label: "Karşılıklı Düello Galibiyeti".to_string(),
        metric_current: mutual_win,
        metric_target: mutual_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Düello Öncesi Açı Avantajı Oluşturma".to_string(),
                "50-50 kuru aim düellosuna girmek yerine rakibi crossfire'a, off-angle'a veya flashlı temasa çek.".to_string(),
            ),
            (
                "İlk 2 Mermi Kaçarsa Siper Reset".to_string(),
                "Adil 1v1'de ilk burst ıskalarsa yere çömelip sprey atma; bir adım yana kaçıp pozisyonu tazele.".to_string(),
            ),
            (
                "1v1 Arena / Retake Düello Odaklı Isınma".to_string(),
                "Maç öncesi 15 dakika 1v1 Arena sunucusunda farklı mesafelerde saf düello kazanma pratiği yap.".to_string(),
            ),
        ],
        jump_target: match mutual_loss_duels.first() {
            Some(d) => JumpTarget::Duel {
                round: d.round,
                encounter_id: Some(d.id.clone()),
            },
            None => JumpTarget::AimHitbox,
        },
    });

    // 14. duel.clutch_1v1
    let c1_att = player.clutches_attempted[0];
    let c1_won = player.clutches_won[0];
    let c1_eval = c1_att >= 2;
    let c1_pct = if c1_att > 0 {
        c1_won as f32 * 100.0 / c1_att as f32
    } else {
        0.0
    };
    let c1_target = tier_val(tier, [45.0, 55.0, 65.0, 72.0]);
    let c1_gap = (c1_target - c1_pct).max(0.0);
    out.push(CandidateRule {
        rule_id: "duel.clutch_1v1".to_string(),
        domain: CoachDomain::Duels,
        severity: severity_from_gap(c1_gap, 10.0, 22.0, 40.0),
        higher_is_better: true,
        triggered: c1_eval && c1_pct < c1_target,
        evaluable: c1_eval,
        base_priority: 69.0 + c1_gap * 0.7,
        title: "1v1 clutch durumlarında kapanış zayıf".to_string(),
        diagnosis: format!(
            "{c1_att} adet 1v1 clutch pozisyonunda yalnız {c1_won} tanesini kazandın (%{c1_pct:.1}; hedef: %{c1_target:.1}). Bomba süresi ve ses oyunu yeterince kullanılmıyor."
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "1v1 Clutch Kazanma".to_string(),
        metric_current: c1_pct,
        metric_target: c1_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "1v1'de Zaman ve Bomba Saati Yönetimi".to_string(),
                "Post-plant 1v1'de önce bombaya bas; rakibi sesle çekip sahte imha veya geç peek ile zamanı lehine çevir.".to_string(),
            ),
            (
                "Fake Defuse & Pozisyon Değiştirme".to_string(),
                "CT 1v1'de tek tap imha sesi verdikten sonra farklı açıya kay; rakibin erken peek'ini soğukkanlılıkla karşıla.".to_string(),
            ),
            (
                "Retake Sunucusunda Son Adam Senaryoları".to_string(),
                "Retake sunucularında elinde kalan son utility'yi (smoke/flash) saklayıp 1v1 kapatma pratiği yap.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Duel {
            round: 1,
            encounter_id: None,
        },
    });
}

fn evaluate_utility_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    sid: &str,
    tier: SkillTier,
    baseline: &LongitudinalBaseline,
    out: &mut Vec<CandidateRule>,
) {
    // 15. util.unused_on_death
    let unused_target = tier_val(tier, [450.0, 350.0, 260.0, 180.0]);
    let unused_eval = player.deaths >= 4;
    let unused_avg = player.utility.unused_util_value_on_death_avg;
    let unused_gap = (unused_avg - unused_target).max(0.0);
    let unused_rounds = sorted_unique_rounds(
        record
            .rounds
            .iter()
            .filter_map(|r| {
                r.player_round_money
                    .get(sid)
                    .filter(|e| !e.survived && e.unused_util_value_on_death >= 400)
                    .map(|_| r.round)
            })
            .collect(),
    );
    out.push(CandidateRule {
        rule_id: "util.unused_on_death".to_string(),
        domain: CoachDomain::Utility,
        severity: severity_from_gap(unused_gap, 50.0, 140.0, 240.0),
        higher_is_better: false,
        triggered: unused_eval && unused_avg > unused_target,
        evaluable: unused_eval,
        base_priority: 74.0 + unused_gap * 0.12,
        title: "Ölürken cepte kalan utility değeri yüksek".to_string(),
        diagnosis: format!(
            "Ölüm başına ortalama ${unused_avg:.0} değerinde kullanılmamış bomba cepte kaldı ({} kez yüksek utility ile ölüm; hedef: ≤${unused_target:.0}).",
            player.utility.deaths_with_high_util
        ),
        evidence_rounds: unused_rounds.clone(),
        evidence_zone: None,
        metric_label: "Ölümde Kalan Utility".to_string(),
        metric_current: unused_avg,
        metric_target: unused_target,
        metric_unit: "$".to_string(),
        career_baseline: opt_pos(baseline.career_unused_util),
        drill_variants: [
            (
                "İlk Temastan Önce 1 Utility Harcama Kuralı".to_string(),
                "Harita kontrolüne girmeden önce mutlaka smoke veya yanıcıyla bir açıyı çöz; 2+ bombayla ilk düelloya girme.".to_string(),
            ),
            (
                "CT Baskısında Geri Çekilirken Utility Kullanımı".to_string(),
                "Siteye kalabalık geliş duyduğun an silahla direkt peeklemek yerine molly/smoke bırakıp retake için geri düş.".to_string(),
            ),
            (
                "Ekonomik Utility Paket Planı".to_string(),
                "Kullanamadığın bombayı bir sonraki turda alma; yalnız o round harcayacağın 2 temel utility ile başla.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Economy {
            round: unused_rounds.first().copied(),
        },
    });

    // 16. util.died_holding_nade
    let hold_target = tier_val(tier, [2.0, 1.0, 0.0, 0.0]);
    let hold_count = player.utility.deaths_holding_grenade;
    let hold_eval = player.deaths >= 4;
    let hold_gap = (hold_count as f32 - hold_target).max(0.0);
    let hold_rounds = sorted_unique_rounds(
        record
            .rounds
            .iter()
            .filter_map(|r| {
                r.player_round_money
                    .get(sid)
                    .filter(|e| e.died_holding_grenade)
                    .map(|_| r.round)
            })
            .collect(),
    );
    out.push(CandidateRule {
        rule_id: "util.died_holding_nade".to_string(),
        domain: CoachDomain::Utility,
        severity: severity_from_gap(hold_gap, 1.0, 2.0, 3.0),
        higher_is_better: false,
        triggered: hold_eval && (hold_count as f32) > hold_target && hold_count >= 2,
        evaluable: hold_eval,
        base_priority: 79.0 + hold_gap * 7.0,
        title: "Elinde bomba varken yakalanma (timing hatası)".to_string(),
        diagnosis: format!(
            "Maçta {hold_count} kez elinde aktif bomba varken vuruldun (hedef: ≤{hold_target:.0}). Rakip push zamanlamasında güvenli siper arkasında kalınmıyor."
        ),
        evidence_rounds: hold_rounds.clone(),
        evidence_zone: None,
        metric_label: "Bomba Elde Ölüm".to_string(),
        metric_current: hold_count as f32,
        metric_target: hold_target,
        metric_unit: "kez".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Tam Siper & Sekme Lineup Disiplini".to_string(),
                "Bomba çekerken vücudunun açığa çıkmadığı derin köşelerden sekme (bank/jump-throw) atışları kullan.".to_string(),
            ),
            (
                "Bomba Sesine Karşı Rakip Push Beklentisi".to_string(),
                "Rakibin pim çekme sesini duyup üstüne koşabileceği yakın koridorlarda (Banana, Ramp) tek başına bomba çekme.".to_string(),
            ),
            (
                "Hızlı Silah Tuşuna Dönüş Refleksi".to_string(),
                "Her bomba tuşunu ayrı tuşa ata ve atar atmaz otomatik yerine anında 1 (ana silah) basma alışkanlığı oturt.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Radar {
            round: hold_rounds.first().copied(),
            zone: None,
        },
    });

    // 17. util.low_dmg
    let ud_target = tier_val(tier, [5.0, 8.5, 12.0, 16.0]);
    let ud_eval = player.rounds_played >= 8;
    let ud = player.utility.utility_damage_per_round;
    let ud_gap = (ud_target - ud).max(0.0);
    out.push(CandidateRule {
        rule_id: "util.low_dmg".to_string(),
        domain: CoachDomain::Utility,
        severity: severity_from_gap(ud_gap, 2.0, 5.0, 8.5),
        higher_is_better: true,
        triggered: ud_eval && ud < ud_target,
        evaluable: ud_eval,
        base_priority: 65.0 + ud_gap * 1.6,
        title: "HE & Molotov hasar katkısı düşük".to_string(),
        diagnosis: format!(
            "Round başına utility hasarın {ud:.1} (toplam {} hasar; hedef: ≥{ud_target:.1}). HE ve yanıcılar rakibin yoğun geçtiği zamanlara denk gelmiyor.",
            player.utility.utility_damage
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "Round Başı Utility Hasarı".to_string(),
        metric_current: ud,
        metric_target: ud_target,
        metric_unit: "hsr/r".to_string(),
        career_baseline: opt_pos(baseline.career_util_dmg),
        drill_variants: [
            (
                "Harita Başına 2 Garanti HE/Molly Noktası".to_string(),
                "Oynadığın haritada standart CT/T bekleme köşelerine (Banana, Ramp, Sandbags, Donut) 2 temiz yanıcı-HE combo öğren.".to_string(),
            ),
            (
                "Smoke Kırma & Ses Üstüne HE".to_string(),
                "HE bombasını ilk 10 saniyede rastgele atmak yerine dumanı açmak veya temas sesi aldığın köşeye sakla.".to_string(),
            ),
            (
                "Post-Plant Molotov Saklama".to_string(),
                "T tarafında son molotovu bomba kurulduktan sonra imha süresini yemek için sakla.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Radar {
            round: None,
            zone: None,
        },
    });

    // 18. util.inefficient_flash
    let flash_target = tier_val(tier, [0.45, 0.75, 1.05, 1.35]);
    let flash_eval = player.utility.flashes_thrown >= 4;
    let ebf = player.utility.enemy_blind_per_flash;
    let flash_gap = (flash_target - ebf).max(0.0);
    let wasted_flash_rounds = sorted_unique_rounds(
        record
            .utility_events
            .iter()
            .filter(|u| {
                u.thrower_steam_id == sid
                    && u.kind == UtilityKind::Flash
                    && u.enemies_blinded == 0
            })
            .map(|u| u.round)
            .collect(),
    );
    out.push(CandidateRule {
        rule_id: "util.inefficient_flash".to_string(),
        domain: CoachDomain::Utility,
        severity: severity_from_gap(flash_gap, 0.18, 0.40, 0.70),
        higher_is_better: true,
        triggered: flash_eval && ebf < flash_target,
        evaluable: flash_eval,
        base_priority: 66.0 + flash_gap * 22.0,
        title: "Flash bombaları rakibi yeterince körlemiyor".to_string(),
        diagnosis: format!(
            "{} flash atışında flash başına ortalama {ebf:.2} sn rakip körlüğü sağlandı ({} flash asisti; hedef: ≥{flash_target:.2} sn).",
            player.utility.flashes_thrown, player.utility.flash_assists
        ),
        evidence_rounds: wasted_flash_rounds.clone(),
        evidence_zone: None,
        metric_label: "Flash Başına Rakip Körlüğü".to_string(),
        metric_current: ebf,
        metric_target: flash_target,
        metric_unit: "sn".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Pop-Flash & Görüş Hattı Dışı Patlama".to_string(),
                "Uzaktan yüksek atılıp rakibin kolayca dönebileceği flashlar yerine duvar köşesinden patlayan anlık pop-flash kullan.".to_string(),
            ),
            (
                "Flash + Peek 0.5 Saniye Eşzamanlama".to_string(),
                "Flash patladığı anda nişangâhın açıda olsun ya da takım arkadaşına 'flash atıyorum, çık' çağrısı ver.".to_string(),
            ),
            (
                "Harita İçi 3 Temel Pop-Flash Lineup".to_string(),
                "Pratik modunda kendi oynadığın site ve mid için 3 adet tek tuşluk pop-flash çalış.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Radar {
            round: wasted_flash_rounds.first().copied(),
            zone: None,
        },
    });

    // 19. util.team_flash_high
    let tf_target = tier_val(tier, [25.0, 16.0, 10.0, 6.0]);
    let tf_eval = player.utility.flashes_thrown >= 4;
    let tf = player.utility.team_flash_ratio_pct;
    let tf_gap = (tf - tf_target).max(0.0);
    let tf_rounds = sorted_unique_rounds(
        record
            .utility_events
            .iter()
            .filter(|u| {
                u.thrower_steam_id == sid
                    && u.kind == UtilityKind::Flash
                    && u.teammates_blinded > 0
            })
            .map(|u| u.round)
            .collect(),
    );
    out.push(CandidateRule {
        rule_id: "util.team_flash_high".to_string(),
        domain: CoachDomain::Utility,
        severity: severity_from_gap(tf_gap, 5.0, 12.0, 22.0),
        higher_is_better: false,
        triggered: tf_eval && tf > tf_target,
        evaluable: tf_eval,
        base_priority: 68.0 + tf_gap * 1.1,
        title: "Takım arkadaşlarını körleme oranı yüksek".to_string(),
        diagnosis: format!(
            "Toplam körlük süresinin %{tf:.1}'i takım arkadaşlarına gitti ({:.1} sn takım körlüğü; hedef: ≤%{tf_target:.1}). Giriş yapan arkadaşların açısına düşen flashlar ivmeyi kesiyor.",
            player.utility.team_blind_secs
        ),
        evidence_rounds: tf_rounds.clone(),
        evidence_zone: None,
        metric_label: "Takım Flash Payı".to_string(),
        metric_current: tf,
        metric_target: tf_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Arkadan Yüksek & Sığ Flash Kuralı".to_string(),
                "Entry çıkmadan önce önüne değil, tam tepesine/arkasına düşecek yüksek veya sağ-tık flashlar kullan.".to_string(),
            ),
            (
                "Atış Öncesi 1 Kelimelik Sesli Uyarı".to_string(),
                "Pimi çekmeden önce 'flash geliyor, bakmayın' diyerek giriş oyuncusuna 1 saniye dönme süresi tanı.".to_string(),
            ),
            (
                "Site Arkası Derin Flash Açıları".to_string(),
                "Giriş koridoru yerine doğrudan site arkasına (CT/Coffins/Jungle) seken destek flashlarını seç.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Radar {
            round: tf_rounds.first().copied(),
            zone: None,
        },
    });

    // 20. util.unflashed_deaths
    let uf_target = tier_val(tier, [72.0, 60.0, 48.0, 36.0]);
    let uf_eval = player.deaths >= 5;
    let uf_pct = if player.deaths > 0 {
        player.utility.unflashed_deaths as f32 * 100.0 / player.deaths as f32
    } else {
        0.0
    };
    let uf_gap = (uf_pct - uf_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "util.unflashed_deaths".to_string(),
        domain: CoachDomain::Utility,
        severity: severity_from_gap(uf_gap, 6.0, 14.0, 24.0),
        higher_is_better: false,
        triggered: uf_eval && player.utility.unflashed_deaths >= 4 && uf_pct > uf_target,
        evaluable: uf_eval,
        base_priority: 64.0 + uf_gap * 0.9,
        title: "Flashsız kuru çıkış ölümleri sık".to_string(),
        diagnosis: format!(
            "{} ölümün {} tanesinde (%{uf_pct:.1}; hedef: ≤%{uf_target:.1}) öncesinde yakın zamanlı flash kullanılmadı. Aynı açılar hazırlıksız zorlanıyor.",
            player.deaths, player.utility.unflashed_deaths
        ),
        evidence_rounds: Vec::new(),
        evidence_zone: None,
        metric_label: "Flashsız Ölüm Payı".to_string(),
        metric_current: uf_pct,
        metric_target: uf_target,
        metric_unit: "%".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "2. Temasta Flash veya Geri Düşme".to_string(),
                "İlk teması kurduğun bir açıya ikinci kez çıkacaksan flash olmadan kendini gösterme; ya flash iste ya pozisyon değiştir.".to_string(),
            ),
            (
                "Kendi Kendini Flashlama (Self-Pop)".to_string(),
                "Tek kaldığın kanatlarda sağ-tık kısa seken self-pop flash ile rakibin ön nişanını bozarak çık.".to_string(),
            ),
            (
                "Utility Sıfırlandığında Pasif Takas Oyunu".to_string(),
                "Üstünde flash kalmadıysa ilk giren olma; utility'si olan arkadaşının arkasına geçip trader ol.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Radar {
            round: None,
            zone: None,
        },
    });
}

fn evaluate_economy_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    sid: &str,
    tier: SkillTier,
    out: &mut Vec<CandidateRule>,
) {
    let rounds_eval = player.rounds_played >= 8;

    // 21. eco.solo_desync_force
    let desync_target = tier_val(tier, [1.0, 0.0, 0.0, 0.0]);
    let desync = player.economy.solo_desync_forces;
    let desync_rounds = sorted_unique_rounds(
        record
            .rounds
            .iter()
            .filter_map(|r| {
                r.player_round_money
                    .get(sid)
                    .filter(|e| e.solo_desync_force)
                    .map(|_| r.round)
            })
            .collect(),
    );
    let desync_gap = (desync as f32 - desync_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "eco.solo_desync_force".to_string(),
        domain: CoachDomain::Economy,
        severity: severity_from_gap(desync_gap, 1.0, 2.0, 3.0),
        higher_is_better: false,
        triggered: rounds_eval && (desync as f32) > desync_target && desync >= 1,
        evaluable: rounds_eval,
        base_priority: 83.0 + desync_gap * 8.0,
        title: "Takımdan kopuk bireysel force-buy".to_string(),
        diagnosis: format!(
            "{desync} roundda takım eco/tasarruf yaparken bireysel force-buy yapıldı (hedef: ≤{desync_target:.0}). Bir sonraki full buy turunda tüfek ve utility eksik kalıyor."
        ),
        evidence_rounds: desync_rounds.clone(),
        evidence_zone: None,
        metric_label: "Takımdan Kopuk Force".to_string(),
        metric_current: desync as f32,
        metric_target: desync_target,
        metric_unit: "round".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Freeze-Time Son 5 Saniye Takım Para Kontrolü".to_string(),
                "Freeze time'da kendi parana değil takımın en düşük 2 oyuncusunun parasına bak; en az 4 kişi tam alabiliyorsa al, yoksa 2000$ tabanını koru.".to_string(),
            ),
            (
                "Eco Turunda Maksimum $300 Tabanca Disiplini".to_string(),
                "Takım eco derken Deagle/kask çekip bir sonraki full buy'ı bozma; gerekirse sadece P250 veya saf Glock/USP kal.".to_string(),
            ),
            (
                "Takım Ekonomisi Çağrısı Sorumluluğu".to_string(),
                "Her kayıp sonrası freeze başlar başlamaz 'sonraki tam alım için X tutuyoruz' çağrısını sen ver.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Economy {
            round: desync_rounds.first().copied(),
        },
    });

    // 22. eco.bad_reset_force
    let reset_target = tier_val(tier, [1.0, 0.0, 0.0, 0.0]);
    let reset = player.economy.bad_reset_forces;
    let reset_rounds = sorted_unique_rounds(
        record
            .rounds
            .iter()
            .filter_map(|r| {
                r.player_round_money
                    .get(sid)
                    .filter(|e| e.bad_reset_force)
                    .map(|_| r.round)
            })
            .collect(),
    );
    let reset_gap = (reset as f32 - reset_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "eco.bad_reset_force".to_string(),
        domain: CoachDomain::Economy,
        severity: severity_from_gap(reset_gap, 1.0, 2.0, 3.0),
        higher_is_better: false,
        triggered: rounds_eval && (reset as f32) > reset_target && reset >= 1,
        evaluable: rounds_eval,
        base_priority: 79.0 + reset_gap * 7.5,
        title: "Loss bonus sıfırlanmasında hatalı force-buy".to_string(),
        diagnosis: format!(
            "{reset} roundda düşük loss bonus üzerine agresif force yapılıp ekonomi çift turluk kırıldı (hedef: ≤{reset_target:.0})."
        ),
        evidence_rounds: reset_rounds.clone(),
        evidence_zone: None,
        metric_label: "Hatalı Reset Force".to_string(),
        metric_current: reset as f32,
        metric_target: reset_target,
        metric_unit: "round".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Taban Loss Bonus & Çift Eco Planı".to_string(),
                "Loss bonus 1–2 kademesindeyken tam silahsız force yerine 1 round tam tasarruf ile sonraki tur tam utility'li rifle buy kur.".to_string(),
            ),
            (
                "Yarı Alımda (Half-Buy) Kalkan/Silah Dengesi".to_string(),
                "Force gerekiyorsa bile sonraki roundda minimum $2000–2400 kalacak şekilde sınır koy.".to_string(),
            ),
            (
                "Rakip Ekonomi Takibiyle Force Kararı".to_string(),
                "Rakip de zayıf ekonomideyken kontrollü SMG/Deagle force yap; rakip tam teçhizatlıysa ekonomini sıfırlama.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Economy {
            round: reset_rounds.first().copied(),
        },
    });

    // 23. eco.missing_defuse_kit
    let kit_target = tier_val(tier, [3.0, 2.0, 1.0, 0.0]);
    let missing_kits = player.economy.missing_kits_on_full_buy;
    let kit_rounds = sorted_unique_rounds(
        record
            .rounds
            .iter()
            .filter_map(|r| {
                r.player_round_money
                    .get(sid)
                    .filter(|e| e.missing_kit_full_buy)
                    .map(|_| r.round)
            })
            .collect(),
    );
    let kit_gap = (missing_kits as f32 - kit_target).max(0.0);
    let kit_eval = player.economy.full_buy_rounds >= 3 || rounds_eval;
    out.push(CandidateRule {
        rule_id: "eco.missing_defuse_kit".to_string(),
        domain: CoachDomain::Economy,
        severity: severity_from_gap(kit_gap, 1.0, 2.0, 4.0),
        higher_is_better: false,
        triggered: kit_eval && (missing_kits as f32) > kit_target && missing_kits >= 2,
        evaluable: kit_eval,
        base_priority: 67.0 + kit_gap * 5.0,
        title: "Full buy turlarında defuse kit unutuluyor".to_string(),
        diagnosis: format!(
            "{missing_kits} CT full-buy roundunda defuse kit alınmadan çıkıldı (hedef: ≤{kit_target:.0}). Retake turlarında 5 saniyelik imha farkı doğrudan round kaybettirir."
        ),
        evidence_rounds: kit_rounds.clone(),
        evidence_zone: None,
        metric_label: "Kitsiz Full-Buy".to_string(),
        metric_current: missing_kits as f32,
        metric_target: kit_target,
        metric_unit: "round".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Satın Alma Sırası: Silah → Kalkan → Kit → Bomba".to_string(),
                "CT full buy'da 2. veya 3. ekstra bomba yerine her zaman $400 defuse kit'i öne koy (rotator ve anchor en az 3 kit).".to_string(),
            ),
            (
                "Buy Tuş Kombinasyonuna Kit Ekleme".to_string(),
                "Otomatik buy bind kullanıyorsan CT full buy tuşuna defuse kit'i dahil et.".to_string(),
            ),
            (
                "Retake Süre Hesabı Disiplini".to_string(),
                "Kitsiz 10 saniye yerine kitli 5 saniye imha kuralını hatırla; özellikle son $400 kaldığında decoy/flash yerine kit al.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Economy {
            round: kit_rounds.first().copied(),
        },
    });

    // 24. eco.passive_save
    let save_target = tier_val(tier, [2.0, 1.0, 1.0, 0.0]);
    let saves = player.passive_saves;
    let save_rounds = sorted_unique_rounds(
        record
            .rounds
            .iter()
            .filter_map(|r| {
                r.player_round_money
                    .get(sid)
                    .filter(|e| e.passive_save)
                    .map(|_| r.round)
            })
            .collect(),
    );
    let save_gap = (saves as f32 - save_target).max(0.0);
    out.push(CandidateRule {
        rule_id: "eco.passive_save".to_string(),
        domain: CoachDomain::Economy,
        severity: severity_from_gap(save_gap, 1.0, 2.0, 3.0),
        higher_is_better: false,
        triggered: rounds_eval && (saves as f32) > save_target && saves >= 2,
        evaluable: rounds_eval,
        base_priority: 61.0 + save_gap * 5.0,
        title: "Pasif saklanma (etkisiz save) roundları fazla".to_string(),
        diagnosis: format!(
            "{saves} roundda çatışma ve hasar katkısı üretmeden pasif hayatta kalındı (hedef: ≤{save_target:.0}). Kaybedilen roundlarda bile rakip ekonomisini bozacak çıkış (exit frag) aranabilir."
        ),
        evidence_rounds: save_rounds.clone(),
        evidence_zone: None,
        metric_label: "Pasif Save".to_string(),
        metric_current: saves as f32,
        metric_target: save_target,
        metric_unit: "round".to_string(),
        career_baseline: None,
        drill_variants: [
            (
                "Save Sırasında Exit Frag & Ekonomi Hasarı".to_string(),
                "Silah saklamaya karar verdiğinde harita köşesinde tamamen pasif oturmak yerine rakibin rotasyon hattında güvenli 1 exit kill ara.".to_string(),
            ),
            (
                "Retake vs Save Karar Eşiği".to_string(),
                "3v3 veya 2v2 retake durumlarında saklanmak yerine takım arkadaşlarınla aynı 3 saniyede koordine retake dene.".to_string(),
            ),
            (
                "T Tarafında Geç Kalmadan Execute".to_string(),
                "T'de zaman kalmadığı için save'e düşmemek adına son 35 saniyede mutlaka site veya bilgi teması aç.".to_string(),
            ),
        ],
        jump_target: JumpTarget::Economy {
            round: save_rounds.first().copied(),
        },
    });
}

fn tside_drills_for(rule: &TSideRuleScore) -> [(String, String); 3] {
    match rule.id.as_str() {
        "space" => [
            (
                "İlk 20 Saniyede 3 Bölge Kontrolü".to_string(),
                "T roundlarında tek koridorda toplanma; en az iki site koridoru ve orta alanda eşzamanlı varlık göster.".to_string(),
            ),
            (
                "Aldığın Alanı Utility ile Kilitleme".to_string(),
                "Bölge kontrolünü aldıktan sonra geri vermemek için bir oyuncu bilgisini tutarken diğerleri split hattını hazırlasın.".to_string(),
            ),
            (
                "Harita Hakimiyeti & Bilgi Paylaşımı".to_string(),
                "İlk temas almadan önce takım içi 'nerede CT yok' bilgisini sesli teyit edip alan genişlet.".to_string(),
            ),
        ],
        "early" => [
            (
                "İlk 15 Saniye Kuru Peek Yasağı".to_string(),
                "T başında rakip AWP veya tutulan köşeye flashsız çıkma; 15. saniyeden önce takas imkanı olmayan düelloya girme.".to_string(),
            ),
            (
                "Round Başı Utility Sabrı".to_string(),
                "İlk 12 saniyede CT HE/molly yağmurunun dinmesini bekle, sonra ikili çıkışla alanı al.".to_string(),
            ),
            (
                "Bilgi Al – Hayatta Kal – Takasla".to_string(),
                "Erken bilgiyi jiggle peek ile topla; ölüm pahasına ilk piki arama.".to_string(),
            ),
        ],
        "default" => [
            (
                "20. Saniyede En Az 2 Koridora Yayılım".to_string(),
                "Rush olmayan T turlarında takımı A, Mid ve B hatlarına yay; CT'nin erken utility'sini harcat.".to_string(),
            ),
            (
                "Default Bilgisini Execute'a Çevirme".to_string(),
                "Default sırasında alınan her kill veya görülen CT rotasyonundan hemen sonra zayıf tarafa dön.".to_string(),
            ),
            (
                "Pasif Bekleme Yerine Aktif Ses Baskısı".to_string(),
                "Default demek yerinde beklemek değildir; her kolda küçük flash/adım baskısıyla CT'yi sabitle.".to_string(),
            ),
        ],
        "utility" => [
            (
                "Site Girişi Öncesi Problem Çözücü Utility".to_string(),
                "Cepte bombayla ölme; AWP açısını dumanla, yakın köşeyi molly ile temizle ve flashla gir.".to_string(),
            ),
            (
                "Execute 3-Saniye Utility Penceresi".to_string(),
                "Smoke ve flashları tek tek 10 saniye arayla değil, girişten 3 saniye önce koordineli düşür.".to_string(),
            ),
            (
                "CT Utility'sini Harcatma Oyunu".to_string(),
                "İlk 25 saniyede fake ses ve erken baskıyla CT'nin smoke/molly'sini erken tükettir.".to_string(),
            ),
        ],
        "trade" => [
            (
                "Entry İle 2 Adım Takas Bağlantısı".to_string(),
                "T girişinde ön oyuncunun 2 adım arkasında silah elde yürü; düştüğü an 1 saniye içinde takası al.".to_string(),
            ),
            (
                "Yalnız Çıkışları Sıfırlama".to_string(),
                "Yakınında trader yoksa açıya basma; arkadaşın yaklaşıp flash atana kadar 2 saniye bekle.".to_string(),
            ),
            (
                "Post-Plant Çapraz Takas Üçgeni".to_string(),
                "Bomba kurulduktan sonra tek tek peeking yapmak yerine birbirini gören ikili pozisyon kur.".to_string(),
            ),
        ],
        "timing" => [
            (
                "0:55 Karar Sınırı (Son Saniye Execute Yasağı)".to_string(),
                "Round saati 0:55'e inmeden hangi siteye girileceğine karar ver; son 20 saniyeye utility'siz sıkışma.".to_string(),
            ),
            (
                "İlk Kill Sonrası Anında Yüklenme".to_string(),
                "Takım ilk açılış kill'ini aldığı saniye beklemeden o bölgeden veya zıt split'ten siteye bağlan.".to_string(),
            ),
            (
                "Bomba Kurulumuna En Az 25 Saniye Payı".to_string(),
                "Execute'u saati 0:30'un altına bırakmadan başlat ki planter güvenli kurulum ve post-plant açısı alabilesin.".to_string(),
            ),
        ],
        "rotation" => [
            (
                "Baskı – Rotasyon – Zıt Site Ceza Oyunu".to_string(),
                "Bir koridorda 1 smoke + 2 flash ile ses çıkarıp CT'yi oraya çektikten sonra boşalan zıt siteye hızla dön.".to_string(),
            ),
            (
                "CT Rotasyon Çağrısını Okuma".to_string(),
                "Lurker orta/zıt hatta rotasyon gördüğü an ana grubu hemen ters yöne yönlendir.".to_string(),
            ),
            (
                "Fake Süresini Kısa ve İnandırıcı Tutma".to_string(),
                "Fake yaptıktan sonra 10 saniye bekleme; CT döner dönmez diğer taraftan siteye otur.".to_string(),
            ),
        ],
        "tempo" => [
            (
                "Tempo Çeşitliliği: Hızlı / Default / Geç".to_string(),
                "Üst üste aynı siteye aynı hızda gitme; bir round hızlı contact, sonraki round yavaş split oynayarak CT okumasını boz.".to_string(),
            ),
            (
                "Aynı Siteyi Üst Üste Zorlamama".to_string(),
                "Son 2 roundda aynı site kaybedildiyse otomatik olarak diğer site veya mid split planına geç.".to_string(),
            ),
            (
                "Round İçi Tempo Değişimi (Slow → Explode)".to_string(),
                "İlk 40 saniyeyi yavaş ve sessiz oynadıktan sonra tek çağrıyla son anda patlama temposu ekle.".to_string(),
            ),
        ],
        "numbers" => [
            (
                "5v4 Üstünlükte Yalnız Avlanmama".to_string(),
                "Sayı üstünlüğünü aldıktan sonra agresif solo kill arama; toplanıp takaslı execute ile roundu garantile.".to_string(),
            ),
            (
                "4v5 Dezavantajda Kontrollü Risk & Split".to_string(),
                "Geri düştüğünde pasif bekleyip süre eritme; ikili grup halinde agresif bilgi veya alan alıp sayıyı eşitle.".to_string(),
            ),
            (
                "Üstünlükte Utility Saklama Disiplini".to_string(),
                "5v4 olunca bombaları boşa harcamadan siteye sakla ve garantili kurulum yap.".to_string(),
            ),
        ],
        _ => [
            (
                "Bomba Sonrası Çapraz Açı & Gizlenme".to_string(),
                "Bomba kurulduktan sonra kill aramak için CT'ye çıkma; bombayı gören ve birbirini takaslayan iki kapalı açı tut.".to_string(),
            ),
            (
                "İmha Sesine Kadar Sabır".to_string(),
                "CT gelmek zorunda; sahte imha (fake defuse) yemine karşı 1.5 saniye bekleyip omuz veya jiggle ile kontrol et.".to_string(),
            ),
            (
                "Post-Plant Utility ile Süre Yeme".to_string(),
                "Elinde kalan smoke/molly'yi kurulumdan sonraki son 15 saniyeye saklayıp imha penceresini kapat.".to_string(),
            ),
        ],
    }
}

fn evaluate_tside_rules(
    player: &PlayerMatchStats,
    tier: SkillTier,
    out: &mut Vec<CandidateRule>,
) {
    if player.t_rules.is_empty() {
        return;
    }
    let target = tier_val(tier, [65.0, 72.0, 78.0, 85.0]);

    let mut failing: Vec<&TSideRuleScore> = player
        .t_rules
        .iter()
        .filter(|r| r.status != RuleStatus::Pass)
        .collect();

    failing.sort_by(|a, b| {
        let rank_a = match a.status {
            RuleStatus::Fail => 0,
            RuleStatus::Warn => 1,
            RuleStatus::Pass => 2,
        };
        let rank_b = match b.status {
            RuleStatus::Fail => 0,
            RuleStatus::Warn => 1,
            RuleStatus::Pass => 2,
        };
        rank_a
            .cmp(&rank_b)
            .then_with(|| a.score.total_cmp(&b.score))
    });

    // Surface worst 1-2 failing/warning T-Side rules; also emit passing rules as evaluable=true, triggered=false for milestone resolution.
    let mut surfaced_ids = Vec::new();
    for rule in failing.into_iter().take(2) {
        surfaced_ids.push(rule.id.clone());
        let sev = match rule.status {
            RuleStatus::Fail if rule.score < 35.0 => Severity::Critical,
            RuleStatus::Fail => Severity::High,
            RuleStatus::Warn => Severity::Medium,
            RuleStatus::Pass => Severity::Info,
        };
        let gap = (target - rule.score).max(0.0);
        out.push(CandidateRule {
            rule_id: format!("tside.{}", rule.id),
            domain: CoachDomain::TSide,
            severity: sev,
            higher_is_better: true,
            triggered: true,
            evaluable: true,
            base_priority: 76.0 + gap * 0.45 + if rule.status == RuleStatus::Fail { 8.0 } else { 0.0 },
            title: format!("T-Tarafı: {}", rule.title),
            diagnosis: format!("{} ({})", rule.summary, rule.metric_text),
            evidence_rounds: sorted_unique_rounds(rule.evidence_rounds.clone()),
            evidence_zone: None,
            metric_label: rule.title.clone(),
            metric_current: rule.score,
            metric_target: target,
            metric_unit: "puan".to_string(),
            career_baseline: None,
            drill_variants: tside_drills_for(rule),
            jump_target: JumpTarget::TSideRule {
                rule_id: rule.id.clone(),
            },
        });
    }

    for rule in &player.t_rules {
        if rule.status == RuleStatus::Pass && !surfaced_ids.contains(&rule.id) {
            out.push(CandidateRule {
                rule_id: format!("tside.{}", rule.id),
                domain: CoachDomain::TSide,
                severity: Severity::Info,
                higher_is_better: true,
                triggered: false,
                evaluable: true,
                base_priority: 0.0,
                title: format!("T-Tarafı: {}", rule.title),
                diagnosis: rule.summary.clone(),
                evidence_rounds: Vec::new(),
                evidence_zone: None,
                metric_label: rule.title.clone(),
                metric_current: rule.score,
                metric_target: target,
                metric_unit: "puan".to_string(),
                career_baseline: None,
                drill_variants: tside_drills_for(rule),
                jump_target: JumpTarget::TSideRule {
                    rule_id: rule.id.clone(),
                },
            });
        }
    }
}

fn evaluate_role_side_rules(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    sid: &str,
    tier: SkillTier,
    out: &mut Vec<CandidateRule>,
) {
    // 27. side.ct_t_gap
    let gap_target = tier_val(tier, [0.32, 0.26, 0.20, 0.15]);
    let side_eval = player.ct_side.rounds >= 5 && player.t_side.rounds >= 5;
    let diff = (player.ct_side.rating - player.t_side.rating).abs();
    let ct_weaker = player.ct_side.rating < player.t_side.rating;
    let weaker_zone = if ct_weaker {
        &player.ct_side.top_death_zone
    } else {
        &player.t_side.top_death_zone
    };
    let zone_opt = if weaker_zone.trim().is_empty()
        || weaker_zone.to_ascii_lowercase().contains("bilinmeyen")
    {
        None
    } else {
        Some(weaker_zone.clone())
    };
    let gap_over = (diff - gap_target).max(0.0);
    let side_diag = if ct_weaker {
        format!(
            "CT rating ({:.2}) T tarafının ({:.2}) belirgin gerisinde (fark: {diff:.2}; hedef: ≤{gap_target:.2}). CT tarafında KAST %{:.1} ve ölüm bölgesi '{}'.",
            player.ct_side.rating, player.t_side.rating, player.ct_side.kast_pct, weaker_zone
        )
    } else {
        format!(
            "T rating ({:.2}) CT tarafının ({:.2}) belirgin gerisinde (fark: {diff:.2}; hedef: ≤{gap_target:.2}). T tarafında KAST %{:.1} ve ölüm bölgesi '{}'.",
            player.t_side.rating, player.ct_side.rating, player.t_side.kast_pct, weaker_zone
        )
    };
    let side_drills = if ct_weaker {
        [
            (
                "CT Sabit Açı Yerine Geri Basamaklı Savunma".to_string(),
                "CT'de ilk teması aldıktan sonra ölene kadar aynı yerde kalma; bir utility bırakıp site arkasına veya crossfire açısına çekil.".to_string(),
            ),
            (
                "Erken Bilgi & Rotasyon Zamanlaması".to_string(),
                "CT'de bilgi almadan agresif push atma; ses/utility görür görmez diğer site arkadaşınla rotasyon penceresini aç.".to_string(),
            ),
            (
                "CT Tutuş Pozisyonu Çeşitlendirme".to_string(),
                "Her 2 roundda bir tuttuğun köşeyi değiştir; rakibin prefire atmasını zorlaştır.".to_string(),
            ),
        ]
    } else {
        [
            (
                "T Alan Alma ve Takas Bağlantısı".to_string(),
                "T'de yalnız başına bilgi veya kill arama; 2–3 kişilik takas grubunun içinde ilk utility sonrası temasa çık.".to_string(),
            ),
            (
                "T-Tarafı Nişangâh ve Prefire Hazırlığı".to_string(),
                "T çıkışlarında CT standart köşelerine (Ticket, Pit, Sandbags) adım adım pre-aim ile çık.".to_string(),
            ),
            (
                "T Ekonomi & Bombayı Kuruma Bağlama".to_string(),
                "Son 30 saniyeye sıkışmadan zayıf kanadı seçip bombayı kur; post-plant açısında hayatta kal.".to_string(),
            ),
        ]
    };
    out.push(CandidateRule {
        rule_id: "side.ct_t_gap".to_string(),
        domain: CoachDomain::RoleSide,
        severity: severity_from_gap(gap_over, 0.06, 0.16, 0.30),
        higher_is_better: false,
        triggered: side_eval && diff > gap_target,
        evaluable: side_eval,
        base_priority: 72.0 + gap_over * 45.0,
        title: if ct_weaker {
            "CT tarafı T tarafının gerisinde kalıyor".to_string()
        } else {
            "T tarafı CT tarafının gerisinde kalıyor".to_string()
        },
        diagnosis: side_diag,
        evidence_rounds: Vec::new(),
        evidence_zone: zone_opt.clone(),
        metric_label: "CT–T Rating Farkı".to_string(),
        metric_current: diff,
        metric_target: gap_target,
        metric_unit: "".to_string(),
        career_baseline: None,
        drill_variants: side_drills,
        jump_target: JumpTarget::Radar {
            round: None,
            zone: zone_opt,
        },
    });

    // 28. role.awper_low_impact
    let sniper_kills: u16 = player
        .weapons
        .iter()
        .filter(|w| w.class == WeaponClass::Sniper)
        .map(|w| w.kills)
        .sum();
    let is_awper = player.role == PlayerRole::Awper
        || (player.kills >= 8 && sniper_kills as f32 / player.kills as f32 >= 0.35);
    let awp_target = tier_val(tier, [0.85, 0.98, 1.10, 1.22]);
    let awp_eval = is_awper && player.rounds_played >= 10;
    let awp_gap = (awp_target - player.impact).max(0.0);
    let awp_death_rounds = sorted_unique_rounds(
        record
            .kills
            .iter()
            .filter(|k| k.victim_steam_id == sid && k.is_opening)
            .map(|k| k.round)
            .collect(),
    );
    if is_awper {
        out.push(CandidateRule {
            rule_id: "role.awper_low_impact".to_string(),
            domain: CoachDomain::RoleSide,
            severity: severity_from_gap(awp_gap, 0.08, 0.20, 0.35),
            higher_is_better: true,
            triggered: awp_eval && player.impact < awp_target,
            evaluable: awp_eval,
            base_priority: 76.0 + awp_gap * 40.0,
            title: "AWPer rolünde round etkisi (Impact) düşük".to_string(),
            diagnosis: format!(
                "AWPer olarak Impact puanın {:.2} (hedef: ≥{awp_target:.2}); {} opening kill / {} opening death, {} sniper kill. Pahalı silah ekonomisi round açılışlarına yeterince dönüşmüyor.",
                player.impact, player.opening_kills, player.opening_deaths, sniper_kills
            ),
            evidence_rounds: awp_death_rounds,
            evidence_zone: None,
            metric_label: "AWPer Impact".to_string(),
            metric_current: player.impact,
            metric_target: awp_target,
            metric_unit: "".to_string(),
            career_baseline: None,
            drill_variants: [
                (
                    "Açılış Pikini Al – Pozisyon Değiştir".to_string(),
                    "AWP ile ilk atışı kaçırsan da vursan da ikinci kez aynı pikselden bakma; hemen yan açıya veya ikincil bölgeye kay.".to_string(),
                ),
                (
                    "T Tarafında Tüfekçiyle Aynı Tempoda Yürüme".to_string(),
                    "T'de yalnız arkada beklemek yerine takımın aldığı alanın arka hattını (Mid/Long/Window) kilitleyip rotasyon cezalandır.".to_string(),
                ),
                (
                    "Tabanca + AWP Yakın Çıkış Desteği".to_string(),
                    "Yakın rush ihtimali yüksek turlarda AWP'ye eşlik edecek bir destek oyuncusu veya güçlü sidearm (P250/Five-SeveN) tut.".to_string(),
                ),
            ],
            jump_target: JumpTarget::Duel {
                round: 1,
                encounter_id: None,
            },
        });
    }

    // 29. role.entry_low_support
    let is_entry = player.role == PlayerRole::Entry || player.opening_attempt_pct >= 22.0;
    let entry_target = tier_val(tier, [34.0, 44.0, 54.0, 64.0]);
    let entry_eval = is_entry && player.rounds_played >= 10 && player.deaths >= 5;
    let entry_gap = (entry_target - player.traded_death_pct).max(0.0);
    if is_entry {
        out.push(CandidateRule {
            rule_id: "role.entry_low_support".to_string(),
            domain: CoachDomain::RoleSide,
            severity: severity_from_gap(entry_gap, 6.0, 14.0, 22.0),
            higher_is_better: true,
            triggered: entry_eval
                && (player.traded_death_pct < entry_target
                    || player.opening_deaths > player.opening_kills + 3),
            evaluable: entry_eval,
            base_priority: 77.0 + entry_gap * 1.1,
            title: "Entry çıkışları takassız ve desteksiz kalıyor".to_string(),
            diagnosis: format!(
                "Entry rolünde ölümlerinin yalnızca %{:.1}'i takaslandı (hedef: ≥%{entry_target:.1}); {} opening kill karşısında {} opening death var. Arkadaki trader yetişmeden açıya giriliyor.",
                player.traded_death_pct, player.opening_kills, player.opening_deaths
            ),
            evidence_rounds: Vec::new(),
            evidence_zone: None,
            metric_label: "Entry Takaslanma".to_string(),
            metric_current: player.traded_death_pct,
            metric_target: entry_target,
            metric_unit: "%".to_string(),
            career_baseline: None,
            drill_variants: [
                (
                    "Çıkıştan Önce Trader & Flash Teyidi".to_string(),
                    "Açıya koşmadan önce mini haritada hemen arkanda en az 1 arkadaşının olduğunu ve destek flashının havada olduğunu doğrula.".to_string(),
                ),
                (
                    "Entry Sonrası Hayatta Kalma Adımı".to_string(),
                    "İlk site açısını temizledikten sonra hemen 2. düelloya atlama; siper alıp trader'ın geçmesine izin ver.".to_string(),
                ),
                (
                    "Geniş Giriş Yoluyla Trader'a Açı Açma".to_string(),
                    "Ölürsen bile CT'nin arkadaki takım arkadaşına kolay takas açısı bırakacak genişlikte (wide swing) çık.".to_string(),
                ),
            ],
            jump_target: JumpTarget::Radar {
                round: None,
                zone: None,
            },
        });
    }

    // 30. role.anchor_delay
    let is_anchor = player.role == PlayerRole::Anchor;
    let anchor_target = tier_val(tier, [64.0, 70.0, 76.0, 82.0]);
    let anchor_eval = is_anchor && player.ct_side.rounds >= 5;
    let anchor_gap = (anchor_target - player.ct_side.kast_pct).max(0.0);
    if is_anchor {
        let anchor_zone = if player.ct_side.top_death_zone.trim().is_empty() {
            None
        } else {
            Some(player.ct_side.top_death_zone.clone())
        };
        out.push(CandidateRule {
            rule_id: "role.anchor_delay".to_string(),
            domain: CoachDomain::RoleSide,
            severity: severity_from_gap(anchor_gap, 5.0, 12.0, 20.0),
            higher_is_better: true,
            triggered: anchor_eval && player.ct_side.kast_pct < anchor_target,
            evaluable: anchor_eval,
            base_priority: 74.0 + anchor_gap * 1.2,
            title: "Anchor tutuşunda site geciktirme & hayatta kalma düşük".to_string(),
            diagnosis: format!(
                "Anchor rolünde CT KAST oranı %{:.1} (hedef: ≥%{anchor_target:.1}; {} CT ölüm, CT rating {:.2}). Rakip geldiğinde en az 1 takas veya retake süresi kazandırılmadan düşülüyor.",
                player.ct_side.kast_pct, player.ct_side.deaths, player.ct_side.rating
            ),
            evidence_rounds: Vec::new(),
            evidence_zone: anchor_zone.clone(),
            metric_label: "CT Anchor KAST".to_string(),
            metric_current: player.ct_side.kast_pct,
            metric_target: anchor_target,
            metric_unit: "%".to_string(),
            career_baseline: None,
            drill_variants: [
                (
                    "Tek Oyuncuyla Çoklu Çatışma Yerine Geciktirme".to_string(),
                    "3+ T sesi duyduğunda 3v1 aim savaşına girme; molly + smoke + flash döngüsüyle 8 saniye çalıp rotatorlara zaman kazandır.".to_string(),
                ),
                (
                    "Anchor Anti-Flash & Crosshair Gizleme".to_string(),
                    "Site içinde ilk execute flashlarından etkilenmeyecek duvar arkası açı seç, bomba düştükten sonra pikle.".to_string(),
                ),
                (
                    "1-Al ve Düş / Retake İçin Hayatta Kal".to_string(),
                    "İlk kill'i aldığın an 2. oyuncuya peek atma; geri düşüp takımın 4v4 veya 3v4 retake'ine katıl.".to_string(),
                ),
            ],
            jump_target: JumpTarget::Radar {
                round: None,
                zone: anchor_zone,
            },
        });
    }

    // 31. role.support_low_assist
    if player.role == PlayerRole::Support {
        let sup_target = tier_val(tier, [32.0, 42.0, 52.0, 62.0]);
        let sup_eval = player.rounds_played >= 10;
        let eff = player.utility.effective_util_round_pct;
        let sup_gap = (sup_target - eff).max(0.0);
        out.push(CandidateRule {
            rule_id: "role.support_low_assist".to_string(),
            domain: CoachDomain::RoleSide,
            severity: severity_from_gap(sup_gap, 6.0, 14.0, 22.0),
            higher_is_better: true,
            triggered: sup_eval && eff < sup_target,
            evaluable: sup_eval,
            base_priority: 68.0 + sup_gap * 1.1,
            title: "Support rolünde etkili utility round oranı düşük".to_string(),
            diagnosis: format!(
                "Support olarak roundların %{eff:.1}'inde doğrudan utility etkisi üretildi ({} flash asisti; hedef: ≥%{sup_target:.1}).",
                player.utility.flash_assists
            ),
            evidence_rounds: Vec::new(),
            evidence_zone: None,
            metric_label: "Etkili Utility Round".to_string(),
            metric_current: eff,
            metric_target: sup_target,
            metric_unit: "%".to_string(),
            career_baseline: None,
            drill_variants: [
                (
                    "Entry İçin Anlık Destek Flashı".to_string(),
                    "Kendi oyunundan önce entry oyuncusunun çıkış anına 1 destek flashı bağla.".to_string(),
                ),
                (
                    "Site Execute Duman Zinciri".to_string(),
                    "Her haritada 2 kilit CT görüşünü kapatan smoke lineup'ını kesintisiz uygula.".to_string(),
                ),
                (
                    "Takas + Utility Dengesi".to_string(),
                    "Bombaları attıktan sonra 3 saniye içinde trader pozisyonuna geçip silahını çıkar.".to_string(),
                ),
            ],
            jump_target: JumpTarget::Radar {
                round: None,
                zone: None,
            },
        });
    }

    // 32. role.lurker_low_timing
    if player.role == PlayerRole::Lurker {
        let lurk_target = tier_val(tier, [62.0, 68.0, 74.0, 80.0]);
        let lurk_eval = player.t_side.rounds >= 5;
        let lurk_gap = (lurk_target - player.t_side.kast_pct).max(0.0);
        out.push(CandidateRule {
            rule_id: "role.lurker_low_timing".to_string(),
            domain: CoachDomain::RoleSide,
            severity: severity_from_gap(lurk_gap, 5.0, 11.0, 19.0),
            higher_is_better: true,
            triggered: lurk_eval && player.t_side.kast_pct < lurk_target,
            evaluable: lurk_eval,
            base_priority: 69.0 + lurk_gap * 1.1,
            title: "Lurker zamanlaması ve T-tarafı etkinliği düşük".to_string(),
            diagnosis: format!(
                "Lurker rolünde T KAST oranı %{:.1} (hedef: ≥%{lurk_target:.1}). Ana grupla zamanlama kopuyor veya erken temaslarda düşülüyor.",
                player.t_side.kast_pct
            ),
            evidence_rounds: Vec::new(),
            evidence_zone: None,
            metric_label: "Lurker T KAST".to_string(),
            metric_current: player.t_side.kast_pct,
            metric_target: lurk_target,
            metric_unit: "%".to_string(),
            career_baseline: None,
            drill_variants: [
                (
                    "Ana Grup Sesinden 3 Saniye Sonra Kesme".to_string(),
                    "Lurk hattında erken kendini gösterme; takımın site temasına girdiği an CT rotasyonunu yakala.".to_string(),
                ),
                (
                    "Bilgi Lurk'ü ile Hayatta Kalma".to_string(),
                    "Zıt kanatta düelloya zorlama; ses alıp fake baskıyı doğruladıktan sonra gerekirse takıma geri dön.".to_string(),
                ),
                (
                    "Post-Plant Kanat Kapatma".to_string(),
                    "Bomba kurulduğunda CT'nin geldiği ana yolu ses vermeden kesip zamana oyna.".to_string(),
                ),
            ],
            jump_target: JumpTarget::Radar {
                round: None,
                zone: None,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        AimMechanics, DuelEncounter, EconomyStats, HitboxBreakdown, KillEvent, RoundEconomyEntry,
        RoundSummary, SideSplit, UtilityEvent, UtilityStats, WeaponClassMovement,
    };

    #[test]
    fn evaluates_all_domains_and_triggers_expected_rules() {
        let sid = "test_p1";
        let mut player = PlayerMatchStats {
            steam_id: sid.to_string(),
            name: "DetayOyuncu".to_string(),
            start_team: TeamSide::CT,
            rounds_played: 24,
            kills: 14,
            deaths: 20,
            opening_attempts: 6,
            opening_kills: 1,
            opening_deaths: 5,
            opening_win_pct: 16.7,
            trade_kill_pct: 8.0,
            traded_death_pct: 20.0,
            untraded_solo_deaths: 6,
            untraded_solo_pct: 40.0,
            passive_saves: 3,
            clutches_attempted: [3, 0, 0, 0, 0],
            clutches_won: [0, 0, 0, 0, 0],
            impact: 0.72,
            role: PlayerRole::Entry,
            aim: AimMechanics {
                total_shots: 140,
                counter_strafe_pct: 62.0,
                weapon_class_movement: vec![
                    WeaponClassMovement {
                        class: WeaponClass::Rifle,
                        shots: 80,
                        counter_strafe_pct: 60.0,
                        ..Default::default()
                    },
                    WeaponClassMovement {
                        class: WeaponClass::Sniper,
                        shots: 12,
                        counter_strafe_pct: 70.0,
                        ..Default::default()
                    },
                ],
                early_spray_shots: 30,
                early_spray_acc_pct: 21.0,
                late_spray_shots: 25,
                late_spray_acc_pct: 10.0,
                head_error_samples: 14,
                head_error_deg: 5.4,
                ttd_samples: 10,
                median_ttd_ms: 495.0,
                mutual_duels: 8,
                mutual_duels_won: 2,
                mutual_duel_win_pct: 25.0,
                unnecessary_reloads: 6,
                ..Default::default()
            },
            hitbox: HitboxBreakdown {
                head_hits: 6,
                chest_hits: 10,
                stomach_hits: 14,
                legs_hits: 12,
                ..Default::default()
            },
            utility: UtilityStats {
                flashes_thrown: 10,
                enemy_blind_per_flash: 0.25,
                team_flash_ratio_pct: 31.0,
                utility_damage: 60,
                utility_damage_per_round: 2.5,
                unused_util_value_on_death_avg: 520.0,
                deaths_with_high_util: 6,
                deaths_holding_grenade: 3,
                unflashed_deaths: 16,
                ..Default::default()
            },
            economy: EconomyStats {
                full_buy_rounds: 12,
                solo_desync_forces: 2,
                bad_reset_forces: 2,
                missing_kits_on_full_buy: 4,
                ..Default::default()
            },
            ct_side: SideSplit {
                side: TeamSide::CT,
                rounds: 12,
                rating: 0.78,
                kast_pct: 58.0,
                top_death_zone: "A Ramp".to_string(),
                ..Default::default()
            },
            t_side: SideSplit {
                side: TeamSide::T,
                rounds: 12,
                rating: 1.15,
                kast_pct: 76.0,
                ..Default::default()
            },
            t_rules: vec![
                TSideRuleScore {
                    id: "early".to_string(),
                    title: "Erken ölme".to_string(),
                    score: 28.0,
                    status: RuleStatus::Fail,
                    metric_text: "%25 erken ölüm".to_string(),
                    summary: "İlk 15 sn ölümleri fazla".to_string(),
                    evidence_rounds: vec![14, 17],
                },
                TSideRuleScore {
                    id: "trade".to_string(),
                    title: "Takas mesafesi".to_string(),
                    score: 48.0,
                    status: RuleStatus::Warn,
                    metric_text: "%32 takas".to_string(),
                    summary: "Takaslar eksik".to_string(),
                    evidence_rounds: vec![15],
                },
                TSideRuleScore {
                    id: "space".to_string(),
                    title: "Alan al".to_string(),
                    score: 85.0,
                    status: RuleStatus::Pass,
                    metric_text: "3.2 bölge".to_string(),
                    summary: "İyi".to_string(),
                    evidence_rounds: vec![],
                },
            ],
            ..Default::default()
        };

        let mut duels = Vec::new();
        for r in 1..=5u8 {
            duels.push(DuelEncounter {
                id: format!("d_{r}"),
                round: r,
                player_a: sid.to_string(),
                player_b: "enemy".to_string(),
                winner_steam_id: Some("enemy".to_string()),
                unseen_death: r <= 3,
                zone: "Mid".to_string(),
                ttd_a_ms: Some(510.0),
                ttd_b_ms: Some(290.0),
                ..Default::default()
            });
        }

        let mut rounds = Vec::new();
        for r in 1..=4u8 {
            let mut money = BTreeMap::new();
            money.insert(
                sid.to_string(),
                RoundEconomyEntry {
                    solo_desync_force: r <= 2,
                    bad_reset_force: r == 3,
                    missing_kit_full_buy: true,
                    passive_save: r <= 2,
                    died_holding_grenade: r <= 3,
                    unused_util_value_on_death: 600,
                    survived: false,
                    ..Default::default()
                },
            );
            rounds.push(RoundSummary {
                round: r,
                player_round_money: money,
                ..Default::default()
            });
        }

        let mut kills = Vec::new();
        for r in 1..=3u8 {
            kills.push(KillEvent {
                round: r,
                time_sec: 12.0,
                victim_steam_id: sid.to_string(),
                victim_side: TeamSide::T,
                victim_zone: "Top Mid".to_string(),
                is_opening: true,
                is_untraded_solo: true,
                ..Default::default()
            });
        }

        let utility_events = vec![UtilityEvent {
            round: 4,
            thrower_steam_id: sid.to_string(),
            kind: UtilityKind::Flash,
            enemies_blinded: 0,
            teammates_blinded: 2,
            ..Default::default()
        }];

        let record = MatchRecord {
            id: "full_test".to_string(),
            map_name: "de_mirage".to_string(),
            players: vec![player.clone()],
            duels,
            rounds,
            kills,
            utility_events,
            ..Default::default()
        };

        let cands = evaluate_all_rules(&record, &player, SkillTier::Intermediate, &LongitudinalBaseline::default());
        let triggered_ids: Vec<&str> = cands
            .iter()
            .filter(|c| c.triggered)
            .map(|c| c.rule_id.as_str())
            .collect();

        for expected in [
            "aim.counter_strafe_rifle",
            "aim.counter_strafe_sniper",
            "aim.spray_overcommit",
            "aim.early_burst_acc",
            "aim.crosshair_head_level",
            "aim.ttd_slow",
            "aim.hitbox_leg_stomach",
            "aim.panic_reload",
            "duel.opening_dry_peek",
            "duel.untraded_solo_t",
            "duel.trade_kill_conversion",
            "duel.unseen_flank",
            "duel.mutual_duel_loss",
            "duel.clutch_1v1",
            "util.unused_on_death",
            "util.died_holding_nade",
            "util.low_dmg",
            "util.inefficient_flash",
            "util.team_flash_high",
            "util.unflashed_deaths",
            "eco.solo_desync_force",
            "eco.bad_reset_force",
            "eco.missing_defuse_kit",
            "eco.passive_save",
            "tside.early",
            "tside.trade",
            "side.ct_t_gap",
            "role.entry_low_support",
            "map.mirage.mid_window",
        ] {
            assert!(
                triggered_ids.contains(&expected),
                "expected rule {expected} to trigger, triggered: {triggered_ids:?}"
            );
        }

        // Verify passing tside.space is present as evaluable && !triggered
        assert!(cands
            .iter()
            .any(|c| c.rule_id == "tside.space" && c.evaluable && !c.triggered));

        // Also test AWPer and Anchor role branches
        player.role = PlayerRole::Awper;
        let awp_cands = evaluate_all_rules(&record, &player, SkillTier::Intermediate, &LongitudinalBaseline::default());
        assert!(awp_cands.iter().any(|c| c.rule_id == "role.awper_low_impact" && c.triggered));

        player.role = PlayerRole::Anchor;
        let anchor_cands = evaluate_all_rules(&record, &player, SkillTier::Intermediate, &LongitudinalBaseline::default());
        assert!(anchor_cands.iter().any(|c| c.rule_id == "role.anchor_delay" && c.triggered));
    }
}
