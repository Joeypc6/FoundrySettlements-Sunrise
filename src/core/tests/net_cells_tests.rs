//! #480 to #482: cell groups, frozen clocks and bagged bodies. No AE2 is needed.

use super::*;
use crate::core::corpses::{self, BLOCK, Gear, Origin};
use crate::core::net_cells::{
    BAGGED_BODY, BagError, Bagged, Cell, Clock, Group, MAX_BAGGED, ORPHAN_TICKS, SIZES, Stored,
    Unbagged, cell_of, cells, freeze_body, freeze_food, freeze_part, group_of, items, settle_body,
};
use crate::core::part_spoil;

const DAY: u64 = 24_000;
const OWNER: u128 = 7;
const STRANGER: u128 = 999;
const AT: Pos = [1, 64, 1];
const LATER: u64 = 1_000 * DAY;

fn lying_body() -> (Mock, Camp, u32) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(2, &mut m);
    let id = camp.add_corpse("Ada".into(), Origin::Colonist, true, None, AT, m.time);
    camp.set_corpse_gear(
        id,
        42,
        vec![Gear {
            item: "minecraft:iron_sword".into(),
            tainted: false,
            slot: None,
        }],
    );
    camp.corpse_pass(&mut m);
    (m, camp, id)
}

fn bag(camp: &mut Camp, m: &Mock, token: u128) -> Result<(String, f32), BagError> {
    let pos = camp.corpses.first().map_or(AT, |c| c.pos);
    camp.bag_corpse(OWNER, pos, token, 1.0, m.time)
}

#[test]
fn food_parts_and_corpses_are_kept_out_of_normal_cells() {
    let organ = crate::core::body::natural_part_items()[0];
    let groups = [
        ("minecraft:bread", Some(Group::Food)),
        ("minecraft:cooked_beef", Some(Group::Food)),
        ("minecraft:golden_apple", Some(Group::Food)),
        (organ, Some(Group::Organ)),
        (BAGGED_BODY, Some(Group::Corpse)),
        (corpses::BLOCK, Some(Group::Corpse)),
        ("foundry_settlements:colonist_body", Some(Group::Corpse)),
        ("foundry_settlements:stranger_body", Some(Group::Corpse)),
        ("foundry_settlements:herbal_medicine", None),
        ("foundry_settlements:body_bag", None),
        ("minecraft:iron_ingot", None),
        ("minecraft:stone", None),
    ];
    for (item, group) in groups {
        assert_eq!(group_of(item), group, "{item}");
    }
}

#[test]
fn twelve_cells_have_ae2_sizes_and_their_own_ids() {
    let all: Vec<Cell> = cells().collect();
    assert_eq!(all.len(), 12);
    let ids: std::collections::HashSet<String> = all.iter().map(|c| c.id()).collect();
    assert_eq!(ids.len(), 12);
    for c in &all {
        assert_eq!(cell_of(&c.id()), Some(*c));
        assert!(
            c.drive_sprite()
                .ends_with(&format!("{}_{}", c.group.name(), c.size().name))
        );
        assert!(items().contains(&c.id()));
    }
    assert_eq!(
        SIZES.map(|s| (s.bytes, s.ice_boxes)),
        [(1024, 1), (4096, 4), (16384, 16), (65536, 64)]
    );
    assert_eq!(cell_of("ae2:item_storage_cell_1k"), None);
}

#[test]
fn food_is_settled_once_and_then_waiting_changes_nothing() {
    let went_in = Clock {
        rot: 0.2,
        stamp: Some(1_000),
        rate: Some(1.0),
    };
    let Stored::Frozen(frozen) = freeze_food(went_in, 2.0, 1_000 + DAY / 2) else {
        panic!("kept")
    };
    assert!(frozen.is_frozen());
    assert_eq!(
        frozen.rot, 0.45,
        "a quarter of its two days passed before it went in"
    );
    assert_eq!(freeze_food(frozen, 2.0, LATER), Stored::Frozen(frozen));
    let out = frozen.thawed(LATER);
    assert_eq!((out.rot, out.stamp, out.rate), (0.45, Some(LATER), None));
}

#[test]
fn fresh_food_is_stored_plain_and_rotted_food_is_not_taken() {
    assert_eq!(
        freeze_food(
            Clock {
                rot: 0.0,
                stamp: None,
                rate: None
            },
            4.0,
            100
        ),
        Stored::Plain
    );
    assert_eq!(
        freeze_food(
            Clock {
                rot: 0.99,
                stamp: Some(0),
                rate: Some(1.0)
            },
            1.0,
            DAY
        ),
        Stored::Spoiled
    );
}

#[test]
fn a_part_keeps_its_rot_and_damage_frozen() {
    let fresh = Clock {
        rot: 0.0,
        stamp: Some(500),
        rate: Some(0.0),
    };
    assert_eq!(freeze_part(fresh, 1.0, 600), Stored::Plain);
    assert_eq!(
        freeze_part(fresh, 0.5, 600),
        Stored::Frozen(Clock::frozen(0.0)),
        "a hurt part is not a new one"
    );
    let held = Clock {
        rot: 0.0,
        stamp: Some(1_000),
        rate: None,
    };
    let Stored::Frozen(frozen) = freeze_part(held, 1.0, 1_000 + part_spoil::STAMP_CAP) else {
        panic!("it rotted in the hand")
    };
    assert!(frozen.rot > 0.0);
    assert_eq!(freeze_part(frozen, 1.0, LATER), Stored::Frozen(frozen));
}

#[test]
fn a_bagged_body_clock_runs_until_it_freezes() {
    let out = Clock {
        rot: 0.1,
        stamp: Some(0),
        rate: Some(1.0),
    };
    let frozen = freeze_body(out, DAY);
    assert!(frozen.is_frozen() && frozen.rot > 0.1);
    assert_eq!(
        settle_body(frozen, 1.0, LATER).rot,
        frozen.rot,
        "a frozen stamp adds nothing when it thaws"
    );
    assert_eq!(freeze_body(frozen, LATER), frozen);
}

#[test]
fn a_bag_takes_the_body_out_of_the_colony() {
    let (m, mut camp, id) = lying_body();
    let pos = camp.corpses[0].pos;
    assert_eq!(
        camp.bag_corpse(STRANGER, pos, 1, 1.0, m.time),
        Err(BagError::NotYours)
    );
    assert_eq!(
        camp.bag_corpse(OWNER, [50, 64, 50], 1, 1.0, m.time),
        Err(BagError::NoCorpse)
    );
    camp.revival_marks.push(id);
    assert_eq!(bag(&mut camp, &m, 1), Ok(("Ada".into(), 0.0)));
    assert!(camp.corpses.is_empty() && camp.revival_marks.is_empty());
    assert_eq!(camp.bagged.len(), 1);
    assert_eq!(
        camp.bag_corpse(OWNER, pos, 2, 1.0, m.time),
        Err(BagError::NoCorpse)
    );
}

#[test]
fn the_body_comes_back_as_it_went_in_and_only_once() {
    let (mut m, mut camp, _) = lying_body();
    bag(&mut camp, &m, 9).unwrap();
    let kept = camp.bagged[0].corpse.clone();
    camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(camp.bagged[0].corpse, kept, "the record survives a save");
    m.time += LATER;
    camp.step_corpses(&mut m);
    assert_eq!(
        camp.unbag_corpse(STRANGER, 9, kept.rot, [3, 64, 3], m.time),
        Err(BagError::NotYours)
    );
    assert_eq!(
        camp.unbag_corpse(OWNER, 9, kept.rot, [3, 64, 3], m.time),
        Ok(Unbagged::Laid("Ada".into()))
    );
    assert_eq!(
        camp.unbag_corpse(OWNER, 9, kept.rot, [3, 64, 3], m.time),
        Err(BagError::NoCorpse),
        "a copy of the bag lays nothing"
    );
    camp.corpse_pass(&mut m);
    let back = &camp.corpses[0];
    assert!(back.placed);
    assert_eq!(m.block(back.pos).id(), Some(BLOCK));
    assert_eq!(
        (&back.name, back.rot, &back.gear, back.gear_key, back.id),
        (&kept.name, kept.rot, &kept.gear, kept.gear_key, kept.id)
    );
    assert_eq!(
        (&back.apparel, &back.snapshot, &back.ops, &back.cut),
        (&kept.apparel, &kept.snapshot, &kept.ops, &kept.cut)
    );
}

#[test]
fn a_destroyed_bag_drops_the_record_and_the_bodys_things() {
    let (mut m, mut camp, _) = lying_body();
    bag(&mut camp, &m, 9).unwrap();
    assert!(camp.destroy_bagged(9, [3, 64, 3]));
    assert!(!camp.destroy_bagged(9, [3, 64, 3]));
    camp.corpse_pass(&mut m);
    assert!(camp.bagged.is_empty() && camp.corpses.is_empty());
    assert_eq!(
        m.dropped_gear
            .iter()
            .filter(|g| g.0 == "minecraft:iron_sword")
            .count(),
        1
    );
}

#[test]
fn a_full_list_gives_up_only_a_bag_nobody_has_seen() {
    let (mut m, mut camp, _) = lying_body();
    bag(&mut camp, &m, 0).unwrap();
    let template = camp.bagged[0].clone();
    camp.bagged = (0..MAX_BAGGED as u128)
        .map(|token| Bagged {
            token,
            ..template.clone()
        })
        .collect();
    camp.add_corpse("Bo".into(), Origin::Colonist, true, None, AT, m.time);
    camp.corpse_pass(&mut m);
    assert_eq!(bag(&mut camp, &m, 500), Err(BagError::Full));
    m.time += ORPHAN_TICKS + 1;
    let others: Vec<u128> = (1..MAX_BAGGED as u128).collect();
    camp.saw_bags(&others, m.time);
    assert!(matches!(bag(&mut camp, &m, 500), Ok((name, _)) if name == "Bo"));
    assert_eq!(camp.bagged.len(), MAX_BAGGED);
    assert!(
        !camp.bagged.iter().any(|b| b.token == 0),
        "the unseen one went"
    );
}

#[test]
fn a_save_without_bags_loads() {
    let (_, camp, _) = lying_body();
    let mut v = serde_json::to_value(&camp).unwrap();
    assert!(v.get("bagged").is_none(), "an empty list is not written");
    v.as_object_mut().unwrap().remove("bagged");
    let old: Camp = serde_json::from_value(v).unwrap();
    assert!(old.bagged.is_empty());
}

fn data(path: &str) -> serde_json::Value {
    let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    serde_json::from_str(&std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{path}: {e}")))
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The ice boxes that go into one `id`, following the freezer parts' own recipes.
fn ice_boxes(id: &str) -> u32 {
    let Some(name) = id.strip_prefix("foundry_settlements:") else {
        return 0;
    };
    if name == "ice_box" {
        return 1;
    }
    let recipe = data(&format!("data/foundry_settlements/recipe/{name}.json"));
    recipe["ingredients"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| ice_boxes(i.as_str().unwrap()))
        .sum()
}

#[test]
fn each_cell_recipe_takes_one_ice_box_per_k_and_only_loads_with_ae2() {
    for cell in cells() {
        let id = cell.id();
        assert_eq!(ice_boxes(&id), cell.size().ice_boxes, "{id}");
        let recipe = data(&format!(
            "data/foundry_settlements/recipe/{}.json",
            crate::core::short(&id)
        ));
        assert_eq!(
            recipe["neoforge:conditions"][0],
            serde_json::json!({"type": "neoforge:mod_loaded", "modid": "ae2"}),
            "{id}"
        );
        assert_eq!(recipe["result"]["id"], id.as_str());
        let ingredients = recipe["ingredients"].as_array().unwrap();
        assert!(ingredients.len() <= 9, "{id} fits a crafting table");
        for part in [
            "ae2:item_cell_housing".to_owned(),
            format!("ae2:cell_component_{}", cell.size().name),
        ] {
            assert!(
                ingredients.iter().any(|i| i == part.as_str()),
                "{id}: {part}"
            );
        }
    }
}

#[test]
fn every_new_item_is_defined_and_drawn() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for id in items().iter().map(String::as_str).chain([BAGGED_BODY]) {
        let name = crate::core::short(id);
        data(&format!(
            "data/foundry_settlements/sunrise/item/{name}.json"
        ));
        data(&format!("assets/foundry_settlements/items/{name}.json"));
        data(&format!(
            "assets/foundry_settlements/models/item/{name}.json"
        ));
        assert!(
            root.join(format!(
                "assets/foundry_settlements/textures/item/{name}.png"
            ))
            .is_file(),
            "{name}"
        );
    }
    for cell in cells() {
        let sprite = cell
            .drive_sprite()
            .strip_prefix("foundry_settlements:")
            .unwrap();
        assert!(
            root.join(format!("assets/foundry_settlements/textures/{sprite}.png"))
                .is_file(),
            "{sprite}"
        );
    }
}
