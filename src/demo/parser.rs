use crate::demo::duels::{
    dist_2d, dist_3d, ray_angle_error_deg, RawBulletDamageRecord, RawDeathRecord, RawFireRecord,
    RawHurtRecord, RawSmokeWindow, SMOKE_CENTER_Z_OFFSET,
};
use crate::demo::economy::{
    grenade_cost, is_grenade, is_gun, normalize_weapon_name, weapon_from_entity_class,
};
use crate::demo::metrics::{
    compute_match_metrics, RawBlindRecord, RawPlayerIdentity, RawReloadRecord,
};
use crate::demo::radar_data::translate_zone;
use crate::model::{
    MatchRecord, MatchSource, PathPoint, RoundEconomyEntry, RoundPath, RoundSummary, TeamSide,
    UtilityEvent, UtilityKind, ANALYSIS_VERSION,
};
use bzip2_rs::DecoderReader as Bz2DecoderReader;
use flate2::read::GzDecoder;
use source2_demo::fields;
use source2_demo::prelude::*;
use source2_demo::proto::{CDemoFileHeader, CSvcMsgServerInfo, EDemoCommands};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

const RING_CAP_TICKS: usize = 160; // ~2.5s at 64Hz
const MAX_SLOTS: usize = 64;

fields! {
    PawnFields {
        cell_x: u16 = "CBodyComponent.m_skeletonInstance.m_vecOrigin.m_cellX",
        cell_y: u16 = "CBodyComponent.m_skeletonInstance.m_vecOrigin.m_cellY",
        cell_z: u16 = "CBodyComponent.m_skeletonInstance.m_vecOrigin.m_cellZ",
        vec_x: f32 = "CBodyComponent.m_skeletonInstance.m_vecOrigin.m_vecX",
        vec_y: f32 = "CBodyComponent.m_skeletonInstance.m_vecOrigin.m_vecY",
        vec_z: f32 = "CBodyComponent.m_skeletonInstance.m_vecOrigin.m_vecZ",
        eye_angles: [f32; 3] = "m_angEyeAngles",
        vel_x: f32 = "m_vecVelocity.m_vecX",
        vel_y: f32 = "m_vecVelocity.m_vecY",
        view_z: f32 = "m_vecViewOffset.m_vecZ",
        health: i32 = "m_iHealth",
        team: i32 = "m_iTeamNum",
        flags: u32 = "m_fFlags",
        place: String = "m_szLastPlaceName",
        active_weapon: u32 = "m_pWeaponServices.m_hActiveWeapon",
        duck_amount: f32 = "m_pMovementServices.m_flDuckAmount",
        spotted_mask0: u32 = "m_entitySpottedState.m_bSpottedByMask.0000",
        spotted_mask1: u32 = "m_entitySpottedState.m_bSpottedByMask.0001",
        shots_fired: i32 = "m_iShotsFired",
        equip_cur: u16 = "m_unCurrentEquipmentValue",
        equip_freeze: u16 = "m_unFreezetimeEndEquipmentValue",
        has_defuser: bool = "m_pItemServices.m_bHasDefuser",
    }
}

fields! {
    CtrlFields {
        name: String = "m_iszPlayerName",
        steam_id: u64 = "m_steamID",
        team: i32 = "m_iTeamNum",
        pawn_handle: u32 = "m_hPlayerPawn",
        is_hltv: bool = "m_bIsHLTV",
        account: i32 = "m_pInGameMoneyServices.m_iAccount",
        start_account: i32 = "m_pInGameMoneyServices.m_iStartAccount",
        cash_spent: i32 = "m_pInGameMoneyServices.m_iCashSpentThisRound",
        has_defuser: bool = "m_bPawnHasDefuser",
    }
}

fields! {
    GameRulesFields {
        round_end_count: u8 = "m_pGameRules.m_nRoundEndCount",
        round_end_winner: i32 = "m_pGameRules.m_iRoundEndWinnerTeam",
        round_end_reason: i32 = "m_pGameRules.m_eRoundEndReason",
        warmup_period: bool = "m_pGameRules.m_bWarmupPeriod",
        freeze_period: bool = "m_pGameRules.m_bFreezePeriod",
        game_phase: i32 = "m_pGameRules.m_gamePhase",
    }
}

fields! {
    WeaponFields {
        clip1: i32 = "m_iClip1",
    }
}

/// Converts Source 2 CS2 `m_cellX/Y/Z` + `m_vecX/Y/Z` into world coordinates.
///
/// Empirically verified on `de_anubis` against `player_death.distance` and
/// `assets/maps/radar-manifest.json` (`posX=-2796, posY=3328, scale=5.22`):
/// `world_coord = (cell as f32 - 32.0) * 512.0 + vec` (equivalently `cell * 512.0 - 16384.0 + vec`).
#[inline]
pub fn decode_cell_origin(cell: [u16; 3], vec: [f32; 3]) -> [f32; 3] {
    [
        (f32::from(cell[0]) - 32.0) * 512.0 + vec[0],
        (f32::from(cell[1]) - 32.0) * 512.0 + vec[1],
        (f32::from(cell[2]) - 32.0) * 512.0 + vec[2],
    ]
}

/// Converts Source 2 CS2 `m_angEyeAngles` (`[0..360)` QAngle) to signed
/// `[pitch (-89..89), yaw (-180..180)]`.
///
/// Empirically verified on `de_anubis` across all 116 kills (median head error ~2.6°).
#[inline]
pub fn normalize_eye_angles(raw: [f32; 3]) -> [f32; 2] {
    let mut pitch = raw[0] - 180.0;
    if pitch > 180.0 {
        pitch -= 360.0;
    }
    if pitch < -180.0 {
        pitch += 360.0;
    }
    let mut yaw = (raw[1] - 180.0).rem_euclid(360.0);
    if yaw > 180.0 {
        yaw -= 360.0;
    }
    [pitch, yaw]
}

#[derive(Debug, Clone)]
struct PlayerTickPose {
    tick: u32,
    pos: [f32; 3],
    eye_z: f32,
    angles: [f32; 2],
    speed: f32,
    is_airborne: bool,
    duck_amount: f32,
    shots_fired: u32,
    health: i32,
    side: TeamSide,
    weapon: String,
    spotted_mask: u64,
    zone: String,
}

#[derive(Debug, Clone)]
struct PlayerSlotState {
    steam_id: String,
    name: String,
    side: TeamSide,
    pawn_handle: u32,
    ring: VecDeque<PlayerTickPose>,
    last_util_value: u32,
    last_holding_grenade: bool,
}

impl Default for PlayerSlotState {
    fn default() -> Self {
        Self {
            steam_id: String::new(),
            name: String::new(),
            side: TeamSide::Unknown,
            pawn_handle: u32::MAX,
            ring: VecDeque::with_capacity(RING_CAP_TICKS),
            last_util_value: 0,
            last_holding_grenade: false,
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveRound {
    round_no: u8,
    start_tick: u32,
    freeze_end_tick: u32,
    end_tick: u32,
    in_freeze: bool,
    decided: bool,
    winner: TeamSide,
    win_reason: String,
    swapped_sides: bool,
    bomb_planted: bool,
    bomb_site: Option<String>,
    bomb_plant_pos: Option<[f32; 3]>,
    bomb_plant_time_sec: Option<f32>,
    bomb_defused: bool,
    bomb_exploded: bool,
    player_money: BTreeMap<String, RoundEconomyEntry>,
    last_path_tick: BTreeMap<String, u32>,
    last_path_zone: BTreeMap<String, String>,
}

impl ActiveRound {
    fn new(round_no: u8, start_tick: u32) -> Self {
        Self {
            round_no,
            start_tick,
            freeze_end_tick: start_tick,
            end_tick: start_tick,
            in_freeze: true,
            decided: false,
            winner: TeamSide::Unknown,
            win_reason: String::new(),
            swapped_sides: false,
            bomb_planted: false,
            bomb_site: None,
            bomb_plant_pos: None,
            bomb_plant_time_sec: None,
            bomb_defused: false,
            bomb_exploded: false,
            player_money: BTreeMap::new(),
            last_path_tick: BTreeMap::new(),
            last_path_zone: BTreeMap::new(),
        }
    }

    fn time_sec(&self, tick: u32, hz: f32) -> f32 {
        let base = if self.freeze_end_tick > 0 {
            self.freeze_end_tick
        } else {
            self.start_tick
        };
        if tick >= base {
            (tick - base) as f32 / hz
        } else {
            0.0
        }
    }
}

fn round_end_reason_label(code: i32) -> String {
    match code {
        1 => "bomb_exploded".to_string(),
        7 => "bomb_defused".to_string(),
        8 => "ct_elimination".to_string(),
        9 => "t_elimination".to_string(),
        10 => "ct_win".to_string(),
        11 => "t_win".to_string(),
        12 => "time_ran_out".to_string(),
        17 => "t_surrender".to_string(),
        18 => "ct_surrender".to_string(),
        _ => format!("reason_{code}"),
    }
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

struct DemoCollector {
    map_name: String,
    tick_interval: f32,
    gamerules_entity_idx: Option<usize>,
    last_round_end_count: u8,
    warmup_period: bool,
    match_started: bool,
    final_ct_score: u16,
    final_t_score: u16,

    slots: Vec<PlayerSlotState>,
    round_hp: [i32; MAX_SLOTS],
    players_by_sid: BTreeMap<String, RawPlayerIdentity>,

    active_round: Option<ActiveRound>,
    completed_rounds: Vec<RoundSummary>,

    raw_deaths: Vec<RawDeathRecord>,
    raw_fires: Vec<RawFireRecord>,
    raw_hurts: Vec<RawHurtRecord>,
    raw_bullets: Vec<RawBulletDamageRecord>,
    raw_reloads: Vec<RawReloadRecord>,
    raw_blinds: Vec<RawBlindRecord>,
    raw_smokes: Vec<RawSmokeWindow>,
    utility_events: Vec<UtilityEvent>,
    raw_paths: BTreeMap<(String, u8), RoundPath>,
    nearest_teammate_on_death: BTreeMap<(u8, u32, String), f32>,
    flash_assists_by_player: BTreeMap<String, u16>,
    assists_by_player_round: BTreeMap<(String, u8), u8>,
    plants_by_player: BTreeMap<String, u8>,
    defuses_by_player: BTreeMap<String, u8>,
}

impl Default for DemoCollector {
    fn default() -> Self {
        Self {
            map_name: String::new(),
            tick_interval: 0.0,
            gamerules_entity_idx: None,
            last_round_end_count: 0,
            warmup_period: false,
            match_started: false,
            final_ct_score: 0,
            final_t_score: 0,
            slots: vec![PlayerSlotState::default(); MAX_SLOTS],
            round_hp: [100; MAX_SLOTS],
            players_by_sid: BTreeMap::new(),
            active_round: None,
            completed_rounds: Vec::new(),
            raw_deaths: Vec::new(),
            raw_fires: Vec::new(),
            raw_hurts: Vec::new(),
            raw_bullets: Vec::new(),
            raw_reloads: Vec::new(),
            raw_blinds: Vec::new(),
            raw_smokes: Vec::new(),
            utility_events: Vec::new(),
            raw_paths: BTreeMap::new(),
            nearest_teammate_on_death: BTreeMap::new(),
            flash_assists_by_player: BTreeMap::new(),
            assists_by_player_round: BTreeMap::new(),
            plants_by_player: BTreeMap::new(),
            defuses_by_player: BTreeMap::new(),
        }
    }
}

impl DemoCollector {
    fn hz(&self) -> f32 {
        if self.tick_interval > 0.001 {
            1.0 / self.tick_interval
        } else {
            64.0
        }
    }

    fn current_round_no(&self) -> u8 {
        self.active_round
            .as_ref()
            .map_or((self.completed_rounds.len() as u8).saturating_add(1), |r| r.round_no)
    }

    fn current_time_sec(&self, tick: u32) -> f32 {
        let hz = self.hz();
        self.active_round
            .as_ref()
            .map_or(0.0, |r| r.time_sec(tick, hz))
    }

    fn reset_for_match_start(&mut self) {
        self.active_round = None;
        self.completed_rounds.clear();
        self.raw_deaths.clear();
        self.raw_fires.clear();
        self.raw_hurts.clear();
        self.raw_bullets.clear();
        self.raw_reloads.clear();
        self.raw_blinds.clear();
        self.raw_smokes.clear();
        self.utility_events.clear();
        self.raw_paths.clear();
        self.nearest_teammate_on_death.clear();
        self.flash_assists_by_player.clear();
        self.assists_by_player_round.clear();
        self.plants_by_player.clear();
        self.defuses_by_player.clear();
        self.players_by_sid.clear();
        self.match_started = true;
    }

    fn refresh_slots(&mut self, ctx: &Context) {
        for slot in 0..MAX_SLOTS {
            let Ok(ctrl) = ctx.entities().get_by_index(slot + 1) else {
                continue;
            };
            if ctrl.class().name() != "CCSPlayerController" {
                continue;
            }
            let cf = CtrlFields::get(ctrl);
            if cf.is_hltv() == Some(true) {
                continue;
            }
            let sid_u64 = cf.steam_id().unwrap_or(0);
            let name = cf.name().unwrap_or_default();
            if sid_u64 == 0 && name.trim().is_empty() {
                continue;
            }
            let sid = if sid_u64 > 0 {
                sid_u64.to_string()
            } else {
                format!("bot:{}", name.trim())
            };
            let team = TeamSide::from_num(cf.team().unwrap_or(0));
            let pawn_handle = cf.pawn_handle().unwrap_or(u32::MAX);

            let slot_state = &mut self.slots[slot];
            if slot_state.steam_id != sid {
                slot_state.ring.clear();
                slot_state.last_util_value = 0;
                slot_state.last_holding_grenade = false;
            }
            slot_state.steam_id = sid.clone();
            if !name.is_empty() {
                slot_state.name = name.clone();
            }
            slot_state.side = team;
            slot_state.pawn_handle = pawn_handle;

            if sid_u64 > 0 && matches!(team, TeamSide::CT | TeamSide::T) {
                self.players_by_sid
                    .entry(sid.clone())
                    .or_insert_with(|| RawPlayerIdentity {
                        steam_id: sid,
                        name,
                        start_team: team,
                    });
            }
        }
    }

    fn read_pawn_pose(&self, ctx: &Context, slot: usize, pawn: &Entity) -> Option<PlayerTickPose> {
        let pf = PawnFields::get(pawn);
        let cx = pf.cell_x()?;
        let cy = pf.cell_y()?;
        let cz = pf.cell_z()?;
        let vx = pf.vec_x()?;
        let vy = pf.vec_y()?;
        let vz = pf.vec_z()?;
        let pos = decode_cell_origin([cx, cy, cz], [vx, vy, vz]);
        let duck = pf.duck_amount().unwrap_or(0.0).clamp(0.0, 1.0);
        let eye_z = pf.view_z().unwrap_or_else(|| 64.0 - 18.0 * duck);
        let raw_angles = pf.eye_angles().unwrap_or([180.0, 180.0, 0.0]);
        let angles = normalize_eye_angles(raw_angles);
        let speed = pf
            .vel_x()
            .zip(pf.vel_y())
            .map_or(0.0, |(dx, dy)| (dx * dx + dy * dy).sqrt());
        let is_airborne = pf.flags().is_some_and(|f| (f & 1) == 0);
        let health = pf.health().unwrap_or(0);
        let side = TeamSide::from_num(pf.team().unwrap_or(0));
        let shots_fired = pf.shots_fired().unwrap_or(0).max(0) as u32;
        let m0 = u64::from(pf.spotted_mask0().unwrap_or(0));
        let m1 = u64::from(pf.spotted_mask1().unwrap_or(0));
        let spotted_mask = m0 | (m1 << 32);
        let weapon = pf
            .active_weapon()
            .and_then(|h| ctx.entities().get_by_handle(h as usize).ok())
            .map(|w| weapon_from_entity_class(w.class().name()))
            .unwrap_or_default();
        let zone = translate_zone(&pf.place().unwrap_or_default());

        let _ = slot;
        Some(PlayerTickPose {
            tick: ctx.tick(),
            pos,
            eye_z,
            angles,
            speed,
            is_airborne,
            duck_amount: duck,
            shots_fired,
            health,
            side,
            weapon,
            spotted_mask,
            zone,
        })
    }

    fn scan_pawn_util_value(ctx: &Context, pawn: &Entity) -> (u32, bool) {
        let mut util_val = 0u32;
        if let Ok(iter) = pawn.get_iter("m_pWeaponServices.m_hMyWeapons") {
            for val in iter.flatten() {
                let h_res: Result<usize, _> = val.try_into();
                if let Ok(h) = h_res {
                    if let Ok(w) = ctx.entities().get_by_handle(h) {
                        let wn = weapon_from_entity_class(w.class().name());
                        util_val = util_val.saturating_add(grenade_cost(&wn));
                    }
                }
            }
        }
        let pf = PawnFields::get(pawn);
        let holding_grenade = pf
            .active_weapon()
            .and_then(|h| ctx.entities().get_by_handle(h as usize).ok())
            .is_some_and(|w| is_grenade(&weapon_from_entity_class(w.class().name())));
        (util_val, holding_grenade)
    }

    fn read_gamerules<'a>(&mut self, ctx: &'a Context) -> Option<&'a Entity> {
        if let Some(idx) = self.gamerules_entity_idx {
            if let Ok(e) = ctx.entities().get_by_index(idx) {
                if e.class().name() == "CCSGameRulesProxy" {
                    return Some(e);
                }
            }
        }
        if let Ok(e) = ctx.entities().get_by_class_name("CCSGameRulesProxy") {
            self.gamerules_entity_idx = Some(e.index() as usize);
            return Some(e);
        }
        None
    }

    fn update_team_scores(&mut self, ctx: &Context) {
        for e in ctx.entities().iter() {
            if e.class().name() == "CCSTeam" {
                let tn: i32 = try_property!(e, i32, "m_iTeamNum").unwrap_or(0);
                let sc: i32 = try_property!(e, i32, "m_iScore").unwrap_or(0);
                if tn == 3 {
                    self.final_ct_score = sc.max(0) as u16;
                } else if tn == 2 {
                    self.final_t_score = sc.max(0) as u16;
                }
            }
        }
    }

    fn commit_active_round(&mut self) {
        let Some(mut ar) = self.active_round.take() else {
            return;
        };
        if ar.winner == TeamSide::Unknown {
            return;
        }
        let hz = self.hz();
        let dur = if ar.end_tick > ar.freeze_end_tick {
            (ar.end_tick - ar.freeze_end_tick) as f32 / hz
        } else {
            0.0
        };
        // Update RoutePath `won` flag on already stored paths for this round
        for ((_sid, rno), rp) in self.raw_paths.iter_mut() {
            if *rno == ar.round_no {
                rp.won = rp.side == ar.winner;
            }
        }

        // Remove unused zero-point paths or ensure side/won are populated
        let _ = &mut ar.player_money;
        self.completed_rounds.push(RoundSummary {
            round: ar.round_no,
            start_tick: ar.start_tick,
            freeze_end_tick: ar.freeze_end_tick,
            end_tick: ar.end_tick,
            duration_secs: (dur * 10.0).round() / 10.0,
            winner: ar.winner,
            win_reason: ar.win_reason,
            swapped_sides: ar.swapped_sides,
            bomb_planted: ar.bomb_planted,
            bomb_site: ar.bomb_site,
            bomb_plant_pos: ar.bomb_plant_pos,
            bomb_plant_time_sec: ar.bomb_plant_time_sec,
            bomb_defused: ar.bomb_defused,
            bomb_exploded: ar.bomb_exploded,
            ct_buy_type: Default::default(),
            t_buy_type: Default::default(),
            ct_avg_equip: 0,
            t_avg_equip: 0,
            ct_loss_bonus: 0,
            t_loss_bonus: 0,
            opening_killer: None,
            opening_victim: None,
            opening_side: TeamSide::Unknown,
            opening_zone: String::new(),
            opening_time_sec: 0.0,
            player_round_money: ar.player_money,
        });
    }

    fn slot_from_event(&self, ev: &GameEvent, key: &str, pawn_key: Option<&str>) -> Option<usize> {
        if let Ok(val) = ev.get_value(key) {
            let slot_res: Result<i32, _> = val.try_into();
            if let Ok(slot) = slot_res {
                if (0..MAX_SLOTS as i32).contains(&slot) {
                    return Some(slot as usize);
                }
            }
        }
        if let Some(pk) = pawn_key {
            if let Ok(val) = ev.get_value(pk) {
                let h_res: Result<i32, _> = val.try_into();
                if let Ok(h_i32) = h_res {
                    let h = h_i32 as u32;
                    for (idx, s) in self.slots.iter().enumerate() {
                        if s.pawn_handle == h && !s.steam_id.is_empty() {
                            return Some(idx);
                        }
                    }
                }
            }
        }
        None
    }

    fn latest_pose_or_live<'a>(
        &self,
        slot: usize,
        ctx: &'a Context,
        require_alive: bool,
    ) -> Option<PlayerTickPose> {
        let s = self.slots.get(slot)?;
        if let Some(back) = s.ring.back() {
            if !require_alive || back.health > 0 {
                if back.tick == ctx.tick() {
                    return Some(back.clone());
                }
            }
        }
        if let Ok(pawn) = ctx.entities().get_by_handle(s.pawn_handle as usize) {
            if let Some(pose) = self.read_pawn_pose(ctx, slot, pawn) {
                if !require_alive || pose.health > 0 {
                    return Some(pose);
                }
            }
        }
        // Fallback to most recent living pose in ring buffer (e.g. when player_death tick already has health==0)
        s.ring
            .iter()
            .rev()
            .find(|p| !require_alive || p.health > 0)
            .cloned()
    }

    fn spotted_onset_in_ring(
        &self,
        target_slot: usize,
        observer_slot: usize,
        end_tick: u32,
        end_grace_ms: f32,
    ) -> (Option<u32>, bool) {
        let Some(target) = self.slots.get(target_slot) else {
            return (None, false);
        };
        if observer_slot >= MAX_SLOTS || target.ring.is_empty() {
            return (None, false);
        }
        let hz = self.hz();
        let max_ticks = (hz * 2.0).ceil() as u32;
        let min_tick = end_tick.saturating_sub(max_ticks);
        let bit = 1u64 << observer_slot;

        // Find anchor spotted tick within end_grace_ms before end_tick
        let mut anchor_idx: Option<usize> = None;
        for (i, pose) in target.ring.iter().enumerate().rev() {
            if pose.tick > end_tick {
                continue;
            }
            if pose.tick < min_tick {
                break;
            }
            let age_ms = (end_tick - pose.tick) as f32 * 1000.0 / hz;
            if (pose.spotted_mask & bit) != 0 {
                if age_ms <= end_grace_ms {
                    anchor_idx = Some(i);
                }
                break;
            }
        }

        let Some(mut cur_idx) = anchor_idx else {
            return (None, false);
        };

        let mut onset_tick = target.ring[cur_idx].tick;
        let mut gap = 0u32;
        let mut reached_limit = false;

        while cur_idx > 0 {
            cur_idx -= 1;
            let pose = &target.ring[cur_idx];
            if pose.tick < min_tick {
                reached_limit = true;
                break;
            }
            if (pose.spotted_mask & bit) != 0 {
                onset_tick = pose.tick;
                gap = 0;
            } else {
                gap += 1;
                if gap > 2 {
                    break;
                }
            }
            if pose.tick == min_tick {
                reached_limit = true;
                break;
            }
        }

        let censored = reached_limit && (end_tick - onset_tick) as f32 * 1000.0 / hz >= 1950.0;
        (Some(onset_tick), censored)
    }

    fn snapshot_freeze_end_economy(&mut self, ctx: &Context) {
        self.refresh_slots(ctx);
        if self.active_round.is_none() {
            return;
        }

        let mut swap_votes = 0i32;
        let mut pending_money: Vec<(String, RoundEconomyEntry)> = Vec::new();
        for slot in 0..MAX_SLOTS {
            let Ok(ctrl) = ctx.entities().get_by_index(slot + 1) else {
                continue;
            };
            if ctrl.class().name() != "CCSPlayerController" {
                continue;
            }
            let sid = self.slots[slot].steam_id.clone();
            if sid.is_empty() {
                continue;
            }
            let cf = CtrlFields::get(ctrl);
            let side = TeamSide::from_num(cf.team().unwrap_or(0));
            if !matches!(side, TeamSide::CT | TeamSide::T) {
                continue;
            }

            if let Some(meta) = self.players_by_sid.get(&sid) {
                if meta.start_team != TeamSide::Unknown {
                    if side == meta.start_team.opposite() {
                        swap_votes += 1;
                    } else if side == meta.start_team {
                        swap_votes -= 1;
                    }
                }
            }

            let start_money = cf.start_account().unwrap_or(800).max(0) as u32;
            let cash_spent = cf.cash_spent().unwrap_or(0).max(0) as u32;
            let mut has_defuser = cf.has_defuser().unwrap_or(false);
            let mut equip_value = 0u32;

            if let Ok(pawn) = ctx.entities().get_by_handle(self.slots[slot].pawn_handle as usize) {
                let pf = PawnFields::get(pawn);
                let eq = pf.equip_freeze().or_else(|| pf.equip_cur()).unwrap_or(0);
                equip_value = u32::from(eq);
                if let Some(pd) = pf.has_defuser() {
                    has_defuser = has_defuser || pd;
                }
                let (util_val, holding) = Self::scan_pawn_util_value(ctx, pawn);
                self.slots[slot].last_util_value = util_val;
                self.slots[slot].last_holding_grenade = holding;
            }

            pending_money.push((
                sid,
                RoundEconomyEntry {
                    side,
                    start_money,
                    cash_spent,
                    equip_value,
                    had_defuse_kit: has_defuser,
                    survived: true,
                    ..Default::default()
                },
            ));
        }

        if let Some(ar) = self.active_round.as_mut() {
            for (sid, entry) in pending_money {
                ar.player_money.insert(sid, entry);
            }
            if swap_votes > 0 {
                ar.swapped_sides = true;
            }
        }
    }
}

impl Observer for DemoCollector {
    fn interests(&self) -> Interests {
        Interests::DEMO_MESSAGE
            | Interests::SVC_MESSAGE
            | Interests::BASE_GAME_EVENT
            | Interests::ENTITY_STATE
            | Interests::TICK_END
    }

    fn on_demo_command(
        &mut self,
        _ctx: &Context,
        msg_type: EDemoCommands,
        msg: &[u8],
    ) -> ObserverResult {
        if msg_type == EDemoCommands::DemFileHeader {
            if let Ok(hdr) = CDemoFileHeader::decode(msg) {
                self.map_name = hdr.map_name().to_string();
            }
        }
        Ok(())
    }

    fn on_svc_message(
        &mut self,
        _ctx: &Context,
        msg_type: SvcMessages,
        msg: &[u8],
    ) -> ObserverResult {
        if msg_type == SvcMessages::SvcServerInfo {
            if let Ok(info) = CSvcMsgServerInfo::decode(msg) {
                if info.tick_interval() > 0.001 {
                    self.tick_interval = info.tick_interval();
                }
            }
        }
        Ok(())
    }

    fn on_tick_end(&mut self, ctx: &Context) -> ObserverResult {
        let tick = ctx.tick();

        // Check CCSGameRulesProxy state
        if let Some(gr) = self.read_gamerules(ctx) {
            let gf = GameRulesFields::get(gr);
            self.warmup_period = gf.warmup_period().unwrap_or(false);
            let freeze = gf.freeze_period().unwrap_or(false);
            let rec = gf.round_end_count().unwrap_or(self.last_round_end_count);

            if let Some(ar) = self.active_round.as_mut() {
                ar.in_freeze = freeze;
            }

            if rec != self.last_round_end_count {
                self.last_round_end_count = rec;
                if !self.warmup_period {
                    let winner = TeamSide::from_num(gf.round_end_winner().unwrap_or(0));
                    let reason_code = gf.round_end_reason().unwrap_or(0);
                    let reason = round_end_reason_label(reason_code);
                    if let Some(ar) = self.active_round.as_mut() {
                        if !ar.decided && matches!(winner, TeamSide::CT | TeamSide::T) {
                            ar.decided = true;
                            ar.end_tick = tick;
                            ar.winner = winner;
                            ar.win_reason = reason;
                        }
                    }
                    self.update_team_scores(ctx);
                }
            }
        }

        if self.warmup_period {
            return Ok(());
        }

        // Refresh player slots occasionally (and whenever a slot has empty SID)
        if (tick & 63) == 0 || self.slots.iter().take(12).all(|s| s.steam_id.is_empty()) {
            self.refresh_slots(ctx);
        }

        let hz = self.hz();
        let sample_gap_ticks = hz.round().max(1.0) as u32;
        let round_info = self
            .active_round
            .as_ref()
            .filter(|r| !r.in_freeze)
            .map(|r| (r.round_no, r.freeze_end_tick, r.decided));

        for slot in 0..MAX_SLOTS {
            let sid = self.slots[slot].steam_id.clone();
            let pawn_handle = self.slots[slot].pawn_handle;
            if sid.is_empty() || pawn_handle == u32::MAX {
                continue;
            }
            let Ok(pawn) = ctx.entities().get_by_handle(pawn_handle as usize) else {
                continue;
            };
            let Some(pose) = self.read_pawn_pose(ctx, slot, pawn) else {
                continue;
            };

            if (tick & 31) == 0 && pose.health > 0 {
                let (uv, hg) = Self::scan_pawn_util_value(ctx, pawn);
                self.slots[slot].last_util_value = uv;
                self.slots[slot].last_holding_grenade = hg;
            }

            // Sample RoutePath ~1x/sec or on zone transitions during live round
            if let Some((rno, freeze_end, decided)) = round_info {
                if !decided && pose.health > 0 && matches!(pose.side, TeamSide::CT | TeamSide::T) {
                    if let Some(ar) = self.active_round.as_mut() {
                        let last_t = ar.last_path_tick.get(&sid).copied().unwrap_or(0);
                        let last_z = ar.last_path_zone.get(&sid).map(String::as_str).unwrap_or("");
                        if last_t == 0
                            || pose.zone != last_z
                            || tick.saturating_sub(last_t) >= sample_gap_ticks
                        {
                            let time_sec = if tick >= freeze_end {
                                (tick - freeze_end) as f32 / hz
                            } else {
                                0.0
                            };
                            let rp = self.raw_paths.entry((sid.clone(), rno)).or_insert_with(|| RoundPath {
                                round: rno,
                                side: pose.side,
                                won: false,
                                points: Vec::with_capacity(64),
                            });
                            rp.points.push(PathPoint {
                                time_sec: (time_sec * 10.0).round() / 10.0,
                                x: (pose.pos[0] * 10.0).round() / 10.0,
                                y: (pose.pos[1] * 10.0).round() / 10.0,
                                z: (pose.pos[2] * 10.0).round() / 10.0,
                                zone: pose.zone.clone(),
                            });
                            ar.last_path_tick.insert(sid.clone(), tick);
                            ar.last_path_zone.insert(sid.clone(), pose.zone.clone());
                        }
                    }
                }
            }

            let ring = &mut self.slots[slot].ring;
            if ring.len() >= RING_CAP_TICKS {
                ring.pop_front();
            }
            ring.push_back(pose);
        }

        Ok(())
    }

    fn on_game_event(&mut self, ctx: &Context, ev: &GameEvent) -> ObserverResult {
        let name = ev.name();
        let tick = ctx.tick();

        match name {
            "begin_new_match" => {
                self.reset_for_match_start();
                self.refresh_slots(ctx);
                return Ok(());
            }
            "round_prestart" => {
                if self.warmup_period {
                    return Ok(());
                }
                self.commit_active_round();
                self.round_hp = [100; MAX_SLOTS];
                let next_no = (self.completed_rounds.len() as u8).saturating_add(1);
                self.active_round = Some(ActiveRound::new(next_no, tick));
                return Ok(());
            }
            "round_freeze_end" => {
                if self.warmup_period {
                    return Ok(());
                }
                self.round_hp = [100; MAX_SLOTS];
                if self.active_round.is_none() {
                    let next_no = (self.completed_rounds.len() as u8).saturating_add(1);
                    self.active_round = Some(ActiveRound::new(next_no, tick));
                }
                if let Some(ar) = self.active_round.as_mut() {
                    ar.freeze_end_tick = tick;
                    ar.in_freeze = false;
                }
                self.snapshot_freeze_end_economy(ctx);
                return Ok(());
            }
            "round_officially_ended" => {
                if !self.warmup_period {
                    self.commit_active_round();
                    self.update_team_scores(ctx);
                }
                return Ok(());
            }
            "cs_win_panel_match" => {
                self.commit_active_round();
                self.update_team_scores(ctx);
                return Ok(());
            }
            _ => {}
        }

        if self.warmup_period {
            return Ok(());
        }

        // Ignore pre-match events if no round has started yet unless round_freeze_end was missed
        let round_no = self.current_round_no();
        let time_sec = self.current_time_sec(tick);
        let hz = self.hz();

        match name {
            "weapon_fire" => {
                let Some(slot) = self.slot_from_event(ev, "userid", Some("userid_pawn")) else {
                    return Ok(());
                };
                let Some(pose) = self.latest_pose_or_live(slot, ctx, true) else {
                    return Ok(());
                };
                let sid = self.slots[slot].steam_id.clone();
                let sname = self.slots[slot].name.clone();
                if sid.is_empty() {
                    return Ok(());
                }
                let raw_wep: String = ev
                    .get_value("weapon")
                    .and_then(|v| v.try_into())
                    .unwrap_or_default();
                let wep = normalize_weapon_name(&raw_wep);

                if is_grenade(&wep) {
                    let cost = grenade_cost(&wep);
                    self.slots[slot].last_util_value =
                        self.slots[slot].last_util_value.saturating_sub(cost);
                    return Ok(());
                }
                if !is_gun(&wep) {
                    return Ok(());
                }

                // Suggest closest visible enemy within 15° cone for missed duel shots
                let eye = [pose.pos[0], pose.pos[1], pose.pos[2] + pose.eye_z];
                let mut best_target: Option<(f32, String, [f32; 3])> = None;
                let shooter_bit = 1u64 << slot;
                for (oslot, other) in self.slots.iter().enumerate() {
                    if oslot == slot || other.steam_id.is_empty() {
                        continue;
                    }
                    let Some(opose) = other.ring.back() else {
                        continue;
                    };
                    if opose.health <= 0
                        || opose.side == TeamSide::Unknown
                        || opose.side == pose.side
                        || (opose.spotted_mask & shooter_bit) == 0
                    {
                        continue;
                    }
                    let o_head = [
                        opose.pos[0],
                        opose.pos[1],
                        opose.pos[2] + 62.0 - 18.0 * opose.duck_amount,
                    ];
                    let err = ray_angle_error_deg(eye, pose.angles, o_head);
                    if err <= 15.0 && best_target.as_ref().is_none_or(|(be, _, _)| err < *be) {
                        best_target = Some((err, other.steam_id.clone(), o_head));
                    }
                }

                self.raw_fires.push(RawFireRecord {
                    round: round_no,
                    tick,
                    time_sec,
                    shooter_sid: sid,
                    shooter_name: sname,
                    shooter_side: pose.side,
                    shooter_pos: pose.pos,
                    shooter_eye_z: pose.eye_z,
                    shooter_angles: pose.angles,
                    shooter_speed: pose.speed,
                    shooter_airborne: pose.is_airborne,
                    shots_fired: pose.shots_fired,
                    weapon: wep,
                    zone: pose.zone,
                    target_sid: best_target.as_ref().map(|t| t.1.clone()),
                    target_eye_pos: best_target.map(|t| t.2),
                });
            }
            "weapon_reload" => {
                let Some(slot) = self.slot_from_event(ev, "userid", Some("userid_pawn")) else {
                    return Ok(());
                };
                let sid = self.slots[slot].steam_id.clone();
                if sid.is_empty() {
                    return Ok(());
                }
                let pawn_h = self.slots[slot].pawn_handle;
                let (clip1, weapon) = ctx
                    .entities()
                    .get_by_handle(pawn_h as usize)
                    .ok()
                    .and_then(|pawn| {
                        let pf = PawnFields::get(pawn);
                        let wh = pf.active_weapon()?;
                        let went = ctx.entities().get_by_handle(wh as usize).ok()?;
                        let wf = WeaponFields::get(went);
                        Some((wf.clip1(), weapon_from_entity_class(went.class().name())))
                    })
                    .unwrap_or((None, String::new()));

                self.raw_reloads.push(RawReloadRecord {
                    round: round_no,
                    tick,
                    player_sid: sid,
                    clip1,
                    weapon,
                });
            }
            "item_pickup" => {
                if let Some(slot) = self.slot_from_event(ev, "userid", None) {
                    let ph = self.slots[slot].pawn_handle;
                    if let Ok(pawn) = ctx.entities().get_by_handle(ph as usize) {
                        let (uv, hg) = Self::scan_pawn_util_value(ctx, pawn);
                        self.slots[slot].last_util_value = uv;
                        self.slots[slot].last_holding_grenade = hg;
                    }
                }
            }
            "bullet_damage" => {
                let Some(aslot) = self.slot_from_event(ev, "attacker", Some("attacker_pawn")) else {
                    return Ok(());
                };
                let Some(vslot) = self.slot_from_event(ev, "victim", Some("victim_pawn")) else {
                    return Ok(());
                };
                let asid = self.slots[aslot].steam_id.clone();
                let vsid = self.slots[vslot].steam_id.clone();
                if asid.is_empty() || vsid.is_empty() || asid == vsid {
                    return Ok(());
                }
                let distance: f32 = ev
                    .get_value("distance")
                    .and_then(|v| v.try_into())
                    .unwrap_or(0.0);
                let in_air: bool = ev
                    .get_value("in_air")
                    .and_then(|v| v.try_into())
                    .unwrap_or(false);
                self.raw_bullets.push(RawBulletDamageRecord {
                    round: round_no,
                    tick,
                    attacker_sid: asid,
                    victim_sid: vsid,
                    distance,
                    in_air,
                });
            }
            "player_hurt" => {
                let Some(vslot) = self.slot_from_event(ev, "userid", Some("userid_pawn")) else {
                    return Ok(());
                };
                let rem_hp: i32 = ev
                    .get_value("health")
                    .and_then(|v| v.try_into())
                    .unwrap_or(0)
                    .clamp(0, 100);
                let prev_hp = self.round_hp[vslot].max(rem_hp);
                self.round_hp[vslot] = rem_hp;

                let Some(aslot) = self.slot_from_event(ev, "attacker", Some("attacker_pawn")) else {
                    return Ok(());
                };
                if aslot == vslot {
                    return Ok(());
                }
                let asid = self.slots[aslot].steam_id.clone();
                let aname = self.slots[aslot].name.clone();
                let vsid = self.slots[vslot].steam_id.clone();
                let vname = self.slots[vslot].name.clone();
                if asid.is_empty() || vsid.is_empty() {
                    return Ok(());
                }
                let Some(apose) = self.latest_pose_or_live(aslot, ctx, false) else {
                    return Ok(());
                };
                let Some(vpose) = self.latest_pose_or_live(vslot, ctx, false) else {
                    return Ok(());
                };
                if apose.side == vpose.side
                    || apose.side == TeamSide::Unknown
                    || vpose.side == TeamSide::Unknown
                {
                    return Ok(());
                }

                let raw_wep: String = ev
                    .get_value("weapon")
                    .and_then(|v| v.try_into())
                    .unwrap_or_default();
                let dmg_health: u16 = ev
                    .get_value("dmg_health")
                    .and_then(|v| v.try_into())
                    .map(|x: i32| x.max(0) as u16)
                    .unwrap_or(0);
                let actual_dmg = if rem_hp > 0 {
                    dmg_health
                } else {
                    (prev_hp.max(0) as u16).min(dmg_health)
                };
                let hitgroup: u8 = ev
                    .get_value("hitgroup")
                    .and_then(|v| v.try_into())
                    .map(|x: i32| x.clamp(0, 255) as u8)
                    .unwrap_or(0);

                let (onset, censored) = self.spotted_onset_in_ring(vslot, aslot, tick, 80.0);

                self.raw_hurts.push(RawHurtRecord {
                    round: round_no,
                    tick,
                    time_sec,
                    attacker_sid: asid,
                    attacker_name: aname,
                    attacker_side: apose.side,
                    attacker_pos: apose.pos,
                    attacker_eye_z: apose.eye_z,
                    attacker_angles: apose.angles,
                    victim_sid: vsid,
                    victim_name: vname,
                    victim_side: vpose.side,
                    victim_pos: vpose.pos,
                    victim_eye_z: vpose.eye_z,
                    victim_duck: vpose.duck_amount,
                    victim_angles: vpose.angles,
                    zone: if apose.zone.is_empty() {
                        vpose.zone.clone()
                    } else {
                        apose.zone.clone()
                    },
                    weapon: normalize_weapon_name(&raw_wep),
                    dmg_health,
                    actual_dmg,
                    hitgroup,
                    attacker_spotted_victim_onset: onset,
                    spotted_censored: censored,
                });
            }
            "player_death" => {
                let Some(vslot) = self.slot_from_event(ev, "userid", Some("userid_pawn")) else {
                    return Ok(());
                };
                let vsid = self.slots[vslot].steam_id.clone();
                let vname = self.slots[vslot].name.clone();
                if vsid.is_empty() {
                    return Ok(());
                }

                let vpose_living = self.latest_pose_or_live(vslot, ctx, true);
                let vpose_any = vpose_living
                    .clone()
                    .or_else(|| self.latest_pose_or_live(vslot, ctx, false));
                let Some(vpose) = vpose_any else {
                    return Ok(());
                };

                // Record unused utility & holding-grenade on death in RoundEconomyEntry
                let (mut cur_util, mut cur_holding) = ctx
                    .entities()
                    .get_by_handle(self.slots[vslot].pawn_handle as usize)
                    .ok()
                    .map(|p| Self::scan_pawn_util_value(ctx, p))
                    .unwrap_or((0, false));
                if cur_util == 0 && self.slots[vslot].last_util_value > 0 {
                    cur_util = self.slots[vslot].last_util_value;
                }
                if !cur_holding {
                    if let Some(ref lp) = vpose_living {
                        if is_grenade(&lp.weapon) {
                            cur_holding = true;
                        }
                    } else if self.slots[vslot].last_holding_grenade {
                        cur_holding = true;
                    }
                }
                if let Some(ar) = self.active_round.as_mut() {
                    if let Some(entry) = ar.player_money.get_mut(&vsid) {
                        entry.survived = false;
                        entry.unused_util_value_on_death = cur_util;
                        entry.died_holding_grenade = cur_holding;
                    }
                }

                // Nearest living teammate distance at death tick (for untraded solo detection)
                let mut nearest_tm: Option<f32> = None;
                for (oslot, other) in self.slots.iter().enumerate() {
                    if oslot == vslot || other.steam_id.is_empty() {
                        continue;
                    }
                    if let Some(opose) = self.latest_pose_or_live(oslot, ctx, true) {
                        if opose.side == vpose.side && opose.health > 0 {
                            let d = dist_2d(vpose.pos, opose.pos);
                            nearest_tm = Some(nearest_tm.map_or(d, |cur| cur.min(d)));
                        }
                    }
                }
                if let Some(nd) = nearest_tm {
                    self.nearest_teammate_on_death
                        .insert((round_no, tick, vsid.clone()), nd);
                }

                // Assists + flash assists
                if let Some(assister_slot) = self.slot_from_event(ev, "assister", Some("assister_pawn")) {
                    if assister_slot != vslot {
                        let asid = self.slots[assister_slot].steam_id.clone();
                        if !asid.is_empty() {
                            *self
                                .assists_by_player_round
                                .entry((asid.clone(), round_no))
                                .or_insert(0) += 1;
                            let assisted_flash: bool = ev
                                .get_value("assistedflash")
                                .and_then(|v| v.try_into())
                                .unwrap_or(false);
                            if assisted_flash {
                                *self.flash_assists_by_player.entry(asid).or_insert(0) += 1;
                            }
                        }
                    }
                }

                let Some(aslot) = self.slot_from_event(ev, "attacker", Some("attacker_pawn")) else {
                    return Ok(());
                };
                if aslot == vslot {
                    return Ok(());
                }
                let asid = self.slots[aslot].steam_id.clone();
                let aname = self.slots[aslot].name.clone();
                if asid.is_empty() {
                    return Ok(());
                }
                let Some(apose) = self.latest_pose_or_live(aslot, ctx, true)
                    .or_else(|| self.latest_pose_or_live(aslot, ctx, false))
                else {
                    return Ok(());
                };

                let raw_wep: String = ev
                    .get_value("weapon")
                    .and_then(|v| v.try_into())
                    .unwrap_or_default();
                let headshot: bool = ev.get_value("headshot").and_then(|v| v.try_into()).unwrap_or(false);
                let through_smoke: bool = ev.get_value("thrusmoke").and_then(|v| v.try_into()).unwrap_or(false);
                let penetrated: i32 = ev.get_value("penetrated").and_then(|v| v.try_into()).unwrap_or(0);
                let noscope: bool = ev.get_value("noscope").and_then(|v| v.try_into()).unwrap_or(false);
                let attacker_blind: bool = ev.get_value("attackerblind").and_then(|v| v.try_into()).unwrap_or(false);

                // Check if victim was blinded recently
                let victim_blind = self.raw_blinds.iter().rev().take(12).any(|bl| {
                    bl.round == round_no
                        && bl.victim_sid == vsid
                        && bl.tick <= tick
                        && (tick - bl.tick) as f32 / hz <= bl.duration_secs.max(1.0)
                });

                let (att_onset, att_cens) = self.spotted_onset_in_ring(vslot, aslot, tick, 250.0);
                let (vic_onset, vic_cens) = self.spotted_onset_in_ring(aslot, vslot, tick, 250.0);
                let mutual_spotted =
                    att_onset.is_some() && !att_cens && vic_onset.is_some() && !vic_cens && is_gun(&raw_wep);
                let unseen_death = vic_onset.is_none();

                let dist_units = dist_3d(apose.pos, vpose.pos);

                self.raw_deaths.push(RawDeathRecord {
                    round: round_no,
                    tick,
                    time_sec,
                    attacker_sid: asid,
                    attacker_name: aname,
                    attacker_side: apose.side,
                    attacker_pos: apose.pos,
                    attacker_eye_z: apose.eye_z,
                    attacker_angles: apose.angles,
                    victim_sid: vsid,
                    victim_name: vname,
                    victim_side: vpose.side,
                    victim_pos: vpose.pos,
                    victim_eye_z: vpose.eye_z,
                    victim_duck: vpose.duck_amount,
                    victim_angles: vpose.angles,
                    attacker_zone: apose.zone,
                    victim_zone: vpose.zone,
                    weapon: normalize_weapon_name(&raw_wep),
                    headshot,
                    through_smoke,
                    wallbang: penetrated > 0,
                    attacker_blind,
                    victim_blind,
                    noscope,
                    distance_units: dist_units,
                    attacker_spotted_victim_onset: att_onset,
                    victim_spotted_attacker_onset: vic_onset,
                    mutual_spotted,
                    unseen_death,
                });
            }
            "player_blind" => {
                let Some(vslot) = self.slot_from_event(ev, "userid", None) else {
                    return Ok(());
                };
                let Some(aslot) = self.slot_from_event(ev, "attacker", None) else {
                    return Ok(());
                };
                let vsid = self.slots[vslot].steam_id.clone();
                let asid = self.slots[aslot].steam_id.clone();
                if vsid.is_empty() || asid.is_empty() {
                    return Ok(());
                }
                let duration_secs: f32 = ev
                    .get_value("blind_duration")
                    .and_then(|v| v.try_into())
                    .unwrap_or(0.0);
                self.raw_blinds.push(RawBlindRecord {
                    round: round_no,
                    tick,
                    attacker_sid: asid,
                    attacker_side: self.slots[aslot].side,
                    victim_sid: vsid,
                    victim_side: self.slots[vslot].side,
                    duration_secs: duration_secs.max(0.0),
                });
            }
            "smokegrenade_detonate"
            | "flashbang_detonate"
            | "hegrenade_detonate"
            | "inferno_startburn" => {
                let Some(slot) = self.slot_from_event(ev, "userid", None) else {
                    return Ok(());
                };
                let sid = self.slots[slot].steam_id.clone();
                if sid.is_empty() {
                    return Ok(());
                }
                let x: f32 = ev.get_value("x").and_then(|v| v.try_into()).unwrap_or(0.0);
                let y: f32 = ev.get_value("y").and_then(|v| v.try_into()).unwrap_or(0.0);
                let z: f32 = ev.get_value("z").and_then(|v| v.try_into()).unwrap_or(0.0);
                let side = self.slots[slot].side;
                let zone = self.slots[slot]
                    .ring
                    .back()
                    .map_or_else(|| "Bilinmeyen bölge".to_string(), |p| p.zone.clone());

                let kind = match name {
                    "smokegrenade_detonate" => {
                        let entity_id: i32 = ev
                            .get_value("entityid")
                            .and_then(|v| v.try_into())
                            .unwrap_or(-1);
                        self.raw_smokes.push(RawSmokeWindow {
                            round: round_no,
                            entity_id,
                            start_tick: tick,
                            end_tick: tick + (hz * 20.0) as u32,
                            center: [x, y, z + SMOKE_CENTER_Z_OFFSET],
                        });
                        UtilityKind::Smoke
                    }
                    "flashbang_detonate" => UtilityKind::Flash,
                    "hegrenade_detonate" => UtilityKind::HeGrenade,
                    _ => {
                        if side == TeamSide::CT {
                            UtilityKind::Incendiary
                        } else {
                            UtilityKind::Molotov
                        }
                    }
                };

                self.utility_events.push(UtilityEvent {
                    round: round_no,
                    tick,
                    time_sec: (time_sec * 10.0).round() / 10.0,
                    thrower_steam_id: sid,
                    thrower_side: side,
                    kind,
                    pos: [x, y, z],
                    zone,
                    enemies_blinded: 0,
                    teammates_blinded: 0,
                    blind_duration_secs: 0.0,
                    team_blind_secs: 0.0,
                    damage_dealt: 0,
                });
            }
            "smokegrenade_expired" => {
                let entity_id: i32 = ev
                    .get_value("entityid")
                    .and_then(|v| v.try_into())
                    .unwrap_or(-1);
                if entity_id >= 0 {
                    if let Some(s) = self
                        .raw_smokes
                        .iter_mut()
                        .rev()
                        .find(|s| s.entity_id == entity_id && s.start_tick < tick)
                    {
                        s.end_tick = tick;
                    }
                }
            }
            "bomb_planted" => {
                let Some(slot) = self.slot_from_event(ev, "userid", Some("userid_pawn")) else {
                    return Ok(());
                };
                let sid = self.slots[slot].steam_id.clone();
                if !sid.is_empty() {
                    *self.plants_by_player.entry(sid).or_insert(0) += 1;
                }
                let pose = self.latest_pose_or_live(slot, ctx, false);
                let bomb_pos = pose.as_ref().map(|p| p.pos);
                let site_label = pose.as_ref().and_then(|p| {
                    let l = p.zone.to_ascii_lowercase();
                    if l.contains("a site") || l.contains("bombsite a") {
                        Some("A".to_string())
                    } else if l.contains("b site") || l.contains("bombsite b") {
                        Some("B".to_string())
                    } else {
                        None
                    }
                });
                if let Some(ar) = self.active_round.as_mut() {
                    ar.bomb_planted = true;
                    ar.bomb_plant_pos = bomb_pos;
                    ar.bomb_plant_time_sec = Some((time_sec * 10.0).round() / 10.0);
                    ar.bomb_site = site_label;
                }
            }
            "bomb_defused" => {
                if let Some(slot) = self.slot_from_event(ev, "userid", Some("userid_pawn")) {
                    let sid = self.slots[slot].steam_id.clone();
                    if !sid.is_empty() {
                        *self.defuses_by_player.entry(sid).or_insert(0) += 1;
                    }
                }
                if let Some(ar) = self.active_round.as_mut() {
                    ar.bomb_defused = true;
                }
            }
            "bomb_exploded" => {
                if let Some(ar) = self.active_round.as_mut() {
                    ar.bomb_exploded = true;
                }
            }
            _ => {}
        }

        Ok(())
    }
}

fn build_match_record(
    path: &Path,
    playback_ticks: u32,
    playback_time: f32,
    mut col: DemoCollector,
) -> MatchRecord {
    col.commit_active_round();

    let tick_rate = if col.tick_interval > 0.001 {
        (1.0 / col.tick_interval).round()
    } else if playback_ticks > 0 && playback_time > 1.0 {
        (playback_ticks as f32 / playback_time).round()
    } else {
        64.0
    };

    let duration_secs = if playback_time > 0.0 {
        playback_time
    } else if playback_ticks > 0 {
        playback_ticks as f32 / tick_rate
    } else {
        col.completed_rounds.iter().map(|r| r.duration_secs).sum()
    };

    let players_meta: Vec<RawPlayerIdentity> = col.players_by_sid.into_values().collect();
    let (duels, duel_agg) = crate::demo::duels::build_duel_encounters(
        tick_rate,
        &col.raw_fires,
        &col.raw_hurts,
        &col.raw_deaths,
        &col.raw_smokes,
    );

    let (players, kills) = compute_match_metrics(
        &col.map_name,
        tick_rate,
        &players_meta,
        &mut col.completed_rounds,
        &col.raw_deaths,
        &col.raw_fires,
        &col.raw_hurts,
        &col.raw_bullets,
        &col.raw_reloads,
        &col.raw_blinds,
        &mut col.utility_events,
        &duel_agg,
        col.raw_paths,
        &col.nearest_teammate_on_death,
        &col.flash_assists_by_player,
        &col.assists_by_player_round,
        &col.plants_by_player,
        &col.defuses_by_player,
    );

    let (ct_score, t_score) = if col.final_ct_score > 0 || col.final_t_score > 0 {
        (col.final_ct_score, col.final_t_score)
    } else {
        let ct = col
            .completed_rounds
            .iter()
            .filter(|r| r.winner == TeamSide::CT)
            .count() as u16;
        let t = col
            .completed_rounds
            .iter()
            .filter(|r| r.winner == TeamSide::T)
            .count() as u16;
        (ct, t)
    };

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("demo.dem")
        .to_string();
    let meta = std::fs::metadata(path).ok();
    let file_len = meta.as_ref().map_or(0, |m| m.len());
    let match_timestamp = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);

    let id = fnv1a_hex(&format!(
        "{file_name}:{file_len}:{}:{ct_score}:{t_score}",
        col.map_name
    ));

    MatchRecord {
        id,
        file_path: path.to_string_lossy().to_string(),
        file_name,
        source: MatchSource::LocalDemo,
        map_name: col.map_name,
        match_timestamp,
        duration_secs,
        tick_rate,
        ct_score,
        t_score,
        analysis_version: ANALYSIS_VERSION.to_string(),
        players,
        rounds: col.completed_rounds,
        duels,
        utility_events: col.utility_events,
        kills,
    }
}

/// Parses a CS2 `.dem` (or `.dem.bz2` / `.dem.gz`) file into a complete `MatchRecord`.
/// Drops all raw tick ring buffers before returning.
pub fn parse_demo_file(
    path: &Path,
    progress: Option<&dyn Fn(f32, &str)>,
) -> Result<MatchRecord, String> {
    if let Some(cb) = progress {
        cb(0.02, "Demo dosyası açılıyor...");
    }

    let mut file = File::open(path).map_err(|e| format!("Demo açılamadı: {e}"))?;
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic)
        .map_err(|e| format!("Demo başlığı okunamadı: {e}"))?;
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("Demo başa sarılamadı: {e}"))?;

    // Transparently support bzip2 / gzip compressed Valve/Faceit demos
    if &magic[..3] == b"BZh" {
        if let Some(cb) = progress {
            cb(0.08, "Bzip2 demo açılıyor...");
        }
        let mut raw = Vec::new();
        let mut dec = Bz2DecoderReader::new(BufReader::new(file));
        dec.read_to_end(&mut raw)
            .map_err(|e| format!("Bzip2 çözme hatası: {e}"))?;
        let mut parser =
            Parser::from_slice(&raw).map_err(|e| format!("Demo başlatılamadı: {e}"))?;
        return drive_parser(&mut parser, path, progress);
    }

    if magic[0] == 0x1f && magic[1] == 0x8b {
        if let Some(cb) = progress {
            cb(0.08, "Gzip demo açılıyor...");
        }
        let mut raw = Vec::new();
        let mut dec = GzDecoder::new(BufReader::new(file));
        dec.read_to_end(&mut raw)
            .map_err(|e| format!("Gzip çözme hatası: {e}"))?;
        let mut parser =
            Parser::from_slice(&raw).map_err(|e| format!("Demo başlatılamadı: {e}"))?;
        return drive_parser(&mut parser, path, progress);
    }

    if &magic != b"PBDEMS2\0" {
        return Err("Geçersiz CS2 Source 2 demo formatı (PBDEMS2 bulunamadı).".to_string());
    }

    let mut parser = Parser::from_reader(BufReader::with_capacity(256 * 1024, file))
        .map_err(|e| format!("Demo ayrıştırıcı hatası: {e}"))?;
    drive_parser(&mut parser, path, progress)
}

trait DriveableParser {
    fn drive(
        &mut self,
        path: &Path,
        progress: Option<&dyn Fn(f32, &str)>,
    ) -> Result<MatchRecord, String>;
}

impl<'a> DriveableParser for Parser<'a, source2_demo::reader::SliceReader<'a>> {
    fn drive(
        &mut self,
        path: &Path,
        progress: Option<&dyn Fn(f32, &str)>,
    ) -> Result<MatchRecord, String> {
        let playback_ticks = self.replay_info().playback_ticks() as u32;
        let playback_time = self.replay_info().playback_time();
        let obs = self.register_observer::<DemoCollector>();
        step_parser(self, playback_ticks, progress)?;
        let col = std::mem::take(&mut *obs.borrow_mut());
        Ok(build_match_record(path, playback_ticks, playback_time, col))
    }
}

impl<S: Read + Seek> DriveableParser for Parser<'static, source2_demo::reader::SeekableReader<S>> {
    fn drive(
        &mut self,
        path: &Path,
        progress: Option<&dyn Fn(f32, &str)>,
    ) -> Result<MatchRecord, String> {
        let playback_ticks = self.replay_info().playback_ticks() as u32;
        let playback_time = self.replay_info().playback_time();
        let obs = self.register_observer::<DemoCollector>();
        step_parser(self, playback_ticks, progress)?;
        let col = std::mem::take(&mut *obs.borrow_mut());
        Ok(build_match_record(path, playback_ticks, playback_time, col))
    }
}

fn drive_parser<P: DriveableParser>(
    parser: &mut P,
    path: &Path,
    progress: Option<&dyn Fn(f32, &str)>,
) -> Result<MatchRecord, String> {
    parser.drive(path, progress)
}

fn step_parser<P: DemoRunner>(
    parser: &mut P,
    total_ticks: u32,
    progress: Option<&dyn Fn(f32, &str)>,
) -> Result<(), String> {
    if let Some(cb) = progress {
        cb(0.10, "Tick akışı işleniyor...");
        if total_ticks > 2048 {
            let chunks = 16u32;
            let step = (total_ticks / chunks).max(512);
            let mut target = step;
            let mut cur_tick = 0u32;
            while target < total_ticks.saturating_sub(64) {
                if target > cur_tick {
                    parser
                        .run_to_tick(target)
                        .map_err(|e| format!("Demo tick hatası: {e}"))?;
                    cur_tick = target;
                    let frac = 0.10 + 0.80 * (target as f32 / total_ticks as f32);
                    cb(frac.min(0.90), "Round ve mekanikler çözümleniyor...");
                }
                target = target.saturating_add(step);
            }
        }
        parser
            .run_to_end()
            .map_err(|e| format!("Demo sonlandırma hatası: {e}"))?;
        cb(0.95, "Koçluk metrikleri hesaplanıyor...");
    } else {
        parser
            .run_to_end()
            .map_err(|e| format!("Demo ayrıştırma hatası: {e}"))?;
    }
    Ok(())
}

/// Fast header-only map discovery for library listing (<1 ms for uncompressed `.dem`).
pub fn quick_demo_map_hint(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut header = [0u8; 16];
    file.read_exact(&mut header).ok()?;
    if !header.starts_with(b"PBDEMS2\0") {
        return None;
    }

    let read_var_u32 = |f: &mut File| -> Option<u32> {
        let mut val = 0u32;
        for shift in (0..=28).step_by(7) {
            let mut b = [0u8; 1];
            f.read_exact(&mut b).ok()?;
            val |= u32::from(b[0] & 0x7f) << shift;
            if b[0] < 0x80 {
                return Some(val);
            }
        }
        Some(val)
    };

    // Inspect the first few outer demo commands starting at offset 16 for DemFileHeader (id = 1)
    let compression_flag = EDemoCommands::DemIsCompressed as u32;
    let file_header_id = EDemoCommands::DemFileHeader as u32;
    for _ in 0..4 {
        let flags = read_var_u32(&mut file)?;
        let _tick = read_var_u32(&mut file)?;
        let size = read_var_u32(&mut file)?;
        let id = flags & !compression_flag;
        let compressed = (flags & compression_flag) != 0;
        if size > 1_048_576 {
            return None;
        }
        if id == file_header_id {
            let mut buf = vec![0u8; size as usize];
            file.read_exact(&mut buf).ok()?;
            let msg = if compressed {
                drop(buf);
                let f = File::open(path).ok()?;
                let mut parser = Parser::from_reader(BufReader::new(f)).ok()?;
                #[derive(Default)]
                struct HintObs(String);
                #[observer]
                impl HintObs {
                    #[on_message]
                    fn on_hdr(&mut self, _ctx: &Context, h: CDemoFileHeader) -> ObserverResult {
                        self.0 = h.map_name().to_string();
                        Ok(())
                    }
                }
                let obs = parser.register_observer::<HintObs>();
                let _ = parser.run_to_tick(0);
                let name = obs.borrow().0.clone();
                return (!name.is_empty()).then_some(name);
            } else {
                CDemoFileHeader::decode(buf.as_slice()).ok()?
            };
            let m = msg.map_name().to_string();
            return (!m.is_empty()).then_some(m);
        } else {
            file.seek(SeekFrom::Current(i64::from(size))).ok()?;
        }
    }
    None
}
