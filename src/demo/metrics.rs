use crate::demo::duels::{
    dist_2d, ray_angle_error_deg, PlayerDuelAggregate, RawBulletDamageRecord,
    RawDeathRecord, RawFireRecord, RawHurtRecord,
};
use crate::demo::economy::{
    analyze_match_economy, build_player_economy_stats, eco_weight, is_gun, normalize_weapon_name,
    weapon_class, weapon_max_speed,
};
use crate::demo::tside::compute_t_side_rules;
use crate::model::{
    AimMechanics, HitboxBreakdown, KillEvent, PathPoint, PlayerMatchStats, PlayerRole, RoundPath,
    RoundSummary, SideSplit, TeamSide, UtilityEvent, UtilityKind, UtilityStats, WeaponClass,
    WeaponClassMovement, WeaponStats,
};
use std::collections::{BTreeMap, BTreeSet};

const TRADE_WINDOW_SECS: f32 = 3.5;
const UNTRADED_SOLO_DIST: f32 = 900.0;
const PASSIVE_SAVE_BOMB_DIST: f32 = 1800.0;
const BOMB_TIMER_SECS: f32 = 40.0;
const MAX_ROUTE_POINTS: usize = 48;

#[derive(Debug, Clone)]
pub struct RawReloadRecord {
    pub round: u8,
    pub tick: u32,
    pub player_sid: String,
    pub clip1: Option<i32>,
    pub weapon: String,
}

#[derive(Debug, Clone)]
pub struct RawBlindRecord {
    pub round: u8,
    pub tick: u32,
    pub attacker_sid: String,
    pub attacker_side: TeamSide,
    pub victim_sid: String,
    pub victim_side: TeamSide,
    pub duration_secs: f32,
}

#[derive(Debug, Clone)]
pub struct RawPlayerIdentity {
    pub steam_id: String,
    pub name: String,
    pub start_team: TeamSide,
}

/// Computes T-side win probability `P(T win | alive_T, alive_CT, bomb_planted)`.
pub fn win_prob_t(t_alive: u8, ct_alive: u8, bomb_planted: bool) -> f32 {
    if t_alive == 0 && !bomb_planted {
        return 0.0;
    }
    if t_alive == 0 && bomb_planted {
        return (0.15 / f32::from(ct_alive.max(1))).clamp(0.02, 0.15);
    }
    if ct_alive == 0 {
        return 1.0;
    }
    let diff = f32::from(t_alive) - f32::from(ct_alive);
    let bias = if bomb_planted { 0.80 } else { -0.08 };
    let z = bias + diff * 0.92;
    (1.0 / (1.0 + (-z).exp())).clamp(0.02, 0.98)
}

fn win_prob_for_side(side: TeamSide, t_alive: u8, ct_alive: u8, bomb_planted: bool) -> f32 {
    let pt = win_prob_t(t_alive, ct_alive, bomb_planted);
    match side {
        TeamSide::T => pt,
        TeamSide::CT => 1.0 - pt,
        TeamSide::Unknown => 0.5,
    }
}

fn median_f32(vals: &mut [f32]) -> f32 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) * 0.5
    }
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

/// Compacts a sampled round trajectory to at most `MAX_ROUTE_POINTS` points while
/// preserving endpoints and zone transitions.
pub fn compact_route_points(points: Vec<PathPoint>) -> Vec<PathPoint> {
    if points.len() <= MAX_ROUTE_POINTS {
        return points;
    }
    let n = points.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;

    let mut last_zone = points[0].zone.as_str();
    for (i, pt) in points.iter().enumerate().skip(1).take(n - 2) {
        if pt.zone != last_zone {
            keep[i] = true;
            last_zone = pt.zone.as_str();
        }
    }

    let kept_count = keep.iter().filter(|&&b| b).count();
    if kept_count < MAX_ROUTE_POINTS {
        let need = MAX_ROUTE_POINTS - kept_count;
        let step = (n as f32) / (need as f32 + 1.0);
        for k in 1..=need {
            let idx = ((k as f32) * step).round() as usize;
            if idx < n {
                keep[idx] = true;
            }
        }
    } else if kept_count > MAX_ROUTE_POINTS {
        // Rare: player oscillated across a zone boundary > 48 times; evenly thin interior transitions.
        let mut selected: Vec<usize> = keep
            .iter()
            .enumerate()
            .filter_map(|(i, &b)| if b { Some(i) } else { None })
            .collect();
        let mut reduced = Vec::with_capacity(MAX_ROUTE_POINTS);
        for slot in 0..MAX_ROUTE_POINTS {
            let pos = (slot * (selected.len() - 1)) / (MAX_ROUTE_POINTS - 1);
            reduced.push(selected[pos]);
        }
        selected = reduced;
        selected.sort_unstable();
        selected.dedup();
        return selected.into_iter().map(|i| points[i].clone()).collect();
    }

    points
        .into_iter()
        .enumerate()
        .filter_map(|(i, p)| if keep[i] { Some(p) } else { None })
        .collect()
}

fn is_unnecessary_reload(weapon: &str, clip1: Option<i32>) -> bool {
    let Some(c) = clip1 else {
        return false;
    };
    let w = normalize_weapon_name(weapon);
    let cap = match w.as_str() {
        "ak47" | "m4a1" | "galilar" => 30,
        "m4a1_silencer" | "famas" | "glock" | "tec9" => 20,
        "aug" | "sg556" | "mp9" | "mac10" | "mp7" | "mp5sd" => 30,
        "ump45" => 25,
        "p90" => 50,
        "bizon" => 64,
        "usp_silencer" | "hkp2000" | "p250" => 12,
        "fiveseven" => 20,
        "elite" => 30,
        "deagle" => 7,
        "awp" => 5,
        "ssg08" => 10,
        _ => return false,
    };
    c >= (cap / 2).max(4)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_match_metrics(
    map_name: &str,
    _tick_rate: f32,
    players_meta: &[RawPlayerIdentity],
    rounds: &mut [RoundSummary],
    raw_deaths: &[RawDeathRecord],
    raw_fires: &[RawFireRecord],
    raw_hurts: &[RawHurtRecord],
    raw_bullets: &[RawBulletDamageRecord],
    raw_reloads: &[RawReloadRecord],
    raw_blinds: &[RawBlindRecord],
    utility_events: &mut [UtilityEvent],
    duel_agg: &BTreeMap<String, PlayerDuelAggregate>,
    raw_paths: BTreeMap<(String, u8), RoundPath>,
    nearest_teammate_on_death: &BTreeMap<(u8, u32, String), f32>,
    flash_assists_by_player: &BTreeMap<String, u16>,
    assists_by_player_round: &BTreeMap<(String, u8), u8>,
    plants_by_player: &BTreeMap<String, u8>,
    defuses_by_player: &BTreeMap<String, u8>,
) -> (Vec<PlayerMatchStats>, Vec<KillEvent>) {
    // 1. Complete economy classification (loss bonus ladder, buy types, error flags)
    analyze_match_economy(rounds);

    // Build quick round lookup by round number
    let round_idx_by_no: BTreeMap<u8, usize> = rounds
        .iter()
        .enumerate()
        .map(|(i, r)| (r.round, i))
        .collect();

    // 2. Convert RawDeathRecord -> KillEvent, compute opening, trades (3.5s), untraded solo (900u), eco weights
    let mut kills: Vec<KillEvent> = Vec::with_capacity(raw_deaths.len());
    for d in raw_deaths {
        if d.attacker_sid.is_empty()
            || d.victim_sid.is_empty()
            || d.attacker_sid == d.victim_sid
            || d.attacker_side == d.victim_side
            || d.attacker_side == TeamSide::Unknown
            || d.victim_side == TeamSide::Unknown
        {
            continue;
        }
        let (att_equip, vic_equip) = round_idx_by_no
            .get(&d.round)
            .map(|&ri| {
                let r = &rounds[ri];
                let ae = r
                    .player_round_money
                    .get(&d.attacker_sid)
                    .map_or(2000, |e| e.equip_value);
                let ve = r
                    .player_round_money
                    .get(&d.victim_sid)
                    .map_or(2000, |e| e.equip_value);
                (ae, ve)
            })
            .unwrap_or((2000, 2000));

        kills.push(KillEvent {
            round: d.round,
            tick: d.tick,
            time_sec: round2(d.time_sec),
            attacker_steam_id: d.attacker_sid.clone(),
            attacker_name: d.attacker_name.clone(),
            attacker_side: d.attacker_side,
            attacker_pos: d.attacker_pos,
            attacker_angles: d.attacker_angles,
            victim_steam_id: d.victim_sid.clone(),
            victim_name: d.victim_name.clone(),
            victim_side: d.victim_side,
            victim_pos: d.victim_pos,
            victim_zone: if d.victim_zone.is_empty() {
                "Bilinmeyen bölge".to_string()
            } else {
                d.victim_zone.clone()
            },
            weapon: normalize_weapon_name(&d.weapon),
            headshot: d.headshot,
            through_smoke: d.through_smoke,
            wallbang: d.wallbang,
            attacker_blind: d.attacker_blind,
            victim_blind: d.victim_blind,
            noscope: d.noscope,
            is_opening: false,
            is_trade: false,
            is_traded_death: false,
            is_untraded_solo: false,
            distance_units: round1(d.distance_units),
            eco_weight: round2(eco_weight(att_equip, vic_equip)),
            round_swing: 0.0,
        });
    }
    kills.sort_by_key(|k| (k.round, k.tick));

    // Mark openings, trades (3.5s), untraded solo (>900u), and update RoundSummary opening info
    let mut kill_indices_by_round: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
    for (idx, k) in kills.iter().enumerate() {
        kill_indices_by_round.entry(k.round).or_default().push(idx);
    }

    for (&round_no, idxs) in &kill_indices_by_round {
        if let Some(&first_idx) = idxs.first() {
            kills[first_idx].is_opening = true;
            if let Some(&ri) = round_idx_by_no.get(&round_no) {
                rounds[ri].opening_killer = Some(kills[first_idx].attacker_steam_id.clone());
                rounds[ri].opening_victim = Some(kills[first_idx].victim_steam_id.clone());
                rounds[ri].opening_side = kills[first_idx].attacker_side;
                rounds[ri].opening_zone = kills[first_idx].victim_zone.clone();
                rounds[ri].opening_time_sec = kills[first_idx].time_sec;
            }
        }

        // Trade detection: 3.5s window
        for a_pos in 0..idxs.len() {
            let i = idxs[a_pos];
            let death_time = kills[i].time_sec;
            let death_tick = kills[i].tick;
            let killer_sid = kills[i].attacker_steam_id.clone();
            let victim_side = kills[i].victim_side;

            let mut trader_idx: Option<usize> = None;
            for &j in &idxs[(a_pos + 1)..] {
                let dt = kills[j].time_sec - death_time;
                if dt > TRADE_WINDOW_SECS {
                    break;
                }
                if kills[j].tick > death_tick
                    && kills[j].victim_steam_id == killer_sid
                    && kills[j].attacker_side == victim_side
                {
                    trader_idx = Some(j);
                    break;
                }
            }
            if let Some(j) = trader_idx {
                kills[i].is_traded_death = true;
                kills[j].is_trade = true;
            } else {
                let nearest = nearest_teammate_on_death
                    .get(&(round_no, death_tick, kills[i].victim_steam_id.clone()))
                    .copied();
                if nearest.is_none_or(|d| d > UNTRADED_SOLO_DIST) {
                    kills[i].is_untraded_solo = true;
                }
            }
        }
    }

    // 3. Round Swing calculation + per-round economy stats update (kills, assists, damage, survived, traded, passive_save, kast_hit)
    // First track clutches per (round, side)
    let mut clutches_won_map: BTreeMap<String, [u8; 5]> = BTreeMap::new();
    let mut clutches_att_map: BTreeMap<String, [u8; 5]> = BTreeMap::new();

    for r in rounds.iter_mut() {
        let round_no = r.round;
        let idxs = kill_indices_by_round.get(&round_no).cloned().unwrap_or_default();

        let mut ct_alive: Vec<String> = r
            .player_round_money
            .iter()
            .filter_map(|(sid, e)| (e.side == TeamSide::CT).then(|| sid.clone()))
            .collect();
        let mut t_alive: Vec<String> = r
            .player_round_money
            .iter()
            .filter_map(|(sid, e)| (e.side == TeamSide::T).then(|| sid.clone()))
            .collect();

        // Fallback if player_round_money didn't populate all players
        if ct_alive.is_empty() && t_alive.is_empty() {
            for p in players_meta {
                let side = if r.swapped_sides {
                    p.start_team.opposite()
                } else {
                    p.start_team
                };
                match side {
                    TeamSide::CT => ct_alive.push(p.steam_id.clone()),
                    TeamSide::T => t_alive.push(p.steam_id.clone()),
                    TeamSide::Unknown => {}
                }
            }
        }

        let mut t_clutch_recorded = false;
        let mut ct_clutch_recorded = false;
        let mut bomb_is_planted = false;
        let plant_time = r.bomb_plant_time_sec;

        // Helper to detect 1vN clutch start
        let check_clutch = |t_list: &[String],
                            ct_list: &[String],
                            t_done: &mut bool,
                            ct_done: &mut bool,
                            winner: TeamSide,
                            won_m: &mut BTreeMap<String, [u8; 5]>,
                            att_m: &mut BTreeMap<String, [u8; 5]>| {
            if !*t_done && t_list.len() == 1 && !ct_list.is_empty() {
                *t_done = true;
                let n = ct_list.len().clamp(1, 5) - 1;
                let sid = &t_list[0];
                att_m.entry(sid.clone()).or_default()[n] += 1;
                if winner == TeamSide::T {
                    won_m.entry(sid.clone()).or_default()[n] += 1;
                }
            }
            if !*ct_done && ct_list.len() == 1 && !t_list.is_empty() {
                *ct_done = true;
                let n = t_list.len().clamp(1, 5) - 1;
                let sid = &ct_list[0];
                att_m.entry(sid.clone()).or_default()[n] += 1;
                if winner == TeamSide::CT {
                    won_m.entry(sid.clone()).or_default()[n] += 1;
                }
            }
        };

        for &ki in &idxs {
            let k = &mut kills[ki];
            if let Some(pt) = plant_time {
                if r.bomb_planted && k.time_sec >= pt {
                    bomb_is_planted = true;
                }
            }

            let t_cnt = t_alive.len() as u8;
            let ct_cnt = ct_alive.len() as u8;
            let p_before = win_prob_for_side(k.attacker_side, t_cnt, ct_cnt, bomb_is_planted);

            match k.victim_side {
                TeamSide::T => t_alive.retain(|s| s != &k.victim_steam_id),
                TeamSide::CT => ct_alive.retain(|s| s != &k.victim_steam_id),
                TeamSide::Unknown => {}
            }

            let p_after = win_prob_for_side(
                k.attacker_side,
                t_alive.len() as u8,
                ct_alive.len() as u8,
                bomb_is_planted,
            );
            let swing = (p_after - p_before).max(0.0);
            k.round_swing = round2(swing);

            if let Some(entry) = r.player_round_money.get_mut(&k.attacker_steam_id) {
                entry.kills = entry.kills.saturating_add(1);
                if r.winner == k.attacker_side {
                    entry.round_swing += swing;
                }
            }
            if let Some(entry) = r.player_round_money.get_mut(&k.victim_steam_id) {
                entry.survived = false;
                if k.is_traded_death {
                    entry.traded = true;
                }
            }

            check_clutch(
                &t_alive,
                &ct_alive,
                &mut t_clutch_recorded,
                &mut ct_clutch_recorded,
                r.winner,
                &mut clutches_won_map,
                &mut clutches_att_map,
            );
        }

        // Accumulate round damage and assists onto RoundEconomyEntry
        for h in raw_hurts {
            if h.round != round_no
                || h.attacker_sid.is_empty()
                || h.attacker_sid == h.victim_sid
                || h.attacker_side == h.victim_side
            {
                continue;
            }
            if let Some(entry) = r.player_round_money.get_mut(&h.attacker_sid) {
                entry.damage = entry.damage.saturating_add(u32::from(h.actual_dmg));
            }
        }

        for (sid, entry) in r.player_round_money.iter_mut() {
            let a = assists_by_player_round
                .get(&(sid.clone(), round_no))
                .copied()
                .unwrap_or(0);
            entry.assists = a;

            // Passive Save Nerf check:
            // Survived a lost round while bomb was planted, >1800u from bomb with <20s left & 0 damage
            if entry.survived && r.winner != TeamSide::Unknown && entry.side != r.winner {
                if let (true, Some(bpos), Some(psec)) =
                    (r.bomb_planted, r.bomb_plant_pos, r.bomb_plant_time_sec)
                {
                    let late_window_start = psec + (BOMB_TIMER_SECS - 20.0);
                    if entry.damage == 0 && entry.kills == 0 && (r.duration_secs >= late_window_start || r.bomb_exploded) {
                        if let Some(path) = raw_paths.get(&(sid.clone(), round_no)) {
                            let late_pts: Vec<&PathPoint> = path
                                .points
                                .iter()
                                .filter(|pt| pt.time_sec >= late_window_start)
                                .collect();
                            let min_dist = if !late_pts.is_empty() {
                                late_pts
                                    .iter()
                                    .map(|pt| dist_2d([pt.x, pt.y, pt.z], bpos))
                                    .fold(f32::INFINITY, f32::min)
                            } else if let Some(last) = path.points.last() {
                                dist_2d([last.x, last.y, last.z], bpos)
                            } else {
                                0.0
                            };
                            if min_dist > PASSIVE_SAVE_BOMB_DIST {
                                entry.passive_save = true;
                            }
                        }
                    }
                }
            }

            entry.kast_hit = entry.kills > 0 || entry.assists > 0 || entry.survived || entry.traded;
        }
    }

    // 4. Match bullet_damage to weapon_fire on attacker + tick (with +-1 tick fallback if needed)
    let mut bullet_by_att_tick: BTreeMap<(String, u32), usize> = BTreeMap::new();
    for b in raw_bullets {
        if !b.attacker_sid.is_empty() {
            *bullet_by_att_tick
                .entry((b.attacker_sid.clone(), b.tick))
                .or_insert(0) += 1;
        }
    }

    // Also attach enemy blind stats onto UtilityEvent
    let mut blind_by_flasher_tick: BTreeMap<(String, u32), (u8, u8, f32, f32)> = BTreeMap::new();
    for bl in raw_blinds {
        if bl.attacker_sid.is_empty() {
            continue;
        }
        let e = blind_by_flasher_tick
            .entry((bl.attacker_sid.clone(), bl.tick))
            .or_insert((0, 0, 0.0, 0.0));
        if bl.attacker_side != bl.victim_side && bl.victim_side != TeamSide::Unknown {
            e.0 = e.0.saturating_add(1);
            e.2 += bl.duration_secs;
        } else if bl.attacker_side == bl.victim_side && bl.attacker_sid != bl.victim_sid {
            e.1 = e.1.saturating_add(1);
            e.3 += bl.duration_secs;
        }
    }

    for u in utility_events.iter_mut() {
        if u.kind == UtilityKind::Flash {
            // Blinds occur within ~2 ticks of flashbang_detonate
            for dt in 0..=2u32 {
                if let Some(&(eb, tb, es, ts)) =
                    blind_by_flasher_tick.get(&(u.thrower_steam_id.clone(), u.tick + dt))
                {
                    u.enemies_blinded = u.enemies_blinded.saturating_add(eb);
                    u.teammates_blinded = u.teammates_blinded.saturating_add(tb);
                    u.blind_duration_secs += es;
                    u.team_blind_secs += ts;
                }
            }
        }
    }

    // Group route paths by player
    let mut paths_by_player: BTreeMap<String, BTreeMap<u8, RoundPath>> = BTreeMap::new();
    for ((sid, rno), mut rp) in raw_paths {
        rp.points = compact_route_points(rp.points);
        paths_by_player.entry(sid).or_default().insert(rno, rp);
    }

    // 5. Build comprehensive PlayerMatchStats for every player
    let mut player_stats: Vec<PlayerMatchStats> = Vec::with_capacity(players_meta.len());
    let total_match_rounds = rounds.len() as u16;

    for pm in players_meta {
        let sid = &pm.steam_id;

        // Round participation
        let mut rounds_played = 0u16;
        let mut kast_rounds = 0u16;
        let mut effective_kast_rounds = 0u16;
        let mut survived_rounds = 0u16;
        let mut passive_saves = 0u16;
        let mut win_swing_total = 0.0f32;
        let mut multi_2k = 0u16;
        let mut multi_3k = 0u16;
        let mut multi_4k = 0u16;
        let mut multi_5k = 0u16;
        let mut unused_util_sum = 0u64;
        let mut death_money_cnt = 0u32;
        let mut deaths_with_high_util = 0u16;
        let mut deaths_holding_grenade = 0u16;

        let mut ct_rounds = 0u16;
        let mut t_rounds = 0u16;
        let mut ct_kast_rounds = 0u16;
        let mut t_kast_rounds = 0u16;
        let mut ct_survived = 0u16;
        let mut t_survived = 0u16;

        let mut total_deaths_in_rounds = 0u16;
        let mut ct_deaths_in_rounds = 0u16;
        let mut t_deaths_in_rounds = 0u16;

        for r in rounds.iter() {
            if let Some(entry) = r.player_round_money.get(sid) {
                rounds_played += 1;
                if entry.survived {
                    survived_rounds += 1;
                } else {
                    total_deaths_in_rounds += 1;
                    match entry.side {
                        TeamSide::CT => ct_deaths_in_rounds += 1,
                        TeamSide::T => t_deaths_in_rounds += 1,
                        TeamSide::Unknown => {}
                    }
                }
                if entry.passive_save {
                    passive_saves += 1;
                }
                if entry.kast_hit {
                    kast_rounds += 1;
                }
                let effective_hit = entry.kills > 0
                    || entry.assists > 0
                    || entry.traded
                    || (entry.survived && !entry.passive_save);
                if effective_hit {
                    effective_kast_rounds += 1;
                }
                win_swing_total += entry.round_swing;

                match entry.kills {
                    2 => multi_2k += 1,
                    3 => multi_3k += 1,
                    4 => multi_4k += 1,
                    n if n >= 5 => multi_5k += 1,
                    _ => {}
                }

                if !entry.survived {
                    death_money_cnt += 1;
                    unused_util_sum += u64::from(entry.unused_util_value_on_death);
                    if entry.unused_util_value_on_death >= 600 {
                        deaths_with_high_util += 1;
                    }
                    if entry.died_holding_grenade {
                        deaths_holding_grenade += 1;
                    }
                }

                match entry.side {
                    TeamSide::CT => {
                        ct_rounds += 1;
                        if entry.kast_hit {
                            ct_kast_rounds += 1;
                        }
                        if entry.survived {
                            ct_survived += 1;
                        }
                    }
                    TeamSide::T => {
                        t_rounds += 1;
                        if entry.kast_hit {
                            t_kast_rounds += 1;
                        }
                        if entry.survived {
                            t_survived += 1;
                        }
                    }
                    TeamSide::Unknown => {}
                }
            }
        }
        if rounds_played == 0 {
            rounds_played = total_match_rounds;
        }
        let rp_f = f32::from(rounds_played.max(1));

        let my_kills: Vec<&KillEvent> = kills
            .iter()
            .filter(|k| k.attacker_steam_id == *sid)
            .collect();
        let my_deaths: Vec<&KillEvent> = kills
            .iter()
            .filter(|k| k.victim_steam_id == *sid)
            .collect();

        let kills_cnt = my_kills.len() as u16;
        let deaths_cnt = total_deaths_in_rounds.max(my_deaths.len() as u16);
        let hs_kills = my_kills.iter().filter(|k| k.headshot).count() as u16;
        let opening_kills = my_kills.iter().filter(|k| k.is_opening).count() as u16;
        let opening_deaths = my_deaths.iter().filter(|k| k.is_opening).count() as u16;
        let opening_attempts = opening_kills + opening_deaths;
        let trade_kills = my_kills.iter().filter(|k| k.is_trade).count() as u16;
        let traded_deaths = my_deaths.iter().filter(|k| k.is_traded_death).count() as u16;
        let untraded_solo_deaths = my_deaths.iter().filter(|k| k.is_untraded_solo).count() as u16;

        let assists_cnt: u16 = assists_by_player_round
            .iter()
            .filter_map(|((p, _), &c)| if p == sid { Some(u16::from(c)) } else { None })
            .sum();
        let flash_assists = flash_assists_by_player.get(sid).copied().unwrap_or(0);

        // Damage & Eco-adjusted Damage + Hitbox Breakdown
        let mut total_damage = 0u32;
        let mut eco_weighted_dmg = 0.0f32;
        let mut ct_damage = 0u32;
        let mut t_damage = 0u32;
        let mut utility_damage = 0u32;
        let mut util_impact_rounds = BTreeSet::new();
        let mut hitbox = HitboxBreakdown::default();

        // Map hurt events for shots/weapons matching
        let mut hurt_by_att_tick: BTreeMap<(String, u32), Vec<&RawHurtRecord>> = BTreeMap::new();
        for h in raw_hurts {
            if h.attacker_sid != *sid
                || h.victim_sid == *sid
                || h.attacker_side == h.victim_side
                || h.victim_side == TeamSide::Unknown
            {
                continue;
            }
            hurt_by_att_tick
                .entry((h.attacker_sid.clone(), h.tick))
                .or_default()
                .push(h);

            let dmg = u32::from(h.actual_dmg);
            total_damage += dmg;
            match h.attacker_side {
                TeamSide::CT => ct_damage += dmg,
                TeamSide::T => t_damage += dmg,
                TeamSide::Unknown => {}
            }

            let (ae, ve) = round_idx_by_no
                .get(&h.round)
                .map(|&ri| {
                    let r = &rounds[ri];
                    (
                        r.player_round_money
                            .get(&h.attacker_sid)
                            .map_or(2000, |e| e.equip_value),
                        r.player_round_money
                            .get(&h.victim_sid)
                            .map_or(2000, |e| e.equip_value),
                    )
                })
                .unwrap_or((2000, 2000));
            eco_weighted_dmg += (dmg as f32) * eco_weight(ae, ve);

            if is_gun(&h.weapon) {
                match h.hitgroup {
                    1 => {
                        hitbox.head_hits += 1;
                        hitbox.head_dmg += dmg;
                    }
                    2 => {
                        hitbox.chest_hits += 1;
                        hitbox.chest_dmg += dmg;
                    }
                    3 => {
                        hitbox.stomach_hits += 1;
                        hitbox.stomach_dmg += dmg;
                    }
                    4 | 5 => {
                        hitbox.arms_hits += 1;
                        hitbox.arms_dmg += dmg;
                    }
                    6 | 7 => {
                        hitbox.legs_hits += 1;
                        hitbox.legs_dmg += dmg;
                    }
                    _ => {
                        hitbox.chest_hits += 1;
                        hitbox.chest_dmg += dmg;
                    }
                }
            } else if !h.weapon.contains("knife") && !h.weapon.contains("taser") {
                utility_damage += dmg;
                util_impact_rounds.insert(h.round);
            }
        }

        let eco_weighted_kills: f32 = my_kills.iter().map(|k| k.eco_weight).sum();
        let eco_weighted_deaths: f32 = my_deaths.iter().map(|k| k.eco_weight).sum();
        let eco_adjusted_kd = if deaths_cnt == 0 {
            round2(eco_weighted_kills)
        } else {
            round2(eco_weighted_kills / eco_weighted_deaths.max(0.5))
        };
        let adr = round1(total_damage as f32 / rp_f);
        let eco_adjusted_adr = round1(eco_weighted_dmg / rp_f);
        let kast_pct = round1(f32::from(kast_rounds) * 100.0 / rp_f);
        let effective_kast_pct = f32::from(effective_kast_rounds) * 100.0 / rp_f;
        let survival_pct = round1(f32::from(survived_rounds) * 100.0 / rp_f);

        let kpr = f32::from(kills_cnt) / rp_f;
        let dpr = f32::from(deaths_cnt) / rp_f;
        let apr = f32::from(assists_cnt) / rp_f;
        let impact = round2((2.13 * kpr + 0.42 * apr - 0.41).max(0.0));
        let rating_2_0 = round2(
            (0.0073 * kast_pct
                + 0.3591 * kpr
                - 0.5329 * dpr
                + 0.2372 * impact
                + 0.0032 * adr
                + 0.1587)
                .max(0.0),
        );

        let eco_kpr = eco_weighted_kills / rp_f;
        let eco_dpr = eco_weighted_deaths / rp_f;
        let win_swing_per_round = win_swing_total / rp_f;
        let round_swing = round2(win_swing_per_round * 100.0);
        let rating_2_1 = round2(
            (0.0073 * effective_kast_pct
                + 0.3591 * (0.45 * kpr + 0.55 * eco_kpr)
                - 0.5329 * (0.55 * dpr + 0.45 * eco_dpr)
                + 0.2372 * impact
                + 0.0032 * (0.45 * adr + 0.55 * eco_adjusted_adr)
                + 0.1587
                + (win_swing_per_round - 0.06) * 0.85
                - (f32::from(passive_saves) / rp_f) * 0.18)
                .max(0.0),
        );

        // Aim & Movement mechanics + Weapon stats
        let my_fires: Vec<&RawFireRecord> = raw_fires
            .iter()
            .filter(|f| f.shooter_sid == *sid && is_gun(&f.weapon))
            .collect();

        let mut total_shots = 0u32;
        let mut stable_shots = 0u32;
        let mut moving_shots = 0u32;
        let mut airborne_shots = 0u32;
        let mut ct_stable = 0u32;
        let mut ct_shots = 0u32;
        let mut t_stable = 0u32;
        let mut t_shots = 0u32;
        let mut early_spray_shots = 0u32;
        let mut early_spray_hits = 0u32;
        let mut late_spray_shots = 0u32;
        let mut late_spray_hits = 0u32;

        let mut class_mov: [(u32, u32, u32); 6] = [(0, 0, 0); 6];
        let class_idx = |wc: WeaponClass| -> usize {
            match wc {
                WeaponClass::Rifle => 0,
                WeaponClass::Sniper => 1,
                WeaponClass::Pistol => 2,
                WeaponClass::Smg => 3,
                WeaponClass::Shotgun => 4,
                WeaponClass::Other => 5,
            }
        };
        let classes_order = [
            WeaponClass::Rifle,
            WeaponClass::Sniper,
            WeaponClass::Pistol,
            WeaponClass::Smg,
            WeaponClass::Shotgun,
            WeaponClass::Other,
        ];
        struct WepAgg {
            shots: u32,
            hits: u32,
            moving_shots: u32,
            kills: u16,
            headshots: u16,
            damage: u32,
            dist_sum: f32,
            dist_cnt: u32,
        }
        let mut wep_map: BTreeMap<String, WepAgg> = BTreeMap::new();

        for f in &my_fires {
            total_shots += 1;
            let wname = normalize_weapon_name(&f.weapon);
            let wclass = weapon_class(&wname);
            let max_spd = weapon_max_speed(&wname);
            let is_moving = f.shooter_airborne || f.shooter_speed > 0.34 * max_spd;

            if f.shooter_airborne {
                airborne_shots += 1;
            }
            if is_moving {
                moving_shots += 1;
            } else {
                stable_shots += 1;
            }
            match f.shooter_side {
                TeamSide::CT => {
                    ct_shots += 1;
                    if !is_moving {
                        ct_stable += 1;
                    }
                }
                TeamSide::T => {
                    t_shots += 1;
                    if !is_moving {
                        t_stable += 1;
                    }
                }
                TeamSide::Unknown => {}
            }

            let cm = &mut class_mov[class_idx(wclass)];
            cm.0 += 1;
            if is_moving {
                cm.2 += 1;
            } else {
                cm.1 += 1;
            }

            // Bullet hit match via bullet_damage or player_hurt on same tick (or +1 tick subtick)
            let is_hit = bullet_by_att_tick
                .get(&(sid.clone(), f.tick))
                .copied()
                .unwrap_or(0)
                > 0
                || hurt_by_att_tick.contains_key(&(sid.clone(), f.tick))
                || bullet_by_att_tick
                    .get(&(sid.clone(), f.tick + 1))
                    .copied()
                    .unwrap_or(0)
                    > 0;

            if f.shots_fired <= 2 {
                early_spray_shots += 1;
                if is_hit {
                    early_spray_hits += 1;
                }
            } else {
                late_spray_shots += 1;
                if is_hit {
                    late_spray_hits += 1;
                }
            }

            let wa = wep_map.entry(wname).or_insert(WepAgg {
                shots: 0,
                hits: 0,
                moving_shots: 0,
                kills: 0,
                headshots: 0,
                damage: 0,
                dist_sum: 0.0,
                dist_cnt: 0,
            });
            wa.shots += 1;
            if is_hit {
                wa.hits += 1;
            }
            if is_moving {
                wa.moving_shots += 1;
            }
        }

        for k in &my_kills {
            let wa = wep_map.entry(k.weapon.clone()).or_insert(WepAgg {
                shots: 0,
                hits: 0,
                moving_shots: 0,
                kills: 0,
                headshots: 0,
                damage: 0,
                dist_sum: 0.0,
                dist_cnt: 0,
            });
            wa.kills += 1;
            if k.headshot {
                wa.headshots += 1;
            }
            if k.distance_units > 0.0 {
                wa.dist_sum += k.distance_units;
                wa.dist_cnt += 1;
            }
        }
        for h in raw_hurts {
            if h.attacker_sid == *sid
                && h.victim_sid != *sid
                && h.attacker_side != h.victim_side
                && is_gun(&h.weapon)
            {
                let wname = normalize_weapon_name(&h.weapon);
                let wa = wep_map.entry(wname).or_insert(WepAgg {
                    shots: 0,
                    hits: 0,
                    moving_shots: 0,
                    kills: 0,
                    headshots: 0,
                    damage: 0,
                    dist_sum: 0.0,
                    dist_cnt: 0,
                });
                wa.damage += u32::from(h.actual_dmg);
            }
        }

        let weapon_class_movement: Vec<WeaponClassMovement> = classes_order
            .into_iter()
            .filter_map(|class| {
                let (shots, stable, moving) = class_mov[class_idx(class)];
                if shots == 0 {
                    return None;
                }
                Some(WeaponClassMovement {
                    class,
                    shots,
                    stable_shots: stable,
                    moving_shots: moving,
                    counter_strafe_pct: round1(stable as f32 * 100.0 / shots as f32),
                    moving_shot_pct: round1(moving as f32 * 100.0 / shots as f32),
                })
            })
            .collect();

        let mut weapons: Vec<WeaponStats> = wep_map
            .into_iter()
            .filter(|(w, _)| is_gun(w))
            .map(|(w, a)| WeaponStats {
                class: weapon_class(&w),
                weapon: w,
                kills: a.kills,
                headshots: a.headshots,
                hs_pct: if a.kills > 0 {
                    round1(f32::from(a.headshots) * 100.0 / f32::from(a.kills))
                } else {
                    0.0
                },
                damage: a.damage,
                shots: a.shots,
                hits: a.hits,
                accuracy_pct: if a.shots > 0 {
                    round1(a.hits as f32 * 100.0 / a.shots as f32)
                } else {
                    0.0
                },
                moving_shot_pct: if a.shots > 0 {
                    round1(a.moving_shots as f32 * 100.0 / a.shots as f32)
                } else {
                    0.0
                },
                avg_distance: if a.dist_cnt > 0 {
                    round1(a.dist_sum / a.dist_cnt as f32)
                } else {
                    0.0
                },
                efficiency: if a.shots > 0 {
                    round1(a.damage as f32 / a.shots as f32)
                } else {
                    0.0
                },
            })
            .collect();
        weapons.sort_by(|a, b| {
            b.kills
                .cmp(&a.kills)
                .then_with(|| b.damage.cmp(&a.damage))
                .then_with(|| b.shots.cmp(&a.shots))
        });
        weapons.truncate(12);

        // Head & body angular error on kills
        let mut head_errs = Vec::new();
        let mut body_errs = Vec::new();
        for d in raw_deaths.iter().filter(|d| {
            d.attacker_sid == *sid
                && d.victim_sid != *sid
                && d.attacker_side != d.victim_side
                && is_gun(&d.weapon)
        }) {
            let a_eye = [
                d.attacker_pos[0],
                d.attacker_pos[1],
                d.attacker_pos[2] + d.attacker_eye_z,
            ];
            let v_head = [
                d.victim_pos[0],
                d.victim_pos[1],
                d.victim_pos[2] + 64.0 - 18.0 * d.victim_duck,
            ];
            let v_body = [
                d.victim_pos[0],
                d.victim_pos[1],
                d.victim_pos[2] + 40.0 - 12.0 * d.victim_duck,
            ];
            let he = ray_angle_error_deg(a_eye, d.attacker_angles, v_head);
            let be = ray_angle_error_deg(a_eye, d.attacker_angles, v_body);
            if he < 45.0 {
                head_errs.push(he);
            }
            if be < 45.0 {
                body_errs.push(be);
            }
        }
        let head_samples = head_errs.len() as u32;
        let head_error_deg = round2(median_f32(&mut head_errs));
        let body_error_deg = round2(median_f32(&mut body_errs));

        // TTD & mutual duel metrics from duels.rs
        let d_agg = duel_agg.get(sid);
        let mut ttd_vals = d_agg.map_or_else(Vec::new, |a| a.ttd_samples_ms.clone());
        let ttd_samples = ttd_vals.len() as u32;
        let avg_ttd_ms = if ttd_samples > 0 {
            round1(ttd_vals.iter().sum::<f32>() / ttd_samples as f32)
        } else {
            0.0
        };
        let median_ttd_ms = round1(median_f32(&mut ttd_vals));
        let fast_reaction_pct = if ttd_samples > 0 {
            let fast = ttd_vals.iter().filter(|&&v| v <= 250.0).count();
            round1(fast as f32 * 100.0 / ttd_samples as f32)
        } else {
            0.0
        };
        let mutual_duels = d_agg.map_or(0, |a| a.mutual_duels);
        let mutual_duels_won = d_agg.map_or(0, |a| a.mutual_duels_won);
        let mutual_duel_win_pct = if mutual_duels > 0 {
            round1(mutual_duels_won as f32 * 100.0 / mutual_duels as f32)
        } else {
            0.0
        };

        let unnecessary_reloads = raw_reloads
            .iter()
            .filter(|r| r.player_sid == *sid && is_unnecessary_reload(&r.weapon, r.clip1))
            .count() as u32;

        let aim = AimMechanics {
            total_shots,
            counter_strafe_pct: if total_shots > 0 {
                round1(stable_shots as f32 * 100.0 / total_shots as f32)
            } else {
                0.0
            },
            moving_shot_pct: if total_shots > 0 {
                round1(moving_shots as f32 * 100.0 / total_shots as f32)
            } else {
                0.0
            },
            airborne_shots,
            weapon_class_movement,
            early_spray_shots,
            early_spray_hits,
            early_spray_acc_pct: if early_spray_shots > 0 {
                round1(early_spray_hits as f32 * 100.0 / early_spray_shots as f32)
            } else {
                0.0
            },
            late_spray_shots,
            late_spray_hits,
            late_spray_acc_pct: if late_spray_shots > 0 {
                round1(late_spray_hits as f32 * 100.0 / late_spray_shots as f32)
            } else {
                0.0
            },
            head_error_deg,
            body_error_deg,
            head_error_samples: head_samples,
            median_ttd_ms,
            avg_ttd_ms,
            fast_reaction_pct,
            ttd_samples,
            mutual_duels,
            mutual_duels_won,
            mutual_duel_win_pct,
            unnecessary_reloads,
        };

        // Utility stats
        let mut smokes_thrown = 0u16;
        let mut flashes_thrown = 0u16;
        let mut he_thrown = 0u16;
        let mut mollies_thrown = 0u16;
        let mut enemy_blind_secs = 0.0f32;
        let mut team_blind_secs = 0.0f32;
        for u in utility_events.iter().filter(|u| u.thrower_steam_id == *sid) {
            match u.kind {
                UtilityKind::Smoke => smokes_thrown += 1,
                UtilityKind::Flash => {
                    flashes_thrown += 1;
                    enemy_blind_secs += u.blind_duration_secs;
                    team_blind_secs += u.team_blind_secs;
                    if u.enemies_blinded > 0 {
                        util_impact_rounds.insert(u.round);
                    }
                }
                UtilityKind::HeGrenade => he_thrown += 1,
                UtilityKind::Molotov | UtilityKind::Incendiary => mollies_thrown += 1,
                UtilityKind::Decoy => {}
            }
        }
        let unflashed_deaths = my_deaths.iter().filter(|d| !d.victim_blind).count() as u16;
        let total_blind = enemy_blind_secs + team_blind_secs;
        let utility = UtilityStats {
            smokes_thrown,
            flashes_thrown,
            he_thrown,
            mollies_thrown,
            utility_damage,
            utility_damage_per_round: round1(utility_damage as f32 / rp_f),
            enemy_blind_secs: round1(enemy_blind_secs),
            team_blind_secs: round1(team_blind_secs),
            enemy_blind_per_flash: if flashes_thrown > 0 {
                round2(enemy_blind_secs / f32::from(flashes_thrown))
            } else {
                0.0
            },
            team_flash_ratio_pct: if total_blind > 0.01 {
                round1(team_blind_secs * 100.0 / total_blind)
            } else {
                0.0
            },
            flash_assists,
            unused_util_value_on_death_avg: if death_money_cnt > 0 {
                (unused_util_sum as f32 / death_money_cnt as f32).round()
            } else {
                0.0
            },
            deaths_with_high_util,
            deaths_holding_grenade,
            unflashed_deaths,
            effective_util_round_pct: round1(util_impact_rounds.len() as f32 * 100.0 / rp_f),
        };

        // Side splits
        let build_side_split = |side: TeamSide,
                                s_rounds: u16,
                                s_kast: u16,
                                s_deaths_override: u16,
                                s_dmg: u32,
                                s_shots: u32,
                                s_stable: u32| {
            let sk: Vec<&&KillEvent> = my_kills.iter().filter(|k| k.attacker_side == side).collect();
            let sd: Vec<&&KillEvent> = my_deaths.iter().filter(|k| k.victim_side == side).collect();
            let sk_cnt = sk.len() as u16;
            let sd_cnt = s_deaths_override.max(sd.len() as u16);
            let s_hs = sk.iter().filter(|k| k.headshot).count() as u16;
            let s_traded = sd.iter().filter(|k| k.is_traded_death).count() as u16;
            let s_open_k = sk.iter().filter(|k| k.is_opening).count() as u16;
            let s_open_d = sd.iter().filter(|k| k.is_opening).count() as u16;
            let s_assists: u16 = rounds
                .iter()
                .filter_map(|r| {
                    let e = r.player_round_money.get(sid)?;
                    (e.side == side).then_some(u16::from(e.assists))
                })
                .sum();
            let sr_f = f32::from(s_rounds.max(1));
            let s_adr = round1(s_dmg as f32 / sr_f);
            let s_kast_pct = round1(f32::from(s_kast) * 100.0 / sr_f);
            let s_kpr = f32::from(sk_cnt) / sr_f;
            let s_dpr = f32::from(sd_cnt) / sr_f;
            let s_apr = f32::from(s_assists) / sr_f;
            let s_imp = (2.13 * s_kpr + 0.42 * s_apr - 0.41).max(0.0);
            let s_rating = if s_rounds > 0 {
                round2(
                    (0.0073 * s_kast_pct
                        + 0.3591 * s_kpr
                        - 0.5329 * s_dpr
                        + 0.2372 * s_imp
                        + 0.0032 * s_adr
                        + 0.1587)
                        .max(0.0),
                )
            } else {
                0.0
            };

            let mut kzone: BTreeMap<&str, u16> = BTreeMap::new();
            for k in &sk {
                *kzone.entry(k.victim_zone.as_str()).or_insert(0) += 1;
            }
            let top_kill_zone = kzone
                .into_iter()
                .max_by_key(|&(_, c)| c)
                .map_or_else(String::new, |(z, _)| z.to_string());

            let mut dzone: BTreeMap<&str, u16> = BTreeMap::new();
            for d in &sd {
                *dzone.entry(d.victim_zone.as_str()).or_insert(0) += 1;
            }
            let top_death_zone = dzone
                .into_iter()
                .max_by_key(|&(_, c)| c)
                .map_or_else(String::new, |(z, _)| z.to_string());

            SideSplit {
                side,
                rounds: s_rounds,
                kills: sk_cnt,
                deaths: sd_cnt,
                assists: s_assists,
                damage: s_dmg,
                adr: s_adr,
                kast_pct: s_kast_pct,
                rating: s_rating,
                hs_pct: if sk_cnt > 0 {
                    round1(f32::from(s_hs) * 100.0 / f32::from(sk_cnt))
                } else {
                    0.0
                },
                counter_strafe_pct: if s_shots > 0 {
                    round1(s_stable as f32 * 100.0 / s_shots as f32)
                } else {
                    0.0
                },
                trade_pct: if sd_cnt > 0 {
                    round1(f32::from(s_traded) * 100.0 / f32::from(sd_cnt))
                } else {
                    0.0
                },
                opening_kills: s_open_k,
                opening_deaths: s_open_d,
                top_kill_zone,
                top_death_zone,
            }
        };

        let ct_side = build_side_split(TeamSide::CT, ct_rounds, ct_kast_rounds, ct_deaths_in_rounds, ct_damage, ct_shots, ct_stable);
        let t_side = build_side_split(TeamSide::T, t_rounds, t_kast_rounds, t_deaths_in_rounds, t_damage, t_shots, t_stable);

        let opening_win_pct = if opening_attempts > 0 {
            round1(f32::from(opening_kills) * 100.0 / f32::from(opening_attempts))
        } else {
            0.0
        };
        let opening_attempt_pct = round1(f32::from(opening_attempts) * 100.0 / rp_f);
        let trade_kill_pct = if kills_cnt > 0 {
            round1(f32::from(trade_kills) * 100.0 / f32::from(kills_cnt))
        } else {
            0.0
        };
        let traded_death_pct = if deaths_cnt > 0 {
            round1(f32::from(traded_deaths) * 100.0 / f32::from(deaths_cnt))
        } else {
            0.0
        };
        let untraded_solo_pct = if deaths_cnt > 0 {
            round1(f32::from(untraded_solo_deaths) * 100.0 / f32::from(deaths_cnt))
        } else {
            0.0
        };

        // Role auto-classifier
        let awp_kills: u16 = weapons
            .iter()
            .filter(|w| w.class == WeaponClass::Sniper)
            .map(|w| w.kills)
            .sum();
        let awp_share = if kills_cnt > 0 {
            f32::from(awp_kills) / f32::from(kills_cnt)
        } else {
            0.0
        };
        let (role, role_confidence) = classify_role(
            awp_share,
            opening_attempt_pct,
            opening_win_pct,
            untraded_solo_pct,
            utility.flash_assists,
            utility.utility_damage_per_round,
            f32::from(utility.flashes_thrown) / rp_f,
            ct_survived as f32 / f32::from(ct_rounds.max(1)),
            f32::from(assists_cnt) / rp_f,
            t_side.opening_deaths,
            t_side.kills,
            survival_pct,
            ct_side.rating,
            t_side.rating,
            kills_cnt,
        );

        let economy = build_player_economy_stats(sid, rounds);
        let route_paths: Vec<RoundPath> = paths_by_player
            .get(sid)
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();

        let _ = ct_survived;
        let _ = t_survived;

        player_stats.push(PlayerMatchStats {
            steam_id: sid.clone(),
            name: pm.name.clone(),
            start_team: pm.start_team,
            rounds_played,
            kills: kills_cnt,
            deaths: deaths_cnt,
            assists: assists_cnt,
            flash_assists,
            total_damage,
            adr,
            eco_adjusted_adr,
            eco_adjusted_kd,
            kast_pct,
            survival_pct,
            rating_2_0,
            rating_2_1,
            round_swing,
            impact,
            hs_kills,
            hs_pct: if kills_cnt > 0 {
                round1(f32::from(hs_kills) * 100.0 / f32::from(kills_cnt))
            } else {
                0.0
            },
            opening_kills,
            opening_deaths,
            opening_attempts,
            opening_win_pct,
            opening_attempt_pct,
            trade_kills,
            traded_deaths,
            trade_kill_pct,
            traded_death_pct,
            untraded_solo_deaths,
            untraded_solo_pct,
            passive_saves,
            multi_kills_2k: multi_2k,
            multi_kills_3k: multi_3k,
            multi_kills_4k: multi_4k,
            multi_kills_5k: multi_5k,
            clutches_won: clutches_won_map.get(sid).copied().unwrap_or([0; 5]),
            clutches_attempted: clutches_att_map.get(sid).copied().unwrap_or([0; 5]),
            role,
            role_confidence,
            plants: plants_by_player.get(sid).copied().unwrap_or(0),
            defuses: defuses_by_player.get(sid).copied().unwrap_or(0),
            aim,
            hitbox,
            utility,
            economy,
            ct_side,
            t_side,
            t_rules: Vec::new(),
            weapons,
            route_paths,
        });
    }

    // 6. Compute 10-rule T-Side scorecard for each player
    let t_rules_by_player = compute_t_side_rules(
        map_name,
        rounds,
        &kills,
        utility_events,
        &player_stats,
        &paths_by_player,
    );
    for ps in &mut player_stats {
        if let Some(rules) = t_rules_by_player.get(&ps.steam_id) {
            ps.t_rules = rules.clone();
        }
    }

    player_stats.sort_by(|a, b| {
        b.rating_2_1
            .partial_cmp(&a.rating_2_1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.kills.cmp(&a.kills))
    });

    (player_stats, kills)
}

#[allow(clippy::too_many_arguments)]
fn classify_role(
    awp_share: f32,
    opening_attempt_pct: f32,
    opening_win_pct: f32,
    untraded_solo_pct: f32,
    flash_assists: u16,
    util_dmg_per_round: f32,
    flashes_per_round: f32,
    ct_survival_rate: f32,
    assists_per_round: f32,
    t_opening_deaths: u16,
    t_kills: u16,
    survival_pct: f32,
    ct_rating: f32,
    t_rating: f32,
    total_kills: u16,
) -> (PlayerRole, f32) {
    if awp_share >= 0.25 {
        return (PlayerRole::Awper, (0.68 + awp_share * 0.5).min(0.95));
    }
    let entry_score = (opening_attempt_pct / 25.0) * 0.72 + (opening_win_pct / 60.0) * 0.28;
    let support_score = (f32::from(flash_assists) / 2.5) * 0.35
        + (util_dmg_per_round / 10.0) * 0.35
        + (flashes_per_round / 0.9) * 0.20
        + (assists_per_round / 0.35) * 0.10;
    let lurk_eligible =
        t_kills >= 3 && t_opening_deaths <= 1 && survival_pct >= 25.0 && opening_attempt_pct < 24.0;
    let lurk_score = if lurk_eligible {
        (untraded_solo_pct / 35.0) * 0.65 + ((24.0 - opening_attempt_pct) / 24.0) * 0.35
    } else {
        0.0
    };
    let anchor_score = if total_kills >= 4 {
        ct_survival_rate * 0.45
            + ((ct_rating / t_rating.max(0.4)).min(1.5) / 1.5) * 0.30
            + ((22.0 - opening_attempt_pct).max(0.0) / 22.0) * 0.25
    } else {
        0.0
    };
    let rotator_score = if total_kills >= 4 {
        (assists_per_round / 0.28) * 0.55 + (opening_attempt_pct / 25.0) * 0.45
    } else {
        0.0
    };

    let candidates = [
        (PlayerRole::Entry, entry_score),
        (PlayerRole::Support, support_score),
        (PlayerRole::Lurker, lurk_score),
        (PlayerRole::Anchor, anchor_score),
        (PlayerRole::Rotator, rotator_score),
    ];
    let (best_role, best_score) = candidates
        .into_iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or((PlayerRole::Flex, 0.5));

    if best_score < 0.62 {
        (PlayerRole::Flex, 0.60)
    } else {
        (best_role, (0.50 + best_score * 0.35).clamp(0.55, 0.94))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_route_points_preserves_transitions_and_bounds() {
        let mut pts = Vec::new();
        for i in 0..120 {
            let zone = if i == 40 {
                "Mid".to_string()
            } else if i == 80 {
                "A Site".to_string()
            } else if i < 40 {
                "T Spawn".to_string()
            } else if i < 80 {
                "Mid".to_string()
            } else {
                "A Site".to_string()
            };
            pts.push(PathPoint {
                time_sec: i as f32,
                x: i as f32,
                y: 0.0,
                z: 0.0,
                zone,
            });
        }
        let compacted = compact_route_points(pts);
        assert!(compacted.len() <= MAX_ROUTE_POINTS);
        assert_eq!(compacted.first().unwrap().time_sec, 0.0);
        assert_eq!(compacted.last().unwrap().time_sec, 119.0);
        assert!(compacted.iter().any(|p| p.zone == "Mid"));
        assert!(compacted.iter().any(|p| p.zone == "A Site"));
    }

    #[test]
    fn win_prob_monotonic_with_man_advantage_and_bomb() {
        let even = win_prob_t(3, 3, false);
        let up1 = win_prob_t(4, 3, false);
        let planted = win_prob_t(3, 3, true);
        assert!(up1 > even);
        assert!(planted > even);
        assert_eq!(win_prob_t(0, 2, false), 0.0);
        assert_eq!(win_prob_t(2, 0, false), 1.0);
    }
}
