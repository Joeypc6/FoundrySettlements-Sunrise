//! REPAIR-RP2: the hooks' snapshot, queue and excuses, and the drain into the books.

use super::*;
use crate::core::camp::{BuildOrder, Workplace};
use crate::core::blueprint::{Blueprint, Part};
use crate::core::construction::Kind;
use crate::core::permissions::Rank;
use crate::core::{BlockView, ColonistId, Counts, Face, Reason, Vec3, Work};

const OWNER: u128 = 0xB055;
const O: Pos = [0, 64, 0];
const PLANKS: &str = "minecraft:oak_planks";
const STAIRS: &str = "minecraft:oak_stairs";
const SLAB: &str = "minecraft:oak_slab";
const DOOR: &str = "minecraft:oak_door";
const BED: &str = "minecraft:red_bed";
const AIR: &str = "minecraft:air";

fn props(list: &[(&str, &str)]) -> Props {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[derive(Default)]
struct Land {
    blocks: HashMap<Pos, (String, Props)>,
    time: u64,
}

impl Land {
    fn set(&mut self, p: Pos, block: &str, state: &[(&str, &str)]) {
        self.blocks.insert(p, (block.to_owned(), props(state)));
    }
    fn at(&self, p: Pos) -> (String, Props) {
        self.blocks.get(&p).cloned().unwrap_or_else(|| (AIR.to_owned(), Vec::new()))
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
        match self.at(p).0 {
            id if id == AIR => BlockView::Air,
            id => BlockView::Block { id, mature: false },
        }
    }
    fn full_state(&self, p: Pos) -> Option<(String, Props)> {
        Some(self.at(p))
    }
    fn restore_block(&mut self, p: Pos, block: &str, over: &[(String, String)]) -> bool {
        let (held, mut state) = self.at(p);
        if held != block {
            state = Vec::new();
        }
        for (k, v) in over {
            state.retain(|(key, _)| key != k);
            state.push((k.clone(), v.clone()));
        }
        if block == AIR {
            self.blocks.remove(&p);
        } else {
            self.blocks.insert(p, (block.to_owned(), state));
        }
        true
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

fn at(x: i32) -> Pos {
    [x, 64, 0]
}

/// A camp whose one finished building is a row of `block` along x, standing in `land`.
fn camp_of_row(land: &mut Land, block: &str, state: &[(&str, &str)], n: i32) -> Camp {
    let parts = (0..n).map(|x| Part { at: [x, 0, 0], block: block.to_owned(), item: block.to_owned(), facing: None, props: Vec::new() }).collect();
    for x in 0..n {
        land.set(at(x), block, state);
    }
    let mut camp = Camp::new(OWNER, "Test", O);
    camp.orders.push(BuildOrder {
        id: 1,
        blueprint: Blueprint { name: "test".into(), parts, style: None, graves: Vec::new(), volume: None },
        origin: O,
        rot: 0,
        staging: None,
        urgent: false,
        done: true,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Default::default(),
        kind: Kind::Build,
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    });
    camp
}

/// The hooks as the engine runs them over a mock level.
struct Rig {
    camps: Vec<Camp>,
    land: Land,
    pending: Pending,
    snap: Snapshot,
}

impl Rig {
    fn new(camp: Camp, land: Land) -> Rig {
        let camps = vec![camp];
        let snap = Snapshot::of(&camps);
        Rig { camps, land, pending: Pending::default(), snap }
    }

    fn row(block: &str, state: &[(&str, &str)], n: i32) -> Rig {
        let mut land = Land::default();
        let camp = camp_of_row(&mut land, block, state, n);
        Rig::new(camp, land)
    }

    fn write(&mut self, p: Pos, block: &str, state: &[(&str, &str)]) -> Verdict {
        let (old, old_props) = self.land.at(p);
        let new_props = state.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        if block == AIR {
            self.land.blocks.remove(&p);
        } else {
            self.land.set(p, block, state);
        }
        let change = Change { pos: p, old, old_props, new: block.to_owned(), new_props, gone: matches!(block, AIR | "minecraft:fire" | "minecraft:water") };
        on_change(&self.snap, &mut self.pending, change, self.land.time)
    }

    fn remove(&mut self, p: Pos) -> Verdict {
        self.write(p, AIR, &[])
    }

    fn tick(&mut self) -> bool {
        self.land.time += 1;
        let (notes, lost) = self.pending.take();
        let pending = &self.pending;
        let changed = apply(&mut self.camps, &mut self.land, notes, lost, &|p, t| pending.covers(p, t));
        self.pending.prune(self.land.time);
        self.snap = Snapshot::of(&self.camps);
        changed
    }

    fn ghosts(&self) -> Vec<Pos> {
        let mut at: Vec<Pos> = self.camps[0].damage.ghosts().iter().map(|g| g.pos).collect();
        at.sort_unstable();
        at
    }

    fn member_breaks(&mut self, p: Pos) -> Verdict {
        let t = self.land.time;
        self.pending.excuse(p, t, t + EXCUSE_TICKS);
        self.remove(p)
    }
}

#[test]
fn a_block_that_is_gone_is_damage_and_a_transformed_one_is_not() {
    let mut rig = Rig::row(PLANKS, &[], 4);
    assert_eq!(rig.write(at(0), "minecraft:stripped_oak_log", &[]), Verdict::Ignored);
    assert_eq!(rig.remove(at(1)), Verdict::Queued);
    assert_eq!(rig.write(at(2), "minecraft:fire", &[]), Verdict::Queued);
    assert_eq!(rig.write(at(3), "minecraft:water", &[]), Verdict::Queued);
    assert_eq!(rig.remove([0, 70, 0]), Verdict::Ignored, "not a footprint cell");
    assert!(rig.tick());
    assert_eq!(rig.ghosts(), vec![at(1), at(2), at(3)]);
    assert_eq!(rig.camps[0].damage.ghosts()[0].building, O);
}

#[test]
fn only_owner_officer_and_friend_are_the_colonys_own() {
    let mut camp = Camp::new(OWNER, "Test", O);
    camp.permissions.set_rank(2, Rank::Officer);
    camp.permissions.set_rank(3, Rank::Friend);
    camp.permissions.set_rank(4, Rank::Neutral);
    camp.permissions.set_rank(5, Rank::Hostile);
    let members: Vec<bool> = [OWNER, 2, 3, 4, 5, 6].iter().map(|p| camp.permissions.is_member(*p, OWNER)).collect();
    assert_eq!(members, vec![true, true, true, false, false, false]);
}

#[test]
fn an_excuse_spreads_to_attached_and_falling_blocks_only() {
    let mut rig = Rig::row(PLANKS, &[], 1);
    let (torch, gravel, gravel_beside, stone, upper) = ([1, 64, 0], [0, 65, 0], [-1, 64, 0], [0, 63, 0], [1, 65, 0]);
    for (p, block) in [(torch, "minecraft:wall_torch"), (gravel, "minecraft:gravel"), (gravel_beside, "minecraft:gravel"), (stone, "minecraft:stone"), (upper, DOOR)] {
        rig.land.set(p, block, &[]);
    }
    assert_eq!(rig.member_breaks(at(0)), Verdict::Excused);
    assert_eq!(rig.remove(torch), Verdict::Excused);
    assert_eq!(rig.remove(upper), Verdict::Excused, "the spread chains from the torch");
    assert_eq!(rig.remove(gravel), Verdict::Excused, "falls from above the dug cell");
    assert!(!rig.pending.covers(gravel_beside, 0));
    assert_eq!(rig.remove(gravel_beside), Verdict::Ignored, "weak solid beside is not excused");
    assert!(!rig.pending.covers(gravel_beside, 0));
    assert_eq!(rig.remove(stone), Verdict::Ignored, "solid below is not excused");
    assert!(!rig.pending.covers(stone, 0));
    rig.land.time = EXCUSE_TICKS + 1;
    assert_eq!(rig.write(at(0), PLANKS, &[]), Verdict::Ignored);
    assert_eq!(rig.remove(at(0)), Verdict::Queued, "the excuse runs out");
}

#[test]
fn a_sticky_piston_door_cycled_ten_times_leaves_no_ghost() {
    let mut rig = Rig::row(PLANKS, &[], 1);
    // The piston faces east at x=-2, its door block rests on the footprint cell at(0).
    let (base, head, door, pushed) = (at(-2), at(-1), at(0), at(1));
    let east = step("east").unwrap();
    for cycle in 0..10 {
        rig.land.time = cycle * 4;
        // Retract: the head's cell is pulled into, the door cell is emptied, then the base flips.
        on_piston(&rig.snap, &mut rig.pending, pushed, east, -1..=1, rig.land.time);
        rig.write(pushed, "minecraft:moving_piston", &[("facing", "east")]);
        rig.remove(door);
        on_piston(&rig.snap, &mut rig.pending, base, east, 0..=PISTON_REACH, rig.land.time);
        rig.tick();
        // Extend: the source empties before anything marks it; the base's flip comes last.
        rig.write(pushed, PLANKS, &[]);
        rig.write(door, PLANKS, &[]);
        rig.remove(door);
        on_piston(&rig.snap, &mut rig.pending, base, east, 0..=PISTON_REACH, rig.land.time);
        rig.write(head, "minecraft:piston_head", &[]);
        rig.tick();
        rig.remove(head);
        rig.write(door, PLANKS, &[]);
        rig.tick();
    }
    assert_eq!(rig.ghosts(), Vec::<Pos>::new());
    rig.land.time += 4;
    rig.remove(door);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![door], "the excuse was for the piston's own tick only");
}

#[test]
fn the_overflowed_queue_never_brings_back_what_a_member_removed() {
    let mut rig = Rig::row(PLANKS, &[], 5000);
    rig.camps[0].rt.damage.settings.cap = 8000;
    let wall = at(4999);
    rig.member_breaks(wall);
    rig.tick();
    rig.land.time += EXCUSE_TICKS + 1;
    // `/fill` over the whole building, the member's cell included (already air: no change is reported for it).
    for x in 0..4999 {
        rig.remove(at(x));
    }
    let lost = rig.pending.lost.values().sum::<usize>();
    assert_eq!(lost, 4999 - QUEUE_CAP, "the dropped count the log names");
    rig.tick();
    assert_eq!(rig.camps[0].damage.ghosts().len(), QUEUE_CAP);
    assert!(!rig.camps[0].damage.contains(wall));
    assert!(!rig.camps[0].damage.contains(at(4998)), "nothing is read back from the blueprint");
}

#[test]
fn an_overflow_sweep_fills_the_recorded_ghosts_whose_notes_were_lost() {
    let mut rig = Rig::row(STAIRS, &[("facing", "north")], 2);
    rig.remove(at(0));
    rig.tick();
    rig.land.set(at(0), STAIRS, &[("facing", "south")]);
    let lost = BTreeMap::from([(((OWNER, "Test".to_owned()), O), 3)]);
    assert!(apply(&mut rig.camps, &mut rig.land, Vec::new(), lost, &|_, _| false));
    assert_eq!(rig.ghosts(), Vec::<Pos>::new());
    assert_eq!(rig.land.at(at(0)).1, props(&[("facing", "north")]));
}

#[test]
fn filling_a_ghost_restores_the_recorded_orientation() {
    let mut rig = Rig::row(STAIRS, &[("facing", "north"), ("half", "top"), ("waterlogged", "true")], 1);
    rig.remove(at(0));
    rig.tick();
    assert_eq!(rig.write(at(0), STAIRS, &[("facing", "east"), ("half", "bottom"), ("waterlogged", "false")]), Verdict::Filled);
    rig.tick();
    assert!(rig.ghosts().is_empty());
    let mut state = rig.land.at(at(0)).1;
    state.sort();
    assert_eq!(state, props(&[("facing", "north"), ("half", "top"), ("waterlogged", "false")]), "water is never restored");
}

#[test]
fn a_double_slab_ghost_takes_two_slabs() {
    let mut rig = Rig::row(SLAB, &[("type", "double")], 1);
    rig.remove(at(0));
    rig.tick();
    assert_eq!(rig.write(at(0), SLAB, &[("type", "bottom")]), Verdict::Filled);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(0)], "one slab does not fill it");
    assert_eq!(rig.land.at(at(0)).1, props(&[("type", "bottom")]), "and is not doubled");
    rig.write(at(0), SLAB, &[("type", "double")]);
    rig.tick();
    assert!(rig.ghosts().is_empty());
    assert_eq!(rig.land.at(at(0)).1, props(&[("type", "double")]));
}

#[test]
fn grass_on_a_dirt_ghost_stays_grass() {
    let mut rig = Rig::row("minecraft:dirt", &[], 1);
    rig.remove(at(0));
    rig.tick();
    rig.write(at(0), "minecraft:grass_block", &[]);
    rig.tick();
    assert!(rig.ghosts().is_empty());
    assert_eq!(rig.land.at(at(0)).0, "minecraft:grass_block");
}

#[test]
fn a_bed_laid_another_way_ends_where_the_recorded_one_lay() {
    let mut land = Land::default();
    let mut camp = camp_of_row(&mut land, BED, &[], 1);
    camp.orders[0].blueprint.parts[0].facing = Some(3);
    let (foot, head, stray) = (at(0), at(1), [0, 64, 1]);
    land.set(foot, BED, &[("facing", "east"), ("part", "foot")]);
    land.set(head, BED, &[("facing", "east"), ("part", "head")]);
    let mut rig = Rig::new(camp, land);
    rig.remove(foot);
    rig.remove(head);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![foot, head]);
    rig.land.set(stray, BED, &[("facing", "south"), ("part", "head")]);
    rig.write(foot, BED, &[("facing", "south"), ("part", "foot")]);
    rig.tick();
    assert!(rig.ghosts().is_empty());
    let mut laid = rig.land.at(foot).1;
    laid.sort();
    assert_eq!(laid, props(&[("facing", "east"), ("part", "foot")]));
    assert_eq!(rig.land.at(head).0, BED);
    assert_eq!(rig.land.at(stray).0, AIR);
}

#[test]
fn a_members_other_block_on_a_ghost_is_a_redesign_a_strangers_is_not() {
    let mut rig = Rig::row(PLANKS, &[], 2);
    rig.remove(at(0));
    rig.remove(at(1));
    rig.tick();
    rig.write(at(0), "minecraft:stone", &[]);
    rig.write(at(1), "minecraft:stone", &[]);
    let site = rig.snap.ghosts[&at(0)].0;
    let note = rig.snap.note(site, at(0), rig.land.time, What::Placed);
    rig.pending.push(note);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(1)], "only the noted (member's) cell is cleared");
}

#[test]
fn a_town_hall_ghost_refills_without_a_new_colony() {
    let mut land = Land::default();
    let mut camp = Camp::new(OWNER, "Test", O);
    camp.hall = Some(at(5));
    camp.permissions.set_rank(2, Rank::Officer);
    land.set(at(5), damage::TOWN_HALL, &[("facing", "north")]);
    let mut rig = Rig::new(camp, land);
    rig.remove(at(5));
    // A stranger's break has already left the colony without its hall when the note is drained.
    rig.camps[0].hall = None;
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(5)]);
    assert_eq!(restore_hall(&mut rig.camps, 9, at(5)), None, "not a member");
    assert_eq!(restore_hall(&mut rig.camps, 2, at(4)), None, "not the ghost's cell");
    assert_eq!(restore_hall(&mut rig.camps, 2, at(5)).as_deref(), Some("Test"));
    assert_eq!((rig.camps.len(), rig.camps[0].hall), (1, Some(at(5))));
    rig.camps[0].hall = None;
    rig.write(at(5), damage::TOWN_HALL, &[("facing", "south")]);
    assert!(rig.tick());
    assert_eq!(rig.camps[0].hall, Some(at(5)), "a filled hall ghost is the hall again");
    assert_eq!(rig.land.at(at(5)).1, props(&[("facing", "north")]));
}

#[test]
fn a_hut_block_on_its_own_ghost_orders_nothing() {
    let hut = "foundry_settlements:hut_farmer";
    let mut rig = Rig::row(hut, &[], 1);
    assert!(!refills(&rig.camps, at(0), hut), "no ghost yet: a new hut orders");
    rig.remove(at(0));
    rig.tick();
    assert!(refills(&rig.camps, at(0), hut));
    assert!(!refills(&rig.camps, at(0), "foundry_settlements:hut_builder"));
    assert_eq!(rig.camps[0].orders.len(), 1);
}

#[test]
fn clear_right_after_a_removal_leaves_nothing() {
    let mut rig = Rig::row(PLANKS, &[], 2);
    rig.remove(at(0));
    rig.tick();
    assert_eq!(rig.camps[0].building_at(at(1)), Some(O));
    assert_eq!(rig.camps[0].building_at([0, 90, 0]), None);
    // The command drains first, so an edit of the same tick is in the book it clears.
    rig.remove(at(1));
    rig.tick();
    assert_eq!(rig.camps[0].clear_damage(Some(O)), 2);
    rig.tick();
    assert!(rig.ghosts().is_empty());
}

#[test]
fn the_clear_button_takes_two_clicks_and_manage_huts() {
    use crate::core::permissions::Action;
    use crate::core::screens::{Click, Screen, apply as click, click_needs};
    let mut rig = Rig::row(PLANKS, &[], 1);
    rig.camps[0].workplaces.push(Workplace { id: 7, work: Work::Farm, tier: 1, origin: O, rot: 0, station: O, upgrading: None, style: None, building: String::new() });
    rig.remove(at(0));
    rig.tick();
    let clear = Click::DamageClear { building: O };
    assert_eq!(click_needs(&clear), Some(Action::ManageHuts));
    let camp = &mut rig.camps[0];
    camp.rt.last_tick = Some(100);
    click(camp, Screen::HutTab(7, 2), &clear, false);
    assert_eq!((camp.damage.ghosts().len(), camp.clear_armed(O)), (1, true));
    camp.rt.last_tick = Some(100 + crate::core::work_orders_ui::CONFIRM_TICKS + 1);
    click(camp, Screen::HutTab(7, 2), &clear, false);
    assert_eq!(camp.damage.ghosts().len(), 1, "the arm ran out: this press arms again");
    click(camp, Screen::HutTab(7, 2), &clear, false);
    assert!(camp.damage.ghosts().is_empty());
}

#[test]
fn the_excuse_list_stays_bounded() {
    let mut pending = Pending::default();
    for x in 0..(EXCUSE_CAP as i32 + 50) {
        pending.excuse([x, 0, 0], 0, 40);
    }
    assert_eq!(pending.excused.len(), EXCUSE_CAP);
}

const LOG: &str = "minecraft:oak_log";
const UPRIGHT: &[(&str, &str)] = &[("axis", "y")];
const SIDEWAYS: &[(&str, &str)] = &[("axis", "x")];

#[test]
fn a_block_turned_in_place_is_damage_until_it_stands_right_again() {
    let mut rig = Rig::row(LOG, UPRIGHT, 2);
    assert_eq!(rig.write(at(0), LOG, SIDEWAYS), Verdict::Queued);
    rig.tick();
    let g = rig.camps[0].damage.ghosts()[0].clone();
    assert!(g.turned && g.props == vec![("axis".to_owned(), "y".to_owned())], "{g:?}");
    assert_eq!(rig.write(at(0), LOG, &[("axis", "z")]), Verdict::Filled);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(0)], "still the wrong way");
    rig.write(at(0), LOG, UPRIGHT);
    rig.tick();
    assert!(rig.ghosts().is_empty());
}

#[test]
fn a_turned_block_taken_out_and_put_back_any_way_ends_upright() {
    let mut rig = Rig::row(LOG, UPRIGHT, 1);
    rig.write(at(0), LOG, SIDEWAYS);
    rig.tick();
    assert_eq!(rig.member_breaks(at(0)), Verdict::Excused);
    rig.tick();
    assert_eq!(rig.write(at(0), LOG, SIDEWAYS), Verdict::Filled);
    rig.tick();
    assert!(rig.ghosts().is_empty());
    assert_eq!(rig.land.at(at(0)).1, vec![("axis".to_owned(), "y".to_owned())]);
}

#[test]
fn use_and_a_members_placement_turn_nothing_into_damage() {
    let mut rig = Rig::row("minecraft:oak_trapdoor", &[("open", "false")], 1);
    assert_eq!(rig.write(at(0), "minecraft:oak_trapdoor", &[("open", "true")]), Verdict::Ignored);

    let mut rig = Rig::row(LOG, UPRIGHT, 1);
    rig.write(at(0), LOG, SIDEWAYS);
    let t = rig.land.time;
    rig.pending.excuse(at(0), t, t);
    rig.tick();
    assert!(rig.ghosts().is_empty(), "the mark may come after the write");
}

#[test]
fn player_fill_orientation_restore_leaves_no_turned_ghost() {
    let mut rig = Rig::row(LOG, UPRIGHT, 1);
    assert_eq!(rig.remove(at(0)), Verdict::Queued);
    rig.tick();
    assert_eq!(rig.write(at(0), LOG, SIDEWAYS), Verdict::Filled);
    rig.tick();
    assert!(rig.ghosts().is_empty());
    assert_eq!(rig.land.at(at(0)).1, props(UPRIGHT));
    // Replays the deferred block_changed emitted by restore_block (axis=x -> axis=y).
    rig.land.set(at(0), LOG, SIDEWAYS);
    let t = rig.land.time;
    rig.pending.intend(at(0), LOG.into(), props(UPRIGHT), t + INTENT_TICKS);
    assert_eq!(rig.write(at(0), LOG, UPRIGHT), Verdict::OwnWrite);
    rig.tick();
    assert!(rig.ghosts().is_empty(), "restoring axis after a player fill must not leave a turned ghost");
}

#[test]
fn builder_repair_and_placement_writes_leave_no_turned_ghost() {
    // Repair (Action::Turn -> refill -> restore_block) on a turned ghost.
    let mut rig = Rig::row(LOG, UPRIGHT, 1);
    assert_eq!(rig.write(at(0), LOG, SIDEWAYS), Verdict::Queued);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(0)]);
    let t = rig.land.time;
    rig.pending.intend(at(0), LOG.into(), props(UPRIGHT), t + INTENT_TICKS);
    assert!(rig.camps[0].refill(&mut rig.land, at(0), true));
    rig.tick();
    assert!(rig.ghosts().is_empty());
    rig.land.set(at(0), LOG, SIDEWAYS);
    assert_eq!(rig.write(at(0), LOG, UPRIGHT), Verdict::OwnWrite);
    rig.tick();
    assert!(rig.ghosts().is_empty(), "a builder repair turning a log back must not re-queue a turned ghost");

    // Builder placement / property write on a standing cell.
    let mut rig = Rig::row(LOG, SIDEWAYS, 1);
    let t = rig.land.time;
    rig.pending.intend(at(0), LOG.into(), props(UPRIGHT), t + INTENT_TICKS);
    assert_eq!(rig.write(at(0), LOG, UPRIGHT), Verdict::OwnWrite);
    rig.tick();
    assert!(rig.ghosts().is_empty(), "a builder property write must not queue a turned ghost");

    // Synchronous orientation write while state is held.
    let _guard = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut snap = Snapshot { camps: vec![(OWNER, "Test".into())], ..Snapshot::default() };
    snap.cells.insert(at(0), Site { camp: 0, building: O });
    let change = Change { pos: at(0), old: LOG.into(), old_props: props(SIDEWAYS), new: LOG.into(), new_props: props(UPRIGHT), gone: false };
    let verdict = state::with_state(|_| heard(&snap, change));
    assert_eq!(verdict, Verdict::OwnWrite);
}

#[test]
fn a_stranger_turning_a_log_still_creates_a_turned_ghost() {
    let mut rig = Rig::row(LOG, UPRIGHT, 1);
    let t = rig.land.time;
    rig.pending.intend(at(0), LOG.into(), props(UPRIGHT), t + INTENT_TICKS);
    assert_eq!(rig.write(at(0), LOG, SIDEWAYS), Verdict::Queued);
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(0)]);
    assert!(rig.camps[0].damage.ghosts()[0].turned);

    let mut rig = Rig::row(LOG, UPRIGHT, 1);
    assert_eq!(rig.write(at(0), LOG, SIDEWAYS), Verdict::Queued, "no write of ours: a plain rotation");
    rig.tick();
    assert_eq!(rig.ghosts(), vec![at(0)]);
    assert!(rig.camps[0].damage.ghosts()[0].turned);
}

#[test]
fn the_intent_list_stays_bounded_and_prunes() {
    let mut pending = Pending::default();
    for x in 0..(EXCUSE_CAP as i32 + 50) {
        pending.intend([x, 0, 0], LOG.into(), props(UPRIGHT), INTENT_TICKS);
    }
    assert_eq!(pending.intended.len(), EXCUSE_CAP);
    pending.prune(INTENT_TICKS + 1);
    assert!(pending.intended.is_empty());
}

#[test]
fn player_breaking_a_building_block_leaves_a_player_ghost_while_crew_is_excused() {
    let mut rig = Rig::row(PLANKS, &[], 2);
    let t = rig.land.time;
    // Real player break is not excused and tags the ghost with Cause::Player.
    rig.pending.player_broke(at(0), t + EXCUSE_TICKS);
    assert_eq!(rig.remove(at(0)), Verdict::Queued);
    // Colony crew (FAKE_UUID) break is excused and leaves no ghost.
    rig.pending.excuse(at(1), t, t + EXCUSE_TICKS);
    assert_eq!(rig.remove(at(1)), Verdict::Excused);
    assert!(rig.tick());
    assert_eq!(rig.ghosts(), vec![at(0)]);
    assert_eq!(rig.camps[0].damage.ghosts()[0].cause, Cause::Player);

    // Accepting the change removes the part from the blueprint and changes the snapshot stamp.
    let before = stamp(&rig.camps);
    rig.camps[0].forget_damage(Some(O));
    assert_ne!(stamp(&rig.camps), before);
    let next = Snapshot::of(&rig.camps);
    assert!(!next.cells.contains_key(&at(0)), "accepted cell is no longer in the footprint snapshot");
}

#[test]
fn broken_by_only_excuses_fake_uuid_not_players() {
    let _guard = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset();
    set_now(10);
    broken_by(OWNER, at(0));
    broken_by(FAKE_UUID, at(1));
    hooked(|p| {
        assert!(!p.covers(at(0), 10), "owner break must not be excused");
        assert!(p.was_player_break(at(0), PLANKS, 10));
        assert!(p.covers(at(1), 10), "crew break must be excused");
    });
    reset();
}
