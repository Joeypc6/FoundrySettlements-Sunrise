//! `animals_tests::leading`: a cow led on a lead through a fence gate (#362).

use super::super::data::AnimalDef;
use super::super::leading::{self, HeldGate, LET_IN_TICKS, Lead, Via, WalkIn};
use super::super::{AnimalData, HerdAnimal, Marks, Owner, handle_of, pens};
use crate::core::camp::{Camp, Task, TaskKind, Zone, ZoneKind, block_of};
use crate::core::jobs::{Action, JobKey, Stage};
use crate::core::pathing::{self, Cell, Kind, Order, Walker};
use crate::core::{
    BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, World, manhattan,
};
use std::collections::HashSet;

const COW: u128 = 77;
const GATE: Pos = [-1, 64, 1];
const OTHER: u128 = 78;

/// Another handler and its animal, standing where the test puts them.
struct Second {
    colonist: ColonistId,
    handler: Vec3,
    cow: Vec3,
    leashed: bool,
}

/// A fenced pen with its gate in the west fence, a handler on the mod's own walker and a cow that
/// walks as the game does, on its lead or to an order: it stops within a block of where it is sent.
struct Field {
    time: u64,
    /// Inner width of the pen, along the fence with the gate.
    size: i32,
    /// Inner blocks from the gate to the far fence.
    depth: i32,
    /// The height the pen's zone is marked at.
    zone_y: i32,
    second: Option<Second>,
    has_gate: bool,
    gate_open: bool,
    /// The last shut of the gate was a colonist's, not a player's.
    colonist_shut: bool,
    /// Where the cow was each time the gate swung shut.
    shut_at: Vec<Vec3>,
    walker: Walker,
    handler: Vec3,
    cow: Vec3,
    cow_step: Option<Pos>,
    cow_speed: f64,
    /// A stretched lead stops pulling in a cow from 4 blocks to this far behind, short of the pen.
    rests_at: f64,
    /// The cow balks once it is this far east.
    balks_at: f64,
    loaded: bool,
    leashed: bool,
    /// The walk order it is following, and every order it was given.
    order: Option<Pos>,
    orders: Vec<Pos>,
    /// Ignores walk orders.
    deaf: bool,
    /// Walks away from the pen when ordered.
    contrary: bool,
    moved: Vec<Vec3>,
    apart: f64,
    /// Gate blocks side by side, the walker's own at `GATE` and the rest south of it.
    wide: i32,
    /// The others standing open now, and any ever opened.
    open_extra: HashSet<Pos>,
    beside: HashSet<Pos>,
    width: f32,
    /// On its lead the cow is a box pulled straight at the handler, as the game's leash pulls it.
    body: bool,
    /// Nothing moves it by hand either.
    no_push: bool,
    /// Ways the walker reports once, besides those it holds.
    handed: Vec<Pos>,
}

/// One of the gate blocks beside `GATE` in a gateway `wide` blocks across.
fn extra_gate(p: Pos, wide: i32) -> bool {
    p[0] == GATE[0] && p[1] == GATE[1] && (1..wide).contains(&(p[2] - GATE[2]))
}

/// [`cell_at`] with the rest of a wide gateway, each block a gate like the first.
fn cell_in(p: Pos, pen: (i32, i32), has_gate: bool, open: bool, (wide, extra): (i32, &HashSet<Pos>), for_animal: bool) -> Cell {
    if extra_gate(p, wide) {
        cell_at(GATE, pen, true, extra.contains(&p), for_animal)
    } else {
        cell_at(p, pen, has_gate, open, for_animal)
    }
}

fn centre(p: Pos) -> Vec3 {
    [
        f64::from(p[0]) + 0.5,
        f64::from(p[1]),
        f64::from(p[2]) + 0.5,
    ]
}

fn flat(a: Vec3, b: Vec3) -> f64 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

fn toward(from: Vec3, to: Vec3, step: f64) -> Vec3 {
    let d = flat(from, to);
    if d <= step {
        to
    } else {
        [
            from[0] + (to[0] - from[0]) / d * step,
            from[1],
            from[2] + (to[2] - from[2]) / d * step,
        ]
    }
}

fn cell_at(
    p: Pos,
    (size, depth): (i32, i32),
    has_gate: bool,
    open: bool,
    for_animal: bool,
) -> Cell {
    let fence = Cell {
        kind: Kind::Plain,
        solid: Some((0.0, 1.5)),
        shut: false,
    };
    if p[1] < 64 {
        return Cell {
            kind: Kind::Plain,
            solid: Some((0.0, 1.0)),
            shut: false,
        };
    }
    let low = 1 - size / 2;
    let (west, east, north, south) = (-1, depth, low - 1, low + size);
    let on_ring = p[1] == 64
        && (((p[0] == west || p[0] == east) && (north..=south).contains(&p[2]))
            || ((p[2] == north || p[2] == south) && (west..=east).contains(&p[0])));
    if !on_ring {
        Cell::AIR
    } else if p == GATE && has_gate {
        match (open, for_animal) {
            (false, true) => fence,
            _ => Cell {
                kind: Kind::Gate,
                solid: None,
                shut: !open,
            },
        }
    } else {
        fence
    }
}

impl Field {
    fn new(size: i32) -> Field {
        Field::shaped(size, size)
    }

    fn shaped(size: i32, depth: i32) -> Field {
        Field {
            time: 0,
            size,
            depth,
            zone_y: 64,
            second: None,
            has_gate: true,
            gate_open: false,
            colonist_shut: false,
            shut_at: Vec::new(),
            walker: Walker::default(),
            handler: [-6.5, 64.0, 1.5],
            cow: [-8.5, 64.0, 1.5],
            cow_step: None,
            cow_speed: 0.2,
            rests_at: 0.0,
            balks_at: f64::INFINITY,
            loaded: true,
            leashed: false,
            order: None,
            orders: Vec::new(),
            deaf: false,
            contrary: false,
            moved: Vec::new(),
            apart: 0.0,
            wide: 1,
            open_extra: HashSet::new(),
            beside: HashSet::new(),
            width: 0.9,
            body: false,
            no_push: false,
            handed: Vec::new(),
        }
    }

    fn zone(&self) -> Zone {
        let low = 1 - self.size / 2;
        Zone::new(
            1,
            ZoneKind::Pasture,
            [0, self.zone_y, low],
            [self.depth - 1, self.zone_y, low + self.size - 1],
        )
    }

    /// On the floor inside the fence, whatever height the zone is marked at.
    fn in_pen(&self, p: Vec3) -> bool {
        let low = f64::from(1 - self.size / 2);
        (0.0..f64::from(self.depth)).contains(&p[0])
            && (low..low + f64::from(self.size)).contains(&p[2])
    }

    fn set_gate(&mut self, open: bool) {
        if self.gate_open && !open {
            self.shut_at.push(self.cow);
        }
        self.gate_open = open;
    }

    fn cow_creature(&self) -> Creature {
        Creature {
            handle: handle_of(COW),
            kind: "minecraft:cow".into(),
            pos: self.cow,
            tamed: true,
            owner: Some(Owner::Colony(1)),
            ..Default::default()
        }
    }

    fn cell(&self, p: Pos, for_animal: bool) -> Cell {
        let pen = (self.size, self.depth);
        cell_in(p, pen, self.has_gate, self.gate_open, (self.wide, &self.open_extra), for_animal)
    }

    /// The point two short of the holder, when the leash walks it at all.
    fn lead_target(&self) -> Option<Pos> {
        let d = flat(self.cow, self.handler);
        (d > 2.0).then(|| block_of(toward(self.cow, self.handler, d - 2.0)))
    }

    /// Whether the cow's box at `p` reaches into a fence or a shut gate.
    fn collides(&self, p: Vec3) -> bool {
        let half = f64::from(self.width) / 2.0;
        let cells = |mid: f64| (mid - half + 1e-6).floor() as i32..=(mid + half - 1e-6).floor() as i32;
        cells(p[0]).any(|x| cells(p[2]).any(|z| self.cell([x, 64, z], true).solid.is_some()))
    }

    /// Pulled in a straight line until within two blocks.
    fn drag_cow(&mut self) {
        if flat(self.cow, self.handler) > 2.0 {
            self.push_cow(toward(self.cow, self.handler, self.cow_speed));
        }
    }

    /// Moves the cow's box to `next`; a blocked axis stays, the other slides.
    fn push_cow(&mut self, next: Vec3) {
        for axis in [0, 2] {
            let mut to = self.cow;
            to[axis] = next[axis];
            if !self.collides(to) {
                self.cow = to;
            }
        }
    }

    fn step_cow(&mut self) {
        if !self.loaded || self.cow[0] >= self.balks_at {
            return;
        }
        if self.body && self.leashed {
            self.drag_cow();
            return;
        }
        if self.leashed {
            self.order = None;
            let behind = flat(self.cow, self.handler);
            if self.cow[0] < -3.0 && behind > 4.0 && behind <= self.rests_at {
                self.cow_step = None;
                return;
            }
        }
        if self.cow_step.is_none() {
            let target = if self.leashed {
                self.lead_target()
            } else {
                self.order
            };
            // The game's walk ends within a block of its target.
            let target = target.filter(|&t| manhattan(block_of(self.cow), t) > 1);
            let path = target.and_then(|t| pathing::find(&|p| self.cell(p, true), self.cow, t));
            self.cow_step = path.and_then(|path| path.nodes.get(1).copied());
        }
        let Some(node) = self.cow_step else { return };
        if (node == GATE && !self.gate_open) || (extra_gate(node, self.wide) && !self.open_extra.contains(&node)) {
            self.cow_step = None;
            return;
        }
        self.cow = toward(self.cow, centre(node), self.cow_speed);
        if flat(self.cow, centre(node)) < 0.01 {
            self.cow_step = None;
        }
    }
}

impl World for Field {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        match &self.second {
            Some(other) if other.colonist == c => Some(other.handler),
            _ => Some(self.handler),
        }
    }
    fn walk_to(&mut self, _c: ColonistId, target: Pos, _speed: f64) {
        let (pen, gate, open) = ((self.size, self.depth), self.has_gate, self.gate_open);
        let (wide, extra) = (self.wide, self.open_extra.clone());
        let read = move |p| cell_in(p, pen, gate, open, (wide, &extra), false);
        let (order, doors) = self.walker.drive(&read, self.handler, target, self.time);
        for (p, open) in doors {
            if p == GATE {
                self.set_gate(open);
            } else if extra_gate(p, self.wide) {
                if open { self.open_extra.insert(p); } else { self.open_extra.remove(&p); }
            }
        }
        if let Order::Follow(nodes) = order {
            if let Some(&node) = nodes
                .iter()
                .find(|&&n| flat(self.handler, centre(n)) > 0.05)
            {
                let next = toward(self.handler, centre(node), 0.25);
                let into = block_of(next);
                if (into != GATE || self.gate_open) && (!extra_gate(into, self.wide) || self.open_extra.contains(&into)) {
                    self.handler = next;
                }
            }
        }
    }
    fn walk_progress(&self, _c: ColonistId) -> Option<u64> {
        self.walker.progressed()
    }
    fn step_to(&mut self, _c: ColonistId, at: Vec3) {
        self.handler = toward(self.handler, at, 0.25);
    }
    fn step_animal(&mut self, _handle: u64, at: Vec3) {
        if !self.no_push {
            self.push_cow(toward(self.cow, at, 0.1));
        }
    }
    fn walk_cell(&self, p: Pos) -> Option<Cell> {
        Some(self.cell(p, false))
    }
    fn stop(&mut self, _c: ColonistId) {
        let ways = self.walker.release(self.handler);
        self.walker = Walker::default();
        if ways.contains(&GATE) {
            self.set_gate(false);
        }
    }
    fn take_opened_ways(&mut self, c: ColonistId) -> Vec<Pos> {
        // The one walker here is the first handler's.
        if self
            .second
            .as_ref()
            .is_some_and(|other| other.colonist == c)
        {
            return Vec::new();
        }
        let (pen, gate, open) = ((self.size, self.depth), self.has_gate, self.gate_open);
        let (wide, extra) = (self.wide, self.open_extra.clone());
        let mut ways = self.walker
            .hand_over(&move |p| cell_in(p, pen, gate, open, (wide, &extra), false));
        ways.append(&mut self.handed);
        ways
    }
    fn shut_by_colonist(&self, p: Pos) -> bool {
        p == GATE && !self.gate_open && self.colonist_shut
    }

    fn shut_way(&mut self, p: Pos) -> bool {
        if p == GATE {
            self.set_gate(false);
        }
        self.open_extra.remove(&p);
        true
    }
    fn open_way(&mut self, p: Pos) -> bool {
        if p == GATE {
            self.set_gate(true);
        } else if extra_gate(p, self.wide) {
            self.open_extra.insert(p);
            self.beside.insert(p);
        }
        true
    }
    fn property(&self, p: Pos, key: &str) -> Option<String> {
        if !((p == GATE && self.has_gate) || extra_gate(p, self.wide)) {
            return None;
        }
        match key {
            "facing" => Some("east".into()),
            "open" => Some((if p == GATE { self.gate_open } else { self.open_extra.contains(&p) }).to_string()),
            "in_wall" => Some("false".into()),
            _ => None,
        }
    }
    fn animal_hitbox(&self, _handle: u64) -> Option<[f32; 2]> {
        Some([self.width, 1.4])
    }
    fn creature_pos(&self, handle: u64) -> Option<Vec3> {
        match &self.second {
            Some(other) if handle == handle_of(OTHER) => Some(other.cow),
            _ => self.loaded.then_some(self.cow),
        }
    }
    fn walk_animal(&mut self, _handle: u64, to: Pos) {
        self.orders.push(to);
        // On a lead the game resets its path every tick, so an order does nothing.
        if !self.leashed && !self.deaf {
            self.order = Some(if self.contrary { [-6, 64, 1] } else { to });
        }
    }
    fn holds_lead(&self, _c: ColonistId, handle: u64) -> bool {
        match &self.second {
            Some(other) if handle == handle_of(OTHER) => other.leashed,
            _ => self.leashed,
        }
    }
    fn leash_animal(&mut self, _c: ColonistId, handle: u64, on: bool) -> Result<(), Reason> {
        match &mut self.second {
            Some(other) if handle == handle_of(OTHER) => other.leashed = on,
            _ => self.leashed = on,
        }
        Ok(())
    }
    fn place_colonist(&mut self, _c: ColonistId, at: Vec3) {
        self.moved.push(at);
    }
    fn animal_def(&self, _kind: &str) -> Option<AnimalDef> {
        Some(AnimalDef {
            pen: Some(true),
            ..Default::default()
        })
    }
    fn block(&self, p: Pos) -> BlockView {
        if p[1] < 64 {
            BlockView::Block {
                id: "minecraft:stone".into(),
                mature: false,
            }
        } else {
            BlockView::Air
        }
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(
        &mut self,
        _c: ColonistId,
        _from: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(
        &mut self,
        _c: ColonistId,
        _to: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(
        &mut self,
        _c: ColonistId,
        _pos: Pos,
        _item: &str,
        _yaw: Option<f32>,
        _props: &[(String, String)],
    ) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

fn camp_with_cow(w: &Field) -> Camp {
    let mut camp = Camp::new(1, "Ranch", [0, 64, 0]);
    camp.colony_id = 1;
    camp.rt.animal_rules.animals = true;
    camp.enlist(100, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.zones.push(w.zone());
    camp.herd.push(HerdAnimal {
        uuid: COW,
        kind: "minecraft:cow".into(),
        name: String::new(),
        pos: block_of(w.cow),
        marks: Marks::default(),
        pen: Some(1),
        data: AnimalData {
            owner: Some(Owner::Colony(1)),
            ..Default::default()
        },
        ..Default::default()
    });
    camp.rt.tamed_animals = vec![w.cow_creature()];
    camp
}

fn rope_key() -> JobKey {
    JobKey::Rope {
        target: handle_of(COW),
        pen: 1,
    }
}

/// Plans and stages the real rope job for the stray cow.
fn roping(w: &Field) -> Camp {
    let mut camp = camp_with_cow(w);
    let mut board = Vec::new();
    pens::plan(&camp, w, &mut board);
    let job = board.pop().expect("a stray cow is roped");
    let mut stages = Vec::new();
    pens::stage(
        &mut camp,
        0,
        &job,
        w,
        &Counts::new(),
        &mut stages,
        &mut Vec::new(),
    )
    .unwrap();
    camp.colonists[0].task = Some(Task::new(TaskKind::Job(job.key), stages, Vec::new(), 0));
    camp
}

fn tick(camp: &mut Camp, w: &mut Field) {
    w.time += 1;
    if w.loaded && camp.rt.dead_animals.is_empty() {
        camp.rt.tamed_animals = vec![w.cow_creature()];
    }
    let now = w.time;
    leading::tick(camp, w, now);
    if camp.colonists[0].task.is_some() {
        let pos = w.handler;
        camp.run_stage(0, w, pos, now);
    }
    w.step_cow();
    if w.leashed {
        w.apart = w.apart.max(flat(w.handler, w.cow));
    }
}

fn until_done(camp: &mut Camp, w: &mut Field, limit: u64) {
    while camp.colonists[0].task.is_some() {
        assert!(
            w.time < limit,
            "still at it: handler {:?}, cow {:?}, gate open {}",
            w.handler,
            w.cow,
            w.gate_open
        );
        tick(camp, w);
    }
    // A lead whose own stage gave up is taken off at the camp's next tick.
    tick(camp, w);
}

/// Past the time a gate waits for whoever stands in it.
fn wait_out_the_doorway(camp: &mut Camp, w: &mut Field) {
    for _ in 0..leading::LINGER_TICKS {
        tick(camp, w);
    }
}

fn assert_penned(camp: &Camp, w: &Field) {
    assert!(w.in_pen(w.cow), "cow left outside at {:?}", w.cow);
    assert!(!w.gate_open, "the pen is left open");
    assert!(!w.leashed, "the lead stays on");
    assert!(camp.leads.is_empty(), "{:?}", camp.leads);
    assert!(camp.rt.backoff.is_empty(), "{:?}", camp.rt.backoff);
    assert!(w.moved.is_empty(), "nobody is teleported");
    assert!(
        w.shut_at.iter().all(|cow| cow[0] > 0.0),
        "shut in front of the cow: {:?}",
        w.shut_at
    );
}

#[test]
fn a_cow_is_led_through_the_gate_into_the_pen_and_the_gate_is_shut() {
    for size in [3, 4, 5, 7] {
        let mut w = Field::new(size);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        assert_penned(&camp, &w);
        assert!(
            !w.shut_at.is_empty(),
            "size {size}: the gate was opened and shut"
        );
    }
}

#[test]
fn a_pen_one_or_two_deep_gets_the_animal_walked_in() {
    for (size, depth) in [(2, 2), (3, 1), (3, 2), (5, 2)] {
        let mut w = Field::shaped(size, depth);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        // There is so little room that the handler may still be in the doorway.
        wait_out_the_doorway(&mut camp, &mut w);
        assert_penned(&camp, &w);
        assert!(!w.orders.is_empty(), "{size} x {depth}: ordered in");
    }
}

#[test]
fn an_order_the_animal_does_not_obey_ends_the_job_and_shuts_the_gate() {
    for contrary in [false, true] {
        let mut w = Field::new(3);
        (w.deaf, w.contrary) = (!contrary, contrary);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        assert!(!w.in_pen(w.cow));
        assert!(!w.gate_open && !w.leashed && camp.leads.is_empty());
        assert!(w.moved.is_empty());
        assert_eq!(
            camp.rt.backoff.get(&rope_key()).map(|(_, why)| why.clone()),
            Some(Reason::NoPath)
        );
        // One that walks off is given up at once; one that stands is told again and again.
        let orders = w.orders.len();
        assert!(
            if contrary {
                (1..=3).contains(&orders)
            } else {
                orders >= 8
            },
            "contrary {contrary}: {orders} orders"
        );
    }
}

#[test]
fn a_one_block_pen_has_no_room_and_fails_cleanly() {
    let mut w = Field::new(1);
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 900);
    assert!(!w.in_pen(w.cow));
    // The only cell is beside the gate, and the handler is still in the doorway.
    assert_eq!(block_of(w.handler), GATE);
    assert!(w.gate_open && !w.leashed, "shut on the handler");
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(!w.gate_open && camp.leads.is_empty());
    assert!(w.moved.is_empty() && w.orders.is_empty());
    assert_eq!(
        camp.rt.backoff.get(&rope_key()).map(|(_, why)| why.clone()),
        Some(Reason::NoPath)
    );
}

#[test]
fn a_pen_marked_on_its_ground_or_in_the_air_above_gets_the_animal_once() {
    for zone_y in [63, 64] {
        for size in [3, 7] {
            let mut w = Field::new(size);
            w.zone_y = zone_y;
            let mut camp = roping(&w);
            until_done(&mut camp, &mut w, 900);
            assert_penned(&camp, &w);
            let mut board = Vec::new();
            pens::plan(&camp, &w, &mut board);
            assert!(
                board.is_empty(),
                "zone y {zone_y}, size {size}: roped again"
            );
        }
    }
}

/// A second handler with its own animal outside, standing in the gate the first one holds.
fn second_in_the_gate(camp: &mut Camp, w: &mut Field) -> ColonistId {
    while !(w.gate_open && w.handler[0] > 0.5 && w.cow[0] < -1.0) {
        assert!(w.time < 400, "{:?} {:?}", w.handler, w.cow);
        tick(camp, w);
    }
    camp.enlist(101, "Bo", 0);
    let bo = camp.colonists[1].id;
    let animal = handle_of(OTHER);
    let spot = [2, 64, 1];
    let stages = vec![Stage::timed(
        spot,
        Action::Unleash {
            target: animal,
            pen: 1,
        },
        10,
    )];
    let job = TaskKind::Job(JobKey::Rope {
        target: animal,
        pen: 1,
    });
    camp.colonists[1].task = Some(Task::new(job, stages, Vec::new(), w.time));
    let at = centre(GATE);
    w.second = Some(Second {
        colonist: bo,
        handler: at,
        cow: [-3.5, 64.0, 1.5],
        leashed: true,
    });
    let now = w.time;
    leading::before_stage(camp, 1, w, at, now);
    // And on into the pen, ahead of its animal.
    w.second.as_mut().unwrap().handler = [2.5, 64.0, 2.5];
    bo
}

#[test]
fn a_gate_another_handler_has_gone_through_is_left_to_it() {
    for cancelled in [false, true] {
        let mut w = Field::new(7);
        let mut camp = roping(&w);
        let bo = second_in_the_gate(&mut camp, &mut w);
        until_done(&mut camp, &mut w, 900);
        assert!(w.in_pen(w.cow), "{:?}", w.cow);
        assert!(w.gate_open, "shut in front of the second animal");
        assert_eq!(camp.leads.len(), 1, "{:?}", camp.leads);
        assert_eq!(camp.leads[0].colonist, bo);
        if cancelled {
            camp.abort(1);
            tick(&mut camp, &mut w);
        } else {
            for x in [-0.5, 1.5] {
                w.second.as_mut().unwrap().cow = [x, 64.0, 1.5];
                tick(&mut camp, &mut w);
            }
        }
        assert!(!w.gate_open, "cancelled {cancelled}: the pen is left open");
    }
}

#[test]
fn a_second_handler_in_a_gate_found_open_does_not_shut_it_either() {
    let mut w = Field::new(7);
    (w.width, w.wide, w.body, w.gate_open) = (1.4, 2, true, true);
    let mut camp = roping(&w);
    second_in_the_gate(&mut camp, &mut w);
    until_done(&mut camp, &mut w, 900);
    camp.abort(1);
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(camp.leads.is_empty(), "{:?}", camp.leads);
    assert!(w.gate_open && w.open_extra.is_empty(), "{} {:?}", w.gate_open, w.open_extra);
}

#[test]
fn a_gate_is_not_shut_on_whoever_stands_in_it_until_they_have_had_time_to_leave() {
    // The animal stuck in the gateway: the job ends, the gate waits, then shuts all the same.
    let mut w = Field::new(7);
    w.balks_at = -0.6;
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 900);
    assert_eq!(block_of(w.cow), GATE);
    assert!(w.gate_open && !w.leashed, "shut on the animal");
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(!w.gate_open && camp.leads.is_empty(), "left open for good");

    // Cancelled with the handler in the gateway: shut as soon as it is out.
    let mut w = Field::new(7);
    let mut camp = roping(&w);
    while !(w.gate_open && block_of(w.handler) == GATE) {
        assert!(w.time < 400, "{:?}", w.handler);
        tick(&mut camp, &mut w);
    }
    camp.abort(0);
    tick(&mut camp, &mut w);
    assert!(w.gate_open && !w.leashed, "shut on the handler");
    w.handler = [1.5, 64.0, 1.5];
    tick(&mut camp, &mut w);
    assert!(!w.gate_open && camp.leads.is_empty());
}

#[test]
fn the_handler_waits_for_a_slow_animal() {
    let mut w = Field::new(7);
    w.cow_speed = 0.08;
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 1500);
    assert_penned(&camp, &w);
    assert!(w.apart < 7.0, "the lead was stretched to {}", w.apart);
}

#[test]
fn a_cow_that_rests_just_short_of_caught_up_does_not_hold_the_handler_for_good() {
    let mut w = Field::new(7);
    (w.cow_speed, w.rests_at) = (0.08, 4.2);
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 1500);
    assert_penned(&camp, &w);
}

#[test]
fn an_animal_that_will_not_follow_ends_the_job_shuts_the_gate_and_rests() {
    // Balking at the gate, and half way there where the handler has to wait for it.
    for balks_at in [-1.6, -5.0] {
        let mut w = Field::new(7);
        w.balks_at = balks_at;
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        assert!(!w.in_pen(w.cow));
        assert!(
            !w.gate_open && !w.leashed && camp.leads.is_empty(),
            "gate {}, leash {}",
            w.gate_open,
            w.leashed
        );
        let (retry, why) = camp
            .rt
            .backoff
            .get(&rope_key())
            .expect("not tried again at once");
        assert!(*retry > w.time + LET_IN_TICKS / 2);
        assert_eq!(*why, Reason::NoPath);
    }
}

#[test]
fn a_pen_without_a_gate_fails_without_moving_the_handler_inside() {
    let mut w = Field::new(5);
    w.has_gate = false;
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 900);
    assert!(!w.in_pen(w.handler), "handler at {:?}", w.handler);
    assert!(w.moved.is_empty() && !w.leashed && camp.leads.is_empty());
    assert_eq!(
        camp.rt.backoff.get(&rope_key()).map(|(_, why)| why.clone()),
        Some(Reason::NoPath)
    );
}

#[test]
fn every_way_of_ending_a_lead_shuts_the_gate() {
    type End = fn(&mut Camp, &mut Field);
    let endings: [(&str, End); 6] = [
        ("cancelled", |camp, _| camp.abort(0)),
        ("lead broken", |_, w| w.leashed = false),
        ("animal dead", |camp, w| {
            let mut body = w.cow_creature();
            body.corpse = true;
            camp.rt.tamed_animals.clear();
            camp.rt.dead_animals = vec![body];
        }),
        ("animal unloaded", |camp, w| {
            w.loaded = false;
            camp.rt.tamed_animals.clear();
        }),
        ("colonist downed", |camp, _| {
            camp.rt.downed.push(camp.colonists[0].id)
        }),
        ("reloaded", |camp, _| {
            let saved = serde_json::to_value(&*camp).unwrap();
            *camp = serde_json::from_value(saved).unwrap();
        }),
    ];
    for walking in [false, true] {
        for (name, end) in endings {
            // Once it is ordered in there is no lead left to break.
            if walking && name == "lead broken" {
                continue;
            }
            let mut w = Field::new(if walking { 3 } else { 7 });
            w.deaf = walking;
            let mut camp = roping(&w);
            // Until the handler is through and the cow still is not.
            let there = |camp: &Camp, w: &Field| {
                w.gate_open
                    && if walking {
                        camp.leads.iter().any(|l| l.walk.is_some())
                    } else {
                        w.handler[0] > 0.5 && w.cow[0] < -1.0
                    }
            };
            while !there(&camp, &w) {
                assert!(w.time < 400, "{name}: {:?} {:?}", w.handler, w.cow);
                tick(&mut camp, &mut w);
            }
            assert!(
                camp.leads
                    .iter()
                    .any(|l| l.gates.iter().any(|g| g.at == GATE)),
                "{name}: the gate is held"
            );
            end(&mut camp, &mut w);
            let now = w.time + 1;
            leading::tick(&mut camp, &mut w, now);
            assert!(
                !w.gate_open,
                "{name}, walking {walking}: the pen is left open"
            );
            assert!(!w.leashed, "{name}, walking {walking}: the lead stays on");
            assert!(camp.leads.is_empty(), "{name}: {:?}", camp.leads);
        }
    }
}

#[test]
fn a_pack_animal_is_led_out_and_let_go_at_home_with_the_gate_shut() {
    let mut w = Field::new(7);
    w.cow = [3.5, 64.0, 1.5];
    let mut camp = camp_with_cow(&w);
    let (home, out, animal) = (block_of(w.cow), [-7, 64, 1], handle_of(COW));
    let stages = vec![
        Stage::timed(home, Action::Leash { target: animal }, 10),
        Stage::timed(out, Action::Hold, 10),
        Stage::timed(
            home,
            Action::Unleash {
                target: animal,
                pen: 1,
            },
            10,
        ),
    ];
    camp.colonists[0].task = Some(Task::new(
        TaskKind::Job(JobKey::PackHaul { animal }),
        stages,
        Vec::new(),
        0,
    ));
    let mut went_out = false;
    while camp.colonists[0].task.is_some() {
        assert!(
            w.time < 1500,
            "handler {:?}, cow {:?}, gate {}",
            w.handler,
            w.cow,
            w.gate_open
        );
        tick(&mut camp, &mut w);
        if w.cow[0] < -2.0 && !w.gate_open {
            went_out = true;
        }
    }
    assert!(went_out, "the gate was shut once the animal was out");
    assert!(w.in_pen(w.cow), "left at {:?}", w.cow);
    assert!(!w.gate_open && !w.leashed && camp.leads.is_empty());
    assert!(camp.rt.backoff.is_empty(), "{:?}", camp.rt.backoff);
}

#[test]
fn held_gates_are_saved_shut_after_a_reload_and_old_saves_load() {
    let mut camp = Camp::new(1, "Save", [0, 64, 0]);
    let old = serde_json::to_value(&camp).unwrap();
    assert!(old.get("leads").is_none());
    assert!(
        serde_json::from_value::<Camp>(old)
            .unwrap()
            .leads
            .is_empty()
    );
    camp.enlist(100, "Ada", 0);
    let id = camp.colonists[0].id;
    let gate = HeldGate {
        at: GATE,
        x_axis: true,
        from: -1,
        entered: false,
        beside: None,
        keep: false,
        colonist_shut: false,
    };
    camp.leads.push(Lead {
        colonist: id,
        animal: handle_of(COW),
        since: 5,
        home: Some([2, 64, 1]),
        arrived: None,
        respot: 0,
        waiting: None,
        still: None,
        loose: false,
        freed: 3,
        halt: Some(([-0.5, 64.0, 1.5], 7)),
        walk: Some(WalkIn {
            since: 9,
            next: 19,
            pen: 1,
            to: [2, 64, 0],
            outside: 0.5,
        }),
        gates: vec![gate],
        via: Some(Via {
            gate: GATE,
            front: [3.0, 64.0, 1.5],
            past: [-3.0, 64.0, 1.5],
            through: true,
            push: true,
            since: 8,
        }),
    });
    let mut saved = serde_json::to_value(&camp).unwrap();
    let mut back: Camp = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back.leads, camp.leads);
    let lead = saved["leads"][0].as_object_mut().unwrap();
    for field in ["halt", "walk", "freed", "via"] {
        assert!(lead.remove(field).is_some(), "{field}");
    }
    let older: Camp = serde_json::from_value(saved).unwrap();
    assert!(older.leads[0].halt.is_none() && older.leads[0].walk.is_none() && older.leads[0].via.is_none());
    let mut w = Field::new(5);
    (w.gate_open, w.leashed) = (true, true);
    leading::tick(&mut back, &mut w, 100);
    assert!(!w.gate_open && !w.leashed && back.leads.is_empty());
}

#[test]
fn a_cow_opens_only_the_gate_it_is_led_through_however_wide_the_gateway() {
    for wide in [1, 2, 3] {
        let mut w = Field::new(5);
        w.wide = wide;
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        assert_penned(&camp, &w);
        assert!(w.beside.is_empty(), "{wide} wide: {:?}", w.beside);
    }
}

#[test]
fn an_animal_wider_than_a_gate_gets_those_beside_opened_and_all_are_shut_after_it() {
    for (width, wide, beside) in [(1.4, 2, 1), (1.4, 3, 1), (2.5, 3, 2)] {
        let mut w = Field::new(5);
        (w.width, w.wide) = (width, wide);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        wait_out_the_doorway(&mut camp, &mut w);
        assert_penned(&camp, &w);
        assert_eq!(w.beside.len(), beside, "{width} through {wide}");
        assert!(w.open_extra.is_empty(), "{width} through {wide}: left open {:?}", w.open_extra);
    }
}

#[test]
fn a_gate_taken_before_the_lead_goes_on_is_widened_for_the_way_back() {
    // The animal stands just inside: the handler comes through one gate to rope it, then leads it out.
    for (width, wide) in [(1.4, 2), (2.5, 3)] {
        let mut w = Field::new(9);
        (w.width, w.wide, w.body, w.cow) = (width, wide, true, [2.5, 64.0, 1.5]);
        let mut camp = camp_with_cow(&w);
        let (start, out, animal) = (block_of(w.cow), [-7, 64, 1], handle_of(COW));
        let stages = vec![
            Stage::timed(start, Action::Leash { target: animal }, 10),
            Stage::timed(out, Action::Hold, 10),
            Stage::timed(out, Action::Unleash { target: animal, pen: 1 }, 10),
        ];
        camp.colonists[0].task = Some(Task::new(
            TaskKind::Job(JobKey::PackHaul { animal }),
            stages,
            Vec::new(),
            0,
        ));
        until_done(&mut camp, &mut w, 1500);
        assert!(w.cow[0] + f64::from(width) / 2.0 <= 0.0, "{width}: still inside at {:?}", w.cow);
        assert_eq!(w.beside.len(), wide as usize - 1, "{width}: the gates beside were not opened");
        wait_out_the_doorway(&mut camp, &mut w);
        assert!(!w.gate_open && w.open_extra.is_empty(), "{width}: left open {:?}", w.open_extra);
        assert!(camp.rt.backoff.is_empty(), "{width}: {:?}", camp.rt.backoff);
    }
}

/// Ropes the cow inside the pen and lets it go at `spot`.
fn hauling(w: &Field, spot: Pos) -> Camp {
    let mut camp = camp_with_cow(w);
    let animal = handle_of(COW);
    let stages = vec![
        Stage::timed(block_of(w.cow), Action::Leash { target: animal }, 10),
        Stage::timed(spot, Action::Unleash { target: animal, pen: 1 }, 10),
    ];
    let job = TaskKind::Job(JobKey::PackHaul { animal });
    camp.colonists[0].task = Some(Task::new(job, stages, Vec::new(), 0));
    camp
}

#[test]
fn a_gate_is_widened_once_the_handler_is_through_it_wherever_the_spot_is() {
    // The spot is past the far fence, on the animal's side of the gate's line: the way there is out and round.
    let mut w = Field::new(7);
    (w.width, w.wide, w.body, w.cow) = (1.4, 2, true, [2.5, 64.0, 1.5]);
    let mut camp = hauling(&w, [10, 64, 1]);
    while w.cow[0] + 0.7 > 0.0 {
        assert!(w.time < 900, "never out of the pen: {:?}", w.cow);
        tick(&mut camp, &mut w);
    }
    // This world's lead is a straight pull, which catches on a corner: round the pen the cow walks itself.
    w.body = false;
    until_done(&mut camp, &mut w, 2000);
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(!w.in_pen(w.cow) && w.cow[0] > 7.0, "not brought round: {:?}", w.cow);
    assert_eq!(w.beside.len(), 1, "the gate beside was not opened");
    assert!(!w.gate_open && w.open_extra.is_empty() && camp.rt.backoff.is_empty(), "{:?}", camp.rt.backoff);
}

#[test]
fn a_gate_the_animal_need_not_pass_is_not_widened() {
    // The handler comes out of the pen for a stray and takes it farther off.
    let mut w = Field::new(5);
    (w.width, w.wide, w.body, w.handler) = (1.4, 2, true, [2.5, 64.0, 1.5]);
    let mut camp = hauling(&w, [-14, 64, 1]);
    until_done(&mut camp, &mut w, 900);
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(w.cow[0] < -10.0, "{:?}", w.cow);
    assert!(w.beside.is_empty() && !w.gate_open && camp.rt.backoff.is_empty(), "{:?}", w.beside);
}

#[test]
fn a_handler_inside_the_pen_fetches_a_wide_stray_in_through_the_widened_gate() {
    let mut w = Field::new(5);
    (w.width, w.wide, w.body, w.handler) = (1.4, 2, true, [2.5, 64.0, 1.5]);
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 900);
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(w.in_pen(w.cow) && !w.gate_open && w.open_extra.is_empty(), "{:?} {:?}", w.cow, w.open_extra);
    assert_eq!(w.beside.len(), 1);
}

#[test]
fn a_gate_found_open_in_a_wide_animals_way_is_widened_and_stays_open() {
    // Led in from outside, and led out from inside after coming in through the open gate.
    for inside in [false, true] {
        let mut w = Field::new(5);
        (w.width, w.wide, w.body, w.gate_open) = (1.4, 2, true, true);
        let mut camp = if inside {
            w.cow = [2.5, 64.0, 1.5];
            hauling(&w, [-7, 64, 1])
        } else {
            roping(&w)
        };
        until_done(&mut camp, &mut w, 900);
        wait_out_the_doorway(&mut camp, &mut w);
        assert_eq!(w.in_pen(w.cow), !inside, "inside {inside}: {:?}", w.cow);
        assert_eq!(w.beside.len(), 1, "inside {inside}: the gate beside was not opened");
        assert!(w.open_extra.is_empty() && camp.leads.is_empty(), "inside {inside}: {:?}", w.open_extra);
        assert!(w.gate_open, "inside {inside}: shut a gate somebody else left open");
        assert!(camp.rt.backoff.is_empty(), "inside {inside}: {:?}", camp.rt.backoff);
    }
}

#[test]
fn a_gate_found_open_then_opened_again_by_the_handler_is_shut_after_it() {
    // Somebody shut it and the handler's walk opened it: reported while leading, or only as the job ends.
    for ended in [false, true] {
        let mut w = Field::new(5);
        (w.width, w.wide, w.body, w.gate_open) = (1.4, 2, true, true);
        let mut camp = roping(&w);
        while !camp.leads.iter().any(|l| l.gates.iter().any(|g| g.keep)) {
            assert!(w.time < 900, "never held");
            tick(&mut camp, &mut w);
        }
        w.handed = vec![GATE];
        if ended {
            camp.abort(0);
        }
        until_done(&mut camp, &mut w, 900);
        wait_out_the_doorway(&mut camp, &mut w);
        assert!(!w.gate_open && w.open_extra.is_empty(), "ended {ended}: {} {:?}", w.gate_open, w.open_extra);
        assert!(camp.leads.is_empty(), "ended {ended}: {:?}", camp.leads);
    }
}

#[test]
fn a_gate_shut_between_the_handler_and_the_animal_is_opened_again() {
    // Someone else stopped in the gate and left it open. Their delayed shut falls behind the handler.
    let mut w = Field::new(5);
    (w.gate_open, w.colonist_shut) = (true, true);
    let mut camp = roping(&w);
    while !(w.handler[0] > 0.5 && w.cow[0] < -1.5) {
        assert!(w.time < 900, "never between them: {:?} {:?}", w.handler, w.cow);
        tick(&mut camp, &mut w);
    }
    w.set_gate(false);
    until_done(&mut camp, &mut w, 900);
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(w.in_pen(w.cow) && camp.leads.is_empty(), "{:?} {:?}", w.cow, camp.leads);
    assert!(camp.rt.backoff.is_empty(), "{:?}", camp.rt.backoff);
    assert!(!w.gate_open, "the handler shuts what it had to open again");
}

#[test]
fn a_gate_a_player_shut_or_far_from_the_doorway_stays_shut() {
    // A player's shut, then a colonist's with both of them well to the side of the gate.
    for (colonist, aside) in [(false, 0.0), (true, 8.0)] {
        let mut w = Field::new(5);
        w.gate_open = true;
        let mut camp = roping(&w);
        while !(w.handler[0] > 0.5 && w.cow[0] < -1.5) {
            assert!(w.time < 900, "never between them: {:?} {:?}", w.handler, w.cow);
            tick(&mut camp, &mut w);
        }
        w.colonist_shut = colonist;
        w.set_gate(false);
        w.handler[2] += aside;
        w.cow[2] += aside;
        tick(&mut camp, &mut w);
        assert!(!w.gate_open, "colonist {colonist}, {aside} to the side: opened again");
    }
}

#[test]
fn a_gate_that_stood_open_beside_the_way_is_left_open() {
    let mut w = Field::new(5);
    (w.width, w.wide) = (1.4, 2);
    let beside = [GATE[0], GATE[1], GATE[2] + 1];
    w.open_extra.insert(beside);
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 900);
    wait_out_the_doorway(&mut camp, &mut w);
    assert!(w.in_pen(w.cow) && !w.gate_open && camp.leads.is_empty(), "{:?} {:?}", w.cow, camp.leads);
    assert!(w.open_extra.contains(&beside), "shut a gate somebody else left open");
}

#[test]
fn open_cells_beside_a_short_row_count_as_room() {
    // Four gates and, past the end of this short fence, open ground: a 4 wide body is not told the gate is narrow.
    let mut w = Field::new(5);
    (w.width, w.wide) = (4.0, 4);
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 900);
    let why = camp.rt.backoff.get(&rope_key()).map(|(_, why)| why.clone());
    assert!(!matches!(why, Some(Reason::GateTooNarrow(_))), "{why:?}");
}

#[test]
fn gates_far_along_the_row_stay_open_while_the_animal_is_still_coming() {
    let mut w = Field::new(5);
    (w.width, w.wide) = (4.0, 5);
    let mut camp = roping(&w);
    while w.beside.is_empty() {
        assert!(w.time < 900, "never widened");
        tick(&mut camp, &mut w);
    }
    for _ in 0..3 {
        tick(&mut camp, &mut w);
        assert_eq!(w.open_extra.len(), 4, "shut before the animal came: {:?}", w.open_extra);
    }
    until_done(&mut camp, &mut w, 900);
    wait_out_the_doorway(&mut camp, &mut w);
    assert_penned(&camp, &w);
    assert!(w.open_extra.is_empty(), "left open {:?}", w.open_extra);
}

#[test]
fn a_wide_body_on_the_lead_gets_through_the_middle_of_the_gateway() {
    // (width, gates in the row): an odd row, an even one, and one wider than the animal needs.
    for (width, wide) in [(4.0, 5), (3.5, 4), (1.4, 2), (2.5, 5)] {
        let mut w = Field::new(9);
        (w.width, w.wide, w.body) = (width, wide, true);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 1200);
        wait_out_the_doorway(&mut camp, &mut w);
        assert!(w.in_pen(w.cow), "{width} through {wide}: left outside at {:?}", w.cow);
        assert!(!w.gate_open && w.open_extra.is_empty() && !w.leashed, "{width} through {wide}");
        assert!(camp.rt.backoff.is_empty(), "{width} through {wide}: {:?}", camp.rt.backoff);
        assert!(w.moved.is_empty(), "nobody is teleported");
    }
}

#[test]
fn a_wide_body_that_stalls_in_the_gateway_is_walked_the_rest_of_the_way_in() {
    // The game finds no path for a wide mob from the middle of a gateway: it moves neither on its lead nor to an
    // order once its own middle is past the fence line.
    for (width, wide) in [(4.0, 5), (3.5, 4)] {
        let mut w = Field::new(9);
        (w.width, w.wide, w.body, w.balks_at) = (width, wide, true, 0.0);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 1200);
        wait_out_the_doorway(&mut camp, &mut w);
        assert!(w.cow[0] - f64::from(width) / 2.0 >= 0.0, "{width} through {wide}: still in the gateway at {:?}", w.cow);
        assert!(!w.gate_open && w.open_extra.is_empty() && !w.leashed, "{width} through {wide}");
        assert!(camp.rt.backoff.is_empty(), "{width} through {wide}: {:?}", camp.rt.backoff);
        assert!(w.moved.is_empty(), "nobody is teleported");
    }
    // The control: with nothing to move it, the same animal is left in the gateway.
    let mut w = Field::new(9);
    (w.width, w.wide, w.body, w.balks_at, w.no_push) = (4.0, 5, true, 0.0, true);
    let mut camp = roping(&w);
    until_done(&mut camp, &mut w, 1200);
    assert!(w.cow[0] < 2.0, "{:?}", w.cow);
}

#[test]
fn a_gateway_with_fewer_gates_than_the_animal_is_wide_ends_the_job_saying_so() {
    // A body as wide as its whole gateway has no room to be off by anything, so it needs a gate more.
    for (width, wide) in [(1.4, 1), (2.5, 2), (4.0, 3), (4.0, 4)] {
        // A fence longer than the rows: no open cell beside one.
        let mut w = Field::new(9);
        (w.width, w.wide) = (width, wide);
        let mut camp = roping(&w);
        until_done(&mut camp, &mut w, 900);
        wait_out_the_doorway(&mut camp, &mut w);
        assert_eq!(
            camp.rt.backoff.get(&rope_key()).map(|(_, why)| why.clone()),
            Some(Reason::GateTooNarrow("minecraft:cow".into())),
            "{width} through {wide}"
        );
        assert!(!w.gate_open && w.open_extra.is_empty() && w.beside.is_empty(), "{width} through {wide}");
        assert!(!w.leashed && camp.leads.is_empty(), "{width} through {wide}: {:?}", camp.leads);
    }
}
