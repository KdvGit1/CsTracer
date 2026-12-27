use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const RADAR_MANIFEST_JSON: &str = include_str!("../assets/maps/radar-manifest.json");

// Embedded PNG radar assets (all 27 files in assets/maps/*.png)
const PNG_AR_BAGGAGE: &[u8] = include_bytes!("../assets/maps/ar_baggage.png");
const PNG_AR_BAGGAGE_LOWER: &[u8] = include_bytes!("../assets/maps/ar_baggage_lower.png");
const PNG_AR_SHOOTS: &[u8] = include_bytes!("../assets/maps/ar_shoots.png");
const PNG_AR_SHOOTS_NIGHT: &[u8] = include_bytes!("../assets/maps/ar_shoots_night.png");
const PNG_CS_ITALY: &[u8] = include_bytes!("../assets/maps/cs_italy.png");
const PNG_CS_OFFICE: &[u8] = include_bytes!("../assets/maps/cs_office.png");
const PNG_CS_SHELTER: &[u8] = include_bytes!("../assets/maps/cs_shelter.png");
const PNG_DE_ANCIENT: &[u8] = include_bytes!("../assets/maps/de_ancient.png");
const PNG_DE_ANCIENT_NIGHT: &[u8] = include_bytes!("../assets/maps/de_ancient_night.png");
const PNG_DE_ANUBIS: &[u8] = include_bytes!("../assets/maps/de_anubis.png");
const PNG_DE_BOULDER: &[u8] = include_bytes!("../assets/maps/de_boulder.png");
const PNG_DE_CACHE: &[u8] = include_bytes!("../assets/maps/de_cache.png");
const PNG_DE_DEBRIS: &[u8] = include_bytes!("../assets/maps/de_debris.png");
const PNG_DE_DUST: &[u8] = include_bytes!("../assets/maps/de_dust.png");
const PNG_DE_DUST2: &[u8] = include_bytes!("../assets/maps/de_dust2.png");
const PNG_DE_ELDORADO: &[u8] = include_bytes!("../assets/maps/de_eldorado.png");
const PNG_DE_FACHWERK: &[u8] = include_bytes!("../assets/maps/de_fachwerk.png");
const PNG_DE_INFERNO: &[u8] = include_bytes!("../assets/maps/de_inferno.png");
const PNG_DE_MIRAGE: &[u8] = include_bytes!("../assets/maps/de_mirage.png");
const PNG_DE_NUKE: &[u8] = include_bytes!("../assets/maps/de_nuke.png");
const PNG_DE_NUKE_LOWER: &[u8] = include_bytes!("../assets/maps/de_nuke_lower.png");
const PNG_DE_OVERPASS: &[u8] = include_bytes!("../assets/maps/de_overpass.png");
const PNG_DE_POSEIDON: &[u8] = include_bytes!("../assets/maps/de_poseidon.png");
const PNG_DE_TRAIN: &[u8] = include_bytes!("../assets/maps/de_train.png");
const PNG_DE_TRAIN_LOWER: &[u8] = include_bytes!("../assets/maps/de_train_lower.png");
const PNG_DE_VERTIGO: &[u8] = include_bytes!("../assets/maps/de_vertigo.png");
const PNG_DE_VERTIGO_LOWER: &[u8] = include_bytes!("../assets/maps/de_vertigo_lower.png");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadarMapMeta {
    pub name: String,
    pub label: String,
    pub image: String,
    #[serde(rename = "posX")]
    pub pos_x: f32,
    #[serde(rename = "posY")]
    pub pos_y: f32,
    pub scale: f32,
    #[serde(rename = "lowerImage", default)]
    pub lower_image: Option<String>,
    #[serde(rename = "lowerMaxZ", default)]
    pub lower_max_z: Option<f32>,
}

static RADAR_MAPS: OnceLock<Vec<RadarMapMeta>> = OnceLock::new();

fn radar_maps_slice() -> &'static [RadarMapMeta] {
    RADAR_MAPS
        .get_or_init(|| {
            let parsed: BTreeMap<String, RadarMapMeta> =
                serde_json::from_str(RADAR_MANIFEST_JSON).unwrap_or_default();
            parsed.into_values().collect()
        })
        .as_slice()
}

/// Normalizes a CS2 map name from header/path/display label to lowercase map key.
pub fn normalize_radar_key(raw: &str) -> String {
    let base = raw
        .trim()
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let base = base
        .strip_suffix(".vpk")
        .or_else(|| base.strip_suffix(".bsp"))
        .unwrap_or(&base)
        .trim()
        .to_string();
    match base.as_str() {
        "dust ii" | "dust 2" | "dustii" => "de_dust2".to_string(),
        "el dorado" => "de_eldorado".to_string(),
        _ => base,
    }
}

/// Returns all radar map metadata entries loaded from the embedded manifest.
pub fn all_radar_maps() -> &'static [RadarMapMeta] {
    radar_maps_slice()
}

/// Looks up radar metadata by map name (`de_anubis`, `anubis`, `maps/de_anubis.vpk`, etc.).
pub fn get_radar_meta(map_name: &str) -> Option<&'static RadarMapMeta> {
    let key = normalize_radar_key(map_name);
    if key.is_empty() {
        return None;
    }
    let maps = radar_maps_slice();
    if let Some(m) = maps.iter().find(|m| m.name == key) {
        return Some(m);
    }
    for prefix in ["de_", "cs_", "ar_"] {
        let candidate = format!("{prefix}{key}");
        if let Some(m) = maps.iter().find(|m| m.name == candidate) {
            return Some(m);
        }
    }
    // Fallback: match by label (case-insensitive)
    maps.iter()
        .find(|m| m.label.to_ascii_lowercase() == key)
        .or_else(|| {
            // Strip trailing variant suffixes like _s2 or _vanity if present
            let stripped = key.trim_end_matches("_vanity");
            maps.iter().find(|m| m.name == stripped)
        })
}

fn png_by_asset_path(image_path: &str) -> Option<&'static [u8]> {
    let file = image_path.rsplit('/').next().unwrap_or(image_path);
    match file {
        "ar_baggage.png" => Some(PNG_AR_BAGGAGE),
        "ar_baggage_lower.png" => Some(PNG_AR_BAGGAGE_LOWER),
        "ar_shoots.png" => Some(PNG_AR_SHOOTS),
        "ar_shoots_night.png" => Some(PNG_AR_SHOOTS_NIGHT),
        "cs_italy.png" => Some(PNG_CS_ITALY),
        "cs_office.png" => Some(PNG_CS_OFFICE),
        "cs_shelter.png" => Some(PNG_CS_SHELTER),
        "de_ancient.png" => Some(PNG_DE_ANCIENT),
        "de_ancient_night.png" => Some(PNG_DE_ANCIENT_NIGHT),
        "de_anubis.png" => Some(PNG_DE_ANUBIS),
        "de_boulder.png" => Some(PNG_DE_BOULDER),
        "de_cache.png" => Some(PNG_DE_CACHE),
        "de_debris.png" => Some(PNG_DE_DEBRIS),
        "de_dust.png" => Some(PNG_DE_DUST),
        "de_dust2.png" => Some(PNG_DE_DUST2),
        "de_eldorado.png" => Some(PNG_DE_ELDORADO),
        "de_fachwerk.png" => Some(PNG_DE_FACHWERK),
        "de_inferno.png" => Some(PNG_DE_INFERNO),
        "de_mirage.png" => Some(PNG_DE_MIRAGE),
        "de_nuke.png" => Some(PNG_DE_NUKE),
        "de_nuke_lower.png" => Some(PNG_DE_NUKE_LOWER),
        "de_overpass.png" => Some(PNG_DE_OVERPASS),
        "de_poseidon.png" => Some(PNG_DE_POSEIDON),
        "de_train.png" => Some(PNG_DE_TRAIN),
        "de_train_lower.png" => Some(PNG_DE_TRAIN_LOWER),
        "de_vertigo.png" => Some(PNG_DE_VERTIGO),
        "de_vertigo_lower.png" => Some(PNG_DE_VERTIGO_LOWER),
        _ => None,
    }
}

/// Returns embedded PNG bytes for the given map (`lower_floor = true` selects the lower layer if one exists).
pub fn get_radar_png(map_name: &str, lower_floor: bool) -> Option<&'static [u8]> {
    let meta = get_radar_meta(map_name)?;
    if lower_floor {
        let lower_path = meta.lower_image.as_deref()?;
        png_by_asset_path(lower_path)
    } else {
        png_by_asset_path(&meta.image)
    }
}

/// Projects CS2 world coordinates `(x, y, z)` to normalized `[0.0..1.0]` radar `(u, v)`
/// coordinates plus `is_lower_floor`.
pub fn world_to_radar(x: f32, y: f32, z: f32, meta: &RadarMapMeta) -> (f32, f32, bool) {
    if !x.is_finite() || !y.is_finite() || !meta.scale.is_finite() || meta.scale <= 0.0 {
        return (0.0, 0.0, false);
    }
    let full_scale = meta.scale * 1024.0;
    let u = (x - meta.pos_x) / full_scale;
    let v = (meta.pos_y - y) / full_scale;
    let is_lower = match (&meta.lower_image, meta.lower_max_z) {
        (Some(_), Some(max_z)) if z.is_finite() => z < max_z,
        _ => false,
    };
    (u, v, is_lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_and_all_27_pngs_embedded() {
        let maps = all_radar_maps();
        assert_eq!(maps.len(), 23, "expected 23 maps in radar-manifest.json");
        let mut png_count = 0usize;
        for m in maps {
            let upper = get_radar_png(&m.name, false).expect("missing upper png");
            assert!(upper.starts_with(b"\x89PNG\r\n\x1a\n"));
            png_count += 1;
            if m.lower_image.is_some() {
                let lower = get_radar_png(&m.name, true).expect("missing lower png");
                assert!(lower.starts_with(b"\x89PNG\r\n\x1a\n"));
                png_count += 1;
            } else {
                assert!(get_radar_png(&m.name, true).is_none());
            }
        }
        assert_eq!(png_count, 27);
    }

    #[test]
    fn lookup_normalization_and_projection() {
        let anubis = get_radar_meta("maps/de_anubis.vpk").expect("anubis meta");
        assert_eq!(anubis.name, "de_anubis");
        assert_eq!(anubis.label, "Anubis");
        assert!(get_radar_meta("anubis").is_some());
        assert!(get_radar_meta("DE_DUST2").is_some());

        // Center of radar image (512, 512 in 1024px) corresponds to u=0.5, v=0.5
        let cx = anubis.pos_x + anubis.scale * 512.0;
        let cy = anubis.pos_y - anubis.scale * 512.0;
        let (u, v, lower) = world_to_radar(cx, cy, 0.0, anubis);
        assert!((u - 0.5).abs() < 1e-4);
        assert!((v - 0.5).abs() < 1e-4);
        assert!(!lower);

        let nuke = get_radar_meta("de_nuke").expect("nuke meta");
        let (_, _, upper_flag) = world_to_radar(0.0, 0.0, -200.0, nuke);
        let (_, _, lower_flag) = world_to_radar(0.0, 0.0, -600.0, nuke);
        assert!(!upper_flag);
        assert!(lower_flag);
    }
}
