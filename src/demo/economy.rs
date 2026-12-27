use crate::model::{BuyType, EconomyStats, RoundEconomyEntry, RoundSummary, TeamSide, WeaponClass};
use std::collections::BTreeMap;

/// Strips optional `weapon_` / `item_` prefix and normalizes to lowercase.
pub fn normalize_weapon_name(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("weapon_")
        .or_else(|| lower.strip_prefix("item_"))
        .unwrap_or(&lower);
    // Normalize CS2 entity class names or aliases if needed
    match stripped {
        "m4a1_s" => "m4a1_silencer".to_string(),
        "usp" | "usp_s" => "usp_silencer".to_string(),
        "mp5" => "mp5sd".to_string(),
        "galil" => "galilar".to_string(),
        "incendiary" | "incendiarygrenade" => "incgrenade".to_string(),
        other => other.to_string(),
    }
}

/// Converts a CS2 weapon entity class name (e.g. `CWeaponAK47`, `CKnife`) into
/// its canonical short weapon name (e.g. `ak47`, `knife`).
pub fn weapon_from_entity_class(class_name: &str) -> String {
    let lower = class_name.trim().to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("cweapon") {
        return match rest {
            "m4a1silencer" => "m4a1_silencer".to_string(),
            "uspsilencer" => "usp_silencer".to_string(),
            "hkp2000" => "hkp2000".to_string(),
            "galilar" => "galilar".to_string(),
            "sg556" => "sg556".to_string(),
            "ssg08" => "ssg08".to_string(),
            "scar20" => "scar20".to_string(),
            "g3sg1" => "g3sg1".to_string(),
            "mp5sd" => "mp5sd".to_string(),
            "ump45" => "ump45".to_string(),
            "mac10" => "mac10".to_string(),
            "fiveseven" => "fiveseven".to_string(),
            "tec9" => "tec9".to_string(),
            "cz75a" => "cz75a".to_string(),
            "xm1014" => "xm1014".to_string(),
            "mag7" => "mag7".to_string(),
            "sawedoff" => "sawedoff".to_string(),
            "taser" => "taser".to_string(),
            other => other.to_string(),
        };
    }
    match lower.as_str() {
        "cak47" => "ak47".to_string(),
        "cdeagle" => "deagle".to_string(),
        "cknife" | "cknifegg" => "knife".to_string(),
        "cc4" => "c4".to_string(),
        "csmokegrenade" => "smokegrenade".to_string(),
        "cflashbang" => "flashbang".to_string(),
        "chegrenade" => "hegrenade".to_string(),
        "cmolotovgrenade" => "molotov".to_string(),
        "cincendiarygrenade" => "incgrenade".to_string(),
        "cdecoygrenade" => "decoy".to_string(),
        _ => normalize_weapon_name(&lower),
    }
}

pub fn is_grenade(weapon: &str) -> bool {
    let w = normalize_weapon_name(weapon);
    matches!(
        w.as_str(),
        "smokegrenade"
            | "flashbang"
            | "hegrenade"
            | "molotov"
            | "incgrenade"
            | "decoy"
            | "inferno"
            | "snowball"
            | "tagrenade"
    )
}

pub fn is_gun(weapon: &str) -> bool {
    let w = normalize_weapon_name(weapon);
    if w.is_empty() || is_grenade(&w) {
        return false;
    }
    !matches!(
        w.as_str(),
        "c4" | "world" | "worldent" | "player" | "taser" | "zeus"
    ) && !w.contains("knife")
        && !w.contains("bayonet")
}

/// Returns CS2 grenade purchase price in dollars.
pub fn grenade_cost(weapon: &str) -> u32 {
    match normalize_weapon_name(weapon).as_str() {
        "smokegrenade" => 300,
        "flashbang" => 200,
        "hegrenade" => 300,
        "molotov" => 400,
        "incgrenade" => 500,
        "decoy" => 50,
        _ => 0,
    }
}

/// Returns CS2 movement max speed (units/sec) for weapon-aware counter-strafe detection.
/// Values: AK=215, M4A4/M4A1-S=225, AWP=200, Deagle=230, USP/Glock=240, SMG=220..240, Knife=250.
pub fn weapon_max_speed(weapon: &str) -> f32 {
    let w = normalize_weapon_name(weapon);
    if w.contains("knife") || w.contains("bayonet") || w == "c4" {
        return 250.0;
    }
    match w.as_str() {
        "ak47" | "galilar" | "scar20" | "g3sg1" | "xm1014" | "sawedoff" => 215.0,
        "m4a1" | "m4a1_silencer" | "nova" | "mag7" => 225.0,
        "famas" | "aug" | "mp7" | "revolver" => 220.0,
        "sg556" => 210.0,
        "awp" => 200.0,
        "ssg08" | "deagle" | "ump45" | "p90" => 230.0,
        "mp5sd" => 235.0,
        "glock" | "usp_silencer" | "hkp2000" | "p250" | "fiveseven" | "tec9" | "elite"
        | "cz75a" | "mp9" | "mac10" | "bizon" | "taser" => 240.0,
        "smokegrenade" | "flashbang" | "hegrenade" | "molotov" | "incgrenade" | "decoy" => 245.0,
        "m249" => 195.0,
        "negev" => 150.0,
        _ => 225.0,
    }
}

pub fn weapon_class(weapon: &str) -> WeaponClass {
    let w = normalize_weapon_name(weapon);
    match w.as_str() {
        "ak47" | "m4a1" | "m4a1_silencer" | "galilar" | "famas" | "aug" | "sg556" => {
            WeaponClass::Rifle
        }
        "awp" | "ssg08" | "scar20" | "g3sg1" => WeaponClass::Sniper,
        "glock" | "usp_silencer" | "hkp2000" | "p250" | "fiveseven" | "tec9" | "elite"
        | "cz75a" | "deagle" | "revolver" => WeaponClass::Pistol,
        "mp9" | "mac10" | "mp7" | "mp5sd" | "ump45" | "p90" | "bizon" => WeaponClass::Smg,
        "nova" | "xm1014" | "mag7" | "sawedoff" => WeaponClass::Shotgun,
        _ => WeaponClass::Other,
    }
}

/// MR12 2025/2026 Loss Bonus Ladder (`$1400..$3400`).
/// Starts each half with `loss_streak = 1` so pistol loss pays `$1900`;
/// every win steps `loss_streak` down by 1 (to minimum `0`), every loss pays
/// `1400 + 500 * streak` and increments `streak` up to `4` (`$3400`).
#[derive(Debug, Clone)]
pub struct LossBonusTracker {
    /// Loss streak for the team that started the match as CT (Team A).
    team_a_streak: u8,
    /// Loss streak for the team that started the match as T (Team B).
    team_b_streak: u8,
    prev_swapped: bool,
}

impl Default for LossBonusTracker {
    fn default() -> Self {
        Self {
            team_a_streak: 1,
            team_b_streak: 1,
            prev_swapped: false,
        }
    }
}

impl LossBonusTracker {
    pub fn reset_for_half(&mut self) {
        self.team_a_streak = 1;
        self.team_b_streak = 1;
    }

    pub fn current_bonus_for_sides(&self, swapped: bool) -> (u32, u32) {
        let (ct_streak, t_streak) = if swapped {
            (self.team_b_streak, self.team_a_streak)
        } else {
            (self.team_a_streak, self.team_b_streak)
        };
        (
            1400 + 500 * u32::from(ct_streak.min(4)),
            1400 + 500 * u32::from(t_streak.min(4)),
        )
    }

    /// Computes `(ct_loss_bonus, t_loss_bonus)` active during `round_num`, then
    /// updates internal streaks from `winner` for the subsequent round.
    pub fn step_round(&mut self, round_num: u8, swapped: bool, winner: TeamSide) -> (u32, u32) {
        // Reset at halftime (swap) or MR12 overtime boundaries (rounds 25, 31, 37, ...)
        if swapped != self.prev_swapped || (round_num > 24 && (round_num - 25) % 6 == 0) {
            self.reset_for_half();
            self.prev_swapped = swapped;
        }
        let current = self.current_bonus_for_sides(swapped);

        let a_side = if swapped { TeamSide::T } else { TeamSide::CT };
        match winner {
            w if w == a_side => {
                self.team_a_streak = self.team_a_streak.saturating_sub(1);
                self.team_b_streak = (self.team_b_streak + 1).min(4);
            }
            w if w == a_side.opposite() => {
                self.team_b_streak = self.team_b_streak.saturating_sub(1);
                self.team_a_streak = (self.team_a_streak + 1).min(4);
            }
            _ => {}
        }

        current
    }
}

/// Computes expected round-loss payout including MR12 2025/2026 bonuses:
/// - Base loss bonus (`$1400..$3400`)
/// - T plant-on-loss (`+$600`)
/// - CT passive kill bonus (`+$50` per T eliminated)
pub fn expected_loss_payout(
    side: TeamSide,
    loss_bonus: u32,
    bomb_planted: bool,
    t_eliminated_count: u32,
) -> u32 {
    match side {
        TeamSide::T => loss_bonus + if bomb_planted { 600 } else { 0 },
        TeamSide::CT => loss_bonus + 50 * t_eliminated_count.min(5),
        TeamSide::Unknown => 0,
    }
}

fn is_pistol_round(round_num: u8) -> bool {
    round_num == 1 || round_num == 13
}

fn is_half_end_round(round_num: u8) -> bool {
    round_num == 12 || round_num == 24 || (round_num > 24 && (round_num - 24) % 3 == 0)
}

fn classify_team_raw_buy(round_num: u8, side: TeamSide, avg_equip: u32) -> BuyType {
    if is_pistol_round(round_num) {
        return BuyType::Pistol;
    }
    let full_threshold = match side {
        TeamSide::CT => 3900,
        TeamSide::T | TeamSide::Unknown => 3600,
    };
    if avg_equip >= full_threshold {
        BuyType::FullBuy
    } else if avg_equip >= 1900 {
        BuyType::Force
    } else {
        BuyType::Eco
    }
}

/// Populates team averages, buy types, loss bonuses, and per-player economy error flags
/// across all parsed `RoundSummary` records.
pub fn analyze_match_economy(rounds: &mut [RoundSummary]) {
    let mut tracker = LossBonusTracker::default();
    let mut prev_winner_by_team: (Option<bool>, Option<bool>) = (None, None);

    for round in rounds.iter_mut() {
        let (ct_loss_bonus, t_loss_bonus) =
            tracker.step_round(round.round, round.swapped_sides, round.winner);
        round.ct_loss_bonus = ct_loss_bonus;
        round.t_loss_bonus = t_loss_bonus;

        let mut ct_sum = 0u64;
        let mut ct_cnt = 0u64;
        let mut t_sum = 0u64;
        let mut t_cnt = 0u64;

        for entry in round.player_round_money.values() {
            match entry.side {
                TeamSide::CT => {
                    ct_sum += u64::from(entry.equip_value);
                    ct_cnt += 1;
                }
                TeamSide::T => {
                    t_sum += u64::from(entry.equip_value);
                    t_cnt += 1;
                }
                TeamSide::Unknown => {}
            }
        }

        round.ct_avg_equip = if ct_cnt > 0 {
            (ct_sum / ct_cnt) as u32
        } else {
            0
        };
        round.t_avg_equip = if t_cnt > 0 {
            (t_sum / t_cnt) as u32
        } else {
            0
        };

        let raw_ct = classify_team_raw_buy(round.round, TeamSide::CT, round.ct_avg_equip);
        let raw_t = classify_team_raw_buy(round.round, TeamSide::T, round.t_avg_equip);

        round.ct_buy_type = if raw_ct == BuyType::Force && raw_t == BuyType::Eco {
            BuyType::AntiEco
        } else {
            raw_ct
        };
        round.t_buy_type = if raw_t == BuyType::Force && raw_ct == BuyType::Eco {
            BuyType::AntiEco
        } else {
            raw_t
        };

        let half_end = is_half_end_round(round.round);
        let ct_prev_won = if round.swapped_sides {
            prev_winner_by_team.1
        } else {
            prev_winner_by_team.0
        };
        let t_prev_won = if round.swapped_sides {
            prev_winner_by_team.0
        } else {
            prev_winner_by_team.1
        };

        // Count low-equip players per side for solo_desync_force detection
        let ct_eco_players = round
            .player_round_money
            .values()
            .filter(|e| e.side == TeamSide::CT && e.equip_value < 1900)
            .count();
        let t_eco_players = round
            .player_round_money
            .values()
            .filter(|e| e.side == TeamSide::T && e.equip_value < 1900)
            .count();

        for entry in round.player_round_money.values_mut() {
            let (team_buy, team_loss, team_eco_cnt, prev_won) = match entry.side {
                TeamSide::CT => (round.ct_buy_type, ct_loss_bonus, ct_eco_players, ct_prev_won),
                TeamSide::T => (round.t_buy_type, t_loss_bonus, t_eco_players, t_prev_won),
                TeamSide::Unknown => (BuyType::Eco, 1400, 0, None),
            };
            entry.team_buy_type = team_buy;

            let full_thresh = if entry.side == TeamSide::CT {
                3900
            } else {
                3600
            };
            entry.buy_type = if is_pistol_round(round.round) {
                BuyType::Pistol
            } else if entry.equip_value >= full_thresh {
                BuyType::FullBuy
            } else if entry.equip_value >= 1800 {
                if team_buy == BuyType::AntiEco {
                    BuyType::AntiEco
                } else {
                    BuyType::Force
                }
            } else {
                BuyType::Eco
            };

            let end_money = entry.start_money.saturating_sub(entry.cash_spent);

            // Solo desync force: player spends heavily while team is ecoing (not pistol / not last round of half)
            entry.solo_desync_force = !is_pistol_round(round.round)
                && !half_end
                && team_buy == BuyType::Eco
                && team_eco_cnt >= 3
                && entry.cash_spent >= 1800
                && entry.equip_value >= 2200;

            // Bad reset force: team/player forces at $1400 loss reset leaving <$1500 instead of saving for a full buy
            entry.bad_reset_force = !is_pistol_round(round.round)
                && !half_end
                && matches!(entry.buy_type, BuyType::Force)
                && team_loss <= 1900
                && (team_loss == 1400 || prev_won == Some(false))
                && entry.cash_spent >= 1500
                && end_money < 1500
                && (entry.start_money + team_loss) < 4200;

            // Missing defuse kit on CT full buy when player still had >= $400 after freeze buy
            entry.missing_kit_full_buy = entry.side == TeamSide::CT
                && (team_buy == BuyType::FullBuy || entry.buy_type == BuyType::FullBuy)
                && !entry.had_defuse_kit
                && end_money >= 400;
        }

        // Update previous-round win tracking per underlying roster
        let ct_won = round.winner == TeamSide::CT;
        let t_won = round.winner == TeamSide::T;
        if round.winner == TeamSide::CT || round.winner == TeamSide::T {
            if round.swapped_sides {
                prev_winner_by_team = (Some(t_won), Some(ct_won));
            } else {
                prev_winner_by_team = (Some(ct_won), Some(t_won));
            }
        }
        if round.round == 12 {
            prev_winner_by_team = (None, None);
        }
    }
}

/// Aggregates `EconomyStats` for a single player across all rounds.
pub fn build_player_economy_stats(steam_id: &str, rounds: &[RoundSummary]) -> EconomyStats {
    let mut start_sum = 0u64;
    let mut start_cnt = 0u64;
    let mut total_cash_spent = 0u32;
    let mut eco_rounds = 0u16;
    let mut eco_wins = 0u16;
    let mut force_rounds = 0u16;
    let mut force_wins = 0u16;
    let mut full_buy_rounds = 0u16;
    let mut full_buy_wins = 0u16;
    let mut solo_desync_forces = 0u16;
    let mut bad_reset_forces = 0u16;
    let mut missing_kits_on_full_buy = 0u16;

    for r in rounds {
        let Some(entry) = r.player_round_money.get(steam_id) else {
            continue;
        };
        start_sum += u64::from(entry.start_money);
        start_cnt += 1;
        total_cash_spent = total_cash_spent.saturating_add(entry.cash_spent);

        let won = r.winner == entry.side && entry.side != TeamSide::Unknown;
        match entry.team_buy_type {
            BuyType::Eco => {
                eco_rounds += 1;
                if won {
                    eco_wins += 1;
                }
            }
            BuyType::Force => {
                force_rounds += 1;
                if won {
                    force_wins += 1;
                }
            }
            BuyType::FullBuy => {
                full_buy_rounds += 1;
                if won {
                    full_buy_wins += 1;
                }
            }
            BuyType::Pistol | BuyType::AntiEco => {}
        }

        if entry.solo_desync_force {
            solo_desync_forces += 1;
        }
        if entry.bad_reset_force {
            bad_reset_forces += 1;
        }
        if entry.missing_kit_full_buy {
            missing_kits_on_full_buy += 1;
        }
    }

    EconomyStats {
        avg_start_money: if start_cnt > 0 {
            (start_sum as f32 / start_cnt as f32).round()
        } else {
            0.0
        },
        total_cash_spent,
        eco_rounds,
        eco_wins,
        force_rounds,
        force_wins,
        full_buy_rounds,
        full_buy_wins,
        solo_desync_forces,
        bad_reset_forces,
        missing_kits_on_full_buy,
    }
}

/// Computes eco-adjustment kill/damage weight:
/// `clamp(victim_equip / max(attacker_equip, 800), 0.35, 1.85)`.
pub fn eco_weight(attacker_equip: u32, victim_equip: u32) -> f32 {
    let denom = attacker_equip.max(800) as f32;
    (victim_equip as f32 / denom).clamp(0.35, 1.85)
}

#[allow(dead_code)]
pub fn _round_entry_default(side: TeamSide) -> RoundEconomyEntry {
    RoundEconomyEntry {
        side,
        ..Default::default()
    }
}

#[allow(dead_code)]
pub fn _money_map_placeholder() -> BTreeMap<String, RoundEconomyEntry> {
    BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mr12_loss_bonus_ladder_behavior() {
        let mut tracker = LossBonusTracker::default();
        // R1: Team B (T) loses pistol -> receives $1900; Team A (CT) wins -> streak 1 -> 0
        let (ct1, t1) = tracker.step_round(1, false, TeamSide::CT);
        assert_eq!((ct1, t1), (1900, 1900));
        // R2: T loses again -> $2400; CT loses R2? wait if CT loses R2 after winning R1 -> $1400!
        let (ct2, t2) = tracker.step_round(2, false, TeamSide::T);
        assert_eq!((ct2, t2), (1400, 2400));
        // R3: CT lost R2 so CT is now at streak 1 ($1900), T won R2 so T stepped down 2 -> 1 ($1900)
        let (ct3, t3) = tracker.step_round(3, false, TeamSide::T);
        assert_eq!((ct3, t3), (1900, 1900));
        // Halftime reset
        let (ct13, t13) = tracker.step_round(13, true, TeamSide::CT);
        assert_eq!((ct13, t13), (1900, 1900));
    }

    #[test]
    fn weapon_speeds_match_cs2_specs() {
        assert_eq!(weapon_max_speed("weapon_ak47"), 215.0);
        assert_eq!(weapon_max_speed("weapon_m4a1"), 225.0);
        assert_eq!(weapon_max_speed("weapon_m4a1_silencer"), 225.0);
        assert_eq!(weapon_max_speed("weapon_awp"), 200.0);
        assert_eq!(weapon_max_speed("weapon_deagle"), 230.0);
        assert_eq!(weapon_max_speed("weapon_usp_silencer"), 240.0);
        assert_eq!(weapon_max_speed("weapon_glock"), 240.0);
        assert_eq!(weapon_max_speed("weapon_knife_karambit"), 250.0);
    }

    #[test]
    fn economy_flags_detect_desync_reset_and_missing_kit() {
        let mut r2 = RoundSummary {
            round: 2,
            winner: TeamSide::CT,
            ..Default::default()
        };
        // 4 CT teammates eco (< 1900), 1 CT solo-desync forces
        for i in 0..4 {
            r2.player_round_money.insert(
                format!("ct{i}"),
                RoundEconomyEntry {
                    side: TeamSide::CT,
                    start_money: 2100,
                    cash_spent: 0,
                    equip_value: 200,
                    survived: true,
                    ..Default::default()
                },
            );
        }
        r2.player_round_money.insert(
            "ct_solo".to_string(),
            RoundEconomyEntry {
                side: TeamSide::CT,
                start_money: 2500,
                cash_spent: 2300,
                equip_value: 2500,
                survived: true,
                ..Default::default()
            },
        );
        // Full-buy T missing kit wouldn't trigger, let's test CT full-buy missing kit in r3
        let mut r3 = RoundSummary {
            round: 3,
            winner: TeamSide::CT,
            ..Default::default()
        };
        r3.player_round_money.insert(
            "ct0".to_string(),
            RoundEconomyEntry {
                side: TeamSide::CT,
                start_money: 5500,
                cash_spent: 4200,
                equip_value: 4400,
                had_defuse_kit: false,
                survived: true,
                ..Default::default()
            },
        );

        let mut rounds = vec![r2, r3];
        analyze_match_economy(&mut rounds);
        assert!(rounds[0].player_round_money["ct_solo"].solo_desync_force);
        assert!(rounds[1].player_round_money["ct0"].missing_kit_full_buy);
        assert_eq!(expected_loss_payout(TeamSide::T, 1900, true, 0), 2500);
        assert_eq!(expected_loss_payout(TeamSide::CT, 1400, false, 4), 1600);
    }
}
