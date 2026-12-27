pub mod duels;
pub mod economy;
pub mod metrics;
pub mod parser;
pub mod radar_data;
pub mod tside;

use crate::assets;
use crate::model::MatchRecord;
use std::path::Path;

/// Parses a CS2 `.dem` (or `.dem.bz2` / `.dem.gz`) file into a full `MatchRecord`.
pub fn parse_demo_file(
    path: &Path,
    progress: Option<&dyn Fn(f32, &str)>,
) -> Result<MatchRecord, String> {
    parser::parse_demo_file(path, progress)
}

/// Fast header-only scan returning the demo's `map_name` without full parsing.
pub fn quick_demo_map_hint(path: &Path) -> Option<String> {
    parser::quick_demo_map_hint(path)
}

/// Returns all radar map IDs supported by embedded radar assets.
pub fn list_supported_radar_maps() -> Vec<String> {
    assets::all_radar_maps()
        .iter()
        .map(|m| m.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{get_radar_meta, world_to_radar};

    #[test]
    fn supported_radar_maps_non_empty() {
        let maps = list_supported_radar_maps();
        assert!(maps.len() >= 23);
        assert!(maps.iter().any(|m| m == "de_anubis"));
    }

    #[test]
    fn parse_real_de_anubis_demo_and_verify_all_analytics() {
        let demo_path = Path::new(r"D:\CsTracker\data\recent_demos\003838656071958790695_1500629803.dem");
        if !demo_path.exists() {
            return;
        }

        let hint = quick_demo_map_hint(demo_path);
        assert_eq!(hint.as_deref(), Some("de_anubis"));

        let progress_steps = std::cell::RefCell::new(Vec::new());
        let cb = |p: f32, msg: &str| {
            progress_steps.borrow_mut().push((p, msg.to_string()));
        };
        let record = parse_demo_file(demo_path, Some(&cb)).expect("parse de_anubis demo");

        assert_eq!(record.map_name, "de_anubis");
        assert!(!progress_steps.borrow().is_empty());
        assert_eq!(record.ct_score, 13);
        assert_eq!(record.t_score, 3);
        assert_eq!(record.rounds.len(), 16);
        assert_eq!(record.players.len(), 10);
        assert!(record.kills.len() >= 100, "kills={}", record.kills.len());
        assert!((record.tick_rate - 64.0).abs() < 1.0);
        assert!(!record.duels.is_empty());
        assert!(!record.utility_events.is_empty());

        let meta = get_radar_meta(&record.map_name).expect("de_anubis radar meta");
        for k in &record.kills {
            let (au, av, _) = world_to_radar(k.attacker_pos[0], k.attacker_pos[1], k.attacker_pos[2], meta);
            let (vu, vv, _) = world_to_radar(k.victim_pos[0], k.victim_pos[1], k.victim_pos[2], meta);
            assert!((0.0..=1.0).contains(&au), "attacker u out of bounds: {au} pos={:?}", k.attacker_pos);
            assert!((0.0..=1.0).contains(&av), "attacker v out of bounds: {av} pos={:?}", k.attacker_pos);
            assert!((0.0..=1.0).contains(&vu), "victim u out of bounds: {vu} pos={:?}", k.victim_pos);
            assert!((0.0..=1.0).contains(&vv), "victim v out of bounds: {vv} pos={:?}", k.victim_pos);
        }

        for p in &record.players {
            assert!(p.rounds_played >= 12, "player {} rounds={}", p.name, p.rounds_played);
            assert!(p.rating_2_0 >= 0.0 && p.rating_2_0 < 3.5);
            assert!(p.rating_2_1 >= 0.0 && p.rating_2_1 < 3.5);
            assert!(p.kast_pct > 10.0 && p.kast_pct <= 100.0);
            assert!(p.adr > 10.0 && p.adr < 300.0);
            assert!(p.aim.counter_strafe_pct >= 0.0 && p.aim.counter_strafe_pct <= 100.0);
            if p.aim.head_error_samples > 0 {
                assert!(p.aim.head_error_deg > 0.0 && p.aim.head_error_deg < 30.0, "head_err={}", p.aim.head_error_deg);
            }
            assert_eq!(p.t_rules.len(), 10, "player {} missing T rules", p.name);
            assert!(!p.route_paths.is_empty());
            for rp in &p.route_paths {
                assert!(rp.points.len() <= 48);
                for pt in &rp.points {
                    let (u, v, _) = world_to_radar(pt.x, pt.y, pt.z, meta);
                    assert!((0.0..=1.0).contains(&u), "route u={u}");
                    assert!((0.0..=1.0).contains(&v), "route v={v}");
                }
            }
        }
    }
}

