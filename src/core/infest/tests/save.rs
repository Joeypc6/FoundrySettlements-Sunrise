//! I0 save tests (specs/INFESTATION.md 0): round-trip, old saves load empty, removed block drops site.

use super::super::*;
use crate::core::camp::{Camp, decode, encode};

#[test]
fn round_trip_camp_and_hive_types() {
    let mut camp = Camp::new(42, "Deephold", [10, 64, -5]);
    camp.infest = InfestState { last_outbreak: 240_000, next_site: 4, outbreaks: 2, last_mining: 120_000, checked_day: 11, search_left: 3, search: Default::default(), wake: None, open: Vec::new() };
    camp.infest_sites.push(Site {
        id: 1,
        kind: SiteKind::Hive,
        pos: [12, 20, -4],
        cells: Vec::new(),
        outbreak: Some(1),
        clear: true,
        left: false,
        party: [Some(ColonistId(7)), None],
        gathered: false,
    });
    camp.infest_sites.push(Site {
        id: 2,
        kind: SiteKind::Spawner,
        pos: [18, 16, 3],
        cells: Vec::new(),
        outbreak: None,
        clear: false,
        left: true,
        party: [None, None],
        gathered: false,
    });
    camp.infest_sites.push(Site {
        id: 3,
        kind: SiteKind::Nest,
        pos: [22, 12, 8],
        cells: vec![[22, 12, 8], [23, 12, 8]],
        outbreak: None,
        clear: true,
        left: false,
        party: [Some(ColonistId(9)), None],
        gathered: true,
    });

    let raw = encode(&camp);
    let back = decode(&raw).expect("camp round-trips");
    assert_eq!(back.infest, camp.infest);
    assert_eq!(back.infest_sites, camp.infest_sites);

    let hive = Hive { born: 500, next_insect: 6_500, next_spread: 48_500, next_jelly: 11_000, outbreak: 1, held: Some((4, 900)) };
    let h_json = serde_json::to_string(&hive).unwrap();
    let h_back: Hive = serde_json::from_str(&h_json).unwrap();
    assert_eq!(h_back, hive);
    let h_old: Hive = serde_json::from_str("{}").unwrap();
    assert_eq!(h_old, Hive::default());
}

#[test]
fn old_save_without_infestation_fields_loads_empty() {
    let camp = Camp::new(7, "OldTown", [0, 64, 0]);
    let mut val: serde_json::Value = serde_json::from_str(&encode(&camp)).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.remove("infest_sites");
    obj.remove("infest");
    let old_json = serde_json::to_string(&val).unwrap();
    let loaded = decode(&old_json).expect("old save loads");
    assert!(loaded.infest_sites.is_empty());
    assert_eq!(loaded.infest, InfestState::default());
    assert!(loaded.infest.is_empty());
}

#[test]
fn removed_block_drops_its_site() {
    let mut camp = Camp::new(1, "Minecamp", [0, 64, 0]);
    camp.infest_sites.push(Site { id: 1, kind: SiteKind::Hive, pos: [4, 20, 4], ..Default::default() });
    camp.infest_sites.push(Site { id: 2, kind: SiteKind::Spawner, pos: [8, 20, 8], ..Default::default() });
    camp.infest_sites.push(Site { id: 3, kind: SiteKind::Nest, pos: [1, 10, 1], cells: vec![[1, 10, 1], [2, 10, 1]], ..Default::default() });

    assert!(!drop_site_at(&mut camp, [99, 99, 99]));
    assert!(drop_site_at(&mut camp, [4, 20, 4]));
    assert_eq!(camp.infest_sites.len(), 2);
    assert!(drop_site_at(&mut camp, [8, 20, 8]));
    assert_eq!(camp.infest_sites.len(), 1);
    assert!(drop_site_at(&mut camp, [1, 10, 1]));
    assert_eq!(camp.infest_sites.len(), 1);
    assert_eq!(camp.infest_sites[0].pos, [2, 10, 1]);
    assert_eq!(camp.infest_sites[0].cells, vec![[2, 10, 1]]);
    assert!(drop_site_at(&mut camp, [2, 10, 1]));
    assert!(camp.infest_sites.is_empty());
}
