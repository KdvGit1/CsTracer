use crate::demo::economy::normalize_weapon_name;
use crate::model::{DuelEncounter, DuelOutcome, DuelShot, TeamSide};
use std::collections::{BTreeMap, BTreeSet};

pub const SMOKE_RADIUS_UNITS: f32 = 144.0;
pub const SMOKE_CENTER_Z_OFFSET: f32 = 55.0;

#[derive(Debug, Clone)]
pub struct RawSmokeWindow {
    pub round: u8,
    pub entity_id: i32,
    pub start_tick: u32,
    pub end_tick: u32,
    pub center: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct RawFireRecord {
    pub round: u8,
    pub tick: u32,
    pub time_sec: f32,
    pub shooter_sid: String,
    pub shooter_name: String,
    pub shooter_side: TeamSide,
    pub shooter_pos: [f32; 3],
    pub shooter_eye_z: f32,
    pub shooter_angles: [f32; 2],
    pub shooter_speed: f32,
    pub shooter_airborne: bool,
    pub shots_fired: u32,
    pub weapon: String,
    pub zone: String,
    pub target_sid: Option<String>,
    pub target_eye_pos: Option<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub struct RawHurtRecord {
    pub round: u8,
    pub tick: u32,
    pub time_sec: f32,
    pub attacker_sid: String,
    pub attacker_name: String,
    pub attacker_side: TeamSide,
    pub attacker_pos: [f32; 3],
    pub attacker_eye_z: f32,
    pub attacker_angles: [f32; 2],
    pub victim_sid: String,
    pub victim_name: String,
    pub victim_side: TeamSide,
    pub victim_pos: [f32; 3],
    pub victim_eye_z: f32,
    pub victim_duck: f32,
    pub victim_angles: [f32; 2],
    pub zone: String,
    pub weapon: String,
    pub dmg_health: u16,
    pub actual_dmg: u16,
    pub hitgroup: u8,
    pub attacker_spotted_victim_onset: Option<u32>,
    pub spotted_censored: bool,
}

#[derive(Debug, Clone)]
pub struct RawBulletDamageRecord {
    pub round: u8,
    pub tick: u32,
    pub attacker_sid: String,
    pub victim_sid: String,
    pub distance: f32,
    pub in_air: bool,
}

#[derive(Debug, Clone)]
pub struct RawDeathRecord {
    pub round: u8,
    pub tick: u32,
    pub time_sec: f32,
    pub attacker_sid: String,
    pub attacker_name: String,
    pub attacker_side: TeamSide,
    pub attacker_pos: [f32; 3],
    pub attacker_eye_z: f32,
    pub attacker_angles: [f32; 2],
    pub victim_sid: String,
    pub victim_name: String,
    pub victim_side: TeamSide,
    pub victim_pos: [f32; 3],
    pub victim_eye_z: f32,
    pub victim_duck: f32,
    pub victim_angles: [f32; 2],
    pub attacker_zone: String,
    pub victim_zone: String,
    pub weapon: String,
    pub headshot: bool,
    pub through_smoke: bool,
    pub wallbang: bool,
    pub attacker_blind: bool,
    pub victim_blind: bool,
    pub noscope: bool,
    pub distance_units: f32,
    pub attacker_spotted_victim_onset: Option<u32>,
    pub victim_spotted_attacker_onset: Option<u32>,
    pub mutual_spotted: bool,
    pub unseen_death: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PlayerDuelAggregate {
    pub ttd_samples_ms: Vec<f32>,
    pub mutual_duels: u32,
    pub mutual_duels_won: u32,
}

pub fn hitgroup_label(hitgroup: u8) -> &'static str {
    match hitgroup {
        1 => "head",
        2 => "chest",
        3 => "stomach",
        4 | 5 => "arms",
        6 | 7 => "legs",
        _ => "body",
    }
}

/// Computes angular error in degrees between shooter's view ray `(pitch, yaw)` from
/// `eye_pos` and the vector toward `target_pos`.
pub fn ray_angle_error_deg(eye_pos: [f32; 3], angles: [f32; 2], target_pos: [f32; 3]) -> f32 {
    let dx = target_pos[0] - eye_pos[0];
    let dy = target_pos[1] - eye_pos[1];
    let dz = target_pos[2] - eye_pos[2];
    let d2 = (dx * dx + dy * dy).sqrt();
    if d2 < 1e-3 && dz.abs() < 1e-3 {
        return 0.0;
    }
    let target_yaw = dy.atan2(dx).to_degrees();
    let target_pitch = (-dz).atan2(d2.max(1e-3)).to_degrees();
    let mut dyaw = (angles[1] - target_yaw).rem_euclid(360.0);
    if dyaw > 180.0 {
        dyaw -= 360.0;
    }
    let dpitch = angles[0] - target_pitch;
    (dyaw * dyaw + dpitch * dpitch).sqrt()
}

pub fn dist_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

pub fn dist_2d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    (dx * dx + dy * dy).sqrt()
}

/// Segment-sphere intersection test (`radius = 144u` around active smoke cloud).
pub fn segment_intersects_sphere(
    start: [f32; 3],
    end: [f32; 3],
    center: [f32; 3],
    radius: f32,
) -> bool {
    let d = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let c = [center[0] - start[0], center[1] - start[1], center[2] - start[2]];
    let len_sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let t = if len_sq > 1e-6 {
        ((c[0] * d[0] + c[1] * d[1] + c[2] * d[2]) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = [
        c[0] - d[0] * t,
        c[1] - d[1] * t,
        c[2] - d[2] * t,
    ];
    let dist_sq = closest[0] * closest[0] + closest[1] * closest[1] + closest[2] * closest[2];
    dist_sq <= radius * radius
}

#[derive(Debug, Clone)]
enum ContactEventKind {
    Hurt(usize),
    Death(usize),
}

#[derive(Debug, Clone)]
struct ContactItem {
    round: u8,
    tick: u32,
    time_sec: f32,
    attacker_sid: String,
    victim_sid: String,
    kind: ContactEventKind,
}

/// Groups close-in-time enemy interactions into `DuelEncounter`s and aggregates
/// TTD + mutual duel win statistics per player.
pub fn build_duel_encounters(
    tick_rate: f32,
    fires: &[RawFireRecord],
    hurts: &[RawHurtRecord],
    deaths: &[RawDeathRecord],
    smokes: &[RawSmokeWindow],
) -> (Vec<DuelEncounter>, BTreeMap<String, PlayerDuelAggregate>) {
    let hz = if tick_rate > 1.0 { tick_rate } else { 64.0 };
    let window_ticks = (hz * 2.0).ceil() as u32;

    // Collect all enemy damage/death events sorted by tick
    let mut items: Vec<ContactItem> = Vec::with_capacity(hurts.len() + deaths.len());
    for (idx, h) in hurts.iter().enumerate() {
        if h.attacker_sid.is_empty()
            || h.victim_sid.is_empty()
            || h.attacker_sid == h.victim_sid
            || h.attacker_side == h.victim_side
        {
            continue;
        }
        items.push(ContactItem {
            round: h.round,
            tick: h.tick,
            time_sec: h.time_sec,
            attacker_sid: h.attacker_sid.clone(),
            victim_sid: h.victim_sid.clone(),
            kind: ContactEventKind::Hurt(idx),
        });
    }
    for (idx, d) in deaths.iter().enumerate() {
        if d.attacker_sid.is_empty()
            || d.victim_sid.is_empty()
            || d.attacker_sid == d.victim_sid
            || d.attacker_side == d.victim_side
        {
            continue;
        }
        items.push(ContactItem {
            round: d.round,
            tick: d.tick,
            time_sec: d.time_sec,
            attacker_sid: d.attacker_sid.clone(),
            victim_sid: d.victim_sid.clone(),
            kind: ContactEventKind::Death(idx),
        });
    }

    items.sort_by_key(|it| {
        let ord = match it.kind {
            ContactEventKind::Hurt(_) => 0u8,
            ContactEventKind::Death(_) => 1u8,
        };
        (it.round, it.tick, ord)
    });

    // Group by canonical unordered pair (round, min_sid, max_sid) within 2.0s window
    struct Group {
        round: u8,
        start_tick: u32,
        end_tick: u32,
        time_sec: f32,
        player_a: String,
        player_b: String,
        items: Vec<ContactItem>,
        closed: bool,
    }

    let mut groups: Vec<Group> = Vec::new();
    let mut open_idx: BTreeMap<(u8, String, String), usize> = BTreeMap::new();

    for it in items {
        let (lo, hi) = if it.attacker_sid <= it.victim_sid {
            (it.attacker_sid.clone(), it.victim_sid.clone())
        } else {
            (it.victim_sid.clone(), it.attacker_sid.clone())
        };
        let key = (it.round, lo, hi);
        let is_death = matches!(it.kind, ContactEventKind::Death(_));

        let can_append = if let Some(&gi) = open_idx.get(&key) {
            let g = &groups[gi];
            !g.closed && it.tick.saturating_sub(g.end_tick) <= window_ticks
        } else {
            false
        };

        if can_append {
            let gi = open_idx[&key];
            let g = &mut groups[gi];
            g.end_tick = g.end_tick.max(it.tick);
            g.items.push(it);
            if is_death {
                g.closed = true;
            }
        } else {
            let gi = groups.len();
            groups.push(Group {
                round: it.round,
                start_tick: it.tick,
                end_tick: it.tick,
                time_sec: it.time_sec,
                player_a: it.attacker_sid.clone(),
                player_b: it.victim_sid.clone(),
                items: vec![it],
                closed: is_death,
            });
            open_idx.insert(key, gi);
        }
    }

    // Index fire events by (round, shooter_sid) for quick binary/window lookup
    let mut fires_by_player_round: BTreeMap<(u8, String), Vec<usize>> = BTreeMap::new();
    for (idx, f) in fires.iter().enumerate() {
        fires_by_player_round
            .entry((f.round, f.shooter_sid.clone()))
            .or_default()
            .push(idx);
    }

    let mut per_player_agg: BTreeMap<String, PlayerDuelAggregate> = BTreeMap::new();
    let mut seen_ttd_keys: BTreeSet<(u8, String, String, u32)> = BTreeSet::new();

    // Also compute TTD samples cleanly from all valid hurt events
    for h in hurts {
        if h.attacker_sid.is_empty()
            || h.victim_sid.is_empty()
            || h.attacker_sid == h.victim_sid
            || h.attacker_side == h.victim_side
            || h.spotted_censored
        {
            continue;
        }
        if let Some(onset) = h.attacker_spotted_victim_onset {
            if h.tick >= onset {
                let delay_ms = (h.tick - onset) as f32 * 1000.0 / hz;
                if (50.0..=1500.0).contains(&delay_ms) {
                    let key = (h.round, h.attacker_sid.clone(), h.victim_sid.clone(), onset);
                    if seen_ttd_keys.insert(key) {
                        per_player_agg
                            .entry(h.attacker_sid.clone())
                            .or_default()
                            .ttd_samples_ms
                            .push(delay_ms);
                    }
                }
            }
        }
    }

    for d in deaths {
        if d.attacker_sid.is_empty()
            || d.victim_sid.is_empty()
            || d.attacker_sid == d.victim_sid
            || d.attacker_side == d.victim_side
        {
            continue;
        }
        if d.mutual_spotted {
            let att_agg = per_player_agg.entry(d.attacker_sid.clone()).or_default();
            att_agg.mutual_duels += 1;
            att_agg.mutual_duels_won += 1;
            let vic_agg = per_player_agg.entry(d.victim_sid.clone()).or_default();
            vic_agg.mutual_duels += 1;
        }
    }

    let mut encounters = Vec::with_capacity(groups.len());

    for (idx, g) in groups.iter().enumerate() {
        let mut a_name = String::new();
        let mut b_name = String::new();
        let mut a_side = TeamSide::Unknown;
        let mut b_side = TeamSide::Unknown;
        let mut a_pos = [0.0f32; 3];
        let mut b_pos = [0.0f32; 3];
        let mut a_eye_z = 64.0f32;
        let mut b_eye_z = 64.0f32;
        let mut a_angles = [0.0f32; 2];
        let mut b_angles = [0.0f32; 2];
        let mut weapon_a = String::new();
        let mut weapon_b = String::new();
        let mut zone = String::new();
        let mut winner_steam_id: Option<String> = None;
        let mut unseen_death = false;
        let mut ttd_a_ms: Option<f32> = None;
        let mut ttd_b_ms: Option<f32> = None;
        let mut impacts: Vec<[f32; 3]> = Vec::new();
        let mut through_smoke_flag = false;

        // First item sets initial pose/names
        for it in &g.items {
            match &it.kind {
                ContactEventKind::Hurt(hi) => {
                    let h = &hurts[*hi];
                    let is_a_att = h.attacker_sid == g.player_a;
                    if a_name.is_empty() {
                        if is_a_att {
                            a_name = h.attacker_name.clone();
                            b_name = h.victim_name.clone();
                            a_side = h.attacker_side;
                            b_side = h.victim_side;
                            a_pos = h.attacker_pos;
                            b_pos = h.victim_pos;
                            a_eye_z = h.attacker_eye_z;
                            b_eye_z = h.victim_eye_z;
                            a_angles = h.attacker_angles;
                            b_angles = h.victim_angles;
                        } else {
                            a_name = h.victim_name.clone();
                            b_name = h.attacker_name.clone();
                            a_side = h.victim_side;
                            b_side = h.attacker_side;
                            a_pos = h.victim_pos;
                            b_pos = h.attacker_pos;
                            a_eye_z = h.victim_eye_z;
                            b_eye_z = h.attacker_eye_z;
                            a_angles = h.victim_angles;
                            b_angles = h.attacker_angles;
                        }
                    }
                    if zone.is_empty() && !h.zone.is_empty() {
                        zone = h.zone.clone();
                    }
                    if is_a_att && weapon_a.is_empty() {
                        weapon_a = normalize_weapon_name(&h.weapon);
                    } else if !is_a_att && weapon_b.is_empty() {
                        weapon_b = normalize_weapon_name(&h.weapon);
                    }

                    if !h.spotted_censored {
                        if let Some(onset) = h.attacker_spotted_victim_onset {
                            if h.tick >= onset {
                                let ms = (h.tick - onset) as f32 * 1000.0 / hz;
                                if ms <= 2000.0 {
                                    if is_a_att && ttd_a_ms.is_none() {
                                        ttd_a_ms = Some((ms * 10.0).round() / 10.0);
                                    } else if !is_a_att && ttd_b_ms.is_none() {
                                        ttd_b_ms = Some((ms * 10.0).round() / 10.0);
                                    }
                                }
                            }
                        }
                    }

                    let hit_z_offset = match h.hitgroup {
                        1 => 62.0 - 18.0 * h.victim_duck,
                        2 | 4 | 5 => 46.0 - 14.0 * h.victim_duck,
                        3 => 32.0 - 10.0 * h.victim_duck,
                        _ => 16.0,
                    };
                    impacts.push([
                        h.victim_pos[0],
                        h.victim_pos[1],
                        h.victim_pos[2] + hit_z_offset,
                    ]);
                }
                ContactEventKind::Death(di) => {
                    let d = &deaths[*di];
                    let is_a_att = d.attacker_sid == g.player_a;
                    if a_name.is_empty() {
                        if is_a_att {
                            a_name = d.attacker_name.clone();
                            b_name = d.victim_name.clone();
                            a_side = d.attacker_side;
                            b_side = d.victim_side;
                            a_pos = d.attacker_pos;
                            b_pos = d.victim_pos;
                            a_eye_z = d.attacker_eye_z;
                            b_eye_z = d.victim_eye_z;
                            a_angles = d.attacker_angles;
                            b_angles = d.victim_angles;
                        } else {
                            a_name = d.victim_name.clone();
                            b_name = d.attacker_name.clone();
                            a_side = d.victim_side;
                            b_side = d.attacker_side;
                            a_pos = d.victim_pos;
                            b_pos = d.attacker_pos;
                            a_eye_z = d.victim_eye_z;
                            b_eye_z = d.attacker_eye_z;
                            a_angles = d.victim_angles;
                            b_angles = d.attacker_angles;
                        }
                    }
                    if is_a_att {
                        if !d.attacker_zone.is_empty() {
                            zone = d.attacker_zone.clone();
                        }
                        if weapon_a.is_empty() {
                            weapon_a = normalize_weapon_name(&d.weapon);
                        }
                    } else {
                        if !d.victim_zone.is_empty() {
                            zone = d.victim_zone.clone();
                        }
                        if weapon_b.is_empty() {
                            weapon_b = normalize_weapon_name(&d.weapon);
                        }
                    }
                    winner_steam_id = Some(d.attacker_sid.clone());
                    unseen_death = d.unseen_death;
                    if d.through_smoke {
                        through_smoke_flag = true;
                    }
                    if ttd_a_ms.is_none() && is_a_att {
                        if let Some(onset) = d.attacker_spotted_victim_onset {
                            if d.tick >= onset {
                                let ms = (d.tick - onset) as f32 * 1000.0 / hz;
                                if ms <= 2000.0 {
                                    ttd_a_ms = Some((ms * 10.0).round() / 10.0);
                                }
                            }
                        }
                    }
                    if ttd_b_ms.is_none() && !is_a_att {
                        if let Some(onset) = d.attacker_spotted_victim_onset {
                            if d.tick >= onset {
                                let ms = (d.tick - onset) as f32 * 1000.0 / hz;
                                if ms <= 2000.0 {
                                    ttd_b_ms = Some((ms * 10.0).round() / 10.0);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Gather shots fired by player_a and player_b within [start_tick - window, end_tick]
        let search_start = g.start_tick.saturating_sub((hz * 1.2) as u32);
        let mut duel_shots: Vec<DuelShot> = Vec::new();
        for sid in [&g.player_a, &g.player_b] {
            let Some(indices) = fires_by_player_round.get(&(g.round, sid.clone())) else {
                continue;
            };
            for &fi in indices {
                let f = &fires[fi];
                if f.tick < search_start || f.tick > g.end_tick {
                    continue;
                }
                let opponent = if *sid == g.player_a {
                    &g.player_b
                } else {
                    &g.player_a
                };
                // Find any hurt event caused by this shot on opponent (exact tick or +-1 tick)
                let matched_hurt = g.items.iter().find_map(|it| match &it.kind {
                    ContactEventKind::Hurt(hi) => {
                        let h = &hurts[*hi];
                        if h.attacker_sid == *sid
                            && h.victim_sid == *opponent
                            && h.tick.abs_diff(f.tick) <= 1
                        {
                            Some(h)
                        } else {
                            None
                        }
                    }
                    _ => None,
                });

                // Only include missed shots if aimed near opponent or after contact started
                let is_relevant = matched_hurt.is_some()
                    || f.tick >= g.start_tick
                    || f.target_sid.as_deref() == Some(opponent.as_str());
                if !is_relevant {
                    continue;
                }

                if *sid == g.player_a && weapon_a.is_empty() {
                    weapon_a = normalize_weapon_name(&f.weapon);
                } else if *sid == g.player_b && weapon_b.is_empty() {
                    weapon_b = normalize_weapon_name(&f.weapon);
                }

                let target_head = matched_hurt
                    .map(|h| [h.victim_pos[0], h.victim_pos[1], h.victim_pos[2] + 62.0 - 18.0 * h.victim_duck])
                    .or(f.target_eye_pos)
                    .unwrap_or_else(|| {
                        if *sid == g.player_a {
                            [b_pos[0], b_pos[1], b_pos[2] + 54.0]
                        } else {
                            [a_pos[0], a_pos[1], a_pos[2] + 54.0]
                        }
                    });
                let eye = [
                    f.shooter_pos[0],
                    f.shooter_pos[1],
                    f.shooter_pos[2] + f.shooter_eye_z,
                ];
                let angle_err = ray_angle_error_deg(eye, f.shooter_angles, target_head);

                duel_shots.push(DuelShot {
                    tick: f.tick,
                    time_sec: f.time_sec,
                    shooter_steam_id: sid.clone(),
                    weapon: normalize_weapon_name(&f.weapon),
                    speed: (f.shooter_speed * 10.0).round() / 10.0,
                    hit: matched_hurt.is_some(),
                    damage: matched_hurt.map_or(0, |h| h.actual_dmg),
                    hitgroup: matched_hurt
                        .map_or_else(String::new, |h| hitgroup_label(h.hitgroup).to_string()),
                    angle_error_deg: (angle_err * 10.0).round() / 10.0,
                });
            }
        }
        duel_shots.sort_by_key(|s| s.tick);

        let a_eye = [a_pos[0], a_pos[1], a_pos[2] + a_eye_z];
        let b_eye = [b_pos[0], b_pos[1], b_pos[2] + b_eye_z];
        let smoke_between = through_smoke_flag
            || smokes.iter().any(|s| {
                s.round == g.round
                    && g.end_tick >= s.start_tick
                    && g.start_tick <= s.end_tick
                    && segment_intersects_sphere(a_eye, b_eye, s.center, SMOKE_RADIUS_UNITS)
            });

        let distance_units = dist_3d(a_pos, b_pos);
        let outcome_for_a = match winner_steam_id.as_deref() {
            Some(w) if w == g.player_a => DuelOutcome::Win,
            Some(_) => DuelOutcome::Loss,
            None => DuelOutcome::Unresolved,
        };

        if zone.is_empty() {
            zone = "Bilinmeyen bölge".to_string();
        }

        encounters.push(DuelEncounter {
            id: format!("r{}-t{}-{}", g.round, g.start_tick, idx),
            round: g.round,
            tick: g.end_tick,
            time_sec: g.time_sec,
            winner_steam_id,
            player_a: g.player_a.clone(),
            player_a_name: a_name,
            player_a_side: a_side,
            player_b: g.player_b.clone(),
            player_b_name: b_name,
            player_b_side: b_side,
            player_a_pos: a_pos,
            player_b_pos: b_pos,
            player_a_angles: a_angles,
            player_b_angles: b_angles,
            weapon_a,
            weapon_b,
            distance_units,
            zone,
            ttd_a_ms,
            ttd_b_ms,
            smoke_between,
            unseen_death,
            shots: duel_shots,
            impacts,
            outcome_for_a,
        });
    }

    (encounters, per_player_agg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_sphere_detects_smoke_between() {
        let a = [0.0, 0.0, 64.0];
        let b = [1000.0, 0.0, 64.0];
        assert!(segment_intersects_sphere(a, b, [500.0, 100.0, 55.0], 144.0));
        assert!(!segment_intersects_sphere(a, b, [500.0, 300.0, 55.0], 144.0));
    }

    #[test]
    fn ray_angle_error_zero_when_aimed_at_target() {
        let eye = [0.0, 0.0, 64.0];
        let target = [500.0, 0.0, 64.0];
        assert!(ray_angle_error_deg(eye, [0.0, 0.0], target) < 0.01);
        let err_yaw = ray_angle_error_deg(eye, [0.0, 10.0], target);
        assert!((err_yaw - 10.0).abs() < 0.1);
    }
}
