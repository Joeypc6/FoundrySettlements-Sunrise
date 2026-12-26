//! FACTIONS-EVO 5.1, 5.2: the seed candidates and their owners.

use crate::core::factions::FactionKind;
use crate::core::sites::{self, JavaRandom, SETS, SiteKey};

#[test]
fn java_random_matches_java() {
    let mut zero = JavaRandom::new(0);
    assert_eq!([(); 5].map(|()| zero.next_int(100)), [60, 48, 29, 47, 15]);
    let mut answer = JavaRandom::new(42);
    assert_eq!([(); 5].map(|()| answer.next_int(10)), [0, 3, 8, 4, 0]);
}

#[test]
fn set_constants_match_json() {
    let files = [
        include_str!("../../../data/foundry_settlements/worldgen/structure_set/empty_colony.json"),
        include_str!("../../../data/foundry_settlements/worldgen/structure_set/amazon_camp.json"),
        include_str!("../../../data/foundry_settlements/worldgen/structure_set/barbarian_camp.json"),
        include_str!("../../../data/foundry_settlements/worldgen/structure_set/desert_camp.json"),
        include_str!("../../../data/foundry_settlements/worldgen/structure_set/ship.json"),
        include_str!("../../../data/foundry_settlements/worldgen/structure_set/settlement.json"),
    ];
    let tags = [
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/empty_colony.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/amazon_camp.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/barbarian_camp.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/desert_camp.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/ship.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/settlement.json"),
    ];
    assert_eq!(SETS.len(), files.len());
    for ((set, file), tag) in SETS.iter().zip(files).zip(tags) {
        let json: serde_json::Value = serde_json::from_str(file).unwrap();
        let p = &json["placement"];
        assert_eq!(p["type"], "minecraft:random_spread", "{}", set.name);
        assert_eq!([&p["spacing"], &p["separation"], &p["salt"]].map(|v| v.as_i64().unwrap()), [set.spacing, set.separation, set.salt].map(i64::from), "{}", set.name);
        let members: Vec<&str> = json["structures"].as_array().unwrap().iter().map(|s| s["structure"].as_str().unwrap()).collect();
        let tag: serde_json::Value = serde_json::from_str(tag).unwrap();
        let tagged: Vec<&str> = tag["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(tagged, members, "{}", set.name);
    }
}

#[test]
fn candidates_stay_in_their_cell_and_follow_the_seed() {
    for set in &SETS {
        for (rx, rz) in [(0, 0), (-1, 3), (200, -200)] {
            let [x, z] = sites::candidate(77, set, rx, rz);
            let limit = set.spacing - set.separation;
            assert!((0..limit).contains(&(x - rx * set.spacing)) && (0..limit).contains(&(z - rz * set.spacing)));
            assert_eq!(sites::candidate(77, set, rx, rz), [x, z]);
        }
        assert!((0..8).any(|r| sites::candidate(1, set, r, 0) != sites::candidate(2, set, r, 0)));
    }
}

#[test]
fn near_finds_the_candidate_a_player_stands_by_and_no_far_one() {
    let [cx, cz] = sites::candidate(5, &SETS[0], -2, 1);
    let c = sites::centre([cx, cz]);
    let key = SiteKey::Seed { set: 0, cx, cz };
    assert!(sites::near(5, [c[0] + 96, 64, c[1]], 96).contains(&key));
    assert!(!sites::near(5, [c[0] + 97, 64, c[1]], 96).contains(&key));
}

#[test]
fn nearest_held_skips_candidates_without_a_structure_or_a_holder() {
    let at = [0, 64, 0];
    let camps: Vec<[i32; 2]> = sites::near(5, at, 5000)
        .into_iter()
        .filter_map(|k| match k {
            SiteKey::Seed { set: 1, cx, cz } => Some([cx, cz]),
            _ => None,
        })
        .collect();
    let second = camps[1];
    let only_second = |_: &sites::SeedSet, c: [i32; 2]| (c == second).then(|| "foundry_settlements:amazon_camp".to_owned());
    assert_eq!(sites::nearest_held(5, 1, at, 5000, 0, only_second), Some((sites::centre(second), FactionKind::FierceTribe)));
    assert_eq!(sites::nearest_held(5, 1, at, 5000, 0, |_, _| None), None);
    assert_eq!(sites::nearest_held(5, 0, at, 5000, 0, |_, _| Some("foundry_settlements:shire_colony".into())), None);
}

#[test]
fn nearest_held_takes_the_nearer_camp_of_one_search_ring() {
    // `/locate` walks the ring from cell (-1, -1) and stops there; the marker is by distance.
    let west = sites::candidate(2, &SETS[2], -1, -1);
    let north = sites::candidate(2, &SETS[2], 0, -1);
    let both = |_: &sites::SeedSet, c: [i32; 2]| (c == west || c == north).then(|| "foundry_settlements:barbarian_camp".to_owned());
    assert_eq!(sites::nearest_held(2, 2, [0, 64, 0], 5000, 0, both), Some((sites::centre(north), FactionKind::Barbarians)));
}

#[test]
fn owners_follow_the_set_the_percent_and_the_seed() {
    let owner = |set: u8, structure: &str, percent: i32, cx: i32| sites::owner(9, set, cx, 4, structure, percent);
    assert_eq!(owner(1, "foundry_settlements:amazon_camp", 0, 1), Some(FactionKind::FierceTribe));
    assert_eq!(owner(2, "foundry_settlements:barbarian_camp", 0, 1), Some(FactionKind::Barbarians));
    assert_eq!(owner(3, "foundry_settlements:desert_camp", 0, 1), Some(FactionKind::DesertRaiders));
    let ships: Vec<_> = (0..40).map(|cx| owner(4, "foundry_settlements:ship", 0, cx).unwrap()).collect();
    assert!(ships.contains(&FactionKind::Pirates) && ships.contains(&FactionKind::Norsemen));
    let colony = "foundry_settlements:medieval_oak_colony";
    assert!((0..100).all(|cx| owner(0, colony, 0, cx).is_none()));
    let all: Vec<_> = (0..400).map(|cx| owner(0, colony, 100, cx).unwrap()).collect();
    for kind in [FactionKind::CivilSettlement, FactionKind::CivilGuild, FactionKind::RoughUnion, FactionKind::GentleTribe] {
        assert!(all.contains(&kind));
    }
    let tribal = |s: &str| (0..400).filter(|&cx| owner(0, s, 100, cx) == Some(FactionKind::GentleTribe)).count();
    assert!(tribal("foundry_settlements:shire_colony") > tribal(colony));
    let held = (0..1000).filter(|&cx| owner(0, colony, 70, cx).is_some()).count();
    assert!((640..760).contains(&held), "{held}");
    let name = sites::name(9, 0, 1, 4, FactionKind::CivilGuild);
    assert!(FactionKind::CivilGuild.names().contains(&name));
}

#[test]
fn random_spread_matches_vanilla_vectors() {
    let villages = sites::SeedSet { name: "villages", spacing: 34, separation: 8, salt: 10_387_312 };
    let pyramids = sites::SeedSet { name: "desert_pyramids", spacing: 32, separation: 8, salt: 14_357_617 };
    let pow2 = sites::SeedSet { name: "pow2_limit16", spacing: 24, separation: 8, salt: 12_345_678 };
    let vectors: [(&sites::SeedSet, i64, i32, i32, [i32; 2]); 12] = [
        (&villages, 0, 0, 0, [15, 2]),
        (&villages, 0, -1, 2, [-18, 69]),
        (&villages, 12_345, 3, -4, [119, -124]),
        (&villages, -4_172_144_997_902_289_642, 0, 0, [8, 22]),
        (&pyramids, 12_345, -2, -3, [-62, -93]),
        (&pow2, 987_654_321, -5, 7, [-120, 173]),
        (&SETS[0], 0, 0, 0, [19, 10]),
        (&SETS[0], 0, -1, -1, [-68, -51]),
        (&SETS[0], -4_172_144_997_902_289_642, 2, -3, [219, -280]),
        (&SETS[1], 42, 0, 0, [26, 22]),
        (&SETS[1], 42, -3, 4, [-140, 237]),
        (&SETS[4], -999_999_999_999, 5, -2, [278, -90]),
    ];
    for (set, seed, rx, rz, expected) in vectors {
        assert_eq!(sites::candidate(seed, set, rx, rz), expected, "{} seed={seed} ({rx},{rz})", set.name);
    }
}

#[test]
fn same_seed_same_sites_and_owners() {
    let seed = 0x1234_5678_9ABC_DEF0u64;
    let first = sites::region_candidates(seed as i64, [0, 0]);
    let second = sites::region_candidates(seed as i64, [0, 0]);
    assert_eq!(first, second);
    assert!(!first.is_empty());
    let build = |keys: &[SiteKey]| -> Vec<sites::Site> {
        keys.iter()
            .map(|&k| match k {
                SiteKey::Seed { set, cx, cz } => {
                    let s = if sites::is_colony_set(set) { "foundry_settlements:medieval_oak_colony" } else { SETS[usize::from(set)].name };
                    sites::Site::new_seed(seed, set, cx, cz, s, 70)
                }
                SiteKey::Founded { .. } | SiteKey::Outpost { .. } => unreachable!(),
            })
            .collect()
    };
    assert_eq!(build(&first), build(&second));
    assert_ne!(sites::region_candidates(seed as i64, [0, 0]), sites::region_candidates((seed ^ 1) as i64, [0, 0]));
}

#[test]
fn advance_is_composable() {
    use crate::core::evolution::DAY;
    let make = |set: u8, faction: FactionKind| sites::Site {
        key: SiteKey::Seed { set, cx: 10, cz: 20 },
        pos: sites::centre([10, 20]),
        faction: faction.slot(),
        state: sites::SiteState::Inhabited,
        population: 0.6 * sites::capacity(set == 0, 0),
        wealth: 0.0,
        tier: 0,
        last_tick: 0,
        ..sites::Site::default()
    };
    for (set, faction, mult) in [
        (0u8, FactionKind::CivilSettlement, 1.0),
        (0u8, FactionKind::GentleTribe, 1.25),
        (2u8, FactionKind::Barbarians, 1.0),
    ] {
        let mut whole = make(set, faction);
        let mut split = make(set, faction);
        let evo = 0.45;
        sites::advance_rate(&mut whole, 60 * DAY, evo, mult);
        for ticks in [5 * DAY, 12 * DAY + 12_000, 30 * DAY, 45 * DAY + 6_000, 60 * DAY] {
            sites::advance_rate(&mut split, ticks, evo, mult);
        }
        assert_eq!(whole.tier, split.tier);
        assert_eq!(whole.last_tick, split.last_tick);
        assert!((whole.population - split.population).abs() < 1e-4, "{} vs {}", whole.population, split.population);
        assert!((whole.wealth - split.wealth).abs() < 1e-2, "{} vs {}", whole.wealth, split.wealth);
    }
    let mut seed_site = sites::Site::new_seed(7, 0, 3, 4, "foundry_settlements:medieval_oak_colony", 100);
    assert!((seed_site.population - 0.6 * 12.0).abs() < 1e-5);
    assert_eq!(seed_site.last_tick, 0);
    sites::advance(&mut seed_site, 40 * DAY, 0.5);
    assert!(seed_site.population > 0.6 * 12.0);
    assert!(seed_site.wealth > 0.0);
    let tier_before = seed_site.tier;
    sites::advance(&mut seed_site, 50 * DAY, 0.0);
    assert_eq!(seed_site.tier, tier_before, "tier never drops");
    let mut ruined = seed_site.clone();
    ruined.ruin(50 * DAY);
    let ruined_wealth = ruined.wealth;
    sites::advance(&mut ruined, 200 * DAY, 0.9);
    assert_eq!(ruined.population, 0.0);
    assert_eq!(ruined.wealth, ruined_wealth);
    assert_eq!(ruined.state, sites::SiteState::Ruined);
    assert_eq!(sites::faction_tier(FactionKind::GentleTribe.slot(), 0.45), 1);
    assert_eq!(sites::faction_tier(FactionKind::CivilSettlement.slot(), 0.45), 2);
    assert_eq!(sites::faction_tier(FactionKind::Barbarians.slot(), 0.0), 0);
}

#[test]
fn no_world_cap_on_sites() {
    let seed = 1337i64;
    let mut inhabited_regions = 0usize;
    let mut total_candidates = 0usize;
    for i in 0..1000i32 {
        let region = [i % 40 - 20, i / 40 - 12];
        let candidates = sites::region_candidates(seed, region);
        assert!(!candidates.is_empty(), "region {region:?} had no seed candidates");
        total_candidates += candidates.len();
        let has_held = candidates.iter().any(|k| match *k {
            SiteKey::Seed { set, cx, cz } => {
                assert_eq!(sites::region_of_chunk([cx, cz]), region);
                assert_eq!(sites::region_of_block(sites::centre([cx, cz])), region);
                sites::pure_owner(seed as u64, set, cx, cz, 70).is_some()
            }
            SiteKey::Founded { .. } | SiteKey::Outpost { .. } => false,
        });
        if has_held {
            inhabited_regions += 1;
        }
    }
    assert_eq!(inhabited_regions, 1000);
    assert!(total_candidates >= 10_000);
}

#[test]
fn region_and_site_save_round_trip_and_compat() {
    let mut region = sites::RegionState::new();
    region.expanded_to = 14;
    region.empty_cells.push(SiteKey::Seed { set: 1, cx: -5, cz: 9 });
    let mut seed_site = sites::Site::new_seed(99, 0, 2, 3, "foundry_settlements:shire_colony", 100);
    seed_site.y = Some(72);
    seed_site.built = 3;
    for i in 0..40 {
        assert!(seed_site.record_looted([i, 64, 0]));
    }
    assert!(!seed_site.record_looted([39, 64, 0]));
    assert_eq!(seed_site.looted.len(), sites::MAX_LOOTED);
    let founded = sites::Site {
        key: SiteKey::Founded { epoch: 7, n: 2 },
        pos: [500, -400],
        y: None,
        faction: FactionKind::Barbarians.slot(),
        state: sites::SiteState::Ruined,
        name: "Ashhold".into(),
        style: "barbarian_camp".into(),
        population: 0.0,
        wealth: 120.5,
        tier: 2,
        last_tick: 168_000,
        ruined_at: Some(150_000),
        built: 1,
        looted: vec![[501, 65, -399]],
        rechecked: 0,
    };
    region.sites.push(seed_site);
    region.sites.push(founded);
    let encoded = region.encode();
    let decoded = sites::RegionState::decode(&encoded).unwrap();
    assert_eq!(decoded, region);
    let empty = sites::RegionState::decode("{}").unwrap();
    assert_eq!(empty, sites::RegionState::default());
    let partial = sites::RegionState::decode(r#"{"sites":[{"pos":[10,20],"faction":1,"state":"Inhabited"}]}"#).unwrap();
    assert_eq!(partial.sites.len(), 1);
    assert_eq!(partial.sites[0].pos, [10, 20]);
    assert_eq!(partial.sites[0].state, sites::SiteState::Inhabited);
    assert_eq!(partial.sites[0].looted.len(), 0);
    assert_eq!(partial.sites[0].y, None);
    let old_key: SiteKey = serde_json::from_str(r#"{"Seed":{"set":0,"cx":12,"cz":-4}}"#).unwrap();
    assert_eq!(old_key, SiteKey::Seed { set: 0, cx: 12, cz: -4 });
}
