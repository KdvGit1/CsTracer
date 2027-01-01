#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod assets;
pub mod coach;
pub mod db;
pub mod demo;
pub mod gsi;
pub mod integrations;
pub mod model;
pub mod squad;
pub mod theme;
pub mod tray;
pub mod ui;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Vec2, ViewportCommand};
use model::{
    AppSettings, CoachReport, DiscoveredDemo, GamePerformanceState, LiveGsiState,
    LongitudinalBaseline, MatchListEntry, MatchRecord, NotificationItem, ProgressSnapshot,
    SquadReport, SteamMatchItem, SteamQrPhase, SteamQrStatus,
};
use ui::{AnalysisSubTab, NavTab, UiAction, UiContext, UiState};

const MAIN_WIN_W: f32 = 1440.0;
const MAIN_WIN_H: f32 = 900.0;
const MIN_MAIN_W: f32 = 960.0;
const MIN_MAIN_H: f32 = 620.0;
const MINI_WIN_W: f32 = 360.0;
const MINI_WIN_H: f32 = 228.0;

// ---------------------------------------------------------------------------
// Background Worker Protocol
// ---------------------------------------------------------------------------

enum WorkerCmd {
    AnalyzeDemo(PathBuf),
    ScanLocalDemos {
        extra_dirs: Vec<String>,
        analyzed_paths: HashSet<String>,
        auto_analyze: bool,
    },
    SyncSteam {
        steam_id_64: String,
        cookie: Option<String>,
        refresh_token: Option<String>,
        account_name: Option<String>,
        web_api_key: Option<String>,
        auth_code: String,
        known_share_code: String,
        auto_download_newest: bool,
        retention_limit: u32,
        existing_ids: HashSet<String>,
        existing_files: HashSet<String>,
    },
    DownloadSteamMatches {
        items: Vec<SteamMatchItem>,
        retention_limit: u32,
    },
    SyncFaceit {
        api_key: Option<String>,
        nickname: String,
    },
    SendDiscordTest {
        webhook_url: String,
        sample_match: Option<Box<MatchRecord>>,
        sample_steam_id: Option<String>,
    },
    SendDiscordMatch {
        webhook_url: String,
        record: Box<MatchRecord>,
        steam_id: Option<String>,
    },
    Shutdown,
}

enum WorkerEvent {
    ParseProgress { label: String, progress: f32 },
    DemoAnalyzed { record: Box<MatchRecord> },
    DemoFailed { file_name: String, error: String },
    DemosDiscovered(Vec<DiscoveredDemo>),
    Toast(String),
    Notification { category: String, message: String },
    SteamSynced(usize),
    SteamMatchesFetched {
        items: Vec<SteamMatchItem>,
        renewed_cookie: Option<String>,
    },
    SteamQrUpdate(SteamQrStatus),
    SteamQrSucceeded {
        steam_id_64: String,
        account_name: String,
        refresh_token: String,
        cookie_header: String,
    },
    SteamDownloadState(Option<String>),
    FaceitSynced(usize),
}

// ---------------------------------------------------------------------------
// QA Capture Harness (--qa-capture <out_dir>)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct QaShot {
    filename: &'static str,
    tab: NavTab,
    sub_tab: AnalysisSubTab,
    mini_hud: bool,
    demo_qr: bool,
}

const QA_SHOTS: [QaShot; 4] = [
    QaShot { filename: "qa_home.png", tab: NavTab::Home, sub_tab: AnalysisSubTab::Summary, mini_hud: false, demo_qr: false },
    QaShot { filename: "qa_matches.png", tab: NavTab::Matches, sub_tab: AnalysisSubTab::Summary, mini_hud: false, demo_qr: false },
    QaShot { filename: "qa_steam_qr.png", tab: NavTab::Matches, sub_tab: AnalysisSubTab::Summary, mini_hud: false, demo_qr: true },
    QaShot { filename: "qa_settings_qr.png", tab: NavTab::Settings, sub_tab: AnalysisSubTab::Summary, mini_hud: false, demo_qr: true },
];

struct QaHarness {
    out_dir: PathBuf,
    step: usize,
    wait_frames: u32,
    awaiting_shot: bool,
    pending_shot: Arc<std::sync::Mutex<Option<Arc<egui::ColorImage>>>>,
    log_lines: Vec<String>,
}

// ---------------------------------------------------------------------------
// Application State
// ---------------------------------------------------------------------------

struct TracerApp {
    db: Arc<db::Database>,
    settings: AppSettings,
    matches: Vec<MatchListEntry>,
    selected_match: Option<MatchRecord>,
    selected_player_steam_id: Option<String>,
    coach_report: Option<CoachReport>,
    baseline: Option<LongitudinalBaseline>,
    snapshots: Vec<ProgressSnapshot>,
    discovered_demos: Vec<DiscoveredDemo>,
    squad_reports: Vec<SquadReport>,
    notifications: Vec<NotificationItem>,
    last_feedback_log: Vec<(u16, String, bool)>,

    gsi_server: Option<gsi::GsiServer>,
    gsi_status_text: String,
    cached_live_gsi: LiveGsiState,

    tray: Option<tray::TrayController>,
    tray_registered: bool,
    force_quit: bool,

    worker_tx: mpsc::Sender<WorkerCmd>,
    worker_ev_tx: mpsc::Sender<WorkerEvent>,
    worker_rx: mpsc::Receiver<WorkerEvent>,
    worker_active_flag: Arc<AtomicBool>,
    cs2_active_flag: Arc<AtomicBool>,

    steam_qr_status: SteamQrStatus,
    steam_qr_cancel: Option<Arc<AtomicBool>>,
    steam_connected: bool,
    steam_account_name: Option<String>,
    steam_matches: Vec<SteamMatchItem>,
    downloading_replay_id: Option<String>,
    last_steam_sync: Instant,

    ui_state: UiState,
    parse_status: Option<(String, f32)>,
    status_toast: Option<String>,
    toast_until: Option<Instant>,
    ram_mb: f32,
    last_ram_poll: Instant,
    last_scan_poll: Instant,
    qa: Option<QaHarness>,
    window_minimized_to_tray: bool,
}

impl TracerApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        db: Arc<db::Database>,
        qa_dir: Option<PathBuf>,
    ) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);

        let settings = db.load_settings().unwrap_or_default();
        let gsi_port = if qa_dir.is_some() { 43129 } else { settings.gsi_port.max(1024) };

        let repaint_ctx = cc.egui_ctx.clone();
        let gsi_server = gsi::GsiServer::start(
            gsi_port,
            Some(Arc::new(move || {
                repaint_ctx.request_repaint();
            })),
        )
        .ok();

        let gsi_status = gsi::check_gsi_status(&settings.cs2_path_override, settings.gsi_port);
        let gsi_status_text = format_gsi_status(&gsi_status);

        let tray = if qa_dir.is_some() {
            None
        } else {
            tray::TrayController::new(None).ok()
        };

        let (worker_cmd_tx, worker_cmd_rx) = mpsc::channel::<WorkerCmd>();
        let (worker_ev_tx, worker_ev_rx) = mpsc::channel::<WorkerEvent>();
        let cs2_active_flag = Arc::new(AtomicBool::new(false));
        let worker_active_flag = Arc::new(AtomicBool::new(false));

        spawn_worker_thread(
            worker_cmd_rx,
            worker_ev_tx.clone(),
            Arc::clone(&cs2_active_flag),
            Arc::clone(&worker_active_flag),
            cc.egui_ctx.clone(),
        );

        let steam_account_name = db.get_secret(db::SECRET_KEY_STEAM_ACCOUNT).ok().flatten();
        let has_steam_cookie = db
            .get_secret(db::SECRET_KEY_STEAM_COOKIE)
            .ok()
            .flatten()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let has_steam_refresh = db
            .get_secret(db::SECRET_KEY_STEAM_REFRESH_TOKEN)
            .ok()
            .flatten()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let steam_connected = has_steam_cookie || has_steam_refresh;
        let steam_matches = db.load_steam_matches().unwrap_or_default();

        let mut app = Self {
            db,
            settings,
            matches: Vec::new(),
            selected_match: None,
            selected_player_steam_id: None,
            coach_report: None,
            baseline: None,
            snapshots: Vec::new(),
            discovered_demos: Vec::new(),
            squad_reports: Vec::new(),
            notifications: Vec::new(),
            last_feedback_log: Vec::new(),
            gsi_server,
            gsi_status_text,
            cached_live_gsi: LiveGsiState::default(),
            tray,
            tray_registered: false,
            force_quit: false,
            worker_tx: worker_cmd_tx,
            worker_ev_tx,
            worker_rx: worker_ev_rx,
            worker_active_flag,
            cs2_active_flag,
            steam_qr_status: if steam_connected {
                SteamQrStatus {
                    phase: SteamQrPhase::Connected,
                    challenge_url: None,
                    account_name: steam_account_name.clone(),
                    steam_id_64: None,
                    message: "Steam hesabı bağlı.".to_string(),
                }
            } else {
                SteamQrStatus::default()
            },
            steam_qr_cancel: None,
            steam_connected,
            steam_account_name,
            steam_matches,
            downloading_replay_id: None,
            last_steam_sync: Instant::now() - Duration::from_secs(290),
            ui_state: UiState::default(),
            parse_status: None,
            status_toast: None,
            toast_until: None,
            ram_mb: tray::current_process_ram_mb(),
            last_ram_poll: Instant::now(),
            last_scan_poll: Instant::now() - Duration::from_secs(60),
            qa: None,
            window_minimized_to_tray: false,
        };

        if let Some(dir) = qa_dir {
            let log = app.seed_qa_data(&dir, gsi_port);
            app.qa = Some(QaHarness {
                out_dir: dir,
                step: 0,
                wait_frames: 4,
                awaiting_shot: false,
                pending_shot: Arc::new(std::sync::Mutex::new(None)),
                log_lines: log,
            });
            app.apply_qa_step();
        } else {
            app.reload_from_db();
            app.trigger_local_scan(false);
        }

        app
    }

    fn seed_qa_data(&mut self, out_dir: &Path, gsi_port: u16) -> Vec<String> {
        let mut logs = Vec::new();
        let demos_dir = PathBuf::from(r"D:\CsTracker\data\recent_demos");
        let demo_files = [
            "003838656071958790695_1500629803.dem", // de_anubis
            "003838647688182628870_0282673516.dem", // de_inferno
            "003838652588740313509_0401199820.dem", // de_nuke
            "003838660558052131554_0268782591.dem", // de_dust2
        ];

        let mut loaded_records: Vec<MatchRecord> = Vec::new();
        for name in demo_files {
            let path = demos_dir.join(name);
            if !path.exists() {
                continue;
            }
            let t0 = Instant::now();
            match demo::parse_demo_file(&path, None) {
                Ok(mut rec) => {
                    // Assign deterministic monotonic timestamps so longitudinal chart orders cleanly
                    rec.match_timestamp = 1_760_000_000 + (loaded_records.len() as i64) * 86_400;
                    let dt = t0.elapsed().as_secs_f32();
                    logs.push(format!(
                        "PARSED {} map={} score={}:{} rounds={} kills={} duels={} elapsed={:.2}s",
                        name, rec.map_name, rec.ct_score, rec.t_score, rec.rounds.len(), rec.kills.len(), rec.duels.len(), dt
                    ));
                    let _ = self.db.save_match(&rec);
                    loaded_records.push(rec);
                }
                Err(e) => logs.push(format!("PARSE_FAIL {name}: {e}")),
            }
        }

        // Auto-select a clean frequent player across the demos for QA screenshots
        let qa_sid = loaded_records
            .iter()
            .flat_map(|r| r.players.iter())
            .find(|p| p.name.contains("Hako"))
            .map(|p| p.steam_id.clone())
            .or_else(|| find_most_common_player(&loaded_records));
        if let Some(best_sid) = qa_sid {
            let name = loaded_records
                .iter()
                .find_map(|r| r.player_by_steam_id(&best_sid).map(|p| p.name.clone()))
                .unwrap_or_default();
            self.settings.player_steam_id = best_sid.clone();
            self.settings.player_name = name;
            let _ = self.db.save_settings(&self.settings);
            self.selected_player_steam_id = Some(best_sid.clone());
            logs.push(format!("PINNED_PLAYER {} ({})", self.settings.player_name, best_sid));

            // Run longitudinal coach sequentially across all matches so coaching_history builds real states!
            for rec in &loaded_records {
                if rec.player_by_steam_id(&best_sid).is_some() {
                    let _ = coach::evaluate_match_and_persist(&self.db, rec, &best_sid);
                }
            }
        }

        // Build a real Squad report from the first match roster
        if let Some(first) = loaded_records.first() {
            let roster: Vec<String> = first
                .players
                .iter()
                .filter(|p| p.start_team == first.players[0].start_team)
                .take(5)
                .map(|p| p.steam_id.clone())
                .collect();
            let rep = squad::build_squad_report(
                &loaded_records,
                &roster,
                &first.map_name,
                "TRACER Ana Kadro",
                "Mid kontrolü sonrası takas mesafesini koruyarak A/B split dene.",
                &[],
            );
            let _ = self.db.save_squad(&rep);
            let _ = self.db.record_strat_feedback(&rep.id, "canal_a", 5, true);
            let _ = self.db.record_strat_feedback(&rep.id, "mid_b", 8, false);
        }

        let _ = self
            .db
            .add_notification("analiz", "4 gerçek CS2 demosu başarıyla içe aktarıldı.");
        let _ = self
            .db
            .add_notification("koç", "Uzun dönemli kural geçmişi güncellendi.");

        // Populate unanalyzed discovered demos list so Maç Kütüphanesi looks realistic
        let analyzed_set: HashSet<String> = loaded_records
            .iter()
            .map(|r| r.file_path.to_lowercase())
            .collect();
        self.discovered_demos = integrations::watcher::discover_local_demos(&[], &analyzed_set);

        self.reload_from_db();

        // Select the richest match (dust2 or anubis)
        if let Some(target_id) = loaded_records.last().map(|r| r.id.clone()) {
            self.select_match(&target_id);
        }

        // Inject realistic live CS2 GSI payload into loopback listener
        let sample_gsi = serde_json::json!({
            "provider": { "name": "Counter-Strike 2", "appid": 730, "version": 14050 },
            "map": {
                "mode": "competitive",
                "name": "de_mirage",
                "phase": "live",
                "round": 11,
                "team_ct": { "score": 6 },
                "team_t": { "score": 5 }
            },
            "round": { "phase": "freezetime" },
            "phase_countdowns": { "phase": "freezetime", "phase_ends_in": "9.4" },
            "player": {
                "steamid": self.settings.player_steam_id,
                "name": if self.settings.player_name.is_empty() { "Oyuncu" } else { &self.settings.player_name },
                "activity": "playing",
                "team": "CT",
                "state": {
                    "health": 100,
                    "armor": 100,
                    "helmet": true,
                    "defusekit": false,
                    "flashed": 0,
                    "smoked": 0,
                    "burning": 0,
                    "money": 4350,
                    "round_kills": 0,
                    "round_killhs": 0,
                    "round_totaldmg": 0,
                    "equip_value": 4100
                },
                "match_stats": { "kills": 14, "deaths": 7, "assists": 3, "mvps": 2, "score": 33 },
                "weapons": {
                    "weapon_0": { "name": "weapon_knife", "type": "Knife", "state": "holstered" },
                    "weapon_1": { "name": "weapon_usp_silencer", "type": "Pistol", "state": "holstered", "ammo_clip": 12, "ammo_reserve": 24 },
                    "weapon_2": { "name": "weapon_m4a1_silencer", "type": "Rifle", "state": "active", "ammo_clip": 20, "ammo_reserve": 80 },
                    "weapon_3": { "name": "weapon_smokegrenade", "type": "Grenade", "state": "holstered" },
                    "weapon_4": { "name": "weapon_flashbang", "type": "Grenade", "state": "holstered" },
                    "weapon_5": { "name": "weapon_hegrenade", "type": "Grenade", "state": "holstered" }
                },
                "position": "-420.5, -1810.2, -168.0"
            }
        });
        let url = format!("http://127.0.0.1:{gsi_port}/gsi");
        let _ = ureq::post(&url)
            .header("Content-Type", "application/json")
            .send(sample_gsi.to_string().as_bytes());
        if let Some(ref srv) = self.gsi_server {
            self.cached_live_gsi = srv.snapshot();
        }
        let _ = std::fs::create_dir_all(out_dir);
        tray::trim_working_set();
        logs.push(format!("QA_READY ram_mb={:.1} gsi_connected={}", tray::current_process_ram_mb(), self.cached_live_gsi.connected));
        logs
    }

    fn apply_qa_step(&mut self) {
        if let Some(ref qa) = self.qa {
            if let Some(shot) = QA_SHOTS.get(qa.step) {
                self.ui_state.active_tab = shot.tab;
                self.ui_state.analysis_sub_tab = shot.sub_tab;
                self.ui_state.mini_hud_mode = shot.mini_hud;
                if shot.demo_qr {
                    self.steam_connected = false;
                    self.steam_qr_status = SteamQrStatus {
                        phase: SteamQrPhase::WaitingScan,
                        challenge_url: Some("https://s.team/q/1/478109753232517213".to_string()),
                        account_name: None,
                        steam_id_64: None,
                        message: "Steam Guard ile QR kodu okutun — onaylandığında son maçlarınız otomatik çekilecek.".to_string(),
                    };
                    self.steam_matches = vec![
                        SteamMatchItem {
                            id: "steam_demo_1".to_string(),
                            replay_url: "http://replay123.valve.net/730/003838656071958790695_1500629803.dem.bz2".to_string(),
                            map_name: "de_mirage".to_string(),
                            mode: "Premier".to_string(),
                            date_text: "2027-01-01 23:40 GMT".to_string(),
                            timestamp: 1_798_846_800,
                            score_text: "13 : 9".to_string(),
                            my_kda: "21/14/5".to_string(),
                            analyzed: false,
                            downloading: false,
                            expired: false,
                        },
                        SteamMatchItem {
                            id: "steam_demo_2".to_string(),
                            replay_url: "http://replay123.valve.net/730/003838647688182628870_0282673516.dem.bz2".to_string(),
                            map_name: "de_anubis".to_string(),
                            mode: "Rekabetçi".to_string(),
                            date_text: "2027-01-01 21:15 GMT".to_string(),
                            timestamp: 1_798_838_100,
                            score_text: "13 : 3".to_string(),
                            my_kda: "16/9/4".to_string(),
                            analyzed: true,
                            downloading: false,
                            expired: false,
                        },
                        SteamMatchItem {
                            id: "steam_demo_3".to_string(),
                            replay_url: String::new(),
                            map_name: "de_inferno".to_string(),
                            mode: "Rekabetçi".to_string(),
                            date_text: "2026-12-01 18:00 GMT".to_string(),
                            timestamp: 1_796_148_000,
                            score_text: "7 : 13".to_string(),
                            my_kda: "14/16/3".to_string(),
                            analyzed: false,
                            downloading: false,
                            expired: true,
                        },
                    ];
                } else {
                    self.steam_qr_status = SteamQrStatus::default();
                    self.steam_matches.clear();
                }
            }
        }
    }

    fn reload_from_db(&mut self) {
        let sid_opt = if self.settings.player_steam_id.is_empty() {
            None
        } else {
            Some(self.settings.player_steam_id.as_str())
        };
        self.matches = self.db.list_matches(sid_opt).unwrap_or_default();
        self.squad_reports = self.db.list_squads().unwrap_or_default();
        self.notifications = self.db.list_notifications(50).unwrap_or_default();
        if let Some(first_sq) = self.squad_reports.first() {
            let fb = self.db.list_strat_feedback(&first_sq.id).unwrap_or_default();
            self.last_feedback_log = fb
                .into_iter()
                .map(|f| (f.round_num, f.strat_id, f.worked))
                .collect();
        }

        if let Some(sid) = sid_opt {
            self.snapshots = self.db.load_snapshots(sid, 90).unwrap_or_default();
        } else {
            self.snapshots.clear();
        }

        let current_map = self
            .selected_match
            .as_ref()
            .map(|m| m.map_name.as_str())
            .unwrap_or("");
        self.baseline = if self.snapshots.is_empty() {
            None
        } else {
            Some(coach::compute_longitudinal_baseline(
                &self.snapshots,
                current_map,
            ))
        };

        if self.selected_match.is_none() {
            if let Some(first) = self.matches.first() {
                let id = first.id.clone();
                self.select_match(&id);
            }
        } else if let Some(ref m) = self.selected_match.clone() {
            self.refresh_coach_for(m);
        }
    }

    fn select_match(&mut self, match_id: &str) {
        if let Ok(Some(record)) = self.db.load_match(match_id) {
            if self.selected_player_steam_id.is_none()
                || record
                    .player_by_steam_id(
                        self.selected_player_steam_id.as_deref().unwrap_or(""),
                    )
                    .is_none()
            {
                if !self.settings.player_steam_id.is_empty()
                    && record
                        .player_by_steam_id(&self.settings.player_steam_id)
                        .is_some()
                {
                    self.selected_player_steam_id = Some(self.settings.player_steam_id.clone());
                } else {
                    self.selected_player_steam_id =
                        record.players.first().map(|p| p.steam_id.clone());
                }
            }
            self.refresh_coach_for(&record);
            self.selected_match = Some(record);
        }
    }

    fn refresh_coach_for(&mut self, record: &MatchRecord) {
        let sid = self
            .selected_player_steam_id
            .as_deref()
            .or_else(|| {
                if self.settings.player_steam_id.is_empty() {
                    None
                } else {
                    Some(self.settings.player_steam_id.as_str())
                }
            })
            .or_else(|| record.players.first().map(|p| p.steam_id.as_str()));
        if let Some(sid) = sid {
            let snaps = self.db.load_snapshots(sid, 90).unwrap_or_default();
            let hist = self.db.load_rule_history(sid, None, 300).unwrap_or_default();
            let rep = coach::evaluate_match(record, sid, &snaps, &hist);
            self.baseline = Some(rep.baseline.clone());
            self.snapshots = snaps;
            self.coach_report = Some(rep);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some(msg.into());
        self.toast_until = Some(Instant::now() + Duration::from_secs(5));
    }

    fn trigger_local_scan(&mut self, auto_analyze: bool) {
        let analyzed_paths: HashSet<String> = self
            .matches
            .iter()
            .map(|m| m.file_path.to_lowercase())
            .collect();
        let _ = self.worker_tx.send(WorkerCmd::ScanLocalDemos {
            extra_dirs: self.settings.demo_watch_dirs.clone(),
            analyzed_paths,
            auto_analyze,
        });
        self.last_scan_poll = Instant::now();
    }

    fn handle_worker_events(&mut self) {
        while let Ok(ev) = self.worker_rx.try_recv() {
            match ev {
                WorkerEvent::ParseProgress { label, progress } => {
                    self.parse_status = Some((label, progress));
                }
                WorkerEvent::DemoAnalyzed { record } => {
                    self.parse_status = None;
                    let map_label = record.display_map();
                    let score = format!("{}:{}", record.ct_score, record.t_score);
                    let id = record.id.clone();
                    if let Err(e) = self.db.save_match(&record) {
                        self.show_toast(format!("Kayıt hatası: {e}"));
                        continue;
                    }
                    // Auto-pin first seen player if profile is empty
                    if self.settings.player_steam_id.is_empty() {
                        if let Some(p) = record.players.first() {
                            self.settings.player_steam_id = p.steam_id.clone();
                            self.settings.player_name = p.name.clone();
                            let _ = self.db.save_settings(&self.settings);
                        }
                    }
                    if !self.settings.player_steam_id.is_empty()
                        && record
                            .player_by_steam_id(&self.settings.player_steam_id)
                            .is_some()
                    {
                        let _ = coach::evaluate_match_and_persist(
                            &self.db,
                            &record,
                            &self.settings.player_steam_id,
                        );
                    }
                    let _ = self.db.add_notification(
                        "analiz",
                        &format!("{map_label} ({score}) analiz edildi."),
                    );
                    self.reload_from_db();
                    self.select_match(&id);
                    self.show_toast(format!("{map_label} ({score}) analizi tamamlandı."));
                    // Optional Discord auto-post
                    if self.settings.discord_auto_post
                        && !self.settings.discord_webhook_url.trim().is_empty()
                    {
                        let _ = self.worker_tx.send(WorkerCmd::SendDiscordMatch {
                            webhook_url: self.settings.discord_webhook_url.clone(),
                            record,
                            steam_id: if self.settings.player_steam_id.is_empty() {
                                None
                            } else {
                                Some(self.settings.player_steam_id.clone())
                            },
                        });
                    }
                }
                WorkerEvent::DemoFailed { file_name, error } => {
                    self.parse_status = None;
                    self.show_toast(format!("{file_name} analiz edilemedi: {error}"));
                }
                WorkerEvent::DemosDiscovered(list) => {
                    self.discovered_demos = list;
                }
                WorkerEvent::Toast(msg) => self.show_toast(msg),
                WorkerEvent::Notification { category, message } => {
                    let _ = self.db.add_notification(&category, &message);
                    self.notifications = self.db.list_notifications(50).unwrap_or_default();
                }
                WorkerEvent::SteamSynced(n) => {
                    self.show_toast(format!("Steam taraması tamamlandı: {n} maç kontrol edildi."));
                }
                WorkerEvent::SteamMatchesFetched {
                    mut items,
                    renewed_cookie,
                } => {
                    if let Some(cookie) = renewed_cookie {
                        if let Ok(enc) = integrations::dpapi::protect_secret(&cookie) {
                            let _ = self.db.set_secret(db::SECRET_KEY_STEAM_COOKIE, &enc);
                        }
                    }
                    let existing_files: HashSet<String> = self
                        .matches
                        .iter()
                        .map(|m| m.file_name.to_lowercase())
                        .collect();
                    let existing_ids: HashSet<String> =
                        self.matches.iter().map(|m| m.id.clone()).collect();
                    for item in &mut items {
                        let base_name = integrations::steam::replay_file_base(&item.replay_url)
                            .map(|b| format!("{b}.dem").to_lowercase())
                            .unwrap_or_default();
                        item.analyzed = existing_ids.contains(&item.id)
                            || (!base_name.is_empty() && existing_files.contains(&base_name));
                    }
                    let _ = self.db.save_steam_matches(&items);
                    let new_count = items.iter().filter(|i| !i.analyzed && !i.expired).count();
                    self.steam_matches = items;
                    self.last_steam_sync = Instant::now();
                    self.show_toast(format!(
                        "Steam GCPD güncellendi: {} maç ({} indirilmeye hazır).",
                        self.steam_matches.len(),
                        new_count
                    ));
                }
                WorkerEvent::SteamQrUpdate(status) => {
                    self.steam_qr_status = status;
                }
                WorkerEvent::SteamQrSucceeded {
                    steam_id_64,
                    account_name,
                    refresh_token,
                    cookie_header,
                } => {
                    self.steam_qr_cancel = None;
                    if let Ok(enc) = integrations::dpapi::protect_secret(&refresh_token) {
                        let _ = self.db.set_secret(db::SECRET_KEY_STEAM_REFRESH_TOKEN, &enc);
                    }
                    if let Ok(enc) = integrations::dpapi::protect_secret(&cookie_header) {
                        let _ = self.db.set_secret(db::SECRET_KEY_STEAM_COOKIE, &enc);
                    }
                    let _ = self.db.set_secret(db::SECRET_KEY_STEAM_ACCOUNT, &account_name);
                    self.settings.steam_id_64 = steam_id_64.clone();
                    if self.settings.player_steam_id.is_empty() {
                        self.settings.player_steam_id = steam_id_64.clone();
                        self.settings.player_name = account_name.clone();
                    }
                    let _ = self.db.save_settings(&self.settings);
                    self.steam_connected = true;
                    self.steam_account_name = Some(account_name.clone());
                    self.steam_qr_status = SteamQrStatus {
                        phase: SteamQrPhase::Connected,
                        challenge_url: None,
                        account_name: Some(account_name.clone()),
                        steam_id_64: Some(steam_id_64),
                        message: "Steam hesabı bağlandı. Güncel maçlar çekiliyor…".to_string(),
                    };
                    let _ = self.db.add_notification(
                        "steam",
                        &format!("Steam QR ile bağlanıldı: {account_name}"),
                    );
                    self.notifications = self.db.list_notifications(50).unwrap_or_default();
                    self.show_toast(format!("Steam bağlandı ({account_name})! Güncel maçlar çekiliyor…"));
                    self.trigger_steam_sync(self.settings.auto_analyze_demos);
                }
                WorkerEvent::SteamDownloadState(active_id) => {
                    self.downloading_replay_id = active_id.clone();
                    for item in &mut self.steam_matches {
                        item.downloading = active_id.as_deref() == Some(item.id.as_str());
                    }
                }
                WorkerEvent::FaceitSynced(n) => {
                    self.show_toast(format!("FACEIT taraması tamamlandı: {n} maç alındı."));
                }
            }
        }
    }

    fn handle_actions(&mut self, ctx: &egui::Context, actions: Vec<UiAction>) {
        for action in actions {
            match action {
                UiAction::SelectMatch(id) => {
                    self.select_match(&id);
                    self.ui_state.active_tab = NavTab::Analysis;
                }
                UiAction::SelectPlayer(sid) => {
                    self.selected_player_steam_id = Some(sid);
                    if let Some(m) = self.selected_match.clone() {
                        self.refresh_coach_for(&m);
                    }
                }
                UiAction::PinPlayer(sid) => {
                    let name = self
                        .selected_match
                        .as_ref()
                        .and_then(|m| m.player_by_steam_id(&sid).map(|p| p.name.clone()))
                        .unwrap_or_default();
                    self.settings.player_steam_id = sid.clone();
                    self.settings.player_name = name.clone();
                    let _ = self.db.save_settings(&self.settings);
                    self.selected_player_steam_id = Some(sid.clone());
                    if let Some(m) = self.selected_match.clone() {
                        let _ = coach::evaluate_match_and_persist(&self.db, &m, &sid);
                    }
                    self.reload_from_db();
                    self.show_toast(format!("Profil sabitlendi: {name}"));
                }
                UiAction::AnalyzeDemoFile(path) => {
                    let _ = self.worker_tx.send(WorkerCmd::AnalyzeDemo(path));
                }
                UiAction::OpenDemoDialog => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("CS2 Demo Dosyası Seç (.dem)")
                        .add_filter("CS2 Demo", &["dem", "bz2", "gz"])
                        .pick_file()
                    {
                        let _ = self.worker_tx.send(WorkerCmd::AnalyzeDemo(path));
                    }
                }
                UiAction::DeleteMatch(id) => {
                    let _ = self.db.delete_match(&id);
                    if self.selected_match.as_ref().map(|m| m.id.as_str()) == Some(id.as_str()) {
                        self.selected_match = None;
                        self.coach_report = None;
                    }
                    self.reload_from_db();
                    self.show_toast("Maç veritabanından silindi.");
                }
                UiAction::ReanalyzeMatch(id) => {
                    if let Ok(Some(m)) = self.db.load_match(&id) {
                        let p = PathBuf::from(m.file_path);
                        if p.exists() {
                            let _ = self.worker_tx.send(WorkerCmd::AnalyzeDemo(p));
                        } else {
                            self.show_toast("Demo dosyası diskte bulunamadı.");
                        }
                    }
                }
                UiAction::ScanLocalDemos => {
                    self.trigger_local_scan(false);
                    self.show_toast("Yerel demo klasörleri taranıyor…");
                }
                UiAction::InstallGsi => {
                    match gsi::install_gsi_config(
                        &self.settings.cs2_path_override,
                        self.settings.gsi_port,
                    ) {
                        Ok(path) => {
                            let st = gsi::check_gsi_status(
                                &self.settings.cs2_path_override,
                                self.settings.gsi_port,
                            );
                            self.gsi_status_text = format_gsi_status(&st);
                            self.show_toast(format!("GSI yapılandırması kuruldu: {}", path.display()));
                        }
                        Err(e) => self.show_toast(format!("GSI kurulamadı: {e}")),
                    }
                }
                UiAction::SyncSteam => {
                    self.trigger_steam_sync(false);
                }
                UiAction::StartSteamQr => {
                    self.start_steam_qr_login(ctx);
                }
                UiAction::CancelSteamQr => {
                    if let Some(flag) = self.steam_qr_cancel.take() {
                        flag.store(true, Ordering::Relaxed);
                    }
                    self.steam_qr_status = SteamQrStatus::default();
                    self.show_toast("Steam QR girişi iptal edildi.");
                }
                UiAction::DisconnectSteam => {
                    if let Some(flag) = self.steam_qr_cancel.take() {
                        flag.store(true, Ordering::Relaxed);
                    }
                    let _ = self.db.delete_secret(db::SECRET_KEY_STEAM_COOKIE);
                    let _ = self.db.delete_secret(db::SECRET_KEY_STEAM_REFRESH_TOKEN);
                    let _ = self.db.delete_secret(db::SECRET_KEY_STEAM_ACCOUNT);
                    let _ = self.db.clear_steam_matches();
                    self.steam_connected = false;
                    self.steam_account_name = None;
                    self.steam_matches.clear();
                    self.steam_qr_status = SteamQrStatus::default();
                    self.show_toast("Steam bağlantısı kesildi.");
                }
                UiAction::DownloadSteamMatch(item) => {
                    if item.expired || item.replay_url.trim().is_empty() {
                        self.show_toast("Bu maçın tekrar dosyası Valve sunucularında süresi dolmuş.");
                    } else {
                        let _ = self.worker_tx.send(WorkerCmd::DownloadSteamMatches {
                            items: vec![item],
                            retention_limit: self.settings.demo_retention_limit,
                        });
                    }
                }
                UiAction::DownloadAllNewSteamMatches => {
                    let pending: Vec<SteamMatchItem> = self
                        .steam_matches
                        .iter()
                        .filter(|i| !i.analyzed && !i.expired && !i.replay_url.trim().is_empty())
                        .cloned()
                        .collect();
                    if pending.is_empty() {
                        self.show_toast("İndirilecek yeni Steam maçı yok.");
                    } else {
                        let count = pending.len();
                        let _ = self.worker_tx.send(WorkerCmd::DownloadSteamMatches {
                            items: pending,
                            retention_limit: self.settings.demo_retention_limit,
                        });
                        self.show_toast(format!("{count} yeni Steam maçı indirme kuyruğuna alındı."));
                    }
                }
                UiAction::SyncFaceit => {
                    let api_key = self
                        .db
                        .get_secret(db::SECRET_KEY_FACEIT_API)
                        .ok()
                        .flatten()
                        .and_then(|s| integrations::dpapi::unprotect_or_passthrough(&s).ok());
                    let _ = self.worker_tx.send(WorkerCmd::SyncFaceit {
                        api_key,
                        nickname: self.settings.faceit_nickname.clone(),
                    });
                }
                UiAction::SaveSettings(new_settings) => {
                    self.settings = new_settings;
                    let _ = self.db.save_settings(&self.settings);
                    let st = gsi::check_gsi_status(
                        &self.settings.cs2_path_override,
                        self.settings.gsi_port,
                    );
                    self.gsi_status_text = format_gsi_status(&st);
                    self.reload_from_db();
                    self.show_toast("Ayarlar kaydedildi.");
                }
                UiAction::SaveSecret(key, plain_val) => {
                    let db_key = match key.as_str() {
                        "faceit_api_key" => db::SECRET_KEY_FACEIT_API,
                        "faceit_downloads_token" => db::SECRET_KEY_FACEIT_DOWNLOAD,
                        "steam_gcpd_cookie" => db::SECRET_KEY_STEAM_COOKIE,
                        "steam_web_api_key" => db::SECRET_KEY_STEAM_WEB_API,
                        other => other,
                    };
                    if plain_val.trim().is_empty() {
                        let _ = self.db.delete_secret(db_key);
                        self.show_toast("Gizli anahtar temizlendi.");
                    } else {
                        match integrations::dpapi::protect_secret(plain_val.trim()) {
                            Ok(enc) => {
                                let _ = self.db.set_secret(db_key, &enc);
                                self.show_toast("Anahtar DPAPI ile şifrelenip kaydedildi.");
                            }
                            Err(e) => self.show_toast(format!("Şifreleme hatası: {e}")),
                        }
                    }
                }
                UiAction::SendDiscordTest => {
                    if self.settings.discord_webhook_url.trim().is_empty() {
                        self.show_toast("Önce Ayarlar bölümünden Discord Webhook URL girin.");
                    } else {
                        let _ = self.worker_tx.send(WorkerCmd::SendDiscordTest {
                            webhook_url: self.settings.discord_webhook_url.clone(),
                            sample_match: self.selected_match.clone().map(Box::new),
                            sample_steam_id: self.selected_player_steam_id.clone(),
                        });
                    }
                }
                UiAction::SendDiscordMatch(match_id) => {
                    if self.settings.discord_webhook_url.trim().is_empty() {
                        self.show_toast("Önce Ayarlar bölümünden Discord Webhook URL girin.");
                    } else if let Ok(Some(rec)) = self.db.load_match(&match_id) {
                        let _ = self.worker_tx.send(WorkerCmd::SendDiscordMatch {
                            webhook_url: self.settings.discord_webhook_url.clone(),
                            record: Box::new(rec),
                            steam_id: self.selected_player_steam_id.clone(),
                        });
                    }
                }
                UiAction::BuildSquad {
                    name,
                    map_name,
                    member_ids,
                    match_ids,
                } => {
                    let all_records: Vec<MatchRecord> = self
                        .matches
                        .iter()
                        .filter(|entry| match_ids.is_empty() || match_ids.contains(&entry.id))
                        .filter_map(|entry| self.db.load_match(&entry.id).ok().flatten())
                        .collect();
                    let rep = squad::build_squad_report(
                        &all_records,
                        &member_ids,
                        &map_name,
                        &name,
                        "",
                        &[],
                    );
                    let _ = self.db.save_squad(&rep);
                    self.reload_from_db();
                    self.show_toast(format!("Takım raporu oluşturuldu: {name}"));
                }
                UiAction::RecordStratFeedback {
                    squad_id,
                    strat_id,
                    round,
                    worked,
                } => {
                    let _ = self
                        .db
                        .record_strat_feedback(&squad_id, &strat_id, round, worked);
                    let fb = self.db.list_strat_feedback(&squad_id).unwrap_or_default();
                    self.last_feedback_log = fb
                        .into_iter()
                        .map(|f| (f.round_num, f.strat_id, f.worked))
                        .collect();
                    self.show_toast(if worked {
                        "Taktik geri bildirimi: İşledi ✓".to_string()
                    } else {
                        "Taktik geri bildirimi: İşlemedi (sonraki round farklı plan önerilecek)".to_string()
                    });
                }
                UiAction::ExportMarkdown => {
                    if let (Some(ref m), Some(ref rep)) = (&self.selected_match, &self.coach_report)
                    {
                        if let Some(p) = ui::resolve_selected_player(
                            m,
                            self.selected_player_steam_id.as_deref(),
                            &self.settings.player_steam_id,
                        ) {
                            let md = coach::export_report_markdown(m, p, rep);
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(format!("tracer_{}_{}.md", m.map_name, p.name))
                                .add_filter("Markdown", &["md"])
                                .save_file()
                            {
                                let _ = std::fs::write(&path, md);
                                self.show_toast(format!("Markdown raporu kaydedildi: {}", path.display()));
                            }
                        }
                    }
                }
                UiAction::ExportCsv => {
                    let csv = coach::export_progression_csv(&self.snapshots);
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("tracer_gelisim.csv")
                        .add_filter("CSV", &["csv"])
                        .save_file()
                    {
                        let _ = std::fs::write(&path, csv);
                        self.show_toast(format!("Gelişim CSV kaydedildi: {}", path.display()));
                    }
                }
                UiAction::ToggleMiniHud => {
                    self.apply_mini_hud_window(ctx, self.ui_state.mini_hud_mode);
                }
                UiAction::HideToTray => {
                    self.hide_window_to_tray(ctx);
                }
                UiAction::Quit => {
                    self.force_quit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                UiAction::MarkNotificationsRead => {
                    let _ = self.db.mark_all_notifications_read();
                    self.notifications = self.db.list_notifications(50).unwrap_or_default();
                }
                UiAction::ClearToast => {
                    self.status_toast = None;
                    self.toast_until = None;
                }
            }
        }
    }

    fn trigger_steam_sync(&mut self, auto_download_newest: bool) {
        let cookie = self
            .db
            .get_secret(db::SECRET_KEY_STEAM_COOKIE)
            .ok()
            .flatten()
            .and_then(|s| integrations::dpapi::unprotect_or_passthrough(&s).ok());
        let refresh_token = self
            .db
            .get_secret(db::SECRET_KEY_STEAM_REFRESH_TOKEN)
            .ok()
            .flatten()
            .and_then(|s| integrations::dpapi::unprotect_or_passthrough(&s).ok());
        let api_key = self
            .db
            .get_secret(db::SECRET_KEY_STEAM_WEB_API)
            .ok()
            .flatten()
            .and_then(|s| integrations::dpapi::unprotect_or_passthrough(&s).ok());
        let existing_ids: HashSet<String> = self.matches.iter().map(|m| m.id.clone()).collect();
        let existing_files: HashSet<String> = self
            .matches
            .iter()
            .map(|m| m.file_name.to_lowercase())
            .collect();
        self.last_steam_sync = Instant::now();
        let _ = self.worker_tx.send(WorkerCmd::SyncSteam {
            steam_id_64: self.settings.steam_id_64.clone(),
            cookie,
            refresh_token,
            account_name: self.steam_account_name.clone(),
            web_api_key: api_key,
            auth_code: self.settings.steam_auth_code.clone(),
            known_share_code: self.settings.steam_known_share_code.clone(),
            auto_download_newest,
            retention_limit: self.settings.demo_retention_limit,
            existing_ids,
            existing_files,
        });
    }

    fn start_steam_qr_login(&mut self, ctx: &egui::Context) {
        if let Some(prev) = self.steam_qr_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.steam_qr_cancel = Some(Arc::clone(&cancel));
        self.steam_qr_status = SteamQrStatus {
            phase: SteamQrPhase::Starting,
            challenge_url: None,
            account_name: None,
            steam_id_64: None,
            message: "Steam sunucularından QR kodu isteniyor…".to_string(),
        };

        let tx = self.worker_ev_tx.clone();
        let rep = ctx.clone();
        let _ = thread::Builder::new()
            .name("tracer-steam-qr".to_string())
            .spawn(move || {
                let emit = |st: SteamQrStatus| {
                    let _ = tx.send(WorkerEvent::SteamQrUpdate(st));
                    rep.request_repaint();
                };

                let mut session = match integrations::steam_qr::begin_qr_session() {
                    Ok(s) => s,
                    Err(e) => {
                        emit(SteamQrStatus {
                            phase: SteamQrPhase::Error,
                            message: format!("QR başlatılamadı: {e}"),
                            ..Default::default()
                        });
                        return;
                    }
                };

                emit(SteamQrStatus {
                    phase: SteamQrPhase::WaitingScan,
                    challenge_url: Some(session.challenge_url.clone()),
                    message: "Telefonundaki Steam Guard uygulaması ile QR kodu tara.".to_string(),
                    ..Default::default()
                });

                let started = Instant::now();
                let timeout = Duration::from_secs(150);

                while !cancel.load(Ordering::Relaxed) {
                    if started.elapsed() >= timeout {
                        emit(SteamQrStatus {
                            phase: SteamQrPhase::Expired,
                            message: "QR kodun süresi doldu; 'Steam QR ile Giriş Yap' ile yenileyin."
                                .to_string(),
                            ..Default::default()
                        });
                        return;
                    }

                    let wait_ms = (session.interval_secs.clamp(2.0, 5.0) * 1000.0) as u64;
                    let mut slept = 0u64;
                    while slept < wait_ms {
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(200));
                        slept += 200;
                    }

                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }

                    match integrations::steam_qr::poll_qr_session(&mut session) {
                        Ok(integrations::steam_qr::QrPollOutcome::Waiting) => {}
                        Ok(integrations::steam_qr::QrPollOutcome::Scanned) => {
                            emit(SteamQrStatus {
                                phase: SteamQrPhase::Scanned,
                                challenge_url: Some(session.challenge_url.clone()),
                                message: "QR okundu! Lütfen Steam mobil uygulamasından girişi onaylayın."
                                    .to_string(),
                                ..Default::default()
                            });
                        }
                        Ok(integrations::steam_qr::QrPollOutcome::Rotated { new_challenge_url }) => {
                            emit(SteamQrStatus {
                                phase: SteamQrPhase::WaitingScan,
                                challenge_url: Some(new_challenge_url),
                                message: "Güvenlik için QR yenilendi; yeni kodu tara.".to_string(),
                                ..Default::default()
                            });
                        }
                        Ok(integrations::steam_qr::QrPollOutcome::Expired) => {
                            emit(SteamQrStatus {
                                phase: SteamQrPhase::Expired,
                                message: "QR oturumu sonlandı; tekrar deneyin.".to_string(),
                                ..Default::default()
                            });
                            return;
                        }
                        Ok(integrations::steam_qr::QrPollOutcome::Approved {
                            refresh_token,
                            account_name,
                            ..
                        }) => {
                            emit(SteamQrStatus {
                                phase: SteamQrPhase::Finishing,
                                message: "Oturum çerezleri oluşturuluyor…".to_string(),
                                ..Default::default()
                            });
                            match integrations::steam_qr::finalize_web_cookies(
                                &refresh_token,
                                None,
                                Some(&account_name),
                            ) {
                                Ok(web) => {
                                    let _ = tx.send(WorkerEvent::SteamQrSucceeded {
                                        steam_id_64: web.steam_id_64,
                                        account_name: web.account_name,
                                        refresh_token,
                                        cookie_header: web.cookie_header,
                                    });
                                    rep.request_repaint();
                                }
                                Err(e) => {
                                    emit(SteamQrStatus {
                                        phase: SteamQrPhase::Error,
                                        message: format!("Oturum tamamlanamadı: {e}"),
                                        ..Default::default()
                                    });
                                }
                            }
                            return;
                        }
                        Err(e) => {
                            emit(SteamQrStatus {
                                phase: SteamQrPhase::Error,
                                message: format!("QR kontrol hatası: {e}"),
                                ..Default::default()
                            });
                            return;
                        }
                    }
                }
            });
    }

    fn apply_mini_hud_window(&self, ctx: &egui::Context, mini: bool) {
        if mini {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop,
            ));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(320.0, 200.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                MINI_WIN_W,
                MINI_WIN_H,
            )));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(
                MIN_MAIN_W,
                MIN_MAIN_H,
            )));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                MAIN_WIN_W,
                MAIN_WIN_H,
            )));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }

    fn hide_window_to_tray(&mut self, ctx: &egui::Context) {
        self.window_minimized_to_tray = true;
        if let Some(ref t) = self.tray {
            t.shared().hide_to_tray();
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        tray::trim_working_set();
        self.ram_mb = tray::current_process_ram_mb();
    }
}

impl eframe::App for TracerApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.tray_registered {
            if let Some(ref t) = self.tray {
                t.register_eframe(frame, &ctx);
                self.tray_registered = true;
            }
        }

        // Handle close button -> hide to tray when enabled
        let close_req = ctx.input(|i| i.viewport().close_requested());
        if close_req && !self.force_quit && self.settings.minimize_to_tray && self.qa.is_none() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_window_to_tray(&ctx);
        }

        // Drain tray commands
        if let Some(ref t) = self.tray {
            while let Some(cmd) = t.try_recv() {
                match cmd {
                    tray::TrayCommand::ShowMain => {
                        self.window_minimized_to_tray = false;
                        self.ui_state.mini_hud_mode = false;
                        self.apply_mini_hud_window(&ctx, false);
                    }
                    tray::TrayCommand::ToggleMiniHud => {
                        self.window_minimized_to_tray = false;
                        self.ui_state.mini_hud_mode = !self.ui_state.mini_hud_mode;
                        self.apply_mini_hud_window(&ctx, self.ui_state.mini_hud_mode);
                    }
                    tray::TrayCommand::Quit => {
                        self.force_quit = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
        }

        // Handle drag & drop .dem files onto window
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| {
                    let s = p.to_string_lossy().to_lowercase();
                    s.ends_with(".dem") || s.ends_with(".dem.bz2") || s.ends_with(".dem.gz")
                })
                .collect()
        });
        for path in dropped {
            let _ = self.worker_tx.send(WorkerCmd::AnalyzeDemo(path));
        }

        // Refresh live GSI state
        if let Some(ref srv) = self.gsi_server {
            self.cached_live_gsi = srv.snapshot();
            let active = self.cached_live_gsi.performance_state == GamePerformanceState::Active;
            self.cs2_active_flag.store(active, Ordering::Relaxed);
        }

        // Poll RAM every 3 seconds
        if self.last_ram_poll.elapsed() >= Duration::from_secs(3) {
            self.ram_mb = tray::current_process_ram_mb();
            self.last_ram_poll = Instant::now();
        }

        // Auto-scan local demos every 45s when CS2 is NOT active
        if self.qa.is_none()
            && self.last_scan_poll.elapsed() >= Duration::from_secs(45)
            && !self.cs2_active_flag.load(Ordering::Relaxed)
            && !self.worker_active_flag.load(Ordering::Relaxed)
        {
            self.trigger_local_scan(self.settings.auto_analyze_demos);
        }

        // Auto-sync connected Steam GCPD matches every 5 minutes when CS2 is NOT active
        if self.qa.is_none()
            && self.steam_connected
            && self.last_steam_sync.elapsed() >= Duration::from_secs(300)
            && !self.cs2_active_flag.load(Ordering::Relaxed)
            && !self.worker_active_flag.load(Ordering::Relaxed)
        {
            self.trigger_steam_sync(self.settings.auto_analyze_demos);
        }

        // Auto-expire toast
        if let Some(until) = self.toast_until {
            if Instant::now() >= until {
                self.status_toast = None;
                self.toast_until = None;
            }
        }

        // Handle worker thread results
        self.handle_worker_events();

        // Check incoming screenshot result in QA mode
        let mut qa_advance_to: Option<usize> = None;
        if let Some(ref mut qa) = self.qa {
            let captured = qa
                .pending_shot
                .lock()
                .ok()
                .and_then(|mut g| g.take());
            if let Some(img) = captured {
                if let Some(shot) = QA_SHOTS.get(qa.step) {
                    let out_path = qa.out_dir.join(shot.filename);
                    let w = img.width() as u32;
                    let h = img.height() as u32;
                    let res = image::save_buffer(
                        &out_path,
                        img.as_raw(),
                        w,
                        h,
                        image::ColorType::Rgba8,
                    );
                    qa.log_lines.push(format!(
                        "SHOT {} {}x{} ok={}",
                        shot.filename,
                        w,
                        h,
                        res.is_ok()
                    ));
                }
                qa.awaiting_shot = false;
                qa.step += 1;
                qa.wait_frames = 5;
                if qa.step >= QA_SHOTS.len() {
                    let log_path = qa.out_dir.join("qa_log.txt");
                    let _ = std::fs::write(&log_path, qa.log_lines.join("\n"));
                    self.force_quit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else {
                    qa_advance_to = Some(qa.step);
                }
            }
        }
        if let Some(next_step) = qa_advance_to {
            self.apply_qa_step();
            let next_mini = QA_SHOTS[next_step].mini_hud;
            self.apply_mini_hud_window(&ctx, next_mini);
        }

        // Render full UI
        let parse_ref = self
            .parse_status
            .as_ref()
            .map(|(s, p)| (s.as_str(), *p));
        let uctx = UiContext {
            settings: &self.settings,
            matches: &self.matches,
            selected_match: self.selected_match.as_ref(),
            selected_player_steam_id: self.selected_player_steam_id.as_deref(),
            coach_report: self.coach_report.as_ref(),
            baseline: self.baseline.as_ref(),
            snapshots: &self.snapshots,
            discovered_demos: &self.discovered_demos,
            live_gsi: &self.cached_live_gsi,
            gsi_status_text: &self.gsi_status_text,
            squad_reports: &self.squad_reports,
            notifications: &self.notifications,
            ram_mb: self.ram_mb,
            parse_status: parse_ref,
            status_toast: self.status_toast.as_deref(),
            last_feedback_log: &self.last_feedback_log,
            steam_qr: &self.steam_qr_status,
            steam_connected: self.steam_connected,
            steam_account_name: self.steam_account_name.as_deref(),
            steam_matches: &self.steam_matches,
            downloading_replay_id: self.downloading_replay_id.as_deref(),
        };
        let actions = ui::render_app(ui, &mut self.ui_state, &uctx);
        if !actions.is_empty() {
            self.handle_actions(&ctx, actions);
        }

        // Step QA screenshot machine
        if let Some(ref mut qa) = self.qa {
            if !qa.awaiting_shot && qa.step < QA_SHOTS.len() {
                if qa.wait_frames == 0 {
                    qa.awaiting_shot = true;
                    let slot = Arc::clone(&qa.pending_shot);
                    let rep_ctx = ctx.clone();
                    ctx.request_screenshot(move |img| {
                        if let Ok(mut g) = slot.lock() {
                            *g = Some(img);
                        }
                        rep_ctx.request_repaint();
                    });
                } else {
                    qa.wait_frames -= 1;
                }
            }
            ctx.request_repaint();
        } else if self.parse_status.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.cached_live_gsi.connected {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else if !self.window_minimized_to_tray {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(flag) = self.steam_qr_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        let _ = self.worker_tx.send(WorkerCmd::Shutdown);
        if let Some(ref mut srv) = self.gsi_server {
            srv.stop();
        }
    }
}

// ---------------------------------------------------------------------------
// Background Worker Thread
// ---------------------------------------------------------------------------

fn spawn_worker_thread(
    cmd_rx: mpsc::Receiver<WorkerCmd>,
    ev_tx: mpsc::Sender<WorkerEvent>,
    cs2_active: Arc<AtomicBool>,
    worker_active: Arc<AtomicBool>,
    egui_ctx: egui::Context,
) {
    let _ = thread::Builder::new()
        .name("tracer-worker".to_string())
        .spawn(move || {
            while let Ok(cmd) = cmd_rx.recv() {
                match cmd {
                    WorkerCmd::Shutdown => break,
                    WorkerCmd::AnalyzeDemo(path) => {
                        worker_active.store(true, Ordering::Relaxed);
                        let fname = path
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "demo.dem".to_string());
                        let _ = ev_tx.send(WorkerEvent::ParseProgress {
                            label: format!("{fname} analiz ediliyor…"),
                            progress: 0.05,
                        });
                        egui_ctx.request_repaint();

                        let tx_p = ev_tx.clone();
                        let ctx_p = egui_ctx.clone();
                        let progress_cb = move |p: f32, stage: &str| {
                            let _ = tx_p.send(WorkerEvent::ParseProgress {
                                label: stage.to_string(),
                                progress: p,
                            });
                            ctx_p.request_repaint();
                        };

                        match demo::parse_demo_file(&path, Some(&progress_cb)) {
                            Ok(record) => {
                                let _ = ev_tx.send(WorkerEvent::DemoAnalyzed {
                                    record: Box::new(record),
                                });
                            }
                            Err(error) => {
                                let _ = ev_tx.send(WorkerEvent::DemoFailed {
                                    file_name: fname,
                                    error,
                                });
                            }
                        }
                        worker_active.store(false, Ordering::Relaxed);
                        crate::tray::trim_working_set();
                        egui_ctx.request_repaint();
                    }
                    WorkerCmd::ScanLocalDemos {
                        extra_dirs,
                        analyzed_paths,
                        auto_analyze,
                    } => {
                        let mut list =
                            integrations::watcher::discover_local_demos(&extra_dirs, &analyzed_paths);
                        // Fill quick header map hints (sub-millisecond per demo)
                        for item in &mut list {
                            if item.map_hint.is_none() {
                                item.map_hint =
                                    demo::quick_demo_map_hint(Path::new(&item.path));
                            }
                        }
                        let newest_pending = list
                            .iter()
                            .find(|d| !d.analyzed)
                            .map(|d| PathBuf::from(&d.path));
                        let _ = ev_tx.send(WorkerEvent::DemosDiscovered(list));
                        egui_ctx.request_repaint();

                        if auto_analyze && !cs2_active.load(Ordering::Relaxed) {
                            if let Some(p) = newest_pending {
                                worker_active.store(true, Ordering::Relaxed);
                                if let Ok(record) = demo::parse_demo_file(&p, None) {
                                    let _ = ev_tx.send(WorkerEvent::DemoAnalyzed {
                                        record: Box::new(record),
                                    });
                                }
                                worker_active.store(false, Ordering::Relaxed);
                                crate::tray::trim_working_set();
                                egui_ctx.request_repaint();
                            }
                        }
                    }
                    WorkerCmd::SyncSteam {
                        steam_id_64,
                        cookie,
                        refresh_token,
                        account_name,
                        web_api_key,
                        auth_code,
                        known_share_code,
                        auto_download_newest,
                        retention_limit,
                        existing_ids,
                        existing_files,
                    } => {
                        let mut active_cookie = cookie.filter(|s| !s.trim().is_empty());
                        let mut renewed_cookie: Option<String> = None;

                        let needs_renew = match active_cookie.as_deref() {
                            Some(c) => integrations::steam_qr::is_cookie_expiring_soon(c, 300),
                            None => refresh_token.is_some(),
                        };
                        if needs_renew {
                            if let Some(ref rt) = refresh_token.as_deref().filter(|s| !s.trim().is_empty()) {
                                if let Ok(web) = integrations::steam_qr::finalize_web_cookies(
                                    rt,
                                    if steam_id_64.trim().is_empty() { None } else { Some(steam_id_64.trim()) },
                                    account_name.as_deref(),
                                ) {
                                    renewed_cookie = Some(web.cookie_header.clone());
                                    active_cookie = Some(web.cookie_header);
                                }
                            }
                        }

                        if let Some(c) = active_cookie.as_deref() {
                            let res = integrations::steam::fetch_all_gcpd_matches(
                                steam_id_64.trim(),
                                c,
                            );
                            let res = match res {
                                Err(ref e)
                                    if (e.contains("süresi doldu") || e.contains("reddedildi"))
                                        && refresh_token.is_some() =>
                                {
                                    if let Some(ref rt) = refresh_token {
                                        if let Ok(web) = integrations::steam_qr::finalize_web_cookies(
                                            rt,
                                            if steam_id_64.trim().is_empty() { None } else { Some(steam_id_64.trim()) },
                                            account_name.as_deref(),
                                        ) {
                                            renewed_cookie = Some(web.cookie_header.clone());
                                            integrations::steam::fetch_all_gcpd_matches(
                                                &web.steam_id_64,
                                                &web.cookie_header,
                                            )
                                        } else {
                                            res
                                        }
                                    } else {
                                        res
                                    }
                                }
                                other => other,
                            };

                            match res {
                                Ok(items) => {
                                    let count = items.len();
                                    let newest_pending = if auto_download_newest && !cs2_active.load(Ordering::Relaxed) {
                                        items
                                            .iter()
                                            .find(|item| {
                                                let base = integrations::steam::replay_file_base(&item.replay_url)
                                                    .map(|b| format!("{b}.dem").to_lowercase())
                                                    .unwrap_or_default();
                                                !item.expired
                                                    && !item.replay_url.trim().is_empty()
                                                    && !existing_ids.contains(&item.id)
                                                    && (base.is_empty() || !existing_files.contains(&base))
                                            })
                                            .cloned()
                                    } else {
                                        None
                                    };
                                    let _ = ev_tx.send(WorkerEvent::SteamMatchesFetched {
                                        items,
                                        renewed_cookie,
                                    });
                                    if count > 0 {
                                        let _ = ev_tx.send(WorkerEvent::Notification {
                                            category: "steam".to_string(),
                                            message: format!("Steam GCPD: {count} maç güncellendi."),
                                        });
                                    }
                                    if let Some(pending) = newest_pending {
                                        download_and_analyze_steam_items(
                                            vec![pending],
                                            retention_limit,
                                            &ev_tx,
                                            &worker_active,
                                            &egui_ctx,
                                        );
                                    }
                                }
                                Err(e) => {
                                    let _ = ev_tx.send(WorkerEvent::Toast(format!(
                                        "Steam GCPD hatası: {e}"
                                    )));
                                }
                            }
                        } else if let Some(key) =
                            web_api_key.as_deref().filter(|s| !s.trim().is_empty())
                        {
                            let mut count = 0usize;
                            match integrations::steam::fetch_next_match_share_codes(
                                key,
                                steam_id_64.trim(),
                                auth_code.trim(),
                                known_share_code.trim(),
                                10,
                            ) {
                                Ok(codes) => count = codes.len(),
                                Err(e) => {
                                    let _ = ev_tx.send(WorkerEvent::Toast(format!(
                                        "Share Code hatası: {e}"
                                    )));
                                }
                            }
                            let _ = ev_tx.send(WorkerEvent::SteamSynced(count));
                        } else {
                            let _ = ev_tx.send(WorkerEvent::Toast(
                                "Maç Kütüphanesi'nden 'Steam QR ile Giriş Yap' butonuna tıklayın."
                                    .to_string(),
                            ));
                        }
                        egui_ctx.request_repaint();
                    }
                    WorkerCmd::DownloadSteamMatches {
                        items,
                        retention_limit,
                    } => {
                        download_and_analyze_steam_items(
                            items,
                            retention_limit,
                            &ev_tx,
                            &worker_active,
                            &egui_ctx,
                        );
                    }
                    WorkerCmd::SyncFaceit { api_key, nickname } => {
                        let Some(key) = api_key.as_deref().filter(|s| !s.trim().is_empty()) else {
                            let _ = ev_tx.send(WorkerEvent::Toast(
                                "FACEIT API Key girilmemiş (Ayarlar).".to_string(),
                            ));
                            egui_ctx.request_repaint();
                            continue;
                        };
                        let client = integrations::faceit::FaceitClient::new();
                        match client.sync_recent_matches(key.trim(), nickname.trim(), 10) {
                            Ok((_player, list)) => {
                                let n = list.len();
                                let _ = ev_tx.send(WorkerEvent::Notification {
                                    category: "faceit".to_string(),
                                    message: format!("FACEIT: {n} maç senkronize edildi."),
                                });
                                let _ = ev_tx.send(WorkerEvent::FaceitSynced(n));
                            }
                            Err(e) => {
                                let _ = ev_tx.send(WorkerEvent::Toast(format!(
                                    "FACEIT hatası: {e}"
                                )));
                            }
                        }
                        egui_ctx.request_repaint();
                    }
                    WorkerCmd::SendDiscordTest {
                        webhook_url,
                        sample_match,
                        sample_steam_id,
                    } => {
                        let res = if let Some(m) = sample_match {
                            let p = m
                                .players
                                .iter()
                                .find(|pl| {
                                    sample_steam_id
                                        .as_deref()
                                        .map(|s| pl.steam_id == s)
                                        .unwrap_or(false)
                                })
                                .or_else(|| m.players.first());
                            if let Some(player) = p {
                                match integrations::discord::render_match_scorecard_png(
                                    &m,
                                    &player.steam_id,
                                ) {
                                    Ok(png) => integrations::discord::post_webhook_with_png(
                                        &webhook_url,
                                        "TRACER v2.0 bağlantı testi başarılı.",
                                        &png,
                                        "tracer_test.png",
                                    ),
                                    Err(e) => Err(e),
                                }
                            } else {
                                Err("Test için oyuncu bulunamadı.".to_string())
                            }
                        } else {
                            let dummy = MatchRecord::default();
                            match integrations::discord::render_match_scorecard_png(&dummy, "") {
                                Ok(png) => integrations::discord::post_webhook_with_png(
                                    &webhook_url,
                                    "TRACER v2.0 bağlantı testi başarılı.",
                                    &png,
                                    "tracer_test.png",
                                ),
                                Err(e) => Err(e),
                            }
                        };
                        match res {
                            Ok(()) => {
                                let _ = ev_tx.send(WorkerEvent::Toast(
                                    "Discord test kartı gönderildi.".to_string(),
                                ));
                            }
                            Err(e) => {
                                let _ = ev_tx.send(WorkerEvent::Toast(format!(
                                    "Discord hatası: {e}"
                                )));
                            }
                        }
                        egui_ctx.request_repaint();
                    }
                    WorkerCmd::SendDiscordMatch {
                        webhook_url,
                        record,
                        steam_id,
                    } => {
                        let res = integrations::discord::post_match_report(
                            &webhook_url,
                            &record,
                            steam_id.as_deref().unwrap_or(""),
                        );
                        match res {
                            Ok(()) => {
                                let _ = ev_tx.send(WorkerEvent::Toast(
                                    "Maç kartı Discord'a gönderildi.".to_string(),
                                ));
                            }
                            Err(e) => {
                                let _ = ev_tx.send(WorkerEvent::Toast(format!(
                                    "Discord gönderim hatası: {e}"
                                )));
                            }
                        }
                        egui_ctx.request_repaint();
                    }
                }
            }
        });
}

// ---------------------------------------------------------------------------
// Steam Replay Download & Analyze Helper
// ---------------------------------------------------------------------------

fn download_and_analyze_steam_items(
    items: Vec<SteamMatchItem>,
    retention_limit: u32,
    ev_tx: &mpsc::Sender<WorkerEvent>,
    worker_active: &Arc<AtomicBool>,
    egui_ctx: &egui::Context,
) {
    let managed_dir = integrations::watcher::default_managed_demos_dir();
    if let Err(e) = std::fs::create_dir_all(&managed_dir) {
        let _ = ev_tx.send(WorkerEvent::Toast(format!("Demo klasörü oluşturulamadı: {e}")));
        return;
    }

    worker_active.store(true, Ordering::Relaxed);
    let cancel = AtomicBool::new(false);

    for item in items {
        let base = match integrations::steam::replay_file_base(&item.replay_url) {
            Ok(b) => b,
            Err(e) => {
                let _ = ev_tx.send(WorkerEvent::Toast(format!("Geçersiz replay URL: {e}")));
                continue;
            }
        };
        let dest = managed_dir.join(format!("{base}.dem"));

        let _ = ev_tx.send(WorkerEvent::SteamDownloadState(Some(item.id.clone())));
        let _ = ev_tx.send(WorkerEvent::ParseProgress {
            label: format!("{} ({}) indiriliyor…", item.map_name, item.score_text),
            progress: 0.05,
        });
        egui_ctx.request_repaint();

        let tx_dl = ev_tx.clone();
        let ctx_dl = egui_ctx.clone();
        let map_label = item.map_name.clone();
        let dl_result = integrations::steam::download_and_decompress_bz2(
            &item.replay_url,
            &dest,
            &cancel,
            |downloaded, total| {
                let frac = total
                    .filter(|&t| t > 0)
                    .map(|t| (downloaded as f32 / t as f32).clamp(0.0, 1.0) * 0.65)
                    .unwrap_or(0.25);
                let mb = downloaded as f32 / (1024.0 * 1024.0);
                let _ = tx_dl.send(WorkerEvent::ParseProgress {
                    label: format!("{map_label} indiriliyor ({mb:.1} MB)…"),
                    progress: frac,
                });
                ctx_dl.request_repaint();
            },
        );

        match dl_result {
            Ok(dem_path) => {
                let tx_p = ev_tx.clone();
                let ctx_p = egui_ctx.clone();
                let ml = item.map_name.clone();
                let progress_cb = move |p: f32, stage: &str| {
                    let _ = tx_p.send(WorkerEvent::ParseProgress {
                        label: format!("{ml}: {stage}"),
                        progress: 0.65 + p * 0.35,
                    });
                    ctx_p.request_repaint();
                };
                match demo::parse_demo_file(&dem_path, Some(&progress_cb)) {
                    Ok(mut record) => {
                        record.source = model::MatchSource::SteamGcpd;
                        if item.timestamp > 0 {
                            record.match_timestamp = item.timestamp;
                        }
                        let _ = ev_tx.send(WorkerEvent::DemoAnalyzed {
                            record: Box::new(record),
                        });
                    }
                    Err(e) => {
                        let _ = ev_tx.send(WorkerEvent::DemoFailed {
                            file_name: format!("{base}.dem"),
                            error: e,
                        });
                    }
                }
            }
            Err(e) => {
                let _ = ev_tx.send(WorkerEvent::Toast(format!("İndirme hatası: {e}")));
            }
        }
    }

    let _ = ev_tx.send(WorkerEvent::SteamDownloadState(None));
    let _ = integrations::watcher::enforce_retention(&managed_dir, retention_limit);
    worker_active.store(false, Ordering::Relaxed);
    crate::tray::trim_working_set();
    egui_ctx.request_repaint();
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn find_most_common_player(records: &[MatchRecord]) -> Option<String> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for r in records {
        for p in &r.players {
            if !p.steam_id.is_empty() && p.steam_id != "0" {
                *counts.entry(p.steam_id.clone()).or_insert(0) += 1;
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(sid, _)| sid)
}

fn format_gsi_status(st: &gsi::GsiInstallStatus) -> String {
    if st.installed {
        if let Some(ref p) = st.cfg_path {
            format!("Kurulu: {}", p.display())
        } else {
            "Kurulu".to_string()
        }
    } else {
        "CS2 GSI kurulu değil".to_string()
    }
}

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

#[cfg(windows)]
fn acquire_single_instance_mutex() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = "Global\\TRACER_V2_SINGLE_INSTANCE\0".encode_utf16().collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    unsafe { GetLastError() != ERROR_ALREADY_EXISTS }
}

#[cfg(not(windows))]
fn acquire_single_instance_mutex() -> bool {
    true
}

// ---------------------------------------------------------------------------
// Entry Point
// ---------------------------------------------------------------------------

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    // Fast CLI demo smoke test
    if args.get(1).map(|s| s.as_str()) == Some("--smoke-demo") {
        if let Some(path) = args.get(2) {
            let t0 = Instant::now();
            match demo::parse_demo_file(Path::new(path), None) {
                Ok(m) => {
                    println!(
                        "OK map={} score={}:{} rounds={} players={} kills={} duels={} util={} elapsed={:.2}s",
                        m.map_name,
                        m.ct_score,
                        m.t_score,
                        m.rounds.len(),
                        m.players.len(),
                        m.kills.len(),
                        m.duels.len(),
                        m.utility_events.len(),
                        t0.elapsed().as_secs_f32()
                    );
                }
                Err(e) => {
                    eprintln!("FAIL: {e}");
                    std::process::exit(1);
                }
            }
        }
        return Ok(());
    }

    let qa_dir = if args.get(1).map(|s| s.as_str()) == Some("--qa-capture") {
        args.get(2).map(PathBuf::from)
    } else {
        None
    };

    if qa_dir.is_none() && !acquire_single_instance_mutex() {
        return Ok(());
    }

    let db = if let Some(ref dir) = qa_dir {
        let _ = std::fs::create_dir_all(dir);
        let qa_db = dir.join("qa_tracer.db");
        let _ = std::fs::remove_file(&qa_db);
        Arc::new(db::Database::open(&qa_db).expect("QA SQLite DB"))
    } else {
        Arc::new(
            db::Database::open_default()
                .or_else(|_| db::Database::open_in_memory())
                .expect("SQLite DB"),
        )
    };

    let is_qa = qa_dir.is_some();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("TRACER v2.0 — CS2 Analiz & Kural Bazlı Koç")
        .with_inner_size([MAIN_WIN_W, MAIN_WIN_H])
        .with_min_inner_size([MIN_MAIN_W, MIN_MAIN_H])
        .with_maximized(!is_qa);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "TRACER",
        options,
        Box::new(move |cc| Ok(Box::new(TracerApp::new(cc, Arc::clone(&db), qa_dir.clone())))),
    )
}
