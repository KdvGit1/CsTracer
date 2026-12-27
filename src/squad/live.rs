use crate::model::{SquadReport, SquadStrat};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveStratSuggestion {
    pub strat: SquadStrat,
    pub confidence: f32,
    pub reason: String,
    pub economy_note: String,
    pub cooldown_skipped: Vec<String>,
}

fn lane_bucket(lane: &str) -> &'static str {
    let lower = lane.to_ascii_lowercase();
    if lower.contains("a ") || lower.ends_with('a') || lower.contains("/ a") {
        "A"
    } else if lower.contains("b ") || lower.ends_with('b') || lower.contains("/ b") {
        "B"
    } else if lower.contains("mid") {
        "mid"
    } else {
        "other"
    }
}

pub fn rank_strats_for_round(
    report: &SquadReport,
    round: u16,
    ct_score: u16,
    t_score: u16,
    consecutive_losses: u8,
    feedback_log: &[(u16, String, bool)],
) -> Vec<LiveStratSuggestion> {
    if report.strats.is_empty() {
        return Vec::new();
    }

    let mut ordered_log: Vec<(usize, u16, &str, bool)> = feedback_log
        .iter()
        .enumerate()
        .map(|(idx, (r, id, worked))| (idx, *r, id.as_str(), *worked))
        .collect();
    ordered_log.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

    let last_entry = ordered_log.last().copied();
    let last_lane = last_entry.and_then(|(_, _, sid, _)| {
        report
            .strats
            .iter()
            .find(|s| s.id == sid)
            .map(|s| lane_bucket(&s.lane))
    });

    let mut live_stats: HashMap<&str, (u32, u32)> = HashMap::new();
    for &(_, _, sid, worked) in &ordered_log {
        let e = live_stats.entry(sid).or_insert((0, 0));
        e.0 += 1;
        if worked {
            e.1 += 1;
        }
    }

    let recent_window = ordered_log
        .iter()
        .rev()
        .take(4)
        .copied()
        .collect::<Vec<_>>();
    let recent_three_lanes: Vec<&'static str> = ordered_log
        .iter()
        .rev()
        .take(3)
        .filter_map(|&(_, _, sid, _)| {
            report
                .strats
                .iter()
                .find(|s| s.id == sid)
                .map(|s| lane_bucket(&s.lane))
        })
        .collect();

    let mut cooldown_skipped = Vec::new();
    let mut scored: Vec<(f32, SquadStrat, String)> = Vec::with_capacity(report.strats.len());

    for (idx, strat) in report.strats.iter().enumerate() {
        let (live_used, live_worked) = live_stats.get(strat.id.as_str()).copied().unwrap_or((0, 0));
        let total_used = strat.times_used + live_used;
        let total_worked = strat.times_worked + live_worked;
        let bayes_wr = ((total_worked as f32 + 2.0) / (total_used as f32 + 4.0)) * 100.0;

        let mut score = bayes_wr - (idx as f32 * 2.0);
        let mut reasons: Vec<String> = Vec::new();

        // Check recent failures on this strat (anti-repeat failed strat cooldown)
        let recent_fails_for_strat: Vec<u16> = recent_window
            .iter()
            .filter(|&&(_, _, sid, worked)| sid == strat.id && !worked)
            .map(|&(_, r, _, _)| r)
            .collect();

        let last_failed_this = last_entry
            .map(|(_, _, sid, worked)| sid == strat.id && !worked)
            .unwrap_or(false);
        let failed_within_2 = recent_fails_for_strat
            .iter()
            .any(|&r| round.saturating_sub(r) <= 2);

        if recent_fails_for_strat.len() >= 2 {
            score -= 135.0;
            cooldown_skipped.push(strat.label.clone());
        } else if last_failed_this || failed_within_2 {
            score -= 90.0;
            cooldown_skipped.push(strat.label.clone());
        } else if let Some((_, _, last_sid, _)) = last_entry {
            if last_sid == strat.id && report.strats.len() > 1 {
                score -= 24.0;
            }
        }

        // Site/lane alternation after a failed round
        let this_lane = lane_bucket(&strat.lane);
        if let (Some((_, _, _, false)), Some(prev_lane)) = (last_entry, last_lane) {
            if prev_lane != "other" && this_lane != "other" && this_lane != prev_lane {
                score += 20.0;
                reasons.push(format!(
                    "Önceki turda {} tarafı kapandığı için {} yönüne geçiş avantajlı",
                    prev_lane, strat.lane
                ));
            }
        }

        // Avoid repeating the same site 3 rounds in a row
        if recent_three_lanes.len() == 3
            && this_lane != "other"
            && recent_three_lanes.iter().all(|&l| l == this_lane)
        {
            score -= 18.0;
        }

        // Tempo adaptation during loss streaks or big leads
        let id_lower = strat.id.to_ascii_lowercase();
        if consecutive_losses >= 2 {
            if id_lower.contains("contact") || id_lower.contains("split") || id_lower.contains("pop") {
                score += 10.0;
                reasons.push("Kayıp serisini kırmak için tempo/split değişimi öneriliyor".to_string());
            }
        } else if t_score >= ct_score.saturating_add(3) && id_lower.contains("exec") {
            score += 8.0;
        }

        if total_used > 0 {
            let real_wr = total_worked as f32 * 100.0 / total_used as f32;
            reasons.push(format!(
                "Geçmiş başarı %{real_wr:.0} ({total_worked}/{total_used})"
            ));
        } else {
            reasons.push("Harita veri kümelerine göre yüksek uyum".to_string());
        }

        scored.push((score, strat.clone(), reasons.join(" · ")));
    }

    scored.sort_by(|a, b| b.0.total_cmp(&a.0));

    let economy_note = if round == 1 || round == 13 {
        "Tabanca turu (MR12): yakın takas mesafesi ve tek hedefe birlikte çıkış kur.".to_string()
    } else if round == 12 || round == 24 {
        "Yarı sonu / kritik round: elde kalan tüm utility'yi saklamadan harca.".to_string()
    } else if consecutive_losses >= 2 {
        format!(
            "{consecutive_losses} turluk kayıp serisi: tam buy/force senkronunu bozmadan zayıf rotaya yüklen."
        )
    } else {
        "İlk açılış teması sonrası hızlı karar al; son 25 saniyeye sıkışma.".to_string()
    };

    scored
        .into_iter()
        .map(|(score, strat, reason)| LiveStratSuggestion {
            strat,
            confidence: score.clamp(25.0, 96.0),
            reason,
            economy_note: economy_note.clone(),
            cooldown_skipped: cooldown_skipped.clone(),
        })
        .collect()
}

pub fn suggest_next_strat(
    report: &SquadReport,
    round: u16,
    ct_score: u16,
    t_score: u16,
    consecutive_losses: u8,
    feedback_log: &[(u16, String, bool)],
) -> Option<LiveStratSuggestion> {
    rank_strats_for_round(
        report,
        round,
        ct_score,
        t_score,
        consecutive_losses,
        feedback_log,
    )
    .into_iter()
    .next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_strat_avoids_repeating_failed_strat_and_rotates_site() {
        let report = SquadReport {
            id: "sq1".to_string(),
            name: "Mirage Ekibi".to_string(),
            map_name: "mirage".to_string(),
            strats: vec![
                SquadStrat {
                    id: "a_exec".to_string(),
                    map_name: "mirage".to_string(),
                    label: "A utility execute".to_string(),
                    lane: "A Ramp / Palace".to_string(),
                    times_used: 4,
                    times_worked: 3,
                    ..Default::default()
                },
                SquadStrat {
                    id: "mid_b".to_string(),
                    map_name: "mirage".to_string(),
                    label: "Mid kontrolü → B split".to_string(),
                    lane: "Mid / Short".to_string(),
                    times_used: 2,
                    times_worked: 1,
                    ..Default::default()
                },
                SquadStrat {
                    id: "contact_b".to_string(),
                    map_name: "mirage".to_string(),
                    label: "Sessiz Apartments B".to_string(),
                    lane: "B Apartments".to_string(),
                    times_used: 2,
                    times_worked: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        // Round 5: a_exec failed in Round 4
        let log = vec![(4u16, "a_exec".to_string(), false)];
        let next = suggest_next_strat(&report, 5, 3, 1, 2, &log).expect("suggestion");
        assert_ne!(next.strat.id, "a_exec");
        assert!(next
            .cooldown_skipped
            .iter()
            .any(|s| s.contains("A utility execute")));
        // Should rotate to B/Mid lane
        assert!(next.strat.id == "contact_b" || next.strat.id == "mid_b");
    }
}
