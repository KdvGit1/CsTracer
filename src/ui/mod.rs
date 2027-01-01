pub mod aim_hitbox;
pub mod analysis;
pub mod duel_inspector;
pub mod economy_tside;
pub mod growth;
pub mod home;
pub mod live_coach;
pub mod matches;
pub mod mini_hud;
pub mod radar_view;
pub mod settings;
pub mod shell;
pub mod squad_view;

use crate::model::{
    AppSettings, CoachDomain, CoachReport, DiscoveredDemo, JumpTarget, LiveGsiState,
    LongitudinalBaseline, MatchListEntry, MatchRecord, NotificationItem, PlayerMatchStats,
    ProgressSnapshot, SquadReport, SteamMatchItem, SteamQrStatus, TeamSide,
};
use crate::theme::{self, NavIconKind};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Navigation & Sub-View Enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavTab {
    #[default]
    Home,
    Matches,
    Analysis,
    Growth,
    Live,
    Squad,
    Settings,
}

impl NavTab {
    pub fn label_tr(self) -> &'static str {
        match self {
            NavTab::Home => "Genel Bakış",
            NavTab::Matches => "Maç Kütüphanesi",
            NavTab::Analysis => "Maç Analizi",
            NavTab::Growth => "Gelişim Hafızası",
            NavTab::Live => "Canlı Koç",
            NavTab::Squad => "Takım Koçu",
            NavTab::Settings => "Ayarlar",
        }
    }

    pub fn icon_kind(self) -> NavIconKind {
        match self {
            NavTab::Home => NavIconKind::Home,
            NavTab::Matches => NavIconKind::Matches,
            NavTab::Analysis => NavIconKind::Analysis,
            NavTab::Growth => NavIconKind::Growth,
            NavTab::Live => NavIconKind::Live,
            NavTab::Squad => NavIconKind::Squad,
            NavTab::Settings => NavIconKind::Settings,
        }
    }

    pub const PRIMARY: [NavTab; 6] = [
        NavTab::Home,
        NavTab::Matches,
        NavTab::Analysis,
        NavTab::Growth,
        NavTab::Live,
        NavTab::Squad,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnalysisSubTab {
    #[default]
    Summary,
    AimHitbox,
    Duels,
    Radar,
    EconomyTSide,
}

impl AnalysisSubTab {
    pub fn label_tr(self) -> &'static str {
        match self {
            AnalysisSubTab::Summary => "Özet & Koç",
            AnalysisSubTab::AimHitbox => "Aim & Hitbox",
            AnalysisSubTab::Duels => "Düello Müfettişi",
            AnalysisSubTab::Radar => "Harita & Isı Haritası",
            AnalysisSubTab::EconomyTSide => "Ekonomi & T-Kuralları",
        }
    }

    pub const ALL: [AnalysisSubTab; 5] = [
        AnalysisSubTab::Summary,
        AnalysisSubTab::AimHitbox,
        AnalysisSubTab::Duels,
        AnalysisSubTab::Radar,
        AnalysisSubTab::EconomyTSide,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchResultFilter {
    #[default]
    All,
    Win,
    Loss,
    Draw,
}

impl MatchResultFilter {
    pub fn label_tr(self) -> &'static str {
        match self {
            MatchResultFilter::All => "Tümü",
            MatchResultFilter::Win => "Galibiyet",
            MatchResultFilter::Loss => "Mağlubiyet",
            MatchResultFilter::Draw => "Beraberlik",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DuelFilter {
    #[default]
    All,
    Won,
    Lost,
    Unseen,
}

impl DuelFilter {
    pub fn label_tr(self) -> &'static str {
        match self {
            DuelFilter::All => "Tümü",
            DuelFilter::Won => "Kazanılan",
            DuelFilter::Lost => "Kaybedilen",
            DuelFilter::Unseen => "Görünmeden",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrowthMetric {
    #[default]
    Rating21,
    Kast,
    Adr,
    CounterStrafe,
    TtdMs,
    HsPct,
    TradePct,
    UtilDmg,
}

impl GrowthMetric {
    pub fn label_tr(self) -> &'static str {
        match self {
            GrowthMetric::Rating21 => "Rating 2.1",
            GrowthMetric::Kast => "KAST %",
            GrowthMetric::Adr => "ADR",
            GrowthMetric::CounterStrafe => "Counter-Strafe %",
            GrowthMetric::TtdMs => "TTD ms",
            GrowthMetric::HsPct => "HS %",
            GrowthMetric::TradePct => "Trade %",
            GrowthMetric::UtilDmg => "Utility Hasarı",
        }
    }

    pub const ALL: [GrowthMetric; 8] = [
        GrowthMetric::Rating21,
        GrowthMetric::Kast,
        GrowthMetric::Adr,
        GrowthMetric::CounterStrafe,
        GrowthMetric::TtdMs,
        GrowthMetric::HsPct,
        GrowthMetric::TradePct,
        GrowthMetric::UtilDmg,
    ];
}

// ---------------------------------------------------------------------------
// Decoupled UI Actions & Read-Only Context
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum UiAction {
    SelectMatch(String),
    PinPlayer(String),
    SelectPlayer(String),
    AnalyzeDemoFile(PathBuf),
    OpenDemoDialog,
    DeleteMatch(String),
    ReanalyzeMatch(String),
    ScanLocalDemos,
    InstallGsi,
    SyncSteam,
    StartSteamQr,
    CancelSteamQr,
    DisconnectSteam,
    DownloadSteamMatch(SteamMatchItem),
    DownloadAllNewSteamMatches,
    SyncFaceit,
    SaveSettings(AppSettings),
    SaveSecret(String, String),
    SendDiscordTest,
    SendDiscordMatch(String),
    BuildSquad {
        name: String,
        map_name: String,
        member_ids: Vec<String>,
        match_ids: Vec<String>,
    },
    RecordStratFeedback {
        squad_id: String,
        strat_id: String,
        round: u16,
        worked: bool,
    },
    ExportMarkdown,
    ExportCsv,
    ToggleMiniHud,
    HideToTray,
    Quit,
    MarkNotificationsRead,
    ClearToast,
}

pub struct UiContext<'a> {
    pub settings: &'a AppSettings,
    pub matches: &'a [MatchListEntry],
    pub selected_match: Option<&'a MatchRecord>,
    pub selected_player_steam_id: Option<&'a str>,
    pub coach_report: Option<&'a CoachReport>,
    pub baseline: Option<&'a LongitudinalBaseline>,
    pub snapshots: &'a [ProgressSnapshot],
    pub discovered_demos: &'a [DiscoveredDemo],
    pub live_gsi: &'a LiveGsiState,
    pub gsi_status_text: &'a str,
    pub squad_reports: &'a [SquadReport],
    pub notifications: &'a [NotificationItem],
    pub ram_mb: f32,
    pub parse_status: Option<(&'a str, f32)>,
    pub status_toast: Option<&'a str>,
    pub last_feedback_log: &'a [(u16, String, bool)],
    pub steam_qr: &'a SteamQrStatus,
    pub steam_connected: bool,
    pub steam_account_name: Option<&'a str>,
    pub steam_matches: &'a [SteamMatchItem],
    pub downloading_replay_id: Option<&'a str>,
}

// ---------------------------------------------------------------------------
// Transient UI State
// ---------------------------------------------------------------------------

pub struct MatchesUiState {
    pub search_query: String,
    pub map_filter: String,
    pub result_filter: MatchResultFilter,
    pub show_analyzed_discovered: bool,
    pub confirm_delete_id: Option<String>,
}

impl Default for MatchesUiState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            map_filter: "Tümü".to_owned(),
            result_filter: MatchResultFilter::All,
            show_analyzed_discovered: false,
            confirm_delete_id: None,
        }
    }
}

pub struct DuelUiState {
    pub filter: DuelFilter,
    pub selected_duel_id: Option<String>,
    pub pov_zoom: f32,
    pub round_filter: Option<u8>,
}

impl Default for DuelUiState {
    fn default() -> Self {
        Self {
            filter: DuelFilter::All,
            selected_duel_id: None,
            pov_zoom: 2.0,
            round_filter: None,
        }
    }
}

pub struct RadarUiState {
    pub side_filter: Option<TeamSide>,
    pub lower_floor: bool,
    pub selected_round: Option<u8>,
    pub show_kills: bool,
    pub show_heatmap: bool,
    pub show_routes: bool,
    pub show_utility: bool,
    pub show_bomb: bool,
    pub pan: Vec2,
    pub zoom: f32,
    pub last_map_name: String,
}

impl Default for RadarUiState {
    fn default() -> Self {
        Self {
            side_filter: None,
            lower_floor: false,
            selected_round: None,
            show_kills: true,
            show_heatmap: true,
            show_routes: false,
            show_utility: true,
            show_bomb: true,
            pan: Vec2::ZERO,
            zoom: 1.0,
            last_map_name: String::new(),
        }
    }
}

pub struct GrowthUiState {
    pub selected_metric: GrowthMetric,
    pub map_filter: String,
}

impl Default for GrowthUiState {
    fn default() -> Self {
        Self {
            selected_metric: GrowthMetric::Rating21,
            map_filter: "Tümü".to_owned(),
        }
    }
}

pub struct SquadUiState {
    pub squad_name: String,
    pub map_name: String,
    pub selected_squad_id: Option<String>,
    pub selected_members: Vec<String>,
    pub selected_matches: Vec<String>,
    pub active_strat_id: Option<String>,
    pub feedback_round: u16,
}

impl Default for SquadUiState {
    fn default() -> Self {
        Self {
            squad_name: "Ana Kadro".to_owned(),
            map_name: "de_mirage".to_owned(),
            selected_squad_id: None,
            selected_members: Vec::new(),
            selected_matches: Vec::new(),
            active_strat_id: None,
            feedback_round: 1,
        }
    }
}

pub struct SettingsUiState {
    pub synced_from_settings: bool,
    pub draft: AppSettings,
    pub new_watch_dir: String,
    pub faceit_api_key: String,
    pub faceit_downloads_token: String,
    pub steam_gcpd_cookie: String,
    pub steam_web_api_key: String,
    pub secret_saved_flags: [bool; 4],
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            synced_from_settings: false,
            draft: AppSettings::default(),
            new_watch_dir: String::new(),
            faceit_api_key: String::new(),
            faceit_downloads_token: String::new(),
            steam_gcpd_cookie: String::new(),
            steam_web_api_key: String::new(),
            secret_saved_flags: [false; 4],
        }
    }
}

#[derive(Default)]
pub struct UiState {
    pub theme_initialized: bool,
    pub active_tab: NavTab,
    pub analysis_sub_tab: AnalysisSubTab,
    pub mini_hud_mode: bool,
    pub show_notifications_drawer: bool,
    pub radar_cache: radar_view::RadarTextureCache,
    pub matches_ui: MatchesUiState,
    pub duel: DuelUiState,
    pub radar: RadarUiState,
    pub growth: GrowthUiState,
    pub squad: SquadUiState,
    pub settings_ui: SettingsUiState,
    pub highlighted_round: Option<u8>,
    pub highlighted_tside_rule: Option<String>,
    pub highlighted_zone: Option<String>,
    pub coach_domain_filter: Option<CoachDomain>,
}

impl UiState {
    pub fn apply_jump(
        &mut self,
        target: &JumpTarget,
        target_match_id: Option<&str>,
        current_match: Option<&MatchRecord>,
        actions: &mut Vec<UiAction>,
    ) {
        if let Some(mid) = target_match_id {
            if !mid.is_empty() && current_match.map(|m| m.id.as_str()) != Some(mid) {
                actions.push(UiAction::SelectMatch(mid.to_owned()));
            }
        }
        self.active_tab = NavTab::Analysis;
        match target {
            JumpTarget::Summary => {
                self.analysis_sub_tab = AnalysisSubTab::Summary;
            }
            JumpTarget::AimHitbox => {
                self.analysis_sub_tab = AnalysisSubTab::AimHitbox;
            }
            JumpTarget::Duel { round, encounter_id } => {
                self.analysis_sub_tab = AnalysisSubTab::Duels;
                self.duel.filter = DuelFilter::All;
                self.duel.round_filter = Some(*round);
                if let Some(eid) = encounter_id {
                    self.duel.selected_duel_id = Some(eid.clone());
                } else if let Some(m) = current_match {
                    self.duel.selected_duel_id = m
                        .duels
                        .iter()
                        .find(|d| d.round == *round)
                        .map(|d| d.id.clone());
                }
            }
            JumpTarget::Radar { round, zone } => {
                self.analysis_sub_tab = AnalysisSubTab::Radar;
                self.radar.selected_round = *round;
                self.highlighted_zone = zone.clone();
                if let (Some(m), Some(r)) = (current_match, *round) {
                    if let Some(meta) = crate::assets::get_radar_meta(&m.map_name) {
                        if let Some(max_z) = meta.lower_max_z {
                            let has_lower_kill = m
                                .kills
                                .iter()
                                .any(|k| k.round == r && k.victim_pos[2] < max_z);
                            self.radar.lower_floor = meta.lower_image.is_some() && has_lower_kill;
                        }
                    }
                }
            }
            JumpTarget::Economy { round } => {
                self.analysis_sub_tab = AnalysisSubTab::EconomyTSide;
                self.highlighted_round = *round;
            }
            JumpTarget::TSideRule { rule_id } => {
                self.analysis_sub_tab = AnalysisSubTab::EconomyTSide;
                self.highlighted_tside_rule = Some(rule_id.clone());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Shared Pure-UI Helpers
// ---------------------------------------------------------------------------

pub fn resolve_selected_player<'a>(
    m: &'a MatchRecord,
    selected_steam_id: Option<&str>,
    settings_steam_id: &str,
) -> Option<&'a PlayerMatchStats> {
    if let Some(id) = selected_steam_id {
        if let Some(p) = m.player_by_steam_id(id) {
            return Some(p);
        }
    }
    if !settings_steam_id.is_empty() {
        if let Some(p) = m.player_by_steam_id(settings_steam_id) {
            return Some(p);
        }
    }
    m.players.first()
}

pub fn display_map_name(raw: &str) -> String {
    if raw.is_empty() {
        return "Bilinmeyen".to_owned();
    }
    if let Some(meta) = crate::assets::get_radar_meta(raw) {
        return meta.label.clone();
    }
    let stripped = raw
        .strip_prefix("de_")
        .or_else(|| raw.strip_prefix("cs_"))
        .or_else(|| raw.strip_prefix("ar_"))
        .unwrap_or(raw);
    let mut chars = stripped.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str().replace('_', " ")),
        None => "Bilinmeyen".to_owned(),
    }
}

/// Renders a crisp, high-contrast vector QR code with pure `#FFFFFF` quiet-zone
/// padding (>= 3 modules on all 4 sides), 6px rounded corners, `#2D3548` hairline border,
/// and pixel-snapped `#0B0D11` dark modules for instant Steam Guard scanning.
pub fn paint_qr_code(ui: &mut egui::Ui, data: &str, size_px: f32) {
    let box_size = size_px.max(64.0);
    let (rect, _resp) = ui.allocate_exact_size(Vec2::splat(box_size), Sense::hover());
    let painter = ui.painter();

    let radius = CornerRadius::same(6);
    painter.rect_filled(rect, radius, Color32::WHITE);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme::BORDER_STRONG),
        StrokeKind::Inside,
    );

    if data.trim().is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "QR verisi yok",
            FontId::proportional(11.5),
            theme::TEXT_DIM,
        );
        return;
    }

    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "QR oluşturulamadı",
            FontId::proportional(11.5),
            theme::DANGER,
        );
        return;
    };

    let modules = code.width();
    if modules == 0 {
        return;
    }
    let colors = code.to_colors();

    // Reserve at least 3 full modules of quiet zone around all 4 sides inside the 1px border.
    const QUIET_MODULES: usize = 3;
    let total_modules = modules + QUIET_MODULES * 2;
    let ppp = ui.ctx().pixels_per_point().max(1.0);

    let usable_phys = ((box_size - 3.0) * ppp)
        .floor()
        .max(total_modules as f32);
    let mod_phys = (usable_phys / total_modules as f32).floor().max(1.0);
    let mod_px = mod_phys / ppp;

    let qr_draw_px = mod_px * modules as f32;
    let origin_x = ((rect.center().x - qr_draw_px * 0.5) * ppp).round() / ppp;
    let origin_y = ((rect.center().y - qr_draw_px * 0.5) * ppp).round() / ppp;

    let dark_color = theme::BG_CANVAS; // #0B0D11

    // Merge contiguous horizontal dark modules per row to prevent anti-aliasing seams.
    for y in 0..modules {
        let y0 = origin_y + y as f32 * mod_px;
        let y1 = origin_y + (y + 1) as f32 * mod_px;
        let mut x = 0usize;
        while x < modules {
            if colors[y * modules + x] == qrcode::Color::Dark {
                let start_x = x;
                while x < modules && colors[y * modules + x] == qrcode::Color::Dark {
                    x += 1;
                }
                let x0 = origin_x + start_x as f32 * mod_px;
                let x1 = origin_x + x as f32 * mod_px;
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)),
                    CornerRadius::ZERO,
                    dark_color,
                );
            } else {
                x += 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Root Render Entrypoint
// ---------------------------------------------------------------------------

pub fn render_app(ui: &mut egui::Ui, state: &mut UiState, uctx: &UiContext<'_>) -> Vec<UiAction> {
    if !state.theme_initialized {
        theme::install_fonts(ui.ctx());
        theme::apply_theme(ui.ctx());
        state.theme_initialized = true;
    }

    let mut actions = Vec::new();

    // Global .dem drag & drop detection
    let (dropped_demos, hovering_demo) = ui.ctx().input(|i| {
        let drops: Vec<PathBuf> = i
            .raw
            .dropped_files
            .iter()
            .filter_map(|f| {
                let p = f.path();
                if p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("dem"))
                {
                    Some(p.to_path_buf())
                } else {
                    None
                }
            })
            .collect();
        let hovering = i.raw.hovered_files.iter().any(|f| {
            f.path
                .as_ref()
                .and_then(|p| p.extension())
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("dem"))
        });
        (drops, hovering)
    });

    for demo_path in dropped_demos {
        actions.push(UiAction::AnalyzeDemoFile(demo_path));
    }

    if state.mini_hud_mode {
        mini_hud::render(ui, state, uctx, &mut actions);
    } else {
        shell::render(ui, state, uctx, &mut actions);
    }

    if hovering_demo {
        let screen = ui.ctx().content_rect();
        let p = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("demo_drop_overlay"),
        ));
        p.rect_filled(screen, CornerRadius::ZERO, theme::with_alpha(theme::BG_CANVAS, 200));
        let box_rect = egui::Rect::from_center_size(screen.center(), egui::vec2(380.0, 110.0));
        p.rect_filled(box_rect, CornerRadius::same(6), theme::BG_PANEL);
        p.rect_stroke(
            box_rect,
            CornerRadius::same(6),
            Stroke::new(1.5, theme::ACCENT_GOLD),
            StrokeKind::Inside,
        );
        p.text(
            box_rect.center() - egui::vec2(0.0, 12.0),
            Align2::CENTER_CENTER,
            "CS2 DEMO DOSYASINI BIRAKIN",
            FontId::proportional(15.0),
            theme::ACCENT_GOLD,
        );
        p.text(
            box_rect.center() + egui::vec2(0.0, 14.0),
            Align2::CENTER_CENTER,
            ".dem dosyası otomatik olarak analiz kuyruğuna eklenecek",
            FontId::proportional(12.0),
            theme::TEXT_SECONDARY,
        );
    }

    actions
}
