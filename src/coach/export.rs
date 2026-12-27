use crate::coach::longitudinal::format_metric;
use crate::coach::maps_playbook::get_map_playbook;
use crate::model::{CoachReport, MatchRecord, PlayerMatchStats, ProgressSnapshot};
use std::fmt::Write;

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn export_report_markdown(
    record: &MatchRecord,
    player: &PlayerMatchStats,
    report: &CoachReport,
) -> String {
    let mut out = String::with_capacity(4096);
    let (my_score, opp_score) = record.team_scores_for_start_side(player.start_team);
    let result_label = match record.player_win_status(&player.steam_id) {
        Some(true) => "Galibiyet",
        Some(false) => "Mağlubiyet",
        None => "Berabere",
    };

    let _ = writeln!(
        out,
        "# TRACER Maç Koçluk Raporu — {} ({})",
        record.display_map(),
        player.name
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- **Skor:** {my_score} – {opp_score} ({result_label})"
    );
    let _ = writeln!(out, "- **Rol:** {}", player.role.label_tr());
    let _ = writeln!(
        out,
        "- **Çıkarılan Seviye:** {}",
        report.inferred_tier.label_tr()
    );
    let _ = writeln!(out, "- **Maç ID:** `{}`", record.id);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Genel Değerlendirme");
    let _ = writeln!(out, "{}", report.overall_verdict);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Temel İstatistikler");
    let _ = writeln!(out, "| Metrik | Değer |");
    let _ = writeln!(out, "| --- | --- |");
    let _ = writeln!(out, "| Rating 2.1 | {:.2} |", player.rating_2_1);
    let _ = writeln!(
        out,
        "| K / D / A | {} / {} / {} ({:.2} K/D) |",
        player.kills,
        player.deaths,
        player.assists,
        player.kd_ratio()
    );
    let _ = writeln!(out, "| ADR | {:.1} |", player.adr);
    let _ = writeln!(out, "| KAST | %{:.1} |", player.kast_pct);
    let _ = writeln!(out, "| Headshot | %{:.1} |", player.hs_pct);
    let _ = writeln!(
        out,
        "| Counter-Strafe | %{:.1} |",
        player.aim.counter_strafe_pct
    );
    let _ = writeln!(out, "| Medyan TTD | {:.0} ms |", player.aim.median_ttd_ms);
    let _ = writeln!(
        out,
        "| Opening K/D | {} / {} (%{:.1}) |",
        player.opening_kills, player.opening_deaths, player.opening_win_pct
    );
    let _ = writeln!(
        out,
        "| Trade Kill | {} (%{:.1}) |",
        player.trade_kills, player.trade_kill_pct
    );
    let _ = writeln!(
        out,
        "| Utility Hasarı / Round | {:.1} |",
        player.utility.utility_damage_per_round
    );
    let _ = writeln!(out);

    if report.baseline.career_matches > 0 {
        let b = &report.baseline;
        let _ = writeln!(
            out,
            "## Uzun Vadeli Kıyas ({} Maç)",
            b.career_matches
        );
        let _ = writeln!(
            out,
            "- **Son 5 Maç Ort. Rating:** {:.2} (Kariyer: {:.2})",
            b.last5_rating, b.career_rating
        );
        if b.career_matches > 5 {
            let _ = writeln!(
                out,
                "- **Önceki 5 Maça Göre Delta:** {:+.2} Rating · {:+.1} ADR · {:+.1}% KAST",
                b.last5_rating - b.prev5_rating,
                b.last5_adr - b.prev5_adr,
                b.last5_kast - b.prev5_kast
            );
        }
        if let Some(mr) = b.map_rating {
            let wr = b
                .map_win_rate
                .map(|w| format!(" · %{w:.1} galibiyet"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- **{} Geçmişi ({} maç):** {:.2} ort. rating{wr}",
                record.display_map(),
                b.map_matches,
                mr
            );
        }
        let _ = writeln!(out);
    }

    if !report.strengths.is_empty() {
        let _ = writeln!(out, "## Güçlü Yönler");
        for s in &report.strengths {
            let _ = writeln!(out, "- {s}");
        }
        let _ = writeln!(out);
    }

    if !report.resolved_milestones.is_empty() {
        let _ = writeln!(out, "## Kapanan Hedefler (Başarılar)");
        for m in &report.resolved_milestones {
            let _ = writeln!(out, "- {m}");
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Öncelikli Koçluk Bulguları");
    if report.findings.is_empty() {
        let _ = writeln!(out, "Bu maç için ek darboğaz tespit edilmedi.");
    } else {
        for (idx, f) in report.findings.iter().enumerate() {
            let _ = writeln!(
                out,
                "### {}. [{} · {}] {}",
                idx + 1,
                f.severity.label_tr(),
                f.state.label_tr(),
                f.title
            );
            let _ = writeln!(out, "- **Alan:** {}", f.domain.label_tr());
            let base_str = f
                .metric_baseline
                .map(|b| format!(" · Kariyer: {}", format_metric(b, &f.metric_unit)))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- **Ölçüm:** {} = {} (Hedef [{}]: {}{})",
                f.metric_label,
                format_metric(f.metric_current, &f.metric_unit),
                f.target_tier.label_tr(),
                format_metric(f.metric_target, &f.metric_unit),
                base_str
            );
            if !f.evidence_rounds.is_empty() || f.evidence_zone.is_some() {
                let rounds_txt = if f.evidence_rounds.is_empty() {
                    "-".to_string()
                } else {
                    f.evidence_rounds
                        .iter()
                        .map(|r| format!("R{r}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let zone_txt = f.evidence_zone.as_deref().unwrap_or("-");
                let _ = writeln!(
                    out,
                    "- **Kanıt:** Roundlar: {rounds_txt} · Bölge: {zone_txt}"
                );
            }
            let _ = writeln!(out, "- **Teşhis:** {}", f.diagnosis);
            let _ = writeln!(
                out,
                "- **Antrenman (Varyant {} — {}):** {}",
                f.drill_variant + 1,
                f.drill_title,
                f.drill_action
            );
            let _ = writeln!(out);
        }
    }

    if let Some(playbook) = get_map_playbook(&record.map_name) {
        let _ = writeln!(
            out,
            "## {} Taktik Referansı",
            playbook.display_name
        );
        let _ = writeln!(out, "### Kritik Zamanlamalar");
        for (zone, timing) in playbook.timings {
            let _ = writeln!(out, "- **{zone}:** {timing}");
        }
        let _ = writeln!(out, "### CT Kazanma Koşulları");
        for item in playbook.ct_win_conditions {
            let _ = writeln!(out, "- {item}");
        }
        let _ = writeln!(out, "### T Kazanma Koşulları");
        for item in playbook.t_win_conditions {
            let _ = writeln!(out, "- {item}");
        }
    }

    out
}

pub fn export_progression_csv(snapshots: &[ProgressSnapshot]) -> String {
    let mut ordered = snapshots.to_vec();
    ordered.sort_by(|a, b| {
        a.match_timestamp
            .cmp(&b.match_timestamp)
            .then_with(|| a.match_id.cmp(&b.match_id))
    });

    let mut out = String::with_capacity(ordered.len() * 140 + 256);
    out.push_str(
        "match_id,timestamp,map,won,role,rating_2_1,kast_pct,adr,kd_ratio,hs_pct,counter_strafe_pct,median_ttd_ms,head_error_deg,trade_kill_pct,untraded_solo_pct,opening_win_pct,util_dmg_per_round,enemy_blind_per_flash,unused_util_on_death,early_spray_acc_pct,late_spray_acc_pct,ct_rating,t_rating\n",
    );

    for s in ordered {
        let won_str = match s.won {
            Some(true) => "W",
            Some(false) => "L",
            None => "T",
        };
        let _ = writeln!(
            out,
            "{},{},{},{},{},{:.3},{:.1},{:.1},{:.2},{:.1},{:.1},{:.1},{:.2},{:.1},{:.1},{:.1},{:.1},{:.2},{:.0},{:.1},{:.1},{:.2},{:.2}",
            csv_escape(&s.match_id),
            s.match_timestamp,
            csv_escape(&s.map_name),
            won_str,
            csv_escape(s.role.label_tr()),
            s.rating_2_1,
            s.kast_pct,
            s.adr,
            s.kd_ratio,
            s.hs_pct,
            s.counter_strafe_pct,
            s.median_ttd_ms,
            s.head_error_deg,
            s.trade_kill_pct,
            s.untraded_solo_pct,
            s.opening_win_pct,
            s.util_dmg_per_round,
            s.enemy_blind_per_flash,
            s.unused_util_on_death,
            s.early_spray_acc_pct,
            s.late_spray_acc_pct,
            s.ct_rating,
            s.t_rating,
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::longitudinal::evaluate_match;
    use crate::model::{PlayerRole, TeamSide};

    #[test]
    fn exports_markdown_and_csv_cleanly() {
        let player = PlayerMatchStats {
            steam_id: "s1".to_string(),
            name: "Kaptan".to_string(),
            start_team: TeamSide::CT,
            rounds_played: 24,
            kills: 20,
            deaths: 16,
            adr: 85.0,
            kast_pct: 74.0,
            rating_2_1: 1.15,
            role: PlayerRole::Entry,
            ..Default::default()
        };
        let record = MatchRecord {
            id: "match_1".to_string(),
            map_name: "de_mirage".to_string(),
            match_timestamp: 1_700_000_000,
            ct_score: 13,
            t_score: 11,
            players: vec![player.clone()],
            ..Default::default()
        };
        let report = evaluate_match(&record, "s1", &[], &[]);
        let md = export_report_markdown(&record, &player, &report);
        assert!(md.contains("TRACER Maç Koçluk Raporu"));
        assert!(md.contains("Mirage"));
        assert!(md.contains("Taktik Referansı"));

        let snap = ProgressSnapshot {
            match_id: "match_1".to_string(),
            steam_id: "s1".to_string(),
            map_name: "de_mirage".to_string(),
            match_timestamp: 1_700_000_000,
            won: Some(true),
            rating_2_1: 1.15,
            kast_pct: 74.0,
            adr: 85.0,
            role: PlayerRole::Entry,
            ..Default::default()
        };
        let csv = export_progression_csv(&[snap]);
        assert!(csv.starts_with("match_id,timestamp,map,"));
        assert!(csv.contains("match_1,1700000000,de_mirage,W,Entry,1.150"));
    }
}
