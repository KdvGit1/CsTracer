use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const GSI_CONFIG_FILENAME: &str = "gamestate_integration_tracer.cfg";
pub const GSI_CONFIG_PROFILE: &str = "performance-v2";
pub const DEFAULT_GSI_PORT: u16 = 43119;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GsiInstallStatus {
    pub installed: bool,
    pub valid: bool,
    pub performance_optimized: bool,
    pub cfg_path: Option<PathBuf>,
    pub cfg_dir: Option<PathBuf>,
    pub replays_dir: Option<PathBuf>,
    pub message: String,
}

pub fn build_gsi_config_content(port: u16) -> String {
    let effective_port = if port == 0 { DEFAULT_GSI_PORT } else { port };
    format!(
        "\"TRACER CS2 Realtime Coach {GSI_CONFIG_PROFILE}\"\n\
{{\n\
    \"uri\" \"http://127.0.0.1:{effective_port}/gsi\"\n\
    \"timeout\" \"5.0\"\n\
    \"buffer\"  \"0.1\"\n\
    \"throttle\" \"0.1\"\n\
    \"heartbeat\" \"2.0\"\n\
    \"output\"\n\
    {{\n\
        \"precision_time\" \"1\"\n\
        \"precision_position\" \"1\"\n\
        \"precision_vector\" \"1\"\n\
    }}\n\
    \"data\"\n\
    {{\n\
        \"provider\"              \"1\"\n\
        \"map\"                   \"1\"\n\
        \"round\"                 \"1\"\n\
        \"player_id\"             \"1\"\n\
        \"player_state\"          \"1\"\n\
        \"player_weapons\"        \"1\"\n\
        \"player_match_stats\"    \"1\"\n\
        \"player_position\"       \"1\"\n\
        \"allplayers_id\"         \"1\"\n\
        \"allplayers_state\"      \"1\"\n\
        \"allplayers_weapons\"    \"1\"\n\
        \"bomb\"                  \"1\"\n\
        \"phase_countdowns\"      \"1\"\n\
    }}\n\
}}\n"
    )
}

fn normalize_cfg_text(content: &str) -> String {
    content.replace("\r\n", "\n").trim().to_string()
}

pub fn is_performance_gsi_config(content: &str, port: u16) -> bool {
    normalize_cfg_text(content) == normalize_cfg_text(&build_gsi_config_content(port))
}

#[cfg(target_os = "windows")]
fn read_registry_sz(hkey: windows_sys::Win32::System::Registry::HKEY, subkey: &str, value_name: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ,
        REG_VALUE_TYPE,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();

    let mut key: HKEY = std::ptr::null_mut();
    let open_res = unsafe { RegOpenKeyExW(hkey, subkey_w.as_ptr(), 0, KEY_READ, &mut key) };
    if open_res != ERROR_SUCCESS || key.is_null() {
        return None;
    }

    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
    let _guard = KeyGuard(key);

    let mut val_type: REG_VALUE_TYPE = 0;
    let mut byte_len: u32 = 0;
    let query_len = unsafe {
        RegQueryValueExW(
            key,
            value_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if query_len != ERROR_SUCCESS || byte_len == 0 || byte_len > 65536 {
        return None;
    }
    if val_type != REG_SZ && val_type != REG_EXPAND_SZ {
        return None;
    }

    let word_len = (byte_len as usize).div_ceil(2);
    let mut buf = vec![0u16; word_len];
    let mut actual_bytes = (word_len * 2) as u32;
    let query_data = unsafe {
        RegQueryValueExW(
            key,
            value_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            buf.as_mut_ptr() as *mut u8,
            &mut actual_bytes,
        )
    };
    if query_data != ERROR_SUCCESS {
        return None;
    }

    let used_words = ((actual_bytes as usize) / 2).min(buf.len());
    let decoded = String::from_utf16_lossy(&buf[..used_words]);
    let trimmed = decoded.trim_end_matches('\0').trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(target_os = "windows")]
pub fn find_steam_install_path() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let queries = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];

    for (hive, subkey, value) in queries {
        if let Some(raw) = read_registry_sz(hive, subkey, value) {
            let candidate = PathBuf::from(raw.replace('/', "\\"));
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
pub fn find_steam_install_path() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("HOME") {
        let candidates = [
            PathBuf::from(&home).join(".local/share/Steam"),
            PathBuf::from(&home).join(".steam/steam"),
            PathBuf::from(&home).join("Library/Application Support/Steam"),
        ];
        for c in candidates {
            if c.exists() {
                return Some(c);
            }
        }
    }
    None
}

/// Pure-Rust Valve KeyValues (`libraryfolders.vdf`) path extractor.
pub fn parse_library_folders_vdf(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();

    for line in content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") {
            let normalized = tokens[1].replace("\\\\", "\\");
            let pb = PathBuf::from(normalized.trim());
            let key = pb.to_string_lossy().to_ascii_lowercase();
            if !key.is_empty() && seen.insert(key) {
                paths.push(pb);
            }
        }
    }

    paths
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;

    for ch in line.chars() {
        if !in_quotes {
            if ch == '"' {
                in_quotes = true;
                current.clear();
            } else if ch == '/' && current.is_empty() {
                // Skip VDF comments when outside quotes
                break;
            }
            continue;
        }

        if escaped {
            match ch {
                '\\' => current.push('\\'),
                '"' => current.push('"'),
                'n' => current.push('\n'),
                't' => current.push('\t'),
                other => current.push(other),
            }
            escaped = false;
            continue;
        }

        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            in_quotes = false;
            out.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }

    out
}

fn collect_steam_library_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    let mut push_unique = |p: PathBuf| {
        let key = p.to_string_lossy().to_ascii_lowercase();
        if !key.is_empty() && seen.insert(key) {
            roots.push(p);
        }
    };

    if let Some(steam_root) = find_steam_install_path() {
        push_unique(steam_root.clone());
        let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(vdf) = fs::read_to_string(&vdf_path) {
            for lib in parse_library_folders_vdf(&vdf) {
                if lib.exists() {
                    push_unique(lib);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for drive in ["C", "D", "E", "F", "G", "Z"] {
            for sub in [
                "Program Files (x86)\\Steam",
                "Program Files\\Steam",
                "SteamLibrary",
                "Steam",
                "Games\\Steam",
                "Oyunlar\\Steam",
            ] {
                let candidate = PathBuf::from(format!("{drive}:\\{sub}"));
                if candidate.exists() {
                    let vdf = candidate.join("steamapps").join("libraryfolders.vdf");
                    if let Ok(content) = fs::read_to_string(&vdf) {
                        for lib in parse_library_folders_vdf(&content) {
                            if lib.exists() {
                                push_unique(lib);
                            }
                        }
                    }
                    push_unique(candidate);
                }
            }
        }
    }

    roots
}

fn resolve_override_csgo_subdir(override_path: &str, leaf: &str) -> Option<PathBuf> {
    let trimmed = override_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw = PathBuf::from(trimmed);
    let base = if raw
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cfg"))
    {
        raw.parent()?.to_path_buf()
    } else {
        raw
    };

    let file_name = base
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if file_name == leaf {
        return Some(base);
    }
    if file_name == "cfg" && leaf == "replays" {
        return base.parent().map(|p| p.join("replays"));
    }
    if file_name == "replays" && leaf == "cfg" {
        return base.parent().map(|p| p.join("cfg"));
    }
    if file_name == "csgo" {
        return Some(base.join(leaf));
    }
    if file_name == "game" {
        return Some(base.join("csgo").join(leaf));
    }

    let direct_game = base.join("game").join("csgo").join(leaf);
    if direct_game.exists() || leaf == "cfg" {
        return Some(direct_game);
    }
    Some(base)
}

pub fn find_cs2_cfg_dirs(override_path: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();

    let mut push_existing = |p: PathBuf| {
        if p.is_dir() {
            let key = p.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                dirs.push(p);
            }
        }
    };

    if let Some(custom_cfg) = resolve_override_csgo_subdir(override_path, "cfg") {
        push_existing(custom_cfg);
    }

    for lib in collect_steam_library_roots() {
        for game_folder in ["Counter-Strike Global Offensive", "Counter-Strike 2"] {
            push_existing(
                lib.join("steamapps")
                    .join("common")
                    .join(game_folder)
                    .join("game")
                    .join("csgo")
                    .join("cfg"),
            );
        }
    }

    dirs
}

pub fn find_cs2_replays_dirs(override_path: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();

    let mut push_existing = |p: PathBuf| {
        if p.is_dir() {
            let key = p.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                dirs.push(p);
            }
        }
    };

    if let Some(custom_replays) = resolve_override_csgo_subdir(override_path, "replays") {
        push_existing(custom_replays);
    }

    for lib in collect_steam_library_roots() {
        for game_folder in ["Counter-Strike Global Offensive", "Counter-Strike 2"] {
            push_existing(
                lib.join("steamapps")
                    .join("common")
                    .join(game_folder)
                    .join("game")
                    .join("csgo")
                    .join("replays"),
            );
        }
    }

    dirs
}

pub fn check_gsi_status(override_path: &str, port: u16) -> GsiInstallStatus {
    let effective_port = if port == 0 { DEFAULT_GSI_PORT } else { port };
    let expected_127 = format!("127.0.0.1:{effective_port}/gsi");
    let expected_localhost = format!("localhost:{effective_port}/gsi");

    let cfg_dirs = find_cs2_cfg_dirs(override_path);
    let replays_dir = find_cs2_replays_dirs(override_path).into_iter().next();

    if cfg_dirs.is_empty() {
        // Check if user explicitly supplied a direct cfg file path that exists
        if !override_path.trim().is_empty() {
            let raw = PathBuf::from(override_path.trim());
            if raw.is_file() {
                if let Ok(content) = fs::read_to_string(&raw) {
                    let valid = content.contains(&expected_127) || content.contains(&expected_localhost);
                    let perf = valid && is_performance_gsi_config(&content, effective_port);
                    return GsiInstallStatus {
                        installed: true,
                        valid,
                        performance_optimized: perf,
                        cfg_path: Some(raw.clone()),
                        cfg_dir: raw.parent().map(Path::to_path_buf),
                        replays_dir,
                        message: if valid {
                            "CS2 GSI entegrasyonu özel dosya yolunda etkin.".to_string()
                        } else {
                            "GSI dosyası bulundu ancak port ayarı farklı.".to_string()
                        },
                    };
                }
            }
        }

        return GsiInstallStatus {
            installed: false,
            valid: false,
            performance_optimized: false,
            cfg_path: None,
            cfg_dir: None,
            replays_dir,
            message: "CS2 cfg klasörü otomatik bulunamadı. Ayarlardan CS2 yolunu elle seçebilirsin."
                .to_string(),
        };
    }

    // Prefer a directory where GSI is already installed if multiple libraries exist
    for cfg_dir in &cfg_dirs {
        let target_file = cfg_dir.join(GSI_CONFIG_FILENAME);
        if target_file.is_file() {
            return match fs::read_to_string(&target_file) {
                Ok(content) => {
                    let valid =
                        content.contains(&expected_127) || content.contains(&expected_localhost);
                    let performance_optimized =
                        valid && is_performance_gsi_config(&content, effective_port);
                    let message = if performance_optimized {
                        format!(
                            "CS2 GSI entegrasyonu aktif (127.0.0.1:{effective_port}, {GSI_CONFIG_PROFILE})."
                        )
                    } else if valid {
                        "CS2 GSI entegrasyonu aktif; performans profiline güncellenebilir."
                            .to_string()
                    } else {
                        format!(
                            "GSI yapılandırma dosyası bulundu ancak {effective_port} portuyla eşleşmiyor."
                        )
                    };
                    GsiInstallStatus {
                        installed: true,
                        valid,
                        performance_optimized,
                        cfg_path: Some(target_file),
                        cfg_dir: Some(cfg_dir.clone()),
                        replays_dir: cfg_dir
                            .parent()
                            .map(|p| p.join("replays"))
                            .filter(|p| p.is_dir())
                            .or(replays_dir),
                        message,
                    }
                }
                Err(err) => GsiInstallStatus {
                    installed: true,
                    valid: false,
                    performance_optimized: false,
                    cfg_path: Some(target_file),
                    cfg_dir: Some(cfg_dir.clone()),
                    replays_dir,
                    message: format!("GSI dosyası okunamadı: {err}"),
                },
            };
        }
    }

    let primary_cfg_dir = cfg_dirs[0].clone();
    GsiInstallStatus {
        installed: false,
        valid: false,
        performance_optimized: false,
        cfg_path: Some(primary_cfg_dir.join(GSI_CONFIG_FILENAME)),
        cfg_dir: Some(primary_cfg_dir.clone()),
        replays_dir: primary_cfg_dir
            .parent()
            .map(|p| p.join("replays"))
            .filter(|p| p.is_dir())
            .or(replays_dir),
        message: "CS2 bulundu, ancak TRACER GSI yapılandırma dosyası henüz kurulmadı."
            .to_string(),
    }
}

pub fn install_gsi_config(override_path: &str, port: u16) -> Result<PathBuf, String> {
    let effective_port = if port == 0 { DEFAULT_GSI_PORT } else { port };
    let target_dir = if !override_path.trim().is_empty() {
        resolve_override_csgo_subdir(override_path, "cfg")
            .ok_or_else(|| "Geçersiz CS2 yapılandırma yolu.".to_string())?
    } else {
        find_cs2_cfg_dirs("")
            .into_iter()
            .next()
            .ok_or_else(|| {
                "CS2 kurulumu bulunamadı. Ayarlardan CS2 veya game/csgo/cfg klasörünü belirtin."
                    .to_string()
            })?
    };

    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("CS2 cfg klasörü oluşturulamadı: {e}"))?;

    let target_file = target_dir.join(GSI_CONFIG_FILENAME);
    let content = build_gsi_config_content(effective_port);

    // Atomic temp write then rename when possible
    let tmp_file = target_dir.join(format!("{GSI_CONFIG_FILENAME}.tmp"));
    fs::write(&tmp_file, content.as_bytes())
        .map_err(|e| format!("GSI yapılandırması yazılamadı: {e}"))?;
    if let Err(err) = fs::rename(&tmp_file, &target_file) {
        let _ = fs::remove_file(&tmp_file);
        fs::write(&target_file, content.as_bytes())
            .map_err(|e| format!("GSI dosyası kaydedilemedi ({err}): {e}"))?;
    }

    Ok(target_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_libraryfolders_vdf_cleanly() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"        "C:\\Program Files (x86)\\Steam"
        "label"       ""
    }
    "1"
    {
        "path"        "D:\\SteamLibrary"
        "apps"
        {
            "730"     "38000000000"
        }
    }
}
"#;
        let parsed = parse_library_folders_vdf(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], PathBuf::from(r"C:\Program Files (x86)\Steam"));
        assert_eq!(parsed[1], PathBuf::from(r"D:\SteamLibrary"));
    }

    #[test]
    fn installs_and_verifies_gsi_cfg_in_temp_dir() {
        let tmp = std::env::temp_dir().join(format!(
            "tracer_gsi_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(1)
        ));
        let cfg_dir = tmp.join("game").join("csgo").join("cfg");
        fs::create_dir_all(&cfg_dir).unwrap();

        let installed_path = install_gsi_config(&tmp.to_string_lossy(), 43119).unwrap();
        assert!(installed_path.is_file());
        let text = fs::read_to_string(&installed_path).unwrap();
        assert!(text.contains("http://127.0.0.1:43119/gsi"));
        assert!(text.contains("\"timeout\" \"5.0\""));
        assert!(text.contains("\"buffer\"  \"0.1\""));
        assert!(text.contains("\"throttle\" \"0.1\""));
        assert!(text.contains("\"heartbeat\" \"2.0\""));

        let status = check_gsi_status(&cfg_dir.to_string_lossy(), 43119);
        assert!(status.installed);
        assert!(status.valid);
        assert!(status.performance_optimized);

        let _ = fs::remove_dir_all(&tmp);
    }
}
