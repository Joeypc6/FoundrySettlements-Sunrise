use super::*;
use crate::core::claims::Claim;
use crate::core::permissions::Permissions;
use crate::core::sites::{COLONY_STYLES, Site, SiteKey, SiteState};
use std::path::Path;

fn claim_at(center: [i32; 3], radius: i32) -> Claim {
    Claim {
        owner: 1,
        perms: Permissions::default(),
        name: "Home".into(),
        hall: Some(center),
        center,
        radius,
        farming: 0,
        ores: 0,
        fully_abandoned: false,
    }
}

fn founded_colony(epoch: u32, n: u8, pos: [i32; 2], style: &str) -> Site {
    Site {
        key: SiteKey::Founded { epoch, n },
        pos,
        y: None,
        faction: 0,
        state: SiteState::Planned,
        name: "Oakhaven".to_owned(),
        style: style.to_owned(),
        population: 3.0,
        wealth: 0.0,
        tier: 0,
        last_tick: 0,
        ruined_at: None,
        built: 0,
        looted: Vec::new(),
    }
}

fn founded_camp(epoch: u32, n: u8, pos: [i32; 2], faction: u8, style: &str) -> Site {
    Site {
        key: SiteKey::Founded { epoch, n },
        pos,
        y: None,
        faction,
        state: SiteState::Planned,
        name: "Raider Hold".to_owned(),
        style: style.to_owned(),
        population: 2.0,
        wealth: 0.0,
        tier: 0,
        last_tick: 0,
        ruined_at: None,
        built: 0,
        looted: Vec::new(),
    }
}

#[test]
fn growth_threshold_and_cap() {
    assert_eq!(growth_threshold(0), 4.0);
    assert_eq!(growth_threshold(1), 8.0);
    assert_eq!(growth_threshold(2), 12.0);
    assert_eq!(growth_threshold(9), 40.0);

    let mut site = founded_colony(1, 0, [500, 500], "medieval_oak");
    assert!(needs_build(&site));

    apply_placed(&mut site, 0, 64);
    assert_eq!(site.state, SiteState::Inhabited);
    assert_eq!(site.built, 1);
    assert_eq!(site.y, Some(64));

    // Population 7.9 < 4 + 4*1 = 8.0 -> no growth yet.
    site.population = 7.9;
    assert!(!needs_build(&site));

    // Population 8.0 -> ready for piece 1.
    site.population = 8.0;
    assert!(needs_build(&site));

    // At MAX_COLONY_PIECES (10), never grows further.
    site.built = MAX_COLONY_PIECES;
    site.population = 100.0;
    assert!(!needs_build(&site));
}

#[test]
fn seed_sites_stay_untouched_while_planned_and_resettled_build() {
    // Normal worldgen seed site (Inhabited, built == 0) must not be overwritten.
    let mut seed_site = Site::new_seed(42, 0, 10, 10, "foundry_settlements:medieval_oak_colony", 100);
    seed_site.population = 20.0;
    assert_eq!(seed_site.state, SiteState::Inhabited);
    assert_eq!(seed_site.built, 0);
    assert!(!needs_build(&seed_site));

    // Once ruined and resettled (expansion sets Planned, built == 0), it rebuilds piece 0.
    seed_site.ruin(100_000);
    assert!(!needs_build(&seed_site));
    seed_site.state = SiteState::Planned;
    seed_site.ruined_at = None;
    seed_site.built = 0;
    seed_site.population = 3.0;
    assert!(needs_build(&seed_site));
}

#[test]
fn queue_is_nearest_first_and_respects_48_block_player_buffer() {
    let too_close = founded_colony(1, 0, [100, 100], "medieval_oak");
    let near = founded_colony(1, 1, [200, 100], "asian");
    let far = founded_colony(1, 2, [400, 100], "shire");

    let players = vec![[120, 64, 100]];
    let jobs = plan_queue(&[([0, 0], far), ([0, 0], too_close), ([0, 0], near)], &players);
    assert_eq!(jobs.len(), 2, "site within 48 blocks must be excluded");
    assert_eq!(jobs[0].key, SiteKey::Founded { epoch: 1, n: 1 }, "nearest eligible site first");
    assert_eq!(jobs[1].key, SiteKey::Founded { epoch: 1, n: 2 });
    assert!(jobs[0].is_initial);
}

#[test]
fn terrain_check_refuses_steep_slope_and_excess_water() {
    // Flat dry ground -> Ok.
    let flat = vec![Some(64); 25];
    assert_eq!(evaluate_terrain(&flat, &flat, false), TerrainVerdict::Ok { base_y: 64 });

    // Slope of exactly 6 blocks -> Ok.
    let mut slope6 = vec![Some(64); 25];
    slope6[0] = Some(70);
    assert_eq!(evaluate_terrain(&slope6, &slope6, false), TerrainVerdict::Ok { base_y: 64 });

    // Slope of 7 blocks -> Refused.
    let mut slope7 = vec![Some(64); 25];
    slope7[0] = Some(71);
    assert_eq!(evaluate_terrain(&slope7, &slope7, false), TerrainVerdict::Refused);

    // Water exactly 20% (5 of 25 columns) -> Ok.
    let mut ocean_ok = vec![Some(64); 25];
    for o in ocean_ok.iter_mut().take(5) {
        *o = Some(60);
    }
    assert_eq!(evaluate_terrain(&flat, &ocean_ok, false), TerrainVerdict::Ok { base_y: 64 });

    // Water 24% (6 of 25 columns) -> Refused.
    let mut ocean_bad = vec![Some(64); 25];
    for o in ocean_bad.iter_mut().take(6) {
        *o = Some(60);
    }
    assert_eq!(evaluate_terrain(&flat, &ocean_bad, false), TerrainVerdict::Refused);

    // Unloaded column -> Unloaded.
    let mut unloaded = flat.clone();
    unloaded[12] = None;
    assert_eq!(evaluate_terrain(&unloaded, &flat, false), TerrainVerdict::Unloaded);
}

#[test]
fn ship_terrain_requires_water() {
    let surface = vec![Some(63); 25];
    let dry = vec![Some(63); 25];
    assert_eq!(evaluate_terrain(&surface, &dry, true), TerrainVerdict::Refused);

    let mut ocean = vec![Some(63); 25];
    for o in ocean.iter_mut().take(15) {
        *o = Some(55);
    }
    assert_eq!(evaluate_terrain(&surface, &ocean, true), TerrainVerdict::Ok { base_y: 61 });
}

#[test]
fn rebuild_resumes_from_built_count_across_restart() {
    let mut site = founded_colony(2, 0, [600, 600], "caledonia");
    apply_placed(&mut site, 0, 70);
    site.population = 20.0;
    apply_placed(&mut site, 1, 70);
    apply_placed(&mut site, 2, 70);
    assert_eq!(site.built, 3);

    // Simulate save/load round-trip via JSON.
    let encoded = serde_json::to_string(&site).unwrap();
    let loaded: Site = serde_json::from_str(&encoded).unwrap();
    assert_eq!(loaded.built, 3);
    assert_eq!(loaded.state, SiteState::Inhabited);

    let jobs = plan_queue(&[([0, 0], loaded)], &[[700, 70, 600]]);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].piece_index, 3, "must resume at piece 3, not piece 0");
    assert_eq!(jobs[0].template_id, "foundry_settlements:faction_pieces/caledonia/guardtower1");
    assert!(!jobs[0].is_initial);
}

#[test]
fn repick_spot_finds_valid_alternative_respecting_spacing_and_claims() {
    let site = founded_colony(1, 0, [500, 500], "medieval_oak");
    let claims = vec![claim_at([500, 64, 500], 4)];
    let new_pos = repick_spot(12345, [0, 0], site.key, 0, &[], &[site.clone()], &claims, [0, 0]);
    let pos = new_pos.expect("expected a valid alternative spot in region [0, 0]");
    assert_ne!(pos, site.pos);
    assert!(expansion::spot_valid(pos, [0, 0], &[], &[], &claims, [0, 0]));
}

#[test]
fn all_faction_piece_templates_exist_on_disk() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/structure");
    let check_id = |id: &str| {
        let rel = id.strip_prefix("foundry_settlements:").expect("namespace");
        let path = base.join(format!("{rel}.nbt"));
        assert!(path.is_file(), "missing faction piece template: {}", path.display());
        let bytes = std::fs::read(&path).expect("read template");
        assert!(bytes.len() > 2 && bytes[0] == 0x1f && bytes[1] == 0x8b, "expected gzipped NBT: {}", path.display());
    };

    for &style in &COLONY_STYLES {
        let site = founded_colony(1, 0, [500, 500], style);
        for piece in 0..MAX_COLONY_PIECES {
            let id = template_id(&site, piece).expect("colony template id");
            check_id(&id);
        }
    }

    for &(faction, style, tier) in &[
        (5u8, "amazon_camp", 0u8),
        (6, "barbarian_camp", 0),
        (6, "barbarian_camp", 3),
        (7, "desert_camp", 0),
        (3, "ship", 0),
        (8, "ship", 0),
    ] {
        let mut site = founded_camp(1, 0, [500, 500], faction, style);
        site.tier = tier;
        let id = template_id(&site, 0).expect("camp template id");
        check_id(&id);
        assert!(template_id(&site, 1).is_none(), "camps only place one piece");
    }
}
