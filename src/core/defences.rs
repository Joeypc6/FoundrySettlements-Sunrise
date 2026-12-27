//! DEF (#851): traps, turrets, mortars, foam poppers and cover.
//!
//! The settlement keeps a ledger of its devices ([`Defences`]). Once per tick [`step`] runs over all settlements
//! with their event scope at hand ([`may_target`] names whom each may hit) and returns [`Effect`]s; the engine
//! applies those after it has let the state go. Colonists arm and load the devices through the job board.

use super::animals::Owner;
use super::camp::{Camp, block_of};
use super::claims::Claim;
use super::event_scope::{Target, Weapon, may_target};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::line::Arg;
use super::mortars::{Flight, Mortar, MortarOrder};
use super::traps::{Trap, TrapKind};
use super::turrets::{Turret, TurretKind};
use super::{BlockView, Counts, Creature, Line, Pos, Reason, Vec3, Work, World, scheduler};
use crate::line;
use serde::{Deserialize, Serialize};
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

/// Devices one settlement can keep track of.
pub const MAX_DEVICES: usize = 400;
/// Ticks between looks for devices whose block is gone unseen.
const PRUNE_EVERY: u64 = 200;
/// Nobody walks out to a device with a threat this close to it.
const SAFE: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Trap(TrapKind),
    Turret(TurretKind),
    Mortar,
}

impl Device {
    pub fn of_block(id: &str) -> Option<Device> {
        TrapKind::from_block_id(id)
            .map(Device::Trap)
            .or_else(|| TurretKind::from_block_id(id).map(Device::Turret))
            .or_else(|| (id == super::mortars::BLOCK).then_some(Device::Mortar))
    }

    pub fn block_id(self) -> &'static str {
        match self {
            Device::Trap(k) => k.block_id(),
            Device::Turret(k) => k.block_id(),
            Device::Mortar => super::mortars::BLOCK,
        }
    }
}

/// The defensive devices of one settlement, saved with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defences {
    pub traps: Vec<Trap>,
    pub turrets: Vec<Turret>,
    pub mortars: Vec<Mortar>,
    /// Shells in the air.
    pub flights: Vec<Flight>,
    /// Coordinates a player gave the mortars; without them they look for targets.
    pub order: Option<MortarOrder>,
    /// The mortars hold their fire until a player says otherwise.
    pub hold: bool,
}

/// What the step works out anew after a load.
#[derive(Clone, Debug, Default)]
pub struct DefenceRuntime {
    /// Turrets the grid feeds.
    pub powered: Vec<Pos>,
    /// Traps whose block has to show another `armed`.
    pub flips: Vec<(Pos, bool)>,
    pub mortar_target: Option<Pos>,
    /// The target is the one a player ordered.
    pub on_order: bool,
    /// Mortars that just fired.
    pub launches: Vec<Pos>,
}

/// What a device needs before it works again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub work: Work,
    pub items: Option<(&'static str, u32)>,
    pub ticks: u32,
}

impl Defences {
    pub fn is_empty(&self) -> bool {
        *self == Defences::default()
    }

    pub fn len(&self) -> usize {
        self.traps.len() + self.turrets.len() + self.mortars.len()
    }

    pub fn device_at(&self, pos: Pos) -> Option<Device> {
        self.traps
            .iter()
            .find(|t| t.pos == pos)
            .map(|t| Device::Trap(t.kind))
            .or_else(|| self.turrets.iter().find(|t| t.pos == pos).map(|t| Device::Turret(t.kind)))
            .or_else(|| self.mortars.iter().any(|m| m.pos == pos).then_some(Device::Mortar))
    }

    /// The devices that wait for a colonist.
    fn needs(&self, now: u64) -> Vec<(Pos, Need)> {
        let traps = self.traps.iter().filter(|t| !t.armed && now >= t.cool_until).map(|t| (t.pos, t.kind.need()));
        traps.chain(self.turrets.iter().filter(|t| t.on && t.low()).map(|t| (t.pos, t.kind.need()))).collect()
    }

    fn devices(&self) -> Vec<(Pos, Device)> {
        let traps = self.traps.iter().map(|t| (t.pos, Device::Trap(t.kind)));
        let turrets = self.turrets.iter().map(|t| (t.pos, Device::Turret(t.kind)));
        traps.chain(turrets).chain(self.mortars.iter().map(|m| (m.pos, Device::Mortar))).collect()
    }

    /// Writes a placed device down; false when the ledger is full.
    pub fn track(&mut self, pos: Pos, device: Device) -> bool {
        self.forget(pos);
        if self.len() >= MAX_DEVICES {
            return false;
        }
        match device {
            Device::Trap(kind) => self.traps.push(Trap::new(pos, kind)),
            Device::Turret(kind) => self.turrets.push(Turret::new(pos, kind)),
            Device::Mortar => self.mortars.push(Mortar::new(pos)),
        }
        true
    }

    pub fn forget(&mut self, pos: Pos) {
        self.traps.retain(|t| t.pos != pos);
        self.turrets.retain(|t| t.pos != pos);
        self.mortars.retain(|m| m.pos != pos);
    }

    pub fn need(&self, pos: Pos, now: u64) -> Option<Need> {
        self.needs(now).into_iter().find(|n| n.0 == pos).map(|n| n.1)
    }

    /// Flips a turret or mortar on or off; the new state. A mortar under a hold order goes on again and ends the hold.
    pub fn toggle(&mut self, pos: Pos) -> Option<bool> {
        if let Some(m) = self.mortars.iter_mut().find(|m| m.pos == pos && self.hold) {
            (m.on, self.hold) = (true, false);
            return Some(true);
        }
        let on = self.turrets.iter_mut().find(|t| t.pos == pos).map(|t| &mut t.on);
        let on = on.or_else(|| self.mortars.iter_mut().find(|m| m.pos == pos).map(|m| &mut m.on))?;
        *on = !*on;
        Some(*on)
    }

    /// Every saved stamp, for a settlement whose time stood still.
    pub(crate) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        let turrets = self.turrets.iter_mut().map(|t| &mut t.next_shot);
        let mortars = self.mortars.iter_mut().map(|m| &mut m.next_shot);
        self.traps.iter_mut().map(|t| &mut t.cool_until).chain(turrets).chain(mortars).chain(self.flights.iter_mut().map(|f| &mut f.lands_at))
    }
}

/// What a living thing is to the defences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    Colonist,
    Player,
    Animal(Owner),
    /// A raider or a hostile mob.
    Foe,
    /// Guests, traders, wild animals, the downed and the dead: nothing aims at them.
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub uuid: u128,
    pub feet: Vec3,
    pub height: f64,
    pub who: Who,
    /// Built, not born: a pulse stuns it.
    pub construct: bool,
    /// A piglin as the camp's guards see it: they may leave it alone.
    pub piglin: Option<Creature>,
}

impl Body {
    pub fn middle(&self) -> Vec3 {
        [self.feet[0], self.feet[1] + self.height / 2.0, self.feet[2]]
    }
}

/// Whether an entity of this kind is built rather than born.
pub fn is_construct(kind: &str) -> bool {
    super::short(kind).ends_with("golem") || super::mobs::constructs::is_construct(kind)
}

/// Monsters that leave people alone until somebody provokes them.
pub fn is_neutral(kind: &str) -> bool {
    matches!(kind, "minecraft:enderman" | "minecraft:zombified_piglin")
}

/// The [`Target`] a body is; `None` for one no weapon of any settlement aims at.
pub fn target_of(camps: &[Camp], body: &Body) -> Option<Target> {
    match body.who {
        Who::Foe => Some(Target::Foe),
        Who::Player => Some(Target::Player(body.uuid)),
        Who::Colonist => camps.iter().find_map(|c| c.by_uuid(body.uuid).filter(|id| !c.rt.downed.contains(id)).map(|_| Target::Settlement(c.colony_id))),
        Who::Animal(Owner::Colony(id)) => Some(Target::Settlement(id)),
        Who::Animal(Owner::Player(who)) => Some(Target::Player(who)),
        Who::Other => None,
    }
}

pub fn may_hit(camps: &[Camp], shooter: usize, weapon: Weapon, body: &Body) -> bool {
    if body.piglin.as_ref().is_some_and(|c| super::mobs::piglins::spares(&camps[shooter], c)) {
        return false;
    }
    target_of(camps, body).is_some_and(|t| may_target(camps, shooter, weapon, t, block_of(body.feet)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hurt {
    Spikes,
    Blast,
    Round,
    Slug,
}

impl Hurt {
    pub const ALL: [Hurt; 4] = [Hurt::Spikes, Hurt::Blast, Hurt::Round, Hurt::Slug];

    pub const fn damage_type(self) -> &'static str {
        match self {
            Hurt::Spikes => "foundry_settlements:spike_trap",
            Hurt::Blast => "foundry_settlements:defence_blast",
            Hurt::Round => "foundry_settlements:turret_round",
            Hurt::Slug => "foundry_settlements:turret_slug",
        }
    }

    const fn penetration(self) -> f32 {
        match self {
            Hurt::Spikes => 0.6,
            Hurt::Blast => 0.1,
            Hurt::Round => 0.25,
            Hurt::Slug => 0.8,
        }
    }
}

/// The armour penetration of a hit by one of the devices.
pub fn penetration(damage_type: &str) -> Option<f32> {
    Hurt::ALL.into_iter().find(|h| h.damage_type() == damage_type).map(Hurt::penetration)
}

/// What a mine or a shell does when it goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    Blast,
    Flame,
    Pulse,
    Foam,
    Starfall,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Yield {
    pub charge: Charge,
    pub radius: f64,
    /// At the centre; half of it at the edge.
    pub damage: f32,
}

impl Effect {
    /// Whether the settlement's saved devices changed with it, so that a crash must not undo it.
    pub fn is_lasting(&self) -> bool {
        matches!(self, Effect::Arm { .. } | Effect::Boom { .. } | Effect::Launch { .. })
    }
}

/// What the engine does to the world, once the state is free.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Strike { body: u128, amount: f32, hurt: Hurt },
    Burn { body: u128, ticks: i32 },
    /// Drops the body's shield; stuns it when it is a construct.
    Pulse { body: u128, construct: bool },
    Boom { at: Vec3, charge: Charge, radius: f64 },
    Tracer { from: Vec3, to: Vec3, kind: TurretKind },
    Launch { at: Vec3 },
    Arm { pos: Pos, armed: bool },
    /// Takes the block of a device that blew up with its neighbour.
    Remove { pos: Pos },
}

/// Ticks a flame charge sets a body alight for.
pub const BURN_TICKS: i32 = 160;
/// Ticks a construct stands still after a pulse.
pub const STUN_TICKS: i32 = 200;

pub(crate) fn distance(a: Vec3, b: Vec3) -> f64 {
    super::ranged::apart(a, b)
}

pub(crate) fn centre(p: Pos) -> Vec3 {
    p.map(|v| f64::from(v) + 0.5)
}

pub(crate) fn box_around(at: Pos, r: i32) -> (Pos, Pos) {
    (at.map(|v| v - r), at.map(|v| v + r))
}

/// Sets `yields` off at `at`: it hits whom settlement `i` may hit with `weapon`, and with `own_too` its own people.
#[allow(clippy::too_many_arguments)]
pub(crate) fn detonate(camps: &mut [Camp], i: usize, w: &mut dyn World, weapon: Weapon, at: Vec3, yields: Yield, own_too: bool, out: &mut Vec<Effect>) {
    let now = w.time();
    if yields.charge == Charge::Foam {
        camps[i].spread_foam(w, block_of(at), now);
    } else {
        let (min, max) = box_around(block_of(at), yields.radius.ceil() as i32 + 1);
        let me = Target::Settlement(camps[i].colony_id);
        for body in w.bodies_in(min, max) {
            let away = distance(at, body.middle());
            let hit = may_hit(camps, i, weapon, &body) || (own_too && target_of(camps, &body) == Some(me));
            if away > yields.radius || !hit || !w.clear_between(at, body.middle()) {
                continue;
            }
            if yields.damage > 0.0 {
                let share = 1.0 - 0.5 * (away / yields.radius) as f32;
                out.push(Effect::Strike { body: body.uuid, amount: yields.damage * share, hurt: Hurt::Blast });
            }
            match yields.charge {
                Charge::Flame => out.push(Effect::Burn { body: body.uuid, ticks: BURN_TICKS }),
                Charge::Pulse => out.push(Effect::Pulse { body: body.uuid, construct: body.construct }),
                Charge::Blast | Charge::Starfall | Charge::Foam => {}
            }
        }
    }
    out.push(Effect::Boom { at, charge: yields.charge, radius: yields.radius });
}

/// A device block that came or went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Placed { pos: Pos, device: Device },
    /// `taken_down`: by the crew or a member, not shot or blown to pieces.
    Gone { pos: Pos, taken_down: bool },
}

fn take_note(camps: &mut [Camp], w: &mut dyn World, note: Note, out: &mut Vec<Effect>) {
    match note {
        Note::Placed { pos, device } => {
            camps.iter_mut().for_each(|c| c.defences.forget(pos));
            if let Some(camp) = camps.iter_mut().find(|c| Claim::of(c).holds(pos)) {
                camp.defences.track(pos, device);
            }
        }
        Note::Gone { pos, taken_down } => {
            let Some(i) = camps.iter().position(|c| c.defences.device_at(pos).is_some()) else { return };
            if !taken_down && matches!(camps[i].defences.device_at(pos), Some(Device::Turret(_))) {
                super::turrets::blow_up(camps, i, w, pos, out);
            }
            camps[i].defences.forget(pos);
        }
    }
}

/// One tick of every settlement's devices.
pub fn step(camps: &mut [Camp], w: &mut dyn World, notes: Vec<Note>, now: u64) -> Vec<Effect> {
    let mut out = Vec::new();
    for note in notes {
        take_note(camps, w, note, &mut out);
    }
    for i in 0..camps.len() {
        let flips = std::mem::take(&mut camps[i].rt.defences.flips);
        out.extend(flips.into_iter().map(|(pos, armed)| Effect::Arm { pos, armed }));
        let fired = std::mem::take(&mut camps[i].rt.defences.launches);
        out.extend(fired.into_iter().map(|pos| Effect::Launch { at: centre(pos) }));
        if camps[i].clock.paused() || camps[i].defences.is_empty() {
            continue;
        }
        if scheduler::due(now, PRUNE_EVERY, camps[i].colony_id) {
            camps[i].prune_devices(w);
        }
        super::traps::step(camps, i, w, now, &mut out);
        camps[i].pop_foam(w, now, &mut out);
        super::turrets::step(camps, i, w, now, &mut out);
        super::mortars::step(camps, i, w, now, &mut out);
    }
    out
}

/// What the settlement has of the few items its devices take: each is counted once, however many devices ask.
pub(crate) struct Supply<'a> {
    camp: &'a Camp,
    w: &'a dyn World,
    stores: OnceCell<Vec<Pos>>,
    counted: RefCell<BTreeMap<&'static str, u32>>,
}

impl<'a> Supply<'a> {
    pub fn new(camp: &'a Camp, w: &'a dyn World) -> Supply<'a> {
        Supply { camp, w, stores: OnceCell::new(), counted: RefCell::default() }
    }

    /// Whether `n` of `item` lie in stock or one colonist carries them.
    pub fn has(&self, item: &'static str, n: u32) -> bool {
        *self.counted.borrow_mut().entry(item).or_insert_with(|| self.count(item)) >= n
    }

    fn count(&self, item: &str) -> u32 {
        let (camp, w) = (self.camp, self.w);
        let stores = self.stores.get_or_init(|| camp.supply_containers(w).into_iter().filter(|p| camp.is_stock(*p)).collect());
        let stock = stores.iter().map(|&p| camp.available(w, p, item)).sum();
        camp.colonists.iter().filter_map(|c| w.cargo(c.id).get(item).copied()).fold(stock, u32::max)
    }
}

/// The jobs the devices ask for.
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    let now = w.time();
    let supply = Supply::new(camp, w);
    let home = camp.home_area();
    for (pos, need) in camp.defences.needs(now) {
        let threatened = camp.rt.threats.iter().any(|t| distance(t.pos, centre(pos)) <= SAFE);
        if threatened || !home.contains(pos) || camp.burning_cell(pos) || !need.items.is_none_or(|(item, n)| supply.has(item, n)) {
            continue;
        }
        let items = need.items.map(|(item, n)| (item.to_owned(), n));
        board.push(Job { key: JobKey::RearmDefence { pos, work: need.work }, at: pos, urgent: true, detail: Detail::RearmDefence { items, ticks: need.ticks } });
    }
    super::mortars::plan(camp, &supply, board, now);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(camp: &Camp, i: usize, job: &Job, w: &dyn World, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
    let stand = camp.stand_spot(w, job.at, job.at, i);
    match &job.detail {
        Detail::RearmDefence { items, ticks } => {
            if let Some((item, n)) = items {
                camp.fetch(w, item, *n, job.at, cargo, stages, reserved)?;
            }
            stages.push(Stage::timed(stand, Action::RearmDefence { pos: job.at }, *ticks));
        }
        Detail::FireMortar { shell } => {
            camp.fetch(w, shell.item(), 1, job.at, cargo, stages, reserved)?;
            stages.push(Stage::timed(stand, Action::FireMortar { pos: job.at, shell: *shell }, super::mortars::LOAD_TICKS));
        }
        _ => return Err(Reason::Refused("not a defence job".into())),
    }
    Ok(())
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    match action {
        Action::RearmDefence { pos } => camp.rearm(i, w, *pos, now),
        Action::FireMortar { pos, shell } => super::mortars::fire(camp, i, w, *pos, *shell, now),
        _ => Ok(true),
    }
}

pub(crate) fn describe(job: &Job) -> Line {
    match &job.detail {
        Detail::FireMortar { shell } => line!("job.foundry_settlements.fire_mortar", "Fire the mortar (%s)", Arg::item(shell.item())),
        _ => line!("job.foundry_settlements.rearm_defence", "Rearm the defences at %s", super::line::coords(job.at)),
    }
}

impl Camp {
    /// Writes down a device that stood here before the ledger knew; its block shows what the ledger says.
    pub fn register_device(&mut self, pos: Pos, device: Device) -> bool {
        let kept = self.defences.track(pos, device);
        if let Some(t) = self.defences.traps.iter().find(|t| t.pos == pos) {
            self.rt.defences.flips.push((pos, t.armed));
        }
        kept
    }

    fn rearm(&mut self, i: usize, w: &mut dyn World, pos: Pos, now: u64) -> Result<bool, Reason> {
        let Some(need) = self.defences.need(pos, now) else { return Ok(true) };
        if let Some((item, n)) = need.items {
            let id = self.colonists[i].id;
            if w.cargo(id).get(item).is_none_or(|have| *have < n) {
                return Err(Reason::WaitingFor(item.to_owned()));
            }
            for _ in 0..n {
                w.consume(id, item)?;
            }
        }
        if let Some(t) = self.defences.traps.iter_mut().find(|t| t.pos == pos) {
            t.armed = true;
            self.rt.defences.flips.push((pos, true));
        }
        if let Some(t) = self.defences.turrets.iter_mut().find(|t| t.pos == pos) {
            t.ammo = t.kind.magazine();
        }
        Ok(true)
    }

    /// Forgets devices whose block stands there no more, though no note said so.
    fn prune_devices(&mut self, w: &dyn World) {
        for (pos, device) in self.defences.devices() {
            let there = w.block(pos);
            if there != BlockView::Unloaded && there.id() != Some(device.block_id()) {
                self.defences.forget(pos);
            }
        }
    }

    /// Smothers the fires round `at` and keeps the ground from burning for a while.
    pub(crate) fn spread_foam(&mut self, w: &mut dyn World, at: Pos, now: u64) {
        let mut events = Vec::new();
        self.fires.foam(at, now, &mut events);
        self.fires.smother(w, at);
        self.fire_events(w, events);
        for (dx, dz) in (-2..=2).flat_map(|x| (-2..=2).map(move |z| (x, z))).filter(|(x, z)| (x + z) % 2 == 0) {
            self.defer_filth([at[0] + dx, at[1], at[2] + dz], super::filth::Kind::Foam, 1);
        }
    }

    /// The lines a right-click on the device at `pos` says.
    pub fn device_status(&self, pos: Pos, now: u64) -> Option<Line> {
        if let Some(t) = self.defences.traps.iter().find(|t| t.pos == pos) {
            let name = Arg::item(t.kind.block_id());
            return Some(if t.armed {
                line!("message.foundry_settlements.defence_armed", "%s: armed.", name)
            } else if let Some((item, n)) = t.kind.need().items {
                line!("message.foundry_settlements.defence_unarmed_item", "%s: not armed. A colonist arms it with %s x %s.", name, n, Arg::item(item))
            } else {
                line!("message.foundry_settlements.defence_unarmed", "%s: not armed. A colonist sets it again.", name)
            });
        }
        if let Some(t) = self.defences.turrets.iter().find(|t| t.pos == pos) {
            let name = Arg::item(t.kind.block_id());
            let (ammo, full) = (t.ammo, t.kind.magazine());
            return Some(if !t.on {
                line!("message.foundry_settlements.defence_off", "%s: switched off.", name)
            } else if !self.working_turret(pos) {
                line!("message.foundry_settlements.defence_over_cap", "%s: over this settlement's limit of %s turrets.", name, self.cap_of(scheduler::Cap::Turrets))
            } else if !self.rt.defences.powered.contains(&pos) {
                line!("message.foundry_settlements.defence_no_power", "%s: no power (needs %s). Rounds: %s/%s.", name, t.kind.consumer().max_tier().name(), ammo, full)
            } else {
                line!("message.foundry_settlements.defence_turret", "%s: ready. Rounds: %s/%s.", name, ammo, full)
            });
        }
        let m = self.defences.mortars.iter().find(|m| m.pos == pos)?;
        let name = Arg::item(super::mortars::BLOCK);
        Some(if self.defences.hold {
            line!("message.foundry_settlements.defence_mortar_hold", "%s: holds its fire by order.", name)
        } else if !m.on {
            line!("message.foundry_settlements.defence_off", "%s: switched off.", name)
        } else if let Some(at) = self.rt.defences.mortar_target {
            line!("message.foundry_settlements.defence_mortar_target", "%s: aims at %s.", name, super::line::coords(at))
        } else {
            let wait = m.next_shot.saturating_sub(now) / 20;
            line!("message.foundry_settlements.defence_mortar", "%s: no target. Ready in %s s.", name, wait)
        })
    }
}
