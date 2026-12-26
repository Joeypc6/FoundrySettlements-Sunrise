//! AI2: a colonist always gets itself out of a hole, a pit or a closed room, with or without a task.
//! Order: the planner's own way (doors, ladders, trapdoors, gates), a step dug or a block placed from
//! its own pack (repaired afterwards), a call for help, and last the nearest safe spot.

use std::cell::Cell as Flag;
use std::collections::{HashMap, HashSet};

use super::camp::{Camp, DirectOrder, Task, TaskKind, block_of, standable};
use super::jobs::{Action, Stage};
use super::pathing::{self, Cell, Kind};
use super::{BlockView, ColonistId, Pos, Vec3, World, short};
use crate::line;

/// Ticks between two looks at a colonist that is free, and at one that is trapped.
const CHECK_FREE: u64 = 200;
const CHECK_TRAPPED: u64 = 10;
const CHECK_UNKNOWN: u64 = 60;
/// How long a colonist must stay trapped before anything is done.
const CONFIRM: u64 = 40;
/// Ticks between two edits, and the budget of each step before the next one starts.
const ACT_GAP: u64 = 10;
const OWN_TICKS: u64 = 400;
const HELP_TICKS: u64 = 450;
const MAX_EDITS: usize = 12;
/// Cells looked at when planning, and edits tried per plan.
const SCAN: usize = 300;
const TRIES: usize = 96;
/// How far a worker reaches from its eyes, and how long a repair may wait.
const REACH: f64 = 4.5;
const REPAIR_TICKS: u64 = 3000;
/// How far a helper is looked for, and a safe spot.
const HELP_RANGE: f64 = 40.0;
const SPOT_RADIUS: i32 = 10;
const WALK: f64 = super::camp::SPEED;
/// Blocks a colonist places from its own pack, best first.
const FILL: [&str; 5] = [
    "minecraft:dirt",
    "minecraft:cobblestone",
    "minecraft:cobbled_deepslate",
    "minecraft:netherrack",
    "minecraft:stone",
];
const BED_TOP: f64 = 0.5625;
const FULL: [[f64; 6]; 1] = [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];

/// One block changed on the way out, and what to do to undo it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mark {
    pub at: Pos,
    /// The block dug there (`None` for a block placed).
    pub dug: Option<String>,
    pub before: Cell,
    pub actor: ColonistId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Own,
    Help {
        from: u64,
        helper: ColonistId,
        rim: Pos,
    },
}

#[derive(Clone, Debug)]
pub struct Case {
    pub first: u64,
    pub step: Step,
    pub last: u64,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Repair {
    pub marks: Vec<Mark>,
    pub since: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<u64>,
}

/// Runtime state: the next escape check and any active escape cases.
#[derive(Clone, Debug, Default)]
pub struct Rt {
    pub cases: HashMap<ColonistId, Case>,
    pub next: HashMap<ColonistId, u64>,
    pub repair_dirty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Free,
    Trapped,
    Buried,
    Unknown,
}

/// A block the way a walker meets it, from its id alone.
fn by_id(id: &str) -> Cell {
    let name = short(id);
    if name.ends_with("_bed") {
        return Cell {
            kind: Kind::Plain,
            solid: Some((0.0, BED_TOP)),
            shut: false,
        };
    }
    let open = name.contains("grass") && name != "grass_block"
        || [
            "flower",
            "torch",
            "sapling",
            "fern",
            "sign",
            "rail",
            "button",
            "pressure_plate",
            "lever",
            "tripwire",
            "poppy",
            "dandelion",
            "carpet",
        ]
        .iter()
        .any(|k| name.contains(k));
    if open {
        return Cell::AIR;
    }
    Cell::of(id, false, &FULL)
}

pub(crate) fn base(w: &dyn World, p: Pos) -> Cell {
    w.walk_cell(p).unwrap_or_else(|| match w.block(p) {
        BlockView::Unloaded => Cell::UNKNOWN,
        BlockView::Air => Cell::AIR,
        BlockView::Block { id, .. } => by_id(&id),
    })
}

fn up(p: Pos, by: i32) -> Pos {
    [p[0], p[1] + by, p[2]]
}

fn solid_cell(c: Cell) -> bool {
    c.solid.is_some_and(|(lo, hi)| hi > lo && hi >= 0.5) && c != Cell::UNKNOWN
}

/// Whether the colonist at `pos` can walk to any of `goals`.
pub fn judge(w: &dyn World, pos: Vec3, goals: &[Pos], strict: Option<pathing::Traversal>) -> Verdict {
    judge_with(w, &HashMap::new(), pos, goals, strict)
}

fn defer_for_horse_approach(verdict: Verdict, progressing: impl FnOnce() -> bool) -> bool {
    verdict == Verdict::Trapped && progressing()
}

#[cfg(test)]
#[test]
fn a_foot_escape_defers_only_a_trapped_verdict_with_a_certified_approach() {
    assert!(defer_for_horse_approach(Verdict::Trapped, || true));
    assert!(!defer_for_horse_approach(Verdict::Trapped, || false));
    for verdict in [Verdict::Unknown, Verdict::Buried, Verdict::Free] {
        assert!(!defer_for_horse_approach(verdict, || panic!("this verdict must retain its normal behavior")));
    }
}

#[cfg(test)]
#[test]
fn a_sealed_room_with_a_goal_at_the_colonists_feet_still_needs_escape() {
    let read = |p: Pos| if matches!(p, [0, 64..=65, 0]) { Cell::AIR } else { Cell::of("minecraft:stone", false, &FULL) };
    let here = [0.5, 64.0, 0.5];
    for strict in [None, Some(pathing::Traversal::default())] {
        let home = route(&read, here, [5, 64, 0], strict);
        assert_eq!(home, Verdict::Trapped);
        assert_eq!(route(&read, here, [0, 64, 0], strict), Verdict::Free);
        assert!(!defer_for_horse_approach(home, || false));
    }
}

/// A partial route can guide walking, but cannot prove an escape or justify editing terrain.
fn route(read: &dyn Fn(Pos) -> Cell, pos: Vec3, goal: Pos, strict: Option<pathing::Traversal>) -> Verdict {
    let (path, exhausted) = pathing::search(read, pos, goal, strict.unwrap_or_default());
    if strict.is_some() && exhausted {
        Verdict::Unknown
    } else if path.is_some() {
        Verdict::Free
    } else {
        Verdict::Trapped
    }
}

fn judge_with(w: &dyn World, over: &HashMap<Pos, Cell>, pos: Vec3, goals: &[Pos], strict: Option<pathing::Traversal>) -> Verdict {
    let unknown = Flag::new(false);
    let read = |p: Pos| {
        let c = over.get(&p).copied().unwrap_or_else(|| base(w, p));
        if c == Cell::UNKNOWN {
            unknown.set(true);
        }
        c
    };
    if pathing::start_cell(&read, pos).is_none() {
        let here = block_of(pos);
        let buried = solid_cell(read(here)) && solid_cell(read(up(here, 1)));
        return if buried && !unknown.get() {
            Verdict::Buried
        } else {
            Verdict::Unknown
        };
    }
    let mut known = false;
    for goal in goals {
        if matches!(w.block(*goal), BlockView::Unloaded) {
            continue;
        }
        known = true;
        match route(&read, pos, *goal, strict) {
            Verdict::Free => return Verdict::Free,
            Verdict::Unknown => unknown.set(true),
            _ => {}
        }
    }
    if known && !unknown.get() {
        Verdict::Trapped
    } else {
        Verdict::Unknown
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Dig(Vec<(Pos, String)>),
    Fill(Pos, String),
}

impl Edit {
    fn cells(&self) -> Vec<Pos> {
        match self {
            Edit::Dig(cells) => cells.iter().map(|(p, _)| *p).collect(),
            Edit::Fill(p, _) => vec![*p],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Score {
    Height(i32, i32),
    Out,
}

/// Ground that comes out by hand and goes back as it was.
fn soft(id: &str) -> bool {
    matches!(
        short(id),
        "dirt"
            | "grass_block"
            | "coarse_dirt"
            | "podzol"
            | "mycelium"
            | "rooted_dirt"
            | "sand"
            | "red_sand"
            | "mud"
            | "moss_block"
            | "netherrack"
            | "soul_sand"
            | "soul_soil"
    )
}

fn gravity(id: &str) -> bool {
    matches!(short(id), "sand" | "red_sand" | "gravel") || short(id).ends_with("concrete_powder")
}

/// What the land itself is made of: a dug cell may only touch these.
fn natural(id: &str) -> bool {
    let n = short(id);
    soft(id)
        || matches!(
            n,
            "stone"
                | "andesite"
                | "diorite"
                | "granite"
                | "deepslate"
                | "tuff"
                | "calcite"
                | "gravel"
                | "clay"
                | "bedrock"
                | "basalt"
                | "smooth_basalt"
                | "blackstone"
                | "obsidian"
                | "snow_block"
                | "snow"
                | "ice"
                | "packed_ice"
                | "sandstone"
                | "red_sandstone"
                | "terracotta"
                | "water"
                | "lava"
        )
        || n.ends_with("_ore")
        || n.ends_with("_leaves")
        || n.ends_with("_log")
        || [
            "grass",
            "fern",
            "flower",
            "vine",
            "bush",
            "sapling",
            "mushroom",
            "kelp",
            "seagrass",
            "lily",
            "dripleaf",
            "azalea",
            "sugar_cane",
            "dripstone",
            "roots",
        ]
        .iter()
        .any(|k| n.contains(k))
}

fn fill_cell() -> Cell {
    Cell {
        kind: Kind::Plain,
        solid: Some((0.0, 1.0)),
        shut: false,
    }
}

/// The best single edit (a step dug or a block placed) that gets a colonist at `at` nearer out, if any.
/// `dig_ok` says whether a block of this id at this place may be dug; `pack` is what the worker carries.
pub fn plan(
    w: &dyn World,
    dig_ok: &dyn Fn(Pos, &str) -> bool,
    at: Vec3,
    goals: &[Pos],
    pack: &[String],
    strict: Option<pathing::Traversal>,
) -> Option<Edit> {
    let read = |p: Pos| base(w, p);
    let traversal = strict.unwrap_or_default();
    let reach = pathing::reachable_with_traversal(&read, at, SCAN, traversal);
    if reach.is_empty() {
        return None;
    }
    let score = |over: &HashMap<Pos, Cell>| -> Score {
        let read = |p: Pos| over.get(&p).copied().unwrap_or_else(|| base(w, p));
        if goals.iter().any(|g| route(&read, at, *g, strict) == Verdict::Free) {
            return Score::Out;
        }
        let cells = pathing::reachable_with_traversal(&read, at, SCAN, traversal);
        let top = cells.iter().map(|c| c[1]).max().unwrap_or(i32::MIN);
        let near = cells
            .iter()
            .filter(|c| c[1] == top)
            .map(|c| {
                goals
                    .iter()
                    .map(|g| (c[0] - g[0]).abs() + (c[2] - g[2]).abs())
                    .min()
                    .unwrap_or(0)
            })
            .min()
            .unwrap_or(0);
        Score::Height(top, -near)
    };
    let current = score(&HashMap::new());
    let mut ordered = reach.clone();
    ordered.sort_by_key(|c| std::cmp::Reverse(c[1]));
    let mut seen: HashSet<Vec<Pos>> = HashSet::new();
    let mut best: Option<(Score, Edit)> = None;
    let mut tries = 0;
    let block_id = |p: Pos| match w.block(p) {
        BlockView::Block { id, .. } => Some(id),
        _ => None,
    };
    'search: for r in ordered {
        for d in [[0, -1], [1, 0], [0, 1], [-1, 0]] {
            let n = [r[0] + d[0], r[1], r[2] + d[1]];
            let mut options: Vec<Edit> = Vec::new();
            for rise in [1, 0] {
                let feet = [n[0], r[1] + rise, n[2]];
                let cells: Vec<(Pos, String)> = [feet, up(feet, 1)]
                    .into_iter()
                    .filter_map(|p| block_id(p).map(|id| (p, id)))
                    .collect();
                let diggable = !cells.is_empty()
                    && cells.iter().all(|(p, id)| {
                        dig_ok(*p, id)
                            && safe_to_dig(w, *p)
                            && !block_id(up(*p, 1)).is_some_and(|above| {
                                gravity(&above) && !cells.iter().any(|(q, _)| *q == up(*p, 1))
                            })
                    });
                if diggable {
                    options.push(Edit::Dig(cells));
                }
            }
            if matches!(w.block(n), BlockView::Air) {
                if let Some(item) = pack.first() {
                    options.push(Edit::Fill(n, item.clone()));
                }
            }
            for edit in options {
                let key = edit.cells();
                if !seen.insert(key) {
                    continue;
                }
                tries += 1;
                if tries > TRIES {
                    break 'search;
                }
                let mut over = HashMap::new();
                for p in edit.cells() {
                    over.insert(
                        p,
                        if matches!(edit, Edit::Dig(_)) {
                            Cell::AIR
                        } else {
                            fill_cell()
                        },
                    );
                }
                let s = score(&over);
                if s > current && best.as_ref().is_none_or(|(b, _)| s > *b) {
                    best = Some((s, edit));
                }
            }
        }
    }
    best.map(|(_, e)| e)
}

/// Nothing next to the cell is water, lava, fire or anything that is not plain land.
fn safe_to_dig(w: &dyn World, p: Pos) -> bool {
    [
        [0, 0, 0],
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ]
    .iter()
    .all(|d| {
        let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        let cell = base(w, q);
        !matches!(cell.kind, Kind::Water | Kind::Danger)
            && match w.block(q) {
                BlockView::Block { id, .. } => {
                    natural(&id) && !matches!(short(&id), "water" | "lava")
                }
                BlockView::Air => true,
                BlockView::Unloaded => false,
            }
    })
}

/// The item that puts a dug block back.
fn restore_item(id: &str) -> String {
    match short(id) {
        "grass_block" | "podzol" | "mycelium" => "minecraft:dirt".to_owned(),
        _ => id.to_owned(),
    }
}

fn eye_dist(from: Vec3, p: Pos) -> f64 {
    let eye = [from[0], from[1] + 1.62, from[2]];
    (0..3)
        .map(|k| (f64::from(p[k]) + 0.5 - eye[k]).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn centre(p: Pos) -> Vec3 {
    [
        f64::from(p[0]) + 0.5,
        f64::from(p[1]),
        f64::from(p[2]) + 0.5,
    ]
}

impl Camp {
    /// Goals a colonist must be able to walk to: the town hall, its home, else the camp's middle.
    pub(crate) fn escape_goals(&self, i: usize) -> Vec<Pos> {
        let mut goals: Vec<Pos> = self.hall.into_iter().chain(self.colonists[i].bed).collect();
        if goals.is_empty() {
            goals.push(self.center);
        }
        goals
    }

    /// May a block of `id` at `p` be dug: soft ground, outside orders, restricted zones, rooms and containers.
    fn escape_dig_ok(&self, w: &dyn World, p: Pos, id: &str) -> bool {
        soft(id)
            && !super::site::is_protected(id, false)
            && w.container(p).is_none()
            && self.rt.rooms.room_at(p).is_none()
            && !self
                .orders
                .iter()
                .any(|o| super::camp::overlaps(o.plot(), (p, p)))
            && !self
                .zones
                .iter()
                .any(|z| z.kind == super::camp::ZoneKind::Restricted && z.contains(p))
    }

    fn escape_pack(w: &dyn World, who: ColonistId) -> Vec<String> {
        let cargo = w.cargo(who);
        FILL.iter()
            .filter(|item| cargo.get(**item).copied().unwrap_or(0) > 0)
            .map(|s| (*s).to_owned())
            .collect()
    }

    /// Does one edit for `owner` with `actor`'s hands; the marks it leaves.
    fn escape_do(
        &mut self,
        w: &mut dyn World,
        actor: ColonistId,
        edit: &Edit,
    ) -> Result<Vec<Mark>, super::Reason> {
        let mut marks = Vec::new();
        match edit {
            Edit::Dig(cells) => {
                for (p, id) in cells {
                    let before = base(&*w, *p);
                    w.break_with(actor, *p, None)?;
                    marks.push(Mark {
                        at: *p,
                        dug: Some(id.clone()),
                        before,
                        actor,
                    });
                }
            }
            Edit::Fill(p, item) => {
                let before = base(&*w, *p);
                w.place(actor, *p, item, None, &[])?;
                marks.push(Mark {
                    at: *p,
                    dug: None,
                    before,
                    actor,
                });
            }
        }
        Ok(marks)
    }

    /// Looks at colonist `i` and gets it out when it is trapped. True when it was moved.
    pub(crate) fn escape_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) -> bool {
        let id = self.colonists[i].id;
        if self.colonists[i].prisoner.is_some() || self.rt.body_dead.contains(&id) {
            self.rt.escape.cases.remove(&id);
            return false;
        }
        if w.colonist_is_passenger(id) {
            self.suspend_passenger_escape(id, now);
            return false;
        }
        if let Some(repair) = self.escape_repairs.get_mut(&id) {
            if let Some(paused_at) = repair.paused_at.take() {
                repair.since = repair.since.saturating_add(now.saturating_sub(paused_at));
                self.rt.escape.repair_dirty = true;
            }
        }
        self.escape_repair(i, w, now);
        let has_case = self.rt.escape.cases.contains_key(&id);
        if (!has_case || self.rt.rules.task_queue)
            && now
                < self
                    .rt
                    .escape
                    .next
                    .get(&id)
                    .copied()
                    .unwrap_or(id.0 as u64 % CHECK_FREE)
        {
            return false;
        }
        let goals = self.escape_goals(i);
        let verdict = judge(&*w, pos, &goals, self.rt.rules.task_queue.then(|| w.traversal(id)));
        let c = &self.colonists[i];
        // A progressing reserved approach is temporary access to transport for
        // this order. Its controller already verified the actual approach path.
        let approaching_horse = defer_for_horse_approach(verdict, ||
            matches!(c.order, Some(DirectOrder::MoveTo(goal)) if c.task.as_ref().is_some_and(|task|
                task.kind == TaskKind::Order && task.stages.front().is_some_and(|stage|
                    stage.at == goal && matches!(stage.action, Action::Hold))) && w.progressing_horse_approach(id, goal)));
        let verdict = if approaching_horse { Verdict::Free } else { verdict };
        match verdict {
            Verdict::Free => {
                self.rt.escape.next.insert(id, now + if approaching_horse { CHECK_TRAPPED } else { CHECK_FREE });
                if let Some(case) = self.rt.escape.cases.remove(&id) {
                    self.escape_freed(i, w, case, &goals, now);
                }
                false
            }
            Verdict::Unknown => {
                self.rt.escape.next.insert(id, now + CHECK_UNKNOWN);
                // Suspend unproven cases. Active cases bypass the check deadline,
                // occupy helpers and block every other worker's repairs.
                if self.rt.rules.task_queue {
                    if let Some(case) = self.rt.escape.cases.remove(&id) {
                        if let Step::Help { helper, rim, .. } = case.step { self.escape_release(helper, rim); }
                        if !case.marks.is_empty() {
                            self.escape_repairs.entry(id).or_insert(Repair { marks: Vec::new(), since: now, paused_at: None }).marks.extend(case.marks);
                            self.rt.escape.repair_dirty = true;
                        }
                    }
                }
                false
            }
            Verdict::Trapped | Verdict::Buried => {
                self.rt.escape.next.insert(id, now + CHECK_TRAPPED);
                let case = self.rt.escape.cases.entry(id).or_insert(Case {
                    first: now,
                    step: Step::Own,
                    last: 0,
                    marks: Vec::new(),
                });
                if now < case.first + CONFIRM {
                    return false;
                }
                let mut case = case.clone();
                let edits = case.marks.len();
                let moved = self.escape_advance(
                    i,
                    w,
                    pos,
                    &goals,
                    &mut case,
                    verdict == Verdict::Buried,
                    now,
                );
                if moved {
                    self.escape_freed(i, w, case, &goals, now);
                    self.rt.escape.cases.remove(&id);
                } else {
                    // An edit invalidates the trapped verdict. Recheck before the
                    // next repair pass, while the worker still has the dug block.
                    // ACT_GAP still limits edits. Unknown verdicts keep their delay.
                    if self.rt.rules.task_queue && case.marks.len() != edits {
                        self.rt.escape.next.insert(id, now);
                    }
                    self.rt.escape.cases.insert(id, case);
                }
                moved
            }
        }
    }

    /// A rider needs no foot escape. Drop the active case and its helper assignment,
    /// retaining any edits as paused repair work until the rider is back on foot.
    fn suspend_passenger_escape(&mut self, id: ColonistId, now: u64) {
        if let Some(case) = self.rt.escape.cases.remove(&id) {
            if let Step::Help { helper, rim, .. } = case.step {
                self.escape_release(helper, rim);
            }
            if !case.marks.is_empty() {
                let repair = self.escape_repairs.entry(id).or_insert(Repair {
                    marks: Vec::new(),
                    since: now,
                    paused_at: None,
                });
                repair.marks.extend(case.marks);
                // Give newly transferred edits a full repair window on dismount.
                repair.since = now;
                repair.paused_at = Some(now);
                self.rt.escape.repair_dirty = true;
            }
        }
        if let Some(repair) = self.escape_repairs.get_mut(&id) {
            if repair.paused_at.is_none() {
                repair.paused_at = Some(now);
                self.rt.escape.repair_dirty = true;
            }
        }
    }

    fn escape_advance(
        &mut self,
        i: usize,
        w: &mut dyn World,
        pos: Vec3,
        goals: &[Pos],
        case: &mut Case,
        buried: bool,
        now: u64,
    ) -> bool {
        let id = self.colonists[i].id;
        if buried {
            return self.escape_move(i, w, pos, goals, now);
        }
        if now < case.last + ACT_GAP {
            return false;
        }
        match case.step {
            Step::Own => {
                if now > case.first + CONFIRM + OWN_TICKS || case.marks.len() >= MAX_EDITS {
                    return self.escape_ask(i, w, pos, goals, case, now);
                }
                case.last = now;
                let pack = Self::escape_pack(&*w, id);
                let edit = plan(
                    &*w,
                    &|p, b| self.escape_dig_ok(&*w, p, b),
                    pos,
                    goals,
                    &pack,
                    self.rt.rules.task_queue.then(|| w.traversal(id)),
                );
                let done = edit.and_then(|e| self.escape_do(w, id, &e).ok());
                match done {
                    Some(marks) => case.marks.extend(marks),
                    None => return self.escape_ask(i, w, pos, goals, case, now),
                }
                false
            }
            Step::Help { from, helper, rim } => {
                if now > from + HELP_TICKS || case.marks.len() >= MAX_EDITS {
                    self.escape_release(helper, rim);
                    return self.escape_move(i, w, pos, goals, now);
                }
                let Some(at) = w.colonist_pos(helper) else {
                    return self.escape_move(i, w, pos, goals, now);
                };
                self.escape_keep_helper(helper, rim, now);
                let pack = Self::escape_pack(&*w, helper);
                let Some(edit) = plan(
                    &*w,
                    &|p, b| self.escape_dig_ok(&*w, p, b),
                    pos,
                    goals,
                    &pack,
                    self.rt.rules.task_queue.then(|| w.traversal(id)),
                ) else {
                    self.escape_release(helper, rim);
                    return self.escape_move(i, w, pos, goals, now);
                };
                if edit.cells().iter().any(|p| eye_dist(at, *p) > REACH) {
                    return false;
                }
                case.last = now;
                match self.escape_do(w, helper, &edit) {
                    Ok(marks) => case.marks.extend(marks),
                    Err(_) => {
                        self.escape_release(helper, rim);
                        return self.escape_move(i, w, pos, goals, now);
                    }
                }
                false
            }
        }
    }

    /// Step 3: calls the nearest idle colonist that can stand where it can reach the way out; else step 4.
    fn escape_ask(
        &mut self,
        i: usize,
        w: &mut dyn World,
        pos: Vec3,
        goals: &[Pos],
        case: &mut Case,
        now: u64,
    ) -> bool {
        let read = |p: Pos| base(&*w, p);
        let mut free: Vec<(f64, usize, Vec3)> = Vec::new();
        for (j, c) in self.colonists.iter().enumerate() {
            let busy = c.task.is_some()
                || c.order.is_some()
                || c.asleep
                || c.drafted
                || c.prisoner.is_some()
                || self.rt.downed.contains(&c.id)
                || c.is_child(now)
                || c.mind.active.is_some();
            if j == i || busy || self.rt.escape.cases.contains_key(&c.id) || self.off_board(j) {
                continue;
            }
            if w.colonist_is_passenger(c.id) {
                continue;
            }
            let Some(at) = w.colonist_pos(c.id) else {
                continue;
            };
            let d = (0..3).map(|k| (at[k] - pos[k]).powi(2)).sum::<f64>().sqrt();
            if d <= HELP_RANGE {
                free.push((d, j, at));
            }
        }
        free.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut cells: Vec<Pos> = Vec::new();
        let here = block_of(pos);
        for dy in 0..=6 {
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    let p = [here[0] + dx, here[1] + dy, here[2] + dz];
                    if standable(&*w, p) {
                        cells.push(p);
                    }
                }
            }
        }
        cells.sort_by_key(|p| {
            (p[0] - here[0]).abs() + (p[1] - here[1]).abs() + (p[2] - here[2]).abs()
        });
        let outside: Vec<Pos> = cells
            .into_iter()
            .filter(|p| route(&read, pos, *p, self.rt.rules.task_queue.then(|| w.traversal(self.colonists[i].id))) == Verdict::Trapped)
            .take(8)
            .collect();
        for (_, j, at) in free.into_iter().take(4) {
            let Some(rim) = outside
                .iter()
                .copied()
                .find(|p| !super::infest::hive_keeps_out(self, &self.colonists[j], *p) && route(&read, at, *p, self.rt.rules.task_queue.then(|| w.traversal(self.colonists[j].id))) == Verdict::Free)
            else {
                continue;
            };
            let helper = self.colonists[j].id;
            self.rt.escape.next.remove(&helper);
            self.colonists[j].task = Some(Task::new(
                TaskKind::Order,
                vec![Stage::new(rim, Action::Hold)],
                vec![],
                now,
            ));
            self.colonists[j].status = line!(
                "status.foundry_settlements.helping_out",
                "Helping a colonist out of a hole"
            );
            case.step = Step::Help {
                from: now,
                helper,
                rim,
            };
            return false;
        }
        self.escape_move(i, w, pos, goals, now)
    }

    fn escape_keep_helper(&mut self, helper: ColonistId, rim: Pos, now: u64) {
        let Some(j) = self.colonists.iter().position(|c| c.id == helper) else {
            return;
        };
        if self.colonists[j].task.is_none() {
            self.colonists[j].task = Some(Task::new(
                TaskKind::Order,
                vec![Stage::new(rim, Action::Hold)],
                vec![],
                now,
            ));
        }
    }

    fn escape_release(&mut self, helper: ColonistId, rim: Pos) {
        let Some(j) = self.colonists.iter().position(|c| c.id == helper) else {
            return;
        };
        let ours = self.colonists[j].task.as_ref().is_some_and(|t| {
            t.kind == TaskKind::Order && t.stages.front().is_some_and(|s| s.at == rim)
        });
        if ours {
            self.abort(j);
        }
    }

    /// Step 4: the nearest safe spot, logged once.
    fn escape_move(
        &mut self,
        i: usize,
        w: &mut dyn World,
        pos: Vec3,
        goals: &[Pos],
        now: u64,
    ) -> bool {
        let id = self.colonists[i].id;
        let read = |p: Pos| base(&*w, p);
        let here = block_of(pos);
        let mut spots: Vec<Pos> = Vec::new();
        for dy in -3..=8 {
            for dx in -SPOT_RADIUS..=SPOT_RADIUS {
                for dz in -SPOT_RADIUS..=SPOT_RADIUS {
                    let p = [here[0] + dx, here[1] + dy, here[2] + dz];
                    if p != here && standable(&*w, p) && !self.burning_cell(p) {
                        spots.push(p);
                    }
                }
            }
        }
        spots.sort_by_key(|p| {
            (p[0] - here[0]).pow(2) + (p[1] - here[1]).pow(2) * 2 + (p[2] - here[2]).pow(2)
        });
        let mut spot = spots.iter().copied().take(24).find(|p| {
            goals
                .iter()
                .any(|g| route(&read, centre(*p), *g, self.rt.rules.task_queue.then(|| w.traversal(id))) == Verdict::Free)
        });
        if spot.is_none() {
            spot = goals
                .iter()
                .flat_map(|g| {
                    (-3..=3)
                        .flat_map(move |dx| (-3..=3).map(move |dz| [g[0] + dx, g[1], g[2] + dz]))
                })
                .filter(|p| standable(&*w, *p) && !self.burning_cell(*p))
                .take(24)
                .find(|p| !self.rt.rules.task_queue || goals.iter().any(|g| {
                    route(&read, centre(*p), *g, Some(w.traversal(id))) == Verdict::Free
                }));
        }
        let Some(spot) = spot else {
            self.rt.escape.next.insert(id, now + CHECK_UNKNOWN);
            return false;
        };
        log::warn!(
            "foundry: {}: tick {now}: colonist c{} was trapped at {:?} and was moved to {:?}, escape goals {goals:?}",
            self.name,
            id.0,
            here,
            spot
        );
        if std::mem::take(&mut self.colonists[i].asleep) {
            let _ = w.sleep(id, None);
        }
        w.stop(id);
        w.place_colonist(id, centre(spot));
        if let Some(ai) = &mut self.ai { ai.rescue(id); }
        true
    }

    /// The colonist can walk out now: walk it to the goal when it is idle, and queue the repairs.
    fn escape_freed(&mut self, i: usize, w: &mut dyn World, case: Case, goals: &[Pos], now: u64) {
        let id = self.colonists[i].id;
        if let Step::Help { helper, rim, .. } = case.step {
            self.escape_release(helper, rim);
        }
        if case.marks.is_empty() {
            return;
        }
        let idle = self.colonists[i].task.is_none()
            && !self.colonists[i].asleep
            && !self.colonists[i].drafted
            && self.colonists[i].order.is_none();
        if let (true, Some(goal)) = (idle, goals.first()) {
            w.walk_to(id, *goal, WALK);
        }
        let entry = self.escape_repairs.entry(id).or_insert(Repair {
            marks: Vec::new(),
            since: now,
            paused_at: None,
        });
        entry.marks.extend(case.marks);
        self.rt.escape.repair_dirty = true;
    }

    /// Puts back what was dug or placed, one block at a time, once nobody needs the way any more.
    fn escape_repair(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let id = self.colonists[i].id;
        let Some(repair) = self.escape_repairs.get(&id).cloned() else {
            return;
        };
        if now.saturating_sub(repair.since) > REPAIR_TICKS || repair.marks.is_empty() {
            if !repair.marks.is_empty() {
                log::warn!(
                    "foundry: {}: colonist c{} left {} dug blocks unrepaired",
                    self.name,
                    id.0,
                    repair.marks.len()
                );
            }
            self.escape_repairs.remove(&id);
            self.rt.escape.repair_dirty = true;
            if self.colonists[i].task.is_none() {
                w.stop(id);
            }
            return;
        }
        let Some(pos) = w.colonist_pos(id) else {
            return;
        };
        if now % ACT_GAP != 0 {
            return;
        }
        if !self.rt.escape.cases.is_empty() {
            return;
        }
        let over: HashMap<Pos, Cell> = repair.marks.iter().map(|m| (m.at, m.before)).collect();
        let goals = self.escape_goals(i);
        if judge_with(&*w, &over, pos, &goals, self.rt.rules.task_queue.then(|| w.traversal(id))) != Verdict::Free {
            return;
        }
        let Some(mark) = repair.marks.last().cloned() else {
            return;
        };
        let item = mark.dug.as_deref().map(restore_item);
        let mut doers = vec![mark.actor, id];
        doers.dedup();
        let doer = doers.into_iter().find(|d| {
            if w.colonist_is_passenger(*d) {
                return false;
            }
            let near = w.colonist_pos(*d).is_some_and(|at| {
                eye_dist(at, mark.at) <= REACH
                    && block_of(at) != mark.at
                    && up(block_of(at), 1) != mark.at
            });
            let has = item
                .as_ref()
                .is_none_or(|it| w.cargo(*d).get(it).copied().unwrap_or(0) > 0);
            near && has
        });
        let Some(doer) = doer else {
            if self.colonists[i].task.is_none()
                && !self.colonists[i].asleep
                && !self.colonists[i].drafted
            {
                let read = |p: Pos| base(&*w, p);
                let mut around: Vec<Pos> = Vec::new();
                for dy in -2..=2 {
                    for dx in -3i32..=3 {
                        for dz in -3i32..=3 {
                            let p = [mark.at[0] + dx, mark.at[1] + dy, mark.at[2] + dz];
                            if p != mark.at
                                && up(p, 1) != mark.at
                                && standable(&*w, p)
                                && eye_dist(centre(p), mark.at) <= REACH
                            {
                                around.push(p);
                            }
                        }
                    }
                }
                around.sort_by_key(|p| {
                    (p[0] - mark.at[0]).abs()
                        + (p[1] - mark.at[1]).abs()
                        + (p[2] - mark.at[2]).abs()
                });
                let stand = around.into_iter().take(24).find(|p| {
                    route(&read, pos, *p, self.rt.rules.task_queue.then(|| w.traversal(id))) == Verdict::Free
                        && judge_with(&*w, &over, centre(*p), &goals, self.rt.rules.task_queue.then(|| w.traversal(id))) == Verdict::Free
                });
                if let Some(stand) = stand {
                    w.walk_to(id, stand, WALK);
                }
            }
            return;
        };
        let done = match &item {
            Some(it) => w.place(doer, mark.at, it, None, &[]).is_ok(),
            None => w.break_with(doer, mark.at, None).is_ok(),
        };
        let settled = !matches!(w.block(mark.at), BlockView::Air) == item.is_some();
        if done || settled {
            if let Some(r) = self.escape_repairs.get_mut(&id) {
                r.marks.pop();
                self.rt.escape.repair_dirty = true;
            }
        }
    }
}
