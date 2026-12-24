//! REPAIR-RP1: the damage record, on a small world of its own.

use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::camp::BuildOrder;
use crate::core::{ColonistId, Counts, Face, Reason, Vec3};
use std::collections::HashMap;

const PLANKS: &str = "minecraft:oak_planks";
const DOOR: &str = "minecraft:oak_door";
const BED: &str = "minecraft:red_bed";
const TORCH: &str = "minecraft:wall_torch";
const AT: Pos = [0, 64, 0];

#[derive(Default)]
struct Land {
    time: u64,
    blocks: HashMap<Pos, (String, Props)>,
    unloaded: HashSet<Pos>,
}

fn props(list: &[(&str, &str)]) -> Props {
    list.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
}

impl Land {
    fn set(&mut self, p: Pos, id: &str, state: &[(&str, &str)]) {
        self.blocks.insert(p, (id.to_owned(), props(state)));
    }

    fn remove(&mut self, p: Pos) {
        self.blocks.remove(&p);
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
        if self.unloaded.contains(&p) {
            return BlockView::Unloaded;
        }
        match self.blocks.get(&p) {
            None => BlockView::Air,
            Some((id, _)) => BlockView::Block { id: id.clone(), mature: false },
        }
    }
    fn full_state(&self, p: Pos) -> Option<(String, Props)> {
        if self.unloaded.contains(&p) {
            return None;
        }
        Some(self.blocks.get(&p).cloned().unwrap_or_else(|| ("minecraft:air".to_owned(), Vec::new())))
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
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

fn part(at: Pos, block: &str, item: &str, facing: Option<u8>) -> Part {
    Part { at, block: block.to_owned(), item: item.to_owned(), facing, props: Vec::new() }
}

fn order(origin: Pos, parts: Vec<Part>, done: bool, kind: Kind) -> BuildOrder {
    BuildOrder {
        id: 1,
        blueprint: Blueprint { name: "test".into(), parts, style: None, graves: Vec::new(), volume: None },
        origin,
        rot: 0,
        staging: None,
        urgent: false,
        done,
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

/// A standing building at [`AT`] with its blocks in the world: `(offset, block, state, item)`.
fn built(blocks: &[(Pos, &str, &[(&str, &str)], &str)]) -> (Camp, Land) {
    let mut camp = Camp::new(7, "Test", AT);
    let mut land = Land::default();
    let mut parts = Vec::new();
    for &(at, block, state, item) in blocks {
        let pos = [AT[0] + at[0], AT[1] + at[1], AT[2] + at[2]];
        land.set(pos, block, state);
        // The second half is placed by the first part.
        if !state.contains(&("half", "upper")) && !state.contains(&("part", "head")) {
            parts.push(part(at, block, item, Some(0)));
        }
    }
    camp.orders.push(order(AT, parts, true, Kind::Build));
    (camp, land)
}

/// `n` plank blocks in a row from [`AT`].
fn wall(n: i32) -> (Camp, Land) {
    let blocks: Vec<(Pos, &str, &[(&str, &str)], &str)> = (0..n).map(|x| ([x, 0, 0], PLANKS, &[][..], PLANKS)).collect();
    built(&blocks)
}

fn cells(camp: &Camp) -> Vec<Pos> {
    camp.damage.ghosts().iter().map(|g| g.pos).collect()
}

fn at(x: i32) -> Pos {
    [x, 64, 0]
}

#[test]
fn only_the_standing_blueprint_and_the_hall_are_the_footprint() {
    let (mut camp, mut land) = wall(2);
    land.set(at(5), PLANKS, &[]);
    assert!(!camp.damage(&land, at(5), Cause::Explosion), "a block the blueprint doesn't have");
    assert!(camp.damage(&land, at(0), Cause::Explosion));
    let g = &camp.damage.ghosts()[0];
    assert_eq!((g.building, g.cause, g.block.as_str(), g.item.as_deref()), (AT, Cause::Explosion, PLANKS, Some(PLANKS)));

    camp.hall = Some(at(5));
    land.set(at(5), TOWN_HALL, &[]);
    assert!(camp.damage(&land, at(5), Cause::Mob));
    assert_eq!(camp.damage.get(at(5)).unwrap().building, at(5));

    // Removed by the newest finished order: nothing stands there.
    let (mut camp, land) = wall(2);
    camp.orders.push(order(AT, Vec::new(), true, Kind::Remove));
    assert!(!camp.damage(&land, at(0), Cause::Fire));
}

#[test]
fn nothing_is_recorded_during_an_open_order_or_with_the_rule_off() {
    for kind in [Kind::Build, Kind::Upgrade, Kind::Repair, Kind::Remove] {
        let (mut camp, land) = wall(2);
        camp.orders.push(order(AT, vec![part([0, 0, 0], PLANKS, PLANKS, None)], false, kind));
        assert!(!camp.damage(&land, at(0), Cause::Fire), "{kind:?}");
        assert!(camp.damage.ghosts().is_empty());
    }
    let (mut camp, land) = wall(2);
    camp.rt.damage.settings.off = true;
    assert!(!camp.damage(&land, at(0), Cause::Fire));
}

#[test]
fn damage_keeps_being_recorded_during_a_ghost_order() {
    let (mut camp, land) = wall(2);
    let mut repair = order(AT, vec![part([0, 0, 0], PLANKS, PLANKS, None)], false, Kind::Repair);
    repair.ghosts = true;
    camp.orders.push(repair);
    assert!(camp.damage(&land, at(0), Cause::Fire));
    assert_eq!(cells(&camp), vec![at(0)]);
}

#[test]
fn natural_change_and_litter_are_never_ghosted() {
    let never = [
        "minecraft:fire", "minecraft:water", "minecraft:lava", "minecraft:snow", "minecraft:ice", "minecraft:wheat", "minecraft:oak_sapling",
        "minecraft:short_grass", "minecraft:poppy", "minecraft:red_tulip", "foundry_settlements:filth", "foundry_settlements:filth_ash",
        "foundry_settlements:blood", corpses::BLOCK, corpses::NAMED_GRAVE, "minecraft:air",
    ];
    for block in never {
        let (mut camp, mut land) = wall(1);
        land.set(AT, block, &[]);
        assert!(!camp.damage(&land, AT, Cause::Other), "{block}");
    }
    assert!(!ghostable("minecraft:oak_leaves", &props(&[("persistent", "false")])));
    assert!(ghostable("minecraft:oak_leaves", &props(&[("persistent", "true")])));
    assert!(ghostable("minecraft:potted_poppy", &[]));
}

#[test]
fn the_first_record_of_a_cell_wins() {
    let (mut camp, mut land) = wall(1);
    assert!(camp.damage(&land, AT, Cause::Fire));
    land.set(AT, "minecraft:stone", &[]);
    assert!(!camp.damage(&land, AT, Cause::Mob));
    assert_eq!(cells(&camp), [AT]);
    assert_eq!((camp.damage.ghosts()[0].block.as_str(), camp.damage.ghosts()[0].cause), (PLANKS, Cause::Fire));
}

#[test]
fn both_halves_of_a_door_and_a_bed_are_recorded_and_cleared_together() {
    let (mut camp, mut land) = built(&[
        ([0, 0, 0], DOOR, &[("half", "lower"), ("facing", "south")], DOOR),
        ([0, 1, 0], DOOR, &[("half", "upper"), ("facing", "south")], DOOR),
        ([3, 0, 0], BED, &[("part", "foot"), ("facing", "south")], BED),
        ([3, 0, 1], BED, &[("part", "head"), ("facing", "south")], BED),
    ]);
    assert!(camp.damage(&land, [0, 65, 0], Cause::Raider), "hit on the upper half");
    assert!(camp.damage(&land, [3, 64, 0], Cause::Raider));
    assert_eq!(camp.damage.ghosts().len(), 4);
    assert!(camp.damage.contains(AT) && camp.damage.contains([3, 64, 1]));
    assert!(camp.damage.ghosts().iter().all(|g| g.item.as_deref() == Some(g.block.as_str())));

    land.set(AT, DOOR, &[("half", "lower"), ("facing", "north")]);
    assert_eq!(camp.fill_ghost(&land, AT, false).len(), 2);
    assert_eq!(camp.damage.ghosts().len(), 2);
}

#[test]
fn the_item_is_the_parts_or_the_folded_block() {
    let (mut camp, mut land) = built(&[([0, 0, 0], TORCH, &[], "minecraft:torch"), ([1, 0, 0], PLANKS, &[], PLANKS), ([2, 0, 0], PLANKS, &[], PLANKS), ([3, 0, 0], PLANKS, &[], PLANKS)]);
    land.set(at(1), "minecraft:soul_wall_torch", &[]);
    land.set(at(2), "minecraft:potted_poppy", &[]);
    land.set(at(3), "minecraft:oak_wall_sign", &[]);
    for x in 0..4 {
        camp.damage(&land, at(x), Cause::Other);
    }
    let items: Vec<Option<&str>> = (0..4).map(|x| camp.damage.get(at(x)).unwrap().item.as_deref()).collect();
    assert_eq!(items, [Some("minecraft:torch"), Some("minecraft:soul_torch"), None, Some("minecraft:oak_sign")]);
}

#[test]
fn restorable_keeps_orientation_and_never_contents() {
    let all = props(&[("facing", "east"), ("waterlogged", "true"), ("level", "5"), ("lit", "true"), ("type", "double"), ("half", "top"), ("candles", "3"), ("has_book", "true")]);
    assert_eq!(restorable(&all), props(&[("facing", "east"), ("half", "top")]));
    assert_eq!(restorable(&props(&[("type", "top"), ("axis", "x")])), props(&[("type", "top"), ("axis", "x")]));
}

#[test]
fn the_cap_drops_the_oldest_and_reports_it_once() {
    let (mut camp, land) = wall(6);
    camp.rt.damage.settings.cap = 3;
    for x in 0..5 {
        assert!(camp.damage(&land, at(x), Cause::Explosion));
    }
    assert_eq!(cells(&camp), [at(2), at(3), at(4)]);
    assert_eq!(camp.take_drop_report(), Some(vec![(AT, 2)]));
    assert!(camp.damage(&land, at(5), Cause::Explosion));
    assert_eq!(camp.take_drop_report(), None, "one line until the book has room");
    assert!(camp.damage.full_warned);

    camp.clear_damage(None);
    assert_eq!(camp.take_drop_report(), None);
    assert!(!camp.damage.full_warned);
    for x in 0..4 {
        camp.damage(&land, at(x), Cause::Explosion);
    }
    assert_eq!(camp.take_drop_report(), Some(vec![(AT, 1)]));
}

#[test]
fn the_cap_takes_both_halves_or_none_and_a_lower_cap_trims_nothing() {
    let (mut camp, land) = built(&[
        ([0, 0, 0], DOOR, &[("half", "lower")], DOOR),
        ([0, 1, 0], DOOR, &[("half", "upper")], DOOR),
        ([2, 0, 0], PLANKS, &[], PLANKS),
        ([4, 0, 0], PLANKS, &[], PLANKS),
    ]);
    camp.rt.damage.settings.cap = 1;
    assert!(!camp.damage(&land, AT, Cause::Fire));
    assert!(camp.damage.ghosts().is_empty());
    camp.rt.damage.settings.cap = 3;
    assert!(camp.damage(&land, AT, Cause::Fire));
    assert!(camp.damage(&land, at(2), Cause::Fire));
    assert!(camp.damage(&land, at(4), Cause::Fire));
    assert_eq!(cells(&camp), [at(2), at(4)], "the oldest door went whole");

    camp.rt.damage.settings.cap = 1;
    assert!(!camp.damage(&land, AT, Cause::Fire), "two cells never fit one");
    let (mut camp, land) = wall(4);
    for x in 0..3 {
        camp.damage(&land, at(x), Cause::Fire);
    }
    camp.rt.damage.settings.cap = 1;
    assert!(camp.damage(&land, at(3), Cause::Fire));
    assert_eq!(cells(&camp), [at(1), at(2), at(3)]);
    camp.rt.damage.settings.cap = 0;
    camp.clear_damage(None);
    assert!(!camp.damage(&land, at(0), Cause::Fire));
}

#[test]
fn the_watch_catches_a_popped_torch_with_the_state_it_had() {
    let (mut camp, mut land) = built(&[([0, 0, 0], PLANKS, &[], PLANKS), ([1, 0, 0], TORCH, &[("facing", "east")], "minecraft:torch"), ([0, 0, 1], PLANKS, &[], PLANKS)]);
    assert!(camp.damage(&land, AT, Cause::Explosion));
    assert_eq!(camp.rt.damage.watching(), 1, "the plank beside it is not attached");
    land.remove(AT);
    camp.damage_tick(&land, 1);
    assert_eq!(cells(&camp), [AT]);
    land.remove(at(1));
    land.time = 20;
    camp.damage_tick(&land, 20);
    let torch = camp.damage.get(at(1)).unwrap();
    assert_eq!((torch.block.as_str(), torch.cause, &torch.props), (TORCH, Cause::Explosion, &props(&[("facing", "east")])));
    assert_eq!(camp.rt.damage.watching(), 0);
}

#[test]
fn the_watch_ends_after_forty_ticks_and_follows_a_falling_column() {
    let (mut camp, mut land) = built(&[([0, 0, 0], PLANKS, &[], PLANKS), ([1, 0, 0], TORCH, &[], "minecraft:torch")]);
    camp.damage(&land, AT, Cause::Mob);
    land.remove(AT);
    camp.damage_tick(&land, WATCH_TICKS);
    assert_eq!(camp.rt.damage.watching(), 0);
    land.remove(at(1));
    camp.damage_tick(&land, WATCH_TICKS + 1);
    assert_eq!(cells(&camp), [AT]);

    let (mut camp, mut land) = built(&[([0, 0, 0], PLANKS, &[], PLANKS), ([0, 1, 0], "minecraft:gravel", &[], "minecraft:gravel"), ([0, 2, 0], "minecraft:gravel", &[], "minecraft:gravel")]);
    camp.damage(&land, AT, Cause::Mob);
    assert_eq!(camp.rt.damage.watching(), 2);
    land.remove(AT);
    land.remove([0, 65, 0]);
    land.remove([0, 66, 0]);
    camp.damage_tick(&land, 4);
    assert_eq!(camp.damage.ghosts().len(), 3);
}

#[test]
fn a_filled_ghost_clears_on_the_pass() {
    let (mut camp, mut land) = built(&[([0, 0, 0], PLANKS, &[], PLANKS), ([2, 0, 0], "minecraft:stone_slab", &[("type", "double")], "minecraft:stone_slab"), ([4, 0, 0], TOWN_HALL, &[], TOWN_HALL)]);
    camp.hall = Some(at(4));
    for x in [0, 2, 4] {
        camp.damage(&land, at(x), Cause::Fire);
    }
    camp.hall = None;
    land.remove(AT);
    land.set(at(2), "minecraft:stone_slab", &[("type", "bottom")]);
    land.remove(at(4));
    camp.damage_tick(&land, 0);
    assert_eq!(camp.damage.ghosts().len(), 3);

    land.set(AT, PLANKS, &[]);
    land.set(at(4), TOWN_HALL, &[]);
    camp.damage_tick(&land, FILLED_EVERY - 1);
    assert_eq!(camp.damage.ghosts().len(), 3, "not due yet");
    camp.damage_tick(&land, FILLED_EVERY);
    assert_eq!(cells(&camp), [at(2)], "one slab does not fill a double");
    assert_eq!(camp.hall, Some(at(4)));

    land.set(at(2), "minecraft:stone_slab", &[("type", "double")]);
    land.unloaded.insert(at(2));
    camp.damage_tick(&land, 2 * FILLED_EVERY);
    assert_eq!(cells(&camp), [at(2)], "an unloaded cell is kept");
    land.unloaded.clear();
    camp.damage_tick(&land, 3 * FILLED_EVERY);
    assert!(camp.damage.ghosts().is_empty());
}

/// Two one-block buildings with a ghost each.
fn two_damaged() -> (Camp, Land) {
    let (mut camp, mut land) = wall(1);
    camp.orders.push(order(at(10), vec![part([0, 0, 0], PLANKS, PLANKS, None)], true, Kind::Build));
    land.set(at(10), PLANKS, &[]);
    camp.damage(&land, AT, Cause::Fire);
    camp.damage(&land, at(10), Cause::Fire);
    land.remove(AT);
    land.remove(at(10));
    (camp, land)
}

#[test]
fn clearing_takes_one_building_or_all() {
    let (mut camp, _) = two_damaged();
    camp.damage.paused = vec![AT, at(10)];
    assert_eq!(camp.clear_damage(Some(AT)), 1);
    assert_eq!(cells(&camp), [at(10)]);
    assert_eq!(camp.damage.paused, [at(10)]);
    assert!(!camp.damage.contains(AT));

    let (mut camp, _) = two_damaged();
    assert_eq!(camp.clear_damage(None), 2);
    assert!(camp.damage.ghosts().is_empty());
}

#[test]
fn a_remove_order_or_a_finished_order_clears_that_buildings_ghosts() {
    let (mut camp, land) = two_damaged();
    camp.orders.push(order(AT, vec![part([0, 0, 0], PLANKS, PLANKS, None)], false, Kind::Remove));
    camp.damage_tick(&land, 1);
    assert_eq!(cells(&camp), [at(10)]);

    camp.orders.push(order(at(10), vec![part([0, 0, 0], PLANKS, PLANKS, None)], false, Kind::Upgrade));
    let o = camp.orders.len() - 1;
    camp.complete(o, 2);
    assert!(camp.damage.ghosts().is_empty());
}

#[test]
fn the_book_saves_with_its_index_and_an_old_save_loads_empty() {
    let (mut camp, mut land) = two_damaged();
    land.set(AT, PLANKS, &[]);
    camp.damage.paused = vec![AT];
    camp.damage.full_warned = true;
    let saved = crate::core::camp::encode(&camp);
    let mut loaded = crate::core::camp::decode(&saved).unwrap();
    assert_eq!(loaded.damage.ghosts(), camp.damage.ghosts());
    assert_eq!((loaded.damage.full_warned, &loaded.damage.paused), (true, &vec![AT]));
    assert!(loaded.damage.contains(AT));
    assert!(!loaded.damage(&land, AT, Cause::Mob), "still one ghost per cell");

    let mut old: serde_json::Value = serde_json::from_str(&saved).unwrap();
    old.as_object_mut().unwrap().remove("damage");
    assert!(serde_json::from_value::<Camp>(old).unwrap().damage.is_empty());
}

#[test]
fn the_four_repair_rules_parse_and_have_their_bounds() {
    let mut r = Rules::default();
    assert_eq!((r.repair_ghosts, r.repair_auto, r.repair_delay_seconds, r.repair_ghost_cap), (true, true, 30, 1024));
    for key in ["repair_ghosts", "repair_auto"] {
        r.set(key, "off").unwrap();
        assert_eq!(r.get(key).as_deref(), Some("false"));
        assert!(r.set(key, "5").is_err());
    }
    for (key, max) in [("repair_delay_seconds", 600), ("repair_ghost_cap", 4096)] {
        r.set(key, "0").unwrap();
        r.set(key, &max.to_string()).unwrap();
        assert!(r.set(key, "-1").is_err());
        assert!(r.set(key, &(max + 1).to_string()).is_err());
        assert_eq!(r.get(key), Some(max.to_string()));
    }
    assert_eq!(Settings::of(&r), Settings { off: true, cap: 4096, auto: false, delay: 12000 });
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert_eq!(Settings::of(&old), Settings::default());
}

#[test]
fn only_placement_orientation_counts_as_turned() {
    let turned = |block: &str, was: &[(&str, &str)], now: &[(&str, &str)]| reoriented(block, &props(was), &props(now));
    assert!(turned("minecraft:oak_log", &[("axis", "y")], &[("axis", "x")]));
    for key in ["facing", "half", "hinge", "rotation", "face", "attachment", "hanging"] {
        assert!(turned("minecraft:oak_stairs", &[(key, "a")], &[(key, "b")]), "{key}");
    }
    assert!(turned("minecraft:oak_slab", &[("type", "bottom")], &[("type", "top")]));
    assert!(!turned("minecraft:chest", &[("type", "single")], &[("type", "left")]), "a neighbour joined it");
    for key in ["waterlogged", "open", "powered", "lit", "shape", "level", "age", "north", "occupied", "snowy"] {
        assert!(!turned("minecraft:oak_stairs", &[(key, "a")], &[(key, "b")]), "{key}");
    }
    assert!(!turned("minecraft:oak_fence_gate", &[("facing", "north")], &[("facing", "south")]), "opened from the other side");
    assert!(turned("minecraft:oak_fence_gate", &[("facing", "north")], &[("facing", "east")]));
}

#[test]
fn a_two_part_ghost_clears_only_when_both_halves_are_back() {
    let lower = AT;
    let upper = [AT[0], AT[1] + 1, AT[2]];
    let (mut camp, mut land) = built(&[([0, 0, 0], DOOR, &[("half", "lower")], DOOR)]);
    land.set(upper, DOOR, &[("half", "upper")]);
    assert!(camp.damage(&land, lower, Cause::Raider));

    // Only the lower half is gone while the upper half still waits for a neighbour update.
    land.remove(lower);
    camp.damage_tick(&land, 0);
    for pos in [lower, upper] {
        let g = camp.damage.get(pos).expect("door half ghost kept");
        assert_eq!(g.cause, Cause::Raider, "{pos:?}");
    }

    // Symmetrically, only the upper half gone must not clear either ghost.
    land.set(lower, DOOR, &[("half", "lower")]);
    land.remove(upper);
    camp.damage_tick(&land, FILLED_EVERY);
    for pos in [lower, upper] {
        let g = camp.damage.get(pos).expect("door half ghost kept");
        assert_eq!(g.cause, Cause::Raider, "{pos:?}");
    }

    // Once both halves stand again, the filled pass clears both.
    land.set(upper, DOOR, &[("half", "upper")]);
    camp.damage_tick(&land, 2 * FILLED_EVERY);
    assert!(camp.damage.ghosts().is_empty());
}

/// #600: a big bed is one thing to repair, whichever of its cells was broken.
#[test]
fn a_broken_cell_of_a_big_bed_records_the_origin_once() {
    let bed = "foundry_settlements:medium_animal_bed";
    let mut camp = Camp::new(1, "Test", AT);
    let cell = |pos, index| Seen { pos, block: bed.to_owned(), props: props(&[("facing", "north"), ("index", index)]), turned: false };
    // Facing north (its front), the bed grows south: cell 2 is one row behind the origin.
    assert!(camp.record_removed(AT, vec![cell([4, 64, 5], "2"), cell([4, 64, 4], "0")], 1));
    let ghosts = camp.damage.ghosts();
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0].pos, [4, 64, 4]);
    assert_eq!(prop(&ghosts[0].props, "index"), Some("0"));
}
