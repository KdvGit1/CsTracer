use crate::integrations::watcher::DEMO_MAGIC;
use crate::model::SteamMatchItem;
use bzip2_rs::DecoderReader;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;

const MAX_REDIRECTS: usize = 5;
const MAX_DOWNLOAD_RETRIES: usize = 3;
const MAX_DECOMPRESSED_BYTES: u64 = 800 * 1024 * 1024;
const MAX_GCPD_BODY_BYTES: u64 = 16 * 1024 * 1024;
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

pub const GCPD_TABS: &[(&str, &str)] = &[
    ("matchhistorycompetitivepermap", "Ranked Rekabetçi"),
    ("matchhistorypremier", "Premier"),
    ("matchhistorycompetitive", "Rekabetçi"),
    ("matchhistorywingman", "Yoldaş"),
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GcpdPlayerRow {
    pub steam_id: String,
    pub name: String,
    pub team_num: u8,
    pub ping: u32,
    pub kills: u16,
    pub assists: u16,
    pub deaths: u16,
    pub mvps: u8,
    pub hs_pct: u8,
    pub score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GcpdMatchEntry {
    pub match_id: String,
    pub map_name: String,
    pub mode: String,
    pub timestamp: i64,
    pub raw_date: String,
    pub duration: String,
    pub wait_time: String,
    pub replay_url: String,
    pub file_name: String,
    pub team1_score: u16,
    pub team2_score: u16,
    pub players: Vec<GcpdPlayerRow>,
}

/// Validates Valve CS2 replay URLs strictly matching:
/// `^https?://replay\d+\.valve\.net/730/[a-z0-9._-]+\.dem\.bz2$`
pub fn is_allowed_replay_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let rest = if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else {
        return false;
    };

    if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
        return false;
    }

    let Some((authority, path)) = rest.split_once('/') else {
        return false;
    };
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return false;
    }

    let host = authority.to_ascii_lowercase();
    let Some(middle) = host.strip_prefix("replay").and_then(|s| s.strip_suffix(".valve.net")) else {
        return false;
    };
    if middle.is_empty() || !middle.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }

    let Some(file_part) = path.strip_prefix("730/") else {
        return false;
    };
    is_safe_dem_bz2_filename(file_part)
}

fn is_safe_dem_bz2_filename(file_part: &str) -> bool {
    if file_part.is_empty()
        || file_part.contains('/')
        || file_part.contains("..")
        || file_part.starts_with('.')
    {
        return false;
    }
    let lower = file_part.to_ascii_lowercase();
    if !lower.ends_with(".dem.bz2") {
        return false;
    }
    let stem = &lower[..lower.len() - ".dem.bz2".len()];
    !stem.is_empty()
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn is_allowed_redirect_target(raw: &str, was_https: bool) -> bool {
    let trimmed = raw.trim();
    if was_https && trimmed.starts_with("http://") {
        return false;
    }
    if is_allowed_replay_url(trimmed) {
        return true;
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
        return false;
    }
    let Some((authority, path)) = rest.split_once('/') else {
        return false;
    };
    if authority.contains('@') || authority.contains(':') {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    let allowed_cdn = ["steamcommunity.com", "steampowered.com", "steamcontent.com", "akamaihd.net"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if !allowed_cdn {
        return false;
    }
    let last_seg = path.rsplit('/').next().unwrap_or("");
    is_safe_dem_bz2_filename(last_seg)
}

pub fn replay_file_base(url: &str) -> Result<String, String> {
    if !is_allowed_replay_url(url) {
        return Err("Replay adresi izin verilen Valve sunucularıyla eşleşmiyor.".to_string());
    }
    let file_name = url.trim().rsplit('/').next().unwrap_or("");
    let base = file_name
        .strip_suffix(".dem.bz2")
        .or_else(|| file_name.strip_suffix(".DEM.BZ2"))
        .ok_or_else(|| "Replay dosya adı .dem.bz2 ile bitmiyor.".to_string())?;
    Ok(base.to_string())
}

struct PartCleanupGuard {
    path: PathBuf,
    armed: bool,
}

impl PartCleanupGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for PartCleanupGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct CancelProgressReader<'a, R, F> {
    inner: R,
    cancel: &'a AtomicBool,
    downloaded: u64,
    total: Option<u64>,
    last_reported: u64,
    on_progress: &'a mut F,
}

impl<'a, R: Read, F: FnMut(u64, Option<u64>)> Read for CancelProgressReader<'a, R, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "İndirme kullanıcı tarafından iptal edildi.",
            ));
        }
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.downloaded = self.downloaded.saturating_add(n as u64);
            if self.downloaded - self.last_reported >= 64 * 1024 {
                self.last_reported = self.downloaded;
                (self.on_progress)(self.downloaded, self.total);
            }
        } else {
            (self.on_progress)(self.downloaded, self.total);
        }
        Ok(n)
    }
}

fn build_download_agent() -> Agent {
    Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(180)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .build()
        .new_agent()
}

fn resolve_redirect_url(base: &str, location: &str) -> Result<String, String> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(loc.to_string());
    }
    let scheme_end = base
        .find("://")
        .ok_or_else(|| "Geçersiz temel URL.".to_string())?;
    let after_scheme = &base[scheme_end + 3..];
    let host_end = after_scheme
        .find('/')
        .map(|i| scheme_end + 3 + i)
        .unwrap_or(base.len());
    let origin = &base[..host_end];
    if loc.starts_with('/') {
        Ok(format!("{origin}{loc}"))
    } else {
        let dir = base.rsplit_once('/').map(|(d, _)| d).unwrap_or(origin);
        Ok(format!("{dir}/{loc}"))
    }
}

fn sleep_cancellable(total: Duration, cancel: &AtomicBool) -> Result<(), String> {
    let step = Duration::from_millis(100);
    let mut elapsed = Duration::ZERO;
    while elapsed < total {
        if cancel.load(Ordering::Relaxed) {
            return Err("İndirme kullanıcı tarafından iptal edildi.".to_string());
        }
        let chunk = step.min(total - elapsed);
        std::thread::sleep(chunk);
        elapsed += chunk;
    }
    Ok(())
}

/// Downloads a Valve `.dem.bz2` replay, decompresses it on the fly into `<dest>.part`,
/// verifies the `PBDEMS2\0` header, and atomically renames to `dest_dem`.
pub fn download_and_decompress_bz2<F>(
    url: &str,
    dest_dem: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64, Option<u64>),
{
    if cancel.load(Ordering::Relaxed) {
        return Err("İndirme kullanıcı tarafından iptal edildi.".to_string());
    }
    if !is_allowed_replay_url(url) {
        return Err(format!(
            "Replay adresi izin verilen Steam/Valve sunucularından değil: {url}"
        ));
    }

    if let Some(parent) = dest_dem.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Demo hedef klasörü oluşturulamadı: {e}"))?;
    }

    let part_path = PathBuf::from(format!("{}.part", dest_dem.to_string_lossy()));
    let _ = fs::remove_file(&part_path);

    let agent = build_download_agent();
    let mut last_err = String::new();

    for attempt in 1..=MAX_DOWNLOAD_RETRIES {
        if cancel.load(Ordering::Relaxed) {
            return Err("İndirme kullanıcı tarafından iptal edildi.".to_string());
        }

        match download_bz2_once(&agent, url, &part_path, cancel, &mut on_progress) {
            Ok(()) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = fs::remove_file(&part_path);
                    return Err("İndirme kullanıcı tarafından iptal edildi.".to_string());
                }
                if !verify_demo_magic(&part_path) {
                    let _ = fs::remove_file(&part_path);
                    return Err("Açılan dosya geçerli bir CS2 demosu değil (PBDEMS2 başlığı eksik).".to_string());
                }
                if dest_dem.exists() {
                    let _ = fs::remove_file(dest_dem);
                }
                fs::rename(&part_path, dest_dem)
                    .map_err(|e| format!("Demo dosyası taşınamadı: {e}"))?;
                return Ok(dest_dem.to_path_buf());
            }
            Err((retryable, err_msg)) => {
                let _ = fs::remove_file(&part_path);
                last_err = err_msg;
                if !retryable || attempt == MAX_DOWNLOAD_RETRIES {
                    return Err(last_err);
                }
                let backoff = Duration::from_secs(1u64 << (attempt - 1));
                sleep_cancellable(backoff, cancel)?;
            }
        }
    }

    Err(last_err)
}

fn download_bz2_once<F>(
    agent: &Agent,
    initial_url: &str,
    part_path: &Path,
    cancel: &AtomicBool,
    on_progress: &mut F,
) -> Result<(), (bool, String)>
where
    F: FnMut(u64, Option<u64>),
{
    let mut current_url = initial_url.to_string();
    let mut redirects = 0usize;

    let mut response = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err((false, "İndirme kullanıcı tarafından iptal edildi.".to_string()));
        }
        let resp = agent
            .get(&current_url)
            .header("User-Agent", "Mozilla/5.0 TRACER/2.0")
            .call()
            .map_err(|e| (true, format!("Replay indirme isteği başarısız: {e}")))?;

        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                return Err((false, format!("Çok fazla yönlendirme (limit: {MAX_REDIRECTS}).")));
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| (false, "Yönlendirme yanıtında Location başlığı eksik.".to_string()))?;
            let next_url = resolve_redirect_url(&current_url, location)
                .map_err(|e| (false, e))?;
            if !is_allowed_redirect_target(&next_url, current_url.starts_with("https://")) {
                return Err((
                    false,
                    format!("Güvenlik: İzin verilmeyen sunucuya yönlendirme reddedildi: {next_url}"),
                ));
            }
            current_url = next_url;
            continue;
        }

        if status != 200 {
            let retryable = status >= 500 || status == 429;
            return Err((retryable, format!("Replay indirme başarısız (HTTP {status}).")));
        }

        break resp;
    };

    let content_len = response.body().content_length();
    let body_reader = response.body_mut().as_reader();
    let progress_reader = CancelProgressReader {
        inner: body_reader,
        cancel,
        downloaded: 0,
        total: content_len,
        last_reported: 0,
        on_progress,
    };

    let mut decoder = DecoderReader::new(progress_reader);
    let file = File::create(part_path)
        .map_err(|e| (false, format!("Geçici demo dosyası oluşturulamadı: {e}")))?;
    let mut guard = PartCleanupGuard::new(part_path.to_path_buf());
    let mut writer = BufWriter::with_capacity(64 * 1024, file);

    let mut buf = [0u8; 64 * 1024];
    let mut total_written: u64 = 0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err((false, "İndirme kullanıcı tarafından iptal edildi.".to_string()));
        }
        let n = decoder.read(&mut buf).map_err(|e| {
            let retryable = e.kind() != io::ErrorKind::Interrupted;
            (retryable, format!("Bzip2 açma veya ağ okuma hatası: {e}"))
        })?;
        if n == 0 {
            break;
        }
        total_written = total_written.saturating_add(n as u64);
        if total_written > MAX_DECOMPRESSED_BYTES {
            return Err((false, "Açılan demo 800 MB güvenlik sınırını aşıyor.".to_string()));
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| (false, format!("Demo diske yazılamadı: {e}")))?;
    }

    writer
        .flush()
        .map_err(|e| (false, format!("Demo dosyası tamamlanamadı: {e}")))?;
    guard.disarm();
    Ok(())
}

fn verify_demo_magic(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic).is_ok() && &magic == DEMO_MAGIC
}

/// Pure-Rust Steam Community GCPD HTML scoreboard parser.
pub fn parse_gcpd_matches_from_html(html: &str, default_mode: &str) -> Vec<GcpdMatchEntry> {
    let mut matches = Vec::new();
    let marker = "<table class=\"csgo_scoreboard_inner_left\">";
    let lower_html = html.to_ascii_lowercase();

    let mut start_positions = Vec::new();
    let mut search_from = 0usize;
    while let Some(pos) = lower_html[search_from..].find(marker) {
        let abs = search_from + pos;
        start_positions.push(abs);
        search_from = abs + marker.len();
    }

    for (idx, &start) in start_positions.iter().enumerate() {
        let end = start_positions
            .get(idx + 1)
            .copied()
            .unwrap_or(html.len());
        let block = &html[start..end];

        let replay_opt = extract_replay_url_from_block(block);
        let file_base_opt = replay_opt
            .as_deref()
            .and_then(|u| replay_file_base(u).ok());

        let left_end = block.find("class=\"csgo_scoreboard_inner_right\"").unwrap_or(block.len());
        let left_block = &block[..left_end];
        let left_cells = extract_td_texts(left_block);

        let header_line = left_cells.first().map(String::as_str).unwrap_or("");
        let (mode, map_name) = parse_mode_and_map(header_line, default_mode);

        let raw_date = left_cells
            .iter()
            .find(|c| looks_like_gmt_date(c))
            .cloned()
            .unwrap_or_default();
        if file_base_opt.is_none() && raw_date.is_empty() {
            continue;
        }
        let timestamp = parse_gcpd_timestamp(&raw_date).unwrap_or_else(unix_secs_now);

        let wait_time = left_cells
            .iter()
            .find_map(|c| c.strip_prefix("Wait Time:").map(|s| s.trim().to_string()))
            .unwrap_or_default();
        let duration = left_cells
            .iter()
            .find_map(|c| c.strip_prefix("Match Duration:").map(|s| s.trim().to_string()))
            .unwrap_or_default();

        let Some((score_idx, team1_score, team2_score)) = extract_scoreboard_score(block) else {
            continue;
        };

        let right_start = left_end.min(score_idx);
        let team1_html = &block[right_start..score_idx];
        let team2_html = &block[score_idx..];

        let mut players = parse_player_rows(team1_html, 1);
        players.extend(parse_player_rows(team2_html, 2));

        let (match_id, replay_url, file_name) = match (replay_opt, file_base_opt) {
            (Some(url), Some(base)) => (format!("gcpd_{base}"), url, format!("{base}.dem")),
            _ => {
                let hash = fnv1a_64(&format!(
                    "{map_name}|{raw_date}|{team1_score}:{team2_score}"
                ));
                (format!("gcpd_{hash:016x}"), String::new(), String::new())
            }
        };

        matches.push(GcpdMatchEntry {
            match_id,
            map_name,
            mode,
            timestamp,
            raw_date,
            duration,
            wait_time,
            replay_url,
            file_name,
            team1_score,
            team2_score,
            players,
        });
    }

    matches
}

pub fn extract_replays_from_html(html: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    let mut idx = 0usize;
    let lower = html.to_ascii_lowercase();

    while let Some(pos) = lower[idx..].find("http") {
        let abs = idx + pos;
        let rest = &html[abs..];
        let end = rest
            .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\n' | '\r' | '\t'))
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        if is_allowed_replay_url(candidate) && seen.insert(candidate.to_string()) {
            urls.push(candidate.to_string());
        }
        idx = abs + 4;
    }
    urls
}

fn extract_replay_url_from_block(block: &str) -> Option<String> {
    let lower = block.to_ascii_lowercase();
    let mut search = 0usize;
    while let Some(pos) = lower[search..].find("href=\"") {
        let start = search + pos + 6;
        if let Some(end_rel) = block[start..].find('"') {
            let candidate = block[start..start + end_rel].trim();
            if is_allowed_replay_url(candidate) {
                return Some(candidate.to_string());
            }
            search = start + end_rel + 1;
        } else {
            break;
        }
    }
    None
}

fn parse_mode_and_map(header_line: &str, default_mode: &str) -> (String, String) {
    let lower = header_line.to_ascii_lowercase();
    let mode = if lower.contains("premier") {
        "Premier"
    } else if lower.contains("wingman") || lower.contains("yoldaş") {
        "Yoldaş"
    } else if lower.contains("competitive") || lower.contains("rekabetçi") {
        "Rekabetçi"
    } else {
        default_mode
    };

    let map_name = [
        ("dust ii", "de_dust2"),
        ("dust 2", "de_dust2"),
        ("dust2", "de_dust2"),
        ("mirage", "de_mirage"),
        ("inferno", "de_inferno"),
        ("nuke", "de_nuke"),
        ("overpass", "de_overpass"),
        ("ancient", "de_ancient"),
        ("anubis", "de_anubis"),
        ("vertigo", "de_vertigo"),
        ("train", "de_train"),
        ("cache", "de_cache"),
        ("office", "cs_office"),
        ("italy", "cs_italy"),
        ("baggage", "ar_baggage"),
        ("shoots", "ar_shoots"),
        ("pool day", "ar_pool_day"),
    ]
    .iter()
    .find(|(needle, _)| lower.contains(needle))
    .map(|(_, id)| (*id).to_string())
    .unwrap_or_else(|| "unknown".to_string());

    (mode.to_string(), map_name)
}

fn looks_like_gmt_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 19
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b' '
        && b[13] == b':'
        && b[16] == b':'
}

fn parse_gcpd_timestamp(raw: &str) -> Option<i64> {
    let cleaned = raw
        .trim()
        .trim_end_matches("GMT")
        .trim_end_matches("UTC")
        .trim();
    if cleaned.len() >= 19 {
        if let Ok(dt) = NaiveDateTime::parse_from_str(&cleaned[..19], "%Y-%m-%d %H:%M:%S") {
            return Some(dt.and_utc().timestamp());
        }
    }
    NaiveDateTime::parse_from_str(cleaned, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|dt| dt.and_utc().timestamp())
}

fn fnv1a_64(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in input.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn extract_scoreboard_score(block: &str) -> Option<(usize, u16, u16)> {
    let marker = "class=\"csgo_scoreboard_score\">";
    let pos = block.find(marker)?;
    let after = &block[pos + marker.len()..];
    let end = after.find("</td>")?;
    let text = after[..end].trim();
    let (left, right) = text.split_once(':')?;
    let s1 = left.trim().parse::<u16>().ok()?;
    let s2 = right.trim().parse::<u16>().ok()?;
    Some((pos, s1, s2))
}

fn parse_player_rows(html: &str, team_num: u8) -> Vec<GcpdPlayerRow> {
    let mut rows = Vec::new();
    let mut search = 0usize;

    while let Some(tr_rel) = html[search..].find("<tr") {
        let tr_start = search + tr_rel;
        let Some(tr_end_rel) = html[tr_start..].find("</tr>") else {
            break;
        };
        let row_html = &html[tr_start..tr_start + tr_end_rel];
        search = tr_start + tr_end_rel + 5;

        if row_html.contains("<th") || !row_html.contains("class=\"inner_name\"") {
            continue;
        }

        let steam_id = extract_player_steam_id(row_html);
        let name = extract_player_name(row_html);
        if steam_id.is_empty() && name.is_empty() {
            continue;
        }

        let cols = extract_td_texts(row_html);
        if cols.len() < 8 {
            continue;
        }

        let ping = cols[1].parse::<u32>().unwrap_or(0);
        let kills = cols[2].parse::<u16>().unwrap_or(0);
        let assists = cols[3].parse::<u16>().unwrap_or(0);
        let deaths = cols[4].parse::<u16>().unwrap_or(0);
        let mvps = parse_mvp_stars(&cols[5]);
        let hs_pct = cols[6].trim_end_matches('%').trim().parse::<u8>().unwrap_or(0);
        let score = cols[7].parse::<u32>().unwrap_or(0);

        rows.push(GcpdPlayerRow {
            steam_id,
            name,
            team_num,
            ping,
            kills,
            assists,
            deaths,
            mvps,
            hs_pct,
            score,
        });
    }

    rows
}

fn extract_player_steam_id(row_html: &str) -> String {
    if let Some(pos) = row_html.find("steamcommunity.com/profiles/") {
        let after = &row_html[pos + "steamcommunity.com/profiles/".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() == 17 && digits.starts_with("7656119") {
            return digits;
        }
    }
    if let Some(pos) = row_html.find("data-miniprofile=\"") {
        let after = &row_html[pos + "data-miniprofile=\"".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(account_id) = digits.parse::<u64>() {
            return (STEAM_ID64_BASE + account_id).to_string();
        }
    }
    String::new()
}

fn extract_player_name(row_html: &str) -> String {
    let Some(nick_pos) = row_html.find("class=\"playerNickname") else {
        return String::new();
    };
    let slice = &row_html[nick_pos..];
    let Some(a_pos) = slice.find("<a") else {
        return String::new();
    };
    let Some(gt_rel) = slice[a_pos..].find('>') else {
        return String::new();
    };
    let text_start = a_pos + gt_rel + 1;
    let Some(close_rel) = slice[text_start..].find("</a>") else {
        return String::new();
    };
    let raw = &slice[text_start..text_start + close_rel];
    unescape_html(&strip_html_tags(raw)).trim().to_string()
}

fn extract_td_texts(html: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut search = 0usize;
    while let Some(td_rel) = html[search..].find("<td") {
        let td_start = search + td_rel;
        let Some(gt_rel) = html[td_start..].find('>') else {
            break;
        };
        let content_start = td_start + gt_rel + 1;
        let Some(end_rel) = html[content_start..].find("</td>") else {
            break;
        };
        let inner = &html[content_start..content_start + end_rel];
        // Skip outer wrapper tds that contain nested tables
        if !inner.contains("<table") {
            let cleaned = unescape_html(&strip_html_tags(inner)).trim().to_string();
            cells.push(cleaned);
        }
        search = content_start + end_rel + 5;
    }
    cells
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    out
}

fn unescape_html(input: &str) -> String {
    let mut out = input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'");
    if !out.contains("&#") {
        return out;
    }
    let mut decoded = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(pos) = rest.find("&#") {
        decoded.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        if let Some(semi) = after.find(';') {
            let num_str = &after[..semi];
            let ch_opt = if let Some(hex) = num_str.strip_prefix('x').or_else(|| num_str.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else {
                num_str.parse::<u32>().ok().and_then(char::from_u32)
            };
            if let Some(c) = ch_opt {
                decoded.push(c);
                rest = &after[semi + 1..];
                continue;
            }
        }
        decoded.push_str("&#");
        rest = after;
    }
    decoded.push_str(rest);
    out = decoded;
    out
}

fn parse_mvp_stars(cell: &str) -> u8 {
    let trimmed = cell.trim();
    if let Some(after) = trimmed.strip_prefix('★') {
        let digits = after.trim();
        if digits.is_empty() {
            1
        } else {
            digits.parse::<u8>().unwrap_or(1)
        }
    } else {
        0
    }
}

enum GcpdFetchError {
    AuthExpired(String),
    Other(String),
}

impl GcpdFetchError {
    fn into_message(self) -> String {
        match self {
            GcpdFetchError::AuthExpired(msg) | GcpdFetchError::Other(msg) => msg,
        }
    }
}

fn is_auth_expired_error_msg(msg: &str) -> bool {
    msg.contains("oturumu reddedildi veya süresi doldu")
        || msg.contains("HTTP 401")
        || msg.contains("HTTP 403")
}

fn fetch_gcpd_matches_from_base(
    base_url: &str,
    cookie_header: &str,
    tab: &str,
) -> Result<Vec<GcpdMatchEntry>, GcpdFetchError> {
    if cookie_header.trim().is_empty() {
        return Err(GcpdFetchError::Other(
            "Steam oturum çerezi boş olamaz.".to_string(),
        ));
    }
    if !tab
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(GcpdFetchError::Other("Geçersiz GCPD sekmesi.".to_string()));
    }

    let agent = Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent();

    let mut resp = agent
        .get(base_url)
        .query("ajax", "1")
        .query("tab", tab)
        .header("Cookie", cookie_header.trim())
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("User-Agent", "Mozilla/5.0 TRACER/2.0")
        .call()
        .map_err(|e| GcpdFetchError::Other(format!("Steam Community isteği başarısız: {e}")))?;

    let status = resp.status().as_u16();
    if status == 401 || status == 403 {
        return Err(GcpdFetchError::AuthExpired(
            "Steam oturumu reddedildi veya süresi doldu.".to_string(),
        ));
    }
    if status == 429 {
        return Err(GcpdFetchError::Other(
            "Steam istek sınırına ulaşıldı; biraz sonra yeniden deneyin.".to_string(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(GcpdFetchError::Other(format!(
            "Steam GCPD isteği başarısız (HTTP {status})."
        )));
    }

    let body_text = resp
        .body_mut()
        .with_config()
        .limit(MAX_GCPD_BODY_BYTES)
        .read_to_string()
        .map_err(|e| GcpdFetchError::Other(format!("Steam GCPD yanıtı okunamadı: {e}")))?;

    let json: serde_json::Value = match serde_json::from_str(&body_text) {
        Ok(v) => v,
        Err(_) => {
            let lower = body_text.to_ascii_lowercase();
            if lower.contains("steamcommunity.com/login")
                || lower.contains("g_steamid = false")
                || lower.contains("dologin")
            {
                return Err(GcpdFetchError::AuthExpired(
                    "Steam oturumu reddedildi veya süresi doldu.".to_string(),
                ));
            }
            return Err(GcpdFetchError::Other(
                "Steam geçersiz yanıt döndürdü; giriş çerezini yenileyin.".to_string(),
            ));
        }
    };

    if json.get("success").and_then(|v| v.as_bool()) != Some(true) {
        return Err(GcpdFetchError::Other(
            "Steam GCPD verisi alınamadı (oturum yenileme gerekebilir).".to_string(),
        ));
    }

    let html = json.get("html").and_then(|v| v.as_str()).unwrap_or("");
    let mode_label = GCPD_TABS
        .iter()
        .find(|(t, _)| *t == tab)
        .map(|(_, label)| *label)
        .unwrap_or("Rekabetçi");

    Ok(parse_gcpd_matches_from_html(html, mode_label))
}

/// Fetches a Steam GCPD tab using a browser cookie string (`steamLoginSecure=...; sessionid=...`).
pub fn fetch_gcpd_matches_via_cookie(
    steam_id_64: &str,
    cookie_header: &str,
    tab: &str,
) -> Result<Vec<GcpdMatchEntry>, String> {
    if !is_valid_steam_id_64(steam_id_64) {
        return Err("Geçerli 17 haneli SteamID64 gerekli.".to_string());
    }
    let url = format!(
        "https://steamcommunity.com/profiles/{}/gcpd/730/",
        steam_id_64.trim()
    );
    fetch_gcpd_matches_from_base(&url, cookie_header, tab).map_err(GcpdFetchError::into_message)
}

fn extract_steam_id_from_cookie(cookie_header: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let Some((name, value)) = part.trim().split_once('=') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("steamLoginSecure") {
            continue;
        }
        let cleaned = value.trim().trim_matches('"');
        let decoded = urlencoding::decode(cleaned)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| cleaned.to_string());
        if let Some((sid, _)) = decoded.split_once("||") {
            let sid = sid.trim();
            if is_valid_steam_id_64(sid) {
                return Some(sid.to_string());
            }
        }
    }
    None
}

/// Converts parsed `GcpdMatchEntry` rows into deduplicated, newest-first `SteamMatchItem`s.
pub fn convert_gcpd_entries_to_steam_items(
    entries: &[GcpdMatchEntry],
    steam_id_64: &str,
) -> Vec<SteamMatchItem> {
    let target_sid = steam_id_64.trim();
    let mut seen_keys = HashSet::new();
    let mut items = Vec::with_capacity(entries.len());

    for entry in entries {
        let replay_url = entry.replay_url.trim().to_string();
        let expired = replay_url.is_empty() || !is_allowed_replay_url(&replay_url);

        let dedup_key = if !replay_url.is_empty() {
            format!("url:{replay_url}")
        } else {
            format!("meta:{}|{}", entry.map_name, entry.raw_date.trim())
        };
        if !seen_keys.insert(dedup_key) {
            continue;
        }

        let id = if !expired {
            replay_file_base(&replay_url).unwrap_or_else(|_| {
                let hash = fnv1a_64(&format!(
                    "{}|{}|{}:{}",
                    entry.map_name,
                    entry.raw_date.trim(),
                    entry.team1_score,
                    entry.team2_score
                ));
                format!("gcpd_{hash:016x}")
            })
        } else {
            let hash = fnv1a_64(&format!(
                "{}|{}|{}:{}",
                entry.map_name,
                entry.raw_date.trim(),
                entry.team1_score,
                entry.team2_score
            ));
            format!("gcpd_{hash:016x}")
        };

        let me = if !target_sid.is_empty() {
            entry.players.iter().find(|p| p.steam_id == target_sid)
        } else {
            None
        };
        let my_kda = me
            .map(|p| format!("{}/{}/{}", p.kills, p.deaths, p.assists))
            .unwrap_or_default();
        let score_text = match me {
            Some(p) if p.team_num == 2 => {
                format!("{} - {}", entry.team2_score, entry.team1_score)
            }
            _ => format!("{} - {}", entry.team1_score, entry.team2_score),
        };
        let timestamp = parse_gcpd_timestamp(&entry.raw_date).unwrap_or(entry.timestamp);

        items.push(SteamMatchItem {
            id,
            replay_url,
            map_name: entry.map_name.clone(),
            mode: entry.mode.clone(),
            date_text: entry.raw_date.clone(),
            timestamp,
            score_text,
            my_kda,
            analyzed: false,
            downloading: false,
            expired,
        });
    }

    items.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then_with(|| a.id.cmp(&b.id)));
    items
}

/// Fetches all 4 Steam GCPD match history tabs (`GCPD_TABS`), trying `/profiles/{id}/gcpd/730/`
/// first and falling back to `/my/gcpd/730/` on non-auth errors.
pub fn fetch_all_gcpd_matches(
    steam_id_64: &str,
    cookie_header: &str,
) -> Result<Vec<SteamMatchItem>, String> {
    if cookie_header.trim().is_empty() {
        return Err("Steam oturum çerezi boş olamaz.".to_string());
    }

    let effective_sid = if is_valid_steam_id_64(steam_id_64) {
        steam_id_64.trim().to_string()
    } else {
        extract_steam_id_from_cookie(cookie_header).unwrap_or_default()
    };

    let mut all_entries = Vec::new();
    let mut success_tabs = 0usize;
    let mut last_err: Option<String> = None;

    for &(tab, _label) in GCPD_TABS {
        if is_valid_steam_id_64(&effective_sid) {
            match fetch_gcpd_matches_via_cookie(&effective_sid, cookie_header, tab) {
                Ok(entries) => {
                    success_tabs += 1;
                    all_entries.extend(entries);
                    continue;
                }
                Err(err_msg) => {
                    if is_auth_expired_error_msg(&err_msg) {
                        return Err(err_msg);
                    }
                    last_err = Some(err_msg);
                }
            }
        }

        match fetch_gcpd_matches_from_base(
            "https://steamcommunity.com/my/gcpd/730/",
            cookie_header,
            tab,
        ) {
            Ok(entries) => {
                success_tabs += 1;
                all_entries.extend(entries);
            }
            Err(GcpdFetchError::AuthExpired(err_msg)) => return Err(err_msg),
            Err(GcpdFetchError::Other(err_msg)) => last_err = Some(err_msg),
        }
    }

    if success_tabs == 0 {
        return Err(last_err.unwrap_or_else(|| "Steam GCPD maç geçmişi alınamadı.".to_string()));
    }

    Ok(convert_gcpd_entries_to_steam_items(
        &all_entries,
        &effective_sid,
    ))
}

pub fn is_valid_steam_id_64(steam_id: &str) -> bool {
    let s = steam_id.trim();
    s.len() == 17 && s.starts_with("7656119") && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_valid_share_code(code: &str) -> bool {
    let trimmed = code.trim();
    let Some(rest) = trimmed.strip_prefix("CSGO-") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .all(|p| p.len() == 5 && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[derive(Deserialize)]
struct ShareCodeResponse {
    result: Option<ShareCodeResult>,
}

#[derive(Deserialize)]
struct ShareCodeResult {
    nextcode: Option<String>,
}

/// Queries Valve's `ICSGOServers_730/GetNextMatchSharingCode/v1` API sequentially
/// starting from `known_share_code` and returns newly discovered share codes.
pub fn fetch_next_match_share_codes(
    steam_web_api_key: &str,
    steam_id_64: &str,
    auth_code: &str,
    known_share_code: &str,
    max_codes: usize,
) -> Result<Vec<String>, String> {
    let key = steam_web_api_key.trim();
    let sid = steam_id_64.trim();
    let auth = auth_code.trim();
    let mut current = known_share_code.trim().to_string();

    if key.is_empty() {
        return Err("Steam Web API anahtarı boş.".to_string());
    }
    if !is_valid_steam_id_64(sid) {
        return Err("Geçerli 17 haneli SteamID64 gerekli.".to_string());
    }
    if auth.is_empty() {
        return Err("CS2 maç geçmişi doğrulama kodu (Authentication Code) boş.".to_string());
    }
    if !is_valid_share_code(&current) {
        return Err("Bilinen paylaşım kodu biçimi geçersiz (CSGO-xxxxx-...).".to_string());
    }

    let agent = Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .new_agent();

    let cap = max_codes.clamp(1, 50);
    let mut discovered = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(current.clone());

    for _ in 0..cap {
        let mut resp = agent
            .get("https://api.steampowered.com/ICSGOServers_730/GetNextMatchSharingCode/v1")
            .query("key", key)
            .query("steamid", sid)
            .query("steamidkey", auth)
            .query("knowncode", &current)
            .call()
            .map_err(|e| format!("Steam ShareCode API isteği başarısız: {e}"))?;

        let status = resp.status().as_u16();
        if status == 202 {
            // 202 Accepted = No newer match sharing codes available
            break;
        }
        if status == 403 {
            return Err("Steam Web API anahtarı veya Authentication Code geçersiz (HTTP 403).".to_string());
        }
        if status == 412 {
            return Err("Bilinen Share Code geçersiz veya eşleşmiyor (HTTP 412).".to_string());
        }
        if status == 429 {
            return Err("Steam Web API hız sınırına ulaşıldı (HTTP 429).".to_string());
        }
        if status != 200 {
            return Err(format!("Steam ShareCode API hatası (HTTP {status})."));
        }

        let parsed: ShareCodeResponse = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("Steam ShareCode JSON okunamadı: {e}"))?;

        let Some(next) = parsed.result.and_then(|r| r.nextcode) else {
            break;
        };
        let next_trimmed = next.trim().to_string();
        if next_trimmed.is_empty()
            || next_trimmed.eq_ignore_ascii_case("n/a")
            || !is_valid_share_code(&next_trimmed)
            || !seen.insert(next_trimmed.clone())
        {
            break;
        }
        discovered.push(next_trimmed.clone());
        current = next_trimmed;
    }

    Ok(discovered)
}

fn unix_secs_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_valve_replay_url_allowlist_strictly() {
        assert!(is_allowed_replay_url(
            "http://replay273.valve.net/730/003838664880936714467_1150226278.dem.bz2"
        ));
        assert!(is_allowed_replay_url(
            "https://replay12.valve.net/730/match_12345.dem.bz2"
        ));

        assert!(!is_allowed_replay_url(
            "http://evil.valve.net/730/003838664880936714467.dem.bz2"
        ));
        assert!(!is_allowed_replay_url(
            "http://replay12.valve.net/730/../secrets.dem.bz2"
        ));
        assert!(!is_allowed_replay_url(
            "http://replay12.valve.net:8080/730/match.dem.bz2"
        ));
        assert!(!is_allowed_replay_url(
            "http://user@replay12.valve.net/730/match.dem.bz2"
        ));
        assert!(!is_allowed_replay_url(
            "http://replay12.valve.net/731/match.dem.bz2"
        ));
        assert!(!is_allowed_replay_url(
            "ftp://replay12.valve.net/730/match.dem.bz2"
        ));
    }

    #[test]
    fn parses_real_gcpd_html_fixture() {
        let fixture = Path::new(r"D:\CsTracker\data\found_matchhistorycompetitivepermap.html");
        if !fixture.is_file() {
            return;
        }
        let html = fs::read_to_string(fixture).expect("read gcpd html fixture");
        let matches = parse_gcpd_matches_from_html(&html, "Rekabetçi");
        assert!(!matches.is_empty(), "Expected matches from GCPD HTML fixture");

        let first = &matches[0];
        assert_eq!(first.map_name, "de_inferno");
        assert_eq!(first.team1_score, 7);
        assert_eq!(first.team2_score, 13);
        assert_eq!(
            first.replay_url,
            "http://replay273.valve.net/730/003838664880936714467_1150226278.dem.bz2"
        );
        assert_eq!(first.players.len(), 10);
        assert_eq!(first.players[0].name, "Robbie Schuurmans");
        assert_eq!(first.players[0].steam_id, "76561198994446136");
        assert_eq!(first.players[0].kills, 20);
        assert_eq!(first.players[0].mvps, 3);
        assert_eq!(first.players[0].hs_pct, 20);

        // Verify custom /id/ link falls back cleanly to 76561197960265728 + data-miniprofile
        assert_eq!(first.players[2].steam_id, "76561198820247122");
        assert_eq!(first.players[5].name, "ANA SİKİCI YILDIZ ÇOCU");
        assert_eq!(first.players[5].team_num, 2);
        assert_eq!(first.players[5].mvps, 8);
    }

    #[test]
    fn validates_share_code_format() {
        assert!(is_valid_share_code("CSGO-AbCd1-EfGh2-IjKl3-MnOp4-QrSt5"));
        assert!(!is_valid_share_code("CSGO-123-456"));
        assert!(!is_valid_share_code("invalid"));
    }

    #[test]
    fn converts_fixture_entries_to_sorted_deduped_steam_items() {
        let fixture = Path::new(r"D:\CsTracker\data\found_matchhistorycompetitivepermap.html");
        if !fixture.is_file() {
            return;
        }
        let html = fs::read_to_string(fixture).expect("read gcpd html fixture");
        let parsed = parse_gcpd_matches_from_html(&html, "Ranked Rekabetçi");
        assert!(parsed.len() >= 2);

        // Inject a duplicate replay_url entry + an expired entry with empty replay_url
        let mut entries = parsed.clone();
        entries.push(parsed[0].clone());
        entries.push(GcpdMatchEntry {
            match_id: "expired_manual".to_string(),
            map_name: "de_mirage".to_string(),
            mode: "Premier".to_string(),
            timestamp: 0,
            raw_date: "2026-12-27 19:30:12 GMT".to_string(),
            replay_url: String::new(),
            team1_score: 13,
            team2_score: 9,
            players: vec![GcpdPlayerRow {
                steam_id: "76561198994446136".to_string(),
                name: "Robbie Schuurmans".to_string(),
                team_num: 1,
                kills: 24,
                deaths: 12,
                assists: 5,
                ..Default::default()
            }],
            ..Default::default()
        });

        let items = convert_gcpd_entries_to_steam_items(&entries, "76561198994446136");
        // Duplicate was removed, expired entry kept => parsed.len() + 1
        assert_eq!(items.len(), parsed.len() + 1);

        // Newest-first sort puts 2026-12-27 19:30:12 GMT first
        assert_eq!(items[0].date_text, "2026-12-27 19:30:12 GMT");
        assert_eq!(items[0].timestamp, 1798399812);
        assert!(items[0].expired);
        assert!(items[0].id.starts_with("gcpd_"));
        assert_eq!(items[0].my_kda, "24/12/5");
        assert_eq!(items[0].score_text, "13 - 9");

        // Verify valid replay item has filename base as id & exact K/D/A
        let valid_first = items
            .iter()
            .find(|i| i.id == "003838664880936714467_1150226278")
            .expect("expected first fixture match");
        assert!(!valid_first.expired);
        assert_eq!(valid_first.my_kda, "20/13/10");
        assert_eq!(valid_first.score_text, "7 - 13");
        assert_eq!(valid_first.date_text, "2026-08-23 20:11:09 GMT");

        // Verify sorted descending by timestamp
        for pair in items.windows(2) {
            assert!(pair[0].timestamp >= pair[1].timestamp);
        }
    }
}
