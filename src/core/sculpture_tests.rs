//! Sculptures (RM5): the numbers, the quality roll, the subject, and a sculptor at work in the mock
//! world (a child of `tests`, so it shares its mock).

use super::*;
use crate::core::people::EventKind;
use crate::core::sculpture::*;

fn grass(m: &mut Mock) {
    for x in -12..=12 {
        for z in -12..=12 {
            m.blocks.entry([x, 63, z]).or_insert(BlockView::Block { id: "minecraft:grass_block".into(), mature: false });
        }
    }
}

#[test]
fn beauty_is_size_times_material_times_quality() {
    // The colony sim's table: normal wood 50 / 100 / 400, good doubles, masterwork x5, awful loses a tenth.
    assert_eq!(beauty(Size::Small, Material::Wood, Quality::Normal), 50);
    assert_eq!(beauty(Size::Large, Material::Metal, Quality::Normal), 100);
    assert_eq!(beauty(Size::Grand, Material::Wood, Quality::Normal), 400);
    assert_eq!(beauty(Size::Small, Material::Wood, Quality::Good), 100);
    assert_eq!(beauty(Size::Large, Material::Wood, Quality::Masterwork), 500);
    assert_eq!(beauty(Size::Grand, Material::Wood, Quality::Legendary), 3200);
    assert_eq!(beauty(Size::Small, Material::Wood, Quality::Awful), -5);
    assert_eq!(beauty(Size::Small, Material::Stone, Quality::Normal), 55);
    assert!(beauty(Size::Large, Material::Stone, Quality::Good) > beauty(Size::Large, Material::Wood, Quality::Good));
}

#[test]
fn namespaced_material_properties_apply_before_quality_and_scale_work() {
    use crate::core::{materials::MaterialData, sculpture_materials as sm};
    let row = include_str!("../../data/foundry_settlements/foundry_materials/jade.json");
    let (data, problems) = MaterialData::load([
        ("foundry_settlements", "jade", row),
        ("foundry_settlements", "gold", row),
        ("test_pack", "mythril", row),
    ]);
    assert!(problems.is_empty(), "{problems:?}");
    let jade = sm::resolve("jade").unwrap();
    assert_eq!(jade.beauty(Size::Small, Quality::Normal, &data), 135);
    assert_eq!(jade.beauty(Size::Small, Quality::Good, &data), 270);
    assert_eq!(jade.work_ticks(Size::Small, &data), 280);
    let gold = sm::resolve("gold").unwrap();
    assert_eq!(gold.beauty(Size::Small, Quality::Normal, &data), 135);
    let mut custom = jade.clone();
    custom.item = "test_pack:mythril".into();
    custom.material_key = Some(custom.item.clone());
    assert_eq!(custom.beauty(Size::Small, Quality::Normal, &data), 135);
    custom.material_key = Some("other_pack:mythril".into());
    assert_eq!(custom.beauty(Size::Small, Quality::Normal, &data), (50.0 * custom.beauty_factor).round() as i32);
    assert_eq!(custom.work_ticks(Size::Small, &data), Size::Small.work_ticks());
}

#[test]
fn a_sculpture_takes_as_long_to_break_as_its_material_says() {
    use crate::core::dig_time::{ticks, BreakRule, DigEnv};
    use crate::core::{materials::MaterialData, sculpture_materials as sm};
    let data = MaterialData::shipped();
    let factor = |id| sm::hit_point_factor(sm::resolve(id).as_ref(), &data);
    for id in ["jade", "plasteel"] {
        assert_eq!(factor(id), sm::resolve(id).unwrap().properties(&data).unwrap().max_hp_factor, "{id}");
    }
    assert!(factor("jade") < 1.0 && factor("plasteel") > 1.0);
    assert_eq!(factor("granite"), 1.0, "no material row");
    assert_eq!(sm::hit_point_factor(None, &data), 1.0);
    assert_eq!(sm::hit_point_factor(sm::resolve("jade").as_ref(), &MaterialData::default()), 1.0);
    let rule = BreakRule { tool: None, drop_tier: None };
    let time = |id| ticks(rule, None, &DigEnv::plain(1.5 * factor(id))).unwrap();
    assert!(time("jade") < time("granite") && time("granite") < time("plasteel"));
}

#[test]
fn quality_follows_the_art_skill() {
    let mean = |skill| (0..2000u64).map(|s| roll_quality(skill, s * 7919) as usize as f32).sum::<f32>() / 2000.0;
    let (novice, mid, master) = (mean(1), mean(5), mean(10));
    assert!(novice < mid && mid < master, "{novice} {mid} {master}");
    assert!(novice < 2.0 && master > 3.5, "{novice} {master}");
    // Deterministic, and a novice can still get lucky while a master almost never fails.
    assert_eq!(roll_quality(4, 99), roll_quality(4, 99));
    assert!((0..2000u64).any(|s| roll_quality(1, s) >= Quality::Good));
    assert!((0..2000u64).filter(|s| roll_quality(10, *s) <= Quality::Poor).count() < 20);
}

#[test]
fn names_costs_and_blocks() {
    assert_eq!(Size::parse("GRAND"), Some(Size::Grand));
    assert_eq!(Material::parse("stone"), Some(Material::Stone));
    assert_eq!(Size::parse("huge"), None);
    assert_eq!(Size::of_block("foundry_settlements:sculpture_large"), Some(Size::Large));
    assert!(Size::Small.cost() < Size::Large.cost() && Size::Large.cost() < Size::Grand.cost());
    assert_eq!(cost(Size::Small, Material::Wood), 8);
    assert_eq!(cost(Size::Small, Material::Stone), 4);
}

#[test]
fn orders_are_checked_and_capped() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    assert!(order_sculpture(&mut camp, Some(ColonistId(999)), Size::Small, Material::Wood).is_err());
    let a = order_sculpture(&mut camp, None, Size::Small, Material::Wood).unwrap();
    let first = camp.colonists[0].id;
    let b = order_sculpture(&mut camp, Some(first), Size::Large, Material::Stone).unwrap();
    assert_ne!(a, b);
    for _ in 2..MAX_ORDERS {
        order_sculpture(&mut camp, None, Size::Small, Material::Wood).unwrap();
    }
    assert!(order_sculpture(&mut camp, None, Size::Small, Material::Wood).is_err());
}

#[test]
fn subject_comes_from_the_colony_history() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].memory.recent.clear();
    camp.colonists[1].memory.recent.clear();
    assert_eq!(camp.sculpture_subject(None, 1), None, "no history, no subject");
    camp.colonists[0].memory.record(10, EventKind::Joined);
    camp.colonists[1].memory.record(20, EventKind::Defended { against: "minecraft:zombie".into() });
    let s = camp.sculpture_subject(None, 1).unwrap();
    assert_eq!(s.name, camp.colonists[1].name);
    // Asking for the other colonist depicts what they have.
    let s0 = camp.sculpture_subject(Some(camp.colonists[0].id), 1).unwrap();
    assert_eq!(s0.deed, EventKind::Joined);
    let placed = Placed {
        pos: [0, 0, 0],
        size: Size::Large,
        material: Material::Stone,
        material_id: None,
        quality: Quality::Good,
        beauty: 220,
        sculptor: "Bram".into(),
        made: 0,
        subject: Some(s),
    };
    let text = placed.description().to_english();
    assert!(text.contains("depicting") && text.contains("fought off") && text.contains("Bram") && text.contains("good large"), "{text}");
    let plain = Placed { subject: None, ..placed };
    assert!(plain.description().to_english().contains("hearth"));
    assert!(!plain.title().to_english().is_empty());
}

#[test]
fn a_sculptor_carves_and_places_a_sculpture() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    grass(&mut m);
    m.blocks.insert([2, 64, 2], BlockView::Block { id: TABLE.into(), mature: false });
    camp.colonists[0].memory.record(5, EventKind::Built { what: "Cookhouse".into() });
    stock(&mut m, "minecraft:stone", 20);
    let id = order_sculpture(&mut camp, None, Size::Small, Material::Stone).unwrap();
    let done = run(&mut camp, &mut m, 4000, |_, m| m.blocks.values().any(|b| b.id() == Some(Size::Small.block())));
    assert!(done, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
    let (at, _) = m.blocks.iter().find(|(_, b)| b.id() == Some(Size::Small.block())).unwrap();
    let rec = camp.studio.at(*at).expect("recorded where it stands");
    assert_eq!((rec.size, rec.material), (Size::Small, Material::Stone));
    assert_eq!(rec.beauty, beauty(Size::Small, Material::Stone, rec.quality));
    assert_eq!(rec.sculptor, camp.colonists[0].name);
    assert_eq!(rec.subject.as_ref().map(|s| s.deed.clone()), Some(EventKind::Built { what: "Cookhouse".into() }));
    assert!(camp.studio.orders.iter().all(|o| o.id != id), "the order is closed");
    assert_eq!(in_stock(&m, "minecraft:stone"), 16, "four stone used");
    assert!(camp.colonists[0].xp.0[Work::Art.index()] > 0);
    assert_eq!(camp.studio.total_beauty(), rec.beauty);
}

#[test]
fn exact_material_survives_craft_and_placement() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    grass(&mut m);
    m.blocks.insert([2, 64, 2], BlockView::Block { id: TABLE.into(), mature: false });
    stock(&mut m, "minecraft:granite", 20);
    order_sculpture_material(&mut camp, None, Size::Small, "granite").unwrap();
    assert!(run(&mut camp, &mut m, 4000, |c, _| !c.studio.placed.is_empty()));
    assert_eq!(m.sculpture_crafted, ["granite"]);
    assert_eq!(m.sculpture_placed_materials, ["granite"]);
    assert_eq!(camp.studio.placed[0].material_id.as_deref(), Some("granite"));
}

#[test]
fn refused_exact_placement_keeps_the_order_unrecorded() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    grass(&mut m);
    m.blocks.insert([2, 64, 2], BlockView::Block { id: TABLE.into(), mature: false });
    stock(&mut m, "minecraft:granite", 20);
    m.refuse_sculpture_place = true;
    order_sculpture_material(&mut camp, None, Size::Small, "granite").unwrap();
    run(&mut camp, &mut m, 4000, |_, m| !m.sculpture_crafted.is_empty());
    run(&mut camp, &mut m, 1000, |_, _| false);
    assert_eq!(m.sculpture_crafted, ["granite"]);
    assert!(!m.sculpture_place_attempts.is_empty());
    assert!(m.sculpture_place_attempts.iter().all(|id| id == "granite"));
    assert!(camp.studio.placed.is_empty());
    assert_eq!(camp.studio.orders.len(), 1);
    assert!(m.sculpture_placed_materials.is_empty());
    let worker = camp.colonists[0].id;
    assert_eq!(m.sculpture_cargo.get(&(worker, Size::Small.block().into(), "granite".into())), Some(&1));
    assert_eq!(m.cargo(worker).get(Size::Small.block()), Some(&1));
    m.refuse_sculpture_place = false;
    assert!(run(&mut camp, &mut m, 4000, |c, _| !c.studio.placed.is_empty()));
    assert_eq!(m.sculpture_crafted, ["granite"]);
    assert_eq!(m.sculpture_placed_materials, ["granite"]);
    assert_eq!(in_stock(&m, "minecraft:granite"), 16);
}

#[test]
fn a_silver_sculpture_takes_ten_times_the_silver() {
    use crate::core::silver::SILVER;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    grass(&mut m);
    m.blocks.insert([2, 64, 2], BlockView::Block { id: TABLE.into(), mature: false });
    stock(&mut m, SILVER, 64);
    order_sculpture_material(&mut camp, None, Size::Small, "silver").unwrap();
    assert!(run(&mut camp, &mut m, 4000, |c, _| !c.studio.placed.is_empty()), "{}", camp.colonists[0].status);
    assert_eq!(in_stock(&m, SILVER), 24, "forty of the sixty-four coins used");
}

#[test]
fn waits_without_a_table_or_material_and_forgets_broken_sculptures() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    grass(&mut m);
    stock(&mut m, "minecraft:stone", 20);
    order_sculpture(&mut camp, None, Size::Small, Material::Stone).unwrap();
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(!m.blocks.values().any(|b| b.id() == Some(Size::Small.block())), "no table, no sculpture");
    assert_eq!(camp.studio.orders.len(), 1);
    // A table but no wood: it waits for the material.
    m.blocks.insert([2, 64, 2], BlockView::Block { id: TABLE.into(), mature: false });
    order_sculpture(&mut camp, None, Size::Large, Material::Wood).unwrap();
    camp.studio.orders.remove(0);
    run(&mut camp, &mut m, 800, |_, _| false);
    assert!(!m.blocks.values().any(|b| b.id() == Some(Size::Large.block())));
    // A recorded sculpture whose block is gone is dropped at the next planning pass.
    camp.studio.placed.push(Placed {
        pos: [5, 64, 5],
        size: Size::Small,
        material: Material::Wood,
        material_id: None,
        quality: Quality::Normal,
        beauty: 50,
        sculptor: "X".into(),
        made: 0,
        subject: None,
    });
    run(&mut camp, &mut m, PLAN_EVERY * 2, |_, _| false);
    assert!(camp.studio.placed.is_empty());
}

#[test]
fn the_studio_saves_and_old_saves_load() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let old = serde_json::to_string(&camp).unwrap();
    assert!(!old.contains("studio"), "an empty studio isn't written");
    order_sculpture(&mut camp, None, Size::Grand, Material::Metal).unwrap();
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.studio, camp.studio);
    let loaded: Camp = serde_json::from_str(&old).unwrap();
    assert!(loaded.studio.is_empty());
}

#[test]
fn sculpture_materials_cover_woods_stones_metals_and_ores_with_tints() {
    use crate::core::sculpture_materials as sm;
    let all = sm::all();
    for key in ["stone", "granite", "deepslate", "oak", "spruce", "birch", "iron", "gold", "copper", "plasteel", "steel", "silver", "jade", "uranium"] {
        let mat = sm::resolve(key).unwrap_or_else(|| panic!("missing sculpture material {key}"));
        assert_eq!(sm::tint_for_slot(mat.slot), mat.tint, "slot tint mismatch for {key}");
        if key == "stone" {
            assert_eq!(mat.slot, 0);
            assert_eq!(mat.tint, sm::NO_TINT);
        } else {
            assert_ne!(mat.tint, sm::NO_TINT, "{key} should have a non-neutral tint");
            assert!(mat.slot > 0 && mat.slot < sm::MAX_SLOTS, "{key} slot out of range");
        }
    }
    assert_eq!(sm::resolve("wood").unwrap().id, "oak");
    assert_eq!(sm::resolve("metal").unwrap().id, "iron");
    assert!(all.len() <= sm::MAX_SLOTS, "slots fit in blockstate property");
}

#[test]
fn sculpture_order_stages_material_blockstate_property() {
    use crate::core::sculpture_materials as sm;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    grass(&mut m);
    m.blocks.insert([2, 64, 2], BlockView::Block { id: TABLE.into(), mature: false });
    let jade = sm::resolve("jade").unwrap();
    stock(&mut m, &jade.item, 16);
    let order = order_sculpture_material(&mut camp, None, Size::Small, "jade").unwrap();
    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    let mut cargo = Counts::new();
    cargo.insert(jade.item.clone(), 16);
    camp.stage_sculpt(0, order, [2, 64, 2], &m, &cargo, &mut stages, &mut reserved).unwrap();
    let place = stages.last().unwrap();
    match &place.action {
        crate::core::jobs::Action::Place { props, .. } => {
            assert!(props.iter().any(|(k, v)| k == "material" && v == &jade.slot.to_string()), "props={props:?}");
        }
        other => panic!("expected Place, got {other:?}"),
    }
}

#[test]
fn sculpture_models_carry_tintindex_and_blocks_define_material_property() {
    for size in ["small", "large", "grand"] {
        let model_path = format!("assets/foundry_settlements/models/block/sculpture_{size}.json");
        let model: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&model_path).unwrap()).unwrap();
        for elem in model["elements"].as_array().unwrap() {
            for (fname, face) in elem["faces"].as_object().unwrap() {
                assert_eq!(face["tintindex"], 0, "{model_path} face {fname} missing tintindex 0");
            }
        }
        let block_path = format!("data/foundry_settlements/sunrise/block/sculpture_{size}.json");
        let block: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&block_path).unwrap()).unwrap();
        assert_eq!(block["state_properties"]["material"]["type"], "enum", "{block_path} missing material property");
        assert_eq!(block["default_state"]["material"], "0", "{block_path} missing default material");
    }
}

#[test]
fn an_inspired_sculptor_makes_one_piece_two_steps_better() {
    use crate::core::inspirations::Kind;
    let made = |inspire: bool| {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        camp.colonists[0].set_skill(Work::Art, 3);
        let order = order_sculpture(&mut camp, None, Size::Small, Material::Stone).unwrap();
        camp.colonists[0].task = Some(Task::new(TaskKind::Job(JobKey::Sculpt { order }), vec![], vec![], 0));
        if inspire {
            assert!(camp.inspire(0, Kind::InspiredCreativity, 7));
        }
        camp.sculpture_placed(0, [1, 64, 1], 7, &m);
        assert_eq!(camp.colonists[0].inspiration, None);
        camp.studio.placed.last().unwrap().quality as usize
    };
    assert_eq!(made(true), (made(false) + 2).min(6));
}
