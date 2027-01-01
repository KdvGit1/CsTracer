use crate::model::{
    AppSettings, MatchListEntry, MatchRecord, MatchSource, NotificationItem, PlayerMatchStats,
    ProgressSnapshot, RuleState, Severity, SquadReport, SteamMatchItem,
};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const SETTINGS_KEY_APP: &str = "app_settings";

pub const SECRET_KEY_FACEIT_API: &str = "dpapi_faceit_key";
pub const SECRET_KEY_FACEIT_DOWNLOAD: &str = "dpapi_faceit_download_token";
pub const SECRET_KEY_STEAM_COOKIE: &str = "dpapi_steam_cookie";
pub const SECRET_KEY_STEAM_REFRESH_TOKEN: &str = "dpapi_steam_refresh_token";
pub const SECRET_KEY_STEAM_ACCOUNT: &str = "steam_account_name";
pub const SECRET_KEY_STEAM_WEB_API: &str = "dpapi_steam_web_api_key";

pub type DbResult<T> = Result<T, DbError>;

#[derive(Debug)]
pub enum DbError {
    Sqlite(rusqlite::Error),
    Json(serde_json::Error),
    Io(std::io::Error),
    Lock(String),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Sqlite(e) => write!(f, "Veritabanı hatası: {e}"),
            DbError::Json(e) => write!(f, "Veri serileştirme hatası: {e}"),
            DbError::Io(e) => write!(f, "G/Ç hatası: {e}"),
            DbError::Lock(msg) => write!(f, "Veritabanı kilidi alınamadı: {msg}"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(value: rusqlite::Error) -> Self {
        DbError::Sqlite(value)
    }
}

impl From<serde_json::Error> for DbError {
    fn from(value: serde_json::Error) -> Self {
        DbError::Json(value)
    }
}

impl From<std::io::Error> for DbError {
    fn from(value: std::io::Error) -> Self {
        DbError::Io(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoachingHistoryEntry {
    pub id: i64,
    pub rule_id: String,
    pub steam_id: String,
    pub match_id: String,
    pub match_timestamp: i64,
    pub severity: Severity,
    pub metric_value: f32,
    pub state: RuleState,
    pub drill_variant: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StratFeedbackEntry {
    pub id: i64,
    pub squad_id: String,
    pub strat_id: String,
    pub round_num: u16,
    pub worked: bool,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSnapshot {
    #[serde(flatten)]
    snapshot: ProgressSnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    _kills: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    _deaths: Option<u16>,
}

pub struct Database {
    path: PathBuf,
    is_memory: bool,
    conn: Mutex<Connection>,
}

pub fn default_db_path() -> PathBuf {
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let mut p = PathBuf::from(local_app_data);
        p.push("TRACER");
        p.push("tracer.db");
        return p;
    }
    if let Some(dirs) = directories::BaseDirs::new() {
        let mut p = dirs.data_local_dir().to_path_buf();
        p.push("TRACER");
        p.push("tracer.db");
        return p;
    }
    PathBuf::from("TRACER").join("tracer.db")
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn build_progress_snapshot(
    record: &MatchRecord,
    player: &PlayerMatchStats,
) -> ProgressSnapshot {
    ProgressSnapshot {
        match_id: record.id.clone(),
        steam_id: player.steam_id.clone(),
        map_name: record.map_name.clone(),
        match_timestamp: record.match_timestamp,
        won: record.player_win_status(&player.steam_id),
        rating_2_1: player.rating_2_1,
        kast_pct: player.kast_pct,
        adr: player.adr,
        kd_ratio: player.kd_ratio(),
        hs_pct: player.hs_pct,
        counter_strafe_pct: player.aim.counter_strafe_pct,
        median_ttd_ms: player.aim.median_ttd_ms,
        head_error_deg: player.aim.head_error_deg,
        trade_kill_pct: player.trade_kill_pct,
        untraded_solo_pct: player.untraded_solo_pct,
        opening_win_pct: player.opening_win_pct,
        util_dmg_per_round: player.utility.utility_damage_per_round,
        enemy_blind_per_flash: player.utility.enemy_blind_per_flash,
        unused_util_on_death: player.utility.unused_util_value_on_death_avg,
        early_spray_acc_pct: player.aim.early_spray_acc_pct,
        late_spray_acc_pct: player.aim.late_spray_acc_pct,
        ct_rating: player.ct_side.rating,
        t_rating: player.t_side.rating,
        role: player.role,
    }
}

fn source_to_str(source: MatchSource) -> &'static str {
    match source {
        MatchSource::LocalDemo => "LocalDemo",
        MatchSource::SteamGcpd => "SteamGcpd",
        MatchSource::Faceit => "Faceit",
    }
}

fn str_to_source(s: &str) -> MatchSource {
    match s {
        "SteamGcpd" => MatchSource::SteamGcpd,
        "Faceit" => MatchSource::Faceit,
        _ => MatchSource::LocalDemo,
    }
}

fn severity_to_i32(sev: Severity) -> i32 {
    match sev {
        Severity::Info => 0,
        Severity::Medium => 1,
        Severity::High => 2,
        Severity::Critical => 3,
    }
}

fn i32_to_severity(v: i32) -> Severity {
    match v {
        0 => Severity::Info,
        2 => Severity::High,
        3 => Severity::Critical,
        _ => Severity::Medium,
    }
}

fn state_to_str(state: RuleState) -> &'static str {
    match state {
        RuleState::New => "New",
        RuleState::Improving => "Improving",
        RuleState::Chronic => "Chronic",
        RuleState::Escalated => "Escalated",
        RuleState::Resolved => "Resolved",
        RuleState::Cooldown => "Cooldown",
    }
}

fn str_to_state(s: &str) -> RuleState {
    match s {
        "Improving" => RuleState::Improving,
        "Chronic" => RuleState::Chronic,
        "Escalated" => RuleState::Escalated,
        "Resolved" => RuleState::Resolved,
        "Cooldown" => RuleState::Cooldown,
        _ => RuleState::New,
    }
}

fn compress_json<T: Serialize>(value: &T) -> DbResult<Vec<u8>> {
    let raw = serde_json::to_vec(value)?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw)?;
    Ok(encoder.finish()?)
}

fn decompress_json<T: for<'de> Deserialize<'de>>(blob: &[u8]) -> DbResult<T> {
    let mut decoder = ZlibDecoder::new(blob);
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw)?;
    Ok(serde_json::from_slice(&raw)?)
}

impl Database {
    pub fn open_default() -> DbResult<Self> {
        Self::open(default_db_path())
    }

    pub fn open_in_memory() -> DbResult<Self> {
        Self::open(":memory:")
    }

    pub fn open<P: AsRef<Path>>(path: P) -> DbResult<Self> {
        let path_ref = path.as_ref();
        let is_memory = path_ref.to_str() == Some(":memory:");
        let conn = if is_memory {
            Connection::open_in_memory()?
        } else {
            if let Some(parent) = path_ref.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            Connection::open(path_ref)?
        };

        conn.execute_batch(
            "
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA cache_size=-4000;
            PRAGMA foreign_keys=ON;
            PRAGMA busy_timeout=5000;
            ",
        )?;

        Self::init_schema(&conn)?;

        Ok(Self {
            path: path_ref.to_path_buf(),
            is_memory,
            conn: Mutex::new(conn),
        })
    }

    fn init_schema(conn: &Connection) -> DbResult<()> {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS matches (
                id TEXT PRIMARY KEY,
                file_name TEXT NOT NULL,
                file_path TEXT NOT NULL,
                source TEXT NOT NULL,
                map_name TEXT NOT NULL,
                match_timestamp INTEGER NOT NULL,
                ct_score INTEGER NOT NULL,
                t_score INTEGER NOT NULL,
                player_count INTEGER NOT NULL,
                payload_zlib BLOB NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_matches_ts
                ON matches(match_timestamp DESC);

            CREATE TABLE IF NOT EXISTS player_snapshots (
                match_id TEXT NOT NULL,
                steam_id TEXT NOT NULL,
                map_name TEXT NOT NULL,
                match_timestamp INTEGER NOT NULL,
                won INTEGER,
                payload_json TEXT NOT NULL,
                PRIMARY KEY (match_id, steam_id)
            );
            CREATE INDEX IF NOT EXISTS idx_snapshots_steam_ts
                ON player_snapshots(steam_id, match_timestamp DESC);

            CREATE TABLE IF NOT EXISTS coaching_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                rule_id TEXT NOT NULL,
                steam_id TEXT NOT NULL,
                match_id TEXT NOT NULL,
                match_timestamp INTEGER NOT NULL,
                severity INTEGER NOT NULL,
                metric_value REAL NOT NULL,
                state TEXT NOT NULL,
                drill_variant INTEGER NOT NULL,
                UNIQUE(rule_id, steam_id, match_id)
            );
            CREATE INDEX IF NOT EXISTS idx_coaching_history_lookup
                ON coaching_history(steam_id, rule_id, match_timestamp DESC);

            CREATE TABLE IF NOT EXISTS squads (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                map_name TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS notifications (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp INTEGER NOT NULL,
                category TEXT NOT NULL,
                message TEXT NOT NULL,
                read INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_notifications_ts
                ON notifications(timestamp DESC, id DESC);

            CREATE TABLE IF NOT EXISTS strat_feedback (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                squad_id TEXT NOT NULL,
                strat_id TEXT NOT NULL,
                round_num INTEGER NOT NULL,
                worked INTEGER NOT NULL,
                timestamp INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_strat_feedback_squad
                ON strat_feedback(squad_id, timestamp DESC, id DESC);

            CREATE TABLE IF NOT EXISTS steam_scanned_matches (
                id TEXT PRIMARY KEY,
                payload_json TEXT NOT NULL,
                match_timestamp INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_steam_scanned_matches_ts
                ON steam_scanned_matches(match_timestamp DESC, id DESC);
            ",
        )?;
        Ok(())
    }

    fn lock_conn(&self) -> DbResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| DbError::Lock(e.to_string()))
    }

    pub fn db_path(&self) -> &Path {
        &self.path
    }

    pub fn db_size_bytes(&self) -> DbResult<u64> {
        if self.is_memory {
            let conn = self.lock_conn()?;
            let page_count: i64 = conn.query_row("PRAGMA page_count;", [], |r| r.get(0))?;
            let page_size: i64 = conn.query_row("PRAGMA page_size;", [], |r| r.get(0))?;
            return Ok((page_count.max(0) as u64) * (page_size.max(0) as u64));
        }

        let main_size = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let wal_path = PathBuf::from(format!("{}-wal", self.path.display()));
        let wal_size = std::fs::metadata(wal_path).map(|m| m.len()).unwrap_or(0);
        Ok(main_size + wal_size)
    }

    pub fn load_settings(&self) -> DbResult<AppSettings> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![SETTINGS_KEY_APP],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(serde_json::from_str(&json)?),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> DbResult<()> {
        let json = serde_json::to_string(settings)?;
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SETTINGS_KEY_APP, json],
        )?;
        Ok(())
    }

    pub fn get_secret(&self, key: &str) -> DbResult<Option<String>> {
        let conn = self.lock_conn()?;
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_secret(&self, key: &str, value: &str) -> DbResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_secret(&self, key: &str) -> DbResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn save_match(&self, record: &MatchRecord) -> DbResult<()> {
        let payload_zlib = compress_json(record)?;
        let source_str = source_to_str(record.source);
        let player_count = record.players.len() as i64;

        let mut snapshots_data: Vec<(String, Option<i32>, String)> =
            Vec::with_capacity(record.players.len());
        for player in &record.players {
            if player.steam_id.trim().is_empty() {
                continue;
            }
            let snap = build_progress_snapshot(record, player);
            let won_int: Option<i32> = snap.won.map(|w| if w { 1 } else { 0 });
            let stored = StoredSnapshot {
                snapshot: snap,
                _kills: Some(player.kills),
                _deaths: Some(player.deaths),
            };
            let payload_json = serde_json::to_string(&stored)?;
            snapshots_data.push((player.steam_id.clone(), won_int, payload_json));
        }

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT INTO matches (
                id, file_name, file_path, source, map_name, match_timestamp,
                ct_score, t_score, player_count, payload_zlib
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                file_name = excluded.file_name,
                file_path = excluded.file_path,
                source = excluded.source,
                map_name = excluded.map_name,
                match_timestamp = excluded.match_timestamp,
                ct_score = excluded.ct_score,
                t_score = excluded.t_score,
                player_count = excluded.player_count,
                payload_zlib = excluded.payload_zlib",
            params![
                record.id,
                record.file_name,
                record.file_path,
                source_str,
                record.map_name,
                record.match_timestamp,
                record.ct_score as i64,
                record.t_score as i64,
                player_count,
                payload_zlib
            ],
        )?;

        tx.execute(
            "DELETE FROM player_snapshots WHERE match_id = ?1",
            params![record.id],
        )?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO player_snapshots (
                    match_id, steam_id, map_name, match_timestamp, won, payload_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for (steam_id, won_int, payload_json) in snapshots_data {
                stmt.execute(params![
                    record.id,
                    steam_id,
                    record.map_name,
                    record.match_timestamp,
                    won_int,
                    payload_json
                ])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn list_matches(&self, steam_id: Option<&str>) -> DbResult<Vec<MatchListEntry>> {
        let conn = self.lock_conn()?;
        let filter_sid = steam_id.map(str::trim).filter(|s| !s.is_empty());

        let mut out = Vec::new();
        if let Some(sid) = filter_sid {
            let mut stmt = conn.prepare(
                "SELECT m.id, m.file_name, m.file_path, m.source, m.map_name,
                        m.match_timestamp, m.ct_score, m.t_score, m.player_count,
                        ps.payload_json
                 FROM matches m
                 LEFT JOIN player_snapshots ps
                   ON ps.match_id = m.id AND ps.steam_id = ?1
                 ORDER BY m.match_timestamp DESC, m.id DESC",
            )?;
            let mut rows = stmt.query(params![sid])?;
            while let Some(row) = rows.next()? {
                let source_str: String = row.get(3)?;
                let snap_json: Option<String> = row.get(9)?;
                let parsed_snap = snap_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<StoredSnapshot>(s).ok());
                out.push(MatchListEntry {
                    id: row.get(0)?,
                    file_name: row.get(1)?,
                    file_path: row.get(2)?,
                    source: str_to_source(&source_str),
                    map_name: row.get(4)?,
                    match_timestamp: row.get(5)?,
                    ct_score: row.get::<_, i64>(6)?.max(0) as u16,
                    t_score: row.get::<_, i64>(7)?.max(0) as u16,
                    player_count: row.get::<_, i64>(8)?.max(0) as usize,
                    my_rating: parsed_snap.as_ref().map(|s| s.snapshot.rating_2_1),
                    my_kills: parsed_snap.as_ref().and_then(|s| s._kills),
                    my_deaths: parsed_snap.as_ref().and_then(|s| s._deaths),
                    my_adr: parsed_snap.as_ref().map(|s| s.snapshot.adr),
                    my_won: parsed_snap.and_then(|s| s.snapshot.won),
                });
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, file_name, file_path, source, map_name,
                        match_timestamp, ct_score, t_score, player_count
                 FROM matches
                 ORDER BY match_timestamp DESC, id DESC",
            )?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let source_str: String = row.get(3)?;
                out.push(MatchListEntry {
                    id: row.get(0)?,
                    file_name: row.get(1)?,
                    file_path: row.get(2)?,
                    source: str_to_source(&source_str),
                    map_name: row.get(4)?,
                    match_timestamp: row.get(5)?,
                    ct_score: row.get::<_, i64>(6)?.max(0) as u16,
                    t_score: row.get::<_, i64>(7)?.max(0) as u16,
                    player_count: row.get::<_, i64>(8)?.max(0) as usize,
                    my_rating: None,
                    my_kills: None,
                    my_deaths: None,
                    my_adr: None,
                    my_won: None,
                });
            }
        }

        Ok(out)
    }

    pub fn load_match(&self, match_id: &str) -> DbResult<Option<MatchRecord>> {
        let conn = self.lock_conn()?;
        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT payload_zlib FROM matches WHERE id = ?1",
                params![match_id],
                |row| row.get(0),
            )
            .optional()?;
        match blob {
            Some(bytes) => Ok(Some(decompress_json(&bytes)?)),
            None => Ok(None),
        }
    }

    pub fn delete_match(&self, match_id: &str) -> DbResult<bool> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM player_snapshots WHERE match_id = ?1",
            params![match_id],
        )?;
        tx.execute(
            "DELETE FROM coaching_history WHERE match_id = ?1",
            params![match_id],
        )?;
        let affected = tx.execute("DELETE FROM matches WHERE id = ?1", params![match_id])?;
        tx.commit()?;
        Ok(affected > 0)
    }

    pub fn load_snapshots(
        &self,
        steam_id: &str,
        limit: usize,
    ) -> DbResult<Vec<ProgressSnapshot>> {
        let conn = self.lock_conn()?;
        let effective_limit = limit.max(1) as i64;
        let mut stmt = conn.prepare(
            "SELECT payload_json
             FROM player_snapshots
             WHERE steam_id = ?1
             ORDER BY match_timestamp DESC, match_id DESC
             LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![steam_id, effective_limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let json: String = row.get(0)?;
            let snap: ProgressSnapshot = serde_json::from_str(&json)?;
            out.push(snap);
        }
        Ok(out)
    }

    pub fn save_coaching_entries(&self, entries: &[CoachingHistoryEntry]) -> DbResult<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO coaching_history (
                    rule_id, steam_id, match_id, match_timestamp,
                    severity, metric_value, state, drill_variant
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(rule_id, steam_id, match_id) DO UPDATE SET
                    match_timestamp = excluded.match_timestamp,
                    severity = excluded.severity,
                    metric_value = excluded.metric_value,
                    state = excluded.state,
                    drill_variant = excluded.drill_variant",
            )?;
            for entry in entries {
                stmt.execute(params![
                    entry.rule_id,
                    entry.steam_id,
                    entry.match_id,
                    entry.match_timestamp,
                    severity_to_i32(entry.severity),
                    entry.metric_value as f64,
                    state_to_str(entry.state),
                    entry.drill_variant as i64
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_rule_history(
        &self,
        steam_id: &str,
        rule_id: Option<&str>,
        limit: usize,
    ) -> DbResult<Vec<CoachingHistoryEntry>> {
        let conn = self.lock_conn()?;
        let effective_limit = limit.max(1) as i64;
        let mut out = Vec::new();

        if let Some(rid) = rule_id {
            let mut stmt = conn.prepare(
                "SELECT id, rule_id, steam_id, match_id, match_timestamp,
                        severity, metric_value, state, drill_variant
                 FROM coaching_history
                 WHERE steam_id = ?1 AND rule_id = ?2
                 ORDER BY match_timestamp DESC, id DESC
                 LIMIT ?3",
            )?;
            let mut rows = stmt.query(params![steam_id, rid, effective_limit])?;
            while let Some(row) = rows.next()? {
                out.push(Self::row_to_coaching_entry(row)?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, rule_id, steam_id, match_id, match_timestamp,
                        severity, metric_value, state, drill_variant
                 FROM coaching_history
                 WHERE steam_id = ?1
                 ORDER BY match_timestamp DESC, id DESC
                 LIMIT ?2",
            )?;
            let mut rows = stmt.query(params![steam_id, effective_limit])?;
            while let Some(row) = rows.next()? {
                out.push(Self::row_to_coaching_entry(row)?);
            }
        }

        Ok(out)
    }

    fn row_to_coaching_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<CoachingHistoryEntry> {
        let sev_int: i32 = row.get(5)?;
        let val_f64: f64 = row.get(6)?;
        let state_str: String = row.get(7)?;
        let variant_i64: i64 = row.get(8)?;
        Ok(CoachingHistoryEntry {
            id: row.get(0)?,
            rule_id: row.get(1)?,
            steam_id: row.get(2)?,
            match_id: row.get(3)?,
            match_timestamp: row.get(4)?,
            severity: i32_to_severity(sev_int),
            metric_value: val_f64 as f32,
            state: str_to_state(&state_str),
            drill_variant: variant_i64.clamp(0, 255) as u8,
        })
    }

    pub fn save_squad(&self, report: &SquadReport) -> DbResult<()> {
        let payload_json = serde_json::to_string(report)?;
        let now = unix_now();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO squads (id, name, map_name, payload_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                map_name = excluded.map_name,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![report.id, report.name, report.map_name, payload_json, now],
        )?;
        Ok(())
    }

    pub fn load_squad(&self, squad_id: &str) -> DbResult<Option<SquadReport>> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM squads WHERE id = ?1",
                params![squad_id],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    pub fn list_squads(&self) -> DbResult<Vec<SquadReport>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT payload_json FROM squads ORDER BY updated_at DESC, name ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let json: String = row.get(0)?;
            out.push(serde_json::from_str(&json)?);
        }
        Ok(out)
    }

    pub fn delete_squad(&self, squad_id: &str) -> DbResult<bool> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM strat_feedback WHERE squad_id = ?1",
            params![squad_id],
        )?;
        let affected = tx.execute("DELETE FROM squads WHERE id = ?1", params![squad_id])?;
        tx.commit()?;
        Ok(affected > 0)
    }

    pub fn record_strat_feedback(
        &self,
        squad_id: &str,
        strat_id: &str,
        round_num: u16,
        worked: bool,
    ) -> DbResult<i64> {
        let now = unix_now();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO strat_feedback (squad_id, strat_id, round_num, worked, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                squad_id,
                strat_id,
                round_num as i64,
                if worked { 1 } else { 0 },
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_strat_feedback(&self, squad_id: &str) -> DbResult<Vec<StratFeedbackEntry>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, squad_id, strat_id, round_num, worked, timestamp
             FROM strat_feedback
             WHERE squad_id = ?1
             ORDER BY timestamp DESC, id DESC",
        )?;
        let mut rows = stmt.query(params![squad_id])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let worked_int: i64 = row.get(4)?;
            out.push(StratFeedbackEntry {
                id: row.get(0)?,
                squad_id: row.get(1)?,
                strat_id: row.get(2)?,
                round_num: row.get::<_, i64>(3)?.max(0) as u16,
                worked: worked_int != 0,
                timestamp: row.get(5)?,
            });
        }
        Ok(out)
    }

    pub fn add_notification(&self, category: &str, message: &str) -> DbResult<i64> {
        let now = unix_now();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO notifications (timestamp, category, message, read)
             VALUES (?1, ?2, ?3, 0)",
            params![now, category, message],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_notifications(&self, limit: usize) -> DbResult<Vec<NotificationItem>> {
        let conn = self.lock_conn()?;
        let effective_limit = limit.max(1) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, timestamp, category, message, read
             FROM notifications
             ORDER BY timestamp DESC, id DESC
             LIMIT ?1",
        )?;
        let mut rows = stmt.query(params![effective_limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let read_int: i64 = row.get(4)?;
            out.push(NotificationItem {
                id: row.get(0)?,
                timestamp: row.get(1)?,
                category: row.get(2)?,
                message: row.get(3)?,
                read: read_int != 0,
            });
        }
        Ok(out)
    }

    pub fn mark_all_notifications_read(&self) -> DbResult<usize> {
        let conn = self.lock_conn()?;
        let updated = conn.execute("UPDATE notifications SET read = 1 WHERE read = 0", [])?;
        Ok(updated)
    }

    pub fn save_steam_matches(&self, items: &[SteamMatchItem]) -> DbResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let mut serialized: Vec<(&str, String, i64)> = Vec::with_capacity(items.len());
        for item in items {
            let payload_json = serde_json::to_string(item)?;
            serialized.push((item.id.as_str(), payload_json, item.timestamp));
        }

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO steam_scanned_matches (id, payload_json, match_timestamp)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET
                    payload_json = excluded.payload_json,
                    match_timestamp = excluded.match_timestamp",
            )?;
            for (id, payload_json, ts) in serialized {
                stmt.execute(params![id, payload_json, ts])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_steam_matches(&self) -> DbResult<Vec<SteamMatchItem>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT payload_json
             FROM steam_scanned_matches
             ORDER BY match_timestamp DESC, id DESC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let json: String = row.get(0)?;
            out.push(serde_json::from_str(&json)?);
        }
        Ok(out)
    }

    pub fn clear_steam_matches(&self) -> DbResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM steam_scanned_matches", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AimMechanics, EconomyStats, HitboxBreakdown, SideSplit, TeamSide, UtilityStats};

    fn sample_match(id: &str, ts: i64, steam_id: &str, rating: f32) -> MatchRecord {
        let p = PlayerMatchStats {
            steam_id: steam_id.to_string(),
            name: "OyuncuBir".to_string(),
            start_team: TeamSide::CT,
            rounds_played: 24,
            kills: 21,
            deaths: 15,
            assists: 4,
            adr: 86.5,
            kast_pct: 75.0,
            rating_2_1: rating,
            hs_pct: 52.0,
            aim: AimMechanics {
                counter_strafe_pct: 81.0,
                median_ttd_ms: 340.0,
                ..Default::default()
            },
            hitbox: HitboxBreakdown::default(),
            utility: UtilityStats::default(),
            economy: EconomyStats::default(),
            ct_side: SideSplit {
                side: TeamSide::CT,
                rating: rating + 0.08,
                ..Default::default()
            },
            t_side: SideSplit {
                side: TeamSide::T,
                rating: rating - 0.08,
                ..Default::default()
            },
            ..Default::default()
        };

        MatchRecord {
            id: id.to_string(),
            file_path: format!("C:/demos/{id}.dem"),
            file_name: format!("{id}.dem"),
            source: MatchSource::LocalDemo,
            map_name: "de_mirage".to_string(),
            match_timestamp: ts,
            duration_secs: 2100.0,
            tick_rate: 64.0,
            ct_score: 13,
            t_score: 11,
            analysis_version: crate::model::ANALYSIS_VERSION.to_string(),
            players: vec![p],
            ..Default::default()
        }
    }

    #[test]
    fn sqlite_compressed_match_and_crud_roundtrip() {
        let db = Database::open_in_memory().expect("in-memory db");

        // Settings & DPAPI secret roundtrip
        let mut settings = db.load_settings().expect("default settings");
        settings.player_steam_id = "76561198000000001".to_string();
        settings.player_name = "Kaptan".to_string();
        db.save_settings(&settings).expect("save settings");
        let loaded_settings = db.load_settings().expect("load settings");
        assert_eq!(loaded_settings.player_steam_id, "76561198000000001");
        assert_eq!(loaded_settings.player_name, "Kaptan");

        db.set_secret(SECRET_KEY_FACEIT_API, "dpapi_blob_xyz")
            .expect("set secret");
        assert_eq!(
            db.get_secret(SECRET_KEY_FACEIT_API).expect("get secret"),
            Some("dpapi_blob_xyz".to_string())
        );

        // Compressed match save & load
        let m1 = sample_match("m_01", 1_700_000_000, "76561198000000001", 1.18);
        db.save_match(&m1).expect("save match");
        let loaded = db
            .load_match("m_01")
            .expect("load match")
            .expect("match exists");
        assert_eq!(loaded.id, "m_01");
        assert_eq!(loaded.map_name, "de_mirage");
        assert_eq!(loaded.players.len(), 1);
        assert!((loaded.players[0].rating_2_1 - 1.18).abs() < 1e-4);

        let list = db
            .list_matches(Some("76561198000000001"))
            .expect("list matches");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].my_kills, Some(21));
        assert_eq!(list[0].my_deaths, Some(15));
        assert_eq!(list[0].my_won, Some(true));

        let snaps = db
            .load_snapshots("76561198000000001", 10)
            .expect("load snapshots");
        assert_eq!(snaps.len(), 1);
        assert!((snaps[0].rating_2_1 - 1.18).abs() < 1e-4);

        // Coaching history
        let entry = CoachingHistoryEntry {
            id: 0,
            rule_id: "aim.counter_strafe_rifle".to_string(),
            steam_id: "76561198000000001".to_string(),
            match_id: "m_01".to_string(),
            match_timestamp: 1_700_000_000,
            severity: Severity::High,
            metric_value: 71.2,
            state: RuleState::New,
            drill_variant: 0,
        };
        db.save_coaching_entries(&[entry]).expect("save coaching");
        let hist = db
            .load_rule_history("76561198000000001", Some("aim.counter_strafe_rifle"), 10)
            .expect("load coaching");
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].state, RuleState::New);

        // Squad & Strat feedback
        let squad = SquadReport {
            id: "sq_1".to_string(),
            name: "Mirage Beşlisi".to_string(),
            map_name: "mirage".to_string(),
            ..Default::default()
        };
        db.save_squad(&squad).expect("save squad");
        assert_eq!(db.list_squads().expect("list squads").len(), 1);
        db.record_strat_feedback("sq_1", "a_exec", 5, true)
            .expect("feedback");
        let fb = db.list_strat_feedback("sq_1").expect("list feedback");
        assert_eq!(fb.len(), 1);
        assert!(fb[0].worked);

        // Notifications
        db.add_notification("analiz", "Mirage maçı analiz edildi.")
            .expect("add notif");
        assert_eq!(db.list_notifications(10).expect("list notifs").len(), 1);
        assert_eq!(
            db.mark_all_notifications_read().expect("mark read"),
            1
        );
        assert!(db.list_notifications(10).expect("list notifs")[0].read);

        // Delete match cascades snapshot + coaching history
        assert!(db.delete_match("m_01").expect("delete match"));
        assert!(db.load_match("m_01").expect("load deleted").is_none());
        assert!(db
            .load_snapshots("76561198000000001", 10)
            .expect("snaps empty")
            .is_empty());
        assert!(db
            .db_size_bytes()
            .expect("db size")
            > 0);
    }

    #[test]
    fn disk_wal_persistence_and_zlib_compression_efficiency() {
        let mut temp_path = std::env::temp_dir();
        let unique = format!(
            "tracer_test_{}_{}.db",
            std::process::id(),
            unix_now()
        );
        temp_path.push(unique);
        let wal_path = PathBuf::from(format!("{}-wal", temp_path.display()));
        let shm_path = PathBuf::from(format!("{}-shm", temp_path.display()));

        {
            let db = Database::open(&temp_path).expect("open disk db");
            for i in 0..10 {
                let mut m = sample_match(
                    &format!("disk_m_{i}"),
                    1_700_000_000 + i * 3600,
                    "76561198000000001",
                    1.05 + (i as f32 * 0.02),
                );
                for r in 1..=24u8 {
                    m.rounds.push(crate::model::RoundSummary {
                        round: r,
                        winner: if r % 2 == 0 { TeamSide::CT } else { TeamSide::T },
                        swapped_sides: r > 12,
                        win_reason: "elimination".to_string(),
                        ..Default::default()
                    });
                }
                db.save_match(&m).expect("save disk match");
            }
            assert_eq!(db.db_path(), temp_path.as_path());
            let sz = db.db_size_bytes().expect("size");
            assert!(sz > 0 && sz < 512 * 1024, "unexpected size: {sz}");

            db.set_secret(SECRET_KEY_STEAM_COOKIE, "sec_val").expect("set");
            db.delete_secret(SECRET_KEY_STEAM_COOKIE).expect("del");
            assert!(db.get_secret(SECRET_KEY_STEAM_COOKIE).expect("get").is_none());
        }

        // Reopen from disk and verify data survived
        {
            let db = Database::open(&temp_path).expect("reopen disk db");
            let list = db.list_matches(None).expect("list without steam_id");
            assert_eq!(list.len(), 10);
            assert!(list[0].my_rating.is_none());
            let loaded = db
                .load_match("disk_m_9")
                .expect("load")
                .expect("exists");
            assert_eq!(loaded.rounds.len(), 24);
        }

        let _ = std::fs::remove_file(&temp_path);
        let _ = std::fs::remove_file(&wal_path);
        let _ = std::fs::remove_file(&shm_path);
    }

    #[test]
    fn steam_scanned_matches_sqlite_roundtrip() {
        let db = Database::open_in_memory().expect("in-memory db");
        assert!(db.load_steam_matches().expect("empty load").is_empty());

        let m_old = SteamMatchItem {
            id: "match_old".to_string(),
            replay_url: "http://replay273.valve.net/730/old.dem.bz2".to_string(),
            map_name: "de_inferno".to_string(),
            mode: "Rekabetçi".to_string(),
            date_text: "2026-08-23 20:11:09 GMT".to_string(),
            timestamp: 1_787_515_869,
            score_text: "13 - 7".to_string(),
            my_kda: "20/13/10".to_string(),
            analyzed: false,
            downloading: false,
            expired: false,
        };
        let m_new = SteamMatchItem {
            id: "match_new".to_string(),
            replay_url: "http://replay274.valve.net/730/new.dem.bz2".to_string(),
            map_name: "de_mirage".to_string(),
            mode: "Premier".to_string(),
            date_text: "2026-12-27 19:30:12 GMT".to_string(),
            timestamp: 1_798_399_812,
            score_text: "13 - 11".to_string(),
            my_kda: "25/15/4".to_string(),
            analyzed: false,
            downloading: false,
            expired: false,
        };

        db.save_steam_matches(&[m_old.clone(), m_new.clone()])
            .expect("save steam matches");
        let loaded = db.load_steam_matches().expect("load steam matches");
        assert_eq!(loaded.len(), 2);
        // Ordered newest-first
        assert_eq!(loaded[0].id, "match_new");
        assert_eq!(loaded[1].id, "match_old");
        assert_eq!(loaded[0].my_kda, "25/15/4");

        // Upsert updates existing row without duplicating
        let mut m_old_updated = m_old;
        m_old_updated.analyzed = true;
        db.save_steam_matches(&[m_old_updated])
            .expect("upsert steam match");
        let loaded2 = db.load_steam_matches().expect("reload steam matches");
        assert_eq!(loaded2.len(), 2);
        assert!(loaded2[1].analyzed);

        db.clear_steam_matches().expect("clear steam matches");
        assert!(db.load_steam_matches().expect("after clear").is_empty());
    }
}
