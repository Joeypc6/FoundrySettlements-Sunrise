//! An animal on a colonist's lead: gates held open for it, waiting for it, and when to let go.

use serde::{Deserialize, Serialize};

use super::pens::{in_pen, pasture_zone};
use crate::core::camp::{Camp, SPEED, TaskKind, Zone, ZoneKind, block_of};
use crate::core::jobs::{Action, JobKey, MELEE2, REACH2};
use crate::core::pathing::Kind;
use crate::core::{ColonistId, Pos, Reason, Vec3, World, dist2, manhattan};

/// Squared reach to the spot an animal is let go at.
pub(crate) const LET_GO_REACH2: f64 = 1.0;
/// Further behind than this and the handler waits.
const LAG: f64 = 5.0;
const CAUGHT_UP: f64 = 4.0;
/// A lead pulls a wide animal only weakly from just past `CAUGHT_UP`: after this long within `LAG` the handler goes on.
const PATIENCE: u64 = 40;
/// A lead snaps at 12 blocks and drops an item; the handler gives up before that.
const LOST: f64 = 10.0;
const STALL_TICKS: u64 = 200;
pub(crate) const LET_IN_TICKS: u64 = 300;
const FIRST_RESPOT: u64 = 40;
const RESPOT: u64 = 60;
const MAX_TICKS: u64 = 3600;
/// How near its home spot a pack animal without a pen is let go.
const HOME_REACH: f64 = 3.0;
/// Spots further from the animal than this would make the handler wait.
const SPOT_REACH: f64 = 5.0;
const SPOT_SCAN: i32 = 6;
/// Still this long, within `HALT_MOVE`: the lead draws it no further.
const HALT_TICKS: u64 = 20;
const HALT_MOVE: f64 = 0.1;
/// From its body to a held gate's cell, near enough to be ordered in off the lead.
const DOORWAY: f64 = 1.5;
const WALK_TICKS: u64 = 100;
const WALK_EVERY: u64 = 10;
/// This much farther outside than when the order began: it is getting away.
const ASTRAY: f64 = 0.25;
/// How long a gate is left open for whoever stands in it; then it shuts, as vanilla lets it.
pub(crate) const LINGER_TICKS: u64 = 100;
/// A shut gate is opened again only with the handler or the animal this near it, and both this near its line.
const NEAR_DOORWAY: f64 = 3.0;
/// Half a colonist's width.
const BODY: f64 = 0.3;
/// The most gates looked for on each side of the one opened.
const ROW: i32 = 8;
/// An earlier gate this near the animal is widened for it.
const NEAR_GATE: f64 = 6.0;
/// Near enough to the line-up spot before a gateway.
const LINE_UP: f64 = 0.3;
/// From this near, the handler walks straight at the spot.
const STRAIGHT: f64 = 1.5;
const LINE_UP_TICKS: u64 = 100;
const THROUGH_TICKS: u64 = 400;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeldGate {
    pub at: Pos,
    /// Passed along x, not z.
    pub x_axis: bool,
    /// The side the handler opened it from; 0 when it stood in it.
    pub from: i8,
    /// The animal has been in the doorway.
    #[serde(default)]
    pub entered: bool,
    /// The gate the handler opened, for one opened beside it.
    #[serde(default)]
    pub beside: Option<Pos>,
    /// Stood open already, by nobody's walk: it is left open.
    #[serde(default)]
    pub keep: bool,
    /// A colonist shut it and it has not stood open since.
    #[serde(skip)]
    pub colonist_shut: bool,
}

/// Lining up before the middle of a gateway and walking straight on, for a body wider than one gate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Via {
    /// The gate the handler opened.
    pub gate: Pos,
    pub front: Vec3,
    /// Far enough past the row for the whole animal to clear it.
    pub past: Vec3,
    /// Lined up, now walking through.
    pub through: bool,
    /// The animal stopped at the row and is being moved in by hand.
    #[serde(default)]
    pub push: bool,
    pub since: u64,
}

/// The last steps in, off the lead.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WalkIn {
    pub since: u64,
    /// When the order is given again.
    pub next: u64,
    pub pen: u32,
    pub to: Pos,
    /// How far outside the pen it was when the lead came off.
    pub outside: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    pub colonist: ColonistId,
    pub animal: u64,
    pub since: u64,
    /// The spot the job set out to let the animal go at.
    #[serde(default)]
    pub home: Option<Pos>,
    #[serde(default)]
    pub arrived: Option<u64>,
    #[serde(default)]
    pub respot: u64,
    #[serde(default)]
    pub waiting: Option<u64>,
    /// Where the handler last was on its way, and since when.
    #[serde(default)]
    pub still: Option<(Pos, u64)>,
    /// Already off the lead; only unloaded gates are left to shut.
    #[serde(default)]
    pub loose: bool,
    /// When it came off.
    #[serde(default)]
    pub freed: u64,
    /// Where the animal stood while the handler waited inside, and since when.
    #[serde(default)]
    pub halt: Option<(Vec3, u64)>,
    #[serde(default)]
    pub walk: Option<WalkIn>,
    #[serde(default)]
    pub gates: Vec<HeldGate>,
    #[serde(default)]
    pub via: Option<Via>,
}

impl Lead {
    /// Its clocks, for a settlement whose time stood still.
    pub(in crate::core) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        [&mut self.since, &mut self.respot, &mut self.freed]
            .into_iter()
            .chain(&mut self.arrived)
            .chain(&mut self.waiting)
            .chain(self.still.iter_mut().map(|s| &mut s.1))
            .chain(self.halt.iter_mut().map(|h| &mut h.1))
            .chain(self.walk.iter_mut().flat_map(|w| [&mut w.since, &mut w.next]))
            .chain(self.via.iter_mut().map(|v| &mut v.since))
    }
}

/// The animal colonist `i`'s task leads, and whether the lead is on it yet.
fn led(camp: &Camp, i: usize) -> Option<(u64, bool)> {
    let task = camp.colonists[i].task.as_ref()?;
    let animal = task.stages.iter().find_map(|s| match s.action {
        Action::Unleash { target, .. } => Some(target),
        _ => None,
    })?;
    Some((
        animal,
        !matches!(
            task.stages.front().map(|s| &s.action),
            Some(Action::Leash { .. })
        ),
    ))
}

fn record(camp: &mut Camp, colonist: ColonistId, animal: u64, now: u64) -> usize {
    if let Some(k) = camp
        .leads
        .iter()
        .position(|l| l.colonist == colonist && l.animal == animal)
    {
        return k;
    }
    camp.leads.push(Lead {
        colonist,
        animal,
        since: now,
        home: None,
        arrived: None,
        respot: 0,
        waiting: None,
        still: None,
        loose: false,
        freed: 0,
        halt: None,
        walk: None,
        gates: Vec::new(),
        via: None,
    });
    camp.leads.len() - 1
}

/// The lead went on.
pub(crate) fn start(camp: &mut Camp, i: usize, animal: u64, now: u64) {
    let home = camp.colonists[i].task.as_ref().and_then(|t| {
        t.stages
            .iter()
            .find(|s| matches!(s.action, Action::Unleash { .. }))
            .map(|s| s.at)
    });
    let id = camp.colonists[i].id;
    let k = record(camp, id, animal, now);
    let lead = &mut camp.leads[k];
    (lead.since, lead.home, lead.arrived, lead.loose) = (now, home, None, false);
    (lead.waiting, lead.still) = (None, None);
    (lead.halt, lead.walk, lead.via) = (None, None, None);
}

pub(crate) fn position(camp: &Camp, w: &dyn World, animal: u64) -> Option<Vec3> {
    w.creature_pos(animal)
        .or_else(|| super::seen(camp, animal).map(|c| c.pos))
}

fn apart(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn flat(p: Vec3, b: Pos) -> f64 {
    (p[0] - f64::from(b[0]) - 0.5).hypot(p[2] - f64::from(b[2]) - 0.5)
}

/// How far `p` is from the gate along the way through it, and across it.
fn offsets(g: &HeldGate, p: Vec3) -> (f64, f64) {
    let (x, z) = (
        p[0] - f64::from(g.at[0]) - 0.5,
        p[2] - f64::from(g.at[2]) - 0.5,
    );
    if g.x_axis { (x, z) } else { (z, x) }
}

fn side(offset: f64, margin: f64) -> i8 {
    if offset >= margin {
        1
    } else if offset <= -margin {
        -1
    } else {
        0
    }
}

fn width(w: &dyn World, animal: u64) -> f64 {
    f64::from(w.animal_hitbox(animal).map_or(0.9, |size| size[0]))
}

/// How far past a gate's middle the animal's own middle is when its body is clear of the gate.
fn margin(w: &dyn World, animal: u64) -> f64 {
    width(w, animal) / 2.0 + 0.2
}

/// The flat distance from `p` to the blocks from `min` to `max`.
fn box_distance(p: Vec3, min: Pos, max: Pos) -> f64 {
    let axis = |k: usize| {
        (f64::from(min[k]) - p[k])
            .max(p[k] - f64::from(max[k]) - 1.0)
            .max(0.0)
    };
    axis(0).hypot(axis(2))
}

/// Whether a body `half` wide at `p` reaches into the gate's cell.
fn in_cell(p: Vec3, at: Pos, half: f64) -> bool {
    box_distance(p, at, at) <= half && (p[1] - f64::from(at[1])).abs() < 1.0
}

/// The colonist still leading `lead`'s animal, while its job goes on.
fn handler(camp: &Camp, lead: &Lead) -> Option<usize> {
    camp.index(lead.colonist).filter(|&i| {
        !camp.rt.downed.contains(&lead.colonist)
            && led(camp, i).is_some_and(|(a, _)| a == lead.animal)
    })
}

/// Whether another lead under way holds the gate too: that one shuts it.
fn held_elsewhere(camp: &Camp, k: usize, at: Pos) -> bool {
    camp.leads.iter().enumerate().any(|(j, l)| {
        j != k && !l.loose && l.gates.iter().any(|g| g.at == at && !g.keep) && handler(camp, l).is_some()
    })
}

fn passed(g: &HeldGate, handler: Vec3, beast: Vec3, margin: f64) -> bool {
    let ours = side(offsets(g, handler).0, 0.5);
    // A gateway is near or far as one: by its own gate or the one it was opened beside.
    let near = |p: Vec3| flat(p, g.at).min(g.beside.map_or(f64::INFINITY, |of| flat(p, of)));
    if ours == 0 || side(offsets(g, beast).0, margin) != ours || near(handler) <= 1.5 {
        return false;
    }
    if ours != g.from {
        g.entered || g.from == 0
    } else {
        // The way no longer leads through it.
        near(handler) > 3.0 && near(beast) > 3.0
    }
}

/// The fence gates side by side with the one at `at`, across the way through it: `at` first, then the
/// nearest, towards `toward` (the animal, along the row) first. A door stands alone.
fn gate_row(w: &dyn World, at: Pos, x_axis: bool, toward: f64) -> Vec<Pos> {
    let across = if x_axis { 2 } else { 0 };
    let gate = |p: Pos| {
        w.property(p, "in_wall").is_some()
            && matches!(w.property(p, "facing").as_deref(), Some("east" | "west")) == x_axis
    };
    let mut row = vec![at];
    if gate(at) {
        for step in [-1, 1] {
            for n in 1..=ROW {
                let mut p = at;
                p[across] += step * n;
                if !gate(p) {
                    break;
                }
                row.push(p);
            }
        }
    }
    let off = |p: &Pos| (f64::from(p[across]) + 0.5 - toward).abs();
    row[1..].sort_by(|a, b| {
        (a[across] - at[across]).abs().cmp(&(b[across] - at[across]).abs()).then(off(a).total_cmp(&off(b)))
    });
    row
}

/// Open cells at the ends of a row of gates, up to `short` of them: they make room as gates would.
fn room_beside(w: &dyn World, row: &[Pos], across: usize, short: usize) -> usize {
    let mut found = 0;
    for step in [-1, 1] {
        let Some(&end) = row.iter().max_by_key(|p| p[across] * step) else {
            break;
        };
        let mut p = end;
        while found < short {
            p[across] += step;
            if !standable(w, p) {
                break;
            }
            found += 1;
        }
    }
    found
}

/// An animal wider than gate `n` gets as many side by side opened as its width needs, held like the
/// first; refused when the row and the open cells beside it hold fewer.
fn widen(camp: &mut Camp, w: &mut dyn World, k: usize, n: usize, beast: Vec3) -> Result<(), Reason> {
    let animal = camp.leads[k].animal;
    // One over the whole blocks: a body as wide as its gateway has no room to be off by anything.
    let need = width(w, animal).floor() as usize + 1;
    let gate = camp.leads[k].gates[n].clone();
    let along = if gate.x_axis { beast[2] } else { beast[0] };
    let row = gate_row(w, gate.at, gate.x_axis, along);
    let across = if gate.x_axis { 2 } else { 0 };
    if row.len() < need && row.len() + room_beside(w, &row, across, need - row.len()) < need {
        let kind = super::seen(camp, animal).map_or_else(String::new, |c| c.kind.clone());
        return Err(Reason::GateTooNarrow(kind));
    }
    for at in row.into_iter().take(need).skip(1) {
        if camp.leads[k].gates.iter().any(|g| g.at == at) {
            continue;
        }
        let keep = w.property(at, "open").as_deref() == Some("true")
            && !camp.leads.iter().any(|l| l.gates.iter().any(|g| g.at == at && !g.keep));
        if w.open_way(at) {
            let beside = Some(gate.at);
            camp.leads[k].gates.push(HeldGate { at, beside, keep, ..gate.clone() });
        }
    }
    Ok(())
}

/// Widens the gates a wide animal on the lead has to cross: those just taken (from `first` on), and
/// any taken earlier that the handler is now through, once the animal is near.
fn open_gateways(
    camp: &mut Camp,
    w: &mut dyn World,
    k: usize,
    first: Option<usize>,
    pos: Vec3,
    beast: Vec3,
    now: u64,
) -> Result<(), Reason> {
    let width = width(w, camp.leads[k].animal);
    if width <= 1.0 {
        return Ok(());
    }
    let need = width.floor() as usize + 1;
    let first = first.unwrap_or(camp.leads[k].gates.len());
    let mut n = 0;
    while n < camp.leads[k].gates.len() {
        let gate = camp.leads[k].gates[n].clone();
        let (new, here) = (n >= first, n);
        n += 1;
        if gate.beside.is_some() {
            continue;
        }
        let ours = side(offsets(&gate, beast).0, 0.5);
        // Across it from the animal: the handler has gone through, and the animal has to follow.
        let crossed = ours != 0 && side(offsets(&gate, pos).0, 0.5) == -ours;
        let widened = camp.leads[k].gates.iter().any(|g| g.beside == Some(gate.at));
        if !new && (!crossed || widened || flat(beast, gate.at) > NEAR_GATE) {
            continue;
        }
        // The way through starts on the animal's side, whichever side the handler opened it from.
        if ours != 0 {
            camp.leads[k].gates[here].from = ours;
        }
        widen(camp, w, k, here, beast)?;
        let lead = &camp.leads[k];
        let gates = 1 + lead.gates.iter().filter(|g| g.beside == Some(gate.at)).count();
        if gates >= need
            && (new || lead.via.is_none())
            && let Some(via) = gateway(w, &lead.gates, &lead.gates[here], width, now)
        {
            camp.leads[k].via = Some(via);
        }
    }
    Ok(())
}

/// The way through the middle of the gates opened with `primary`, when both its ends can be stood on.
fn gateway(w: &dyn World, gates: &[HeldGate], primary: &HeldGate, width: f64, now: u64) -> Option<Via> {
    if primary.from == 0 {
        return None;
    }
    let (along, across) = if primary.x_axis { (0, 2) } else { (2, 0) };
    let at = primary.at;
    let (min, max) = (gates.iter())
        .filter(|g| g.beside == Some(at))
        .fold((at[across], at[across]), |(min, max), g| {
            (min.min(g.at[across]), max.max(g.at[across]))
        });
    let spot = |out: f64| {
        let mut p = [0.0, f64::from(at[1]), 0.0];
        p[along] = f64::from(at[along]) + 0.5 + f64::from(primary.from) * out;
        p[across] = f64::from(min + max + 1) / 2.0;
        standable(w, block_of(p)).then_some(p)
    };
    Some(Via {
        gate: at,
        front: spot(width / 2.0 + 2.0)?,
        past: spot(-(width / 2.0 + 3.0))?,
        through: false,
        push: false,
        since: now,
    })
}

/// Where to move a stalled animal next: onto the middle line before the gates while it is off it, else straight
/// through until its whole body is past them. `None` once it is far from the row.
fn push_to(g: &HeldGate, via: &Via, width: f64, beast: Vec3) -> Option<Vec3> {
    let (along, across) = offsets(g, beast);
    if along.abs() >= width / 2.0 + 1.0 {
        return None;
    }
    let (on, side_to) = if g.x_axis { (0, 2) } else { (2, 0) };
    let middle = via.past[side_to] - f64::from(g.at[side_to]) - 0.5;
    let from = f64::from(g.from);
    let to = if along * from > 0.0 && (across - middle).abs() > 0.3 {
        from * (width / 2.0 + 0.5)
    } else {
        -from * (width / 2.0 + 1.0)
    };
    let mut at = beast;
    at[on] = f64::from(g.at[on]) + 0.5 + to;
    at[side_to] = via.past[side_to];
    Some(at)
}

/// Takes the handler to the line-up spot and on through; false once the animal is past the gates.
fn pass_gateway(camp: &mut Camp, w: &mut dyn World, k: usize, pos: Vec3, beast: Vec3, now: u64) -> bool {
    let margin = margin(w, camp.leads[k].animal);
    let width = width(w, camp.leads[k].animal);
    let lead = &mut camp.leads[k];
    let Some(mut via) = lead.via else {
        return false;
    };
    let id = lead.colonist;
    let behind = apart(beast, pos);
    let off = |to: Vec3| (pos[0] - to[0]).hypot(pos[2] - to[2]);
    if !via.through
        && ((off(via.front) <= LINE_UP && behind <= CAUGHT_UP) || now >= via.since + LINE_UP_TICKS)
    {
        (via.through, via.since) = (true, now);
    }
    let gate = lead.gates.iter().find(|g| g.at == via.gate);
    // A pushed body goes on until it is out of the gate's whole block.
    let margin = if via.push { width / 2.0 + 0.5 } else { margin };
    let clear = gate.is_none_or(|g| side(offsets(g, beast).0, margin) == -g.from);
    // The game's own walking can stop at the row, on the lead or off it: a path for a wide body starts at its
    // middle block, and from between the posts there is none.
    let still = match lead.halt {
        Some((at, since)) if apart(at, beast) <= HALT_MOVE => now >= since + HALT_TICKS,
        _ => {
            lead.halt = Some((beast, now));
            false
        }
    };
    let push = gate.and_then(|g| push_to(g, &via, width, beast));
    if via.through && !via.push && still && push.is_some() {
        (via.push, via.since) = (true, now);
    }
    if via.through && (clear || now >= via.since + THROUGH_TICKS) {
        lead.via = None;
        return false;
    }
    lead.via = Some(via);
    if let Some(at) = push.filter(|_| via.push) {
        w.step_animal(lead.animal, at);
    }
    let to = if via.through { via.past } else { via.front };
    if via.through && behind > LAG {
        w.stop(id);
    } else if off(to) > STRAIGHT {
        w.walk_to(id, block_of(to), SPEED);
    } else {
        w.step_to(id, to);
    }
    true
}

/// The gates the colonist's walk opened. One held as found open was shut since: it is to be shut again.
fn opened_ways(camp: &mut Camp, w: &mut dyn World, colonist: ColonistId) -> Vec<Pos> {
    let opened = w.take_opened_ways(colonist);
    for gate in camp.leads.iter_mut().flat_map(|l| &mut l.gates) {
        gate.keep &= !opened.contains(&gate.at);
    }
    opened
}

/// Takes over the gates the colonist opened: they are shut here, not by its walker. Returns the lead
/// and where its new gates start.
fn hold(
    camp: &mut Camp,
    w: &mut dyn World,
    colonist: ColonistId,
    animal: u64,
    pos: Vec3,
    now: u64,
) -> Option<(usize, usize)> {
    let mut opened = opened_ways(camp, w, colonist);
    // Walking through a gate another lead holds, this one holds it too.
    opened.extend(
        (camp.leads.iter())
            .filter(|l| l.colonist != colonist)
            .flat_map(|l| l.gates.iter().filter(|g| !g.keep).map(|g| g.at))
            .filter(|&at| in_cell(pos, at, 0.0)),
    );
    // A gate found open underfoot is held too, and stays open: a wide animal needs it widened, and another
    // colonist's delayed shut may fall on it behind the handler.
    let here = block_of(pos);
    let left = (!opened.contains(&here)
        && w.property(here, "in_wall").is_some()
        && w.property(here, "open").as_deref() == Some("true"))
    .then_some(here);
    opened.extend(left);
    if opened.is_empty() {
        return None;
    }
    let k = record(camp, colonist, animal, now);
    camp.leads[k].loose = false;
    let first = camp.leads[k].gates.len();
    for at in opened {
        if camp.leads[k].gates.iter().any(|g| g.at == at) {
            continue;
        }
        let x_axis = match w.property(at, "facing").as_deref() {
            Some("east" | "west") => true,
            Some("north" | "south") => false,
            _ => (pos[0] - f64::from(at[0]) - 0.5).abs() > (pos[2] - f64::from(at[2]) - 0.5).abs(),
        };
        let mut gate = HeldGate {
            at,
            x_axis,
            from: 0,
            entered: false,
            beside: None,
            keep: left == Some(at),
            colonist_shut: false,
        };
        gate.from = side(offsets(&gate, pos).0, 0.5);
        camp.leads[k].gates.push(gate);
    }
    Some((k, first))
}

/// Before colonist `i` walks or works a stage of a leading job; true when it waits for the animal.
pub(crate) fn before_stage(
    camp: &mut Camp,
    i: usize,
    w: &mut dyn World,
    pos: Vec3,
    now: u64,
) -> bool {
    let Some((animal, leashed)) = led(camp, i) else {
        return false;
    };
    let id = camp.colonists[i].id;
    let Some(task) = camp.colonists[i].task.as_mut() else {
        return false;
    };
    let Some(stage) = task.stages.front() else {
        return false;
    };
    let reach = match stage.action {
        Action::Unleash { .. } => LET_GO_REACH2,
        Action::Leash { .. } => MELEE2,
        _ => REACH2,
    };
    let to = stage.at;
    let reached = dist2(pos, to) <= reach;
    if leashed {
        // No moving a stuck handler with an animal in tow: the job fails instead.
        task.rescued = true;
    }
    let new = if leashed || reached { hold(camp, w, id, animal, pos, now) } else { None };
    if !leashed {
        return false;
    }
    let Some(k) = camp
        .leads
        .iter()
        .position(|l| l.colonist == id && l.animal == animal)
    else {
        return false;
    };
    let Some(beast) = position(camp, w, animal) else {
        return false;
    };
    let first = new.map(|(_, first)| first);
    if camp.leads[k].walk.is_none()
        && let Err(reason) = open_gateways(camp, w, k, first, pos, beast, now)
    {
        camp.fail(i, reason, now);
        w.stop(id);
        return true;
    }
    if camp.leads[k].walk.is_none() && pass_gateway(camp, w, k, pos, beast, now) {
        (camp.leads[k].waiting, camp.leads[k].still) = (None, None);
        if let Some(task) = camp.colonists[i].task.as_mut() {
            task.since = now;
            task.best = f64::INFINITY;
        }
        return true;
    }
    let lead = &mut camp.leads[k];
    if reached || lead.walk.is_some() {
        (lead.waiting, lead.still) = (None, None);
        return false;
    }
    let behind = apart(beast, pos);
    let limit = match lead.waiting {
        Some(since) if now < since + PATIENCE => CAUGHT_UP,
        _ => LAG,
    };
    // Never in a doorway: the animal has to get through it.
    let wait = behind > limit && !lead.gates.iter().any(|g| flat(pos, g.at) < 1.0);
    let since = if wait {
        lead.still = None;
        *lead.waiting.get_or_insert(now)
    } else {
        lead.waiting = None;
        // A walker at the end of a part path still reports progress: watch the feet instead.
        match lead.still {
            Some((at, since)) if manhattan(at, block_of(pos)) <= 1 => since,
            _ => {
                lead.still = Some((block_of(pos), now));
                now
            }
        }
    };
    if now >= since + STALL_TICKS {
        camp.fail(i, Reason::NoPath, now);
        w.stop(id);
        return true;
    }
    if !wait {
        return false;
    }
    if let Some(task) = camp.colonists[i].task.as_mut() {
        task.since = now;
        task.best = f64::INFINITY;
    }
    w.walk_to(id, block_of(pos), SPEED);
    true
}

/// One lead still under way: an error ends its job.
fn follow(camp: &mut Camp, i: usize, w: &mut dyn World, k: usize, now: u64) -> Result<(), Reason> {
    let Some((animal, true)) = led(camp, i) else {
        return Ok(());
    };
    let id = camp.colonists[i].id;
    if super::seen(camp, animal).is_some_and(|c| c.corpse || c.downed) {
        return Err(Reason::Unloaded);
    }
    let (Some(at), Some(beast)) = (w.colonist_pos(id), position(camp, w, animal)) else {
        return Err(Reason::Unloaded);
    };
    let lead = &camp.leads[k];
    let lost = match lead.walk {
        Some(walk) => {
            now >= walk.since + WALK_TICKS
                || pasture_zone(camp, walk.pen)
                    .is_none_or(|z| box_distance(beast, z.min, z.max) > walk.outside + ASTRAY)
        }
        // Only while it is meant to be on the lead is a missing lead a broken one.
        None => {
            lead.arrived.is_some_and(|t| now >= t + LET_IN_TICKS)
                || !w.holds_lead(id, animal)
                || apart(at, beast) > LOST
        }
    };
    if lost || now >= lead.since + MAX_TICKS {
        return Err(Reason::NoPath);
    }
    let margin = margin(w, animal);
    // Lining up may lead away from the gates: none shuts before the way through is done.
    let passing = camp.leads[k].via.is_some();
    let mut gates = std::mem::take(&mut camp.leads[k].gates);
    for g in &mut gates {
        // Another colonist's delayed shut can fall between the two: opened again, and then this lead's to shut. A
        // gate a player shut stays shut.
        if w.property(g.at, "open").as_deref() == Some("false") {
            g.colonist_shut |= w.shut_by_colonist(g.at);
            let ((ours, our_line), (theirs, their_line)) = (offsets(g, at), offsets(g, beast));
            if g.colonist_shut
                && side(ours, 0.5) * side(theirs, 0.5) < 0
                && our_line.abs().max(their_line.abs()) < NEAR_DOORWAY
                && flat(at, g.at).min(flat(beast, g.at)) < NEAR_DOORWAY
                && w.open_way(g.at)
            {
                (g.keep, g.colonist_shut) = (false, false);
            }
        } else {
            g.colonist_shut = false;
        }
        let (along, across) = offsets(g, beast);
        // Half the animal's width to the side still passes this gate of a row.
        g.entered |= along.abs() < margin && across.abs() < (margin - 0.2).max(0.75);
    }
    // Through one gate of a gateway is through all of it.
    let through: Vec<Pos> = (gates.iter())
        .filter(|g| g.entered)
        .map(|g| g.beside.unwrap_or(g.at))
        .collect();
    gates.retain_mut(|g| {
        g.entered |= through.contains(&g.beside.unwrap_or(g.at));
        passing || !(passed(g, at, beast, margin) && (g.keep || held_elsewhere(camp, k, g.at) || w.shut_way(g.at)))
    });
    camp.leads[k].gates = gates;
    Ok(())
}

/// Takes the animal off the lead and shuts every held gate; true when nothing is left to do.
fn release(camp: &mut Camp, w: &mut dyn World, k: usize, now: u64) -> bool {
    let (id, animal) = (camp.leads[k].colonist, camp.leads[k].animal);
    if !camp.leads[k].loose {
        (camp.leads[k].loose, camp.leads[k].freed) = (true, now);
        if w.holds_lead(id, animal) {
            let _ = w.leash_animal(id, animal, false);
        }
        for at in opened_ways(camp, w, id) {
            if !camp.leads[k].gates.iter().any(|g| g.at == at) {
                camp.leads[k].gates.push(HeldGate {
                    at,
                    ..Default::default()
                });
            }
        }
    }
    let lingering = now < camp.leads[k].freed + LINGER_TICKS;
    let half = width(w, animal) / 2.0;
    let beast = position(camp, w, animal);
    let handler = w.colonist_pos(id);
    let mut gates = std::mem::take(&mut camp.leads[k].gates);
    gates.retain(|g| {
        if g.keep || held_elsewhere(camp, k, g.at) {
            return false;
        }
        let taken = beast.is_some_and(|p| in_cell(p, g.at, half))
            || handler.is_some_and(|p| in_cell(p, g.at, BODY));
        (lingering && taken) || !w.shut_way(g.at)
    });
    camp.leads[k].gates = gates;
    let done = camp.leads[k].gates.is_empty();
    if done {
        camp.leads.remove(k);
    }
    done
}

/// Every tick: shuts gates the animal is through, and ends leads however their job ended.
pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let mut k = 0;
    while k < camp.leads.len() {
        let id = camp.leads[k].colonist;
        if let Some(i) = handler(camp, &camp.leads[k]) {
            match follow(camp, i, w, k, now) {
                Ok(()) => {
                    k += 1;
                    continue;
                }
                Err(reason) => {
                    camp.fail(i, reason, now);
                    w.stop(id);
                }
            }
        }
        if !release(camp, w, k, now) {
            k += 1;
        }
    }
}

fn standable(w: &dyn World, p: Pos) -> bool {
    let free = |p: Pos| {
        w.walk_cell(p)
            .is_none_or(|c| c.kind == Kind::Plain && c.solid.is_none())
    };
    // A fence top (1.5) is no floor to stand on.
    let floor = w
        .walk_cell([p[0], p[1] - 1, p[2]])
        .is_none_or(|c| c.solid.is_some_and(|(_, top)| top <= 1.0));
    free(p) && free([p[0], p[1] + 1, p[2]]) && floor
}

/// Standable cells of `z` near `around`: a bounded scan.
fn spots<'a>(w: &'a dyn World, z: &Zone, around: Pos) -> impl Iterator<Item = Pos> + use<'a> {
    let range = |axis: usize| {
        let mid = around[axis].clamp(z.min[axis], z.max[axis]);
        (mid - SPOT_SCAN).max(z.min[axis])..=(mid + SPOT_SCAN).min(z.max[axis])
    };
    // One above too: a pen drawn on the ground blocks is stood in on top of them.
    let (xs, zs, ys) = (
        range(0),
        range(2),
        z.min[1]..=(z.max[1] + 1).min(z.min[1] + 4),
    );
    xs.flat_map(move |x| {
        let ys = ys.clone();
        zs.clone()
            .flat_map(move |depth| ys.clone().map(move |y| [x, y, depth]))
    })
    .filter(move |&p| standable(w, p))
}

/// Where a job first walks to in pen `z`.
pub(crate) fn pen_spot(w: &dyn World, z: &Zone) -> Pos {
    let centre = z.center();
    if standable(w, centre) {
        return centre;
    }
    spots(w, z, centre)
        .min_by_key(|&p| (manhattan(p, centre), p))
        .unwrap_or(centre)
}

/// The spot that draws the animal furthest in without the handler having to wait for it.
fn far_spot(w: &dyn World, z: &Zone, beast: Vec3, here: Pos) -> Option<Pos> {
    let score = |p: Pos| {
        let d = flat(beast, p);
        if d <= SPOT_REACH {
            d
        } else {
            2.0 * SPOT_REACH - d
        }
    };
    spots(w, z, block_of(beast))
        .filter(|&p| p != here)
        .max_by(|&a, &b| score(a).total_cmp(&score(b)).then(b.cmp(&a)))
}

/// Whether the animal has stood still by a held gate.
fn stopped_short(lead: &mut Lead, beast: Vec3, width: f64, now: u64) -> bool {
    let since = match lead.halt {
        Some((at, since)) if apart(at, beast) <= HALT_MOVE => since,
        _ => {
            lead.halt = Some((beast, now));
            now
        }
    };
    now >= since + HALT_TICKS
        && lead
            .gates
            .iter()
            .any(|g| box_distance(beast, g.at, g.at) - width / 2.0 <= DOORWAY)
}

/// Where to order an animal that stopped short: deep in the pen, off the handler's cell.
fn walk_spot(w: &dyn World, z: &Zone, beast: Vec3, handler: Vec3) -> Option<Pos> {
    let (from, taken) = (block_of(beast), block_of(handler));
    spots(w, z, from)
        // A walk order ends a block short of its cell.
        .filter(|&p| p != taken && manhattan(p, from) >= 2)
        .max_by_key(|&p| (manhattan(p, from), std::cmp::Reverse(p)))
}

/// The handler stands at its spot: lets go when the animal is in, else gets it further in.
pub(crate) fn let_go(
    camp: &mut Camp,
    i: usize,
    w: &mut dyn World,
    animal: u64,
    pen: u32,
    now: u64,
) -> Result<bool, Reason> {
    let id = camp.colonists[i].id;
    let k = record(camp, id, animal, now);
    let beast = position(camp, w, animal).ok_or(Reason::Unloaded)?;
    let rope = matches!(
        camp.colonists[i].task.as_ref().map(|t| &t.kind),
        Some(TaskKind::Job(JobKey::Rope { .. }))
    );
    let home = camp.leads[k].home;
    let zone = pasture_zone(camp, pen)
        .filter(|z| {
            let centre = |h: Pos| {
                [
                    f64::from(h[0]) + 0.5,
                    f64::from(h[1]),
                    f64::from(h[2]) + 0.5,
                ]
            };
            rope || home.is_none_or(|h| in_pen(z, centre(h)))
        })
        .cloned();
    let inside = match &zone {
        Some(z) => in_pen(z, beast),
        None => rope || home.is_none_or(|h| flat(beast, h) <= HOME_REACH),
    };
    let margin = margin(w, animal);
    let clear = camp.leads[k].gates.iter().all(|g| {
        let (along, across) = offsets(g, beast);
        along.abs() >= margin || across.abs() >= 1.0
    });
    if inside && clear {
        release(camp, w, k, now);
        return Ok(true);
    }
    if let Some(walk) = camp.leads[k].walk {
        if now >= walk.next {
            camp.leads[k].walk = Some(WalkIn {
                next: now + WALK_EVERY,
                ..walk
            });
            w.walk_animal(animal, walk.to);
        }
        return Ok(false);
    }
    // The leash resets the animal's path every tick, so an order only works with the lead off.
    let width = width(w, animal);
    if let Some(z) = &zone
        && stopped_short(&mut camp.leads[k], beast, width, now)
        && let Some(at) = w.colonist_pos(id).filter(|&at| in_pen(z, at))
        && let Some(to) = walk_spot(w, z, beast, at)
    {
        w.leash_animal(id, animal, false)?;
        camp.leads[k].walk = Some(WalkIn {
            since: now,
            next: now + WALK_EVERY,
            pen,
            to,
            outside: box_distance(beast, z.min, z.max),
        });
        w.walk_animal(animal, to);
        return Ok(false);
    }
    let lead = &mut camp.leads[k];
    if lead.arrived.is_none() {
        (lead.arrived, lead.respot) = (Some(now), now + FIRST_RESPOT);
    } else if now >= lead.respot {
        lead.respot = now + RESPOT;
        let area = zone.or_else(|| {
            home.map(|[x, y, z]| {
                Zone::new(0, ZoneKind::Pasture, [x - 3, y, z - 3], [x + 3, y, z + 3])
            })
        });
        if let (Some(area), Some(stage)) = (
            area,
            camp.colonists[i]
                .task
                .as_mut()
                .and_then(|t| t.stages.front_mut()),
        ) && let Some(spot) = far_spot(w, &area, beast, stage.at)
        {
            stage.at = spot;
        }
    }
    Ok(false)
}
