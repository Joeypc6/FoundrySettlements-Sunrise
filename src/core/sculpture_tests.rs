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
