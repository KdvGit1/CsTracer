use crate::integrations::dpapi::{base64_decode, base64_encode};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;

const DEVICE_FRIENDLY_NAME: &str = "TRACER CS2 Coach";
const PLATFORM_TYPE_WEB_BROWSER: u32 = 2;
const WEBSITE_ID_COMMUNITY: &str = "Community";
const MAX_AUTH_BODY_BYTES: u64 = 2 * 1024 * 1024;
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 TRACER/2.0";

const URL_BEGIN_QR: &str =
    "https://api.steampowered.com/IAuthenticationService/BeginAuthSessionViaQR/v1/?format=json";
const URL_POLL_QR: &str =
    "https://api.steampowered.com/IAuthenticationService/PollAuthSessionStatus/v1/?format=json";
const URL_GENERATE_ACCESS_TOKEN: &str =
    "https://api.steampowered.com/IAuthenticationService/GenerateAccessTokenForApp/v1/?format=json";
const URL_FINALIZE_LOGIN: &str = "https://login.steampowered.com/jwt/finalizelogin";
const REDIR_COMMUNITY_HOME: &str = "https://steamcommunity.com/login/home/?goto=";

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct SteamQrSession {
    pub client_id: u64,
    pub request_id: Vec<u8>,
    pub challenge_url: String,
    pub interval_secs: f32,
}

#[derive(Debug, Clone)]
pub struct SteamWebCookies {
    pub steam_id_64: String,
    pub account_name: String,
    pub cookie_header: String,
    pub steam_login_secure: String,
    pub session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrPollOutcome {
    Waiting,
    Scanned,
    Rotated {
        new_challenge_url: String,
    },
    Approved {
        refresh_token: String,
        access_token: Option<String>,
        account_name: String,
    },
    Expired,
}

// ---------------------------------------------------------------------------
// Minimal Pure-Rust Protobuf Wire Encoder
// ---------------------------------------------------------------------------

pub fn write_varint(buf: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
}

pub fn write_tag(buf: &mut Vec<u8>, field_number: u32, wire_type: u8) {
    let tag = ((field_number as u64) << 3) | u64::from(wire_type & 0x07);
    write_varint(buf, tag);
}

pub fn write_bytes(buf: &mut Vec<u8>, field_number: u32, data: &[u8]) {
    write_tag(buf, field_number, 2);
    write_varint(buf, data.len() as u64);
    buf.extend_from_slice(data);
}

pub fn write_string(buf: &mut Vec<u8>, field_number: u32, value: &str) {
    write_bytes(buf, field_number, value.as_bytes());
}

pub fn write_fixed64(buf: &mut Vec<u8>, field_number: u32, value: u64) {
    write_tag(buf, field_number, 1);
    buf.extend_from_slice(&value.to_le_bytes());
}

fn write_varint_field(buf: &mut Vec<u8>, field_number: u32, value: u64) {
    write_tag(buf, field_number, 0);
    write_varint(buf, value);
}

/// Encodes `CAuthentication_BeginAuthSessionViaQR_Request`.
pub fn encode_begin_qr_request(device_name: &str, platform_type: u32, website_id: &str) -> Vec<u8> {
    let mut submessage = Vec::with_capacity(device_name.len() + 8);
    write_string(&mut submessage, 1, device_name);
    write_varint_field(&mut submessage, 2, u64::from(platform_type));

    let mut out = Vec::with_capacity(device_name.len() + submessage.len() + website_id.len() + 16);
    write_string(&mut out, 1, device_name);
    write_varint_field(&mut out, 2, u64::from(platform_type));
    write_bytes(&mut out, 3, &submessage);
    write_string(&mut out, 4, website_id);
    out
}

/// Encodes `CAuthentication_PollAuthSessionStatus_Request`.
pub fn encode_poll_qr_request(client_id: u64, request_id: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + request_id.len());
    write_varint_field(&mut out, 1, client_id);
    write_bytes(&mut out, 2, request_id);
    out
}

/// Encodes `CAuthentication_AccessToken_GenerateForApp_Request`.
pub fn encode_generate_access_token_request(refresh_token: &str, steam_id: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(refresh_token.len() + 16);
    write_string(&mut out, 1, refresh_token);
    write_fixed64(&mut out, 2, steam_id);
    write_varint_field(&mut out, 3, 0); // k_ETokenRenewalType_None
    out
}

// ---------------------------------------------------------------------------
// Steam Authentication Web API Flow
// ---------------------------------------------------------------------------

fn build_auth_agent() -> Agent {
    Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent()
}

fn post_auth_protobuf(
    agent: &Agent,
    url: &str,
    proto_bytes: &[u8],
) -> Result<(u16, Option<i32>, Value), String> {
    let encoded_proto = base64_encode(proto_bytes);
    let body = format!(
        "input_protobuf_encoded={}&format=json",
        urlencoding::encode(&encoded_proto)
    );

    let mut resp = agent
        .post(url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("User-Agent", USER_AGENT)
        .send(body.as_bytes())
        .map_err(|e| format!("Steam kimlik doğrulama isteği başarısız: {e}"))?;

    let status = resp.status().as_u16();
    let eresult = resp
        .headers()
        .get("x-eresult")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i32>().ok());

    let text = resp
        .body_mut()
        .with_config()
        .limit(MAX_AUTH_BODY_BYTES)
        .read_to_string()
        .unwrap_or_default();

    let json = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)
    };

    Ok((status, eresult, json))
}

fn response_object(root: &Value) -> &Value {
    root.get("response").unwrap_or(root)
}

fn parse_u64_field(obj: &Value, key: &str) -> Option<u64> {
    let val = obj.get(key)?;
    if let Some(n) = val.as_u64() {
        return Some(n);
    }
    if let Some(s) = val.as_str() {
        return s.trim().parse::<u64>().ok();
    }
    None
}

fn parse_i64_value(val: &Value) -> Option<i64> {
    if let Some(n) = val.as_i64() {
        return Some(n);
    }
    if let Some(u) = val.as_u64() {
        return i64::try_from(u).ok();
    }
    if let Some(f) = val.as_f64() {
        return Some(f as i64);
    }
    if let Some(s) = val.as_str() {
        return s.trim().parse::<i64>().ok();
    }
    None
}

fn decode_base64_flexible(input: &str) -> Result<Vec<u8>, String> {
    let mut normalized: String = input
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();

    if normalized.is_empty() {
        return Ok(Vec::new());
    }

    match normalized.len() % 4 {
        0 => {}
        2 => normalized.push_str("=="),
        3 => normalized.push('='),
        _ => return Err("Geçersiz Base64 uzunluğu.".to_string()),
    }

    base64_decode(&normalized)
}

pub fn begin_qr_session() -> Result<SteamQrSession, String> {
    let agent = build_auth_agent();
    let payload = encode_begin_qr_request(
        DEVICE_FRIENDLY_NAME,
        PLATFORM_TYPE_WEB_BROWSER,
        WEBSITE_ID_COMMUNITY,
    );
    let (status, eresult, json) = post_auth_protobuf(&agent, URL_BEGIN_QR, &payload)?;

    if status == 429 || eresult == Some(84) {
        return Err("Steam QR isteği hız sınırına takıldı; kısa süre sonra deneyin.".to_string());
    }
    if let Some(code) = eresult {
        if code != 1 {
            return Err(format!("Steam QR oturumu başlatılamadı (EResult {code})."));
        }
    }
    if !(200..300).contains(&status) {
        return Err(format!("Steam QR oturumu başlatılamadı (HTTP {status})."));
    }

    let obj = response_object(&json);
    let client_id = parse_u64_field(obj, "client_id")
        .filter(|&id| id > 0)
        .ok_or_else(|| "Steam QR yanıtında client_id eksik.".to_string())?;

    let req_b64 = obj
        .get("request_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Steam QR yanıtında request_id eksik.".to_string())?;
    let request_id = decode_base64_flexible(req_b64)
        .map_err(|_| "Steam QR request_id çözümlenemedi.".to_string())?;
    if request_id.is_empty() {
        return Err("Steam QR yanıtında request_id boş geldi.".to_string());
    }

    let challenge_url = obj
        .get("challenge_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Steam QR yanıtında challenge_url eksik.".to_string())?
        .to_string();

    let interval_secs = obj
        .get("interval")
        .and_then(|v| {
            v.as_f64()
                .map(|f| f as f32)
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f32>().ok()))
        })
        .filter(|&secs| secs.is_finite() && secs >= 1.0)
        .unwrap_or(5.0);

    Ok(SteamQrSession {
        client_id,
        request_id,
        challenge_url,
        interval_secs,
    })
}

pub fn poll_qr_session(session: &mut SteamQrSession) -> Result<QrPollOutcome, String> {
    if session.client_id == 0 || session.request_id.is_empty() {
        return Err("Geçersiz Steam QR oturum durumu.".to_string());
    }

    let agent = build_auth_agent();
    let payload = encode_poll_qr_request(session.client_id, &session.request_id);
    let (status, eresult, json) = post_auth_protobuf(&agent, URL_POLL_QR, &payload)?;

    if matches!(eresult, Some(27) | Some(9) | Some(42)) {
        return Ok(QrPollOutcome::Expired);
    }
    if status == 429 || eresult == Some(84) {
        return Err("Steam QR durum kontrolü hız sınırına takıldı; biraz bekleyin.".to_string());
    }
    if let Some(code) = eresult {
        if code != 1 {
            return Err(format!("Steam QR durum kontrolü reddedildi (EResult {code})."));
        }
    }
    if !(200..300).contains(&status) {
        return Err(format!("Steam QR durum isteği başarısız (HTTP {status})."));
    }

    let obj = response_object(&json);

    if let Some(new_cid) = parse_u64_field(obj, "new_client_id").filter(|&id| id > 0) {
        session.client_id = new_cid;
    }

    if let Some(refresh_token) = obj
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let access_token = obj
            .get("access_token")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let account_name = obj
            .get("account_name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        return Ok(QrPollOutcome::Approved {
            refresh_token: refresh_token.to_string(),
            access_token,
            account_name,
        });
    }

    if let Some(new_url) = obj
        .get("new_challenge_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if new_url != session.challenge_url {
            session.challenge_url = new_url.to_string();
            return Ok(QrPollOutcome::Rotated {
                new_challenge_url: new_url.to_string(),
            });
        }
    }

    if obj
        .get("had_remote_interaction")
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        return Ok(QrPollOutcome::Scanned);
    }

    Ok(QrPollOutcome::Waiting)
}

/// Decodes a JWT payload and returns `(sub_steamid64, exp_unix_secs)`.
pub fn extract_jwt_claims(jwt: &str) -> Option<(String, i64)> {
    let mut parts = jwt.trim().split('.');
    let _header = parts.next()?;
    let payload_b64 = parts.next()?;
    let _sig = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    let raw = decode_base64_flexible(payload_b64).ok()?;
    let json: Value = serde_json::from_slice(&raw).ok()?;
    let sub = json
        .get("sub")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let exp = json.get("exp").and_then(parse_i64_value)?;
    Some((sub, exp))
}

pub fn generate_access_token(refresh_token: &str, steam_id_64: &str) -> Result<String, String> {
    let token = refresh_token.trim();
    if token.is_empty() {
        return Err("Steam refresh token boş.".to_string());
    }
    let sid_str = steam_id_64.trim();
    let sid_num = sid_str
        .parse::<u64>()
        .ok()
        .filter(|_| is_steam_id_64(sid_str))
        .ok_or_else(|| "Geçerli 17 haneli SteamID64 gerekli.".to_string())?;

    let agent = build_auth_agent();
    let payload = encode_generate_access_token_request(token, sid_num);
    let (status, eresult, json) =
        post_auth_protobuf(&agent, URL_GENERATE_ACCESS_TOKEN, &payload)?;

    if status == 401 || status == 403 || matches!(eresult, Some(15) | Some(17) | Some(27)) {
        return Err(
            "Steam refresh token süresi doldu veya iptal edildi; yeniden QR girişi yapın."
                .to_string(),
        );
    }
    if status == 429 || eresult == Some(84) {
        return Err("Steam erişim anahtarı yenileme hız sınırına takıldı.".to_string());
    }
    if let Some(code) = eresult {
        if code != 1 {
            return Err(format!(
                "Steam erişim anahtarı oluşturulamadı (EResult {code})."
            ));
        }
    }
    if !(200..300).contains(&status) {
        return Err(format!(
            "Steam erişim anahtarı oluşturulamadı (HTTP {status})."
        ));
    }

    let obj = response_object(&json);
    let access_token = obj
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Steam yanıtında access_token bulunamadı.".to_string())?;

    Ok(access_token.to_string())
}

pub fn finalize_web_cookies(
    refresh_token: &str,
    steam_id_64_hint: Option<&str>,
    account_name_hint: Option<&str>,
) -> Result<SteamWebCookies, String> {
    let token = refresh_token.trim();
    if token.is_empty() {
        return Err("Steam refresh token boş olamaz.".to_string());
    }

    let mut steam_id_64 = extract_jwt_claims(token)
        .map(|(sub, _)| sub)
        .filter(|s| is_steam_id_64(s))
        .or_else(|| {
            steam_id_64_hint
                .map(str::trim)
                .filter(|s| is_steam_id_64(s))
                .map(ToOwned::to_owned)
        })
        .unwrap_or_default();

    let mut session_id = generate_session_id();
    let mut steam_login_secure: Option<String> = None;

    let agent = build_auth_agent();
    if let Ok((resolved_sid, set_login, set_sess)) =
        try_finalize_via_settoken(&agent, token, &session_id, &steam_id_64)
    {
        if is_steam_id_64(&resolved_sid) {
            steam_id_64 = resolved_sid;
        }
        if let Some(sess) = set_sess.filter(|s| !s.is_empty()) {
            session_id = sess;
        }
        if let Some(login) = set_login.filter(|s| !s.is_empty()) {
            steam_login_secure = Some(login);
        }
    }

    if steam_login_secure.is_none() {
        if !is_steam_id_64(&steam_id_64) {
            return Err(
                "Refresh token içinden geçerli SteamID64 çıkarılamadı.".to_string(),
            );
        }
        let access_token = generate_access_token(token, &steam_id_64)?;
        steam_login_secure = Some(format!("{steam_id_64}%7C%7C{access_token}"));
    }

    let steam_login_secure = steam_login_secure.unwrap_or_default();
    if !is_steam_id_64(&steam_id_64) {
        if let Some((sid_from_cookie, _)) = parse_steam_login_secure_parts(&steam_login_secure) {
            if is_steam_id_64(&sid_from_cookie) {
                steam_id_64 = sid_from_cookie;
            }
        }
    }
    if !is_steam_id_64(&steam_id_64) {
        return Err("SteamID64 doğrulanamadı.".to_string());
    }

    let cookie_header = format!("steamLoginSecure={steam_login_secure}; sessionid={session_id}");
    let account_name = account_name_hint.unwrap_or("").trim().to_string();

    Ok(SteamWebCookies {
        steam_id_64,
        account_name,
        cookie_header,
        steam_login_secure,
        session_id,
    })
}

fn try_finalize_via_settoken(
    agent: &Agent,
    refresh_token: &str,
    session_id: &str,
    steam_id_hint: &str,
) -> Result<(String, Option<String>, Option<String>), String> {
    let finalize_body = format!(
        "nonce={}&sessionid={}&redir={}",
        urlencoding::encode(refresh_token),
        urlencoding::encode(session_id),
        urlencoding::encode(REDIR_COMMUNITY_HOME)
    );

    let mut resp = agent
        .post(URL_FINALIZE_LOGIN)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Origin", "https://steamcommunity.com")
        .header("Referer", "https://steamcommunity.com/")
        .header("User-Agent", USER_AGENT)
        .send(finalize_body.as_bytes())
        .map_err(|e| format!("finalizelogin isteği başarısız: {e}"))?;

    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("finalizelogin HTTP {status} döndürdü."));
    }

    let body_text = resp
        .body_mut()
        .with_config()
        .limit(MAX_AUTH_BODY_BYTES)
        .read_to_string()
        .map_err(|e| format!("finalizelogin yanıtı okunamadı: {e}"))?;

    let json: Value = serde_json::from_str(&body_text)
        .map_err(|_| "finalizelogin geçerli JSON döndürmedi.".to_string())?;

    let resolved_sid = json
        .get("steamID")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| is_steam_id_64(s))
        .unwrap_or(steam_id_hint)
        .to_string();

    let transfers = json
        .get("transfer_info")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "finalizelogin transfer_info dizisi eksik.".to_string())?;

    let entry = transfers
        .iter()
        .find(|item| {
            item.get("url")
                .and_then(|u| u.as_str())
                .map(|u| is_allowed_community_settoken_url(u))
                .unwrap_or(false)
        })
        .ok_or_else(|| "steamcommunity.com/login/settoken transfer girişi bulunamadı.".to_string())?;

    let settoken_url = entry
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "settoken URL eksik.".to_string())?;

    let params_obj = entry
        .get("params")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "settoken parametreleri eksik.".to_string())?;

    let mut form_pairs: Vec<String> = Vec::with_capacity(params_obj.len() + 1);
    let mut has_steam_id = false;
    for (k, v) in params_obj {
        if k.eq_ignore_ascii_case("steamID") {
            has_steam_id = true;
        }
        let val_str = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => continue,
        };
        form_pairs.push(format!(
            "{}={}",
            urlencoding::encode(k),
            urlencoding::encode(&val_str)
        ));
    }
    if !has_steam_id && is_steam_id_64(&resolved_sid) {
        form_pairs.push(format!(
            "steamID={}",
            urlencoding::encode(&resolved_sid)
        ));
    }
    let settoken_body = form_pairs.join("&");

    let mut st_resp = agent
        .post(settoken_url)
        .header("Accept", "application/json, text/plain, */*")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Cookie", &format!("sessionid={session_id}"))
        .header("Origin", "https://steamcommunity.com")
        .header("Referer", "https://steamcommunity.com/")
        .header("User-Agent", USER_AGENT)
        .send(settoken_body.as_bytes())
        .map_err(|e| format!("settoken isteği başarısız: {e}"))?;

    let st_status = st_resp.status().as_u16();
    if !(200..400).contains(&st_status) {
        return Err(format!("settoken HTTP {st_status} döndürdü."));
    }

    let mut found_login_secure: Option<String> = None;
    let mut found_session_id: Option<String> = None;

    for hdr_val in st_resp.headers().get_all("set-cookie") {
        let Ok(raw) = hdr_val.to_str() else {
            continue;
        };
        let first_part = raw.split(';').next().unwrap_or("").trim();
        let Some((name, value)) = first_part.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("deleted") {
            continue;
        }
        if name.eq_ignore_ascii_case("steamLoginSecure") {
            found_login_secure = Some(value.to_string());
        } else if name.eq_ignore_ascii_case("sessionid") {
            found_session_id = Some(value.to_string());
        }
    }

    let _ = st_resp.body_mut().read_to_string();

    Ok((resolved_sid, found_login_secure, found_session_id))
}

/// Checks whether the `steamLoginSecure` JWT inside `cookie_header` is missing,
/// unreadable, or will expire within `margin_secs` seconds.
pub fn is_cookie_expiring_soon(cookie_header: &str, margin_secs: i64) -> bool {
    let Some(raw_val) = extract_cookie_value(cookie_header, "steamLoginSecure") else {
        return true;
    };
    let Some((_, token)) = parse_steam_login_secure_parts(&raw_val) else {
        return true;
    };
    let Some((_, exp)) = extract_jwt_claims(&token) else {
        return true;
    };

    let now = unix_secs_now();
    exp <= now.saturating_add(margin_secs)
}

fn extract_cookie_value(cookie_header: &str, target_name: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        let Some((name, value)) = trimmed.split_once('=') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case(target_name) {
            let cleaned = value.trim().trim_matches('"');
            if !cleaned.is_empty() {
                return Some(cleaned.to_string());
            }
        }
    }
    None
}

fn parse_steam_login_secure_parts(raw_value: &str) -> Option<(String, String)> {
    let decoded = urlencoding::decode(raw_value.trim())
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| raw_value.trim().to_string());
    let (sid, token) = decoded.split_once("||")?;
    let sid_t = sid.trim();
    let tok_t = token.trim();
    if sid_t.is_empty() || tok_t.is_empty() {
        return None;
    }
    Some((sid_t.to_string(), tok_t.to_string()))
}

fn is_allowed_community_settoken_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return false;
    };
    if authority.contains('@') || authority.contains(':') {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    let host_ok = host == "steamcommunity.com" || host.ends_with(".steamcommunity.com");
    let path_clean = path.split(['?', '#']).next().unwrap_or(path);
    host_ok && path_clean.eq_ignore_ascii_case("login/settoken")
}

fn is_steam_id_64(s: &str) -> bool {
    let t = s.trim();
    t.len() == 17 && t.starts_with("7656119") && t.bytes().all(|b| b.is_ascii_digit())
}

fn generate_session_id() -> String {
    let now_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517c_c1b7_2722_0a95);
    let seq = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stack_addr = (&seq as *const u64) as usize as u64;
    let pid = u64::from(std::process::id());

    let mut s1 = splitmix64(now_nanos ^ stack_addr ^ (seq.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
    let mut s2 = splitmix64(s1 ^ pid.rotate_left(17) ^ now_nanos.rotate_right(13));
    if s1 == 0 {
        s1 = 0xA5A5_5A5A_0123_4567;
    }
    if s2 == 0 {
        s2 = 0x89AB_CDEF_7654_3210;
    }

    let mut bytes = [0u8; 12];
    bytes[..8].copy_from_slice(&s1.to_le_bytes());
    bytes[8..12].copy_from_slice(&s2.to_le_bytes()[..4]);

    let mut hex = String::with_capacity(24);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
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

    fn make_test_jwt(sub: &str, exp: i64) -> String {
        let header = base64_encode(br#"{"typ":"JWT","alg":"EdDSA"}"#)
            .trim_end_matches('=')
            .replace('+', "-")
            .replace('/', "_");
        let payload_json = format!(r#"{{"iss":"steam","sub":"{sub}","exp":{exp}}}"#);
        let payload = base64_encode(payload_json.as_bytes())
            .trim_end_matches('=')
            .replace('+', "-")
            .replace('/', "_");
        format!("{header}.{payload}.dGVzdHNpZw")
    }

    #[test]
    fn protobuf_wire_vectors_begin_poll_generate() {
        // BeginAuthSessionViaQR
        let begin = encode_begin_qr_request("TRACER CS2 Coach", 2, "Community");
        let mut expected_begin = Vec::new();
        // field 1: "TRACER CS2 Coach" (len 16)
        expected_begin.extend_from_slice(&[0x0A, 16]);
        expected_begin.extend_from_slice(b"TRACER CS2 Coach");
        // field 2: varint 2
        expected_begin.extend_from_slice(&[0x10, 0x02]);
        // field 3: submessage (field 1 string + field 2 varint 2 => 20 bytes)
        expected_begin.extend_from_slice(&[0x1A, 20, 0x0A, 16]);
        expected_begin.extend_from_slice(b"TRACER CS2 Coach");
        expected_begin.extend_from_slice(&[0x10, 0x02]);
        // field 4: "Community" (len 9)
        expected_begin.extend_from_slice(&[0x22, 9]);
        expected_begin.extend_from_slice(b"Community");
        assert_eq!(begin, expected_begin);

        // PollAuthSessionStatus
        let req_id = [0xDE, 0xAD, 0xBE, 0xEF];
        let poll = encode_poll_qr_request(300, &req_id);
        // field 1: client_id = 300 => varint [0xAC, 0x02]
        // field 2: bytes len 4 => [0x12, 0x04, 0xDE, 0xAD, 0xBE, 0xEF]
        assert_eq!(
            poll,
            vec![0x08, 0xAC, 0x02, 0x12, 0x04, 0xDE, 0xAD, 0xBE, 0xEF]
        );

        // GenerateAccessTokenForApp
        let sid: u64 = 76561198012345678;
        let gen = encode_generate_access_token_request("tok", sid);
        let mut expected_gen = Vec::new();
        expected_gen.extend_from_slice(&[0x0A, 3]);
        expected_gen.extend_from_slice(b"tok");
        expected_gen.push(0x11); // field 2, wire_type 1 (fixed64)
        expected_gen.extend_from_slice(&sid.to_le_bytes());
        expected_gen.extend_from_slice(&[0x18, 0x00]); // field 3, varint 0
        assert_eq!(gen, expected_gen);
    }

    #[test]
    fn jwt_claims_and_cookie_expiry_checks() {
        let now = unix_secs_now();
        let future_jwt = make_test_jwt("76561198994446136", now + 3600);
        let (sub, exp) = extract_jwt_claims(&future_jwt).expect("valid jwt");
        assert_eq!(sub, "76561198994446136");
        assert_eq!(exp, now + 3600);

        let valid_cookie = format!(
            "steamLoginSecure=76561198994446136%7C%7C{future_jwt}; sessionid=0123456789abcdef01234567"
        );
        assert!(!is_cookie_expiring_soon(&valid_cookie, 300));

        let near_jwt = make_test_jwt("76561198994446136", now + 120);
        let near_cookie = format!("steamLoginSecure=76561198994446136||{near_jwt}");
        assert!(is_cookie_expiring_soon(&near_cookie, 300));

        let expired_jwt = make_test_jwt("76561198994446136", now - 60);
        let expired_cookie = format!("steamLoginSecure=76561198994446136%7C%7C{expired_jwt}");
        assert!(is_cookie_expiring_soon(&expired_cookie, 0));

        assert!(is_cookie_expiring_soon("sessionid=abc", 300));
        assert!(extract_jwt_claims("not.a.valid_jwt").is_none());
    }

    #[test]
    fn session_id_is_24_lowercase_hex_chars() {
        let s1 = generate_session_id();
        let s2 = generate_session_id();
        assert_eq!(s1.len(), 24);
        assert_eq!(s2.len(), 24);
        assert!(s1.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        assert_ne!(s1, s2);
    }

    #[test]
    fn live_begin_qr_session_smoke() {
        match begin_qr_session() {
            Ok(mut session) => {
                println!(
                    "Live Steam QR challenge_url={}, client_id={}, interval={}s",
                    session.challenge_url, session.client_id, session.interval_secs
                );
                assert!(session.client_id > 0);
                assert!(!session.request_id.is_empty());
                assert!(session.challenge_url.starts_with("https://"));
                if let Ok(outcome) = poll_qr_session(&mut session) {
                    assert!(matches!(
                        outcome,
                        QrPollOutcome::Waiting | QrPollOutcome::Rotated { .. }
                    ));
                }
            }
            Err(err) => {
                if err.contains("başarısız") || err.contains("hız sınırına") {
                    println!("Live Steam QR skipped/offline: {err}");
                } else {
                    panic!("Unexpected live_begin_qr_session_smoke failure: {err}");
                }
            }
        }
    }
}
