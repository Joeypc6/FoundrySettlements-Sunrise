//! DEF3 (#886): mortars a colonist loads, aims and fires, and the shells in the air.

use super::camp::Camp;
use super::defences::{Charge, Effect, Supply, Yield, centre, detonate, distance};
use super::event_scope::{Target, Weapon, may_target};
use super::jobs::{Action, Detail, Job, JobKey};
use super::recreation::roll;
use super::{BlockView, Pos, Reason, Work, World, scheduler};
use serde::{Deserialize, Serialize};

pub const BLOCK: &str = "foundry_settlements:siege_mortar";
pub const MIN_RANGE: f64 = 12.0;
/// Raiders camp up to 150 blocks from the outermost building.
pub const MAX_RANGE: f64 = 180.0;
/// Ticks a colonist loads and aims for.
pub const LOAD_TICKS: u32 = 100;
/// Ticks between two shells of one mortar.
pub const COOLDOWN: u64 = 300;
/// Ticks between two looks for a target.
pub const AIM_EVERY: u64 = 40;
/// Shells of one settlement in the air at once.
pub const MAX_FLIGHTS: usize = 16;
/// How far a shell falls from its mark at [`SCATTER_AT`] blocks, for the worst and the best gunner.
const SCATTER: [f64; 2] = [8.0, 1.5];
const SCATTER_AT: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shell {
    Blast,
    Flame,
    Pulse,
    /// Never made, only traded for; fired only when a player names it.
    Starfall,
}

impl Shell {
    pub const ALL: [Shell; 4] = [Shell::Blast, Shell::Flame, Shell::Pulse, Shell::Starfall];
    /// What the crew loads by itself, best first.
    const COMMON: [Shell; 3] = [Shell::Blast, Shell::Flame, Shell::Pulse];

    pub const fn item(self) -> &'static str {
        match self {
            Shell::Blast => "foundry_settlements:blast_shell",
            Shell::Flame => "foundry_settlements:flame_shell",
            Shell::Pulse => "foundry_settlements:pulse_shell",
            Shell::Starfall => super::traders::STARFALL_SHELL,
        }
    }

    pub fn parse(s: &str) -> Option<Shell> {
        Shell::ALL.into_iter().find(|k| super::short(k.item()).strip_suffix("_shell") == Some(s))
    }

    pub const fn yields(self) -> Yield {
        match self {
            Shell::Blast => Yield { charge: Charge::Blast, radius: 4.5, damage: 18.0 },
            Shell::Flame => Yield { charge: Charge::Flame, radius: 4.5, damage: 4.0 },
            Shell::Pulse => Yield { charge: Charge::Pulse, radius: 7.0, damage: 0.0 },
            Shell::Starfall => Yield { charge: Charge::Starfall, radius: 12.0, damage: 60.0 },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mortar {
    pub pos: Pos,
    #[serde(default = "super::turrets::on")]
    pub on: bool,
    #[serde(default)]
    pub next_shot: u64,
}

impl Mortar {
    pub fn new(pos: Pos) -> Mortar {
        Mortar { pos, on: true, next_shot: 0 }
    }

    pub fn reaches(&self, at: Pos) -> bool {
        (MIN_RANGE..=MAX_RANGE).contains(&distance(centre(self.pos), centre(at)))
    }
}

/// A shell on its way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flight {
    pub at: Pos,
    pub shell: Shell,
    pub lands_at: u64,
}

/// Fire at `at` until `rounds` shells are off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MortarOrder {
    pub at: Pos,
    pub rounds: u32,
    /// Only this shell; otherwise what is in stock.
    #[serde(default)]
    pub shell: Option<Shell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderRefusal {
    /// Somebody else's land, and no war with them.
    Protected,
    OutOfRange,
}

/// Points settlement `i`'s mortars at `order.at`.
pub fn order(camps: &mut [Camp], i: usize, order: MortarOrder) -> Result<(), OrderRefusal> {
    if !may_target(camps, i, Weapon::Mortar, Target::Foe, order.at) {
        return Err(OrderRefusal::Protected);
    }
    if !camps[i].defences.mortars.iter().any(|m| m.reaches(order.at)) {
        return Err(OrderRefusal::OutOfRange);
    }
    camps[i].defences.hold = false;
    (camps[i].rt.defences.mortar_target, camps[i].rt.defences.on_order) = (Some(order.at), true);
    camps[i].defences.order = Some(order);
    Ok(())
}

/// Where settlement `i`'s mortars should fire now, and whether a player ordered it. An order nothing can carry out
/// now waits, and the mortars look for targets meanwhile.
fn pick_target(camps: &[Camp], i: usize, w: &dyn World) -> Option<(Pos, bool)> {
    let camp = &camps[i];
    let d = &camp.defences;
    let fits = |at: Pos| d.mortars.iter().any(|m| m.on && m.reaches(at)) && w.chunk_ticking(at) && may_target(camps, i, Weapon::Mortar, Target::Foe, at);
    if d.hold || d.mortars.is_empty() {
        return None;
    }
    if let Some(order) = d.order.as_ref().filter(|o| fits(o.at) && supplied(camp, w, o)) {
        return Some((order.at, true));
    }
    let event = camp.trade.events.siege.as_ref().map(|s| s.centre());
    let siege = camp.raids.active.as_ref().and_then(|r| r.siege.as_ref()?.mark());
    let home = centre(camp.hall.unwrap_or(camp.center));
    let raiders = camp.rt.threats.iter().filter(|t| camp.rt.defence.raiders.contains(&t.handle) && !t.downed);
    let mut raiders: Vec<(f64, Pos)> = raiders.map(|t| (distance(home, t.pos), super::camp::block_of(t.pos))).collect();
    raiders.sort_by(|a, b| a.0.total_cmp(&b.0));
    event.into_iter().chain(siege).chain(raiders.into_iter().map(|f| f.1)).find(|&at| fits(at)).map(|at| (at, false))
}

/// Whether a shell the order takes is in stock, or already spoken for by a gunner.
fn supplied(camp: &Camp, w: &dyn World, order: &MortarOrder) -> bool {
    let takes = |shell: Shell| order.shell.map_or(shell != Shell::Starfall, |named| named == shell);
    let mut stages = camp.colonists.iter().filter_map(|c| c.task.as_ref()).flat_map(|t| &t.stages);
    stages.any(|s| matches!(s.action, Action::FireMortar { shell, .. } if takes(shell))) || pick_shell(&Supply::new(camp, w), order.shell).is_some()
}

pub(crate) fn step(camps: &mut [Camp], i: usize, w: &mut dyn World, now: u64, out: &mut Vec<Effect>) {
    if scheduler::due(now, AIM_EVERY, camps[i].colony_id) {
        let target = pick_target(camps, i, w);
        let rt = &mut camps[i].rt.defences;
        (rt.mortar_target, rt.on_order) = (target.map(|t| t.0), target.is_some_and(|t| t.1));
    }
    let (down, up): (Vec<Flight>, Vec<Flight>) = std::mem::take(&mut camps[i].defences.flights).into_iter().partition(|f| now >= f.lands_at);
    camps[i].defences.flights = up;
    for f in down {
        // The ground may have been claimed, or peace made, while it flew: then it is a dud.
        if !w.chunk_ticking(f.at) || !may_target(camps, i, Weapon::Mortar, Target::Foe, f.at) {
            continue;
        }
        let mut at = centre(f.at);
        at[1] += 0.5;
        let yields = f.shell.yields();
        detonate(camps, i, w, Weapon::Mortar, at, yields, false, out);
        if matches!(yields.charge, Charge::Blast | Charge::Starfall) {
            super::raid_siege::shelled(&mut camps[i], w, at, yields.radius);
        }
    }
}

/// The shell to load: the one named, else the first common one in stock.
fn pick_shell(supply: &Supply, named: Option<Shell>) -> Option<Shell> {
    match named {
        Some(shell) => supply.has(shell.item(), 1).then_some(shell),
        None => Shell::COMMON.into_iter().find(|s| supply.has(s.item(), 1)),
    }
}

/// The shell a player named, while the mortars follow that order.
fn named_shell(camp: &Camp) -> Option<Shell> {
    camp.defences.order.as_ref().filter(|_| camp.rt.defences.on_order)?.shell
}

pub(crate) fn plan(camp: &Camp, supply: &Supply, board: &mut Vec<Job>, now: u64) {
    let Some(target) = camp.rt.defences.mortar_target else { return };
    let ready: Vec<Pos> = camp.defences.mortars.iter().filter(|m| m.on && now >= m.next_shot && m.reaches(target) && !camp.burning_cell(m.pos)).map(|m| m.pos).collect();
    let Some(shell) = (!ready.is_empty()).then(|| pick_shell(supply, named_shell(camp))).flatten() else { return };
    board.extend(ready.into_iter().map(|pos| Job { key: JobKey::FireMortar { pos }, at: pos, urgent: true, detail: Detail::FireMortar { shell } }));
}

/// How far off its mark a shell may fall, `away` blocks out, for a gunner of `skill`.
pub fn scatter(skill: u32, away: f64) -> f64 {
    let best = f64::from(super::people::MAX_LEVEL);
    let share = (f64::from(skill).clamp(1.0, best) - 1.0) / (best - 1.0);
    (SCATTER[0] + (SCATTER[1] - SCATTER[0]) * share) * (away / SCATTER_AT)
}

/// The column within `spread` of `mark` the shell comes down in.
pub fn landing(mark: Pos, spread: f64, seed: u64) -> [i32; 2] {
    let unit = |salt: u64| (roll(seed ^ salt) >> 11) as f64 / (1u64 << 53) as f64;
    let (angle, off) = (unit(1) * std::f64::consts::TAU, spread * unit(2).sqrt());
    [(f64::from(mark[0]) + angle.cos() * off).round() as i32, (f64::from(mark[2]) + angle.sin() * off).round() as i32]
}

/// The ground near height `y` in a column.
fn ground(w: &dyn World, x: i32, y: i32, z: i32) -> Pos {
    let open = |y: i32| w.block([x, y, z]) == BlockView::Air && matches!(w.block([x, y - 1, z]), BlockView::Block { .. });
    let y = (0..=12).flat_map(|d| [y - d, y + d]).find(|&y| open(y)).unwrap_or(y);
    [x, y, z]
}

/// Colonist `i` fires the mortar at `pos`; the shell it carries is spent.
pub(crate) fn fire(camp: &mut Camp, i: usize, w: &mut dyn World, pos: Pos, shell: Shell, now: u64) -> Result<bool, Reason> {
    let Some(target) = camp.rt.defences.mortar_target else { return Ok(true) };
    let ready = camp.defences.mortars.iter().any(|m| m.pos == pos && m.on && now >= m.next_shot && m.reaches(target));
    // It was fetched for another target than the one the mortars have now.
    let wrong = named_shell(camp).map_or(shell == Shell::Starfall, |named| named != shell);
    if !ready || wrong || camp.defences.flights.len() >= MAX_FLIGHTS {
        return Ok(true);
    }
    let c = &camp.colonists[i];
    let skill = c.skill(Work::Guard).max(c.skill(Work::Hunt));
    w.consume(c.id, shell.item())?;
    let away = distance(centre(pos), centre(target));
    let [x, z] = landing(target, scatter(skill, away), now ^ (pos[0] as u64) << 32 ^ (pos[2] as u64).rotate_left(9));
    let at = ground(w, x, target[1], z);
    let on_order = camp.rt.defences.on_order;
    let d = &mut camp.defences;
    d.flights.push(Flight { at, shell, lands_at: now + 40 + away as u64 });
    if let Some(m) = d.mortars.iter_mut().find(|m| m.pos == pos) {
        m.next_shot = now + COOLDOWN;
    }
    if let Some(order) = d.order.as_mut().filter(|_| on_order) {
        order.rounds = order.rounds.saturating_sub(1);
        if order.rounds == 0 {
            d.order = None;
            (camp.rt.defences.mortar_target, camp.rt.defences.on_order) = (None, false);
        }
    }
    camp.rt.defences.launches.push(pos);
    Ok(true)
}
