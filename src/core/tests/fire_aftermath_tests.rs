//! FIRE-F5: what burnt blocks leave and what burning containers lose, on a small world of its own.

use super::*;
use crate::core::construction::Kind as Order;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::camp::{BuildOrder, Workplace};
use crate::core::corpses::{self, Corpse, Origin};
use crate::core::fire::{Cause, FireEvent};
use crate::core::filth::Kind;
use crate::core::fire_weather::Wind;
use crate::core::{ColonistId, Counts, Face, Reason, Vec3, Work};
use std::collections::HashMap;

const PLANKS: &str = "minecraft:oak_planks";
const LOG: &str = "minecraft:oak_log";
const CHEST: &str = "minecraft:chest";
const STONE: &str = "minecraft:stone";
const AT: Pos = [0, 64, 0];

fn below(p: Pos) -> Pos {
    [p[0], p[1] - 1, p[2]]
}

#[derive(Default)]
struct Land {
    time: u64,
    blocks: HashMap<Pos, String>,
    /// Slots of each container.
    stored: HashMap<Pos, Vec<(String, u32)>>,
    /// What a removed container dropped.
    dropped: Vec<(String, u32)>,
    items: Vec<(Pos, String)>,
    odds: HashMap<Pos, (i32, i32)>,
}

impl Land {
    fn set(&mut self, p: Pos, id: &str) {
        self.blocks.insert(p, id.to_owned());
    }

    /// A block on a stone floor.
    fn standing(p: Pos, id: &str) -> Land {
        let mut land = Land::default();
        land.set(below(p), STONE);
        land.set(p, id);
        land
    }

    fn left(&self, p: Pos, item: &str) -> u32 {
        self.stored.get(&p).map_or(0, |s| s.iter().filter(|(i, _)| i == item).map(|(_, n)| n).sum())
    }

    fn filth(&self, p: Pos) -> Option<Kind> {
        self.blocks.get(&p).and_then(|id| Kind::of_block(id))
    }
}

impl World for Land {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _c: ColonistId, _t: Pos, _s: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            None => BlockView::Air,
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
        }
    }
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        Some((self.blocks.get(&p).cloned().unwrap_or_else(|| "minecraft:air".to_owned()), Vec::new()))
    }
    fn fire_odds(&self, p: Pos) -> Option<(i32, i32)> {
        self.odds.get(&p).copied()
    }
    fn sturdy_top(&self, p: Pos) -> bool {
        self.blocks.get(&p).is_some_and(|id| id == PLANKS || id == LOG || id == STONE || id == "minecraft:coal_block")
    }
    fn block_in_tag(&self, p: Pos, tag: &str) -> bool {
        let Some(id) = self.blocks.get(&p) else { return false };
        match tag {
            "minecraft:planks" => id.ends_with("_planks"),
            "minecraft:logs_that_burn" => id.ends_with("_log"),
            _ => false,
        }
    }
    fn set_filth(&mut self, p: Pos, filth: Option<(Kind, u8)>) -> Result<(), Reason> {
        match filth {
            Some((kind, _)) => self.set(p, kind.id()),
            None => {
                self.blocks.remove(&p);
            }
        }
        Ok(())
    }
    fn burn_away(&mut self, pos: Pos, block: &str) -> bool {
        if self.blocks.get(&pos).map(String::as_str) != Some(block) {
            return false;
        }
        self.blocks.remove(&pos);
        // Both halves of a bed.
        if block.ends_with("_bed") {
            let beside = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
            if let Some(other) = beside.iter().map(|d| [pos[0] + d[0], pos[1], pos[2] + d[2]]).find(|p| self.blocks.get(p).map(String::as_str) == Some(block)) {
                self.blocks.remove(&other);
            }
        }
        // As vanilla: a removed container drops what it still holds.
        self.dropped.extend(self.stored.remove(&pos).unwrap_or_default().into_iter().filter(|(_, n)| *n > 0));
        true
    }
    fn stored_stacks(&self, p: Pos) -> Vec<Stored> {
        let slots = self.stored.get(&p).map(Vec::as_slice).unwrap_or_default();
        slots.iter().enumerate().filter(|(_, (_, n))| *n > 0).map(|(slot, (item, n))| Stored { slot, item: item.clone(), n: *n }).collect()
    }
    fn burn_stack(&mut self, p: Pos, slot: usize, n: u32) -> u32 {
        let Some(s) = self.stored.get_mut(&p).and_then(|s| s.get_mut(slot)) else { return 0 };
        let gone = n.min(s.1);
        s.1 -= gone;
        gone
    }
    fn drop_item(&mut self, p: Pos, item: &str) -> bool {
        self.items.push((p, item.to_owned()));
        true
    }
    fn clear_block(&mut self, pos: Pos, id: &str) -> Result<(), Reason> {
        if self.blocks.get(&pos).map(String::as_str) != Some(id) {
            return Err(Reason::Refused("not there".into()));
        }
        self.blocks.remove(&pos);
        Ok(())
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.stored.get(&p).map(|s| s.iter().cloned().collect())
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Err(Reason::NoStation)
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Err(Reason::NoFood)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

fn camp() -> Camp {
    let mut camp = Camp::new(7, "Test", AT);
    camp.rt.blaze.wind = Some(Wind::CALM);
    camp
}

/// Burns `block` at [`AT`] out `n` times on fresh ground; how often `seen` holds.
fn times(camp: &mut Camp, block: &str, n: u32, seen: impl Fn(&Land) -> bool) -> u32 {
    camp.fires.rng = 0x5EED;
    (0..n)
        .filter(|_| {
            let mut land = Land::standing(AT, block);
            camp.rt.blaze.spare = Some(WRITES_PER_TICK);
            camp.burn_out(&mut land, AT, block);
            seen(&land)
        })
        .count() as u32
}

#[test]
fn a_full_block_goes_and_leaves_ash_about_half_the_time() {
    let mut camp = camp();
    let mut land = Land::standing(AT, PLANKS);
    camp.burn_out(&mut land, AT, PLANKS);
    assert_ne!(land.blocks.get(&AT).map(String::as_str), Some(PLANKS));
    let ash = times(&mut camp, PLANKS, 1000, |l| l.filth(AT) == Some(Kind::Ash));
    assert!((430..=570).contains(&ash), "{ash}");
    // Never rubble outside a building, never charcoal from planks.
    assert_eq!(times(&mut camp, PLANKS, 500, |l| l.filth(AT) == Some(Kind::Rubble) || !l.items.is_empty()), 0);
}

#[test]
fn no_ash_without_a_floor_from_a_flower_or_with_filth_off() {
    let mut camp = camp();
    for _ in 0..100 {
        let mut land = Land::default();
        land.set(AT, PLANKS);
        camp.burn_out(&mut land, AT, PLANKS);
        assert!(land.blocks.is_empty(), "{:?}", land.blocks);
    }
    assert_eq!(times(&mut camp, "minecraft:poppy", 200, |l| l.filth(AT).is_some()), 0);
    camp.rt.filth.settings.off = true;
    assert_eq!(times(&mut camp, PLANKS, 200, |l| l.filth(AT).is_some()), 0);
}

#[test]
fn a_burnt_out_puddle_just_goes() {
    let mut camp = camp();
    assert_eq!(times(&mut camp, "foundry_settlements:filth", 200, |l| l.blocks.contains_key(&AT)), 0);
}

#[test]
fn fuel_puddle_ignites_burns_out_and_leaves_no_ash() {
    let mut camp = still_camp();
    let mut land = Land::default();
    land.set(below(AT), STONE);
    assert!(camp.add_filth(&mut land, AT, Kind::Fuel, 1));
    assert!(camp.filth.contains(AT));
    assert_eq!(camp.flam_at(&land, AT), 2.0);
    assert!(camp.ignite_at(&mut land, AT, 0.5, Cause::Debug));
    assert_eq!(camp.fires.at(AT).map(|f| (f.flam, f.hp)), Some((2.0, 30.0)));
    burn_down(&mut camp, &mut land);
    assert_eq!(land.filth(AT), None);
    assert!(!land.blocks.contains_key(&AT));
    assert!(!camp.filth.contains(AT));
}

#[test]
fn logs_and_coal_drop_one_charcoal_a_quarter_of_the_time() {
    let mut camp = camp();
    for block in [LOG, "minecraft:coal_block"] {
        let got = times(&mut camp, block, 1000, |l| l.items == [(AT, CHARCOAL.to_owned())]);
        assert!((190..=310).contains(&got), "{block}: {got}");
    }
}

#[test]
fn ash_waits_for_a_free_block_write() {
    let mut camp = camp();
    camp.rt.blaze.spare = Some(0);
    camp.rt.blaze.litter.push((AT, Kind::Ash));
    let mut land = Land::default();
    land.set(below(AT), STONE);
    camp.fire_litter(&mut land);
    assert_eq!(land.filth(AT), None);
    // The next tick has writes again, with no fire left to run.
    camp.fire_tick(&mut land, 1);
    assert_eq!(land.filth(AT), Some(Kind::Ash));
    assert!(camp.rt.blaze.litter.is_empty());
    assert_eq!(camp.rt.blaze.spare, Some(WRITES_PER_TICK - 1));
}

#[test]
fn each_pass_takes_four_times_the_flammability_from_one_stack() {
    for (item, lost) in [("minecraft:wheat", 6), ("minecraft:white_wool", 5), ("minecraft:oak_planks", 4), ("minecraft:bread", 3), ("minecraft:tnt", 4)] {
        let mut camp = camp();
        let mut land = Land::standing(AT, CHEST);
        land.stored.insert(AT, vec![("minecraft:iron_ingot".into(), 10), (item.into(), 20)]);
        camp.scorch_contents(&mut land, AT);
        assert_eq!(land.left(AT, item), 20 - lost, "{item}");
        assert_eq!(land.left(AT, "minecraft:iron_ingot"), 10);
    }
}

#[test]
fn only_one_stack_suffers_a_pass_and_never_more_than_it_holds() {
    let mut camp = camp();
    let mut land = Land::standing(AT, CHEST);
    land.stored.insert(AT, vec![("minecraft:wheat".into(), 2), ("minecraft:stick".into(), 30)]);
    camp.scorch_contents(&mut land, AT);
    let (wheat, sticks) = (land.left(AT, "minecraft:wheat"), land.left(AT, "minecraft:stick"));
    assert!((wheat, sticks) == (0, 30) || (wheat, sticks) == (2, 26), "{wheat} {sticks}");
}

#[test]
fn a_burning_chest_loses_items_pass_by_pass_and_the_rest_that_burns_when_it_goes() {
    let mut camp = camp();
    let mut land = Land::standing(AT, CHEST);
    land.stored.insert(AT, vec![("minecraft:bread".into(), 64), ("minecraft:iron_ingot".into(), 12), ("minecraft:tnt".into(), 3)]);
    camp.ledger.put_new(AT, "minecraft:bread", 64, 0, 0);
    assert!(camp.ignite_at(&mut land, AT, 0.1, Cause::Debug));
    land.time = camp.fires.fires[0].next;
    let now = land.time;
    camp.fire_tick(&mut land, now);
    // 67 burnable items; the pass took bread (0.7: 3) or TNT (1.0: all 3).
    assert_eq!(land.left(AT, "minecraft:bread") + land.left(AT, "minecraft:tnt"), 64);
    assert!(camp.rt.blaze.events.iter().all(|e| !matches!(e, FireEvent::Scorched(_))), "passes are not kept for the adapter");
    while !camp.fires.fires.is_empty() {
        land.time = camp.fires.fires[0].next;
        let now = land.time;
        camp.fire_tick(&mut land, now);
    }
    assert_eq!(land.dropped, [("minecraft:iron_ingot".to_owned(), 12)]);
    assert!(camp.ledger.at(AT).is_none(), "the ledger rows go with the items");
    // The report: one block and every stored item that burnt.
    let note = camp.rt.jail.notes.iter().map(|l| l.to_english()).find(|l| l.starts_with("The fire is out")).expect("a report");
    assert_eq!(note, "The fire is out: 1 blocks and 67 stored items lost.");
    let entry = camp.chronicle.last().expect("a chronicle entry");
    assert_eq!((entry.what, entry.name.as_str()), (chronicle::What::Fire, "1"));
}

#[test]
fn a_burnt_bed_frees_its_claim_and_leaves_the_neighbour_alone() {
    let mut camp = camp();
    let (head, other) = ([0, 64, 1], [2, 64, 0]);
    let mut land = Land::standing(AT, "minecraft:red_bed");
    land.set(head, "minecraft:red_bed");
    land.set(other, "minecraft:blue_bed");
    let a = camp.recruit(1, "Ada", 0).unwrap();
    let b = camp.recruit(2, "Bo", 0).unwrap();
    let (a, b) = (camp.index(a).unwrap(), camp.index(b).unwrap());
    // The claim is on the half the scan picked, not the one that burnt out.
    camp.colonists[a].bed = Some(head);
    camp.colonists[a].sickbed = Some(head);
    camp.colonists[b].bed = Some(other);
    camp.rt.beds = vec![head, other];
    camp.burn_out(&mut land, AT, "minecraft:red_bed");
    assert_eq!((camp.colonists[a].bed, camp.colonists[a].sickbed), (None, None));
    assert_eq!(camp.colonists[b].bed, Some(other));
    assert_eq!(camp.rt.beds, [other]);
}

#[test]
fn a_burnt_corpse_is_gone() {
    let mut camp = camp();
    let mut land = Land::standing(AT, corpses::BLOCK);
    camp.corpses.push(Corpse { id: 1, name: "Cy".into(), origin: Origin::Colonist, human: true, faction: None, died: 0, pos: AT, rot: 0.0, placed: true, last: 0, apparel: Vec::new(), gear: Vec::new(), gear_key: 0, risen: false, person: None, held_by: None, snapshot: None, look: None, ops: Vec::new(), cut: None, dont_strip: None, exhumed: false });
    camp.burn_out(&mut land, AT, corpses::BLOCK);
    assert!(camp.corpses.is_empty());
    assert!(camp.rt.removals.iter().all(|c| !c.placed), "no block is cleared where ash may lie");
}

fn order(id: u32, origin: Pos, kind: Order, block: &str) -> BuildOrder {
    BuildOrder {
        id,
        blueprint: Blueprint { name: "hut".into(), parts: vec![Part { at: [0, 0, 0], block: block.into(), item: block.into(), facing: None, props: Default::default() }], style: None, graves: Vec::new(), volume: None },
        origin,
        rot: 0,
        staging: None,
        urgent: false,
        done: true,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Default::default(),
        kind,
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    }
}

#[test]
fn a_standing_hut_counts_its_burnt_blocks_and_sometimes_leaves_rubble() {
    let mut camp = camp();
    camp.orders.push(order(1, AT, Order::Build, PLANKS));
    camp.workplaces.push(Workplace { id: 4, work: Work::Cook, tier: 1, origin: AT, rot: 0, station: AT, upgrading: None, style: None, building: String::new() });
    let rubble = times(&mut camp, PLANKS, 1000, |l| l.filth(AT) == Some(Kind::Rubble));
    assert!((80..=175).contains(&rubble), "{rubble}");
    assert_eq!(camp.fires.burned.get(&4), Some(&1000));
    // Removed since: no building stands there.
    camp.orders.push(order(2, AT, Order::Remove, PLANKS));
    camp.fires.burned.clear();
    assert_eq!(times(&mut camp, PLANKS, 300, |l| l.filth(AT) == Some(Kind::Rubble)), 0);
    assert!(camp.fires.burned.is_empty());
}

#[test]
fn a_burn_out_records_the_block_before_it_goes() {
    let mut camp = camp();
    camp.orders.push(order(1, AT, Order::Build, PLANKS));
    let mut land = Land::standing(AT, PLANKS);
    camp.burn_out(&mut land, AT, PLANKS);
    assert_ne!(land.blocks.get(&AT).map(String::as_str), Some(PLANKS), "the block is gone");
    let ghost = camp.damage.get(AT).expect("recorded");
    assert_eq!((ghost.block.as_str(), ghost.cause), (PLANKS, crate::core::damage::Cause::Fire));
}

#[test]
fn the_upper_half_of_a_door_belongs_to_its_building() {
    let mut camp = camp();
    camp.orders.push(order(1, AT, Order::Build, "minecraft:oak_door"));
    assert_eq!(camp.standing_part([0, 65, 0]), Some(AT));
    assert_eq!(camp.standing_part([1, 64, 0]), None);
}

/// Spread off, as in the PC recipe.
fn still_camp() -> Camp {
    let mut camp = camp();
    camp.rt.blaze.settings.spread = false;
    camp
}

/// Ticks the camp from fire to fire until none is left; the reports sent.
fn burn_down(camp: &mut Camp, land: &mut Land) -> Vec<String> {
    while let Some(next) = camp.fires.fires.iter().map(|f| f.next).min() {
        land.time = next.max(land.time + 1);
        let now = land.time;
        camp.fire_tick(land, now);
    }
    camp.rt.jail.notes.iter().map(|l| l.to_english()).filter(|l| l.starts_with("The fire is out")).collect()
}

fn light(camp: &mut Camp, land: &mut Land, p: Pos, id: &str, cause: Cause) {
    land.set(p, id);
    assert!(camp.ignite_at(land, p, 1.0, cause), "{id} at {p:?}");
}

/// Lava under the claim, as the lush cave of PC run 1744.
fn cave_fires(camp: &mut Camp, land: &mut Land) {
    light(camp, land, [-31, 43, -24], "minecraft:short_grass", Cause::Lava);
    light(camp, land, [-49, 43, 46], "minecraft:vine", Cause::Adopted);
    land.set([-40, 19, -31], "minecraft:big_dripleaf_stem");
    land.odds.insert([-40, 19, -31], (60, 100));
    assert!(camp.ignite_at(land, [-40, 19, -31], 1.0, Cause::Lava));
}

#[test]
fn two_chests_report_their_own_blocks_and_items_not_the_cave_fires() {
    let (mut camp, mut land) = (still_camp(), Land::default());
    let (west, east) = ([-4, 64, 4], [4, 64, 4]);
    land.stored.insert(west, vec![("minecraft:wheat".into(), 64), ("minecraft:iron_ingot".into(), 12), ("minecraft:tnt".into(), 2)]);
    land.stored.insert(east, vec![("minecraft:wheat".into(), 32)]);
    light(&mut camp, &mut land, west, CHEST, Cause::Debug);
    light(&mut camp, &mut land, east, CHEST, Cause::Debug);
    cave_fires(&mut camp, &mut land);
    assert_eq!(burn_down(&mut camp, &mut land), ["The fire is out: 2 blocks and 98 stored items lost."]);
    assert_eq!(camp.chronicle.len(), 1);
}

#[test]
fn sixteen_planks_and_logs_report_sixteen_blocks() {
    let (mut camp, mut land) = (still_camp(), Land::default());
    for x in [-10, -7, -4, -1, 2, 5, 8, 11] {
        light(&mut camp, &mut land, [x, 64, 8], PLANKS, Cause::Debug);
        light(&mut camp, &mut land, [x, 64, 12], LOG, Cause::Debug);
    }
    cave_fires(&mut camp, &mut land);
    assert_eq!(burn_down(&mut camp, &mut land), ["The fire is out: 16 blocks and 0 stored items lost."]);
}

#[test]
fn fires_apart_report_apart_and_close_ones_together() {
    let (mut camp, mut land) = (still_camp(), Land::default());
    light(&mut camp, &mut land, AT, PLANKS, Cause::Debug);
    light(&mut camp, &mut land, [9, 64, 0], PLANKS, Cause::Debug);
    assert_eq!(burn_down(&mut camp, &mut land), ["The fire is out: 1 blocks and 0 stored items lost."; 2]);
    camp.rt.jail.notes.clear();
    light(&mut camp, &mut land, AT, PLANKS, Cause::Debug);
    light(&mut camp, &mut land, [8, 64, 0], PLANKS, Cause::Debug);
    assert_eq!(burn_down(&mut camp, &mut land), ["The fire is out: 2 blocks and 0 stored items lost."]);
}

#[test]
fn a_wild_fire_is_told_only_when_it_is_near_home_or_takes_what_the_colony_owns() {
    let told = |camp: &mut Camp, land: &mut Land, p: Pos, id: &str, cause: Cause| {
        camp.rt.jail.notes.clear();
        light(camp, land, p, id, cause);
        burn_down(camp, land).len()
    };
    let (mut camp, mut land) = (still_camp(), Land::default());
    let away = [30, 64, 0];
    for cause in [Cause::Lava, Cause::Lightning, Cause::Adopted] {
        assert_eq!(told(&mut camp, &mut land, away, LOG, cause), 0, "{cause:?}");
    }
    assert!(camp.chronicle.is_empty());
    assert_eq!(told(&mut camp, &mut land, away, LOG, Cause::Debug), 1, "not a wild cause");
    assert_eq!(told(&mut camp, &mut land, away, PLANKS, Cause::Lava), 1, "not natural");
    land.stored.insert([30, 64, 0], Vec::new());
    assert_eq!(told(&mut camp, &mut land, [30, 64, 0], CHEST, Cause::Lava), 1, "an empty chest");
    camp.orders.push(order(1, [20, 64, 0], Order::Build, LOG));
    assert_eq!(told(&mut camp, &mut land, [20, 64, 0], LOG, Cause::Lava), 1, "a building's block");
    assert_eq!(told(&mut camp, &mut land, [24, 64, 0], LOG, Cause::Lava), 1, "4 from a building");
    assert_eq!(told(&mut camp, &mut land, [25, 64, 0], LOG, Cause::Lava), 0, "5 from a building");
}

#[test]
fn a_fire_only_in_the_rim_is_not_told() {
    let (mut camp, mut land) = (still_camp(), Land::default());
    // The claim ends at x 79; fires are run 8 blocks further.
    light(&mut camp, &mut land, [82, 64, 0], PLANKS, Cause::Debug);
    assert!(burn_down(&mut camp, &mut land).is_empty());
    light(&mut camp, &mut land, [82, 64, 0], PLANKS, Cause::Debug);
    light(&mut camp, &mut land, [76, 64, 0], PLANKS, Cause::Debug);
    assert_eq!(burn_down(&mut camp, &mut land), ["The fire is out: 2 blocks and 0 stored items lost."], "one record is claimed");
}
