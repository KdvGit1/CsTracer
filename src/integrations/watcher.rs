use crate::gsi::integrator::find_cs2_replays_dirs;
use crate::model::DiscoveredDemo;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const DEMO_MAGIC: &[u8; 8] = b"PBDEMS2\0";

pub fn is_valid_cs2_demo(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 8];
    if file.read_exact(&mut header).is_err() {
        return false;
    }
    &header == DEMO_MAGIC
}

pub fn default_managed_demos_dir() -> PathBuf {
    let cwd_dir = PathBuf::from("data").join("recent_demos");
    if Path::new("data").is_dir() {
        return cwd_dir;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let exe_dir = parent.join("data").join("recent_demos");
            if parent.join("data").is_dir() {
                return exe_dir;
            }
            return exe_dir;
        }
    }
    cwd_dir
}

fn collect_managed_demo_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let dev_path = PathBuf::from(r"D:\CsTracker\data\recent_demos");
    if dev_path.is_dir() {
        dirs.push(dev_path);
    }
    let cwd_dir = PathBuf::from("data").join("recent_demos");
    if cwd_dir.is_dir() {
        dirs.push(cwd_dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let exe_dir = parent.join("data").join("recent_demos");
            if exe_dir.is_dir() {
                dirs.push(exe_dir);
            }
        }
    }
    dirs
}

fn normalize_path_key(path: &Path) -> String {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = target.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    #[cfg(target_os = "windows")]
    {
        stripped.replace('/', "\\").to_ascii_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        stripped.to_string()
    }
}

fn normalize_str_key(raw: &str) -> String {
    normalize_path_key(Path::new(raw.trim()))
}

pub fn infer_map_hint_from_filename(file_name: &str) -> Option<String> {
    let lower = file_name.to_ascii_lowercase();
    for (needle, map_id) in [
        ("mirage", "de_mirage"),
        ("inferno", "de_inferno"),
        ("dust2", "de_dust2"),
        ("dust_ii", "de_dust2"),
        ("ancient", "de_ancient"),
        ("anubis", "de_anubis"),
        ("nuke", "de_nuke"),
        ("cache", "de_cache"),
        ("overpass", "de_overpass"),
        ("train", "de_train"),
        ("vertigo", "de_vertigo"),
        ("office", "cs_office"),
        ("italy", "cs_italy"),
    ] {
        if lower.contains(needle) {
            return Some(map_id.to_string());
        }
    }
    None
}

pub fn discover_local_demos(
    extra_dirs: &[String],
    analyzed_paths: &HashSet<String>,
) -> Vec<DiscoveredDemo> {
    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    candidate_dirs.extend(find_cs2_replays_dirs(""));
    candidate_dirs.extend(collect_managed_demo_dirs());
    for raw in extra_dirs {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            candidate_dirs.push(PathBuf::from(trimmed));
        }
    }

    let normalized_analyzed: HashSet<String> = analyzed_paths
        .iter()
        .map(|s| normalize_str_key(s))
        .collect();

    let mut seen_dirs = HashSet::new();
    let mut seen_files = HashSet::new();
    let mut discovered = Vec::new();

    for dir in candidate_dirs {
        if !dir.is_dir() {
            continue;
        }
        let dir_key = normalize_path_key(&dir);
        if !seen_dirs.insert(dir_key) {
            continue;
        }

        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_dem = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dem"));
            if !is_dem {
                continue;
            }

            let file_key = normalize_path_key(&path);
            if !seen_files.insert(file_key.clone()) {
                continue;
            }

            if !is_valid_cs2_demo(&path) {
                continue;
            }

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let modified_unix = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("demo.dem")
                .to_string();
            let path_str = path.to_string_lossy().to_string();
            let analyzed = analyzed_paths.contains(&path_str)
                || normalized_analyzed.contains(&file_key);

            discovered.push(DiscoveredDemo {
                path: path_str,
                file_name: file_name.clone(),
                size_bytes: meta.len(),
                modified_unix,
                analyzed,
                map_hint: infer_map_hint_from_filename(&file_name),
            });
        }
    }

    discovered.sort_by(|a, b| {
        b.modified_unix
            .cmp(&a.modified_unix)
            .then_with(|| a.file_name.cmp(&b.file_name))
    });

    discovered
}

fn is_protected_cs2_replays_dir(dir: &Path) -> bool {
    for comp in dir.components() {
        let s = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if s == "replays"
            || s == "csgo"
            || s.contains("counter-strike global offensive")
            || s.contains("counter-strike 2")
        {
            return true;
        }
    }
    false
}

/// Keeps only the newest `limit` (clamped to `3..=50`) `.dem` files inside
/// TRACER's managed download folder. Never deletes user CS2 `replays/` folders.
pub fn enforce_retention(dir: &Path, limit: u32) -> Result<usize, String> {
    if is_protected_cs2_replays_dir(dir) {
        return Err(
            "Güvenlik: CS2'nin kendi replays klasöründe otomatik silme işlemi engellendi."
                .to_string(),
        );
    }
    if !dir.exists() {
        return Ok(0);
    }
    if !dir.is_dir() {
        return Err("Hedef yol bir klasör değil.".to_string());
    }

    let keep = limit.clamp(3, 50) as usize;
    let mut demos: Vec<(i64, PathBuf)> = Vec::new();

    let entries =
        fs::read_dir(dir).map_err(|e| format!("Demo klasörü okunamadı: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_dem = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dem"));
        if !is_dem {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i64)
            .unwrap_or(0);
        demos.push((modified, path));
    }

    if demos.len() <= keep {
        return Ok(0);
    }

    demos.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut removed = 0usize;
    for (_, old_path) in demos.into_iter().skip(keep) {
        if fs::remove_file(&old_path).is_ok() {
            removed += 1;
        }
    }

    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn validates_magic_header_and_discovers_demos() {
        let tmp = std::env::temp_dir().join(format!(
            "tracer_watcher_test_{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(1)
        ));
        fs::create_dir_all(&tmp).unwrap();

        let valid_demo = tmp.join("match_de_mirage_01.dem");
        let mut f = File::create(&valid_demo).unwrap();
        f.write_all(DEMO_MAGIC).unwrap();
        f.write_all(&[1, 2, 3, 4]).unwrap();

        let invalid_demo = tmp.join("corrupt_inferno.dem");
        fs::write(&invalid_demo, b"NOTADEMO123").unwrap();

        let extra = vec![tmp.to_string_lossy().to_string()];
        let mut analyzed = HashSet::new();
        analyzed.insert(valid_demo.to_string_lossy().to_string());

        let found = discover_local_demos(&extra, &analyzed);
        let match_item = found
            .iter()
            .find(|d| d.file_name == "match_de_mirage_01.dem")
            .expect("valid demo should be discovered");
        assert!(match_item.analyzed);
        assert_eq!(match_item.map_hint.as_deref(), Some("de_mirage"));
        assert!(!found.iter().any(|d| d.file_name == "corrupt_inferno.dem"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn retention_clamps_and_protects_replays_dir() {
        assert!(enforce_retention(Path::new(r"C:\Steam\csgo\replays"), 5).is_err());

        let tmp = std::env::temp_dir().join(format!(
            "tracer_retention_test_{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(2)
        ));
        fs::create_dir_all(&tmp).unwrap();
        for i in 0..5 {
            let p = tmp.join(format!("demo_{i}.dem"));
            fs::write(&p, DEMO_MAGIC).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }

        // Clamped minimum is 3 even when limit=1
        let removed = enforce_retention(&tmp, 1).unwrap();
        assert_eq!(removed, 2);
        let remaining = fs::read_dir(&tmp).unwrap().count();
        assert_eq!(remaining, 3);

        let _ = fs::remove_dir_all(&tmp);
    }
}
