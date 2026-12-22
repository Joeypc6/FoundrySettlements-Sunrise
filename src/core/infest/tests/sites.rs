use super::super::{sites::*, *};
use crate::core::camp::Camp;

#[test]
fn spawners_are_filtered_deduplicated_and_removable() {
    let mut camp = Camp::new(1, "Mine", [0, 64, 0]);
    let rules = Settings::default();
    assert!(!is_insect_spawner("minecraft:zombie"));
    for id in INSECTS { assert!(is_insect_spawner(id)); }
    assert_eq!(register_spawner(&mut camp, [1, 2, 3], "minecraft:zombie", &rules), None);
    let id = register_spawner(&mut camp, [1, 2, 3], INSECTS[0], &rules).unwrap();
    assert_eq!(register_spawner(&mut camp, [1, 2, 3], INSECTS[0], &rules), Some(id));
    assert_eq!(camp.infest_sites.len(), 1);
    assert!(drop_site_at(&mut camp, [1, 2, 3]));
    assert!(camp.infest_sites.is_empty());
}

#[test]
fn flood_fill_is_connected_bounded_and_miner_avoids_known_cells() {
    let cells = flood_nest([0, 0, 0], &|p| p[1] == 0 && p[2] == 0 && (0..40).contains(&p[0]));
    assert_eq!(cells.len(), NEST_MAX_CELLS);
    assert!(flood_nest([0, 1, 0], &|_| false).is_empty());
    let mut camp = Camp::new(1, "Mine", [0, 64, 0]);
    let rules = Settings::default();
    let id = register_nest(&mut camp, cells.clone(), &rules).unwrap();
    assert_eq!(register_nest(&mut camp, cells, &rules), Some(id));
    assert!(miner_skip(&camp, [3, 0, 0], "minecraft:infested_stone"));
    assert!(!miner_skip(&camp, [33, 0, 0], "minecraft:infested_stone"));
    assert!(!miner_skip(&camp, [3, 0, 0], "minecraft:stone"));
}

#[test]
fn jade_names_spawners_and_nest_cells_only() {
    let mut camp = Camp::new(1, "Mine", [0, 64, 0]);
    let rules = Settings::default();
    register_spawner(&mut camp, [1, 2, 3], INSECTS[0], &rules).unwrap();
    register_nest(&mut camp, vec![[5, 2, 3], [6, 2, 3]], &rules).unwrap();
    for pos in [[1, 2, 3], [6, 2, 3]] {
        assert_eq!(jade_line(&camp, pos).unwrap().to_english(), "Insect nest");
    }
    assert!(jade_line(&camp, [9, 2, 3]).is_none());
}

#[test]
fn disabling_sites_prevents_new_records() {
    let mut camp = Camp::new(1, "Mine", [0, 64, 0]);
    let rules = Settings { sites: false, ..Settings::default() };
    assert_eq!(register_spawner(&mut camp, [0, 0, 0], INSECTS[0], &rules), None);
    assert_eq!(register_nest(&mut camp, vec![[0, 0, 0]], &rules), None);
    assert!(camp.infest_sites.is_empty());
}
