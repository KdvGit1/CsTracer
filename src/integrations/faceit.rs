use crate::integrations::watcher::DEMO_MAGIC;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::Agent;

const FACEIT_API_BASE: &str = "https://open.faceit.com";
const MAX_DEMO_BYTES: u64 = 800 * 1024 * 1024;
const MAX_REDIRECTS: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitPlayer {
    pub player_id: String,
    pub nickname: String,
    #[serde(default)]
    pub steam_id_64: String,
    #[serde(default)]
    pub games: HashMap<String, FaceitGameProfile>,
}

impl FaceitPlayer {
    pub fn cs2_steam_id(&self) -> String {
        if let Some(cs2) = self.games.get("cs2") {
            if !cs2.game_player_id.is_empty() {
                return cs2.game_player_id.clone();
            }
        }
        self.steam_id_64.clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitGameProfile {
    #[serde(default)]
    pub game_player_id: String,
    #[serde(default)]
    pub game_player_name: String,
    #[serde(default)]
    pub skill_level: u8,
    #[serde(default)]
    pub faceit_elo: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitHistoryItem {
    #[serde(default)]
    pub match_id: String,
    #[serde(default)]
    pub game_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub started_at: i64,
    #[serde(default)]
    pub finished_at: i64,
    #[serde(default)]
    pub results: Option<FaceitMatchResults>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitMatchResults {
    #[serde(default)]
    pub winner: String,
    #[serde(default)]
    pub score: HashMap<String, u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitMatchDetail {
    #[serde(default)]
    pub match_id: String,
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub started_at: i64,
    #[serde(default)]
    pub finished_at: i64,
    #[serde(default)]
    pub demo_url: Vec<String>,
    #[serde(default)]
    pub results: Option<FaceitMatchResults>,
    #[serde(default)]
    pub teams: HashMap<String, FaceitTeam>,
    #[serde(default)]
    pub voting: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitTeam {
    #[serde(default)]
    pub faction_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub roster: Vec<FaceitRosterPlayer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitRosterPlayer {
    #[serde(default)]
    pub player_id: String,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub game_player_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FaceitMatchSummary {
    pub match_id: String,
    pub map_name: String,
    pub started_at: i64,
    pub finished_at: i64,
    pub own_team_name: String,
    pub own_score: Option<u16>,
    pub enemy_score: Option<u16>,
    pub won: Option<bool>,
    pub demo_resource_url: String,
}

#[derive(Deserialize)]
struct HistoryResponse {
    #[serde(default)]
    items: Vec<FaceitHistoryItem>,
}

#[derive(Deserialize)]
struct DownloadV2Response {
    payload: Option<DownloadV2Payload>,
}

#[derive(Deserialize)]
struct DownloadV2Payload {
    download_url: Option<String>,
}

#[derive(Clone)]
pub struct FaceitClient {
    agent: Agent,
}

impl Default for FaceitClient {
    fn default() -> Self {
        Self::new()
    }
}

impl FaceitClient {
    pub fn new() -> Self {
        let agent = Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .build()
            .new_agent();
        Self { agent }
    }

    pub fn fetch_player(&self, api_key: &str, nickname: &str) -> Result<FaceitPlayer, String> {
        let key = api_key.trim();
        let nick = nickname.trim();
        if key.is_empty() || nick.is_empty() {
            return Err("FACEIT Data API anahtarı ve kullanıcı adı gerekli.".to_string());
        }

        let url = format!("{FACEIT_API_BASE}/data/v4/players");
        let mut resp = self
            .agent
            .get(&url)
            .query("nickname", nick)
            .query("game", "cs2")
            .header("Authorization", &format!("Bearer {key}"))
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("FACEIT oyuncu sorgusu başarısız: {e}"))?;

        check_faceit_status(resp.status().as_u16(), false)?;
        resp.body_mut()
            .read_json::<FaceitPlayer>()
            .map_err(|e| format!("FACEIT oyuncu JSON okunamadı: {e}"))
    }

    pub fn fetch_history(
        &self,
        api_key: &str,
        player_id: &str,
        limit: u32,
    ) -> Result<Vec<FaceitHistoryItem>, String> {
        let key = api_key.trim();
        let pid = player_id.trim();
        if key.is_empty() || pid.is_empty() {
            return Err("FACEIT oyuncu kimliği veya API anahtarı eksik.".to_string());
        }

        let safe_limit = limit.clamp(1, 50).to_string();
        let encoded_id = urlencoding::encode(pid);
        let url = format!("{FACEIT_API_BASE}/data/v4/players/{encoded_id}/history");

        let mut resp = self
            .agent
            .get(&url)
            .query("game", "cs2")
            .query("from", "0")
            .query("offset", "0")
            .query("limit", &safe_limit)
            .header("Authorization", &format!("Bearer {key}"))
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("FACEIT maç geçmişi alınamadı: {e}"))?;

        check_faceit_status(resp.status().as_u16(), false)?;
        let parsed: HistoryResponse = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("FACEIT geçmiş JSON okunamadı: {e}"))?;
        Ok(parsed.items)
    }

    pub fn fetch_match_detail(
        &self,
        api_key: &str,
        match_id: &str,
    ) -> Result<FaceitMatchDetail, String> {
        let key = api_key.trim();
        let mid = match_id.trim();
        if !is_valid_faceit_match_id(mid) {
            return Err("Geçersiz FACEIT maç kimliği.".to_string());
        }

        let url = format!("{FACEIT_API_BASE}/data/v4/matches/{mid}");
        let mut resp = self
            .agent
            .get(&url)
            .header("Authorization", &format!("Bearer {key}"))
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("FACEIT maç detayı alınamadı: {e}"))?;

        check_faceit_status(resp.status().as_u16(), false)?;
        resp.body_mut()
            .read_json::<FaceitMatchDetail>()
            .map_err(|e| format!("FACEIT maç detayı JSON okunamadı: {e}"))
    }

    pub fn request_demo_download_url(
        &self,
        download_token: &str,
        resource_url: &str,
    ) -> Result<String, String> {
        let tok = download_token.trim();
        let res_url = resource_url.trim();
        if tok.is_empty() {
            return Err(
                "FACEIT Downloads API tokenı gerekli; maç odasından indirip yerel demo olarak içe aktarabilirsiniz."
                    .to_string(),
            );
        }
        if res_url.is_empty() {
            return Err("FACEIT demo kaynak adresi bulunamadı.".to_string());
        }

        let url = format!("{FACEIT_API_BASE}/download/v2/demos/download");
        let payload = serde_json::json!({ "resource_url": res_url });
        let mut resp = self
            .agent
            .post(&url)
            .header("Authorization", &format!("Bearer {tok}"))
            .header("Accept", "application/json")
            .send_json(&payload)
            .map_err(|e| format!("FACEIT Downloads API isteği başarısız: {e}"))?;

        check_faceit_status(resp.status().as_u16(), true)?;
        let parsed: DownloadV2Response = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("FACEIT indirme bağlantısı JSON okunamadı: {e}"))?;
        parsed
            .payload
            .and_then(|p| p.download_url)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "FACEIT demo indirme bağlantısı döndürmedi.".to_string())
    }

    pub fn sync_recent_matches(
        &self,
        api_key: &str,
        nickname: &str,
        limit: u32,
    ) -> Result<(FaceitPlayer, Vec<FaceitMatchSummary>), String> {
        let player = self.fetch_player(api_key, nickname)?;
        let history = self.fetch_history(api_key, &player.player_id, limit.min(20))?;

        let mut summaries = Vec::new();
        for item in history {
            if item.status != "FINISHED" || !is_valid_faceit_match_id(&item.match_id) {
                continue;
            }
            if let Ok(detail) = self.fetch_match_detail(api_key, &item.match_id) {
                if detail.game == "cs2" || detail.game.is_empty() {
                    if let Some(summary) = summarize_match_detail(&detail, &player.player_id) {
                        summaries.push(summary);
                    }
                }
            }
        }
        summaries.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        Ok((player, summaries))
    }
}

fn summarize_match_detail(
    detail: &FaceitMatchDetail,
    player_id: &str,
) -> Option<FaceitMatchSummary> {
    let (own_key, own_team) = detail
        .teams
        .iter()
        .find(|(_, t)| t.roster.iter().any(|p| p.player_id == player_id))?;
    let enemy_key = detail.teams.keys().find(|k| *k != own_key);

    let own_score = detail
        .results
        .as_ref()
        .and_then(|r| r.score.get(own_key).copied());
    let enemy_score = enemy_key.and_then(|ek| {
        detail
            .results
            .as_ref()
            .and_then(|r| r.score.get(ek).copied())
    });
    let won = match (own_score, enemy_score) {
        (Some(o), Some(e)) if o != e => Some(o > e),
        _ => detail
            .results
            .as_ref()
            .map(|r| r.winner == *own_key),
    };

    let map_name = detail
        .voting
        .as_ref()
        .and_then(|v| v.get("map"))
        .and_then(|m| m.get("pick"))
        .and_then(|p| p.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();

    let demo_resource_url = detail.demo_url.first().cloned().unwrap_or_default();

    Some(FaceitMatchSummary {
        match_id: detail.match_id.clone(),
        map_name,
        started_at: detail.started_at,
        finished_at: detail.finished_at,
        own_team_name: own_team.name.clone(),
        own_score,
        enemy_score,
        won,
        demo_resource_url,
    })
}

fn check_faceit_status(status: u16, is_download_api: bool) -> Result<(), String> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let msg = match status {
        401 => "FACEIT API anahtarı veya tokenı geçersiz; bilgileri yenileyin.",
        403 if is_download_api => {
            "FACEIT Downloads API izni yok. Maç odasından demoyu indirip yerel içe aktarma kullanın."
        }
        403 => "FACEIT Data API erişimi reddedildi (HTTP 403).",
        404 => "FACEIT oyuncusu, maç veya demo bulunamadı (HTTP 404).",
        429 => "FACEIT istek sınırına ulaşıldı (HTTP 429). Birkaç dakika sonra deneyin.",
        _ => return Err(format!("FACEIT servisi hata döndürdü (HTTP {status}).")),
    };
    Err(msg.to_string())
}

pub fn is_valid_faceit_match_id(match_id: &str) -> bool {
    let trimmed = match_id.trim();
    let Some((prefix, rest)) = trimmed.split_once('-') else {
        return false;
    };
    prefix.len() == 1
        && prefix.bytes().all(|b| b.is_ascii_digit())
        && rest.len() == 36
        && rest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-')
}

pub fn is_allowed_faceit_demo_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority
        .strip_suffix(":443")
        .unwrap_or(authority)
        .to_ascii_lowercase();
    if host.contains(':') {
        return false;
    }

    host == "demos.faceit.com"
        || (host.starts_with("demos") && host.ends_with(".faceit.com"))
        || (host.starts_with("demos")
            && (host.ends_with(".backblazeb2.com") || host.ends_with(".amazonaws.com"))
            && host.contains("-faceit-cdn.s3."))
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

struct ProgressReader<'a, R, F> {
    inner: R,
    cancel: &'a AtomicBool,
    bytes: u64,
    total: Option<u64>,
    last_reported: u64,
    on_progress: &'a mut F,
}

impl<'a, R: Read, F: FnMut(u64, Option<u64>)> Read for ProgressReader<'a, R, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "FACEIT demo indirmesi iptal edildi.",
            ));
        }
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.bytes = self.bytes.saturating_add(n as u64);
            if self.bytes - self.last_reported >= 64 * 1024 {
                self.last_reported = self.bytes;
                (self.on_progress)(self.bytes, self.total);
            }
        } else {
            (self.on_progress)(self.bytes, self.total);
        }
        Ok(n)
    }
}

/// Streams a FACEIT `.dem.gz` (or raw `.dem`) download, verifies `PBDEMS2\0` magic,
/// and atomically writes `dest_dem`.
pub fn download_faceit_demo<F>(
    download_url: &str,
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
    if let Some(parent) = dest_dem.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Demo hedef klasörü oluşturulamadı: {e}"))?;
    }

    let agent = Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(300)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .build()
        .new_agent();

    let mut current_url = download_url.trim().to_string();
    let mut redirects = 0usize;

    let mut response = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("İndirme kullanıcı tarafından iptal edildi.".to_string());
        }
        if !is_allowed_faceit_demo_url(&current_url) {
            return Err(
                "FACEIT demo sunucusu doğrulanamadı. Maç odasından indirip yerel demo içe aktarımı kullanın."
                    .to_string(),
            );
        }

        // Never forward Authorization headers to CDN hosts
        let resp = agent
            .get(&current_url)
            .header("User-Agent", "Mozilla/5.0 TRACER/2.0")
            .call()
            .map_err(|e| format!("FACEIT demosu indirilemedi: {e}"))?;

        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                return Err("FACEIT demo yönlendirme sınırı aşıldı.".to_string());
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "FACEIT yönlendirme başlığı eksik.".to_string())?;
            current_url = resolve_https_location(&current_url, location)?;
            continue;
        }
        if status != 200 {
            return Err(format!("FACEIT demosu indirilemedi (HTTP {status})."));
        }
        if let Some(len) = resp.body().content_length() {
            if len > MAX_DEMO_BYTES {
                return Err("Demo 800 MB güvenlik sınırını aşıyor.".to_string());
            }
        }
        break resp;
    };

    let content_len = response.body().content_length();
    let is_gzip_url = current_url
        .split('?')
        .next()
        .unwrap_or(&current_url)
        .to_ascii_lowercase()
        .ends_with(".gz");

    let reader = response.body_mut().as_reader();
    let mut progress_reader = ProgressReader {
        inner: reader,
        cancel,
        bytes: 0,
        total: content_len,
        last_reported: 0,
        on_progress: &mut on_progress,
    };

    write_validated_demo(&mut progress_reader, is_gzip_url, dest_dem)
}

/// Imports a manually downloaded `.dem` or `.dem.gz` file into `dest_dem`,
/// verifying gzip header if compressed and `PBDEMS2\0` demo signature.
pub fn import_local_demo(src_path: &Path, dest_dem: &Path) -> Result<PathBuf, String> {
    if !src_path.is_file() {
        return Err("Seçilen demo dosyası bulunamadı.".to_string());
    }
    if let Some(parent) = dest_dem.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Hedef demo klasörü oluşturulamadı: {e}"))?;
    }

    let mut file = File::open(src_path)
        .map_err(|e| format!("Demo dosyası açılamadı: {e}"))?;
    let mut prefix = [0u8; 2];
    let read_prefix = file.read(&mut prefix).unwrap_or(0);
    let is_gzip = (read_prefix == 2 && prefix == [0x1F, 0x8B])
        || src_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gz"));

    drop(file);
    let f = File::open(src_path).map_err(|e| format!("Demo dosyası okunamadı: {e}"))?;
    let mut reader = BufReader::with_capacity(64 * 1024, f);
    write_validated_demo(&mut reader, is_gzip, dest_dem)
}

fn write_validated_demo<R: Read>(
    source: &mut R,
    gzip: bool,
    dest_dem: &Path,
) -> Result<PathBuf, String> {
    let part_path = PathBuf::from(format!("{}.part", dest_dem.to_string_lossy()));
    let _ = fs::remove_file(&part_path);
    let mut guard = PartCleanupGuard::new(part_path.clone());

    let out_file = File::create(&part_path)
        .map_err(|e| format!("Geçici demo dosyası oluşturulamadı: {e}"))?;
    let mut writer = BufWriter::with_capacity(64 * 1024, out_file);

    if gzip {
        let mut decoder = GzDecoder::new(source);
        copy_bounded(&mut decoder, &mut writer, MAX_DEMO_BYTES)?;
    } else {
        copy_bounded(source, &mut writer, MAX_DEMO_BYTES)?;
    }

    writer
        .flush()
        .map_err(|e| format!("Demo dosyası diske kaydedilemedi: {e}"))?;
    drop(writer);

    let mut check = File::open(&part_path)
        .map_err(|e| format!("Demo başlığı doğrulanamadı: {e}"))?;
    let mut magic = [0u8; 8];
    if check.read_exact(&mut magic).is_err() || &magic != DEMO_MAGIC {
        return Err("Dosya geçerli bir CS2 demosu değil (PBDEMS2 başlığı uyuşmuyor).".to_string());
    }
    drop(check);

    if dest_dem.exists() {
        let _ = fs::remove_file(dest_dem);
    }
    fs::rename(&part_path, dest_dem)
        .map_err(|e| format!("Demo dosyası hedefe taşınamadı: {e}"))?;
    guard.disarm();
    Ok(dest_dem.to_path_buf())
}

fn copy_bounded<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    max_bytes: u64,
) -> Result<u64, String> {
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Demo akışı okunamadı: {e}"))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err("Demo 800 MB güvenlik sınırını aşıyor.".to_string());
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("Demo yazılamadı: {e}"))?;
    }
    Ok(total)
}

fn resolve_https_location(base: &str, location: &str) -> Result<String, String> {
    let loc = location.trim();
    if loc.starts_with("https://") {
        return Ok(loc.to_string());
    }
    if loc.starts_with("http://") {
        return Err("Güvenlik: FACEIT indirmesinde HTTP yönlendirmesi reddedildi.".to_string());
    }
    let after_scheme = base
        .strip_prefix("https://")
        .ok_or_else(|| "Geçersiz FACEIT URL'si.".to_string())?;
    let host_part = after_scheme.split('/').next().unwrap_or("");
    if loc.starts_with('/') {
        Ok(format!("https://{host_part}{loc}"))
    } else {
        let dir = base.rsplit_once('/').map(|(d, _)| d).unwrap_or(base);
        Ok(format!("{dir}/{loc}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    #[test]
    fn validates_faceit_ids_and_cdn_urls() {
        assert!(is_valid_faceit_match_id(
            "1-a1b2c3d4-e5f6-7890-abcd-ef1234567890"
        ));
        assert!(!is_valid_faceit_match_id("not-a-match"));

        assert!(is_allowed_faceit_demo_url(
            "https://demos-europe-west2-faceit-cdn.s3.eu-west-2.amazonaws.com/cs2/demo.dem.gz"
        ));
        assert!(is_allowed_faceit_demo_url(
            "https://demos.faceit.com/cs2/123.dem.gz"
        ));
        assert!(!is_allowed_faceit_demo_url(
            "http://demos.faceit.com/cs2/123.dem.gz"
        ));
        assert!(!is_allowed_faceit_demo_url("https://evil.example.com/demo.dem.gz"));
    }

    #[test]
    fn imports_gzipped_demo_and_validates_pbdems2_magic() {
        let tmp = std::env::temp_dir().join(format!(
            "tracer_faceit_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(1)
        ));
        fs::create_dir_all(&tmp).unwrap();

        let gz_path = tmp.join("faceit_sample.dem.gz");
        let dest_path = tmp.join("faceit_sample.dem");
        {
            let f = File::create(&gz_path).unwrap();
            let mut enc = GzEncoder::new(f, Compression::fast());
            enc.write_all(DEMO_MAGIC).unwrap();
            enc.write_all(b"FACEIT_PAYLOAD_DATA").unwrap();
            enc.finish().unwrap();
        }

        let imported = import_local_demo(&gz_path, &dest_path).unwrap();
        assert_eq!(imported, dest_path);
        let content = fs::read(&dest_path).unwrap();
        assert_eq!(&content[..8], DEMO_MAGIC);

        // Bad payload without PBDEMS2\0 must fail and leave no .part behind
        let bad_gz = tmp.join("bad.dem.gz");
        {
            let f = File::create(&bad_gz).unwrap();
            let mut enc = GzEncoder::new(f, Compression::fast());
            enc.write_all(b"INVALID_HEADER").unwrap();
            enc.finish().unwrap();
        }
        let bad_dest = tmp.join("bad.dem");
        assert!(import_local_demo(&bad_gz, &bad_dest).is_err());
        assert!(!bad_dest.exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
