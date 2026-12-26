//! The prison at work (RC1) against a small mock world: a downed raider is carried to a free cot,
//! prisoners wear the uniform and do no work, the warden talks, feeds and carries out the orders,
//! and a prison break opens the doors.

use super::blueprint::Blueprint;
use super::camp::*;
use super::jail::Duty;
use super::prison::{self, Kind, Order};
use super::prison_break;
use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};

const PRISON1: &str = include_str!("../../data/foundry_settlements/foundry_blueprints/medievaloak/prison1.json");
const ORIGIN: Pos = [20, 64, 20];
const STOCK: Pos = [10, 64, 10];

#[derive(Default)]
struct M {
    time: u64,
    pos: HashMap<ColonistId, Vec3>,
    target: HashMap<ColonistId, Pos>,
    containers: HashMap<Pos, Counts>,
    hive: Option<Pos>,
    cargo: HashMap<ColonistId, Counts>,
    equipment: HashMap<ColonistId, BTreeMap<Slot, String>>,
    creatures: Vec<Creature>,
    downed: HashSet<u64>,
    /// Prisoners put in cells: name and cot.
    jailed: Vec<(String, Pos)>,
    undressed: Vec<ColonistId>,
    executed: Vec<ColonistId>,
    dismissed: Vec<ColonistId>,
    doors: Vec<(Pos, bool)>,
    meals: u32,
    /// `World::jail` refuses while set; `World::capture` refuses while `capture_refuse` is.
    jail_refuse: bool,
    capture_refuse: bool,
    /// The light every position reads (None: the world does not report light).
    light: Option<u8>,
    /// Guests that turned on a colonist: guest uuid and victim.
    attacks: Vec<(u128, ColonistId)>,
    strikes: Vec<(ColonistId, ColonistId, f32)>,
    /// The cells whose iron doors block walkers while shut (empty: nothing blocks, as in most tests).
    shut_cells: Vec<super::jail::WorldCell>,
    /// Doors (lower halves) that are open now.
    open_doors: HashSet<Pos>,
}

fn add(c: &mut Counts, item: &str, n: u32) {
    *c.entry(item.to_owned()).or_default() += n;
}

impl World for M {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn light_level(&self, _p: Pos) -> Option<u8> {
        self.light
    }
    fn strike(&mut self, c: ColonistId, victim: ColonistId, damage: f32) -> bool {
        self.strikes.push((c, victim, damage));
        true
    }
    fn guest_attack(&mut self, uuid: u128, victim: ColonistId, _damage: f32) -> bool {
        self.attacks.push((uuid, victim));
        true
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.pos.get(&c).copied()
    }
    fn walk_to(&mut self, c: ColonistId, target: Pos, _speed: f64) {
        self.target.insert(c, target);
    }
    fn stop(&mut self, c: ColonistId) {
        self.target.remove(&c);
    }
    fn block(&self, p: Pos) -> BlockView {
        if self.hive == Some(p) { return BlockView::Block { id: super::infest::HIVE_BLOCK.into(), mature: false }; }
        if p[1] < 64 { BlockView::Block { id: "minecraft:dirt".into(), mature: false } } else { BlockView::Air }
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.containers.get(&p).cloned()
    }
    fn cargo(&self, c: ColonistId) -> Counts {
        self.cargo.get(&c).cloned().unwrap_or_default()
    }
    fn take(&mut self, c: ColonistId, from: Pos, _f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        let cont = self.containers.get_mut(&from).ok_or(Reason::NoStation)?;
        let have = cont.get(item).copied().unwrap_or(0);
        let got = have.min(n);
        if got == have {
            cont.remove(item);
        } else {
            cont.insert(item.to_owned(), have - got);
        }
        add(self.cargo.entry(c).or_default(), item, got);
        Ok(got)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::Refused("not now".into()))
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::Refused("not now".into()))
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Err(Reason::Refused("not now".into()))
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(1)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn equipment(&self, c: ColonistId) -> BTreeMap<Slot, String> {
        self.equipment.get(&c).cloned().unwrap_or_default()
    }
    fn equip(&mut self, c: ColonistId, slot: Slot, item: Option<&str>) -> Result<(), Reason> {
        let e = self.equipment.entry(c).or_default();
        match item {
            Some(i) => {
                e.insert(slot, i.to_owned());
            }
            None => {
                e.remove(&slot);
            }
        }
        Ok(())
    }
    fn creatures(&self, _around: Pos, _radius: i32) -> Vec<Creature> {
        self.creatures.clone()
    }
    fn consume(&mut self, c: ColonistId, item: &str) -> Result<(), Reason> {
        let cargo = self.cargo.entry(c).or_default();
        match cargo.get_mut(item) {
            Some(n) if *n > 0 => {
                *n -= 1;
                self.meals += 1;
                Ok(())
            }
            _ => Err(Reason::NoFood),
        }
    }
    fn downed(&self, handle: u64) -> bool {
        self.downed.contains(&handle)
    }
    fn capture(&mut self, _c: ColonistId, handle: u64) -> Result<(), Reason> {
        if self.capture_refuse {
            return Err(Reason::Refused("not now".into()));
        }
        let before = self.creatures.len();
        self.creatures.retain(|c| c.handle != handle);
        if self.creatures.len() < before { Ok(()) } else { Err(Reason::Refused("gone".into())) }
    }
    fn jail(&mut self, name: &str, cot: Pos) -> Result<u128, Reason> {
        if self.jail_refuse {
            return Err(Reason::Refused("not now".into()));
        }
        self.jailed.push((name.to_owned(), cot));
        Ok(9_000 + self.jailed.len() as u128)
    }
    fn undress(&mut self, c: ColonistId) {
        self.undressed.push(c);
    }
    fn execute(&mut self, c: ColonistId) {
        self.executed.push(c);
    }
    fn dismiss(&mut self, c: ColonistId) {
        self.dismissed.push(c);
    }
    fn property(&self, p: Pos, key: &str) -> Option<String> {
        (key == "open").then(|| self.open_doors.contains(&p).to_string())
    }
    fn place_colonist(&mut self, c: ColonistId, at: Vec3) {
        self.pos.insert(c, at);
        self.target.remove(&c);
    }
    fn set_door(&mut self, pos: Pos, open: bool) {
        self.doors.push((pos, open));
        if open {
            self.open_doors.insert(pos);
        } else {
            self.open_doors.remove(&pos);
        }
    }
}

impl M {
    fn advance(&mut self) {
        self.time += 1;
        for (c, t) in self.target.clone() {
            let Some(p) = self.pos.get_mut(&c) else { continue };
            let goal = [t[0] as f64 + 0.5, t[1] as f64, t[2] as f64 + 0.5];
            let mut next = *p;
            for k in 0..3 {
                next[k] += (goal[k] - p[k]).clamp(-1.0, 1.0);
            }
            // A shut iron door stops anyone crossing it (a colonist cannot open one).
            // The cell the walker is heading into: the one whose cot is nearest the goal.
            let target_cell = self.shut_cells.iter().min_by(|a, b| {
                let d = |c: &super::jail::WorldCell| (f64::from(c.cot[0]) + 0.5 - goal[0]).powi(2) + (f64::from(c.cot[2]) + 0.5 - goal[2]).powi(2);
                d(a).total_cmp(&d(b))
            });
            let blocked = target_cell.is_some_and(|cell| {
                let door = cell.door.expect("a cell with a door");
                super::jail::door_side(goal, cell).unwrap_or(0.0) > 0.3
                    && !self.open_doors.contains(&door)
                    && (super::jail::door_side(*p, cell).unwrap_or(0.0) > 0.0) != (super::jail::door_side(next, cell).unwrap_or(0.0) > 0.0)
            });
            if !blocked {
                *p = next;
            }
        }
    }
}

fn pillager(handle: u64, at: Vec3) -> Creature {
    Creature { handle, kind: "minecraft:pillager".into(), pos: at, hostile: true, can_breed: false, woolly: false, ..Default::default() }
}

/// A camp of `n` colonists (the first hired as warden when `warden`) with a finished prison.
fn jail_camp(n: usize, warden: bool, m: &mut M) -> Camp {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    for k in 0..n {
        let id = camp.recruit(100 + k as u128, &format!("C{k}"), 0).unwrap();
        m.pos.insert(id, [18.0 + k as f64, 64.0, 18.0]);
    }
    for c in &mut camp.colonists {
        c.plain_story();
        c.traits.clear();
        // Nobody picks up other work: only the prison is under test.
        c.priorities = Priorities([0; WORKS]);
    }
    if warden {
        camp.colonists[0].hired = Some(Work::Warden);
    }
    let bp = Blueprint::from_import("warden_hut_1", "medievaloak", PRISON1).unwrap();
    let id = camp.add_order(bp, ORIGIN, 0, None).unwrap();
    camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
    let station = camp.orders[0].at([0, 0, 0]);
    camp.workplaces.push(Workplace { id: 50, work: Work::Warden, tier: 1, origin: ORIGIN, rot: 0, station, upgrading: None, style: None, building: String::new() });
    m.containers.insert(STOCK, Counts::new());
    camp.add_zone(ZoneKind::Stockpile, [9, 64, 9], [11, 64, 11]).unwrap();
    camp
}

/// Ticks the camp, giving each new prisoner an entity position at its cot.
fn go(camp: &mut Camp, m: &mut M, ticks: u64, mut until: impl FnMut(&Camp, &M) -> bool) -> bool {
    for _ in 0..ticks {
        camp.tick(m);
        for c in &camp.colonists {
            if let (Some(p), None) = (c.prisoner.as_ref(), m.pos.get(&c.id)) {
                m.pos.insert(c.id, [p.cot[0] as f64 + 0.5, p.cot[1] as f64, p.cot[2] as f64 + 0.5]);
            }
        }
        if until(camp, m) {
            return true;
        }
        m.advance();
    }
    false
}

/// Locks a prisoner of `kind` straight into the first free cell.
fn lock(camp: &mut Camp, m: &mut M, kind: Kind) -> ColonistId {
    let cells = camp.jail_cells();
    let cot = camp.free_cot(&cells).expect("a free cot");
    let id = camp.add_prisoner(500 + camp.colonists.len() as u128, &format!("P{}", camp.colonists.len()), kind, cot, 0);
    m.pos.insert(id, [cot[0] as f64 + 0.5, cot[1] as f64, cot[2] as f64 + 0.5]);
    id
}

/// The game's cells: every iron door is shut, and the colonists stand outside, in front of the first door.
fn shut_cell_doors(camp: &Camp, m: &mut M) {
    m.shut_cells = camp.jail_cells();
    let cell = m.shut_cells[0].clone();
    let d = cell.door.expect("door");
    // Two blocks in front of the door, on the side away from the cot.
    let (vx, vz) = ((cell.cot[0] - d[0]).signum() as f64, (cell.cot[2] - d[2]).signum() as f64);
    for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
        m.pos.insert(c.id, [d[0] as f64 + 0.5 - vx * 2.0, d[1] as f64, d[2] as f64 + 0.5 - vz * 2.0]);
    }
}

fn pr_mut(camp: &mut Camp, id: ColonistId) -> &mut prison::Prisoner {
    let i = camp.index(id).unwrap();
    camp.colonists[i].prisoner.as_mut().unwrap()
}

fn prisoner(camp: &Camp, id: ColonistId) -> prison::Prisoner {
    camp.colonists[camp.index(id).unwrap()].prisoner.clone().unwrap()
}

#[test]
fn a_finished_prison_has_world_cells() {
    let mut m = M::default();
    let camp = jail_camp(1, true, &mut m);
    let cells = camp.jail_cells();
    assert_eq!(cells.len(), 2, "level 1 has two cells");
    assert!(cells.iter().all(|c| c.trough.is_some() && c.door.is_some()));
    assert!(cells.iter().all(|c| c.cot[0] >= ORIGIN[0] - 20 && c.cot[0] <= ORIGIN[0] + 20));
    assert_eq!(camp.free_cot(&cells), Some(cells[0].cot));
}

#[test]
fn a_colonist_carries_a_downed_raider_to_a_free_cot() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    // A downed pillager near the camp, and one colonist beside it.
    m.creatures.push(pillager(77, [14.5, 64.0, 14.5]));
    m.downed.insert(77);
    let locked = go(&mut camp, &mut m, 3_000, |c, _| c.colonists.iter().any(|x| x.prisoner.is_some()));
    assert!(locked, "no prisoner after 3000 ticks");
    assert!(m.creatures.is_empty(), "the raider was picked up");
    assert_eq!(m.jailed.len(), 1);
    let cells = camp.jail_cells();
    assert!(cells.iter().any(|c| c.cot == m.jailed[0].1), "locked in a cell's cot");
    let p = camp.colonists.iter().find(|c| c.prisoner.is_some()).unwrap();
    assert!(p.name.starts_with("Pillager"), "{}", p.name);
    assert_eq!(p.prisoner.as_ref().unwrap().kind, Kind::Pillager);
    assert_eq!(p.prisoner.as_ref().unwrap().order, Order::ReduceResistance);
    // The carrier is back to normal; nobody is on a duty.
    assert!(camp.colonists.iter().all(|c| c.duty.is_none()));
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("locked in a cell")));
}

#[test]
fn a_raider_that_is_not_downed_is_not_taken_and_a_full_prison_takes_nobody() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    m.creatures.push(pillager(1, [14.5, 64.0, 14.5]));
    go(&mut camp, &mut m, 600, |_, _| false);
    assert!(camp.colonists.iter().all(|c| c.prisoner.is_none() && c.duty.is_none()), "healthy raiders are fought, not carried");
    // Both cells full: a downed raider is left alone.
    m.downed.insert(1);
    lock(&mut camp, &mut m, Kind::Raider);
    lock(&mut camp, &mut m, Kind::Raider);
    go(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(camp.prisoners().len(), 2);
    assert_eq!(m.creatures.len(), 1, "no free cot: not picked up");
    // Only entities of the raider kinds count.
    assert!(Kind::of_entity("minecraft:zombie").is_none() && Kind::of_entity("minecraft:vindicator") == Some(Kind::Raider));
}

#[test]
fn spared_raiders_are_not_attacked_by_colonists() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    camp.colonists[1].priorities.0[Work::Guard.index()] = 1;
    m.creatures.push(pillager(5, [22.5, 64.0, 22.5]));
    m.downed.insert(5);
    go(&mut camp, &mut m, 60, |c, _| !c.rt.jail.spared.is_empty());
    assert!(camp.rt.jail.spared.contains(&5));
    let fighting = camp.colonists.iter().any(|c| c.task.as_ref().is_some_and(|t| matches!(t.kind, TaskKind::Job(JobKey::Defend { .. }))));
    assert!(!fighting, "a downed raider that is being fetched is not finished off");
}

use super::jobs::JobKey;

#[test]
fn prisoners_do_no_work_and_stay_in_their_cell() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    // Everyone could work, a stockpile with a job to do.
    for c in &mut camp.colonists {
        c.priorities = Priorities::starting();
    }
    camp.add_zone(ZoneKind::Farm, [30, 64, 30], [33, 64, 33]).unwrap();
    go(&mut camp, &mut m, 400, |_, _| false);
    let i = camp.index(id).unwrap();
    assert!(camp.colonists[i].task.is_none(), "a prisoner takes no job");
    let cot = prisoner(&camp, id).cot;
    // Pulled away from its cot (wandered), it is steered back.
    m.pos.insert(id, [cot[0] as f64 + 12.5, cot[1] as f64, cot[2] as f64 + 0.5]);
    go(&mut camp, &mut m, 30, |_, m| m.target.get(&id) == Some(&cot));
    assert_eq!(m.target.get(&id), Some(&cot));
    // The prisoner is not counted against the camp's size.
    assert_eq!(camp.colonists.iter().filter(|c| c.prisoner.is_none()).count(), 2);
    assert!(camp.recruit(1, "New", 0).is_some());
}

#[test]
fn the_warden_talks_resistance_down_every_three_thousand_ticks() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    // As in the game: the cell's iron door is shut and the warden stands outside it.
    shut_cell_doors(&camp, &mut m);
    let start = prisoner(&camp, id).resistance;
    assert!((5.0..=8.0).contains(&start));
    // Not before the first three hours.
    go(&mut camp, &mut m, 2_500, |_, _| false);
    assert_eq!(prisoner(&camp, id).resistance, start);
    camp.colonists[0].fading.rested.insert(Work::Warden, 3);
    let talked = go(&mut camp, &mut m, 1_500, |c, _| c.colonists.iter().any(|x| x.prisoner.as_ref().is_some_and(|p| p.resistance < start)));
    assert!(talked, "the warden never talked (stuck outside the shut iron door)");
    assert!(!camp.colonists[0].fading.rested.contains_key(&Work::Warden), "a talk is practice");
    let after = prisoner(&camp, id).resistance;
    assert!(after < start && after >= start - 2.0, "{start} -> {after}");
    assert!(camp.colonists[0].xp.0[Work::Warden.index()] > 0, "the warden learns from it");
}

#[test]
fn the_warden_is_never_shut_in_a_cell_and_the_door_shuts_behind() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    shut_cell_doors(&camp, &mut m);
    let start = prisoner(&camp, id).resistance;
    // Past the first talk, and long enough for the warden to walk back out.
    let cell = m.shut_cells.iter().find(|c| c.cot == prisoner(&camp, id).cot).unwrap().clone();
    let warden = camp.colonists[0].id;
    let door = cell.door.unwrap();
    for _ in 0..3_400 {
        go(&mut camp, &mut m, 1, |_, _| false);
        // The iron door is never shut with the warden inside.
        if super::jail::door_side(m.pos[&warden], &cell).unwrap() > 0.3 {
            assert!(m.open_doors.contains(&door), "the door shut on the warden");
        }
    }
    assert!(prisoner(&camp, id).resistance < start, "the talk happened");
    assert!(camp.colonists[0].duty.is_none(), "the round is over");
    assert!(super::jail::door_side(m.pos[&warden], &cell).unwrap() < 0.0, "the warden is back outside the cell");
    assert!(m.open_doors.is_empty(), "the door was shut again: {:?}", m.doors);
    assert!(m.doors.iter().any(|(_, open)| *open), "the warden's round opened it");
}

#[test]
fn the_warden_feeds_a_prisoner_behind_a_shut_iron_door() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    shut_cell_doors(&camp, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 4);
    camp.plan(&m);
    pr_mut(&mut camp, id).food = 0.4;
    let fed = go(&mut camp, &mut m, 1_500, |c, _| c.colonists.iter().any(|x| x.prisoner.as_ref().is_some_and(|p| p.food > 0.9)));
    assert!(fed, "never fed (food {})", prisoner(&camp, id).food);
    go(&mut camp, &mut m, 400, |_, _| false);
    assert!(m.open_doors.is_empty(), "the door shut again");
}

#[test]
fn the_warden_takes_the_meal_from_a_store_that_holds_it_and_no_hive_bars() {
    const HIVE: Pos = [2, 64, 10];
    const EMPTY: Pos = [16, 64, 16];
    const SAFE: Pos = [16, 64, 4];
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    shut_cell_doors(&camp, &mut m);
    m.hive = Some(HIVE);
    camp.infest_sites.push(super::infest::Site { id: 1, kind: super::infest::SiteKind::Hive, pos: HIVE, ..Default::default() });
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 4);
    for store in [EMPTY, SAFE] {
        m.containers.insert(store, Counts::new());
        camp.add_zone(ZoneKind::Stockpile, store, store).unwrap();
    }
    add(m.containers.get_mut(&SAFE).unwrap(), "minecraft:bread", 4);
    camp.plan(&m);
    pr_mut(&mut camp, id).food = 0.4;
    let fed = go(&mut camp, &mut m, 1_500, |c, _| c.colonists.iter().any(|x| x.prisoner.as_ref().is_some_and(|p| p.food > 0.9)));
    assert!(fed, "never fed (food {})", prisoner(&camp, id).food);
    assert_eq!(m.containers[&STOCK]["minecraft:bread"], 4);
}

/// A point of the first prison cell, `depth` blocks past its door.
fn at_depth(cell: &super::jail::WorldCell, depth: f64) -> Vec3 {
    let d = cell.door.unwrap();
    assert_ne!(cell.cot[2], d[2], "these doors are walked through along z");
    let sign = f64::from((cell.cot[2] - d[2]).signum());
    [f64::from(d[0]) + 0.5, f64::from(d[1]), f64::from(d[2]) + 0.5 + sign * depth]
}

/// A prisoner that keeps heading out: 0.2 blocks a tick for the door, stopped only while it is shut.
fn make_for_the_door(m: &mut M, id: ColonistId, cell: &super::jail::WorldCell) {
    let out = at_depth(cell, -4.0);
    let mut p = m.pos[&id];
    p[0] += (out[0] - p[0]).clamp(-0.2, 0.2);
    p[2] += (out[2] - p[2]).clamp(-0.2, 0.2);
    if m.open_doors.contains(&cell.door.unwrap()) || super::jail::door_side(p, cell).unwrap() > 0.5 {
        m.pos.insert(id, p);
    }
}

/// A warden on a talk round, and the cell door just opened for it.
fn talk_with_the_door_open(warden_count: usize, m: &mut M) -> (Camp, ColonistId, super::jail::WorldCell) {
    let mut camp = jail_camp(warden_count, true, m);
    let id = lock(&mut camp, m, Kind::Raider);
    shut_cell_doors(&camp, m);
    let cell = m.shut_cells[0].clone();
    let door = cell.door.unwrap();
    assert!(go(&mut camp, m, 3_500, |_, m| m.open_doors.contains(&door)), "the round never opened the door");
    (camp, id, cell)
}

#[test]
fn a_prisoner_cannot_get_out_while_the_door_is_open_for_a_talk() {
    // From the cot, and from right behind the door.
    for from in [3.0, 0.8] {
        let mut m = M::default();
        let mut camp = jail_camp(1, true, &mut m);
        let id = lock(&mut camp, &mut m, Kind::Raider);
        shut_cell_doors(&camp, &mut m);
        let cell = m.shut_cells[0].clone();
        let door = cell.door.unwrap();
        m.pos.insert(id, at_depth(&cell, from));
        let start = prisoner(&camp, id).resistance;
        let mut opened = 0;
        for _ in 0..3_600 {
            go(&mut camp, &mut m, 1, |_, _| false);
            let depth = super::jail::door_side(m.pos[&id], &cell).unwrap();
            assert!(depth > 0.5, "out of the cell (depth {depth}, from {from})");
            if m.open_doors.contains(&door) {
                opened += 1;
                assert!(depth > 2.0, "not held back from the open door (depth {depth}, from {from})");
            }
            make_for_the_door(&mut m, id, &cell);
        }
        assert!(opened > 0 && prisoner(&camp, id).resistance < start, "the talk happened");
        assert!(m.open_doors.is_empty(), "the door is shut after the round: {:?}", m.doors);
        assert!(camp.rt.jail.held.is_empty() && camp.colonists[0].duty.is_none());
    }
}

#[test]
fn a_warden_interrupted_downed_or_dead_mid_round_does_not_leave_the_door_open() {
    for how in ["called off", "downed", "dead", "asleep"] {
        let mut m = M::default();
        let (mut camp, id, cell) = talk_with_the_door_open(1, &mut m);
        let warden = camp.colonists[0].id;
        match how {
            "called off" => {
                camp.colonists[0].hired = None;
                camp.colonists[0].duty = None;
            }
            "downed" => assert!(camp.debug_down(0, &mut m, 0)),
            "dead" => {
                camp.remove(warden);
                m.pos.remove(&warden);
            }
            _ => camp.colonists[0].asleep = true,
        }
        camp.tick(&mut m);
        assert!(!m.open_doors.contains(&cell.door.unwrap()), "{how}: the door stayed open");
        assert!(camp.rt.jail.held.is_empty(), "{how}: still held");
        assert!(super::jail::door_side(m.pos[&id], &cell).unwrap() > 0.5);
    }
}

#[test]
fn a_prisoner_that_cannot_be_seen_gets_no_open_door() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    shut_cell_doors(&camp, &mut m);
    camp.colonists[0].duty = Some(super::jail::Duty::Out { cot: m.shut_cells[0].cot, since: 0 });
    m.pos.remove(&id);
    camp.tick(&mut m);
    assert!(m.open_doors.is_empty(), "{:?}", m.doors);
}

#[test]
fn a_door_left_open_on_a_prisoner_is_shut_and_a_colonist_caught_inside_walks_out() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    shut_cell_doors(&camp, &mut m);
    let cell = m.shut_cells[0].clone();
    let door = cell.door.unwrap();
    // As after a reload mid-round: the door open, nobody on a round.
    m.open_doors.insert(door);
    m.open_doors.insert([door[0], door[1] + 1, door[2]]);
    camp.tick(&mut m);
    assert!(m.open_doors.is_empty(), "left open: {:?}", m.doors);
    // And with the warden still in there.
    let warden = camp.colonists[0].id;
    m.pos.insert(warden, at_depth(&cell, 1.5));
    for _ in 0..200 {
        go(&mut camp, &mut m, 1, |_, _| false);
        assert!(super::jail::door_side(m.pos[&id], &cell).unwrap() > 0.5);
        make_for_the_door(&mut m, id, &cell);
    }
    assert!(super::jail::door_side(m.pos[&warden], &cell).unwrap() < 0.0, "the warden got out");
    assert!(m.open_doors.is_empty() && camp.colonists[0].duty.is_none());
}

#[test]
fn a_warden_downed_in_the_cell_is_carried_out_with_the_prisoner_held() {
    let mut m = M::default();
    let (mut camp, id, cell) = talk_with_the_door_open(2, &mut m);
    let (warden, mate) = (camp.colonists[0].id, camp.colonists[1].id);
    let door = cell.door.unwrap();
    m.pos.insert(warden, at_depth(&cell, 1.5));
    m.pos.insert(mate, at_depth(&cell, -4.0));
    camp.colonists[0].bed = Some([18, 64, 25]);
    camp.colonists[1].priorities.0[Work::Haul.index()] = 1;
    assert!(camp.debug_down(0, &mut m, 0));
    camp.tick(&mut m);
    assert!(!m.open_doors.contains(&door), "shut until help comes");
    camp.plan(&m);
    let mut opened = false;
    let mut out = false;
    for _ in 0..1_500 {
        go(&mut camp, &mut m, 1, |_, _| false);
        let depth = super::jail::door_side(m.pos[&id], &cell).unwrap();
        assert!(depth > 0.5, "the prisoner got out (depth {depth})");
        opened |= m.open_doors.contains(&door);
        make_for_the_door(&mut m, id, &cell);
        out = super::jail::door_side(m.pos[&warden], &cell).unwrap() < 0.0;
        if out && m.open_doors.is_empty() {
            break;
        }
    }
    assert!(opened, "the door never opened for the rescue");
    assert!(out, "the warden is still in the cell at {:?}", m.pos[&warden]);
    assert!(m.open_doors.is_empty(), "shut after the rescue: {:?}", m.doors);
}

#[test]
fn the_warden_brings_food_from_the_stockpile() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 4);
    camp.plan(&m);
    // Hunger drains a day's worth in 24000 ticks: at 50% a meal is due.
    pr_mut(&mut camp, id).food = 0.4;
    let fed = go(&mut camp, &mut m, 1_500, |c, _| c.colonists.iter().any(|x| x.prisoner.as_ref().is_some_and(|p| p.food > 0.9)));
    assert!(fed, "never fed (food {})", prisoner(&camp, id).food);
    assert_eq!(m.meals, 1);
    assert_eq!(m.containers[&STOCK].get("minecraft:bread").copied(), Some(3));
}

#[test]
fn the_warden_brings_hive_jelly_as_the_prisoners_meat() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    add(m.containers.get_mut(&STOCK).unwrap(), crate::core::infest::HIVE_JELLY, 4);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 4);
    camp.plan(&m);
    // Hunger drains a day's worth in 24000 ticks: at 50% a meal is due.
    pr_mut(&mut camp, id).food = 0.4;
    let fed = go(&mut camp, &mut m, 1_500, |c, _| c.colonists.iter().any(|x| x.prisoner.as_ref().is_some_and(|p| p.food > 0.9)));
    assert!(fed, "never fed (food {})", prisoner(&camp, id).food);
    assert_eq!(m.meals, 1);
    assert_eq!(m.containers[&STOCK].get(crate::core::infest::HIVE_JELLY).copied(), Some(3));
}

#[test]
fn without_food_the_prisoner_goes_hungry_and_low_in_mood() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    camp.plan(&m);
    go(&mut camp, &mut m, 12_000, |_, _| false);
    let p = prisoner(&camp, id);
    assert!(p.food < 0.6, "food {}", p.food);
    assert!(camp.colonists[camp.index(id).unwrap()].mood < 10);
}

#[test]
fn release_sends_the_prisoner_out_through_an_open_door() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    assert!(camp.set_prisoner_order(id, Order::Release));
    let gone = go(&mut camp, &mut m, 3_000, |c, _| c.index(id).is_none());
    assert!(gone, "never left");
    assert_eq!(m.dismissed, vec![id]);
    assert!(m.doors.iter().any(|d| d.1), "the door was opened");
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("was released")));
}

#[test]
fn execute_kills_and_weighs_on_everyones_mood_for_six_days() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    go(&mut camp, &mut m, 250, |_, _| false);
    camp.set_prisoner_order(id, Order::Execute);
    go(&mut camp, &mut m, 250, |c, _| c.index(id).is_none());
    assert_eq!(m.executed, vec![id]);
    assert!(camp.index(id).is_none());
    assert!(camp.memorials.is_empty(), "a prisoner is not mourned");
    assert!(camp.guilt.is_empty(), "the old two-day guilt is no longer written");
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "executed_guilty"));
}

#[test]
fn recruit_at_zero_resistance_makes_a_colonist() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    camp.set_prisoner_order(id, Order::Recruit);
    pr_mut(&mut camp, id).resistance = 0.0;
    // A failed roll sets resistance back to 1 and the warden keeps talking; it comes round in the end.
    let joined = go(&mut camp, &mut m, 400_000, |c, _| c.colonists.iter().any(|x| x.id == id && x.prisoner.is_none()));
    assert!(joined, "never recruited (resistance {})", camp.colonists.iter().find(|c| c.id == id).and_then(|c| c.prisoner.as_ref()).map_or(-1.0, |p| p.resistance));
    assert!(m.undressed.contains(&id), "the uniform came off");
    let c = &camp.colonists[camp.index(id).unwrap()];
    assert!(c.leaving.is_none() && c.duty.is_none());
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("joined the camp")));
}

#[test]
fn a_prison_break_opens_doors_grabs_a_weapon_and_others_nearby_may_join() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let a = lock(&mut camp, &mut m, Kind::Raider);
    let b = lock(&mut camp, &mut m, Kind::Pillager);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_sword", 1);
    camp.plan(&m);
    // Their break timers run out now; the cells are a few blocks apart (within 20).
    for id in [a, b] {
        pr_mut(&mut camp, id).break_in = 1.0;
    }
    // Put the warden to bed so the timers run at the no-warden rate and nobody talks them down.
    camp.colonists[0].asleep = true;
    let out = go(&mut camp, &mut m, 200, |c, _| c.colonists.iter().any(|x| x.leaving.is_some()));
    assert!(out, "no escape");
    assert!(m.doors.iter().any(|d| d.1), "doors opened");
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("Prison break")));
    // The escapee goes for the sword in the stockpile, then runs out of the camp.
    let gone = go(&mut camp, &mut m, 4_000, |c, _| c.index(a).is_none());
    assert!(gone, "escapee never left");
    assert!(m.dismissed.contains(&a));
    assert_eq!(m.equipment.get(&a).and_then(|e| e.get(&Slot::MainHand)).map(String::as_str), Some("minecraft:iron_sword"), "armed itself");
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("escaped")));
}

#[test]
fn without_a_warden_for_a_day_the_prisoners_flee() {
    let mut m = M::default();
    let mut camp = jail_camp(1, false, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    // Far from breaking on its own.
    pr_mut(&mut camp, id).break_in = 1.0e9;
    go(&mut camp, &mut m, 5_000, |_, _| false);
    assert!(camp.colonists[camp.index(id).unwrap()].leaving.is_none(), "not yet");
    // A game day later (the idle clock; the run is long, so jump it).
    camp.rt.jail.idle = prison::DAY - 10;
    let fled = go(&mut camp, &mut m, 300, |c, _| c.colonists.iter().any(|x| x.id == id && x.leaving.is_some()) || c.index(id).is_none());
    assert!(fled, "the prisoners never fled");
}

#[test]
fn prisoner_state_is_saved() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Barbarian);
    camp.set_prisoner_order(id, Order::Recruit);
    let back = decode(&encode(&camp)).unwrap();
    let p = back.colonists.iter().find(|c| c.id == id).unwrap().prisoner.clone().unwrap();
    assert_eq!((p.kind, p.order), (Kind::Barbarian, Order::Recruit));
}

/// The prison window's rows and the targets its buttons resolve through.
fn prison_view(camp: &Camp) -> (Vec<super::ui::view::PrisonerRow>, super::ui::build::Targets) {
    let (view, targets) = super::ui::build::view(camp, super::screens::Screen::Prison, camp.owner, &super::screens::Live::default(), 0).unwrap();
    match view.body {
        super::ui::view::Body::Prison(rows) => (rows, targets),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_wardens_menu_lists_prisoners_and_sets_orders() {
    use super::screens::{self, Click, Screen};
    use super::ui::{build, ids::{Act, Id}};
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    assert!(prison_view(&camp).0.is_empty(), "no prisoners yet");
    let id = lock(&mut camp, &mut m, Kind::Raider);
    let (rows, targets) = prison_view(&camp);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].resistance > 0 && rows[0].resistance <= rows[0].resistance_max, "{:?}", rows[0]);
    // Four orders in the row (button = prisoner row * 4 + the order); the standing one is marked.
    assert_eq!(Order::ALL[usize::from(rows[0].order)], Order::ReduceResistance, "reduce resistance is the standing order");
    let press = |k: u16| build::resolve(&targets, Id::new(Act::PrisonerOrder, k));
    let orders: Vec<_> = (0..4).map(|k| press(k).unwrap()).collect();
    assert_eq!(orders, Order::ALL.iter().map(|o| Click::Order { id, order: *o }).collect::<Vec<_>>());
    assert_eq!(press(4), None, "a prisoner the window doesn't list");
    // Press Recruit.
    let click = press(0).unwrap();
    assert_eq!(click, Click::Order { id, order: Order::Recruit });
    assert_eq!(screens::apply(&mut camp, Screen::Prison, &click, false), Some(Screen::Prison));
    assert_eq!(prisoner(&camp, id).order, Order::Recruit);
    // The citizens tab does not list prisoners as colonists.
    let (view, _) = build::view(&camp, Screen::Citizens, camp.owner, &screens::Live::default(), 0).unwrap();
    assert_eq!(view.rows(), 1);
}

// ---- B-3 stage A: carry persistence, no-drop, stateless sparing

use super::jail::JailEvent;

fn carrying(c: &Camp) -> bool {
    c.colonists.iter().any(|x| matches!(x.duty, Some(Duty::Carry { picked: true, .. })))
}

/// A camp with a downed pillager that a colonist has picked up and is carrying.
fn mid_carry(m: &mut M) -> Camp {
    let mut camp = jail_camp(2, true, m);
    m.creatures.push(pillager(77, [14.5, 64.0, 14.5]));
    m.downed.insert(77);
    assert!(go(&mut camp, m, 3_000, |c, _| carrying(c)), "never picked up");
    camp
}

#[test]
fn capture_writes_transit_first() {
    let mut m = M::default();
    let camp = mid_carry(&mut m);
    assert!(m.creatures.is_empty(), "the raider left the world");
    assert_eq!(camp.jail_save.transit.len(), 1, "capture and record are never apart");
    let t = &camp.jail_save.transit[0];
    assert_eq!(t.kind, Kind::Pillager);
    assert!(camp.jail_cells().iter().any(|c| c.cot == t.cot));
    assert!(camp.rt.jail.events.contains(&JailEvent::Captured { kind: Kind::Pillager, faction: Some(prison::Kind::Pillager.default_faction()) }) || camp.jail_save.transit.len() == 1);
}

#[test]
fn failed_capture_removes_transit() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    m.capture_refuse = true;
    m.creatures.push(pillager(77, [14.5, 64.0, 14.5]));
    m.downed.insert(77);
    go(&mut camp, &mut m, 400, |c, _| {
        assert!(c.jail_save.transit.is_empty(), "a refused capture leaves no record");
        false
    });
    assert_eq!(m.creatures.len(), 1, "the raider stays in the world");
    assert!(camp.colonists.iter().all(|c| c.prisoner.is_none()));
}

#[test]
fn carry_survives_save_load() {
    let mut m = M::default();
    let camp = mid_carry(&mut m);
    let text = encode(&camp);
    assert!(text.contains("jail_save"));
    // Save and quit: the duty is lost with the runtime, the transit is not.
    let mut back = decode(&text).unwrap();
    assert!(back.colonists.iter().all(|c| c.duty.is_none()));
    assert_eq!(back.jail_save.transit.len(), 1);
    let locked = go(&mut back, &mut m, 3_000, |c, _| c.colonists.iter().any(|x| x.prisoner.is_some()));
    assert!(locked, "the captive never reached a cell");
    assert!(back.jail_save.transit.is_empty(), "the record is done");
    assert_eq!(m.jailed.len(), 1);
    assert!(back.colonists.iter().all(|c| c.duty.is_none()));
}

#[test]
fn dead_carrier_locks_captive_on_load() {
    let mut m = M::default();
    let camp = mid_carry(&mut m);
    let carrier = camp.colonists.iter().find(|c| matches!(c.duty, Some(Duty::Carry { .. }))).unwrap().id;
    let mut back = decode(&encode(&camp)).unwrap();
    back.remove(carrier);
    let locked = go(&mut back, &mut m, 5, |c, _| c.colonists.iter().any(|x| x.prisoner.is_some()));
    assert!(locked, "locked at once, not after a carry");
    assert!(back.jail_save.transit.is_empty());
    assert!(!back.rt.jail.events.contains(&JailEvent::Lost));
    // A transit left for more than two timeouts is locked even though its carrier lives.
    let mut m2 = M::default();
    let camp2 = mid_carry(&mut m2);
    let mut old = decode(&encode(&camp2)).unwrap();
    m2.time += 10_000;
    let locked = go(&mut old, &mut m2, 3, |c, _| c.colonists.iter().any(|x| x.prisoner.is_some()));
    assert!(locked, "a stale transit is resolved");
}

#[test]
fn a_captive_with_no_cell_is_lost_and_said() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    camp.workplaces.clear();
    camp.jail_save.transit.push(super::jail::Transit { carrier: ColonistId(999), kind: Kind::Raider, faction: None, cot: [20, 64, 20], since: 0, turned_record: None });
    go(&mut camp, &mut m, 3, |_, _| false);
    assert!(camp.jail_save.transit.is_empty());
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("captive was lost")));
}

#[test]
fn failed_lock_up_never_drops() {
    let mut m = M::default();
    let mut camp = mid_carry(&mut m);
    m.jail_refuse = true;
    let mut lost = false;
    go(&mut camp, &mut m, 10_000, |c, _| {
        lost |= c.rt.jail.events.contains(&JailEvent::Lost);
        false
    });
    assert!(!lost, "no Lost event");
    assert!(camp.colonists.iter().all(|c| c.prisoner.is_none()), "refused: not in a cell yet");
    assert_eq!(camp.jail_save.transit.len(), 1, "still held");
    assert!(carrying(&camp), "the carrier keeps the captive");
    m.jail_refuse = false;
    let locked = go(&mut camp, &mut m, 1_000, |c, _| c.colonists.iter().any(|x| x.prisoner.is_some()));
    assert!(locked, "when it works the prisoner appears");
    assert!(camp.jail_save.transit.is_empty());
}

#[test]
fn a_full_prison_makes_the_carrier_wait_and_say_so_once_a_day() {
    let mut m = M::default();
    let mut camp = mid_carry(&mut m);
    // Both cells are taken meanwhile: the held cot and the other one.
    let cells = camp.jail_cells();
    for (k, c) in cells.iter().enumerate() {
        let id = camp.add_prisoner(700 + k as u128, &format!("X{k}"), Kind::Raider, c.cot, 0);
        m.pos.insert(id, [c.cot[0] as f64 + 0.5, c.cot[1] as f64, c.cot[2] as f64 + 0.5]);
    }
    go(&mut camp, &mut m, 3_000, |_, _| false);
    let said = camp.rt.jail.notes.iter().filter(|n| n.to_english().contains("still holds a captive")).count();
    assert_eq!(said, 1, "once a day, not every retry");
    assert!(carrying(&camp) && camp.jail_save.transit.len() == 1);
}

#[test]
fn carry_repicks_cot() {
    let mut m = M::default();
    let mut camp = mid_carry(&mut m);
    let Some(Duty::Carry { cot, .. }) = camp.colonists.iter().find_map(|c| c.duty.clone()) else { panic!() };
    // The target cot is taken meanwhile.
    let other = camp.add_prisoner(800, "Other", Kind::Raider, cot, 0);
    m.pos.insert(other, [cot[0] as f64 + 0.5, cot[1] as f64, cot[2] as f64 + 0.5]);
    let locked = go(&mut camp, &mut m, 3_000, |c, _| c.prisoners().len() == 2);
    assert!(locked, "locked at the other cot");
    let cots: Vec<Pos> = camp.prisoners().iter().map(|&i| camp.colonists[i].prisoner.as_ref().unwrap().cot).collect();
    assert_ne!(cots[0], cots[1]);
}

#[test]
fn sparing_survives_restart() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    m.creatures.push(pillager(5, [22.5, 64.0, 22.5]));
    m.downed.insert(5);
    go(&mut camp, &mut m, 60, |c, _| !c.rt.jail.spared.is_empty());
    let back = decode(&encode(&camp)).unwrap();
    assert!(back.rt.jail.spared.is_empty(), "the runtime set is gone");
    assert!(back.sparing(&m, &m.creatures[0]), "a downed raider with a free cot is still spared");
    // Not downed: fought. A full prison with nothing in transit: not spared.
    m.downed.clear();
    assert!(!back.sparing(&m, &m.creatures[0]));
}

#[test]
fn old_save_loads() {
    let mut m = M::default();
    let camp = jail_camp(1, true, &mut m);
    let text = encode(&camp);
    assert!(!text.contains("jail_save"), "empty transit list is not written");
    let back = decode(&text).unwrap();
    assert!(back.jail_save.transit.is_empty());
}

#[test]
fn prison_events_are_queued_for_the_tick() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    camp.set_prisoner_order(id, Order::Execute);
    let mut seen = false;
    go(&mut camp, &mut m, 250, |c, _| {
        seen |= c.rt.jail.events.contains(&JailEvent::Executed { id, kind: Kind::Raider, guilty: true });
        seen
    });
    assert!(seen);
}

#[test]
fn a_captive_with_a_spaced_name_is_addressed_by_underscore_or_number() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    let id = camp.add_prisoner(901, "Pillager 7", Kind::Pillager, camp.jail_cells()[0].cot, 0);
    let other = camp.add_prisoner(902, "Bram", Kind::Raider, camp.jail_cells()[1].cot, 0);
    assert_eq!(camp.find_prisoner("Pillager_7"), Some(id));
    assert_eq!(camp.find_prisoner("pillager_7"), Some(id));
    assert_eq!(camp.find_prisoner("7"), Some(id));
    assert_eq!(camp.find_prisoner("Bram"), Some(other), "one-word names work as before");
    assert_eq!(camp.find_prisoner("8"), None);
    assert_eq!(camp.find_prisoner("C0"), None, "a free colonist is not a prisoner");
    assert!(camp.set_prisoner_order(camp.find_prisoner("Pillager_7").unwrap(), Order::Recruit));
    assert_eq!(prisoner(&camp, id).order, Order::Recruit);
}

// ---- B-3 stage B: factions, thoughts, arrest, hooks

use super::factions::{FactionBook, FactionKind, Status};
use super::jail::Arrest;

fn with_book(camp: &mut Camp) {
    camp.factions = FactionBook::new(3);
}

fn goodwill(camp: &Camp, k: FactionKind) -> f32 {
    camp.factions.get(k.slot()).unwrap().goodwill
}

fn thought_total(camp: &Camp, i: usize, now: u64) -> i32 {
    camp.colonists[i].thoughts.total(now, &camp.colonists[i].traits)
}

/// Releases `id` and runs until it left the roster.
fn release(camp: &mut Camp, m: &mut M, id: ColonistId) {
    camp.set_prisoner_order(id, Order::Release);
    assert!(go(camp, m, 4_000, |c, _| c.index(id).is_none()), "never left");
}

#[test]
fn release_reaches_faction() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    with_book(&mut camp);
    // A civil captive: +12 (or +15 toward natural).
    let civil = camp.add_prisoner_of(701, "Civil 1", Kind::Innocent, Some(FactionKind::CivilSettlement.slot()), camp.jail_cells()[0].cot, 0);
    m.pos.insert(civil, [20.5, 64.0, 20.5]);
    // Capturing an innocent made them hostile; set a neutral level to read the release alone.
    camp.factions.set(FactionKind::CivilSettlement.slot(), 0.0);
    let before = 0.0f32;
    release(&mut camp, &mut m, civil);
    let after = goodwill(&camp, FactionKind::CivilSettlement);
    assert!(after - before == 12.0 || after - before == 15.0, "{before} -> {after}");
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("goodwill")));
    // A pirate: locked, nothing.
    let pirate = lock(&mut camp, &mut m, Kind::Pillager);
    let p0 = goodwill(&camp, FactionKind::Pirates);
    release(&mut camp, &mut m, pirate);
    assert_eq!(goodwill(&camp, FactionKind::Pirates), p0);
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("+0 goodwill")));
}

#[test]
fn capture_of_neutral_angers() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    with_book(&mut camp);
    camp.factions.set(FactionKind::CivilGuild.slot(), 30.0);
    camp.add_prisoner_of(702, "Guest 1", Kind::Innocent, Some(FactionKind::CivilGuild.slot()), camp.jail_cells()[0].cot, 0);
    let f = camp.factions.get(FactionKind::CivilGuild.slot()).unwrap();
    assert!(f.goodwill <= -76.0 && f.status == Status::Hostile, "{} {:?}", f.goodwill, f.status);
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("furious")));
    // A raider angers nobody.
    let g = goodwill(&camp, FactionKind::CivilSettlement);
    lock(&mut camp, &mut m, Kind::Raider);
    assert_eq!(goodwill(&camp, FactionKind::CivilSettlement), g);
}

#[test]
fn execution_thoughts() {
    use super::people::Trait;
    let mut m = M::default();
    let mut camp = jail_camp(3, true, &mut m);
    camp.colonists[2].traits = vec![Trait::Psychopath];
    let id = lock(&mut camp, &mut m, Kind::Raider);
    camp.set_prisoner_order(id, Order::Execute);
    go(&mut camp, &mut m, 250, |c, _| c.index(id).is_none());
    let now = m.time;
    assert_eq!(thought_total(&camp, 0, now), -4, "-2 raw, shown x2");
    assert_eq!(thought_total(&camp, 2, now), 0, "a psychopath does not mind");
    assert_eq!(thought_total(&camp, 0, now + 6 * 24_000 - 300), -4);
    assert_eq!(thought_total(&camp, 0, now + 6 * 24_000 + 300), 0, "gone after six days");
    let inno = lock(&mut camp, &mut m, Kind::Innocent);
    camp.set_prisoner_order(inno, Order::Execute);
    go(&mut camp, &mut m, 250, |c, _| c.index(inno).is_none());
    assert_eq!(thought_total(&camp, 2, m.time), -10, "innocent -5 raw for everyone, psychopaths too");
}

#[test]
fn a_harming_innocent_is_guilty_for_a_day() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Innocent);
    pr_mut(&mut camp, id).guilty_until = 24_000;
    camp.set_prisoner_order(id, Order::Execute);
    go(&mut camp, &mut m, 250, |c, _| c.index(id).is_none());
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "executed_guilty"));
}

#[test]
fn escape_and_sale_thoughts() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    // A colonist prisoner escapes: -4, stack 5 at x0.75.
    let a = lock(&mut camp, &mut m, Kind::Innocent);
    pr_mut(&mut camp, a).was_colonist = true;
    pr_mut(&mut camp, a).break_in = 1.0;
    camp.colonists[0].asleep = true;
    assert!(go(&mut camp, &mut m, 6_000, |c, _| c.index(a).is_none()), "never escaped");
    assert_eq!(thought_total(&camp, 0, m.time), -8);
    let b = lock(&mut camp, &mut m, Kind::Innocent);
    pr_mut(&mut camp, b).was_colonist = true;
    camp.colonists[0].thoughts.add(&super::jail::COLONIST_ESCAPED, m.time, &[]);
    assert_eq!(thought_total(&camp, 0, m.time), -8 - 6, "second stack: -4 x0.75 raw, x2");
    // Sale: -3 for 4 days.
    let now = m.time;
    let kind = camp.sell_prisoner(&mut m, b, now);
    assert_eq!(kind, Some(Kind::Innocent));
    assert!(camp.rt.jail.events.contains(&JailEvent::Sold { kind: Kind::Innocent }));
    let t = camp.colonists[1].thoughts.list.iter().find(|t| t.key == "prisoner_sold").unwrap().clone();
    assert_eq!((t.raw, t.until - now), (-3, 4 * 24_000));
    assert!(camp.sell_prisoner(&mut m, b, now).is_none(), "gone");
}

#[test]
fn an_arrested_colonist_who_is_released_remembers_it() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Innocent);
    pr_mut(&mut camp, id).was_colonist = true;
    camp.set_prisoner_order(id, Order::Release);
    go(&mut camp, &mut m, 250, |c, _| c.colonists.iter().any(|x| x.id == id && x.prisoner.is_none()));
    let c = &camp.colonists[camp.index(id).unwrap()];
    assert!(c.prisoner.is_none() && c.leaving.is_none(), "back in the camp");
    assert!(c.thoughts.list.iter().any(|t| t.key == "was_imprisoned" && t.raw == -6));
    assert!(camp.rt.jail.events.iter().any(|e| matches!(e, JailEvent::Released { was_colonist: true, .. })));
}

#[test]
fn arrest_success_and_failure() {
    let mut m = M::default();
    let mut camp = jail_camp(3, true, &mut m);
    with_book(&mut camp);
    let (mut won, mut lost) = (None, None);
    for k in 0..200u128 {
        let uuid = 4_000 + k;
        camp.trade.guests.push(super::events::Guest { uuid, name: format!("Guest {k}"), faction: Some(FactionKind::CivilSettlement.slot()), ..Default::default() });
        m.pos.insert(ColonistId(0), [0.0; 3]);
        match camp.arrest_guest(&mut m, uuid, camp.colonists[0].id, 1_000 + k as u64) {
            Arrest::Jailed(id) => {
                won = Some((uuid, id));
                // Free the cell again for the next seeds.
                camp.remove(id);
            }
            Arrest::Failed { .. } => lost = Some(uuid),
            Arrest::Refused(l) => panic!("{}", l.to_english()),
        }
        if won.is_some() && lost.is_some() {
            break;
        }
    }
    let (wu, _) = won.expect("some arrests succeed");
    assert!(lost.is_some(), "some fail");
    assert!(!camp.trade.guests.iter().any(|g| g.uuid == wu), "the arrested guest left the guest list");
    assert!(camp.colonists.iter().all(|c| c.prisoner.is_none()));
    // The successful one: everybody minds (-12 raw, x2), its faction is hostile.
    assert_eq!(thought_total(&camp, 0, 1_300), -24 * camp.colonists[0].thoughts.list.iter().filter(|t| t.key == "traveler_arrested").count() as i32);
    assert!(goodwill(&camp, FactionKind::CivilSettlement) <= -76.0);
    assert!(camp.rt.jail.angry_guests.contains_key(&lost.unwrap()), "the failed one fought back");
}

#[test]
fn a_colonist_arrest_fails_into_berserk_or_jails() {
    let mut m = M::default();
    let mut camp = jail_camp(3, true, &mut m);
    with_book(&mut camp);
    let (a, t) = (camp.colonists[0].id, camp.colonists[2].id);
    let mut seen = (false, false);
    for k in 0..400u64 {
        match camp.arrest_colonist(&mut m, t, a, 1_000 + k * 7) {
            Arrest::Jailed(id) => {
                assert_eq!(id, t);
                let p = prisoner(&camp, t);
                assert!(p.was_colonist && p.faction.is_none());
                seen.0 = true;
                // Let them out again so the next seeds can arrest them too.
                camp.colonists[2].prisoner = None;
                camp.rt.jail.admit.clear();
                if seen.1 {
                    break;
                }
            }
            Arrest::Failed { berserk } => {
                seen.1 = true;
                assert_eq!(berserk, camp.colonists[2].mind.active.is_some(), "berserk means a break started");
                camp.colonists[2].mind.active = None;
            }
            Arrest::Refused(l) => panic!("{}", l.to_english()),
        }
    }
    assert!(seen.0 && seen.1, "both outcomes happen across seeds: {seen:?}");
    assert!(m.doors.iter().any(|d| d.1), "the cell door is open for them");
}

#[test]
fn nobody_arrests_whose_past_rules_out_violence_or_social_work() {
    use super::backstories::Backstory;
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    with_book(&mut camp);
    for story in ["pacifist_healer", "hermit"] {
        camp.colonists[0].begin_with(Backstory { childhood: None, adulthood: Some(format!("foundry_settlements:{story}")) });
        assert!(camp.colonists[0].incapable_of_violence() || camp.colonists[0].incapable(Work::Warden), "{story}");
        camp.rt.jail.notes.clear();
        camp.request_arrest("C1");
        go(&mut camp, &mut m, 3, |_, _| false);
        assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("Nobody is free")), "{story}");
    }
}

#[test]
fn an_arrested_guest_is_who_their_card_showed() {
    use super::backstories::Backstory;
    use super::events::{Guest, Role};
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    for uuid in 0..40u128 {
        let guest = Guest { uuid: uuid * 0x1_0001 + 9_000, name: "Mira".into(), role: Role::Wanderer { skill: Work::Farm, level: 6 }, ..Default::default() };
        let id = camp.add_guest_prisoner(5_000 + uuid, &guest, None, [0, 64, 0], 0);
        let c = &camp.colonists[camp.index(id).unwrap()];
        assert_eq!(c.backstory, Backstory::of(guest.uuid, Some(Work::Farm)));
        assert_eq!(c.passions, super::passions::Passions::roll(guest.uuid));
        assert_eq!((c.uuid, c.skill(Work::Farm), c.incapable(Work::Farm)), (5_000 + uuid, 6, false));
        camp.remove(id);
    }
}

#[test]
fn arrest_command_queues_and_the_tick_answers() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    with_book(&mut camp);
    camp.request_arrest("Nobody");
    go(&mut camp, &mut m, 3, |_, _| false);
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().contains("nobody you can arrest")));
    assert!(camp.rt.jail.arrests.is_empty());
}

#[test]
fn a_plotted_break_warns_first_then_all_prisoners_run() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    assert!(!camp.can_plot_break(), "no prisoners");
    let a = lock(&mut camp, &mut m, Kind::Raider);
    let b = lock(&mut camp, &mut m, Kind::Pillager);
    camp.fire_event_by_id(&mut m, 100, "prison_break", None).unwrap();
    assert!(!camp.can_plot_break(), "one plot at a time");
    let due = camp.jail_save.plot.unwrap();
    assert_eq!(due, 100 + prison_break::PLOT_TICKS);
    assert_eq!(decode(&encode(&camp)).unwrap().jail_save.plot, Some(due));
    camp.jail_tick(&mut m, due - 1, 1);
    assert!(camp.colonists.iter().all(|c| c.leaving.is_none()));
    camp.jail_tick(&mut m, due, 1);
    for id in [a, b] {
        let i = camp.index(id).unwrap();
        assert!(camp.colonists[i].leaving.as_ref().is_some_and(|l| l.escape));
    }
    assert_eq!(camp.jail_save.plot, None);
}

#[test]
fn an_escapee_fights_the_colonist_in_its_way() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    let a = lock(&mut camp, &mut m, Kind::Raider);
    m.pos.insert(camp.colonists[0].id, [0.0, 64.0, 0.0]);
    let guard = camp.colonists[1].id;
    let at = m.pos[&a];
    m.pos.insert(guard, at);
    camp.fight_out(&mut m, a, at, 100);
    camp.fight_out(&mut m, a, at, 101);
    assert_eq!(m.strikes, vec![(a, guard, 2.0)], "one blow per cooldown");
    m.equipment.entry(a).or_default().insert(Slot::MainHand, "minecraft:iron_sword".to_owned());
    camp.fight_out(&mut m, a, at, 200);
    assert_eq!(m.strikes.last(), Some(&(a, guard, 6.0)));
}

#[test]
fn old_jail_saves_load_without_a_plot() {
    let save: super::jail::JailSave = serde_json::from_str("{\"transit\":[]}").unwrap();
    assert!(save.plot.is_none() && save.is_empty());
}

#[test]
fn start_jailbreak_opens_cells() {
    let mut m = M::default();
    let mut camp = jail_camp(2, true, &mut m);
    let a = lock(&mut camp, &mut m, Kind::Raider);
    let b = lock(&mut camp, &mut m, Kind::Pillager);
    let breaker = camp.colonists[1].id;
    assert!(camp.start_jailbreak(&mut m, breaker, 100));
    assert!(m.doors.iter().any(|d| d.1), "a cell door opened");
    assert!(camp.colonists.iter().any(|c| (c.id == a || c.id == b) && c.leaving.as_ref().is_some_and(|l| l.escape)));
    // Nothing to break out of.
    let mut empty = jail_camp(2, true, &mut m);
    let br = empty.colonists[1].id;
    assert!(!empty.start_jailbreak(&mut m, br, 100));
}

#[test]
fn old_prisoner_saves_load_without_the_new_fields() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    let text = encode(&camp).replace(",\"faction\":null", "").replace(",\"guilty_until\":0", "").replace(",\"was_colonist\":false", "");
    let back = decode(&text).unwrap();
    let p = prisoner(&back, id);
    assert_eq!((p.faction, p.guilty_until, p.was_colonist), (None, 0, false));
}

#[test]
fn cell_mood_reads_the_cell_room() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    let id = lock(&mut camp, &mut m, Kind::Raider);
    go(&mut camp, &mut m, 5, |_, _| false);
    // No scanned room yet: a plain, lit, fed cell (-20 + 10 + food at 1.0 = +20).
    assert!((9..=10).contains(&camp.colonists[camp.index(id).unwrap()].mood), "mood {}", camp.colonists[camp.index(id).unwrap()].mood);
}

#[test]
fn an_unlit_cell_lowers_the_prisoners_mood() {
    let mut lit = M::default();
    lit.light = Some(15);
    let mut dark = M::default();
    dark.light = Some(0);
    let mut moods = Vec::new();
    for m in [&mut lit, &mut dark] {
        let mut camp = jail_camp(1, true, m);
        let id = lock(&mut camp, m, Kind::Raider);
        go(&mut camp, m, 5, |_, _| false);
        moods.push(camp.colonists[camp.index(id).unwrap()].mood);
    }
    assert_eq!(moods[0] - moods[1], 20, "lit +10 against unlit -10: {moods:?}");
}

#[test]
fn a_failed_guest_arrest_turns_the_guest_on_the_arrester() {
    let mut m = M::default();
    let mut camp = jail_camp(3, true, &mut m);
    with_book(&mut camp);
    let arrester = camp.colonists[0].id;
    let mut failed = None;
    for k in 0..200u128 {
        let uuid = 6_000 + k;
        camp.trade.guests.push(super::events::Guest { uuid, name: format!("Guest {k}"), faction: Some(FactionKind::CivilSettlement.slot()), ..Default::default() });
        match camp.arrest_guest(&mut m, uuid, arrester, 2_000 + k as u64) {
            Arrest::Jailed(id) => camp.remove(id),
            Arrest::Failed { .. } => {
                failed = Some(uuid);
                break;
            }
            Arrest::Refused(l) => panic!("{}", l.to_english()),
        }
    }
    let uuid = failed.expect("some arrest fails");
    assert_eq!(m.attacks, vec![(uuid, arrester)], "exactly the failed guest attacked, and the arrester");
}

#[test]
fn the_prison_page_names_faction_and_guilt_and_the_arrest_list_orders_arrests() {
    use super::screens::{self, Click, Screen};
    use super::ui::{build, ids::{Act, Id}, view::Body};
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    with_book(&mut camp);
    lock(&mut camp, &mut m, Kind::Raider);
    let (rows, targets) = prison_view(&camp);
    assert!(!rows[0].faction.is_empty() && rows[0].faction != "?", "{:?}", rows[0]);
    assert!(rows[0].guilty, "a raider is guilty");
    assert_eq!(build::resolve(&targets, Id::new(Act::OpenArrest, 0)), Some(Click::Open(Screen::Arrest)));
    let arrest = |camp: &Camp| build::view(camp, Screen::Arrest, camp.owner, &screens::Live::default(), 0).unwrap();
    let Body::Arrest(empty) = arrest(&camp).0.body else { panic!("the arrest list") };
    assert!(empty.is_empty(), "no guests");
    camp.trade.guests.push(super::events::Guest { uuid: 7_000, name: "Wanda".into(), ..Default::default() });
    let (view, targets) = arrest(&camp);
    let Body::Arrest(list) = view.body else { panic!("the arrest list") };
    assert_eq!(list[0].name, "Wanda");
    let click = build::resolve(&targets, Id::new(Act::ArrestGuest, 0)).unwrap();
    assert_eq!(click, Click::Arrest { name: "Wanda".into() });
    assert_eq!(build::resolve(&targets, Id::new(Act::ArrestGuest, 1)), None);
    assert_eq!(screens::apply(&mut camp, Screen::Arrest, &click, false), Some(Screen::Prison));
    assert_eq!(camp.rt.jail.arrests, vec!["Wanda".to_owned()]);
}


#[test]
fn debug_captive_puts_a_pillager_in_a_free_cell_and_the_warden_works_on_it() {
    let mut m = M::default();
    let mut camp = jail_camp(1, true, &mut m);
    shut_cell_doors(&camp, &mut m);
    let id = camp.debug_captive(&mut m, None, 0).expect("a free cell");
    // The world got a captive at the first cot; it is a prisoner of the pillager kind, on the default order.
    assert_eq!(m.jailed.len(), 1);
    assert_eq!(m.jailed[0].1, camp.jail_cells()[0].cot);
    let p = prisoner(&camp, id);
    assert_eq!((p.kind, p.order), (Kind::Pillager, Order::ReduceResistance));
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.prisoner_locked"));
    // A second, with its own name; then the prison (two cots) is full, and a taken name is refused.
    let second = camp.debug_captive(&mut m, Some("Grug"), 0).expect("second cell");
    assert_eq!(camp.by_name("Grug"), Some(second));
    assert!(camp.debug_captive(&mut m, None, 0).is_err(), "no free cell");
    // The camp then treats it as any prisoner: the warden talks its resistance down.
    for k in 0..2 {
        let pid = if k == 0 { id } else { second };
        m.pos.insert(pid, [prisoner(&camp, pid).cot[0] as f64 + 0.5, 64.0, prisoner(&camp, pid).cot[2] as f64 + 0.5]);
    }
    let talked = go(&mut camp, &mut m, 4_500, |c, _| c.colonists[0].xp.0[Work::Warden.index()] > 0);
    assert!(talked, "the warden never talked to a debug captive");
}

#[test]
fn debug_captive_without_a_prison_is_refused() {
    let mut m = M::default();
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.recruit(100, "A", 0).unwrap();
    assert!(camp.debug_captive(&mut m, None, 0).is_err());
    assert!(m.jailed.is_empty());
}

#[test]
fn an_inspired_warden_recruits_with_one_talk_but_only_who_is_to_be_recruited() {
    use super::inspirations::Kind as Inspired;
    for (order, joins) in [(Order::Recruit, true), (Order::ReduceResistance, false)] {
        let mut m = M::default();
        let mut camp = jail_camp(1, true, &mut m);
        let id = lock(&mut camp, &mut m, Kind::Raider);
        camp.set_prisoner_order(id, order);
        pr_mut(&mut camp, id).resistance = 50.0;
        camp.colonists[0].set_skill(Work::Warden, 5);
        let now = m.time;
        assert!(camp.inspire(0, Inspired::InspiredRecruitment, now));
        let talked = go(&mut camp, &mut m, 6_000, |c, _| {
            c.colonists[c.index(id).unwrap()].prisoner.as_ref().is_none_or(|p| p.resistance < 50.0)
        });
        assert!(talked);
        assert_eq!(camp.colonists[camp.index(id).unwrap()].prisoner.is_none(), joins);
        assert_eq!(camp.colonists[0].inspiration.is_none(), joins, "used only when it counted");
        assert_eq!(camp.colonists[0].title_progress.counters.contains_key("prisoners_recruited"), joins);
    }
}
