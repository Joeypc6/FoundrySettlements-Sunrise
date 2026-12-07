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
    ];
    let tags = [
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/empty_colony.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/amazon_camp.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/barbarian_camp.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/desert_camp.json"),
        include_str!("../../../data/foundry_settlements/tags/worldgen/structure/ship.json"),
    ];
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
