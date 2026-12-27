use crate::coach::maps_playbook::{get_map_playbook, normalize_map_key};
use crate::coach::rules::{evaluate_all_rules, CandidateRule};
use crate::db::{CoachingHistoryEntry, Database, DbResult};
use crate::model::{
    CoachDomain, CoachFinding, CoachReport, JumpTarget, LongitudinalBaseline, MatchRecord,
    PlayerMatchStats, ProgressSnapshot, RuleState, Severity, SkillTier,
};
use std::collections::HashSet;

fn avg_by<F>(items: &[ProgressSnapshot], f: F) -> f32
where
    F: Fn(&ProgressSnapshot) -> f32,
{
    if items.is_empty() {
        return 0.0;
    }
    let sum: f32 = items.iter().map(f).sum();
    sum / items.len() as f32
}

fn avg_pos_by<F>(items: &[ProgressSnapshot], f: F) -> f32
where
    F: Fn(&ProgressSnapshot) -> f32,
{
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for item in items {
        let v = f(item);
        if v > 0.0 && v.is_finite() {
            sum += v;
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        sum / count as f32
    }
}

pub fn compute_longitudinal_baseline(
    snapshots: &[ProgressSnapshot],
    current_map: &str,
) -> LongitudinalBaseline {
    if snapshots.is_empty() {
        return LongitudinalBaseline::default();
    }

    let mut sorted = snapshots.to_vec();
    sorted.sort_by(|a, b| {
        b.match_timestamp
            .cmp(&a.match_timestamp)
            .then_with(|| b.match_id.cmp(&a.match_id))
    });

    let last5 = &sorted[..sorted.len().min(5)];
    let prev5 = if sorted.len() > 5 {
        &sorted[5..sorted.len().min(10)]
    } else {
        &[][..]
    };

    let map_key = normalize_map_key(current_map);
    let map_snaps: Vec<ProgressSnapshot> = if map_key.is_empty() {
        Vec::new()
    } else {
        sorted
            .iter()
            .filter(|s| normalize_map_key(&s.map_name) == map_key)
            .cloned()
            .collect()
    };

    let map_matches = map_snaps.len();
    let map_rating = if map_matches > 0 {
        Some(avg_by(&map_snaps, |s| s.rating_2_1))
    } else {
        None
    };

    let decided_map: Vec<bool> = map_snaps.iter().filter_map(|s| s.won).collect();
    let map_win_rate = if !decided_map.is_empty() {
        let wins = decided_map.iter().filter(|&&w| w).count();
        Some(wins as f32 * 100.0 / decided_map.len() as f32)
    } else {
        None
    };

    LongitudinalBaseline {
        career_matches: sorted.len(),
        last5_rating: avg_by(last5, |s| s.rating_2_1),
        prev5_rating: avg_by(prev5, |s| s.rating_2_1),
        last5_kast: avg_by(last5, |s| s.kast_pct),
        prev5_kast: avg_by(prev5, |s| s.kast_pct),
        last5_adr: avg_by(last5, |s| s.adr),
        prev5_adr: avg_by(prev5, |s| s.adr),
        last5_counter_strafe: avg_pos_by(last5, |s| s.counter_strafe_pct),
        prev5_counter_strafe: avg_pos_by(prev5, |s| s.counter_strafe_pct),
        last5_ttd_ms: avg_pos_by(last5, |s| s.median_ttd_ms),
        prev5_ttd_ms: avg_pos_by(prev5, |s| s.median_ttd_ms),
        last5_hs_pct: avg_by(last5, |s| s.hs_pct),
        prev5_hs_pct: avg_by(prev5, |s| s.hs_pct),
        career_rating: avg_by(&sorted, |s| s.rating_2_1),
        career_kast: avg_by(&sorted, |s| s.kast_pct),
        career_adr: avg_by(&sorted, |s| s.adr),
        career_counter_strafe: avg_pos_by(&sorted, |s| s.counter_strafe_pct),
        career_ttd_ms: avg_pos_by(&sorted, |s| s.median_ttd_ms),
        career_head_error: avg_pos_by(&sorted, |s| s.head_error_deg),
        career_untraded_solo: avg_by(&sorted, |s| s.untraded_solo_pct),
        career_util_dmg: avg_by(&sorted, |s| s.util_dmg_per_round),
        career_unused_util: avg_by(&sorted, |s| s.unused_util_on_death),
        map_matches,
        map_rating,
        map_win_rate,
    }
}

pub fn infer_skill_tier(
    player: &PlayerMatchStats,
    baseline: &LongitudinalBaseline,
) -> SkillTier {
    let blend = |career: f32, current: f32| -> f32 {
        if baseline.career_matches >= 3 && career > 0.0 {
            0.70 * career + 0.30 * current
        } else {
            current
        }
    };

    let rating = blend(baseline.career_rating, player.rating_2_1);
    let kast = blend(baseline.career_kast, player.kast_pct);
    let cs = blend(baseline.career_counter_strafe, player.aim.counter_strafe_pct);
    let adr = blend(baseline.career_adr, player.adr);

    if (rating >= 1.24 && kast >= 76.0 && (cs >= 86.0 || cs == 0.0))
        || (rating >= 1.32 && adr >= 90.0)
    {
        SkillTier::ProTarget
    } else if rating >= 1.07 && kast >= 70.0 && (cs >= 79.0 || cs == 0.0) {
        SkillTier::Advanced
    } else if rating >= 0.90 && kast >= 64.0 {
        SkillTier::Intermediate
    } else {
        SkillTier::Developing
    }
}

pub fn next_target_tier(inferred: SkillTier) -> SkillTier {
    match inferred {
        SkillTier::Developing => SkillTier::Intermediate,
        SkillTier::Intermediate => SkillTier::Advanced,
        SkillTier::Advanced | SkillTier::ProTarget => SkillTier::ProTarget,
    }
}

pub fn format_metric(value: f32, unit: &str) -> String {
    match unit {
        "%" => format!("%{value:.1}"),
        "$" => format!("${value:.0}"),
        "°" => format!("{value:.1}°"),
        "ms" | "round" | "kez" | "ölüm" => format!("{value:.0} {unit}"),
        "" => format!("{value:.2}"),
        other => format!("{value:.1} {other}"),
    }
}

fn upgrade_severity(sev: Severity) -> Severity {
    match sev {
        Severity::Info => Severity::Medium,
        Severity::Medium => Severity::High,
        Severity::High | Severity::Critical => Severity::Critical,
    }
}

fn met_target(value: f32, target: f32, higher_is_better: bool) -> bool {
    if higher_is_better {
        value >= target
    } else {
        value <= target
    }
}

fn build_strengths(
    player: &PlayerMatchStats,
    baseline: &LongitudinalBaseline,
    target_tier: SkillTier,
) -> Vec<String> {
    let mut strengths = Vec::new();
    let kast_goal = match target_tier {
        SkillTier::Developing | SkillTier::Intermediate => 70.0,
        SkillTier::Advanced => 74.0,
        SkillTier::ProTarget => 78.0,
    };
    if player.kast_pct >= kast_goal {
        strengths.push(format!(
            "Yüksek round katkısı: %{:.1} KAST ile takım oyununda istikrarlı etki.",
            player.kast_pct
        ));
    }
    if player.opening_kills >= player.opening_deaths + 2 {
        strengths.push(format!(
            "Güçlü açılış dengesi: {} opening kill / {} opening death.",
            player.opening_kills, player.opening_deaths
        ));
    }
    if player.aim.counter_strafe_pct >= 84.0 && player.aim.total_shots >= 20 {
        strengths.push(format!(
            "Temiz duruş mekaniği: %{:.1} counter-strafe oranı.",
            player.aim.counter_strafe_pct
        ));
    }
    if player.trade_kill_pct >= 26.0 {
        strengths.push(format!(
            "Aktif takas desteği: %{:.1} trade kill oranı ({} trade).",
            player.trade_kill_pct, player.trade_kills
        ));
    }
    if baseline.career_matches >= 3 && player.rating_2_1 >= baseline.career_rating + 0.12 {
        strengths.push(format!(
            "Kariyer ortalamasının üstünde performans: {:.2} rating (kariyer: {:.2}).",
            player.rating_2_1, baseline.career_rating
        ));
    }
    strengths.truncate(4);
    strengths
}

fn evaluate_match_internal(
    record: &MatchRecord,
    steam_id: &str,
    snapshots: &[ProgressSnapshot],
    history: &[CoachingHistoryEntry],
) -> (CoachReport, Vec<CoachingHistoryEntry>) {
    let baseline = compute_longitudinal_baseline(snapshots, &record.map_name);

    let Some(player) = record.player_by_steam_id(steam_id) else {
        return (
            CoachReport {
                match_id: record.id.clone(),
                steam_id: steam_id.to_string(),
                map_name: record.map_name.clone(),
                inferred_tier: SkillTier::Developing,
                overall_verdict: "Bu maç kaydında seçili oyuncu (SteamID) bulunamadı.".to_string(),
                strengths: Vec::new(),
                findings: Vec::new(),
                resolved_milestones: Vec::new(),
                rule_history_count: history.len(),
                baseline,
            },
            Vec::new(),
        );
    };

    let inferred_tier = infer_skill_tier(player, &baseline);
    let target_tier = next_target_tier(inferred_tier);

    let mut candidates = evaluate_all_rules(record, player, target_tier, &baseline);

    // Ensure non-triggered signature map zones on the CURRENT map can resolve if previously active in history
    if let Some(playbook) = get_map_playbook(&record.map_name) {
        let present_ids: HashSet<String> = candidates.iter().map(|c| c.rule_id.clone()).collect();
        for watch in playbook.zone_watches {
            if !present_ids.contains(watch.rule_id) {
                let has_open_history = history
                    .iter()
                    .filter(|h| {
                        h.rule_id == watch.rule_id
                            && h.steam_id == steam_id
                            && h.match_id != record.id
                    })
                    .max_by_key(|h| (h.match_timestamp, h.id))
                    .map(|h| h.state != RuleState::Resolved)
                    .unwrap_or(false);
                if has_open_history {
                    let target_deaths = match target_tier {
                        SkillTier::Developing | SkillTier::Intermediate => 1.0,
                        SkillTier::Advanced | SkillTier::ProTarget => 0.0,
                    };
                    candidates.push(CandidateRule {
                        rule_id: watch.rule_id.to_string(),
                        domain: CoachDomain::MapTactics,
                        severity: Severity::Info,
                        higher_is_better: false,
                        triggered: false,
                        evaluable: true,
                        base_priority: 0.0,
                        title: format!("{} · {} kontrol kaybı", playbook.display_name, watch.zone_label),
                        diagnosis: String::new(),
                        evidence_rounds: Vec::new(),
                        evidence_zone: Some(watch.zone_label.to_string()),
                        metric_label: format!("{} Erken/Tekrar Ölüm", watch.zone_label),
                        metric_current: 0.0,
                        metric_target: target_deaths,
                        metric_unit: "ölüm".to_string(),
                        career_baseline: None,
                        drill_variants: [
                            (watch.drill_variants[0].0.to_string(), watch.drill_variants[0].1.to_string()),
                            (watch.drill_variants[1].0.to_string(), watch.drill_variants[1].1.to_string()),
                            (watch.drill_variants[2].0.to_string(), watch.drill_variants[2].1.to_string()),
                        ],
                        jump_target: JumpTarget::Radar {
                            round: None,
                            zone: Some(watch.zone_label.to_string()),
                        },
                    });
                }
            }
        }
    }

    let mut strengths = build_strengths(player, &baseline, target_tier);
    let mut findings: Vec<CoachFinding> = Vec::new();
    let mut resolved_milestones: Vec<String> = Vec::new();
    let mut history_to_save: Vec<CoachingHistoryEntry> = Vec::new();

    for rule in candidates {
        let mut rule_hist: Vec<&CoachingHistoryEntry> = history
            .iter()
            .filter(|h| {
                h.rule_id == rule.rule_id
                    && h.steam_id == steam_id
                    && h.match_id != record.id
            })
            .collect();
        rule_hist.sort_by(|a, b| {
            b.match_timestamp
                .cmp(&a.match_timestamp)
                .then_with(|| b.id.cmp(&a.id))
        });

        if !rule.evaluable {
            continue;
        }

        if !rule.triggered {
            // Target met in this match! Check if there is an open previous trigger to cool down or resolve.
            let Some(last) = rule_hist.first().copied() else {
                continue;
            };
            if last.state == RuleState::Resolved {
                continue;
            }

            let last_was_clean_pass = last.state == RuleState::Cooldown
                && last.severity == Severity::Info
                && met_target(last.metric_value, rule.metric_target, rule.higher_is_better);

            if last_was_clean_pass {
                let target_txt = format_metric(rule.metric_target, &rule.metric_unit);
                let curr_txt = format_metric(rule.metric_current, &rule.metric_unit);
                resolved_milestones.push(format!(
                    "{} çözüldü: {} hedefi ({target_txt}) üst üste 2 maçta tutturuldu (son: {curr_txt}).",
                    rule.title, rule.metric_label
                ));
                history_to_save.push(CoachingHistoryEntry {
                    id: 0,
                    rule_id: rule.rule_id,
                    steam_id: steam_id.to_string(),
                    match_id: record.id.clone(),
                    match_timestamp: record.match_timestamp,
                    severity: Severity::Info,
                    metric_value: rule.metric_current,
                    state: RuleState::Resolved,
                    drill_variant: 0,
                });
            } else {
                let curr_txt = format_metric(rule.metric_current, &rule.metric_unit);
                if strengths.len() < 5 {
                    strengths.push(format!(
                        "{} hedefi sağlandı ({curr_txt}); bir sonraki maçta da korunursa çözülmüş sayılacak.",
                        rule.metric_label
                    ));
                }
                history_to_save.push(CoachingHistoryEntry {
                    id: 0,
                    rule_id: rule.rule_id,
                    steam_id: steam_id.to_string(),
                    match_id: record.id.clone(),
                    match_timestamp: record.match_timestamp,
                    severity: Severity::Info,
                    metric_value: rule.metric_current,
                    state: RuleState::Cooldown,
                    drill_variant: last.drill_variant,
                });
            }
            continue;
        }

        // Rule triggered! Run longitudinal anti-repetition state machine.
        let active_hist: Vec<&CoachingHistoryEntry> = rule_hist
            .iter()
            .copied()
            .take_while(|e| e.state != RuleState::Resolved)
            .collect();

        // Filter out clean passes (if player had 1 clean pass then regressed, we still look at last trigger)
        let prev_triggers: Vec<&CoachingHistoryEntry> = active_hist
            .iter()
            .copied()
            .filter(|e| !met_target(e.metric_value, rule.metric_target, rule.higher_is_better))
            .collect();

        let mut severity = rule.severity;
        let mut priority = rule.base_priority;
        let mut diagnosis = rule.diagnosis.clone();
        let state: RuleState;
        let drill_variant: u8;

        if let Some(prev) = prev_triggers.first().copied() {
            let (delta, gap_prev) = if rule.higher_is_better {
                (
                    rule.metric_current - prev.metric_value,
                    (rule.metric_target - prev.metric_value).max(0.001),
                )
            } else {
                (
                    prev.metric_value - rule.metric_current,
                    (prev.metric_value - rule.metric_target).max(0.001),
                )
            };
            let progress_ratio = delta / gap_prev;
            let prev_txt = format_metric(prev.metric_value, &rule.metric_unit);
            let curr_txt = format_metric(rule.metric_current, &rule.metric_unit);

            if progress_ratio >= 0.10 {
                state = RuleState::Improving;
                drill_variant = (prev.drill_variant + 1) % 3;
                let pct = (progress_ratio * 100.0).clamp(10.0, 99.0);
                diagnosis = format!(
                    "İlerleme kaydedildi ({prev_txt} → {curr_txt}): hedefe doğru %{pct:.0} yaklaştın. {diagnosis}"
                );
                if severity < Severity::Critical {
                    priority *= 0.72;
                }
            } else if severity == Severity::Info && prev_triggers.len() == 1 {
                state = RuleState::Cooldown;
                drill_variant = (prev.drill_variant + 1) % 3;
                priority *= 0.45;
            } else if prev_triggers.len() == 1 {
                state = RuleState::Chronic;
                drill_variant = if prev.drill_variant == 1 { 2 } else { 1 };
                priority *= 1.15;
                diagnosis = format!(
                    "Son 2 maçtır tekrarlıyor ({prev_txt} → {curr_txt}): önceki antrenman tek başına yetmediği için bir sonraki çalışma varyantına geçildi. {diagnosis}"
                );
            } else {
                state = RuleState::Escalated;
                drill_variant = (prev.drill_variant + 1) % 3;
                severity = upgrade_severity(severity);
                priority *= 1.38;
                diagnosis = format!(
                    "Öncelik yükseltildi ({}. tekrar — {prev_txt} → {curr_txt}): kalıcı hale gelmemesi için ileri seviye müdahaleye geçildi. {diagnosis}",
                    prev_triggers.len() + 1
                );
            }
        } else {
            state = RuleState::New;
            drill_variant = 0;
            if let Some(base) = rule.career_baseline {
                let spiked = if rule.higher_is_better {
                    rule.metric_current < base * 0.85
                } else {
                    rule.metric_current > base * 1.15
                };
                if spiked {
                    priority *= 1.25;
                    let base_txt = format_metric(base, &rule.metric_unit);
                    let curr_txt = format_metric(rule.metric_current, &rule.metric_unit);
                    diagnosis = format!(
                        "Kariyer ortalamana göre ({base_txt} → {curr_txt}) belirgin bir sapma görülüyor. {diagnosis}"
                    );
                }
            }
        }

        let sev_bonus = match severity {
            Severity::Critical => 18.0,
            Severity::High => 10.0,
            Severity::Medium => 4.0,
            Severity::Info => 0.0,
        };
        priority += sev_bonus;

        let (drill_title, drill_action) = &rule.drill_variants[(drill_variant as usize) % 3];

        findings.push(CoachFinding {
            rule_id: rule.rule_id.clone(),
            domain: rule.domain,
            severity,
            state,
            priority_score: priority,
            title: rule.title,
            diagnosis,
            evidence_rounds: rule.evidence_rounds,
            evidence_zone: rule.evidence_zone,
            metric_label: rule.metric_label,
            metric_current: rule.metric_current,
            metric_baseline: rule.career_baseline,
            metric_target: rule.metric_target,
            metric_unit: rule.metric_unit,
            target_tier,
            drill_variant,
            drill_title: drill_title.clone(),
            drill_action: drill_action.clone(),
            jump_target: rule.jump_target,
        });

        history_to_save.push(CoachingHistoryEntry {
            id: 0,
            rule_id: rule.rule_id,
            steam_id: steam_id.to_string(),
            match_id: record.id.clone(),
            match_timestamp: record.match_timestamp,
            severity,
            metric_value: rule.metric_current,
            state,
            drill_variant,
        });
    }

    findings.sort_by(|a, b| {
        b.priority_score
            .total_cmp(&a.priority_score)
            .then_with(|| b.severity.cmp(&a.severity))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });
    findings.truncate(12);

    let overall_verdict = build_overall_verdict(
        record,
        player,
        inferred_tier,
        target_tier,
        &baseline,
        &findings,
        &resolved_milestones,
    );

    let report = CoachReport {
        match_id: record.id.clone(),
        steam_id: steam_id.to_string(),
        map_name: record.map_name.clone(),
        inferred_tier,
        overall_verdict,
        strengths,
        findings,
        resolved_milestones,
        rule_history_count: history.len(),
        baseline,
    };

    (report, history_to_save)
}

fn build_overall_verdict(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    inferred_tier: SkillTier,
    target_tier: SkillTier,
    baseline: &LongitudinalBaseline,
    findings: &[CoachFinding],
    resolved_milestones: &[String],
) -> String {
    let (my_score, opp_score) = record.team_scores_for_start_side(player.start_team);
    let outcome_word = match record.player_win_status(&player.steam_id) {
        Some(true) => "galibiyeti",
        Some(false) => "mağlubiyeti",
        None => "beraberliği",
    };

    let career_note = if baseline.career_matches >= 3 {
        let diff = player.rating_2_1 - baseline.career_rating;
        if diff >= 0.08 {
            format!(
                " Kariyer ortalamanın ({:.2}) +{diff:.2} üzerinde oynadın.",
                baseline.career_rating
            )
        } else if diff <= -0.08 {
            format!(
                " Kariyer ortalamanın ({:.2}) {diff:.2} altında kaldın.",
                baseline.career_rating
            )
        } else {
            format!(
                " Kariyer ortalamanla ({:.2}) paralel bir maç çıkardın.",
                baseline.career_rating
            )
        }
    } else {
        String::new()
    };

    let focus_note = if let Some(top) = findings.first() {
        format!(
            " Bir sonraki kademe ({}) için birincil odak '{}': {} ({} → hedef {}).",
            target_tier.label_tr(),
            top.title,
            top.drill_title,
            format_metric(top.metric_current, &top.metric_unit),
            format_metric(top.metric_target, &top.metric_unit),
        )
    } else if !resolved_milestones.is_empty() {
        " Önceki açık hedefler kapandı; mevcut mekanik ve karar kalitesini koru.".to_string()
    } else {
        format!(
            " Belirgin bir mekanik veya taktik darboğaz saptanmadı; {} hedefini sürdür.",
            target_tier.label_tr()
        )
    };

    format!(
        "{} — {} ({}-{} {}): {} · Rating {:.2} · ADR {:.1} · KAST %{:.1} ({}).{career_note}{focus_note}",
        player.name,
        record.display_map(),
        my_score,
        opp_score,
        outcome_word,
        player.role.label_tr(),
        player.rating_2_1,
        player.adr,
        player.kast_pct,
        inferred_tier.label_tr(),
    )
}

pub fn evaluate_match(
    record: &MatchRecord,
    steam_id: &str,
    snapshots: &[ProgressSnapshot],
    history: &[CoachingHistoryEntry],
) -> CoachReport {
    evaluate_match_internal(record, steam_id, snapshots, history).0
}

pub fn evaluate_match_and_persist(
    db: &Database,
    record: &MatchRecord,
    steam_id: &str,
) -> DbResult<CoachReport> {
    let snapshots = db.load_snapshots(steam_id, 60)?;
    let history = db.load_rule_history(steam_id, None, 250)?;
    let (report, entries) = evaluate_match_internal(record, steam_id, &snapshots, &history);
    db.save_coaching_entries(&entries)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AimMechanics, WeaponClass, WeaponClassMovement};

    fn make_cs_match(id: &str, ts: i64, steam_id: &str, cs_pct: f32) -> MatchRecord {
        let player = PlayerMatchStats {
            steam_id: steam_id.to_string(),
            name: "TestOyuncu".to_string(),
            start_team: crate::model::TeamSide::CT,
            rounds_played: 24,
            kills: 18,
            deaths: 16,
            adr: 78.0,
            kast_pct: 69.0,
            rating_2_1: 0.99,
            aim: AimMechanics {
                total_shots: 90,
                counter_strafe_pct: cs_pct,
                weapon_class_movement: vec![WeaponClassMovement {
                    class: WeaponClass::Rifle,
                    shots: 60,
                    stable_shots: ((60.0 * cs_pct) / 100.0) as u32,
                    moving_shots: 60 - ((60.0 * cs_pct) / 100.0) as u32,
                    counter_strafe_pct: cs_pct,
                    moving_shot_pct: 100.0 - cs_pct,
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        MatchRecord {
            id: id.to_string(),
            map_name: "de_mirage".to_string(),
            match_timestamp: ts,
            ct_score: 13,
            t_score: 11,
            players: vec![player],
            ..Default::default()
        }
    }

    #[test]
    fn anti_repetition_transitions_new_chronic_escalated_with_distinct_drills() {
        let db = Database::open_in_memory().expect("db");
        let sid = "76561198000000099";

        let m1 = make_cs_match("m1", 1000, sid, 64.0);
        let m2 = make_cs_match("m2", 2000, sid, 64.5);
        let m3 = make_cs_match("m3", 3000, sid, 63.8);

        db.save_match(&m1).unwrap();
        let r1 = evaluate_match_and_persist(&db, &m1, sid).unwrap();
        let f1 = r1
            .findings
            .iter()
            .find(|f| f.rule_id == "aim.counter_strafe_rifle")
            .expect("m1 trigger");
        assert_eq!(f1.state, RuleState::New);
        assert_eq!(f1.drill_variant, 0);

        db.save_match(&m2).unwrap();
        let r2 = evaluate_match_and_persist(&db, &m2, sid).unwrap();
        let f2 = r2
            .findings
            .iter()
            .find(|f| f.rule_id == "aim.counter_strafe_rifle")
            .expect("m2 trigger");
        assert_eq!(f2.state, RuleState::Chronic);
        assert_eq!(f2.drill_variant, 1);
        assert_ne!(f1.drill_title, f2.drill_title);
        assert_ne!(f1.drill_action, f2.drill_action);

        db.save_match(&m3).unwrap();
        let r3 = evaluate_match_and_persist(&db, &m3, sid).unwrap();
        let f3 = r3
            .findings
            .iter()
            .find(|f| f.rule_id == "aim.counter_strafe_rifle")
            .expect("m3 trigger");
        assert_eq!(f3.state, RuleState::Escalated);
        assert_eq!(f3.drill_variant, 2);
        assert_ne!(f2.drill_title, f3.drill_title);
        assert_ne!(f1.drill_title, f3.drill_title);
    }

    #[test]
    fn longitudinal_improving_then_two_clean_passes_resolve_milestone() {
        let db = Database::open_in_memory().expect("db");
        let sid = "76561198000000088";

        // Match 1: 71.2% < 84% target -> New
        let m1 = make_cs_match("r1", 1000, sid, 71.2);
        db.save_match(&m1).unwrap();
        let r1 = evaluate_match_and_persist(&db, &m1, sid).unwrap();
        let f1 = r1
            .findings
            .iter()
            .find(|f| f.rule_id == "aim.counter_strafe_rifle")
            .unwrap();
        assert_eq!(f1.state, RuleState::New);

        // Match 2: 78.4% -> moved >10% toward 84% target -> Improving with exact progress citation
        let m2 = make_cs_match("r2", 2000, sid, 78.4);
        db.save_match(&m2).unwrap();
        let r2 = evaluate_match_and_persist(&db, &m2, sid).unwrap();
        let f2 = r2
            .findings
            .iter()
            .find(|f| f.rule_id == "aim.counter_strafe_rifle")
            .unwrap();
        assert_eq!(f2.state, RuleState::Improving);
        assert!(
            f2.diagnosis.contains("%71.2 → %78.4"),
            "diagnosis was: {}",
            f2.diagnosis
        );

        // Match 3: 86.0% >= 84% -> 1st clean pass (Cooldown)
        let m3 = make_cs_match("r3", 3000, sid, 86.0);
        db.save_match(&m3).unwrap();
        let r3 = evaluate_match_and_persist(&db, &m3, sid).unwrap();
        assert!(
            !r3.findings.iter().any(|f| f.rule_id == "aim.counter_strafe_rifle"),
            "should not trigger when target hit"
        );
        assert!(r3.resolved_milestones.is_empty());

        // Match 4: 87.5% >= 84% -> 2nd consecutive clean pass -> Resolved!
        let m4 = make_cs_match("r4", 4000, sid, 87.5);
        db.save_match(&m4).unwrap();
        let r4 = evaluate_match_and_persist(&db, &m4, sid).unwrap();
        assert!(
            r4.resolved_milestones
                .iter()
                .any(|m| m.contains("Tüfek counter-strafe")),
            "expected resolved milestone, got: {:?}",
            r4.resolved_milestones
        );
    }

    #[test]
    fn mr12_halftime_baseline_deltas_and_tier_scaling() {
        let sid = "pro_p";
        let mut snaps = Vec::new();
        // 10 snapshots: prev5 (ts 1..=5) lower rating 0.88, last5 (ts 6..=10) higher rating 1.28
        for i in 1..=10 {
            let rating = if i <= 5 { 0.88 } else { 1.28 };
            let cs = if i <= 5 { 70.0 } else { 88.0 };
            snaps.push(ProgressSnapshot {
                match_id: format!("m_{i}"),
                steam_id: sid.to_string(),
                map_name: if i % 2 == 0 {
                    "de_dust2".to_string()
                } else {
                    "de_ancient".to_string()
                },
                match_timestamp: i * 1000,
                won: Some(i > 5),
                rating_2_1: rating,
                kast_pct: if i <= 5 { 64.0 } else { 78.0 },
                adr: if i <= 5 { 68.0 } else { 92.0 },
                counter_strafe_pct: cs,
                median_ttd_ms: 310.0,
                ..Default::default()
            });
        }

        let mut match_rec = make_cs_match("m_curr", 11_000, sid, 80.0);
        match_rec.map_name = "de_dust2".to_string();
        match_rec.players[0].rating_2_1 = 1.26;
        match_rec.players[0].kast_pct = 79.0;
        match_rec.players[0].adr = 91.0;
        // MR12 rounds with halftime swap
        for r in 1..=24u8 {
            match_rec.rounds.push(crate::model::RoundSummary {
                round: r,
                winner: if r <= 13 {
                    crate::model::TeamSide::CT
                } else {
                    crate::model::TeamSide::T
                },
                swapped_sides: r > 12,
                ..Default::default()
            });
        }

        let report = evaluate_match(&match_rec, sid, &snaps, &[]);
        assert_eq!(report.baseline.career_matches, 10);
        assert!((report.baseline.last5_rating - 1.28).abs() < 0.01);
        assert!((report.baseline.prev5_rating - 0.88).abs() < 0.01);
        assert_eq!(report.baseline.map_matches, 5);
        assert!(report.baseline.map_win_rate.is_some());
        assert!(report.inferred_tier >= SkillTier::Advanced);

        // Verify counter-strafe finding uses higher target tier (>= 84%)
        let f = report
            .findings
            .iter()
            .find(|f| f.rule_id == "aim.counter_strafe_rifle")
            .expect("should flag 80% cs for Advanced/ProTarget player");
        assert!(f.metric_target >= 84.0);
        assert!(report.overall_verdict.contains("galibiyeti") || report.overall_verdict.contains("mağlubiyeti"));

        // Verify idempotent re-evaluation doesn't double-count history
        let db = Database::open_in_memory().unwrap();
        db.save_match(&match_rec).unwrap();
        let first = evaluate_match_and_persist(&db, &match_rec, sid).unwrap();
        let second = evaluate_match_and_persist(&db, &match_rec, sid).unwrap();
        assert_eq!(first.findings[0].state, second.findings[0].state);
        assert_eq!(first.findings[0].drill_variant, second.findings[0].drill_variant);
    }
}
