/// Map callout normalization, zone translation, and lane/site classification.
///
/// Mirrors TRACER's existing zone semantics (`companion/squad/maps.mjs` and
/// `companion/analyze.mjs`) in pure Rust with zero heap churn on hot paths.

/// Normalizes a map name to its lowercase canonical key without `de_`/`cs_`/`ar_`
/// prefix (e.g. `"maps/de_anubis.vpk"` -> `"anubis"`, `"de_dust2"` -> `"dust2"`).
pub fn normalize_map_key(raw: &str) -> String {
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
        .trim();
    let stripped = base
        .strip_prefix("de_")
        .or_else(|| base.strip_prefix("cs_"))
        .or_else(|| base.strip_prefix("ar_"))
        .unwrap_or(base);
    let compact: String = stripped
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .collect();
    if compact == "dustii" {
        "dust2".to_string()
    } else if compact.is_empty() || compact == "unknown" || compact == "bilinmeyen" {
        "unknown".to_string()
    } else {
        compact
    }
}

/// Formats and translates raw CS2 `m_szLastPlaceName` into clean Turkish/standard
/// callout labels matching TRACER conventions.
pub fn translate_zone(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Bilinmeyen bölge".to_string();
    }
    let key: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();

    let mapped = match key.as_str() {
        "shortstairs" | "catwalk" | "short" => Some("A Short"),
        "longdoors" => Some("Long Doors"),
        "longa" | "long" => Some("A Long"),
        "pit" => Some("Pit"),
        "bombsitea" | "asite" => Some("A Site"),
        "bombsiteb" | "bsite" => Some("B Site"),
        "aramp" => Some("A Ramp"),
        "tunnels" => Some("Tüneller"),
        "uppertunnel" | "uppertunnels" => Some("Upper Tunnels"),
        "lowertunnel" | "lowertunnels" => Some("Lower Tunnels"),
        "middledoors" | "middoors" => Some("Mid Doors"),
        "mid" | "middle" => Some("Mid"),
        "ctspawn" => Some("CT Spawn"),
        "tspawn" => Some("T Spawn"),
        "topofmid" | "topmid" => Some("Top Mid"),
        "secondmid" => Some("Second Mid"),
        "backofb" | "backofbsite" => Some("Back of B"),
        "tsideupper" => Some("T-Side Upper"),
        "ctsideupper" => Some("CT-Side Upper"),
        "tstairs" => Some("T Stairs"),
        _ => None,
    };

    if let Some(label) = mapped {
        return label.to_string();
    }

    // Split camelCase / PascalCase into readable words (e.g. "BombsiteA" -> "Bombsite A")
    let mut out = String::with_capacity(trimmed.len() + 4);
    let mut prev_lower = false;
    for ch in trimmed.chars() {
        if ch == '_' {
            out.push(' ');
            prev_lower = false;
            continue;
        }
        if prev_lower && ch.is_ascii_uppercase() {
            out.push(' ');
        }
        out.push(ch);
        prev_lower = ch.is_ascii_lowercase();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_spawn_or_unknown_zone(zone: &str) -> bool {
    let lower = zone.trim().to_ascii_lowercase();
    lower.is_empty() || lower.contains("spawn") || lower.contains("bilinmeyen")
}

/// Returns `Some("A")` or `Some("B")` when a zone explicitly refers to a bombsite.
pub fn site_of_zone(zone: &str) -> Option<&'static str> {
    let lower = zone.to_ascii_lowercase();
    let normalized: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.contains("a site")
        || normalized.contains("bombsite a")
        || normalized.contains("bombsitea")
    {
        return Some("A");
    }
    if normalized.contains("b site")
        || normalized.contains("bombsite b")
        || normalized.contains("bombsiteb")
    {
        return Some("B");
    }
    None
}

/// Classifies a zone into `"A"`, `"B"`, `"mid"`, `"ct"`, or `"t"` lane for a given map.
pub fn zone_lane(map_name: &str, zone: &str) -> Option<&'static str> {
    let lower = zone.to_ascii_lowercase();
    let norm: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if norm.is_empty() || norm == "bilinmeyen bölge" {
        return None;
    }
    if let Some(site) = site_of_zone(&norm) {
        return Some(site);
    }

    let map_key = normalize_map_key(map_name);
    let table: &[(&str, &[&str])] = match map_key.as_str() {
        "inferno" => &[
            ("A", &["apartments", "balcony", "pit", "graveyard", "library", "arch", "quad", "boiler", "short", "patio", "a site", "bombsite a"]),
            ("B", &["banana", "construction", "coffins", "dark", "new box", "fountain", "b site", "bombsite b", "sandbags", "car"]),
            ("mid", &["second mid", "top mid", "lower mid", "middle", "mid", "underpass", "bridge", "kitchen", "deck"]),
            ("ct", &["ct spawn", "ruins"]),
            ("t", &["t spawn", "tramp", "t ramp", "back alley", "alley", "upstairs"]),
        ],
        "mirage" => &[
            ("A", &["palace", "a ramp", "tetris", "jungle", "stairs", "firebox", "ticket", "sandwich", "a site", "bombsite a"]),
            ("B", &["apartments", "market", "kitchen", "bench", "van", "b site", "bombsite b", "b short", "shop"]),
            ("mid", &["middle", "top mid", "top of mid", "connector", "window", "catwalk", "underpass", "ladder", "short"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn", "tramp", "t ramp"]),
        ],
        "dust2" => &[
            ("A", &["a long", "long doors", "outside long", "pit", "a short", "catwalk", "a ramp", "extended a", "goose", "under a", "a site", "bombsite a"]),
            ("B", &["upper tunnels", "outside tunnel", "tunnel stairs", "tüneller", "b doors", "bdoors", "window", "hole", "b site", "bombsite b"]),
            ("mid", &["middle", "mid doors", "top mid", "lower tunnels", "xbox", "mid"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn", "tramp", "t ramp", "side"]),
        ],
        "nuke" => &[
            ("A", &["hut", "squeaky", "heaven", "rafters", "hell", "a site", "bombsite a", "mini", "roof"]),
            ("B", &["ramp", "secret", "decon", "vents", "b site", "bombsite b", "tüneller", "control"]),
            ("mid", &["lobby", "outside", "garage", "silo", "trophy", "vending"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "ancient" | "ancientnight" => &[
            ("A", &["a main", "donut", "temple", "a long", "a site", "bombsite a"]),
            ("B", &["b main", "cave", "lane", "pillars", "b site", "bombsite b"]),
            ("mid", &["middle", "mid", "elbow", "house"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "anubis" => &[
            ("A", &["canal", "walkway", "heaven", "a main", "a site", "bombsite a", "boat", "ruins"]),
            ("B", &["b main", "main", "bricks", "backof b", "back of b", "pillar", "b site", "bombsite b", "palace", "street"]),
            ("mid", &["middle", "mid doors", "bridge", "connector", "water", "mid"]),
            ("ct", &["ct spawn", "ct-side upper", "ctside upper"]),
            ("t", &["t spawn", "t-side upper", "tside upper", "t stairs", "tstairs", "t ramp"]),
        ],
        "overpass" => &[
            ("A", &["bathrooms", "a long", "long", "bank", "truck", "a site", "bombsite a"]),
            ("B", &["water", "short", "monster", "heaven", "pillar", "b site", "bombsite b"]),
            ("mid", &["connector", "fountain", "playground", "party"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "train" => &[
            ("A", &["ivy", "a main", "popdog", "a site", "bombsite a", "ladder room"]),
            ("B", &["b halls", "upper", "lower", "b site", "bombsite b"]),
            ("mid", &["connector", "alley"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        "vertigo" => &[
            ("A", &["a ramp", "sandbags", "a site", "bombsite a"]),
            ("B", &["stairs", "b site", "bombsite b", "b main"]),
            ("mid", &["mid", "middle", "elevator"]),
            ("ct", &["ct spawn"]),
            ("t", &["t spawn"]),
        ],
        _ => &[],
    };

    // Match longest keyword first so e.g. "second mid" matches "mid" rather than generic substrings.
    let mut best: Option<(usize, &'static str)> = None;
    for &(lane, keywords) in table {
        for &kw in keywords {
            if norm == kw || norm.contains(kw) {
                let len = kw.len();
                if best.is_none_or(|(best_len, _)| len > best_len) {
                    best = Some((len, lane));
                }
            }
        }
    }
    if let Some((_, lane)) = best {
        return Some(lane);
    }

    if norm.contains("spawn") {
        if norm.starts_with("t ") || norm.contains("t spawn") {
            return Some("t");
        }
        return Some("ct");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_translation_and_lanes() {
        assert_eq!(translate_zone("BombsiteA"), "A Site");
        assert_eq!(translate_zone("Walkway"), "Walkway");
        assert_eq!(translate_zone("CTSpawn"), "CT Spawn");
        assert_eq!(translate_zone(""), "Bilinmeyen bölge");

        assert_eq!(site_of_zone("A Site"), Some("A"));
        assert_eq!(site_of_zone("BombsiteB"), Some("B"));
        assert_eq!(site_of_zone("Middle"), None);

        assert_eq!(zone_lane("de_anubis", "Walkway"), Some("A"));
        assert_eq!(zone_lane("de_anubis", "Bridge"), Some("mid"));
        assert_eq!(zone_lane("de_inferno", "Second Mid"), Some("mid"));
        assert_eq!(zone_lane("de_inferno", "Banana"), Some("B"));
    }
}
