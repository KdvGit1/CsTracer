use crate::gsi::advisor::LiveAdvisor;
use crate::model::{
    GamePerformanceState, LiveAllyState, LiveGsiState, LiveWeapon, TeamSide,
};
use serde_json::Value;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response, StatusCode};

pub const DEFAULT_GSI_PORT: u16 = 43119;
pub const GSI_STALE_TIMEOUT_MS: i64 = 7_000;
const MAX_GSI_BODY_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone)]
struct PosSample {
    x: f32,
    y: f32,
    time_ms: i64,
}

#[derive(Debug, Clone)]
struct WeaponSample {
    name: String,
    clip: u32,
    state: String,
}

#[derive(Debug, Clone, Copy)]
struct WeaponMovementRule {
    threshold_speed: f32,
    run_and_gun: bool,
    label: &'static str,
}

fn weapon_movement_rule(name: &str, kind: &str) -> WeaponMovementRule {
    let n = name.to_ascii_lowercase();
    let k = kind.to_ascii_lowercase();

    if n.contains("awp")
        || n.contains("ssg")
        || n.contains("scar20")
        || n.contains("g3sg1")
        || k == "sniperrifle"
    {
        return WeaponMovementRule {
            threshold_speed: 20.0,
            run_and_gun: false,
            label: "Keskin Nişancı",
        };
    }

    if n.contains("ak47")
        || n.contains("m4a")
        || n.contains("galil")
        || n.contains("famas")
        || n.contains("aug")
        || n.contains("sg55")
        || k == "rifle"
    {
        let label = if n.contains("ak47") {
            "AK-47"
        } else if n.contains("m4a1") {
            "M4A1-S"
        } else if n.contains("m4a4") {
            "M4A4"
        } else {
            "Piyade Tüfeği"
        };
        return WeaponMovementRule {
            threshold_speed: 65.0,
            run_and_gun: false,
            label,
        };
    }

    if n.contains("deagle") || n.contains("revolver") {
        return WeaponMovementRule {
            threshold_speed: 45.0,
            run_and_gun: false,
            label: "Desert Eagle",
        };
    }

    if k == "submachinegun"
        || k == "shotgun"
        || n.contains("mac10")
        || n.contains("mp9")
        || n.contains("mp7")
        || n.contains("mp5")
        || n.contains("p90")
        || n.contains("bizon")
        || n.contains("ump45")
        || n.contains("xm1014")
        || n.contains("mag7")
        || n.contains("nova")
        || n.contains("sawedoff")
        || n.contains("tec9")
        || n.contains("glock")
        || n.contains("elite")
        || n.contains("fiveseven")
    {
        return WeaponMovementRule {
            threshold_speed: 230.0,
            run_and_gun: true,
            label: "Mobil Silah",
        };
    }

    WeaponMovementRule {
        threshold_speed: 75.0,
        run_and_gun: false,
        label: "Hassas Tabanca",
    }
}

fn is_training_map_name(map_name: &str, map_mode: &str) -> bool {
    let m = map_name.to_ascii_lowercase();
    let mode = map_mode.to_ascii_lowercase();
    mode == "custom"
        || m.contains("aim_")
        || m.contains("training")
        || m.contains("yprac")
        || m.contains("refrag")
        || m.contains("workshop")
        || m.contains("fast_aim")
        || m.contains("prefire")
}

/// Stateful pure-Rust Valve CS2 GSI processor.
/// Separates telemetry delta math from HTTP transport for zero-flake testing.
#[derive(Debug)]
pub struct GsiTracker {
    state: LiveGsiState,
    advisor: LiveAdvisor,
    last_pos: Option<PosSample>,
    last_weapon: Option<WeaponSample>,
    prev_map_name: String,
    prev_map_phase: String,
    prev_round: u16,
    prev_round_kills: u8,
    prev_match_kills: u16,
    prev_health: u32,
    died_this_round: bool,
    last_round_won: Option<bool>,
    last_scored_round: Option<(u16, String)>,
    loss_tier: u8,
    pistol_pending: bool,
    round_mistakes: Vec<String>,
}

impl Default for GsiTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl GsiTracker {
    pub fn new() -> Self {
        Self {
            state: LiveGsiState {
                loss_bonus: 1400,
                ..Default::default()
            },
            advisor: LiveAdvisor::new(),
            last_pos: None,
            last_weapon: None,
            prev_map_name: String::new(),
            prev_map_phase: String::new(),
            prev_round: 0,
            prev_round_kills: 0,
            prev_match_kills: 0,
            prev_health: 100,
            died_this_round: false,
            last_round_won: None,
            last_scored_round: None,
            loss_tier: 0,
            pistol_pending: true,
            round_mistakes: Vec::new(),
        }
    }

    pub fn snapshot(&self, now_unix_ms: i64) -> LiveGsiState {
        let mut s = self.state.clone();
        let is_stale =
            s.last_packet_unix_ms == 0 || (now_unix_ms - s.last_packet_unix_ms) > GSI_STALE_TIMEOUT_MS;
        if is_stale {
            s.connected = false;
            s.performance_state = GamePerformanceState::Idle;
        }
        s
    }

    pub fn state_mut_ref(&self) -> &LiveGsiState {
        &self.state
    }

    pub fn process_payload_str(&mut self, raw_json: &str, now_unix_ms: i64) -> Result<(), String> {
        let value: Value =
            serde_json::from_str(raw_json).map_err(|e| format!("Geçersiz GSI JSON: {e}"))?;
        if !value.is_object() {
            return Err("GSI JSON kök nesnesi geçersiz.".to_string());
        }
        self.process_value(&value, now_unix_ms);
        Ok(())
    }

    pub fn process_value(&mut self, payload: &Value, now_unix_ms: i64) {
        self.state.connected = true;
        self.state.last_packet_unix_ms = now_unix_ms;

        let provider_steam_id = payload
            .get("provider")
            .and_then(|p| p.get("steamid"))
            .and_then(json_str)
            .unwrap_or_default();

        // 1. Map & Match Metadata
        if let Some(map_obj) = payload.get("map").and_then(Value::as_object) {
            if let Some(name) = map_obj.get("name").and_then(json_str) {
                let clean = name.strip_prefix("de_").unwrap_or(&name).to_string();
                self.state.map_name = clean;
            }
            if let Some(mode) = map_obj.get("mode").and_then(json_str) {
                self.state.map_mode = mode;
            }
            if let Some(phase) = map_obj.get("phase").and_then(json_str) {
                self.state.map_phase = phase.to_ascii_lowercase();
            }
            if let Some(round) = map_obj.get("round").and_then(json_u16) {
                self.state.round = round;
            }
            if let Some(ct_score) = map_obj
                .get("team_ct")
                .and_then(|t| t.get("score"))
                .and_then(json_u16)
            {
                self.state.ct_score = ct_score;
            }
            if let Some(t_score) = map_obj
                .get("team_t")
                .and_then(|t| t.get("score"))
                .and_then(json_u16)
            {
                self.state.t_score = t_score;
            }
            if payload
                .get("player")
                .and_then(|p| p.get("activity"))
                .and_then(json_str)
                .is_none()
            {
                self.state.local_activity.clear();
            }
        }

        self.state.is_training_map =
            is_training_map_name(&self.state.map_name, &self.state.map_mode);

        // Detect new match / map change / halftime reset
        let cur_round = self.state.round;
        let is_new_match = (!self.prev_map_name.is_empty()
            && !self.state.map_name.is_empty()
            && self.state.map_name != self.prev_map_name)
            || (self.prev_map_phase == "gameover"
                && (self.state.map_phase == "warmup" || self.state.map_phase == "live"))
            || (self.prev_round > 2 && cur_round + 1 < self.prev_round);

        if is_new_match {
            self.reset_match_metrics();
        }

        // MR12 Halftime reset when entering round 13 (or 12 total rounds played)
        if self.prev_round <= 12 && cur_round == 13 {
            self.loss_tier = 0;
            self.pistol_pending = true;
            self.state.consecutive_losses = 0;
            self.state.loss_bonus = 1400;
        } else if cur_round == 1 && self.prev_round == 0 {
            self.loss_tier = 0;
            self.pistol_pending = true;
            self.state.consecutive_losses = 0;
            self.state.loss_bonus = 1400;
        }

        // 2. Round & Phase Countdowns
        let mut pending_win_team: Option<String> = None;
        if let Some(round_obj) = payload.get("round").and_then(Value::as_object) {
            if let Some(phase) = round_obj.get("phase").and_then(json_str) {
                self.state.round_phase = phase.to_ascii_lowercase();
            }
            if let Some(bomb) = round_obj.get("bomb").and_then(json_str) {
                self.state.bomb_state = bomb.to_ascii_lowercase();
            } else if self.state.round_phase == "freezetime" {
                self.state.bomb_state = "carried".to_string();
            }
            if let Some(win_team) = round_obj.get("win_team").and_then(json_str) {
                pending_win_team = Some(win_team);
            }
        }

        if let Some(pc_obj) = payload.get("phase_countdowns").and_then(Value::as_object) {
            if let Some(phase) = pc_obj.get("phase").and_then(json_str) {
                if !phase.is_empty() {
                    self.state.round_phase = phase.to_ascii_lowercase();
                }
            }
            self.state.phase_ends_in = pc_obj.get("phase_ends_in").and_then(json_f32);
        }

        // 3. Bomb object (overrides countdown / defusing state)
        if let Some(bomb_obj) = payload.get("bomb").and_then(Value::as_object) {
            if let Some(bstate) = bomb_obj.get("state").and_then(json_str) {
                self.state.bomb_state = bstate.to_ascii_lowercase();
            }
            self.state.bomb_countdown = bomb_obj.get("countdown").and_then(json_f32);
        }

        // 4. Local Player State (works completely on player+map+round+previously in MM!)
        let mut spectating_flag = false;
        if let Some(player_obj) = payload.get("player").and_then(Value::as_object) {
            if let Some(name) = player_obj.get("name").and_then(json_str) {
                self.state.local_name = name;
            }
            if let Some(sid) = player_obj.get("steamid").and_then(json_str) {
                self.state.local_steam_id = sid;
            }
            if let Some(act) = player_obj.get("activity").and_then(json_str) {
                self.state.local_activity = act.to_ascii_lowercase();
            }
            if let Some(team_str) = player_obj.get("team").and_then(json_str) {
                self.state.local_team = parse_team_side(&team_str);
            }
            if player_obj.get("observer_slot").is_some() {
                spectating_flag = true;
            }

            if let Some(st) = player_obj.get("state").and_then(Value::as_object) {
                if let Some(hp) = st.get("health").and_then(json_u32) {
                    if self.prev_health > 0 && hp == 0 {
                        self.died_this_round = true;
                    }
                    self.prev_health = hp;
                    self.state.health = hp;
                }
                if let Some(armor) = st.get("armor").and_then(json_u32) {
                    self.state.armor = armor;
                }
                if let Some(helmet) = st.get("helmet").and_then(json_bool) {
                    self.state.helmet = helmet;
                }
                if let Some(kit) = st.get("defusekit").and_then(json_bool) {
                    self.state.defuse_kit = kit;
                }
                if let Some(flashed) = st.get("flashed").and_then(json_u8) {
                    self.state.flashed = flashed;
                }
                if let Some(smoked) = st.get("smoked").and_then(json_u8) {
                    self.state.smoked = smoked;
                }
                if let Some(burning) = st.get("burning").and_then(json_u8) {
                    self.state.burning = burning;
                }
                if let Some(money) = st.get("money").and_then(json_u32) {
                    self.state.money = money;
                }
                if let Some(equip) = st.get("equip_value").and_then(json_u32) {
                    self.state.equip_value = equip;
                }
                if let Some(rk) = st.get("round_kills").and_then(json_u8) {
                    if self.state.is_training_map && rk > self.prev_round_kills {
                        self.state.training_kills = self
                            .state
                            .training_kills
                            .saturating_add((rk - self.prev_round_kills) as u32);
                    }
                    self.prev_round_kills = rk;
                    self.state.round_kills = rk;
                }
                if let Some(rkhs) = st.get("round_killhs").and_then(json_u8) {
                    self.state.round_killhs = rkhs;
                }
                if let Some(rdmg) = st.get("round_totaldmg").and_then(json_u32) {
                    self.state.round_totaldmg = rdmg;
                }
            }

            if let Some(ms) = player_obj.get("match_stats").and_then(Value::as_object) {
                if let Some(kills) = ms.get("kills").and_then(json_u16) {
                    if self.state.is_training_map && kills > self.prev_match_kills {
                        // Avoid double counting if round_kills already incremented in same round
                        let diff = kills - self.prev_match_kills;
                        if self.state.training_kills < kills as u32 {
                            self.state.training_kills =
                                self.state.training_kills.max(kills as u32);
                        } else {
                            let _ = diff;
                        }
                    }
                    self.prev_match_kills = kills;
                    self.state.match_kills = kills;
                }
                if let Some(deaths) = ms.get("deaths").and_then(json_u16) {
                    self.state.match_deaths = deaths;
                }
                if let Some(assists) = ms.get("assists").and_then(json_u16) {
                    self.state.match_assists = assists;
                }
                if let Some(mvps) = ms.get("mvps").and_then(json_u16) {
                    self.state.match_mvps = mvps;
                }
                if let Some(score) = ms.get("score").and_then(json_u32) {
                    self.state.match_score = score;
                }
            }

            // Position & Horizontal Speed estimation (dt in [0.03s, 1.2s])
            let my_id = &self.state.local_steam_id;
            let raw_pos = player_obj.get("position").or_else(|| {
                if my_id.is_empty() {
                    None
                } else {
                    payload
                        .get("allplayers")
                        .and_then(|ap| ap.get(my_id))
                        .and_then(|p| p.get("position"))
                }
            });

            if let Some(pos) = raw_pos.and_then(parse_vec3) {
                if let Some(prev) = &self.last_pos {
                    let dt = (now_unix_ms - prev.time_ms) as f32 / 1000.0;
                    if (0.03..=1.2).contains(&dt) {
                        let dist_2d = (pos[0] - prev.x).hypot(pos[1] - prev.y);
                        let instant = dist_2d / dt;
                        if instant < 3.5 {
                            self.state.est_speed = 0.0;
                        } else {
                            let smoothed = instant * 0.75 + self.state.est_speed * 0.25;
                            self.state.est_speed = smoothed.min(320.0);
                        }
                    }
                }
                self.last_pos = Some(PosSample {
                    x: pos[0],
                    y: pos[1],
                    time_ms: now_unix_ms,
                });
            }

            // Weapons & Grenades
            if let Some(weapons_obj) = player_obj.get("weapons").and_then(Value::as_object) {
                let mut grenades = Vec::new();
                let mut active: Option<LiveWeapon> = None;

                for w_val in weapons_obj.values() {
                    let Some(w_obj) = w_val.as_object() else {
                        continue;
                    };
                    let raw_name = w_obj.get("name").and_then(json_str).unwrap_or_default();
                    let clean_name = raw_name
                        .strip_prefix("weapon_")
                        .unwrap_or(&raw_name)
                        .to_string();
                    let kind = w_obj
                        .get("type")
                        .and_then(json_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let state_str = w_obj
                        .get("state")
                        .and_then(json_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let ammo_clip = w_obj.get("ammo_clip").and_then(json_u32);
                    let ammo_reserve = w_obj.get("ammo_reserve").and_then(json_u32);

                    let lower = clean_name.to_ascii_lowercase();
                    if kind == "grenade"
                        || lower.contains("grenade")
                        || lower.contains("molotov")
                        || lower.contains("flashbang")
                    {
                        let count = ammo_reserve.unwrap_or(1).max(1);
                        for _ in 0..count {
                            grenades.push(clean_name.clone());
                        }
                    }

                    if state_str == "active" || state_str == "reloading" || state_str == "firing" {
                        active = Some(LiveWeapon {
                            name: clean_name,
                            kind,
                            state: state_str,
                            ammo_clip,
                            ammo_reserve,
                        });
                    }
                }

                self.state.grenades = grenades;
                if let Some(ref wp) = active {
                    self.process_weapon_deltas(wp);
                }
                self.state.active_weapon = active;
            }
        }

        if let Some(win_team) = pending_win_team {
            self.apply_round_win_team(&win_team);
        }

        // 5. Spectator / GOTV / Demo `allplayers` expansion
        self.state.spectator_allies.clear();
        if let Some(all_players) = payload.get("allplayers").and_then(Value::as_object) {
            if !all_players.is_empty() {
                if !provider_steam_id.is_empty()
                    && !self.state.local_steam_id.is_empty()
                    && provider_steam_id != self.state.local_steam_id
                {
                    spectating_flag = true;
                }
                for (sid, p_val) in all_players {
                    let Some(p_obj) = p_val.as_object() else {
                        continue;
                    };
                    let p_team = p_obj
                        .get("team")
                        .and_then(json_str)
                        .map(|s| parse_team_side(&s))
                        .unwrap_or(TeamSide::Unknown);
                    if self.state.local_team != TeamSide::Unknown
                        && p_team != self.state.local_team
                    {
                        continue;
                    }
                    if sid == &self.state.local_steam_id && all_players.len() > 1 {
                        continue;
                    }
                    let st = p_obj.get("state").and_then(Value::as_object);
                    let (mut active_wp, grenades) = extract_ally_weapons(p_obj.get("weapons"));
                    if active_wp.is_empty() {
                        active_wp = "-".to_string();
                    }
                    self.state.spectator_allies.push(LiveAllyState {
                        name: p_obj
                            .get("name")
                            .and_then(json_str)
                            .unwrap_or_else(|| "Takım Arkadaşı".to_string()),
                        team: p_team,
                        health: st.and_then(|s| s.get("health")).and_then(json_u32).unwrap_or(0),
                        armor: st.and_then(|s| s.get("armor")).and_then(json_u32).unwrap_or(0),
                        money: st.and_then(|s| s.get("money")).and_then(json_u32).unwrap_or(0),
                        weapon: active_wp,
                        grenades,
                    });
                }
            }
        }

        // 6. Performance State classification
        let in_menu = self.state.local_activity == "menu"
            || self.state.map_name.is_empty()
            || self.state.map_phase == "gameover";
        self.state.performance_state = if in_menu {
            GamePerformanceState::Menu
        } else if spectating_flag {
            GamePerformanceState::Spectating
        } else {
            GamePerformanceState::Active
        };

        // 7. Live Tactical Advisor update on round transitions / key moments
        let prev_round_died = self.died_this_round;
        let prev_round_kills = self.prev_round_kills;
        if let Some(card) = self.advisor.evaluate_transition(
            &self.state,
            &self.round_mistakes,
            self.last_round_won,
            prev_round_kills,
            prev_round_died,
        ) {
            self.state.advice = Some(card);
        }

        if self.state.round_phase == "freezetime" && self.prev_round != cur_round {
            self.round_mistakes.clear();
            self.died_this_round = false;
            self.prev_round_kills = 0;
            self.prev_health = 100;
        }

        self.prev_map_name = self.state.map_name.clone();
        self.prev_map_phase = self.state.map_phase.clone();
        self.prev_round = cur_round;
    }

    fn process_weapon_deltas(&mut self, current: &LiveWeapon) {
        let Some(clip) = current.ammo_clip else {
            self.last_weapon = None;
            return;
        };

        if let Some(prev) = &self.last_weapon {
            if prev.name == current.name {
                // Unnecessary reload detection (reloading with >= 18 bullets in magazine)
                if current.state == "reloading"
                    && prev.state != "reloading"
                    && prev.clip >= 18
                {
                    self.state.live_unnecessary_reloads =
                        self.state.live_unnecessary_reloads.saturating_add(1);
                    self.round_mistakes.push(format!(
                        "Şarjöründe {} mermi varken açık alanda gereksiz reload yaptın.",
                        prev.clip
                    ));
                }

                // Weapon-aware live moving shots vs stable shots
                if prev.clip > 0
                    && clip < prev.clip
                    && current.kind != "knife"
                    && current.kind != "c4"
                    && current.kind != "grenade"
                {
                    let delta_shots = prev.clip - clip;
                    if self.state.is_training_map {
                        self.state.training_shots =
                            self.state.training_shots.saturating_add(delta_shots);
                    }
                    let rule = weapon_movement_rule(&current.name, &current.kind);
                    if rule.run_and_gun {
                        self.state.live_stable_shots =
                            self.state.live_stable_shots.saturating_add(delta_shots);
                    } else if self.state.est_speed > rule.threshold_speed {
                        self.state.live_moving_shots =
                            self.state.live_moving_shots.saturating_add(delta_shots);
                        self.round_mistakes.push(format!(
                            "{} ile koşarak sıktın (Hız: {:.0} u/s). Ateş etmeden önce counter-strafe yap!",
                            rule.label, self.state.est_speed
                        ));
                    } else {
                        self.state.live_stable_shots =
                            self.state.live_stable_shots.saturating_add(delta_shots);
                    }
                }
            }
        }

        self.last_weapon = Some(WeaponSample {
            name: current.name.clone(),
            clip,
            state: current.state.clone(),
        });
    }

    fn apply_round_win_team(&mut self, win_team_raw: &str) {
        let winner = parse_team_side(win_team_raw);
        if winner == TeamSide::Unknown || self.state.local_team == TeamSide::Unknown {
            return;
        }
        let key = (self.state.round, winner.label_tr().to_string());
        if self.last_scored_round.as_ref() == Some(&key) {
            return;
        }
        self.last_scored_round = Some(key);

        let won = winner == self.state.local_team;
        self.last_round_won = Some(won);

        if won {
            self.state.consecutive_losses = 0;
            if self.pistol_pending {
                self.pistol_pending = false;
                self.loss_tier = 0;
            } else {
                self.loss_tier = self.loss_tier.saturating_sub(1);
            }
        } else {
            self.state.consecutive_losses = self.state.consecutive_losses.saturating_add(1);
            if self.pistol_pending {
                self.pistol_pending = false;
                self.loss_tier = 1; // Pistol loss -> $1900
            } else {
                self.loss_tier = (self.loss_tier + 1).min(4);
            }
        }
        self.state.loss_bonus = 1400 + 500 * (self.loss_tier as u32);
    }

    fn reset_match_metrics(&mut self) {
        self.state.live_moving_shots = 0;
        self.state.live_stable_shots = 0;
        self.state.live_unnecessary_reloads = 0;
        self.state.training_shots = 0;
        self.state.training_kills = 0;
        self.state.consecutive_losses = 0;
        self.state.loss_bonus = 1400;
        self.state.est_speed = 0.0;
        self.state.advice = None;
        self.last_pos = None;
        self.last_weapon = None;
        self.prev_round_kills = 0;
        self.prev_match_kills = 0;
        self.prev_health = 100;
        self.died_this_round = false;
        self.last_round_won = None;
        self.last_scored_round = None;
        self.loss_tier = 0;
        self.pistol_pending = true;
        self.round_mistakes.clear();
        self.advisor.reset_match();
    }
}

fn extract_ally_weapons(weapons_val: Option<&Value>) -> (String, Vec<String>) {
    let Some(weapons_obj) = weapons_val.and_then(Value::as_object) else {
        return (String::new(), Vec::new());
    };
    let mut active_weapon = String::new();
    let mut fallback_weapon = String::new();
    let mut grenades = Vec::new();

    for w_val in weapons_obj.values() {
        let Some(w) = w_val.as_object() else {
            continue;
        };
        let raw_name = w.get("name").and_then(json_str).unwrap_or_default();
        let clean = raw_name
            .strip_prefix("weapon_")
            .unwrap_or(&raw_name)
            .to_string();
        let kind = w
            .get("type")
            .and_then(json_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let state = w
            .get("state")
            .and_then(json_str)
            .unwrap_or_default()
            .to_ascii_lowercase();

        let lower = clean.to_ascii_lowercase();
        if kind == "grenade"
            || lower.contains("grenade")
            || lower.contains("molotov")
            || lower.contains("flashbang")
        {
            let count = w.get("ammo_reserve").and_then(json_u32).unwrap_or(1).max(1);
            for _ in 0..count {
                grenades.push(clean.clone());
            }
            continue;
        }

        if state == "active" || state == "reloading" || state == "firing" {
            active_weapon = clean.clone();
        }
        if kind == "rifle" || kind == "sniperrifle" || kind == "submachinegun" || fallback_weapon.is_empty()
        {
            if kind != "knife" && kind != "c4" {
                fallback_weapon = clean;
            }
        }
    }

    if active_weapon.is_empty() {
        active_weapon = fallback_weapon;
    }
    (active_weapon, grenades)
}

fn parse_team_side(raw: &str) -> TeamSide {
    match raw.trim().to_ascii_uppercase().as_str() {
        "CT" | "3" => TeamSide::CT,
        "T" | "2" => TeamSide::T,
        _ => TeamSide::Unknown,
    }
}

fn json_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn json_f32(v: &Value) -> Option<f32> {
    match v {
        Value::Number(n) => n.as_f64().map(|x| x as f32).filter(|x| x.is_finite()),
        Value::String(s) => s.trim().parse::<f32>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

fn json_u32(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .or_else(|| n.as_i64().filter(|&x| x >= 0).and_then(|x| u32::try_from(x).ok())),
        Value::String(s) => {
            let trimmed = s.trim();
            trimmed
                .parse::<u32>()
                .ok()
                .or_else(|| trimmed.parse::<f64>().ok().filter(|x| *x >= 0.0).map(|x| x as u32))
        }
        _ => None,
    }
}

fn json_u16(v: &Value) -> Option<u16> {
    json_u32(v).and_then(|x| u16::try_from(x).ok())
}

fn json_u8(v: &Value) -> Option<u8> {
    json_u32(v).and_then(|x| u8::try_from(x).ok())
}

fn json_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_i64().map(|x| x != 0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Parses Valve `"x, y, z"` strings (or arrays/objects) into `[f32; 3]`.
pub fn parse_vec3(v: &Value) -> Option<[f32; 3]> {
    match v {
        Value::String(s) => {
            let mut parts = s.split(',').map(|p| p.trim().parse::<f32>().ok());
            let x = parts.next()??;
            let y = parts.next()??;
            let z = parts.next().flatten().unwrap_or(0.0);
            if x.is_finite() && y.is_finite() && z.is_finite() {
                Some([x, y, z])
            } else {
                None
            }
        }
        Value::Array(arr) if arr.len() >= 2 => {
            let x = json_f32(&arr[0])?;
            let y = json_f32(&arr[1])?;
            let z = arr.get(2).and_then(json_f32).unwrap_or(0.0);
            Some([x, y, z])
        }
        Value::Object(obj) => {
            let x = obj.get("x").and_then(json_f32)?;
            let y = obj.get("y").and_then(json_f32)?;
            let z = obj.get("z").and_then(json_f32).unwrap_or(0.0);
            Some([x, y, z])
        }
        _ => None,
    }
}

fn unix_ms_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Local loopback CS2 Game State Integration HTTP Server (`tiny_http`).
pub struct GsiServer {
    port: u16,
    shared_state: Arc<Mutex<LiveGsiState>>,
    stop_flag: Arc<AtomicBool>,
    http_server: Arc<tiny_http::Server>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl GsiServer {
    pub fn start(
        port: u16,
        on_update: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<Self, String> {
        let effective_port = if port == 0 { DEFAULT_GSI_PORT } else { port };
        let bind_addr = format!("127.0.0.1:{effective_port}");
        let server = tiny_http::Server::http(&bind_addr)
            .map_err(|e| format!("GSI HTTP sunucusu {bind_addr} adresinde başlatılamadı: {e}"))?;
        let http_server = Arc::new(server);
        let shared_state = Arc::new(Mutex::new(LiveGsiState {
            loss_bonus: 1400,
            ..Default::default()
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let srv_ref = Arc::clone(&http_server);
        let state_ref = Arc::clone(&shared_state);
        let stop_ref = Arc::clone(&stop_flag);

        let handle = thread::Builder::new()
            .name("tracer-gsi-server".to_string())
            .spawn(move || {
                let mut tracker = GsiTracker::new();
                while !stop_ref.load(Ordering::Relaxed) {
                    let req = match srv_ref.recv() {
                        Ok(r) => r,
                        Err(_) => break,
                    };
                    if stop_ref.load(Ordering::Relaxed) {
                        let _ = req.respond(Response::empty(StatusCode(503)));
                        break;
                    }
                    dispatch_request(
                        req,
                        effective_port,
                        &mut tracker,
                        &state_ref,
                        on_update.as_ref(),
                    );
                }
            })
            .map_err(|e| format!("GSI dinleyici iş parçacığı başlatılamadı: {e}"))?;

        Ok(Self {
            port: effective_port,
            shared_state,
            stop_flag,
            http_server,
            worker: Mutex::new(Some(handle)),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn shared_state(&self) -> Arc<Mutex<LiveGsiState>> {
        Arc::clone(&self.shared_state)
    }

    pub fn snapshot(&self) -> LiveGsiState {
        let mut s = match self.shared_state.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let now = unix_ms_now();
        if s.last_packet_unix_ms == 0 || (now - s.last_packet_unix_ms) > GSI_STALE_TIMEOUT_MS {
            s.connected = false;
            s.performance_state = GamePerformanceState::Idle;
        }
        s
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.http_server.unblock();
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for GsiServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn json_header() -> Option<Header> {
    Header::from_bytes("Content-Type", "application/json; charset=utf-8").ok()
}

fn respond_json(req: tiny_http::Request, status: u16, body: String) {
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    if let Some(hdr) = json_header() {
        resp = resp.with_header(hdr);
    }
    let _ = req.respond(resp);
}

fn dispatch_request(
    mut req: tiny_http::Request,
    port: u16,
    tracker: &mut GsiTracker,
    shared_state: &Arc<Mutex<LiveGsiState>>,
    on_update: Option<&Arc<dyn Fn() + Send + Sync>>,
) {
    let path = req.url().split('?').next().unwrap_or("/");
    match (req.method(), path) {
        (&Method::Get, "/health") => {
            let snap = tracker.snapshot(unix_ms_now());
            let body = serde_json::json!({
                "ok": true,
                "port": port,
                "connected": snap.connected,
                "map": snap.map_name,
                "round": snap.round,
            })
            .to_string();
            respond_json(req, 200, body);
        }
        (&Method::Get, "/gsi/state") => {
            let snap = tracker.snapshot(unix_ms_now());
            if let Ok(mut guard) = shared_state.lock() {
                *guard = snap.clone();
            }
            let body = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            respond_json(req, 200, body);
        }
        (&Method::Post, "/gsi") | (&Method::Post, "/") => {
            let mut buf = Vec::with_capacity(4096);
            let read_res = req
                .as_reader()
                .take((MAX_GSI_BODY_BYTES + 1) as u64)
                .read_to_end(&mut buf);

            if let Err(err) = read_res {
                respond_json(
                    req,
                    400,
                    serde_json::json!({ "ok": false, "error": err.to_string() }).to_string(),
                );
                return;
            }
            if buf.len() > MAX_GSI_BODY_BYTES {
                respond_json(
                    req,
                    413,
                    r#"{"ok":false,"error":"Payload exceeds 256 KB limit"}"#.to_string(),
                );
                return;
            }

            let raw = match std::str::from_utf8(&buf) {
                Ok(s) => s,
                Err(_) => {
                    respond_json(req, 400, r#"{"ok":false,"error":"Invalid UTF-8"}"#.to_string());
                    return;
                }
            };

            let now = unix_ms_now();
            match tracker.process_payload_str(raw, now) {
                Ok(()) => {
                    let snap = tracker.snapshot(now);
                    if let Ok(mut guard) = shared_state.lock() {
                        *guard = snap;
                    }
                    if let Some(cb) = on_update {
                        cb();
                    }
                    respond_json(req, 200, r#"{"ok":true}"#.to_string());
                }
                Err(err) => {
                    respond_json(
                        req,
                        400,
                        serde_json::json!({ "ok": false, "error": err }).to_string(),
                    );
                }
            }
        }
        _ => {
            respond_json(req, 404, r#"{"ok":false,"error":"Not found"}"#.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valve_string_floats_and_vec3_positions() {
        let mut tracker = GsiTracker::new();
        let p1 = r#"{
            "provider": { "steamid": "76561198000000001" },
            "map": { "name": "de_mirage", "mode": "competitive", "phase": "live", "round": 5, "team_ct": {"score": 3}, "team_t": {"score": 2} },
            "round": { "phase": "live", "bomb": "planted" },
            "phase_countdowns": { "phase": "bomb", "phase_ends_in": "36.4" },
            "bomb": { "state": "planted", "countdown": "36.4" },
            "player": {
                "steamid": "76561198000000001",
                "name": "Tester",
                "activity": "playing",
                "team": "T",
                "position": "100.0, 200.0, 32.5",
                "state": { "health": 100, "armor": 100, "helmet": true, "money": 4200 },
                "weapons": {
                    "weapon_0": { "name": "weapon_ak47", "type": "Rifle", "state": "active", "ammo_clip": 30, "ammo_reserve": 90 }
                }
            }
        }"#;
        tracker.process_payload_str(p1, 1_000_000).unwrap();
        let s1 = tracker.snapshot(1_000_050);
        assert!(s1.connected);
        assert_eq!(s1.performance_state, GamePerformanceState::Active);
        assert_eq!(s1.map_name, "mirage");
        assert!((s1.phase_ends_in.unwrap() - 36.4).abs() < 0.01);
        assert!((s1.bomb_countdown.unwrap() - 36.4).abs() < 0.01);
        assert_eq!(s1.bomb_state, "planted");

        // Move 25 units in 100ms -> 250 u/s (moving shot with AK-47!)
        let p2 = r#"{
            "map": { "name": "de_mirage", "mode": "competitive", "phase": "live", "round": 5 },
            "round": { "phase": "live" },
            "player": {
                "steamid": "76561198000000001",
                "activity": "playing",
                "team": "T",
                "position": "125.0, 200.0, 32.5",
                "state": { "health": 100, "money": 4200 },
                "weapons": {
                    "weapon_0": { "name": "weapon_ak47", "type": "Rifle", "state": "active", "ammo_clip": 29, "ammo_reserve": 90 }
                }
            }
        }"#;
        tracker.process_payload_str(p2, 1_000_100).unwrap();
        let s2 = tracker.snapshot(1_000_110);
        assert!(s2.est_speed > 100.0);
        assert_eq!(s2.live_moving_shots, 1);
        assert_eq!(s2.live_stable_shots, 0);

        // Stale after > 7000ms
        let stale = tracker.snapshot(1_008_000);
        assert!(!stale.connected);
        assert_eq!(stale.performance_state, GamePerformanceState::Idle);
    }

    #[test]
    fn tracks_unnecessary_reloads_and_training_maps() {
        let mut tracker = GsiTracker::new();
        let p1 = r#"{
            "map": { "name": "aim_botz", "mode": "custom", "phase": "live", "round": 1 },
            "player": {
                "steamid": "76561198000000001",
                "activity": "playing",
                "team": "CT",
                "state": { "health": 100, "round_kills": 0 },
                "weapons": {
                    "weapon_0": { "name": "weapon_ak47", "type": "Rifle", "state": "active", "ammo_clip": 22, "ammo_reserve": 90 }
                }
            }
        }"#;
        let p2 = r#"{
            "map": { "name": "aim_botz", "mode": "custom", "phase": "live", "round": 1 },
            "player": {
                "steamid": "76561198000000001",
                "activity": "playing",
                "team": "CT",
                "state": { "health": 100, "round_kills": 2 },
                "weapons": {
                    "weapon_0": { "name": "weapon_ak47", "type": "Rifle", "state": "reloading", "ammo_clip": 22, "ammo_reserve": 90 }
                }
            }
        }"#;
        tracker.process_payload_str(p1, 1000).unwrap();
        tracker.process_payload_str(p2, 1200).unwrap();
        let snap = tracker.snapshot(1300);
        assert!(snap.is_training_map);
        assert_eq!(snap.live_unnecessary_reloads, 1);
        assert_eq!(snap.training_kills, 2);
    }

    #[test]
    fn tracks_mr12_loss_bonus_ladder() {
        let mut tracker = GsiTracker::new();
        fn send_outcome(tracker: &mut GsiTracker, round: u16, win_team: &str, ts: i64) {
            let p = format!(
                r#"{{
                "map": {{"name":"de_inferno","phase":"live","round":{round}}},
                "round": {{"phase":"over","win_team":"{win_team}"}},
                "player": {{"steamid":"76561198000000001","team":"CT","state":{{"money":2000}}}}
            }}"#
            );
            tracker.process_payload_str(&p, ts).unwrap();
        }

        send_outcome(&mut tracker, 1, "T", 1000); // Pistol loss -> $1900
        assert_eq!(tracker.snapshot(1000).loss_bonus, 1900);
        assert_eq!(tracker.snapshot(1000).consecutive_losses, 1);

        send_outcome(&mut tracker, 2, "T", 2000); // 2nd loss -> $2400
        assert_eq!(tracker.snapshot(2000).loss_bonus, 2400);

        send_outcome(&mut tracker, 3, "T", 3000); // 3rd loss -> $2900
        assert_eq!(tracker.snapshot(3000).loss_bonus, 2900);

        send_outcome(&mut tracker, 4, "T", 4000); // 4th loss -> $3400
        assert_eq!(tracker.snapshot(4000).loss_bonus, 3400);

        send_outcome(&mut tracker, 5, "CT", 5000); // Win steps down by 1 -> $2900
        assert_eq!(tracker.snapshot(5000).loss_bonus, 2900);
        assert_eq!(tracker.snapshot(5000).consecutive_losses, 0);
    }

    #[test]
    fn expands_spectator_allies_when_allplayers_present() {
        let mut tracker = GsiTracker::new();
        let payload = r#"{
            "provider": { "steamid": "76561198000000001" },
            "map": { "name": "de_nuke", "phase": "live", "round": 4 },
            "round": { "phase": "live" },
            "player": { "steamid": "76561198000000002", "observer_slot": 2, "team": "CT", "state": {"health": 80} },
            "allplayers": {
                "76561198000000002": { "name": "SpecTarget", "team": "CT", "state": {"health": 80, "armor": 100, "money": 1500} },
                "76561198000000003": { "name": "Teammate1", "team": "CT", "state": {"health": 100, "armor": 100, "money": 3200}, "weapons": { "w0": {"name": "weapon_m4a1_silencer", "type": "Rifle", "state": "active"} } },
                "76561198000000004": { "name": "Enemy1", "team": "T", "state": {"health": 100, "money": 4000} }
            }
        }"#;
        tracker.process_payload_str(payload, 2000).unwrap();
        let snap = tracker.snapshot(2100);
        assert_eq!(snap.performance_state, GamePerformanceState::Spectating);
        assert_eq!(snap.spectator_allies.len(), 1);
        assert_eq!(snap.spectator_allies[0].name, "Teammate1");
        assert_eq!(snap.spectator_allies[0].weapon, "m4a1_silencer");
    }

    #[test]
    fn http_server_accepts_gsi_health_and_shuts_down_cleanly() {
        let srv = GsiServer::start(43197, None).expect("start test GSI server on 43197");
        let port = srv.port();
        let body = r#"{"map":{"name":"de_dust2","phase":"live","round":1},"player":{"steamid":"76561198000000001","team":"CT","activity":"playing","state":{"health":100,"money":800}}}"#;

        let post_resp = ureq::post(&format!("http://127.0.0.1:{port}/gsi"))
            .header("Content-Type", "application/json")
            .send(body)
            .expect("POST /gsi");
        assert_eq!(post_resp.status(), 200);

        let mut health_resp = ureq::get(&format!("http://127.0.0.1:{port}/health"))
            .call()
            .expect("GET /health");
        let health_json: Value = health_resp.body_mut().read_json().expect("health json");
        assert_eq!(health_json["ok"], true);
        assert_eq!(health_json["connected"], true);

        let mut state_resp = ureq::get(&format!("http://127.0.0.1:{port}/gsi/state"))
            .call()
            .expect("GET /gsi/state");
        let state_json: Value = state_resp.body_mut().read_json().expect("state json");
        assert_eq!(state_json["map_name"], "dust2");

        srv.stop();
    }
}
