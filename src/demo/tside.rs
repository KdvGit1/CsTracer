use crate::demo::radar_data::{is_spawn_or_unknown_zone, site_of_zone, zone_lane};
use crate::model::{
    KillEvent, PlayerMatchStats, RoundPath, RoundSummary, RuleStatus, TSideRuleScore, TeamSide,
    UtilityEvent,
};
use std::collections::{BTreeMap, BTreeSet};

const ROUND_SECONDS: f32 = 115.0;
const EARLY_DEATH_SECONDS: f32 = 15.0;
const LATE_HIT_SECONDS_LEFT: f32 = 25.0;
const ISOLATED_DISTANCE_UNITS: f32 = 900.0;
const MIN_T_ROUNDS_FOR_VERDICT: usize = 4;

fn path_pos_at_time<'a>(
    path: &'a RoundPath,
    target_sec: f32,
    tolerance_sec: f32,
) -> Option<&'a crate::model::PathPoint> {
    let mut best: Option<&crate::model::PathPoint> = None;
    let mut best_diff = f32::INFINITY;
    for pt in &path.points {
        let diff = (pt.time_sec - target_sec).abs();
        if diff <= tolerance_sec && diff < best_diff {
            best_diff = diff;
            best = Some(pt);
        }
    }
    best
}

fn score_by_range(val: f32, good: f32, bad: f32, higher_is_better: bool) -> (f32, RuleStatus) {
    if higher_is_better {
        let status = if val >= good {
            RuleStatus::Pass
        } else if val < bad {
            RuleStatus::Fail
        } else {
            RuleStatus::Warn
        };
        let span = (good - bad).abs().max(1e-4);
        let raw = if val >= good {
            80.0 + ((val - good) / span).min(1.0) * 20.0
        } else if val >= bad {
            50.0 + ((val - bad) / span) * 30.0
        } else {
            ((val / bad.max(1e-4)) * 45.0).clamp(10.0, 49.0)
        };
        (raw.clamp(0.0, 100.0), status)
    } else {
        let status = if val <= good {
            RuleStatus::Pass
        } else if val > bad {
            RuleStatus::Fail
        } else {
            RuleStatus::Warn
        };
        let span = (bad - good).abs().max(1e-4);
        let raw = if val <= good {
            80.0 + ((good - val) / (good.max(1.0))).min(1.0) * 20.0
        } else if val <= bad {
            50.0 + ((bad - val) / span) * 30.0
        } else {
            (45.0 - ((val - bad) / span).min(1.0) * 35.0).clamp(10.0, 49.0)
        };
        (raw.clamp(0.0, 100.0), status)
    }
}

/// Evaluates TRACER's 10-rule T-Side discipline scorecard for each player.
pub fn compute_t_side_rules(
    map_name: &str,
    rounds: &[RoundSummary],
    kills: &[KillEvent],
    utility_events: &[UtilityEvent],
    players: &[PlayerMatchStats],
    player_paths_by_round: &BTreeMap<String, BTreeMap<u8, RoundPath>>,
) -> BTreeMap<String, Vec<TSideRuleScore>> {
    // Precompute round-level T-side timeline facts once for all players.
    struct RoundTSnapshot<'a> {
        round: &'a RoundSummary,
        t_players: Vec<String>,
        hit_site: Option<&'static str>,
        hit_sec: Option<f32>,
        team_zones_at_20: usize,
        spread_lanes_at_20: usize,
        is_rush: bool,
        fake_before_hit: bool,
        t_first_kill: Option<TeamSide>,
    }

    let mut round_facts: Vec<RoundTSnapshot<'_>> = Vec::with_capacity(rounds.len());
    for r in rounds {
        let t_players: Vec<String> = r
            .player_round_money
            .iter()
            .filter_map(|(sid, e)| {
                if e.side == TeamSide::T {
                    Some(sid.clone())
                } else {
                    None
                }
            })
            .collect();
        if t_players.is_empty() {
            continue;
        }

        // Earliest time any T player entered a bombsite
        let mut hit_site: Option<&'static str> = None;
        let mut hit_sec: Option<f32> = None;
        for sid in &t_players {
            if let Some(path) = player_paths_by_round.get(sid).and_then(|m| m.get(&r.round)) {
                for pt in &path.points {
                    if let Some(site) = site_of_zone(&pt.zone) {
                        if hit_sec.is_none_or(|prev| pt.time_sec < prev) {
                            hit_sec = Some(pt.time_sec);
                            hit_site = Some(site);
                        }
                        break;
                    }
                }
            }
        }
        // Fallback to bomb plant time/site if paths missed the entry tick
        if hit_sec.is_none() && r.bomb_planted {
            hit_sec = r.bomb_plant_time_sec;
            hit_site = r
                .bomb_site
                .as_deref()
                .and_then(|s| match s {
                    "A" => Some("A"),
                    "B" => Some("B"),
                    _ => None,
                });
        }

        let mut zones_20 = BTreeSet::new();
        let mut lanes_20 = BTreeSet::new();
        let mut snapshot_12_lanes = BTreeSet::new();
        for sid in &t_players {
            if let Some(path) = player_paths_by_round.get(sid).and_then(|m| m.get(&r.round)) {
                if let Some(pt20) = path_pos_at_time(path, 20.0, 4.0) {
                    let dead_before_20 = kills.iter().any(|k| {
                        k.round == r.round && k.victim_steam_id == *sid && k.time_sec < 20.0
                    });
                    if !dead_before_20 {
                        if !is_spawn_or_unknown_zone(&pt20.zone) {
                            zones_20.insert(pt20.zone.clone());
                        }
                        if let Some(lane) = zone_lane(map_name, &pt20.zone) {
                            if matches!(lane, "A" | "B" | "mid") {
                                lanes_20.insert(lane);
                            }
                        }
                    }
                }
                if let Some(pt12) = path_pos_at_time(path, 12.0, 4.0) {
                    if let Some(lane) = zone_lane(map_name, &pt12.zone) {
                        if matches!(lane, "A" | "B" | "mid") {
                            snapshot_12_lanes.insert(lane);
                        }
                    }
                }
            }
        }

        let is_rush = hit_sec.is_some_and(|s| s < 20.0);

        let mut fake_before_hit = false;
        if let (Some(site), Some(hs)) = (hit_site, hit_sec) {
            let other_site = if site == "A" { "B" } else { "A" };
            // Check early T presence on opposite lane before hit_sec
            for sid in &t_players {
                if let Some(path) = player_paths_by_round.get(sid).and_then(|m| m.get(&r.round)) {
                    for pt in &path.points {
                        if pt.time_sec >= hs {
                            break;
                        }
                        if zone_lane(map_name, &pt.zone) == Some(other_site) {
                            fake_before_hit = true;
                            break;
                        }
                    }
                }
                if fake_before_hit {
                    break;
                }
            }
            if !fake_before_hit {
                fake_before_hit = kills.iter().any(|k| {
                    k.round == r.round
                        && k.time_sec < hs
                        && ((k.attacker_side == TeamSide::T
                            && zone_lane(map_name, &k.victim_zone) == Some(other_site))
                            || (k.victim_side == TeamSide::T
                                && zone_lane(map_name, &k.victim_zone) == Some(other_site)))
                });
            }
        }

        let t_first_kill = if r.opening_side != TeamSide::Unknown {
            Some(r.opening_side)
        } else {
            None
        };

        round_facts.push(RoundTSnapshot {
            round: r,
            t_players,
            hit_site,
            hit_sec,
            team_zones_at_20: zones_20.len(),
            spread_lanes_at_20: lanes_20.len(),
            is_rush,
            fake_before_hit,
            t_first_kill,
        });
    }

    let mut result = BTreeMap::new();

    for p in players {
        let sid = &p.steam_id;
        let my_t_rounds: Vec<&RoundTSnapshot<'_>> = round_facts
            .iter()
            .filter(|rf| rf.t_players.iter().any(|id| id == sid))
            .collect();

        let t_count = my_t_rounds.len();
        let enough = t_count >= MIN_T_ROUNDS_FOR_VERDICT;

        // 1. space ("Alan al")
        let mut team_zones_sum = 0usize;
        let mut team_zones_n = 0usize;
        let mut opening_rounds = 0usize;
        let mut opening_won = 0usize;
        let mut low_space_rounds = Vec::new();
        for rf in &my_t_rounds {
            team_zones_sum += rf.team_zones_at_20;
            team_zones_n += 1;
            if rf.team_zones_at_20 < 2 {
                low_space_rounds.push(rf.round.round);
            }
            if let Some(side) = rf.t_first_kill {
                opening_rounds += 1;
                if side == TeamSide::T {
                    opening_won += 1;
                }
            }
        }
        let avg_zones = if team_zones_n > 0 {
            team_zones_sum as f32 / team_zones_n as f32
        } else {
            0.0
        };
        let (space_score, space_status) = if !enough {
            (50.0, RuleStatus::Warn)
        } else {
            score_by_range(avg_zones, 3.0, 2.0, true)
        };
        let opening_pct = if opening_rounds > 0 {
            (opening_won as f32 * 100.0 / opening_rounds as f32).round() as i32
        } else {
            0
        };
        let space_card = TSideRuleScore {
            id: "space".to_string(),
            title: "Alan al".to_string(),
            score: space_score,
            status: space_status,
            metric_text: if team_zones_n > 0 {
                format!("{:.1} bölge", avg_zones)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "{t_count} T roundunda 20. saniyede ortalama {avg_zones:.1} farklı bölge tutuldu (ilk kill %{opening_pct} T). İlk 20 saniyede en az üç farklı harita bölgesine baskı kur."
            ),
            evidence_rounds: low_space_rounds.into_iter().take(6).collect(),
        };

        // 2. early ("Erken ölme")
        let mut early_deaths = 0usize;
        let mut early_untraded = 0usize;
        let mut early_rounds = Vec::new();
        for rf in &my_t_rounds {
            if let Some(d) = kills.iter().find(|k| {
                k.round == rf.round.round
                    && k.victim_steam_id == *sid
                    && k.attacker_side == TeamSide::CT
                    && k.time_sec <= EARLY_DEATH_SECONDS
            }) {
                early_deaths += 1;
                if !d.is_traded_death {
                    early_untraded += 1;
                }
                early_rounds.push(rf.round.round);
            }
        }
        let early_rate = if t_count > 0 {
            early_deaths as f32 * 100.0 / t_count as f32
        } else {
            0.0
        };
        let (early_score, early_status) = if !enough {
            (50.0, RuleStatus::Warn)
        } else {
            score_by_range(early_rate, 8.0, 15.0, false)
        };
        let early_card = TSideRuleScore {
            id: "early".to_string(),
            title: "Erken ölme".to_string(),
            score: early_score,
            status: early_status,
            metric_text: if t_count > 0 {
                format!("%{:.0} ({early_deaths}/{t_count})", early_rate)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "İlk 15 saniyede {early_deaths} erken T ölümü ({early_untraded} takassız). Round başında utility veya takas partneri olmadan kuru peek atma."
            ),
            evidence_rounds: early_rounds,
        };

        // 3. default ("Default oyna")
        let mut spread_cnt = 0usize;
        let mut stack_cnt = 0usize;
        let mut rush_cnt = 0usize;
        let mut stack_rounds = Vec::new();
        for rf in &my_t_rounds {
            if rf.is_rush {
                rush_cnt += 1;
            } else if rf.spread_lanes_at_20 >= 2 {
                spread_cnt += 1;
            } else {
                stack_cnt += 1;
                stack_rounds.push(rf.round.round);
            }
        }
        let structured = spread_cnt + stack_cnt;
        let spread_pct = if structured > 0 {
            spread_cnt as f32 * 100.0 / structured as f32
        } else {
            0.0
        };
        let (default_score, default_status) = if structured < 3 {
            (50.0, RuleStatus::Warn)
        } else {
            score_by_range(spread_pct, 50.0, 30.0, true)
        };
        let default_card = TSideRuleScore {
            id: "default".to_string(),
            title: "Default oyna".to_string(),
            score: default_score,
            status: default_status,
            metric_text: if structured > 0 {
                format!("%{:.0}", spread_pct)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "Rush dışı {structured} roundun {spread_cnt} tanesinde en az iki koridora yayılım kuruldu ({rush_cnt} rush, {stack_cnt} tek koridor)."
            ),
            evidence_rounds: stack_rounds.into_iter().take(6).collect(),
        };

        // 4. utility ("Amaçlı utility")
        let mut util_total = 0usize;
        let mut pre_hit_util = 0usize;
        let mut died_with_util = 0usize;
        let mut t_deaths_measured = 0usize;
        let mut waste_rounds = Vec::new();
        for rf in &my_t_rounds {
            let round_throws: Vec<&UtilityEvent> = utility_events
                .iter()
                .filter(|u| u.round == rf.round.round && u.thrower_steam_id == *sid)
                .collect();
            util_total += round_throws.len();
            if let Some(hs) = rf.hit_sec {
                pre_hit_util += round_throws.iter().filter(|u| u.time_sec < hs).count();
            } else {
                pre_hit_util += round_throws.len();
            }
            if let Some(entry) = rf.round.player_round_money.get(sid) {
                if !entry.survived {
                    t_deaths_measured += 1;
                    if entry.unused_util_value_on_death > 0 {
                        died_with_util += 1;
                        waste_rounds.push(rf.round.round);
                    }
                }
            }
        }
        let util_per_round = if t_count > 0 {
            util_total as f32 / t_count as f32
        } else {
            0.0
        };
        let died_with_util_pct = if t_deaths_measured > 0 {
            died_with_util as f32 * 100.0 / t_deaths_measured as f32
        } else {
            0.0
        };
        let (util_score, util_status) = if !enough {
            (50.0, RuleStatus::Warn)
        } else if t_deaths_measured >= 3 && died_with_util_pct >= 45.0 {
            (32.0, RuleStatus::Fail)
        } else {
            score_by_range(util_per_round, 1.5, 0.8, true)
        };
        let util_card = TSideRuleScore {
            id: "utility".to_string(),
            title: "Amaçlı utility".to_string(),
            score: util_score,
            status: util_status,
            metric_text: format!("{:.1} / round", util_per_round),
            summary: format!(
                "{t_count} T roundunda {util_total} utility atıldı ({pre_hit_util} tanesi site girişinden önce). Ölümlerin %{:.0}'inde elde kullanılmamış bomba vardı.",
                died_with_util_pct
            ),
            evidence_rounds: waste_rounds.into_iter().take(6).collect(),
        };

        // 5. trade ("Takas mesafesi")
        let mut t_deaths = 0usize;
        let mut t_traded = 0usize;
        let mut t_isolated = 0usize;
        let mut untraded_rounds = Vec::new();
        for rf in &my_t_rounds {
            for k in kills.iter().filter(|k| {
                k.round == rf.round.round
                    && k.victim_steam_id == *sid
                    && k.attacker_side == TeamSide::CT
            }) {
                t_deaths += 1;
                if k.is_traded_death {
                    t_traded += 1;
                } else {
                    untraded_rounds.push(rf.round.round);
                    if k.is_untraded_solo {
                        t_isolated += 1;
                    }
                }
            }
        }
        let trade_pct = if t_deaths > 0 {
            t_traded as f32 * 100.0 / t_deaths as f32
        } else {
            0.0
        };
        let (trade_score, trade_status) = if t_deaths < 3 {
            (55.0, RuleStatus::Warn)
        } else {
            score_by_range(trade_pct, 50.0, 30.0, true)
        };
        let trade_card = TSideRuleScore {
            id: "trade".to_string(),
            title: "Takas mesafesi".to_string(),
            score: trade_score,
            status: trade_status,
            metric_text: if t_deaths > 0 {
                format!("%{:.0} ({t_traded}/{t_deaths})", trade_pct)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "{t_deaths} T ölümünün {t_traded} tanesi 3.5 sn içinde takaslandı; {t_isolated} ölüm >{:.0}u mesafede izole ve takassız kaldı.",
                ISOLATED_DISTANCE_UNITS
            ),
            evidence_rounds: untraded_rounds.into_iter().take(6).collect(),
        };

        // 6. timing ("Son saniye execute yapma")
        let mut late_hits = 0usize;
        let mut time_ran_out = 0usize;
        let mut hit_sec_sum = 0.0f32;
        let mut hit_cnt = 0usize;
        let mut late_rounds = Vec::new();
        for rf in &my_t_rounds {
            if let Some(hs) = rf.hit_sec {
                hit_sec_sum += hs;
                hit_cnt += 1;
                if hs > ROUND_SECONDS - LATE_HIT_SECONDS_LEFT {
                    late_hits += 1;
                    late_rounds.push(rf.round.round);
                }
            }
            if rf.round.win_reason.contains("time") && rf.round.winner == TeamSide::CT {
                time_ran_out += 1;
                if !late_rounds.contains(&rf.round.round) {
                    late_rounds.push(rf.round.round);
                }
            }
        }
        let late_pct = if t_count > 0 {
            (late_hits + time_ran_out) as f32 * 100.0 / t_count as f32
        } else {
            0.0
        };
        let avg_hit_sec = if hit_cnt > 0 {
            hit_sec_sum / hit_cnt as f32
        } else {
            0.0
        };
        let (timing_score, timing_status) = if !enough {
            (50.0, RuleStatus::Warn)
        } else {
            score_by_range(late_pct, 8.0, 15.0, false)
        };
        let timing_card = TSideRuleScore {
            id: "timing".to_string(),
            title: "Son saniye execute yapma".to_string(),
            score: timing_score,
            status: timing_status,
            metric_text: format!("%{:.0}", late_pct),
            summary: format!(
                "Siteye ortalama {avg_hit_sec:.1}. saniyede girildi; {late_hits} geç giriş (<25 sn kala) ve {time_ran_out} süre bitişi yaşandı."
            ),
            evidence_rounds: late_rounds.into_iter().take(6).collect(),
        };

        // 7. rotation ("Rotasyonu oku")
        let mut fake_hits = 0usize;
        let mut fake_wins = 0usize;
        let mut direct_hits = 0usize;
        let mut direct_wins = 0usize;
        let mut direct_loss_rounds = Vec::new();
        for rf in &my_t_rounds {
            if rf.hit_site.is_some() {
                let won = rf.round.winner == TeamSide::T;
                if rf.fake_before_hit {
                    fake_hits += 1;
                    if won {
                        fake_wins += 1;
                    }
                } else {
                    direct_hits += 1;
                    if won {
                        direct_wins += 1;
                    } else {
                        direct_loss_rounds.push(rf.round.round);
                    }
                }
            }
        }
        let total_hits = fake_hits + direct_hits;
        let fake_pct = if total_hits > 0 {
            fake_hits as f32 * 100.0 / total_hits as f32
        } else {
            0.0
        };
        let fake_win_pct = if fake_hits > 0 {
            fake_wins as f32 * 100.0 / fake_hits as f32
        } else {
            0.0
        };
        let direct_win_pct = if direct_hits > 0 {
            direct_wins as f32 * 100.0 / direct_hits as f32
        } else {
            0.0
        };
        let (rot_score, rot_status) = if total_hits < 3 {
            (55.0, RuleStatus::Warn)
        } else if fake_pct >= 15.0 && (fake_win_pct + 5.0 >= direct_win_pct || direct_hits == 0) {
            (85.0, RuleStatus::Pass)
        } else if fake_pct < 10.0 {
            (45.0, RuleStatus::Fail)
        } else {
            (62.0, RuleStatus::Warn)
        };
        let rot_card = TSideRuleScore {
            id: "rotation".to_string(),
            title: "Rotasyonu oku".to_string(),
            score: rot_score,
            status: rot_status,
            metric_text: if total_hits > 0 {
                format!("%{:.0}", fake_pct)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "{total_hits} site girişinin {fake_hits} tanesi ters koridorda baskı sonrası geldi (kazanma %{fake_win_pct:.0}; doğrudan %{direct_win_pct:.0})."
            ),
            evidence_rounds: direct_loss_rounds.into_iter().take(6).collect(),
        };

        // 8. tempo ("Tempoyu değiştir")
        let mut fast = 0usize;
        let mut med = 0usize;
        let mut slow = 0usize;
        let mut site_a = 0usize;
        let mut site_b = 0usize;
        let mut switches = 0usize;
        let mut seq_samples = 0usize;
        let mut prev_site: Option<&'static str> = None;
        for rf in &my_t_rounds {
            if let Some(hs) = rf.hit_sec {
                if hs < 30.0 {
                    fast += 1;
                } else if hs <= 65.0 {
                    med += 1;
                } else {
                    slow += 1;
                }
            }
            if let Some(site) = rf.hit_site {
                if site == "A" {
                    site_a += 1;
                } else {
                    site_b += 1;
                }
                if let Some(ps) = prev_site {
                    seq_samples += 1;
                    if ps != site {
                        switches += 1;
                    }
                }
                prev_site = Some(site);
            }
        }
        let tempo_total = fast + med + slow;
        let site_total = site_a + site_b;
        let tempo_share = if tempo_total > 0 {
            fast.max(med).max(slow) as f32 * 100.0 / tempo_total as f32
        } else {
            0.0
        };
        let site_share = if site_total > 0 {
            site_a.max(site_b) as f32 * 100.0 / site_total as f32
        } else {
            0.0
        };
        let predictability = tempo_share.max(site_share);
        let (tempo_score, tempo_status) = if tempo_total < 3 {
            (55.0, RuleStatus::Warn)
        } else {
            score_by_range(predictability, 65.0, 80.0, false)
        };
        let switch_pct = if seq_samples > 0 {
            (switches as f32 * 100.0 / seq_samples as f32).round() as i32
        } else {
            0
        };
        let tempo_card = TSideRuleScore {
            id: "tempo".to_string(),
            title: "Tempoyu değiştir".to_string(),
            score: tempo_score,
            status: tempo_status,
            metric_text: if tempo_total > 0 {
                format!("%{:.0} tahmin", predictability)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "Hızlı {fast} / orta {med} / yavaş {slow} giriş; A {site_a} / B {site_b} (ardışık site değişimi %{switch_pct}). Aynı yapıyı üst üste tekrarlama."
            ),
            evidence_rounds: Vec::new(),
        };

        // 9. numbers ("Sayı üstünlüğünü koru")
        let mut adv_rounds = 0usize;
        let mut adv_wins = 0usize;
        let mut dis_rounds = 0usize;
        let mut dis_wins = 0usize;
        let mut adv_throw_deaths = 0usize;
        let mut adv_throw_rounds = Vec::new();
        for rf in &my_t_rounds {
            let won = rf.round.winner == TeamSide::T;
            match rf.t_first_kill {
                Some(TeamSide::T) => {
                    adv_rounds += 1;
                    if won {
                        adv_wins += 1;
                    } else {
                        adv_throw_rounds.push(rf.round.round);
                    }
                }
                Some(TeamSide::CT) => {
                    dis_rounds += 1;
                    if won {
                        dis_wins += 1;
                    }
                }
                _ => {}
            }
            // Did this player die untraded pre-hit while T had player advantage?
            for k in kills.iter().filter(|k| {
                k.round == rf.round.round
                    && k.victim_steam_id == *sid
                    && k.attacker_side == TeamSide::CT
                    && !k.is_traded_death
            }) {
                let before_hit = rf.hit_sec.is_none_or(|hs| k.time_sec < hs);
                if before_hit {
                    let t_dead_before = kills
                        .iter()
                        .filter(|x| {
                            x.round == rf.round.round
                                && x.victim_side == TeamSide::T
                                && x.time_sec < k.time_sec
                        })
                        .count();
                    let ct_dead_before = kills
                        .iter()
                        .filter(|x| {
                            x.round == rf.round.round
                                && x.victim_side == TeamSide::CT
                                && x.time_sec < k.time_sec
                        })
                        .count();
                    let t_alive = rf.t_players.len().saturating_sub(t_dead_before);
                    let ct_alive = 5usize.saturating_sub(ct_dead_before);
                    if t_alive > ct_alive {
                        adv_throw_deaths += 1;
                        if !adv_throw_rounds.contains(&rf.round.round) {
                            adv_throw_rounds.push(rf.round.round);
                        }
                    }
                }
            }
        }
        let adv_win_pct = if adv_rounds > 0 {
            adv_wins as f32 * 100.0 / adv_rounds as f32
        } else {
            0.0
        };
        let dis_win_pct = if dis_rounds > 0 {
            dis_wins as f32 * 100.0 / dis_rounds as f32
        } else {
            0.0
        };
        let (num_score, num_status) = if adv_rounds < 3 {
            (55.0, RuleStatus::Warn)
        } else {
            score_by_range(adv_win_pct, 75.0, 60.0, true)
        };
        let numbers_card = TSideRuleScore {
            id: "numbers".to_string(),
            title: "Sayı üstünlüğünü koru".to_string(),
            score: num_score,
            status: num_status,
            metric_text: if adv_rounds > 0 {
                format!("%{:.0} ({adv_wins}/{adv_rounds})", adv_win_pct)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "İlk kill T'deyken %{adv_win_pct:.0} kazanıldı (CT'deyken %{dis_win_pct:.0}). Üstünlükte site öncesi takassız {adv_throw_deaths} ölüm."
            ),
            evidence_rounds: adv_throw_rounds.into_iter().take(6).collect(),
        };

        // 10. postPlant ("Bomba sonrası oyna")
        let mut plants = 0usize;
        let mut plant_wins = 0usize;
        let mut post_deaths = 0usize;
        let mut post_traded = 0usize;
        let mut post_kills = 0usize;
        let mut lost_plant_rounds = Vec::new();
        for rf in &my_t_rounds {
            if rf.round.bomb_planted {
                plants += 1;
                if rf.round.winner == TeamSide::T {
                    plant_wins += 1;
                } else {
                    lost_plant_rounds.push(rf.round.round);
                }
                if let Some(p_sec) = rf.round.bomb_plant_time_sec {
                    for k in kills.iter().filter(|k| k.round == rf.round.round && k.time_sec > p_sec)
                    {
                        if k.victim_steam_id == *sid {
                            post_deaths += 1;
                            if k.is_traded_death {
                                post_traded += 1;
                            }
                        }
                        if k.attacker_steam_id == *sid && k.victim_side == TeamSide::CT {
                            post_kills += 1;
                        }
                    }
                }
            }
        }
        let plant_win_pct = if plants > 0 {
            plant_wins as f32 * 100.0 / plants as f32
        } else {
            0.0
        };
        let (post_score, post_status) = if plants < 3 {
            (55.0, RuleStatus::Warn)
        } else {
            score_by_range(plant_win_pct, 65.0, 50.0, true)
        };
        let post_card = TSideRuleScore {
            id: "postPlant".to_string(),
            title: "Bomba sonrası oyna".to_string(),
            score: post_score,
            status: post_status,
            metric_text: if plants > 0 {
                format!("%{:.0} ({plant_wins}/{plants})", plant_win_pct)
            } else {
                "Veri az".to_string()
            },
            summary: format!(
                "{plants} bomba kurulumunda %{plant_win_pct:.0} kazanma oranı; kurulum sonrası {post_kills} kill, {post_deaths} ölüm ({post_traded} takaslı)."
            ),
            evidence_rounds: lost_plant_rounds.into_iter().take(6).collect(),
        };

        result.insert(
            sid.clone(),
            vec![
                space_card,
                early_card,
                default_card,
                util_card,
                trade_card,
                timing_card,
                rot_card,
                tempo_card,
                numbers_card,
                post_card,
            ],
        );
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PathPoint, RoundEconomyEntry};

    #[test]
    fn generates_all_ten_turkish_rules() {
        let mut rounds = Vec::new();
        let mut paths: BTreeMap<String, BTreeMap<u8, RoundPath>> = BTreeMap::new();
        let sid = "76561198000000001".to_string();
        for rno in 1..=5u8 {
            let mut rm = BTreeMap::new();
            rm.insert(
                sid.clone(),
                RoundEconomyEntry {
                    side: TeamSide::T,
                    survived: true,
                    ..Default::default()
                },
            );
            rounds.push(RoundSummary {
                round: rno,
                winner: TeamSide::T,
                bomb_planted: true,
                bomb_site: Some("A".to_string()),
                bomb_plant_time_sec: Some(45.0),
                opening_side: TeamSide::T,
                player_round_money: rm,
                ..Default::default()
            });
            paths.entry(sid.clone()).or_default().insert(
                rno,
                RoundPath {
                    round: rno,
                    side: TeamSide::T,
                    won: true,
                    points: vec![
                        PathPoint { time_sec: 1.0, x: 0.0, y: 0.0, z: 0.0, zone: "T Spawn".to_string() },
                        PathPoint { time_sec: 20.0, x: 100.0, y: 100.0, z: 0.0, zone: "Middle".to_string() },
                        PathPoint { time_sec: 40.0, x: 200.0, y: 200.0, z: 0.0, zone: "A Site".to_string() },
                    ],
                },
            );
        }
        let players = vec![PlayerMatchStats {
            steam_id: sid.clone(),
            name: "Tester".to_string(),
            ..Default::default()
        }];
        let out = compute_t_side_rules("de_anubis", &rounds, &[], &[], &players, &paths);
        let rules = out.get(&sid).expect("rules for player");
        assert_eq!(rules.len(), 10);
        let ids: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            ["space", "early", "default", "utility", "trade", "timing", "rotation", "tempo", "numbers", "postPlant"]
        );
    }
}
