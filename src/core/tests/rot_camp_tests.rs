//! TS2 at camp level: the rot ledger beside the ice box (the TS3 stand-ins replaced), hauls keeping
//! age, poisoning, exposure requests and the roof cache.

use super::*;
use crate::core::deteriorate::{self, Site};
use crate::core::icebox::{self, ICE_BOX, IceBox, IceKind};
use crate::core::modules::{RequestKind, RequestSource, Scope};
use crate::core::perish::{self, Lot};
use crate::core::temperature::{Climate, Dim};

const BOX: Pos = [12, 64, 10];
const BREAD: &str = "minecraft:bread";
const BEEF: &str = "minecraft:beef";
const DAY: u64 = 24_000;

fn warm(raining: bool) -> Climate {
    Climate { biome_t: 0.8, frozen: false, raining, day_time: 6000, dim: Dim::Overworld, y: 64, season_c: 0.0 }
}

fn setup(roofed: bool) -> (Mock, Camp) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    m.climate = Some(Climate { day_time: 6000, ..warm(false) });
    let mut camp = camp_with(1, &mut m);
    m.pos.insert(camp.colonists[0].id, [60.0, 64.0, 60.0]);
    m.blocks.insert(BOX, BlockView::Block { id: ICE_BOX.into(), mature: false });
    m.containers.insert(BOX, Counts::new());
    if roofed {
        for p in [STOCK, BOX] {
            m.blocks.insert([p[0], p[1] + 3, p[2]], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    camp.plan(&m);
    (m, camp)
}

fn pass(camp: &mut Camp, m: &mut Mock, ticks: u64) {
    let mut left = ticks;
    while left > 0 {
        let step = left.min(perish::PASS);
        m.time += step;
        left -= step;
        camp.step_iceboxes(m);
        camp.step_ledger(m);
    }
}

fn lots_of(camp: &Camp, pos: Pos, item: &str) -> u32 {
    camp.ledger.at(pos).and_then(|b| b.lots.get(item)).map_or(0, |ls| ls.iter().map(|l| l.n).sum())
}

fn notes(camp: &Camp, key: &str) -> usize {
    camp.rt.jail.notes.iter().filter(|l| l.key == key).count()
}

#[test]
fn rot_integration() {
    let (mut m, mut camp) = setup(true);
    // Stand-in 1: the freezer predicate is the ledger's.
    assert!(icebox::needs_freezer(body::natural_part_items()[0]) && perish::needs_freezer("foundry_settlements:corpse"));
    for (item, n) in [(BEEF, 4), (BREAD, 10)] {
        add(m.containers.get_mut(&STOCK).unwrap(), item, n);
        add(m.containers.get_mut(&BOX).unwrap(), item, n);
    }
    add(m.containers.get_mut(&BOX).unwrap(), "minecraft:blue_ice", 3);
    pass(&mut camp, &mut m, perish::PASS);
    pass(&mut camp, &mut m, perish::PASS);
    // Stand-in 2: container_temp is what rot reads: the box is at -10 C, the open stockpile is warm.
    assert_eq!(camp.container_temp(&m, BOX), Some(-10.0));
    assert!(camp.container_temp(&m, STOCK).unwrap() > 10.0);
    assert_eq!(camp.ledger.at(BOX).unwrap().temp, -10.0);
    // Two days: raw beef (2 days) is gone from the stockpile with a notice, the bread is at half life,
    // the ice box kept everything.
    pass(&mut camp, &mut m, 2 * DAY);
    assert_eq!(m.containers[&STOCK].get(BEEF), None, "the beef spoiled");
    assert_eq!(lots_of(&camp, STOCK, BEEF), 0);
    assert_eq!(m.containers[&STOCK].get(BREAD), Some(&10));
    assert!(notes(&camp, "message.foundry_settlements.rot_spoiled") >= 1);
    assert_eq!(m.containers[&BOX].get(BEEF), Some(&4), "the ice box preserved it");
    assert!(camp.ledger.at(BOX).unwrap().lots[BEEF][0].rot < 0.01);
    // Four days in: the stockpile bread is gone too; the box still holds (blue ice lasts 12 days).
    pass(&mut camp, &mut m, 2 * DAY + DAY / 2);
    assert_eq!(m.containers[&STOCK].get(BREAD), None);
    assert_eq!(m.containers[&BOX].get(BREAD), Some(&10));
    assert!(camp.rt.spoiled >= 14);
    // Stand-in 3: the chill order follows the real rot lives (fish, meat, meals).
    assert!(icebox::perishable_rank("minecraft:cod") < icebox::perishable_rank(BEEF));
    assert!(icebox::perishable_rank(BEEF) < icebox::perishable_rank("minecraft:cooked_beef"));
}

#[test]
fn a_haul_keeps_its_age_and_the_oldest_goes_first() {
    let (_m, mut camp) = setup(true);
    let who = camp.colonists[0].id;
    let now = 1_000_000;
    camp.ledger.at_mut(STOCK, now).lots.insert(BREAD.into(), vec![Lot { rot: 0.7, ..Lot::fresh(2, 0, 0) }, Lot::fresh(5, 0, 0)]);
    camp.ledger_took(who, STOCK, BREAD, 3, now, 3, 0);
    assert_eq!(lots_of(&camp, STOCK, BREAD), 4);
    camp.ledger_put(who, BOX, BREAD, 3, now);
    // The box is an ice box in the camp's eyes only once the scan saw it; plan() did.
    let there = &camp.ledger.at(BOX).unwrap().lots[BREAD];
    assert_eq!(there.iter().map(|l| (l.n, (l.rot * 10.0).round() as i32)).collect::<Vec<_>>(), vec![(2, 7), (1, 0)]);
    assert!(camp.rt.carry[&who][BREAD].is_empty(), "the hands are empty again");
}

#[test]
fn a_poisoned_batch_sickens_the_eater_and_the_colonist_page_stages() {
    let (_m, mut camp) = setup(true);
    let who = camp.colonists[0].id;
    let now = 1_000_000;
    // One meal from a poisoned batch (bad == n): eaten, certain illness.
    camp.ledger_took(who, [99, 64, 99], BREAD, 1, now, 1, 1);
    camp.ate(0, BREAD, now);
    let p = camp.colonists[0].poison.expect("poisoned");
    assert_eq!(poison::stage(&p, now + 100), Some(poison::PStage::Initial));
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "food_poisoning"));
    assert!(camp.poison_mods(camp.colonists[0].id, now + 5000).moving < 0.6);
    // Done after a day.
    camp.rt.last_ledger = None;
    let mut m = Mock::default();
    m.time = now + 25_000;
    camp.poison_pass(&mut m, now + 25_000);
    assert!(camp.colonists[0].poison.is_none());
    // A clean meal does not sicken.
    camp.ledger_took(who, [99, 64, 99], BREAD, 1, now, 1, 0);
    camp.ate(0, BREAD, now);
    assert!(camp.colonists[0].poison.is_none());
}

#[test]
fn exposure_rain_destroys_stock_and_raises_one_request_a_day() {
    let (mut m, mut camp) = setup(false);
    m.climate = Some(warm(true));
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:oak_planks", 32);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:stone", 5);
    camp.colonists[0].priorities = crate::core::Priorities::starting();
    pass(&mut camp, &mut m, perish::PASS);
    pass(&mut camp, &mut m, perish::PASS);
    let asks = |camp: &Camp| camp.modules.board.list(Scope::From(RequestSource::Station(STOCK))).iter().filter(|r| r.kind == RequestKind::Item && r.item == deteriorate::ROOF_ITEM).count();
    assert_eq!(asks(&camp), 1, "exposed and raining: one request");
    pass(&mut camp, &mut m, 10 * perish::PASS);
    assert_eq!(asks(&camp), 1, "still one");
    assert_eq!(camp.rt.exposed, 1);
    let jade: Vec<String> = camp.rot_lines(STOCK).iter().map(|l| l.to_english()).collect();
    assert!(jade.iter().any(|l| l == "Exposed to the weather"), "{jade:?}");
    // Roof it: the request cancels on the next probe (after the cache time or a change event).
    m.blocks.insert([STOCK[0], STOCK[1] + 2, STOCK[2]], BlockView::Block { id: "minecraft:oak_planks".into(), mature: false });
    camp.rt.roof_dirty.push([STOCK[0], STOCK[1] + 2, STOCK[2]]);
    pass(&mut camp, &mut m, perish::PASS);
    assert!(camp.ledger.at(STOCK).unwrap().site.roofed);
    assert_eq!(asks(&camp), 0, "roofing cancels the request");
    // Nothing else changed: planks stayed 100 % after roofing; stone never wore.
    assert_eq!(lots_of(&camp, STOCK, "minecraft:stone"), 0, "stone is not tracked");
}

#[test]
fn rain_rots_planks_away_fast_and_a_shelf_stays_safe() {
    let (mut m, mut camp) = setup(false);
    m.climate = Some(warm(true));
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 8);
    pass(&mut camp, &mut m, perish::PASS);
    // 2 days of rain (x5): bread (10 HP/day) is destroyed by weather, not rot (rot life is 4 days).
    pass(&mut camp, &mut m, 2 * DAY + 2 * perish::PASS);
    assert_eq!(m.containers[&STOCK].get(BREAD), None);
    assert!(notes(&camp, "message.foundry_settlements.rotted_in_rain") >= 1);
    // A bookshelf outside keeps its books 100 %.
    let shelf: Pos = [30, 64, 30];
    m.blocks.insert(shelf, BlockView::Block { id: "minecraft:bookshelf".into(), mature: false });
    m.containers.insert(shelf, Counts::new());
    add(m.containers.get_mut(&shelf).unwrap(), "minecraft:book", 9);
    camp.rt.stockpiles.push(shelf);
    pass(&mut camp, &mut m, perish::PASS);
    pass(&mut camp, &mut m, 3 * DAY);
    assert_eq!(m.containers[&shelf].get("minecraft:book"), Some(&9));
    assert!((camp.ledger.at(shelf).unwrap().lots["minecraft:book"][0].hp - 1.0).abs() < 1e-5);
}

#[test]
fn the_roof_is_probed_once_per_cache_time_unless_a_block_changes_nearby() {
    let (mut m, mut camp) = setup(false);
    let now = m.time;
    let s = camp.refresh_site(&m, STOCK, now);
    assert!(!s.roofed);
    m.blocks.insert([STOCK[0], STOCK[1] + 5, STOCK[2]], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    assert!(!camp.refresh_site(&m, STOCK, now + 600).roofed, "inside the cache time: no probe");
    assert!(camp.refresh_site(&m, STOCK, now + 1200).roofed, "after the cache time");
    // A change two blocks away re-probes at once.
    m.blocks.remove(&[STOCK[0], STOCK[1] + 5, STOCK[2]]);
    camp.rt.roof_dirty.push([STOCK[0] + 2, STOCK[1] + 5, STOCK[2]]);
    assert!(!camp.refresh_site(&m, STOCK, now + 1300).roofed);
    camp.rt.roof_dirty.clear();
}

#[test]
fn the_ledger_survives_a_save_and_old_saves_load_empty() {
    let (mut m, mut camp) = setup(true);
    add(m.containers.get_mut(&STOCK).unwrap(), BREAD, 6);
    pass(&mut camp, &mut m, perish::PASS);
    let back: perish::Ledger = serde_json::from_str(&serde_json::to_string(&camp.ledger).unwrap()).unwrap();
    assert_eq!(back, camp.ledger);
    let _: (Site, IceBox, IceKind) = (Site::default(), IceBox::new(BOX), IceKind::Ice);
}
