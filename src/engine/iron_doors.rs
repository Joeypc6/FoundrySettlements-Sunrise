//! Colonists open shut iron doors and iron trapdoors with a lever, button or pressure plate on their colony's land (#521).

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mod_api::*;

use crate::core::camp::Camp;
use crate::core::{Pos, Vec3};

const SCAN: i32 = 2;
const CACHE_TICKS: u64 = 200;
const VERIFY_TICKS: u64 = 12;
const PLATE_TICKS: u64 = 40;
const GIVE_UP_USES: u8 = 4;
const GIVE_UP_TICKS: u64 = 300;
const FORGET_TICKS: u64 = 600;
const REACH: f64 = 4.4;
const OWED_DWELL: u64 = 100;
const OWED_MAX_AGE: u64 = 12_000;
const OWED_CLEAR: f64 = 4.0;
const MAX_CANDIDATES: usize = 6;

static NOW: AtomicU64 = AtomicU64::new(0);

pub fn tick(now: u64) {
    NOW.store(now, Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    Lever { powered: bool },
    Button { powered: bool },
    Plate,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Candidate {
    pub pos: Pos,
    pub kind: Control,
}

type Cache = HashMap<(LevelRef, Pos), (u64, Vec<Candidate>)>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with_cache<T>(f: impl FnOnce(&mut Cache) -> T) -> T {
    f(CACHE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

/// Forgets the controls remembered for every door within 3 blocks of a changed block.
pub fn block_changed(p: Pos) {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cache) = cache.as_mut() {
        evict(cache, p);
    }
    drop(cache);
    dead(&FAILED, |d| evict(d, p));
    dead(&BAD, |d| evict(d, p));
}

type Dead = HashMap<(LevelRef, Pos), u64>;
/// Doors given up on and controls that did nothing, for every colonist, until when.
static FAILED: Mutex<Option<Dead>> = Mutex::new(None);
static BAD: Mutex<Option<Dead>> = Mutex::new(None);

fn dead<T>(list: &'static Mutex<Option<Dead>>, f: impl FnOnce(&mut Dead) -> T) -> T {
    f(list.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

fn is_dead<L: Eq + Hash>(list: &HashMap<(L, Pos), u64>, level: L, p: Pos, now: u64) -> bool {
    list.get(&(level, p)).is_some_and(|until| *until > now)
}

/// Whether the door part at `p` (either half of a door) was given up on.
fn door_failed<L: Eq + Hash + Copy>(list: &HashMap<(L, Pos), u64>, level: L, p: Pos, now: u64) -> bool {
    [p, [p[0], p[1] - 1, p[2]], [p[0], p[1] + 1, p[2]]].iter().any(|k| is_dead(list, level, *k, now))
}

/// What is left of `found` once the controls that did nothing are dropped.
fn usable<L: Eq + Hash + Copy>(found: &[Candidate], bad: &HashMap<(L, Pos), u64>, level: L, now: u64) -> Vec<Candidate> {
    found.iter().filter(|c| !is_dead(bad, level, c.pos, now)).copied().collect()
}

fn evict<L: Eq + Hash, V>(cache: &mut HashMap<(L, Pos), V>, p: Pos) {
    cache.retain(|(_, door), _| (0..3).any(|i| (door[i] - p[i]).abs() > 3));
}

/// Whether a colony's lever, button or plate at `control` may work a door at `door`: both on the same claim.
fn same_claim(door: Option<usize>, control: Option<usize>) -> bool {
    door.is_some() && door == control
}

const DEADLY: [&str; 9] = ["tnt", "piston", "observer", "dispenser", "dropper", "command_block", "trapped_chest", "note_block", "sculk"];
const WIRING: [&str; 6] = ["redstone", "repeater", "comparator", "hopper", "rail", "lamp"];

/// A plate is used only when what lies under and beside it is ordinary: no explosives, pistons or machinery.
fn plate_ok(below: &str, sides: &[&str]) -> bool {
    let name = |s: &str| s.split_once(':').map_or(s.to_owned(), |(_, n)| n.to_owned());
    let bad = |s: &str, list: &[&str]| {
        let n = name(s);
        list.iter().any(|k| n.contains(k))
    };
    !bad(below, &DEADLY) && !bad(below, &WIRING) && !sides.iter().any(|s| bad(s, &DEADLY))
}

/// Whether `plate` lies on the side of `door` that a colonist at `at` comes from.
fn plate_side(door: Pos, plate: Pos, at: Vec3) -> bool {
    let (dx, dz) = (at[0] - f64::from(door[0]) - 0.5, at[2] - f64::from(door[2]) - 0.5);
    let axis = if dx.abs() >= dz.abs() { 0 } else { 2 };
    let side = if axis == 0 { dx } else { dz };
    f64::from(plate[axis] - door[axis]) * side > 0.0
}

fn name_at(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    level.block_state(host, p)?.block().id(host).map(str::to_owned)
}

fn control_kind(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Control> {
    let state = level.block_state(host, p)?;
    let id = state.block().id(host)?;
    let name = id.split_once(':').map_or(id, |(_, n)| n);
    if name.ends_with("_pressure_plate") {
        return Some(Control::Plate);
    }
    let lever = name == "lever";
    if !lever && !name.ends_with("_button") {
        return None;
    }
    let meta = host.block_states().metadata()?;
    let powered = matches!(state.property(&*meta, "powered"), Ok(Some("true")));
    Some(if lever { Control::Lever { powered } } else { Control::Button { powered } })
}

fn door_open(host: &dyn Host, level: LevelRef, door: Pos) -> bool {
    let Some(state) = level.block_state(host, door) else { return false };
    host.block_states().metadata().is_some_and(|m| matches!(state.property(&*m, "open"), Ok(Some("true"))))
}

/// The levers, buttons and plates near `door` that its colony may work, closest first, handles before plates.
fn candidates(host: &dyn Host, level: LevelRef, door: Pos) -> Vec<Candidate> {
    let now = NOW.load(Ordering::Relaxed);
    if let Some(found) = with_cache(|c| c.get(&(level, door)).filter(|(at, _)| now.saturating_sub(*at) < CACHE_TICKS).map(|(_, v)| v.clone())) {
        return found;
    }
    let claim = super::townhall::claim_of(door);
    let mut found: Vec<(i32, Candidate)> = Vec::new();
    if claim.is_some() {
        for dx in -SCAN..=SCAN {
            for dz in -SCAN..=SCAN {
                for dy in -1..=SCAN {
                    let pos = [door[0] + dx, door[1] + dy, door[2] + dz];
                    let Some(kind) = control_kind(host, level, pos) else { continue };
                    if !same_claim(claim, super::townhall::claim_of(pos)) {
                        continue;
                    }
                    if kind == Control::Plate && !plate_here(host, level, pos) {
                        continue;
                    }
                    found.push((dx * dx + dy * dy + dz * dz, Candidate { pos, kind }));
                }
            }
        }
    }
    found.sort_by_key(|(d, c)| (c.kind == Control::Plate, *d));
    let found: Vec<Candidate> = found.into_iter().take(MAX_CANDIDATES).map(|(_, c)| c).collect();
    with_cache(|c| {
        if c.len() > 512 {
            c.clear();
        }
        c.insert((level, door), (now, found.clone()));
    });
    found
}

fn plate_here(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    let below = name_at(host, level, [p[0], p[1] - 1, p[2]]).unwrap_or_default();
    let sides: Vec<String> = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().filter_map(|d| name_at(host, level, [p[0] + d[0], p[1], p[2] + d[1]])).collect();
    let sides: Vec<&str> = sides.iter().map(String::as_str).collect();
    plate_ok(&below, &sides)
}

/// Whether a colonist may walk through a shut iron door or trapdoor at `p` by working something near it.
pub fn passable(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    let now = NOW.load(Ordering::Relaxed);
    if dead(&FAILED, |d| door_failed(d, level, p, now)) {
        return false;
    }
    let found = candidates(host, level, p);
    !dead(&BAD, |d| usable(&found, d, level, now)).is_empty()
}

/// What `IronWork` needs of the world; the game's own or a test's.
trait Site {
    fn at(&self) -> Vec3;
    fn candidates(&mut self, door: Pos) -> Vec<Candidate>;
    fn open(&self, door: Pos) -> bool;
    fn control(&self, p: Pos) -> Option<Control>;
    fn within_reach(&self, p: Pos) -> bool;
    fn on_plate(&self, plate: Pos) -> bool;
    fn use_control(&mut self, p: Pos) -> bool;
    fn bad(&self, control: Pos, now: u64) -> bool;
    fn mark_bad(&mut self, control: Pos, until: u64);
    fn mark_failed(&mut self, door: Pos, until: u64);
}

struct Attempt {
    control: Pos,
    at: u64,
    switched_on: bool,
}

struct Try {
    first: u64,
    seen: u64,
    uses: u8,
    attempt: Option<Attempt>,
    plate_since: Option<u64>,
}

/// One colonist's work at iron doors.
#[derive(Default)]
pub struct IronWork {
    tries: HashMap<Pos, Try>,
    owe: Vec<Owe>,
}

enum Owe {
    Add(Pos, Pos),
    Cancel(Pos),
}

/// What one tick of work asks of the walk.
#[derive(Default, PartialEq, Debug)]
struct Step {
    /// A plate to walk to and wait on.
    stand: Option<Pos>,
    /// A door it just gave up on: search again.
    gave_up: bool,
}

impl IronWork {
    fn step(&mut self, site: &mut dyn Site, knocks: &[Pos], now: u64) -> Step {
        let mut step = Step::default();
        for door in self.tries.keys().copied().collect::<Vec<_>>() {
            let Some(t) = self.tries.get_mut(&door) else { continue };
            if let Some((control, at, switched_on)) = t.attempt.as_ref().map(|a| (a.control, a.at, a.switched_on)) {
                if site.open(door) {
                    self.tries.remove(&door);
                    continue;
                }
                if now.saturating_sub(at) >= VERIFY_TICKS {
                    site.mark_bad(control, now + FORGET_TICKS);
                    if switched_on && site.use_control(control) {
                        self.owe.push(Owe::Cancel(control));
                    }
                    t.attempt = None;
                }
            }
            if now.saturating_sub(t.seen) > FORGET_TICKS {
                self.tries.remove(&door);
            }
        }
        for &door in knocks {
            let t = self.tries.entry(door).or_insert(Try { first: now, seen: now, uses: 0, attempt: None, plate_since: None });
            t.seen = now;
            if t.uses >= GIVE_UP_USES || now.saturating_sub(t.first) >= GIVE_UP_TICKS {
                self.give_up(site, door, now, &mut step);
                continue;
            }
            if t.attempt.is_some() {
                continue;
            }
            let mut usable = false;
            for c in site.candidates(door) {
                if site.bad(c.pos, now) {
                    continue;
                }
                let t = self.tries.get_mut(&door).expect("entry made above");
                let Some(kind) = site.control(c.pos) else { continue };
                match kind {
                    Control::Lever { powered: true } | Control::Button { powered: true } => {
                        site.mark_bad(c.pos, now + FORGET_TICKS);
                    }
                    Control::Lever { powered: false } | Control::Button { powered: false } => {
                        usable = true;
                        if site.within_reach(c.pos) && site.use_control(c.pos) {
                            let switched_on = matches!(c.kind, Control::Lever { .. });
                            t.attempt = Some(Attempt { control: c.pos, at: now, switched_on });
                            t.uses += 1;
                            if switched_on {
                                self.owe.push(Owe::Add(c.pos, door));
                            }
                        }
                        break;
                    }
                    Control::Plate => {
                        if !plate_side(door, c.pos, site.at()) {
                            continue;
                        }
                        usable = true;
                        step.stand = Some(c.pos);
                        if site.on_plate(c.pos) {
                            let since = *t.plate_since.get_or_insert(now);
                            if now.saturating_sub(since) >= PLATE_TICKS {
                                t.uses += 1;
                                t.plate_since = Some(now);
                            }
                        } else {
                            t.plate_since = None;
                        }
                        break;
                    }
                }
            }
            if !usable {
                self.give_up(site, door, now, &mut step);
            }
        }
        step
    }

    fn give_up(&mut self, site: &mut dyn Site, door: Pos, now: u64, step: &mut Step) {
        site.mark_failed(door, now + FORGET_TICKS);
        self.tries.remove(&door);
        step.gave_up = true;
    }
}

struct Real<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    entity: EntityRef,
    at: Vec3,
}

impl Real<'_> {
    fn eye(&self) -> Vec3 {
        [self.at[0], self.at[1] + 1.62, self.at[2]]
    }
}

impl Site for Real<'_> {
    fn at(&self) -> Vec3 {
        self.at
    }
    fn candidates(&mut self, door: Pos) -> Vec<Candidate> {
        candidates(&*self.host, self.level, door)
    }
    fn open(&self, door: Pos) -> bool {
        door_open(&*self.host, self.level, door)
    }
    fn control(&self, p: Pos) -> Option<Control> {
        control_kind(&*self.host, self.level, p)
    }
    fn within_reach(&self, p: Pos) -> bool {
        let eye = self.eye();
        let centre = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5];
        if (0..3).map(|i| (centre[i] - eye[i]).powi(2)).sum::<f64>() > REACH * REACH {
            return false;
        }
        match self.level.clip(&*self.host, eye, centre, ClipBlock::Outline, ClipFluid::None, CollisionContext::Entity(self.entity)) {
            Ok(ClipOutcome::Hit(hit)) => hit.block == p,
            Ok(ClipOutcome::Miss) => true,
            _ => false,
        }
    }
    fn on_plate(&self, plate: Pos) -> bool {
        (self.at[0] - f64::from(plate[0]) - 0.5).abs() < 0.4 && (self.at[2] - f64::from(plate[2]) - 0.5).abs() < 0.4 && (self.at[1] - f64::from(plate[1])).abs() < 1.0
    }
    fn use_control(&mut self, p: Pos) -> bool {
        let eye = self.eye();
        super::world::use_block(self.host, self.level, eye, p).is_ok()
    }
    fn bad(&self, control: Pos, now: u64) -> bool {
        dead(&BAD, |d| is_dead(d, self.level, control, now))
    }
    fn mark_bad(&mut self, control: Pos, until: u64) {
        dead(&BAD, |d| d.insert((self.level, control), until));
    }
    fn mark_failed(&mut self, door: Pos, until: u64) {
        dead(&FAILED, |d| d.insert((self.level, door), until));
    }
}

/// One tick of a colonist's iron-door work; returns a plate to stand on and whether to search again.
pub fn work(iron: &mut IronWork, host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, at: Vec3, knocks: &[Pos], now: u64) -> (Option<Pos>, bool) {
    if knocks.is_empty() && iron.tries.is_empty() {
        return (None, false);
    }
    let step = iron.step(&mut Real { host, level, entity, at }, knocks, now);
    for owe in std::mem::take(&mut iron.owe) {
        match owe {
            Owe::Add(lever, door) => owed(|o| o.push(Owed { level, lever, door, since: now })),
            Owe::Cancel(lever) => owed(|o| o.retain(|w| w.lever != lever)),
        }
    }
    (step.stand, step.gave_up)
}

/// A lever a colonist switched on, to switch off again once nobody needs the door.
#[derive(Clone, Copy, Debug)]
struct Owed {
    level: LevelRef,
    lever: Pos,
    door: Pos,
    since: u64,
}

static OWED: Mutex<Vec<Owed>> = Mutex::new(Vec::new());

fn owed<T>(f: impl FnOnce(&mut Vec<Owed>) -> T) -> T {
    f(&mut OWED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Whether a lever owed since `since` is due back: after the dwell, once the door is clear (or very old).
fn restore_due(since: u64, now: u64, clear: bool) -> bool {
    let age = now.saturating_sub(since);
    age >= OWED_MAX_AGE || (age >= OWED_DWELL && clear)
}

/// Switches back the levers colonists left on, every few ticks; `walkers` are the entities now on their way.
pub fn settle(host: &mut dyn ServerHost, level: LevelRef, now: u64, camps: &[Camp], walkers: &[EntityRef]) {
    tick(now);
    if now % 10 != 0 || owed(|o| o.is_empty()) {
        return;
    }
    let mine: Vec<Owed> = owed(|o| o.iter().filter(|w| w.level == level).copied().collect());
    if mine.is_empty() {
        return;
    }
    let mut folk: Vec<Vec3> = walkers.iter().filter_map(|e| e.position(&*host)).collect();
    for camp in camps {
        for c in &camp.colonists {
            if let Some(at) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)).and_then(|e| e.position(&*host)) {
                folk.push(at);
            }
        }
    }
    for p in host.players().server_players() {
        if p.level(&*host) == Some(level) {
            if let Some(at) = p.body(&*host).and_then(|body| body.entity().position(&*host)) {
                folk.push(at);
            }
        }
    }
    for w in mine {
        let [x, y, z] = w.door.map(f64::from);
        let clear = !folk.iter().any(|f| (f[0] - x - 0.5).abs() < OWED_CLEAR && (f[2] - z - 0.5).abs() < OWED_CLEAR && f[1] > y - 2.0 && f[1] < y + 3.0);
        if !restore_due(w.since, now, clear) {
            continue;
        }
        if matches!(control_kind(&*host, level, w.lever), Some(Control::Lever { powered: true })) {
            let eye = [f64::from(w.lever[0]) + 0.5, f64::from(w.lever[1]) + 1.5, f64::from(w.lever[2]) + 0.5];
            let _ = super::world::use_block(host, level, eye, w.lever);
        }
        owed(|o| o.retain(|o| !(o.level == w.level && o.lever == w.lever)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOOR: Pos = [10, 5, 10];
    const LEVER: Pos = [11, 5, 10];
    const PLATE: Pos = [8, 5, 10];

    struct Fake {
        at: Vec3,
        cands: Vec<Candidate>,
        open: bool,
        lever_on: bool,
        reach: bool,
        works: bool,
        uses: Vec<Pos>,
        on_plate: bool,
        undo_refused: bool,
        bad: HashMap<Pos, u64>,
        failed: HashMap<Pos, u64>,
    }

    impl Fake {
        fn new(cands: Vec<Candidate>) -> Fake {
            Fake { at: [7.5, 5.0, 10.5], cands, open: false, lever_on: false, reach: true, works: true, uses: Vec::new(), on_plate: false, undo_refused: false, bad: HashMap::new(), failed: HashMap::new() }
        }
    }

    impl Site for Fake {
        fn at(&self) -> Vec3 {
            self.at
        }
        fn candidates(&mut self, _: Pos) -> Vec<Candidate> {
            self.cands.clone()
        }
        fn open(&self, _: Pos) -> bool {
            self.open
        }
        fn control(&self, p: Pos) -> Option<Control> {
            self.cands.iter().find(|c| c.pos == p).map(|c| match c.kind {
                Control::Lever { .. } => Control::Lever { powered: self.lever_on },
                other => other,
            })
        }
        fn within_reach(&self, _: Pos) -> bool {
            self.reach
        }
        fn on_plate(&self, _: Pos) -> bool {
            self.on_plate
        }
        fn use_control(&mut self, p: Pos) -> bool {
            if self.undo_refused && !self.uses.is_empty() {
                return false;
            }
            self.uses.push(p);
            self.lever_on = !self.lever_on;
            if self.works {
                self.open = self.lever_on;
            }
            true
        }
        fn bad(&self, control: Pos, now: u64) -> bool {
            self.bad.get(&control).is_some_and(|u| *u > now)
        }
        fn mark_bad(&mut self, control: Pos, until: u64) {
            self.bad.insert(control, until);
        }
        fn mark_failed(&mut self, door: Pos, until: u64) {
            self.failed.insert(door, until);
        }
    }

    fn lever(powered: bool) -> Candidate {
        Candidate { pos: LEVER, kind: Control::Lever { powered } }
    }

    fn plate() -> Candidate {
        Candidate { pos: PLATE, kind: Control::Plate }
    }

    #[test]
    fn a_lever_that_does_nothing_is_undone_forgotten_and_the_door_given_up() {
        let mut site = Fake::new(vec![lever(false)]);
        site.works = false;
        let mut iron = IronWork::default();
        let mut gave_up = false;
        for now in 0..60 {
            gave_up |= iron.step(&mut site, &[DOOR], now).gave_up;
        }
        assert!(gave_up && site.failed.contains_key(&DOOR));
        assert_eq!(site.uses, vec![LEVER, LEVER], "used once, switched back once");
        assert!(!site.lever_on);
    }

    #[test]
    fn a_lever_out_of_reach_gives_up_after_the_time_limit() {
        let mut site = Fake::new(vec![lever(false)]);
        site.reach = false;
        let mut iron = IronWork::default();
        let mut now = 0;
        while !iron.step(&mut site, &[DOOR], now).gave_up {
            now += 1;
            assert!(now <= GIVE_UP_TICKS, "never gave up");
        }
        assert!(site.uses.is_empty());
    }

    #[test]
    fn a_lever_already_powered_while_the_door_is_shut_is_not_its_control() {
        let mut site = Fake::new(vec![lever(false)]);
        site.lever_on = true;
        let mut iron = IronWork::default();
        let step = iron.step(&mut site, &[DOOR], 0);
        assert!(step.gave_up && site.uses.is_empty());
    }

    #[test]
    fn a_working_lever_opens_the_door_and_is_owed_back() {
        let mut site = Fake::new(vec![lever(false)]);
        let mut iron = IronWork::default();
        iron.step(&mut site, &[DOOR], 0);
        assert!(site.open);
        assert!(matches!(iron.owe.as_slice(), [Owe::Add(LEVER, DOOR)]));
        iron.step(&mut site, &[], 1);
        assert!(iron.tries.is_empty());
    }

    #[test]
    fn a_lever_is_owed_back_only_after_the_dwell_and_when_the_door_is_clear() {
        assert!(!restore_due(0, OWED_DWELL - 1, true));
        assert!(!restore_due(0, OWED_DWELL, false));
        assert!(restore_due(0, OWED_DWELL, true));
        assert!(restore_due(0, OWED_MAX_AGE, false));
    }

    #[test]
    fn tries_survive_a_gap_out_of_the_walkers_window() {
        let second = Candidate { pos: [11, 6, 10], kind: Control::Lever { powered: false } };
        let mut site = Fake::new(vec![lever(false), second]);
        site.works = false;
        let mut iron = IronWork::default();
        iron.step(&mut site, &[DOOR], 0);
        iron.step(&mut site, &[], 5);
        iron.step(&mut site, &[], 50);
        assert_eq!(iron.tries.get(&DOOR).map(|t| t.uses), Some(1));
        iron.step(&mut site, &[DOOR], 60);
        assert_eq!(iron.tries.get(&DOOR).map(|t| t.uses), Some(2));
        iron.step(&mut site, &[], 60 + FORGET_TICKS + 1);
        assert!(iron.tries.is_empty());
    }

    #[test]
    fn the_plate_timer_starts_on_arrival_and_gives_up_after_four_waits() {
        let mut site = Fake::new(vec![plate()]);
        let mut iron = IronWork::default();
        for now in 0..30 {
            assert_eq!(iron.step(&mut site, &[DOOR], now).stand, Some(PLATE));
        }
        assert_eq!(iron.tries[&DOOR].uses, 0, "walking there is not waiting");
        site.on_plate = true;
        let mut now = 30;
        while !iron.step(&mut site, &[DOOR], now).gave_up {
            now += 1;
            assert!(now < 30 + 5 * PLATE_TICKS, "never gave up");
        }
        assert!(now >= 30 + 3 * PLATE_TICKS, "gave up at {now}");
    }

    #[test]
    fn a_plate_on_the_far_side_is_no_way_in() {
        let mut site = Fake::new(vec![Candidate { pos: [12, 5, 10], kind: Control::Plate }]);
        let step = IronWork::default().step(&mut site, &[DOOR], 0);
        assert!(step.gave_up && step.stand.is_none());
    }

    #[test]
    fn a_door_given_up_on_is_dead_to_everyone_in_its_level_until_it_expires() {
        let mut failed: HashMap<(u8, Pos), u64> = HashMap::new();
        failed.insert((0, DOOR), 700);
        assert!(door_failed(&failed, 0u8, DOOR, 100));
        assert!(door_failed(&failed, 0u8, [DOOR[0], DOOR[1] - 1, DOOR[2]], 100), "either half");
        assert!(!door_failed(&failed, 1u8, DOOR, 100), "another level");
        assert!(!door_failed(&failed, 0u8, DOOR, 700), "expired");
        evict(&mut failed, [11, 5, 11]);
        assert!(failed.is_empty(), "a block change nearby gives the door another chance");
    }

    #[test]
    fn a_door_whose_controls_are_all_bad_is_not_passable() {
        let found = vec![lever(false), plate()];
        let mut bad: HashMap<(u8, Pos), u64> = HashMap::new();
        assert_eq!(usable(&found, &bad, 0u8, 0).len(), 2);
        bad.insert((0, LEVER), 600);
        assert_eq!(usable(&found, &bad, 0u8, 0), vec![plate()]);
        bad.insert((0, PLATE), 600);
        assert!(usable(&found, &bad, 0u8, 0).is_empty());
        assert_eq!(usable(&found, &bad, 1u8, 0).len(), 2);
    }

    #[test]
    fn a_colonist_after_a_give_up_finds_the_bad_control_already_marked() {
        let mut site = Fake::new(vec![lever(false)]);
        site.works = false;
        let mut first = IronWork::default();
        for now in 0..60 {
            first.step(&mut site, &[DOOR], now);
        }
        let uses = site.uses.len();
        let mut second = IronWork::default();
        assert!(second.step(&mut site, &[DOOR], 61).gave_up);
        assert_eq!(site.uses.len(), uses, "no second try at the dead lever");
    }

    #[test]
    fn a_refused_undo_keeps_the_lever_owed() {
        let mut site = Fake::new(vec![lever(false)]);
        site.works = false;
        site.undo_refused = true;
        let mut iron = IronWork::default();
        for now in 0..=VERIFY_TICKS {
            iron.step(&mut site, &[DOOR], now);
        }
        assert!(site.lever_on);
        assert!(iron.owe.iter().all(|o| !matches!(o, Owe::Cancel(_))));
        assert!(iron.owe.iter().any(|o| matches!(o, Owe::Add(LEVER, DOOR))));
    }

    #[test]
    fn plates_over_or_beside_explosives_and_machinery_are_skipped() {
        assert!(plate_ok("minecraft:stone", &["minecraft:stone", "minecraft:air"]));
        assert!(!plate_ok("minecraft:tnt", &[]));
        assert!(!plate_ok("minecraft:sticky_piston", &[]));
        assert!(!plate_ok("minecraft:redstone_wire", &[]));
        assert!(!plate_ok("minecraft:stone", &["minecraft:dispenser"]));
    }

    #[test]
    fn only_controls_on_the_doors_own_claim_count() {
        assert!(same_claim(Some(0), Some(0)));
        assert!(!same_claim(Some(0), Some(1)));
        assert!(!same_claim(Some(0), None));
        assert!(!same_claim(None, None));
    }

    #[test]
    fn a_plate_counts_only_on_the_side_the_colonist_comes_from() {
        let from_west = [7.5, 5.0, 10.5];
        assert!(plate_side(DOOR, [9, 5, 10], from_west));
        assert!(plate_side(DOOR, [8, 5, 11], from_west));
        assert!(!plate_side(DOOR, [11, 5, 10], from_west));
        assert!(!plate_side(DOOR, [10, 5, 11], from_west));
        assert!(plate_side(DOOR, [11, 5, 10], [13.5, 5.0, 10.5]));
    }

    #[test]
    fn a_block_change_evicts_only_doors_within_three_blocks() {
        let mut cache: HashMap<(u8, Pos), ()> = HashMap::new();
        for key in [(0, [10, 5, 10]), (1, [10, 5, 10]), (0, [20, 5, 10])] {
            cache.insert(key, ());
        }
        evict(&mut cache, [12, 6, 8]);
        assert_eq!(cache.keys().copied().collect::<Vec<_>>(), vec![(0, [20, 5, 10])]);
    }
}
