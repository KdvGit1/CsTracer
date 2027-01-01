use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ANALYSIS_VERSION: &str = "rust-2.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MatchSource {
    #[default]
    LocalDemo,
    SteamGcpd,
    Faceit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TeamSide {
    #[default]
    Unknown,
    CT,
    T,
}

impl TeamSide {
    pub fn from_num(num: i32) -> Self {
        match num {
            2 => TeamSide::T,
            3 => TeamSide::CT,
            _ => TeamSide::Unknown,
        }
    }

    pub fn label_tr(self) -> &'static str {
        match self {
            TeamSide::CT => "CT",
            TeamSide::T => "T",
            TeamSide::Unknown => "-",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            TeamSide::CT => TeamSide::T,
            TeamSide::T => TeamSide::CT,
            TeamSide::Unknown => TeamSide::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PlayerRole {
    Entry,
    Lurker,
    Support,
    Awper,
    Anchor,
    Rotator,
    #[default]
    Flex,
}

impl PlayerRole {
    pub fn label_tr(self) -> &'static str {
        match self {
            PlayerRole::Entry => "Entry",
            PlayerRole::Lurker => "Lurker",
            PlayerRole::Support => "Support",
            PlayerRole::Awper => "AWPer",
            PlayerRole::Anchor => "Anchor",
            PlayerRole::Rotator => "Rotator",
            PlayerRole::Flex => "Flex",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum BuyType {
    #[default]
    Eco,
    Force,
    FullBuy,
    Pistol,
    AntiEco,
}

impl BuyType {
    pub fn label_tr(self) -> &'static str {
        match self {
            BuyType::Eco => "Eco",
            BuyType::Force => "Force",
            BuyType::FullBuy => "Full Buy",
            BuyType::Pistol => "Tabanca",
            BuyType::AntiEco => "Anti-Eco",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DuelOutcome {
    Win,
    Loss,
    #[default]
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WeaponClass {
    Rifle,
    Sniper,
    Pistol,
    Smg,
    Shotgun,
    #[default]
    Other,
}

impl WeaponClass {
    pub fn label_tr(self) -> &'static str {
        match self {
            WeaponClass::Rifle => "Tüfek",
            WeaponClass::Sniper => "Keskin Nişancı",
            WeaponClass::Pistol => "Tabanca",
            WeaponClass::Smg => "SMG",
            WeaponClass::Shotgun => "Pompalı",
            WeaponClass::Other => "Diğer",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MatchRecord {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub source: MatchSource,
    pub map_name: String,
    pub match_timestamp: i64,
    pub duration_secs: f32,
    pub tick_rate: f32,
    pub ct_score: u16,
    pub t_score: u16,
    pub analysis_version: String,
    pub players: Vec<PlayerMatchStats>,
    pub rounds: Vec<RoundSummary>,
    pub duels: Vec<DuelEncounter>,
    pub utility_events: Vec<UtilityEvent>,
    pub kills: Vec<KillEvent>,
}

impl MatchRecord {
    pub fn display_map(&self) -> String {
        let stripped = self
            .map_name
            .strip_prefix("de_")
            .or_else(|| self.map_name.strip_prefix("cs_"))
            .or_else(|| self.map_name.strip_prefix("ar_"))
            .unwrap_or(&self.map_name);
        let mut chars = stripped.chars();
        match chars.next() {
            Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str().replace('_', " ")),
            None => "Bilinmeyen".to_string(),
        }
    }

    pub fn player_by_steam_id(&self, steam_id: &str) -> Option<&PlayerMatchStats> {
        self.players.iter().find(|p| p.steam_id == steam_id)
    }

    pub fn player_win_status(&self, steam_id: &str) -> Option<bool> {
        let p = self.player_by_steam_id(steam_id)?;
        let (my_score, opp_score) = self.team_scores_for_start_side(p.start_team);
        if my_score == opp_score {
            None
        } else {
            Some(my_score > opp_score)
        }
    }

    /// Returns (score for players starting on `start_side`, opponent score).
    /// Accounts for MR12 halftime swap using round winners when available.
    pub fn team_scores_for_start_side(&self, start_side: TeamSide) -> (u16, u16) {
        if self.rounds.is_empty() {
            return match start_side {
                TeamSide::CT => (self.ct_score, self.t_score),
                TeamSide::T => (self.t_score, self.ct_score),
                TeamSide::Unknown => (self.ct_score, self.t_score),
            };
        }
        let mut team_a_wins: u16 = 0; // started as CT
        let mut team_b_wins: u16 = 0; // started as T
        for r in &self.rounds {
            let swapped = r.swapped_sides;
            match (r.winner, swapped) {
                (TeamSide::CT, false) | (TeamSide::T, true) => team_a_wins += 1,
                (TeamSide::T, false) | (TeamSide::CT, true) => team_b_wins += 1,
                _ => {}
            }
        }
        match start_side {
            TeamSide::CT => (team_a_wins, team_b_wins),
            TeamSide::T => (team_b_wins, team_a_wins),
            TeamSide::Unknown => (team_a_wins, team_b_wins),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RoundSummary {
    pub round: u8,
    pub start_tick: u32,
    pub freeze_end_tick: u32,
    pub end_tick: u32,
    pub duration_secs: f32,
    pub winner: TeamSide,
    pub win_reason: String,
    pub swapped_sides: bool,
    pub bomb_planted: bool,
    pub bomb_site: Option<String>,
    pub bomb_plant_pos: Option<[f32; 3]>,
    pub bomb_plant_time_sec: Option<f32>,
    pub bomb_defused: bool,
    pub bomb_exploded: bool,
    pub ct_buy_type: BuyType,
    pub t_buy_type: BuyType,
    pub ct_avg_equip: u32,
    pub t_avg_equip: u32,
    pub ct_loss_bonus: u32,
    pub t_loss_bonus: u32,
    pub opening_killer: Option<String>,
    pub opening_victim: Option<String>,
    pub opening_side: TeamSide,
    pub opening_zone: String,
    pub opening_time_sec: f32,
    pub player_round_money: BTreeMap<String, RoundEconomyEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RoundEconomyEntry {
    pub side: TeamSide,
    pub start_money: u32,
    pub cash_spent: u32,
    pub equip_value: u32,
    pub buy_type: BuyType,
    pub team_buy_type: BuyType,
    pub had_defuse_kit: bool,
    pub survived: bool,
    pub passive_save: bool,
    pub solo_desync_force: bool,
    pub bad_reset_force: bool,
    pub missing_kit_full_buy: bool,
    pub unused_util_value_on_death: u32,
    pub died_holding_grenade: bool,
    pub kills: u8,
    pub assists: u8,
    pub damage: u32,
    pub traded: bool,
    pub round_swing: f32,
    pub kast_hit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KillEvent {
    pub round: u8,
    pub tick: u32,
    pub time_sec: f32,
    pub attacker_steam_id: String,
    pub attacker_name: String,
    pub attacker_side: TeamSide,
    pub attacker_pos: [f32; 3],
    pub attacker_angles: [f32; 2],
    pub victim_steam_id: String,
    pub victim_name: String,
    pub victim_side: TeamSide,
    pub victim_pos: [f32; 3],
    pub victim_zone: String,
    pub weapon: String,
    pub headshot: bool,
    pub through_smoke: bool,
    pub wallbang: bool,
    pub attacker_blind: bool,
    pub victim_blind: bool,
    pub noscope: bool,
    pub is_opening: bool,
    pub is_trade: bool,
    pub is_traded_death: bool,
    pub is_untraded_solo: bool,
    pub distance_units: f32,
    pub eco_weight: f32,
    pub round_swing: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UtilityEvent {
    pub round: u8,
    pub tick: u32,
    pub time_sec: f32,
    pub thrower_steam_id: String,
    pub thrower_side: TeamSide,
    pub kind: UtilityKind,
    pub pos: [f32; 3],
    pub zone: String,
    pub enemies_blinded: u8,
    pub teammates_blinded: u8,
    pub blind_duration_secs: f32,
    pub team_blind_secs: f32,
    pub damage_dealt: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UtilityKind {
    #[default]
    Smoke,
    Flash,
    HeGrenade,
    Molotov,
    Incendiary,
    Decoy,
}

impl UtilityKind {
    pub fn label_tr(self) -> &'static str {
        match self {
            UtilityKind::Smoke => "Smoke",
            UtilityKind::Flash => "Flash",
            UtilityKind::HeGrenade => "HE",
            UtilityKind::Molotov => "Molotov",
            UtilityKind::Incendiary => "Yanıcı",
            UtilityKind::Decoy => "Decoy",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlayerMatchStats {
    pub steam_id: String,
    pub name: String,
    pub start_team: TeamSide,
    pub rounds_played: u16,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub flash_assists: u16,
    pub total_damage: u32,
    pub adr: f32,
    pub eco_adjusted_adr: f32,
    pub eco_adjusted_kd: f32,
    pub kast_pct: f32,
    pub survival_pct: f32,
    pub rating_2_0: f32,
    pub rating_2_1: f32,
    pub round_swing: f32,
    pub impact: f32,
    pub hs_kills: u16,
    pub hs_pct: f32,
    pub opening_kills: u16,
    pub opening_deaths: u16,
    pub opening_attempts: u16,
    pub opening_win_pct: f32,
    pub opening_attempt_pct: f32,
    pub trade_kills: u16,
    pub traded_deaths: u16,
    pub trade_kill_pct: f32,
    pub traded_death_pct: f32,
    pub untraded_solo_deaths: u16,
    pub untraded_solo_pct: f32,
    pub passive_saves: u16,
    pub multi_kills_2k: u16,
    pub multi_kills_3k: u16,
    pub multi_kills_4k: u16,
    pub multi_kills_5k: u16,
    pub clutches_won: [u8; 5],
    pub clutches_attempted: [u8; 5],
    pub role: PlayerRole,
    pub role_confidence: f32,
    pub plants: u8,
    pub defuses: u8,
    pub aim: AimMechanics,
    pub hitbox: HitboxBreakdown,
    pub utility: UtilityStats,
    pub economy: EconomyStats,
    pub ct_side: SideSplit,
    pub t_side: SideSplit,
    pub t_rules: Vec<TSideRuleScore>,
    pub weapons: Vec<WeaponStats>,
    pub route_paths: Vec<RoundPath>,
}

impl PlayerMatchStats {
    pub fn kd_ratio(&self) -> f32 {
        if self.deaths == 0 {
            self.kills as f32
        } else {
            self.kills as f32 / self.deaths as f32
        }
    }

    pub fn clutches_total_won(&self) -> u8 {
        self.clutches_won.iter().sum()
    }

    pub fn clutches_total_attempted(&self) -> u8 {
        self.clutches_attempted.iter().sum()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AimMechanics {
    pub total_shots: u32,
    pub counter_strafe_pct: f32,
    pub moving_shot_pct: f32,
    pub airborne_shots: u32,
    pub weapon_class_movement: Vec<WeaponClassMovement>,
    pub early_spray_shots: u32,
    pub early_spray_hits: u32,
    pub early_spray_acc_pct: f32,
    pub late_spray_shots: u32,
    pub late_spray_hits: u32,
    pub late_spray_acc_pct: f32,
    pub head_error_deg: f32,
    pub body_error_deg: f32,
    pub head_error_samples: u32,
    pub median_ttd_ms: f32,
    pub avg_ttd_ms: f32,
    pub fast_reaction_pct: f32,
    pub ttd_samples: u32,
    pub mutual_duels: u32,
    pub mutual_duels_won: u32,
    pub mutual_duel_win_pct: f32,
    pub unnecessary_reloads: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WeaponClassMovement {
    pub class: WeaponClass,
    pub shots: u32,
    pub stable_shots: u32,
    pub moving_shots: u32,
    pub counter_strafe_pct: f32,
    pub moving_shot_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HitboxBreakdown {
    pub head_hits: u32,
    pub chest_hits: u32,
    pub stomach_hits: u32,
    pub arms_hits: u32,
    pub legs_hits: u32,
    pub head_dmg: u32,
    pub chest_dmg: u32,
    pub stomach_dmg: u32,
    pub arms_dmg: u32,
    pub legs_dmg: u32,
}

impl HitboxBreakdown {
    pub fn total_hits(&self) -> u32 {
        self.head_hits + self.chest_hits + self.stomach_hits + self.arms_hits + self.legs_hits
    }

    pub fn pct(&self, hits: u32) -> f32 {
        let total = self.total_hits();
        if total == 0 {
            0.0
        } else {
            hits as f32 * 100.0 / total as f32
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UtilityStats {
    pub smokes_thrown: u16,
    pub flashes_thrown: u16,
    pub he_thrown: u16,
    pub mollies_thrown: u16,
    pub utility_damage: u32,
    pub utility_damage_per_round: f32,
    pub enemy_blind_secs: f32,
    pub team_blind_secs: f32,
    pub enemy_blind_per_flash: f32,
    pub team_flash_ratio_pct: f32,
    pub flash_assists: u16,
    pub unused_util_value_on_death_avg: f32,
    pub deaths_with_high_util: u16,
    pub deaths_holding_grenade: u16,
    pub unflashed_deaths: u16,
    pub effective_util_round_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EconomyStats {
    pub avg_start_money: f32,
    pub total_cash_spent: u32,
    pub eco_rounds: u16,
    pub eco_wins: u16,
    pub force_rounds: u16,
    pub force_wins: u16,
    pub full_buy_rounds: u16,
    pub full_buy_wins: u16,
    pub solo_desync_forces: u16,
    pub bad_reset_forces: u16,
    pub missing_kits_on_full_buy: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SideSplit {
    pub side: TeamSide,
    pub rounds: u16,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub damage: u32,
    pub adr: f32,
    pub kast_pct: f32,
    pub rating: f32,
    pub hs_pct: f32,
    pub counter_strafe_pct: f32,
    pub trade_pct: f32,
    pub opening_kills: u16,
    pub opening_deaths: u16,
    pub top_kill_zone: String,
    pub top_death_zone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WeaponStats {
    pub weapon: String,
    pub class: WeaponClass,
    pub kills: u16,
    pub headshots: u16,
    pub hs_pct: f32,
    pub damage: u32,
    pub shots: u32,
    pub hits: u32,
    pub accuracy_pct: f32,
    pub moving_shot_pct: f32,
    pub avg_distance: f32,
    pub efficiency: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TSideRuleScore {
    pub id: String,
    pub title: String,
    pub score: f32,
    pub status: RuleStatus,
    pub metric_text: String,
    pub summary: String,
    pub evidence_rounds: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RuleStatus {
    Pass,
    #[default]
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RoundPath {
    pub round: u8,
    pub side: TeamSide,
    pub won: bool,
    pub points: Vec<PathPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PathPoint {
    pub time_sec: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub zone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DuelEncounter {
    pub id: String,
    pub round: u8,
    pub tick: u32,
    pub time_sec: f32,
    pub winner_steam_id: Option<String>,
    pub player_a: String,
    pub player_a_name: String,
    pub player_a_side: TeamSide,
    pub player_b: String,
    pub player_b_name: String,
    pub player_b_side: TeamSide,
    pub player_a_pos: [f32; 3],
    pub player_b_pos: [f32; 3],
    pub player_a_angles: [f32; 2],
    pub player_b_angles: [f32; 2],
    pub weapon_a: String,
    pub weapon_b: String,
    pub distance_units: f32,
    pub zone: String,
    pub ttd_a_ms: Option<f32>,
    pub ttd_b_ms: Option<f32>,
    pub smoke_between: bool,
    pub unseen_death: bool,
    pub shots: Vec<DuelShot>,
    pub impacts: Vec<[f32; 3]>,
    pub outcome_for_a: DuelOutcome,
}

impl DuelEncounter {
    pub fn outcome_for(&self, steam_id: &str) -> DuelOutcome {
        if self.winner_steam_id.as_deref() == Some(steam_id) {
            DuelOutcome::Win
        } else if self.winner_steam_id.is_some() {
            DuelOutcome::Loss
        } else {
            DuelOutcome::Unresolved
        }
    }

    pub fn involves(&self, steam_id: &str) -> bool {
        self.player_a == steam_id || self.player_b == steam_id
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DuelShot {
    pub tick: u32,
    pub time_sec: f32,
    pub shooter_steam_id: String,
    pub weapon: String,
    pub speed: f32,
    pub hit: bool,
    pub damage: u16,
    pub hitgroup: String,
    pub angle_error_deg: f32,
}

// ---------------------------------------------------------------------------
// Adaptive Longitudinal Rule Engine Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CoachDomain {
    #[default]
    Aim,
    Duels,
    Utility,
    Economy,
    TSide,
    RoleSide,
    MapTactics,
}

impl CoachDomain {
    pub fn label_tr(self) -> &'static str {
        match self {
            CoachDomain::Aim => "Aim & Mekanik",
            CoachDomain::Duels => "Düello & Trade",
            CoachDomain::Utility => "Utility",
            CoachDomain::Economy => "Ekonomi",
            CoachDomain::TSide => "T-Tarafı",
            CoachDomain::RoleSide => "Rol & Taraf",
            CoachDomain::MapTactics => "Harita Taktiği",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum Severity {
    Info,
    #[default]
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn label_tr(self) -> &'static str {
        match self {
            Severity::Info => "BİLGİ",
            Severity::Medium => "ORTA",
            Severity::High => "YÜKSEK",
            Severity::Critical => "KRİTİK",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RuleState {
    #[default]
    New,
    Improving,
    Chronic,
    Escalated,
    Resolved,
    Cooldown,
}

impl RuleState {
    pub fn label_tr(self) -> &'static str {
        match self {
            RuleState::New => "YENİ",
            RuleState::Improving => "GELİŞİYOR",
            RuleState::Chronic => "KRONİK",
            RuleState::Escalated => "ÖNCELİK ARTTI",
            RuleState::Resolved => "ÇÖZÜLDÜ",
            RuleState::Cooldown => "TAKİPTE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum SkillTier {
    #[default]
    Developing, // Silver / Gold Nova
    Intermediate, // MG / Faceit L4-L6
    Advanced,     // Faceit L7-L10
    ProTarget,    // Pro benchmark
}

impl SkillTier {
    pub fn label_tr(self) -> &'static str {
        match self {
            SkillTier::Developing => "Gelişen (Silver–Nova)",
            SkillTier::Intermediate => "Orta (MG / Faceit 4–6)",
            SkillTier::Advanced => "İleri (Faceit 7–10)",
            SkillTier::ProTarget => "Pro Hedef",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum JumpTarget {
    #[default]
    Summary,
    AimHitbox,
    Duel { round: u8, encounter_id: Option<String> },
    Radar { round: Option<u8>, zone: Option<String> },
    Economy { round: Option<u8> },
    TSideRule { rule_id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CoachFinding {
    pub rule_id: String,
    pub domain: CoachDomain,
    pub severity: Severity,
    pub state: RuleState,
    pub priority_score: f32,
    pub title: String,
    pub diagnosis: String,
    pub evidence_rounds: Vec<u8>,
    pub evidence_zone: Option<String>,
    pub metric_label: String,
    pub metric_current: f32,
    pub metric_baseline: Option<f32>,
    pub metric_target: f32,
    pub metric_unit: String,
    pub target_tier: SkillTier,
    pub drill_variant: u8,
    pub drill_title: String,
    pub drill_action: String,
    pub jump_target: JumpTarget,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CoachReport {
    pub match_id: String,
    pub steam_id: String,
    pub map_name: String,
    pub inferred_tier: SkillTier,
    pub overall_verdict: String,
    pub strengths: Vec<String>,
    pub findings: Vec<CoachFinding>,
    pub resolved_milestones: Vec<String>,
    pub rule_history_count: usize,
    pub baseline: LongitudinalBaseline,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProgressSnapshot {
    pub match_id: String,
    pub steam_id: String,
    pub map_name: String,
    pub match_timestamp: i64,
    pub won: Option<bool>,
    pub rating_2_1: f32,
    pub kast_pct: f32,
    pub adr: f32,
    pub kd_ratio: f32,
    pub hs_pct: f32,
    pub counter_strafe_pct: f32,
    pub median_ttd_ms: f32,
    pub head_error_deg: f32,
    pub trade_kill_pct: f32,
    pub untraded_solo_pct: f32,
    pub opening_win_pct: f32,
    pub util_dmg_per_round: f32,
    pub enemy_blind_per_flash: f32,
    pub unused_util_on_death: f32,
    pub early_spray_acc_pct: f32,
    pub late_spray_acc_pct: f32,
    pub ct_rating: f32,
    pub t_rating: f32,
    pub role: PlayerRole,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LongitudinalBaseline {
    pub career_matches: usize,
    pub last5_rating: f32,
    pub prev5_rating: f32,
    pub last5_kast: f32,
    pub prev5_kast: f32,
    pub last5_adr: f32,
    pub prev5_adr: f32,
    pub last5_counter_strafe: f32,
    pub prev5_counter_strafe: f32,
    pub last5_ttd_ms: f32,
    pub prev5_ttd_ms: f32,
    pub last5_hs_pct: f32,
    pub prev5_hs_pct: f32,
    pub career_rating: f32,
    pub career_kast: f32,
    pub career_adr: f32,
    pub career_counter_strafe: f32,
    pub career_ttd_ms: f32,
    pub career_head_error: f32,
    pub career_untraded_solo: f32,
    pub career_util_dmg: f32,
    pub career_unused_util: f32,
    pub map_matches: usize,
    pub map_rating: Option<f32>,
    pub map_win_rate: Option<f32>,
}

// ---------------------------------------------------------------------------
// Live GSI Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GamePerformanceState {
    #[default]
    Idle,
    Menu,
    Active,
    Spectating,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveWeapon {
    pub name: String,
    pub kind: String,
    pub state: String,
    pub ammo_clip: Option<u32>,
    pub ammo_reserve: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveGsiState {
    pub connected: bool,
    pub last_packet_unix_ms: i64,
    pub performance_state: GamePerformanceState,
    pub map_name: String,
    pub map_mode: String,
    pub map_phase: String,
    pub round: u16,
    pub round_phase: String,
    pub phase_ends_in: Option<f32>,
    pub ct_score: u16,
    pub t_score: u16,
    pub bomb_state: String,
    pub bomb_countdown: Option<f32>,
    pub is_training_map: bool,
    pub local_name: String,
    pub local_steam_id: String,
    pub local_team: TeamSide,
    pub local_activity: String,
    pub health: u32,
    pub armor: u32,
    pub helmet: bool,
    pub defuse_kit: bool,
    pub flashed: u8,
    pub smoked: u8,
    pub burning: u8,
    pub money: u32,
    pub equip_value: u32,
    pub round_kills: u8,
    pub round_killhs: u8,
    pub round_totaldmg: u32,
    pub match_kills: u16,
    pub match_deaths: u16,
    pub match_assists: u16,
    pub match_mvps: u16,
    pub match_score: u32,
    pub active_weapon: Option<LiveWeapon>,
    pub grenades: Vec<String>,
    pub est_speed: f32,
    pub live_moving_shots: u32,
    pub live_stable_shots: u32,
    pub live_unnecessary_reloads: u32,
    pub training_shots: u32,
    pub training_kills: u32,
    pub consecutive_losses: u8,
    pub loss_bonus: u32,
    pub spectator_allies: Vec<LiveAllyState>,
    pub advice: Option<LiveAdviceCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveAllyState {
    pub name: String,
    pub team: TeamSide,
    pub health: u32,
    pub armor: u32,
    pub money: u32,
    pub weapon: String,
    pub grenades: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveAdviceCard {
    pub round: u16,
    pub category: String,
    pub buy_call: String,
    pub headline: String,
    pub detail: String,
    pub utility_tip: String,
    pub tone: Severity,
}

// ---------------------------------------------------------------------------
// Squad & Team Tactics Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SquadMemberProfile {
    pub steam_id: String,
    pub name: String,
    pub matches_together: usize,
    pub avg_rating: f32,
    pub avg_adr: f32,
    pub avg_kast: f32,
    pub avg_hs_pct: f32,
    pub opening_attempt_pct: f32,
    pub trade_kill_pct: f32,
    pub flash_assists_per_match: f32,
    pub awp_kill_share: f32,
    pub recommended_role: PlayerRole,
    pub strengths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SynergyPair {
    pub player_a: String,
    pub player_b: String,
    pub trades_given: u32,
    pub trades_received: u32,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SquadZoneCluster {
    pub zone: String,
    pub side: TeamSide,
    pub lane: String,
    pub count: u32,
    pub win_rate: f32,
    pub avg_pos: [f32; 2],
    pub kind: String, // "hold" | "danger" | "plant"
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SquadStrat {
    pub id: String,
    pub map_name: String,
    pub label: String,
    pub lane: String,
    pub goal: String,
    pub steps: Vec<String>,
    pub assigned_roles: Vec<(PlayerRole, String)>, // (role, player_name)
    pub times_used: u32,
    pub times_worked: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SquadReport {
    pub id: String,
    pub name: String,
    pub map_name: String,
    pub match_ids: Vec<String>,
    pub members: Vec<SquadMemberProfile>,
    pub synergy: Vec<SynergyPair>,
    pub zone_clusters: Vec<SquadZoneCluster>,
    pub strats: Vec<SquadStrat>,
    pub ct_win_rate: f32,
    pub t_win_rate: f32,
    pub team_t_rules: Vec<TSideRuleScore>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveSquadSession {
    pub squad_id: String,
    pub map_name: String,
    pub current_round: u16,
    pub active_strat_id: Option<String>,
    pub feedback_log: Vec<(u16, String, bool)>, // (round, strat_id, worked)
}

// ---------------------------------------------------------------------------
// App Settings & Library Entries
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub player_steam_id: String,
    pub player_name: String,
    pub demo_watch_dirs: Vec<String>,
    pub demo_retention_limit: u32,
    pub auto_analyze_demos: bool,
    pub minimize_to_tray: bool,
    pub cs2_path_override: String,
    pub faceit_nickname: String,
    pub steam_id_64: String,
    pub steam_auth_code: String,
    pub steam_known_share_code: String,
    pub discord_webhook_url: String,
    pub discord_auto_post: bool,
    pub gsi_port: u16,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            player_steam_id: String::new(),
            player_name: String::new(),
            demo_watch_dirs: Vec::new(),
            demo_retention_limit: 5,
            auto_analyze_demos: true,
            minimize_to_tray: true,
            cs2_path_override: String::new(),
            faceit_nickname: String::new(),
            steam_id_64: String::new(),
            steam_auth_code: String::new(),
            steam_known_share_code: String::new(),
            discord_webhook_url: String::new(),
            discord_auto_post: false,
            gsi_port: 43119,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NotificationItem {
    pub id: i64,
    pub timestamp: i64,
    pub category: String,
    pub message: String,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiscoveredDemo {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub modified_unix: i64,
    pub analyzed: bool,
    pub map_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MatchListEntry {
    pub id: String,
    pub file_name: String,
    pub file_path: String,
    pub source: MatchSource,
    pub map_name: String,
    pub match_timestamp: i64,
    pub ct_score: u16,
    pub t_score: u16,
    pub player_count: usize,
    pub my_rating: Option<f32>,
    pub my_kills: Option<u16>,
    pub my_deaths: Option<u16>,
    pub my_adr: Option<f32>,
    pub my_won: Option<bool>,
}

// ---------------------------------------------------------------------------
// Steam QR Authentication & GCPD Recent Match Sync
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SteamQrPhase {
    #[default]
    Idle,
    Starting,
    WaitingScan,
    Scanned,
    Finishing,
    Connected,
    Expired,
    Error,
}

impl SteamQrPhase {
    pub fn label_tr(self) -> &'static str {
        match self {
            SteamQrPhase::Idle => "Bağlı Değil",
            SteamQrPhase::Starting => "QR Oluşturuluyor",
            SteamQrPhase::WaitingScan => "Tarama Bekleniyor",
            SteamQrPhase::Scanned => "Mobilde Onay Bekleniyor",
            SteamQrPhase::Finishing => "Oturum Açılıyor",
            SteamQrPhase::Connected => "Bağlandı",
            SteamQrPhase::Expired => "Süresi Doldu",
            SteamQrPhase::Error => "Hata",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            SteamQrPhase::Starting
                | SteamQrPhase::WaitingScan
                | SteamQrPhase::Scanned
                | SteamQrPhase::Finishing
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SteamQrStatus {
    pub phase: SteamQrPhase,
    pub challenge_url: Option<String>,
    pub account_name: Option<String>,
    pub steam_id_64: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SteamMatchItem {
    pub id: String,
    pub replay_url: String,
    pub map_name: String,
    pub mode: String,
    pub date_text: String,
    pub timestamp: i64,
    pub score_text: String,
    pub my_kda: String,
    pub analyzed: bool,
    pub downloading: bool,
    pub expired: bool,
}
