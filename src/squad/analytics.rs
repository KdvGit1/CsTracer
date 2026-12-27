use crate::coach::maps_playbook::normalize_map_key;
use crate::db::StratFeedbackEntry;
use crate::model::{
    MatchRecord, PlayerRole, RuleStatus, SquadMemberProfile, SquadReport, SquadStrat,
    SquadZoneCluster, SynergyPair, TSideRuleScore, TeamSide, WeaponClass,
};
use crate::squad::strats::{build_map_strats, map_display_label, zone_lane};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyCandidate {
    pub steam_id: String,
    pub name: String,
    pub matches_together: usize,
    pub win_rate: f32,
    pub avg_rating: f32,
    pub last_played_ts: i64,
    pub maps: Vec<String>,
}

pub fn find_party_candidates(
    matches: &[MatchRecord],
    my_steam_id: &str,
) -> Vec<PartyCandidate> {
    let my_id = my_steam_id.trim();
    if my_id.is_empty() {
        return Vec::new();
    }

    struct Acc {
        name: String,
        last_ts: i64,
        matches: usize,
        wins: usize,
        decided: usize,
        rating_sum: f32,
        maps: BTreeSet<String>,
    }

    let mut map: HashMap<String, Acc> = HashMap::new();

    for m in matches {
        let Some(me) = m.player_by_steam_id(my_id) else {
            continue;
        };
        if me.start_team == TeamSide::Unknown {
            continue;
        }
        let won_opt = m.player_win_status(my_id);
        let disp_map = m.display_map();

        for p in &m.players {
            if p.steam_id == my_id
                || p.steam_id.trim().is_empty()
                || p.start_team != me.start_team
            {
                continue;
            }
            let entry = map.entry(p.steam_id.clone()).or_insert_with(|| Acc {
                name: p.name.clone(),
                last_ts: m.match_timestamp,
                matches: 0,
                wins: 0,
                decided: 0,
                rating_sum: 0.0,
                maps: BTreeSet::new(),
            });
            if m.match_timestamp >= entry.last_ts {
                entry.last_ts = m.match_timestamp;
                if !p.name.trim().is_empty() {
                    entry.name = p.name.clone();
                }
            }
            entry.matches += 1;
            if let Some(won) = won_opt {
                entry.decided += 1;
                if won {
                    entry.wins += 1;
                }
            }
            entry.rating_sum += p.rating_2_1;
            entry.maps.insert(disp_map.clone());
        }
    }

    let mut out: Vec<PartyCandidate> = map
        .into_iter()
        .map(|(steam_id, acc)| PartyCandidate {
            steam_id,
            name: acc.name,
            matches_together: acc.matches,
            win_rate: if acc.decided > 0 {
                acc.wins as f32 * 100.0 / acc.decided as f32
            } else {
                0.0
            },
            avg_rating: if acc.matches > 0 {
                acc.rating_sum / acc.matches as f32
            } else {
                0.0
            },
            last_played_ts: acc.last_ts,
            maps: acc.maps.into_iter().collect(),
        })
        .collect();

    out.sort_by(|a, b| {
        b.matches_together
            .cmp(&a.matches_together)
            .then_with(|| b.last_played_ts.cmp(&a.last_played_ts))
            .then_with(|| b.avg_rating.total_cmp(&a.avg_rating))
    });
    out
}

fn fnv1a_hex(parts: &[&str]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for part in parts {
        for b in part.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= b'|' as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn owner_start_side(record: &MatchRecord, roster_set: &HashSet<String>) -> Option<TeamSide> {
    let mut ct_count = 0usize;
    let mut t_count = 0usize;
    for p in &record.players {
        if roster_set.contains(&p.steam_id) {
            match p.start_team {
                TeamSide::CT => ct_count += 1,
                TeamSide::T => t_count += 1,
                TeamSide::Unknown => {}
            }
        }
    }
    if ct_count == 0 && t_count == 0 {
        None
    } else if ct_count >= t_count {
        Some(TeamSide::CT)
    } else {
        Some(TeamSide::T)
    }
}

#[derive(Default)]
struct MemberAgg {
    steam_id: String,
    name: String,
    latest_ts: i64,
    matches: usize,
    rating_sum: f32,
    adr_sum: f32,
    kast_sum: f32,
    hs_sum: f32,
    open_att_sum: f32,
    open_win_sum: f32,
    trade_kill_sum: f32,
    flash_assists_sum: u32,
    util_dmg_sum: f32,
    total_kills: u32,
    sniper_kills: u32,
    ct_rating_sum: f32,
    ct_samples: usize,
    survival_sum: f32,
    role_votes: HashMap<PlayerRole, usize>,
}

fn role_suitability(agg: &MemberAgg, role: PlayerRole) -> f32 {
    if agg.matches == 0 {
        return 0.0;
    }
    let m = agg.matches as f32;
    let avg_rating = agg.rating_sum / m;
    let avg_adr = agg.adr_sum / m;
    let avg_kast = agg.kast_sum / m;
    let open_att = agg.open_att_sum / m;
    let open_win = agg.open_win_sum / m;
    let trade_pct = agg.trade_kill_sum / m;
    let flash_pm = agg.flash_assists_sum as f32 / m;
    let util_dmg = agg.util_dmg_sum / m;
    let awp_share = if agg.total_kills > 0 {
        agg.sniper_kills as f32 * 100.0 / agg.total_kills as f32
    } else {
        0.0
    };
    let ct_rating = if agg.ct_samples > 0 {
        agg.ct_rating_sum / agg.ct_samples as f32
    } else {
        avg_rating
    };
    let survival = agg.survival_sum / m;

    let dominant_role = agg
        .role_votes
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(r, _)| *r)
        .unwrap_or(PlayerRole::Flex);

    let vote_bonus = |target: PlayerRole| -> f32 {
        if dominant_role == target {
            24.0
        } else {
            0.0
        }
    };

    match role {
        PlayerRole::Awper => awp_share * 2.5 + avg_rating * 15.0 + vote_bonus(PlayerRole::Awper),
        PlayerRole::Entry => {
            open_att * 2.2
                + open_win * 0.5
                + avg_adr * 0.25
                + vote_bonus(PlayerRole::Entry)
                - awp_share * 0.4
        }
        PlayerRole::Support => {
            flash_pm * 20.0
                + util_dmg * 1.4
                + trade_pct * 0.8
                + vote_bonus(PlayerRole::Support)
        }
        PlayerRole::Lurker => {
            avg_kast * 0.6 + survival * 0.55 - open_att * 0.45 + vote_bonus(PlayerRole::Lurker)
        }
        PlayerRole::Anchor => {
            ct_rating * 25.0 + avg_kast * 0.55 + vote_bonus(PlayerRole::Anchor)
        }
        PlayerRole::Rotator | PlayerRole::Flex => {
            avg_rating * 20.0 + trade_pct * 0.6 + ct_rating * 12.0 + vote_bonus(PlayerRole::Rotator)
        }
    }
}

fn assign_optimal_roles(aggs: &mut [MemberAgg]) -> Vec<PlayerRole> {
    let n = aggs.len();
    if n == 0 {
        return Vec::new();
    }

    let has_awper = aggs.iter().any(|a| {
        let awp_share = if a.total_kills > 0 {
            a.sniper_kills as f32 * 100.0 / a.total_kills as f32
        } else {
            0.0
        };
        awp_share >= 10.0 || a.role_votes.get(&PlayerRole::Awper).copied().unwrap_or(0) > 0
    });

    let pool: [PlayerRole; 5] = if has_awper {
        [
            PlayerRole::Entry,
            PlayerRole::Awper,
            PlayerRole::Support,
            PlayerRole::Lurker,
            PlayerRole::Anchor,
        ]
    } else {
        [
            PlayerRole::Entry,
            PlayerRole::Rotator,
            PlayerRole::Support,
            PlayerRole::Lurker,
            PlayerRole::Anchor,
        ]
    };

    let active_players = n.min(5);
    let mut best_score = f32::NEG_INFINITY;
    let mut best_roles = vec![PlayerRole::Flex; n];

    fn search(
        player_idx: usize,
        active_players: usize,
        aggs: &[MemberAgg],
        pool: &[PlayerRole; 5],
        used_role_mask: u8,
        current_roles: &mut [PlayerRole],
        current_score: f32,
        best_score: &mut f32,
        best_roles: &mut [PlayerRole],
    ) {
        if player_idx == active_players {
            if current_score > *best_score {
                *best_score = current_score;
                best_roles[..active_players].copy_from_slice(&current_roles[..active_players]);
            }
            return;
        }
        for (r_idx, &role) in pool.iter().enumerate() {
            if (used_role_mask & (1 << r_idx)) != 0 {
                continue;
            }
            current_roles[player_idx] = role;
            let s = role_suitability(&aggs[player_idx], role);
            search(
                player_idx + 1,
                active_players,
                aggs,
                pool,
                used_role_mask | (1 << r_idx),
                current_roles,
                current_score + s,
                best_score,
                best_roles,
            );
        }
    }

    let mut scratch = vec![PlayerRole::Flex; active_players];
    search(
        0,
        active_players,
        aggs,
        &pool,
        0,
        &mut scratch,
        0.0,
        &mut best_score,
        &mut best_roles,
    );

    if n > 5 {
        for r in best_roles.iter_mut().skip(5) {
            *r = PlayerRole::Rotator;
        }
    }

    best_roles
}

fn build_member_strengths(p: &SquadMemberProfile) -> Vec<String> {
    let mut strengths = Vec::new();
    if p.awp_kill_share >= 15.0 {
        strengths.push(format!("AWP etkinliği (killlerin %{:.0}'ı)", p.awp_kill_share));
    }
    if p.opening_attempt_pct >= 20.0 {
        strengths.push(format!("Yüksek açılış teması (%{:.0})", p.opening_attempt_pct));
    }
    if p.trade_kill_pct >= 22.0 {
        strengths.push(format!("Güçlü takas desteği (%{:.0} trade)", p.trade_kill_pct));
    }
    if p.flash_assists_per_match >= 1.2 {
        strengths.push(format!(
            "Etkili flash (maç başı {:.1} asist)",
            p.flash_assists_per_match
        ));
    }
    if p.avg_kast >= 72.0 {
        strengths.push(format!("İstikrarlı hayatta kalma (%{:.0} KAST)", p.avg_kast));
    }
    if p.avg_hs_pct >= 50.0 {
        strengths.push(format!("Keskin kafa isabeti (%{:.0} HS)", p.avg_hs_pct));
    }
    if strengths.is_empty() && p.matches_together > 0 {
        strengths.push(format!(
            "Dengeli katkı ({:.2} rating · {:.0} ADR)",
            p.avg_rating, p.avg_adr
        ));
    }
    strengths.truncate(3);
    strengths
}

fn compute_synergy_matrix(
    included: &[(&MatchRecord, TeamSide)],
    members: &[SquadMemberProfile],
) -> Vec<SynergyPair> {
    let n = members.len();
    if n < 2 {
        return Vec::new();
    }

    let mut pairs = Vec::new();
    for i in 0..n {
        for j in (i + 1)..n {
            let id_a = &members[i].steam_id;
            let id_b = &members[j].steam_id;
            let mut a_traded_b: u32 = 0; // A killed B's killer
            let mut b_traded_a: u32 = 0; // B killed A's killer
            let mut shared_matches: u32 = 0;

            for &(m, _) in included {
                let has_a = m.player_by_steam_id(id_a).is_some();
                let has_b = m.player_by_steam_id(id_b).is_some();
                if !(has_a && has_b) {
                    continue;
                }
                shared_matches += 1;

                let mut by_round: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
                for (idx, k) in m.kills.iter().enumerate() {
                    by_round.entry(k.round).or_default().push(idx);
                }

                for (_, indices) in by_round {
                    for &idx1 in &indices {
                        let k1 = &m.kills[idx1];
                        if k1.victim_steam_id == *id_b {
                            let traded = indices.iter().any(|&idx2| {
                                let k2 = &m.kills[idx2];
                                k2.attacker_steam_id == *id_a
                                    && k2.victim_steam_id == k1.attacker_steam_id
                                    && k2.time_sec >= k1.time_sec
                                    && k2.time_sec - k1.time_sec <= 5.0
                            });
                            if traded {
                                a_traded_b += 1;
                            }
                        } else if k1.victim_steam_id == *id_a {
                            let traded = indices.iter().any(|&idx2| {
                                let k2 = &m.kills[idx2];
                                k2.attacker_steam_id == *id_b
                                    && k2.victim_steam_id == k1.attacker_steam_id
                                    && k2.time_sec >= k1.time_sec
                                    && k2.time_sec - k1.time_sec <= 5.0
                            });
                            if traded {
                                b_traded_a += 1;
                            }
                        }
                    }
                }
            }

            let total_trades = a_traded_b + b_traded_a;
            let reciprocity = if total_trades > 0 {
                let min_t = a_traded_b.min(b_traded_a) as f32;
                let max_t = a_traded_b.max(b_traded_a) as f32;
                min_t / max_t
            } else {
                0.0
            };
            let score = (total_trades as f32 * 14.0
                + reciprocity * 25.0
                + (shared_matches.min(5) as f32) * 5.0)
                .clamp(0.0, 100.0);

            pairs.push(SynergyPair {
                player_a: members[i].name.clone(),
                player_b: members[j].name.clone(),
                trades_given: a_traded_b,
                trades_received: b_traded_a,
                score,
            });
        }
    }

    pairs.sort_by(|a, b| b.score.total_cmp(&a.score));
    pairs
}

fn is_neutral_zone(zone: &str) -> bool {
    let lower = zone.trim().to_ascii_lowercase();
    lower.is_empty() || lower.contains("bilinmeyen") || lower.contains("spawn")
}

fn build_zone_clusters(
    included: &[(&MatchRecord, TeamSide)],
    roster_set: &HashSet<String>,
    map_name: &str,
) -> Vec<SquadZoneCluster> {
    #[derive(Default)]
    struct Bucket {
        count: u32,
        wins: u32,
        x_sum: f64,
        y_sum: f64,
        pos_n: u32,
    }

    let mut buckets: BTreeMap<(&'static str, u8, String), Bucket> = BTreeMap::new();
    let side_code = |s: TeamSide| -> u8 {
        match s {
            TeamSide::CT => 3,
            TeamSide::T => 2,
            TeamSide::Unknown => 0,
        }
    };
    let code_side = |c: u8| -> TeamSide {
        match c {
            3 => TeamSide::CT,
            2 => TeamSide::T,
            _ => TeamSide::Unknown,
        }
    };

    for &(m, start_side) in included {
        let mut round_info: HashMap<u8, (TeamSide, bool)> = HashMap::new();
        for r in &m.rounds {
            let squad_side = if r.swapped_sides {
                start_side.opposite()
            } else {
                start_side
            };
            let won = r.winner == squad_side;
            round_info.insert(r.round, (squad_side, won));

            if r.bomb_planted && squad_side == TeamSide::T {
                let site_label = r
                    .bomb_site
                    .as_deref()
                    .map(|s| {
                        if s.to_ascii_uppercase().contains('B') {
                            "B Site".to_string()
                        } else {
                            "A Site".to_string()
                        }
                    })
                    .unwrap_or_else(|| "A Site".to_string());
                let entry = buckets
                    .entry(("plant", side_code(TeamSide::T), site_label))
                    .or_default();
                entry.count += 1;
                if won {
                    entry.wins += 1;
                }
                if let Some(pos) = r.bomb_plant_pos {
                    entry.x_sum += pos[0] as f64;
                    entry.y_sum += pos[1] as f64;
                    entry.pos_n += 1;
                }
            }
        }

        // CT Hold zones from route_paths (12s..35s)
        let mut saw_route_holds = false;
        for p in &m.players {
            if !roster_set.contains(&p.steam_id) {
                continue;
            }
            for rp in &p.route_paths {
                if rp.side != TeamSide::CT {
                    continue;
                }
                if let Some(pt) = rp
                    .points
                    .iter()
                    .find(|pt| pt.time_sec >= 14.0 && pt.time_sec <= 32.0 && !is_neutral_zone(&pt.zone))
                {
                    saw_route_holds = true;
                    let entry = buckets
                        .entry(("hold", side_code(TeamSide::CT), pt.zone.clone()))
                        .or_default();
                    entry.count += 1;
                    if rp.won {
                        entry.wins += 1;
                    }
                    entry.x_sum += pt.x as f64;
                    entry.y_sum += pt.y as f64;
                    entry.pos_n += 1;
                }
            }
        }

        // Danger zones (deaths) & fallback CT hold zones (kills)
        for k in &m.kills {
            let won = round_info.get(&k.round).map(|(_, w)| *w).unwrap_or(false);
            if roster_set.contains(&k.victim_steam_id) && !is_neutral_zone(&k.victim_zone) {
                let entry = buckets
                    .entry(("danger", side_code(k.victim_side), k.victim_zone.clone()))
                    .or_default();
                entry.count += 1;
                if won {
                    entry.wins += 1;
                }
                entry.x_sum += k.victim_pos[0] as f64;
                entry.y_sum += k.victim_pos[1] as f64;
                entry.pos_n += 1;
            }
            if !saw_route_holds
                && roster_set.contains(&k.attacker_steam_id)
                && k.attacker_side == TeamSide::CT
                && !is_neutral_zone(&k.victim_zone)
            {
                let entry = buckets
                    .entry(("hold", side_code(TeamSide::CT), k.victim_zone.clone()))
                    .or_default();
                entry.count += 1;
                if won {
                    entry.wins += 1;
                }
                entry.x_sum += k.attacker_pos[0] as f64;
                entry.y_sum += k.attacker_pos[1] as f64;
                entry.pos_n += 1;
            }
        }
    }

    let mut holds = Vec::new();
    let mut dangers = Vec::new();
    let mut plants = Vec::new();

    for ((kind, sc, zone), b) in buckets {
        if b.count == 0 {
            continue;
        }
        let side = code_side(sc);
        let lane = zone_lane(map_name, &zone);
        let lane_str = if lane.is_empty() {
            "Genel".to_string()
        } else {
            lane.to_string()
        };
        let avg_pos = if b.pos_n > 0 {
            [
                (b.x_sum / b.pos_n as f64) as f32,
                (b.y_sum / b.pos_n as f64) as f32,
            ]
        } else {
            [0.0, 0.0]
        };
        let win_rate = b.wins as f32 * 100.0 / b.count as f32;
        let cluster = SquadZoneCluster {
            zone,
            side,
            lane: lane_str,
            count: b.count,
            win_rate,
            avg_pos,
            kind: kind.to_string(),
        };
        match kind {
            "hold" => holds.push(cluster),
            "danger" => dangers.push(cluster),
            _ => plants.push(cluster),
        }
    }

    holds.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| b.win_rate.total_cmp(&a.win_rate)));
    dangers.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.win_rate.total_cmp(&b.win_rate)));
    plants.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| b.win_rate.total_cmp(&a.win_rate)));

    holds.truncate(6);
    dangers.truncate(6);
    plants.truncate(4);

    let mut all = Vec::with_capacity(holds.len() + dangers.len() + plants.len());
    all.extend(holds);
    all.extend(dangers);
    all.extend(plants);
    all
}

fn aggregate_team_t_rules(
    included: &[(&MatchRecord, TeamSide)],
    roster_set: &HashSet<String>,
) -> Vec<TSideRuleScore> {
    const CANONICAL_IDS: [(&str, &str); 10] = [
        ("space", "Alan al"),
        ("early", "Erken ölme"),
        ("default", "Default oyna"),
        ("utility", "Amaçlı utility"),
        ("trade", "Takas mesafesi"),
        ("timing", "Geç execute yapma"),
        ("rotation", "Rotasyonu oku"),
        ("tempo", "Tempoyu değiştir"),
        ("numbers", "Sayı üstünlüğünü koru"),
        ("postPlant", "Bomba sonrası oyna"),
    ];

    struct RuleAcc {
        title: String,
        score_sum: f32,
        count: usize,
        rounds: BTreeSet<u8>,
        summaries: Vec<String>,
    }

    let mut map: HashMap<String, RuleAcc> = HashMap::new();
    for &(m, _) in included {
        for p in &m.players {
            if !roster_set.contains(&p.steam_id) {
                continue;
            }
            for rule in &p.t_rules {
                let entry = map.entry(rule.id.clone()).or_insert_with(|| RuleAcc {
                    title: rule.title.clone(),
                    score_sum: 0.0,
                    count: 0,
                    rounds: BTreeSet::new(),
                    summaries: Vec::new(),
                });
                entry.score_sum += rule.score;
                entry.count += 1;
                for &r in &rule.evidence_rounds {
                    entry.rounds.insert(r);
                }
                if entry.summaries.is_empty() && !rule.summary.is_empty() {
                    entry.summaries.push(rule.summary.clone());
                }
            }
        }
    }

    let mut out = Vec::new();
    for &(cid, ctitle) in &CANONICAL_IDS {
        if let Some(acc) = map.remove(cid) {
            let avg = acc.score_sum / acc.count.max(1) as f32;
            let status = if avg >= 70.0 {
                RuleStatus::Pass
            } else if avg >= 45.0 {
                RuleStatus::Warn
            } else {
                RuleStatus::Fail
            };
            let rounds: Vec<u8> = acc.rounds.into_iter().take(8).collect();
            out.push(TSideRuleScore {
                id: cid.to_string(),
                title: if acc.title.is_empty() {
                    ctitle.to_string()
                } else {
                    acc.title
                },
                score: avg,
                status,
                metric_text: format!("{avg:.0}/100 ({} oyuncu ölçümü)", acc.count),
                summary: acc
                    .summaries
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| format!("Takım ortalaması: {avg:.0}/100")),
                evidence_rounds: rounds,
            });
        }
    }
    for (id, acc) in map {
        let avg = acc.score_sum / acc.count.max(1) as f32;
        let status = if avg >= 70.0 {
            RuleStatus::Pass
        } else if avg >= 45.0 {
            RuleStatus::Warn
        } else {
            RuleStatus::Fail
        };
        let rounds: Vec<u8> = acc.rounds.into_iter().take(8).collect();
        out.push(TSideRuleScore {
            id,
            title: acc.title,
            score: avg,
            status,
            metric_text: format!("{avg:.0}/100"),
            summary: acc.summaries.into_iter().next().unwrap_or_default(),
            evidence_rounds: rounds,
        });
    }

    // Fallback synthesis if t_rules weren't pre-populated on input MatchRecords
    if out.is_empty() && !included.is_empty() {
        let mut t_rounds = 0u32;
        let mut t_wins = 0u32;
        let mut t_plants = 0u32;
        let mut t_plant_wins = 0u32;
        let mut early_deaths = 0u32;
        let mut t_deaths = 0u32;
        let mut traded_deaths = 0u32;

        for &(m, start_side) in included {
            for r in &m.rounds {
                let squad_side = if r.swapped_sides {
                    start_side.opposite()
                } else {
                    start_side
                };
                if squad_side == TeamSide::T {
                    t_rounds += 1;
                    if r.winner == TeamSide::T {
                        t_wins += 1;
                    }
                    if r.bomb_planted {
                        t_plants += 1;
                        if r.winner == TeamSide::T {
                            t_plant_wins += 1;
                        }
                    }
                }
            }
            for k in &m.kills {
                if roster_set.contains(&k.victim_steam_id) && k.victim_side == TeamSide::T {
                    t_deaths += 1;
                    if k.time_sec <= 15.0 {
                        early_deaths += 1;
                    }
                    if k.is_traded_death {
                        traded_deaths += 1;
                    }
                }
            }
        }

        if t_rounds > 0 {
            let early_score = (100.0 - (early_deaths as f32 / t_rounds as f32) * 220.0).clamp(15.0, 100.0);
            let trade_score = if t_deaths > 0 {
                (traded_deaths as f32 * 100.0 / t_deaths as f32).clamp(15.0, 100.0)
            } else {
                65.0
            };
            let post_score = if t_plants > 0 {
                (t_plant_wins as f32 * 100.0 / t_plants as f32).clamp(15.0, 100.0)
            } else {
                55.0
            };
            let overall_t = (t_wins as f32 * 100.0 / t_rounds as f32).clamp(15.0, 100.0);

            for (id, title, score, summary) in [
                ("early", "Erken ölme", early_score, format!("{t_rounds} T roundunda {early_deaths} erken (≤15 sn) ölüm.")),
                ("trade", "Takas mesafesi", trade_score, format!("{t_deaths} T ölümünün {traded_deaths} tanesi takaslandı.")),
                ("postPlant", "Bomba sonrası oyna", post_score, format!("{t_plants} kurulumda {t_plant_wins} galibiyet.")),
                ("tempo", "Tempoyu değiştir", overall_t, format!("Genel T round başarısı: %{overall_t:.0}.")),
            ] {
                let status = if score >= 70.0 {
                    RuleStatus::Pass
                } else if score >= 45.0 {
                    RuleStatus::Warn
                } else {
                    RuleStatus::Fail
                };
                out.push(TSideRuleScore {
                    id: id.to_string(),
                    title: title.to_string(),
                    score,
                    status,
                    metric_text: format!("{score:.0}/100"),
                    summary,
                    evidence_rounds: Vec::new(),
                });
            }
        }
    }

    out
}

pub fn build_squad_report(
    matches: &[MatchRecord],
    roster_steam_ids: &[String],
    map_name: &str,
    name: &str,
    notes: &str,
    feedback: &[StratFeedbackEntry],
) -> SquadReport {
    let mut unique_roster = Vec::new();
    let mut roster_set = HashSet::new();
    for raw in roster_steam_ids {
        let trimmed = raw.trim().to_string();
        if !trimmed.is_empty() && roster_set.insert(trimmed.clone()) {
            unique_roster.push(trimmed);
        }
    }

    let map_key = normalize_map_key(map_name);
    let mut sorted_ids = unique_roster.clone();
    sorted_ids.sort();
    let mut hash_parts: Vec<&str> = sorted_ids.iter().map(String::as_str).collect();
    hash_parts.push(&map_key);
    let squad_id = format!("squad_{}", fnv1a_hex(&hash_parts));

    let display_name = if name.trim().is_empty() {
        format!("{} Kadrosu", map_display_label(&map_key))
    } else {
        name.trim().to_string()
    };

    let included: Vec<(&MatchRecord, TeamSide)> = matches
        .iter()
        .filter(|m| map_key.is_empty() || map_key == "all" || normalize_map_key(&m.map_name) == map_key)
        .filter_map(|m| owner_start_side(m, &roster_set).map(|side| (m, side)))
        .collect();

    let mut aggs: Vec<MemberAgg> = unique_roster
        .iter()
        .map(|sid| MemberAgg {
            steam_id: sid.clone(),
            name: sid.clone(),
            ..Default::default()
        })
        .collect();

    let mut ct_rounds = 0u32;
    let mut ct_wins = 0u32;
    let mut t_rounds = 0u32;
    let mut t_wins = 0u32;

    for &(m, start_side) in &included {
        for r in &m.rounds {
            let squad_side = if r.swapped_sides {
                start_side.opposite()
            } else {
                start_side
            };
            match squad_side {
                TeamSide::CT => {
                    ct_rounds += 1;
                    if r.winner == TeamSide::CT {
                        ct_wins += 1;
                    }
                }
                TeamSide::T => {
                    t_rounds += 1;
                    if r.winner == TeamSide::T {
                        t_wins += 1;
                    }
                }
                TeamSide::Unknown => {}
            }
        }

        for p in &m.players {
            if p.start_team != start_side {
                continue;
            }
            if let Some(agg) = aggs.iter_mut().find(|a| a.steam_id == p.steam_id) {
                if m.match_timestamp >= agg.latest_ts && !p.name.trim().is_empty() {
                    agg.latest_ts = m.match_timestamp;
                    agg.name = p.name.clone();
                } else if agg.name == agg.steam_id && !p.name.trim().is_empty() {
                    agg.name = p.name.clone();
                }
                agg.matches += 1;
                agg.rating_sum += p.rating_2_1;
                agg.adr_sum += p.adr;
                agg.kast_sum += p.kast_pct;
                agg.hs_sum += p.hs_pct;
                agg.open_att_sum += p.opening_attempt_pct;
                agg.open_win_sum += p.opening_win_pct;
                agg.trade_kill_sum += p.trade_kill_pct;
                agg.flash_assists_sum += p.flash_assists as u32;
                agg.util_dmg_sum += p.utility.utility_damage_per_round;
                agg.total_kills += p.kills as u32;
                let sniper_k: u32 = p
                    .weapons
                    .iter()
                    .filter(|w| w.class == WeaponClass::Sniper)
                    .map(|w| w.kills as u32)
                    .sum();
                agg.sniper_kills += sniper_k;
                if p.ct_side.rounds > 0 {
                    agg.ct_rating_sum += p.ct_side.rating;
                    agg.ct_samples += 1;
                }
                agg.survival_sum += p.survival_pct;
                *agg.role_votes.entry(p.role).or_insert(0) += 1;
            }
        }
    }

    let optimal_roles = assign_optimal_roles(&mut aggs);

    let members: Vec<SquadMemberProfile> = aggs
        .into_iter()
        .enumerate()
        .map(|(idx, agg)| {
            let m = agg.matches.max(1) as f32;
            let awp_share = if agg.total_kills > 0 {
                agg.sniper_kills as f32 * 100.0 / agg.total_kills as f32
            } else {
                0.0
            };
            let mut profile = SquadMemberProfile {
                steam_id: agg.steam_id,
                name: agg.name,
                matches_together: agg.matches,
                avg_rating: if agg.matches > 0 { agg.rating_sum / m } else { 0.0 },
                avg_adr: if agg.matches > 0 { agg.adr_sum / m } else { 0.0 },
                avg_kast: if agg.matches > 0 { agg.kast_sum / m } else { 0.0 },
                avg_hs_pct: if agg.matches > 0 { agg.hs_sum / m } else { 0.0 },
                opening_attempt_pct: if agg.matches > 0 { agg.open_att_sum / m } else { 0.0 },
                trade_kill_pct: if agg.matches > 0 { agg.trade_kill_sum / m } else { 0.0 },
                flash_assists_per_match: if agg.matches > 0 {
                    agg.flash_assists_sum as f32 / m
                } else {
                    0.0
                },
                awp_kill_share: awp_share,
                recommended_role: optimal_roles.get(idx).copied().unwrap_or(PlayerRole::Flex),
                strengths: Vec::new(),
            };
            profile.strengths = build_member_strengths(&profile);
            profile
        })
        .collect();

    let synergy = compute_synergy_matrix(&included, &members);
    let zone_clusters = build_zone_clusters(&included, &roster_set, &map_key);
    let team_t_rules = aggregate_team_t_rules(&included, &roster_set);
    let strats: Vec<SquadStrat> = build_map_strats(&map_key, &members, &zone_clusters, feedback);

    let ct_win_rate = if ct_rounds > 0 {
        ct_wins as f32 * 100.0 / ct_rounds as f32
    } else {
        0.0
    };
    let t_win_rate = if t_rounds > 0 {
        t_wins as f32 * 100.0 / t_rounds as f32
    } else {
        0.0
    };

    SquadReport {
        id: squad_id,
        name: display_name,
        map_name: map_key,
        match_ids: included.iter().map(|(m, _)| m.id.clone()).collect(),
        members,
        synergy,
        zone_clusters,
        strats,
        ct_win_rate,
        t_win_rate,
        team_t_rules,
        notes: notes.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{KillEvent, PlayerMatchStats, RoundSummary, SideSplit, UtilityStats, WeaponStats};

    fn make_roster_match(id: &str, ts: i64) -> MatchRecord {
        let p1 = PlayerMatchStats {
            steam_id: "s1".to_string(),
            name: "EntryAlp".to_string(),
            start_team: TeamSide::T,
            rounds_played: 24,
            kills: 20,
            deaths: 17,
            adr: 90.0,
            kast_pct: 71.0,
            rating_2_1: 1.16,
            opening_attempt_pct: 32.0,
            opening_win_pct: 58.0,
            role: PlayerRole::Entry,
            ..Default::default()
        };
        let p2 = PlayerMatchStats {
            steam_id: "s2".to_string(),
            name: "AwpBora".to_string(),
            start_team: TeamSide::T,
            rounds_played: 24,
            kills: 22,
            deaths: 12,
            adr: 82.0,
            kast_pct: 76.0,
            rating_2_1: 1.24,
            role: PlayerRole::Awper,
            weapons: vec![WeaponStats {
                weapon: "awp".to_string(),
                class: WeaponClass::Sniper,
                kills: 15,
                ..Default::default()
            }],
            ..Default::default()
        };
        let p3 = PlayerMatchStats {
            steam_id: "s3".to_string(),
            name: "SupCem".to_string(),
            start_team: TeamSide::T,
            rounds_played: 24,
            kills: 15,
            deaths: 14,
            flash_assists: 4,
            trade_kill_pct: 30.0,
            adr: 74.0,
            kast_pct: 75.0,
            rating_2_1: 1.05,
            utility: UtilityStats {
                utility_damage_per_round: 14.0,
                ..Default::default()
            },
            role: PlayerRole::Support,
            ..Default::default()
        };
        let p4 = PlayerMatchStats {
            steam_id: "s4".to_string(),
            name: "LurkDeniz".to_string(),
            start_team: TeamSide::T,
            rounds_played: 24,
            kills: 17,
            deaths: 12,
            survival_pct: 50.0,
            kast_pct: 78.0,
            rating_2_1: 1.10,
            opening_attempt_pct: 8.0,
            role: PlayerRole::Lurker,
            ..Default::default()
        };
        let p5 = PlayerMatchStats {
            steam_id: "s5".to_string(),
            name: "AnchorEge".to_string(),
            start_team: TeamSide::T,
            rounds_played: 24,
            kills: 16,
            deaths: 14,
            kast_pct: 74.0,
            rating_2_1: 1.04,
            ct_side: SideSplit {
                side: TeamSide::CT,
                rounds: 12,
                rating: 1.22,
                ..Default::default()
            },
            role: PlayerRole::Anchor,
            ..Default::default()
        };

        let kills = vec![
            KillEvent {
                round: 2,
                time_sec: 22.0,
                attacker_steam_id: "ct_1".to_string(),
                attacker_side: TeamSide::CT,
                victim_steam_id: "s1".to_string(),
                victim_side: TeamSide::T,
                victim_zone: "A Ramp".to_string(),
                victim_pos: [100.0, 200.0, 0.0],
                ..Default::default()
            },
            KillEvent {
                round: 2,
                time_sec: 24.1,
                attacker_steam_id: "s3".to_string(),
                attacker_side: TeamSide::T,
                victim_steam_id: "ct_1".to_string(),
                victim_side: TeamSide::CT,
                victim_zone: "A Site".to_string(),
                is_trade: true,
                ..Default::default()
            },
        ];

        let rounds = vec![
            RoundSummary {
                round: 1,
                winner: TeamSide::T,
                swapped_sides: false,
                bomb_planted: true,
                bomb_site: Some("A".to_string()),
                bomb_plant_pos: Some([320.0, 410.0, 0.0]),
                ..Default::default()
            },
            RoundSummary {
                round: 13,
                winner: TeamSide::CT,
                swapped_sides: true,
                ..Default::default()
            },
        ];

        MatchRecord {
            id: id.to_string(),
            map_name: "de_mirage".to_string(),
            match_timestamp: ts,
            ct_score: 11,
            t_score: 13,
            players: vec![p1, p2, p3, p4, p5],
            rounds,
            kills,
            ..Default::default()
        }
    }

    #[test]
    fn party_detection_and_squad_role_synergy_strat_generation() {
        let m1 = make_roster_match("sq_m1", 1000);
        let m2 = make_roster_match("sq_m2", 2000);
        let matches = vec![m1, m2];

        let candidates = find_party_candidates(&matches, "s1");
        assert_eq!(candidates.len(), 4);
        assert_eq!(candidates[0].matches_together, 2);

        let roster = vec![
            "s1".to_string(),
            "s2".to_string(),
            "s3".to_string(),
            "s4".to_string(),
            "s5".to_string(),
        ];
        let fb = vec![StratFeedbackEntry {
            id: 1,
            squad_id: "sq".to_string(),
            strat_id: "a_exec".to_string(),
            round_num: 4,
            worked: true,
            timestamp: 2500,
        }];
        let report = build_squad_report(
            &matches,
            &roster,
            "de_mirage",
            "Mirage Ekibi",
            "Not",
            &fb,
        );

        assert_eq!(report.members.len(), 5);
        assert_eq!(report.members[0].recommended_role, PlayerRole::Entry);
        assert_eq!(report.members[1].recommended_role, PlayerRole::Awper);
        assert_eq!(report.members[2].recommended_role, PlayerRole::Support);
        assert_eq!(report.members[3].recommended_role, PlayerRole::Lurker);
        assert_eq!(report.members[4].recommended_role, PlayerRole::Anchor);

        let entry_sup_pair = report
            .synergy
            .iter()
            .find(|p| {
                (p.player_a == "EntryAlp" && p.player_b == "SupCem")
                    || (p.player_a == "SupCem" && p.player_b == "EntryAlp")
            })
            .expect("synergy pair");
        assert_eq!(entry_sup_pair.trades_given + entry_sup_pair.trades_received, 2);
        assert!(!report.strats.is_empty());
        assert_eq!(report.strats[0].times_worked, 1);
        assert!(!report.team_t_rules.is_empty());
    }
}
