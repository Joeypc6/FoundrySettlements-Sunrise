//! AP-quality-stack: garment quality on item stacks (`foundry_settlements:quality`).

use super::*;
use crate::core::garments::{self, Garment, GarmentKind, Material, Quality};
use crate::core::quality_stack::*;
use std::collections::BTreeMap;

const SHIRT: &str = "foundry_settlements:wool_shirt";

fn stock_of(list: &[(&str, Quality, u32)]) -> Option<Vec<(String, Quality, bool, u32)>> {
    Some(list.iter().map(|(i, q, n)| ((*i).to_owned(), *q, false, *n)).collect())
}

#[test]
fn normal_is_no_component() {
    assert_eq!(quality_component(Quality::Normal), None);
    assert_eq!(stack_quality(None), Quality::Normal);
    for q in Quality::ALL {
        assert_eq!(stack_quality(quality_component(q)), q);
    }
    assert_eq!(quality_component(Quality::Legendary), Some(6));
    assert_eq!(quality_component(Quality::Awful), Some(0));
}

#[test]
fn component_clamps() {
    assert_eq!(stack_quality(Some(-3)), Quality::Awful);
    assert_eq!(stack_quality(Some(99)), Quality::Legendary);
    assert_eq!(stack_quality(Some(2)), Quality::Normal);
}

#[test]
fn tooltip_lines_order_and_numbers() {
    let lines = quality_lines(GarmentKind::Parka, Material::Wool, Quality::Excellent);
    let en: Vec<String> = lines.iter().map(|l| l.0.to_english()).collect();
    assert_eq!(en[0], "Quality: excellent");
    assert_eq!(en[1], "Insulation: cold +67.2 C / heat +0.0 C");
    let hp = Garment::new(0, GarmentKind::Parka, Material::Wool, Quality::Excellent).max_hp;
    assert_eq!(hp, 187.0);
    assert_eq!(en[2], format!("Hit points: {}", hp as i64));
    assert_eq!(en.len(), 3);
    assert_eq!(lines[0].0.key, "tooltip.foundry_settlements.quality");
    assert_eq!(lines[1].0.key, "tooltip.foundry_settlements.insulation");
    assert_eq!(lines[2].0.key, "tooltip.foundry_settlements.hit_points");
}

#[test]
fn tier_colours() {
    let want = [("#9a9a9a", 0), ("#9a9a9a", 1), ("#ffffff", 2), ("#55ff55", 3), ("#55ffff", 4), ("#ffaa00", 5), ("#ff55ff", 6)];
    for (c, i) in want {
        assert_eq!(tier_colour(Quality::from_index(i)), c);
        assert_eq!(quality_lines(GarmentKind::Cap, Material::Cloth, Quality::from_index(i))[0].1, c);
    }
    // Normal is shown too.
    assert_eq!(quality_lines(GarmentKind::Cap, Material::Cloth, Quality::Normal)[0].0.to_english(), "Quality: normal");
}

#[test]
fn lines_only_for_garments() {
    assert!(lines_for_item("minecraft:stick", None).is_empty());
    assert_eq!(lines_for_item(SHIRT, Some(6))[0].0.to_english(), "Quality: legendary");
    assert_eq!(lines_for_item(SHIRT, None)[0].0.to_english(), "Quality: normal");
}

fn piece(camp: &mut Camp, q: Quality) {
    camp.next_garment += 1;
    camp.wardrobe.push(Garment::new(camp.next_garment, GarmentKind::Shirt, Material::Wool, q));
}

fn qualities(camp: &Camp) -> Vec<Quality> {
    let mut v: Vec<Quality> = camp.wardrobe.iter().map(|g| g.quality).collect();
    v.sort();
    v
}

#[test]
fn sync_matches_per_quality() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    piece(&mut camp, Quality::Good);
    piece(&mut camp, Quality::Normal);
    let ids: Vec<u32> = camp.wardrobe.iter().map(|g| g.id).collect();
    m.stock_quality = stock_of(&[(SHIRT, Quality::Good, 1), (SHIRT, Quality::Normal, 1)]);
    camp.sync_wardrobe(&m);
    assert_eq!(camp.wardrobe.iter().map(|g| g.id).collect::<Vec<_>>(), ids, "nothing changes");
    m.stock_quality = stock_of(&[(SHIRT, Quality::Excellent, 2)]);
    camp.sync_wardrobe(&m);
    assert_eq!(qualities(&camp), vec![Quality::Excellent, Quality::Excellent]);
    assert!(camp.wardrobe.iter().all(|g| !ids.contains(&g.id)), "the old two are gone");
}

#[test]
fn player_garment_enters_ledger_with_its_quality() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    m.stock_quality = stock_of(&[("foundry_settlements:cloth_cap", Quality::Masterwork, 1)]);
    camp.sync_wardrobe(&m);
    assert_eq!(camp.wardrobe.len(), 1);
    let g = &camp.wardrobe[0];
    assert_eq!((g.kind, g.material, g.quality), (GarmentKind::Cap, Material::Cloth, Quality::Masterwork));
    assert_eq!(g.hp, g.max_hp);
}

#[test]
fn legacy_item_without_component_is_normal() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    // The mock reports plain counts: Normal.
    stock(&mut m, SHIRT, 2);
    camp.sync_wardrobe(&m);
    assert_eq!(qualities(&camp), vec![Quality::Normal, Quality::Normal]);
    // A legacy ledger piece of stored quality Good keeps its record when its item shows no component.
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    piece(&mut camp, Quality::Good);
    let id = camp.wardrobe[0].id;
    m.containers.get_mut(&STOCK).unwrap().clear();
    stock(&mut m, SHIRT, 1);
    camp.sync_wardrobe(&m);
    assert_eq!(camp.wardrobe.len(), 1);
    assert_eq!((camp.wardrobe[0].id, camp.wardrobe[0].quality), (id, Quality::Good));
}

#[test]
fn reconcile_edge_cases() {
    let none = BTreeMap::new();
    let held = [(1, Quality::Good), (2, Quality::Good), (3, Quality::Poor)];
    let mut r = reconcile(&held, &none);
    r.remove.sort();
    assert_eq!(r.remove, vec![1, 2, 3]);
    assert!(r.add.is_empty());
    // One Good stack left: the first Good piece stays, the other Good and the Poor go.
    let mut r = reconcile(&held, &BTreeMap::from([(Quality::Good, 1)]));
    r.remove.sort();
    assert_eq!(r.remove, vec![2, 3]);
    // Three Normal stacks adopt the nearest pieces (Poor, then Good, Good) and need nothing new.
    let r = reconcile(&held, &BTreeMap::from([(Quality::Normal, 3)]));
    assert!(r.add.is_empty() && r.remove.is_empty());
    // Four need one new Normal piece.
    let r = reconcile(&held, &BTreeMap::from([(Quality::Normal, 4)]));
    assert_eq!(r.add, vec![Quality::Normal]);
}

#[test]
fn crafted_quality_reaches_the_stack() {
    let mut seen_quality = 0;
    for now in 0..400u64 {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let who = camp.colonists[0].id;
        add(m.cargo.entry(who).or_default(), SHIRT, 1);
        let id = camp.next_garment + 1;
        let skill = camp.colonists[0].skill(Work::Tailor).saturating_sub(1) * 2;
        let roll = (now ^ u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33;
        let q = garments::craft_quality(skill, roll);
        camp.garment_crafted(0, &mut m, SHIRT, now);
        // The item is still there, once, and the ledger piece has the rolled quality.
        assert_eq!(m.cargo[&who].get(SHIRT).copied().unwrap_or(0), 1);
        assert_eq!(camp.wardrobe.last().unwrap().quality, q);
        if quality_component(q).is_some() {
            seen_quality += 1;
            assert_eq!(m.given_quality, vec![(who, SHIRT.to_owned(), q)]);
        } else {
            assert!(m.given_quality.is_empty(), "Normal stays the plain item");
        }
    }
    assert!(seen_quality > 0, "some roll gives a non-Normal garment");
}

#[test]
fn taking_off_keeps_the_garments_quality() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let who = camp.colonists[0].id;
    let g = Garment::new(500, GarmentKind::Parka, Material::Wool, Quality::Legendary);
    camp.colonists[0].apparel.dress(g);
    camp.do_undress(0, &mut m, 500).unwrap();
    assert_eq!(m.given_quality, vec![(who, "foundry_settlements:wool_parka".to_owned(), Quality::Legendary)]);
    assert_eq!(camp.wardrobe.len(), 1);
}

struct RefusingWorld;

impl World for RefusingWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { None }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, _: Pos) -> BlockView { BlockView::Air }
    fn container(&self, _: Pos) -> Option<Counts> { None }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { unreachable!() }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { unreachable!() }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { unreachable!() }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { unreachable!() }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { unreachable!() }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { unreachable!() }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { unreachable!() }
}

#[test]
fn refused_undress_keeps_the_original_garment_worn() {
    let mut camp = camp_with(1, &mut Mock::default());
    let g = Garment::new(500, GarmentKind::Parka, Material::Wool, Quality::Legendary);
    camp.colonists[0].apparel.dress(g.clone());
    assert!(camp.do_undress(0, &mut RefusingWorld, g.id).is_err());
    assert_eq!(camp.colonists[0].apparel.worn(), &[g]);
    assert!(camp.wardrobe.is_empty());
}

#[test]
fn refused_quality_replacement_records_the_plain_quality() {
    let mut camp = camp_with(1, &mut Mock::default());
    let id = camp.next_garment + 1;
    let skill = camp.colonists[0].skill(Work::Tailor).saturating_sub(1) * 2;
    let now = (0..400u64).find(|now| {
        let roll = (now ^ u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33;
        garments::craft_quality(skill, roll) != Quality::Normal
    }).unwrap();
    camp.garment_crafted(0, &mut RefusingWorld, SHIRT, now);
    assert_eq!(camp.wardrobe.last().unwrap().quality, Quality::Normal);
}

#[test]
fn marked_stack_enters_the_ledger_tainted() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    stock(&mut m, SHIRT, 2);
    m.tainted_stored.insert((STOCK, SHIRT.into()), 1);
    camp.sync_wardrobe(&m);
    camp.sync_wardrobe(&m);
    assert_eq!(camp.wardrobe.len(), 2);
    assert_eq!(camp.wardrobe.iter().filter(|g| g.tainted).count(), 1);
}

#[test]
fn marked_cargo_taints_an_existing_record() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let who = camp.colonists[0].id;
    piece(&mut camp, Quality::Normal);
    add(m.cargo.entry(who).or_default(), SHIRT, 1);
    m.tainted_held.insert((who, SHIRT.into()), 1);
    camp.sync_wardrobe(&m);
    assert_eq!(camp.wardrobe.len(), 1);
    assert!(camp.wardrobe[0].tainted);
}

#[test]
fn a_fine_crafted_garment_sends_the_masterwork_letter() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].xp.0[Work::Tailor.index()] = crate::core::people::xp_for(crate::core::people::MAX_LEVEL);
    let who = camp.colonists[0].id;
    add(m.cargo.entry(who).or_default(), SHIRT, 1);
    let id = camp.next_garment + 1;
    let skill = camp.colonists[0].skill(Work::Tailor).saturating_sub(1) * 2;
    let now = (0..400u64).find(|now| {
        let roll = (now ^ u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33;
        garments::craft_quality(skill, roll) >= Quality::Excellent
    }).unwrap();
    camp.rt.jail.notes.clear();
    camp.garment_crafted(0, &mut m, SHIRT, now);
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("crafted a")), "{:?}", camp.rt.jail.notes);
}
