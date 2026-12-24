//! #237: a material, a bow and a melee weapon that exist only as test data.

use super::*;
use crate::core::materials::MaterialData;
use crate::core::weapon_profiles::{Bindings, Registry, bow_profile, bows};

const LONGBOW: &str = "test_pack:longbow";
const KNIFE: &str = "test_pack:mythril_knife";
const INGOT: &str = "test_pack:mythril_ingot";
const ARROW: &str = "minecraft:arrow";

pub(super) const SHIPPED_BOWS: [(&str, &str); 3] = [
    (
        "foundry_settlements:short_bow",
        include_str!("../../../data/foundry_settlements/foundry_weapons/short_bow.json"),
    ),
    (
        "foundry_settlements:recurve_bow",
        include_str!("../../../data/foundry_settlements/foundry_weapons/recurve_bow.json"),
    ),
    (
        "foundry_settlements:greatbow",
        include_str!("../../../data/foundry_settlements/foundry_weapons/greatbow.json"),
    ),
];

/// Loads each `(item, profile)` pair as a data pack would: a profile file and a binding row.
pub(super) fn load(rows: &[(&str, &str)]) -> (Registry, Bindings) {
    let mut profiles = Registry::default();
    let mut bindings = Bindings::default();
    for (item, json) in rows {
        profiles.insert_json(item, json, |_| true).unwrap();
        bindings
            .insert_json(&format!(r#"[{{"item":"{item}","profile":"{item}"}}]"#))
            .unwrap();
    }
    (profiles, bindings)
}

pub(super) fn arm(m: &mut Mock, rows: &[(&str, &str)]) {
    let (profiles, bindings) = load(rows);
    m.bow_rows = bows(&profiles, &bindings);
    for item in &m.bow_rows {
        m.ranged_profiles.insert(
            item.clone(),
            bow_profile(item, &profiles, &bindings).unwrap().clone(),
        );
    }
}

fn pack() -> Vec<(&'static str, &'static str)> {
    let mut rows = SHIPPED_BOWS.to_vec();
    rows.push((LONGBOW, include_str!("fixtures/test_longbow.json")));
    rows.push((KNIFE, include_str!("fixtures/test_mythril_knife.json")));
    rows
}

fn mythril() -> MaterialData {
    let (data, problems) = MaterialData::load([(
        "test_pack",
        "mythril",
        include_str!("fixtures/test_mythril.json"),
    )]);
    assert!(problems.is_empty(), "{problems:?}");
    data
}

#[test]
fn the_data_decides_which_items_are_bows_and_in_what_order() {
    let (profiles, bindings) = load(&pack());
    assert_eq!(
        bows(&profiles, &bindings),
        [
            LONGBOW,
            "foundry_settlements:greatbow",
            "foundry_settlements:recurve_bow",
            "foundry_settlements:short_bow"
        ]
    );
    assert!(
        bow_profile(KNIFE, &profiles, &bindings).is_none(),
        "no draw time, no bow"
    );
    assert_eq!(profiles.for_item(KNIFE), None);
    assert_eq!(
        profiles
            .get(bindings.profile_for_item(KNIFE).unwrap())
            .unwrap()
            .penetration,
        0.5
    );
}

#[test]
fn a_data_only_bow_is_made_from_a_data_only_material_and_taken_up() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let hunter = camp.colonists[0].id;
    camp.colonists[0].hired = Some(Work::Hunt);
    camp.rt.stockpiles = vec![STOCK];
    m.material_rows = std::sync::Arc::new(mythril());
    arm(&mut m, &pack());
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Craft,
        tier: 1,
        origin: [0, 64, 4],
        rot: 0,
        station: [0, 64, 4],
        upgrading: None,
        style: None,
        building: "fletcher".into(),
    });
    m.making.push(craft_permission::Candidate {
        recipe: Recipe {
            inputs: vec![(INGOT.into(), 2), ("minecraft:string".into(), 3)],
            output: LONGBOW.into(),
            count: 1,
            execution: None,
        },
        station: craft_permission::Station::Table,
    });
    let crafter = camp.recruit(200, "Fletch", 0).unwrap();
    m.pos.insert(crafter, [1.0, 64.0, 0.0]);
    camp.colonists[1].hired = Some(Work::Craft);
    stock(&mut m, INGOT, 2);
    stock(&mut m, "minecraft:string", 3);
    stock(&mut m, ARROW, 8);
    assert!(run(&mut camp, &mut m, 6000, |_, m| m
        .equipment(hunter)
        .get(&Slot::MainHand)
        .is_some_and(|held| held == LONGBOW)));
    assert_eq!(in_stock(&m, INGOT), 0, "the material went into the bow");
}

#[test]
fn a_data_only_bow_shoots_with_its_own_draw_and_range() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    arm(&mut m, &pack());
    m.equipment
        .entry(id)
        .or_default()
        .insert(Slot::MainHand, LONGBOW.into());
    m.cargo.entry(id).or_default().insert(ARROW.into(), 8);
    let far = [25.0, 64.0, 0.5];
    m.creatures.push(creature(9, "minecraft:zombie", far, true));
    m.raid.raiders.insert(9, ("minecraft:zombie", far));
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", far, true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    camp.run_stage(0, &mut m, at, 39);
    assert!(m.shots.is_empty(), "still drawing");
    camp.run_stage(0, &mut m, at, 40);
    assert_eq!(m.shot_meta, [(ARROW.to_owned(), LONGBOW.to_owned())]);
}

#[test]
fn a_crossbow_added_by_tag_alone_is_loaded_and_shot() {
    let arbalest = "test_pack:arbalest";
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    for tag in [crate::core::ranged::WEAPONS, crate::core::ranged::CROSSBOWS] {
        m.tagged.insert((arbalest.to_owned(), tag.to_owned()));
    }
    m.equipment
        .entry(id)
        .or_default()
        .insert(Slot::MainHand, arbalest.into());
    m.cargo.entry(id).or_default().insert(ARROW.into(), 8);
    let near = [17.0, 64.0, 0.5];
    m.creatures
        .push(creature(9, "minecraft:zombie", near, true));
    m.raid.raiders.insert(9, ("minecraft:zombie", near));
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", near, true), 0);
    let at = m.pos[&id];
    for t in 0..=crate::core::ranged::CROSSBOW_CHARGE + 1 {
        camp.run_stage(0, &mut m, at, t);
    }
    assert_eq!(m.shot_meta, [(ARROW.to_owned(), arbalest.to_owned())]);
}

#[test]
fn the_smith_and_a_guard_use_the_data_only_material_weapon() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let guard = camp.colonists[0].id;
    camp.research.grant("Metallurgy");
    camp.colonists[0].hired = Some(Work::Guard);
    camp.rt.tables.push([0, 64, 1]);
    camp.rt.stockpiles = vec![STOCK];
    m.material_rows = std::sync::Arc::new(mythril());
    let recipe = Recipe {
        inputs: vec![(INGOT.into(), 1), ("minecraft:stick".into(), 1)],
        output: KNIFE.into(),
        count: 1,
        execution: None,
    };
    assert_eq!(
        m.material_data().work_ticks(&recipe.inputs, 40),
        80,
        "the material slows the work"
    );
    m.melee_ranks.insert(KNIFE.into(), 3);
    m.melee_recipes.push(recipe);
    stock(&mut m, INGOT, 1);
    stock(&mut m, "minecraft:stick", 1);
    let mut board = Vec::new();
    camp.plan_professions(&m, &mut board);
    assert!(
        board
            .iter()
            .any(|job| matches!(&job.key, JobKey::Craft { item } if item == KNIFE))
    );
    stock(&mut m, KNIFE, 1);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m
        .equipment(guard)
        .get(&Slot::MainHand)
        .is_some_and(|held| held == KNIFE)));
}
