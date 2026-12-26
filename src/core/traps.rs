//! DEF1 (#884): spike traps and mines. Only a body the settlement may hit sets one off.

use super::camp::Camp;
use super::defences::{Charge, Effect, Hurt, Need, Yield, box_around, centre, detonate, may_hit};
use super::event_scope::Weapon;
use super::{Pos, Vec3, Work, World, scheduler};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ticks between two looks at the traps of a settlement.
pub const CHECK_EVERY: u64 = 4;
/// Ticks before a sprung trap may be set again.
pub const COOLDOWN: u64 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrapKind {
    WoodSpikes,
    StoneSpikes,
    SteelSpikes,
    PlasteelSpikes,
    BlastMine,
    FlameMine,
    PulseMine,
    FoamMine,
    /// DEF4: goes off by itself when fire comes near, not when stepped on.
    QuenchPopper,
}

impl TrapKind {
    pub const ALL: [TrapKind; 9] = [
        TrapKind::WoodSpikes,
        TrapKind::StoneSpikes,
        TrapKind::SteelSpikes,
        TrapKind::PlasteelSpikes,
        TrapKind::BlastMine,
        TrapKind::FlameMine,
        TrapKind::PulseMine,
        TrapKind::FoamMine,
        TrapKind::QuenchPopper,
    ];

    pub const fn block_id(self) -> &'static str {
        match self {
            TrapKind::WoodSpikes => "foundry_settlements:wood_spike_trap",
            TrapKind::StoneSpikes => "foundry_settlements:stone_spike_trap",
            TrapKind::SteelSpikes => "foundry_settlements:steel_spike_trap",
            TrapKind::PlasteelSpikes => "foundry_settlements:plasteel_spike_trap",
            TrapKind::BlastMine => "foundry_settlements:blast_mine_trap",
            TrapKind::FlameMine => "foundry_settlements:flame_mine_trap",
            TrapKind::PulseMine => "foundry_settlements:pulse_mine_trap",
            TrapKind::FoamMine => "foundry_settlements:foam_mine_trap",
            TrapKind::QuenchPopper => "foundry_settlements:quench_popper",
        }
    }

    pub fn from_block_id(id: &str) -> Option<TrapKind> {
        TrapKind::ALL.into_iter().find(|k| k.block_id() == id)
    }

    /// What the spikes do to whoever steps on them.
    pub const fn spikes(self) -> Option<f32> {
        match self {
            TrapKind::WoodSpikes => Some(8.0),
            TrapKind::StoneSpikes => Some(10.0),
            TrapKind::SteelSpikes => Some(14.0),
            TrapKind::PlasteelSpikes => Some(18.0),
            _ => None,
        }
    }

    pub const fn yields(self) -> Option<Yield> {
        match self {
            TrapKind::BlastMine => Some(Yield { charge: Charge::Blast, radius: 3.5, damage: 16.0 }),
            TrapKind::FlameMine => Some(Yield { charge: Charge::Flame, radius: 3.5, damage: 3.0 }),
            TrapKind::PulseMine => Some(Yield { charge: Charge::Pulse, radius: 5.0, damage: 0.0 }),
            TrapKind::FoamMine | TrapKind::QuenchPopper => Some(Yield { charge: Charge::Foam, radius: super::fire::FOAM_RADIUS as f64, damage: 0.0 }),
            _ => None,
        }
    }

    pub const fn need(self) -> Need {
        let items = match self {
            TrapKind::BlastMine => Some(("minecraft:gunpowder", 2)),
            TrapKind::FlameMine => Some(("minecraft:fire_charge", 1)),
            TrapKind::PulseMine => Some(("minecraft:redstone", 4)),
            TrapKind::FoamMine | TrapKind::QuenchPopper => Some(("minecraft:clay_ball", 2)),
            _ => None,
        };
        Need { work: if items.is_some() { Work::Haul } else { Work::Build }, items, ticks: 60 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trap {
    pub pos: Pos,
    pub kind: TrapKind,
    #[serde(default)]
    pub armed: bool,
    /// Nobody sets it again before this tick.
    #[serde(default)]
    pub cool_until: u64,
}

impl Trap {
    /// Spikes stand ready; a mine or a popper is an empty casing until a colonist fills it.
    pub fn new(pos: Pos, kind: TrapKind) -> Trap {
        Trap { pos, kind, armed: kind.spikes().is_some(), cool_until: 0 }
    }
}

/// Whether feet at `at` stand on the trap at `pos`.
fn steps_on(at: Vec3, pos: Pos) -> bool {
    let c = centre(pos);
    (at[0] - c[0]).abs() <= 0.8 && (at[2] - c[2]).abs() <= 0.8 && (-0.2..1.0).contains(&(at[1] - f64::from(pos[1])))
}

impl Camp {
    /// Marks the trap at `pos` as sprung.
    pub(crate) fn spring(&mut self, pos: Pos, now: u64, out: &mut Vec<Effect>) {
        if let Some(t) = self.defences.traps.iter_mut().find(|t| t.pos == pos) {
            t.armed = false;
            t.cool_until = now + COOLDOWN;
            out.push(Effect::Arm { pos, armed: false });
        }
    }
}

pub(crate) fn step(camps: &mut [Camp], i: usize, w: &mut dyn World, now: u64, out: &mut Vec<Effect>) {
    if !scheduler::due(now, CHECK_EVERY, camps[i].colony_id) {
        return;
    }
    // One small query per chunk that has traps, so far-apart traps don't span the whole claim.
    let mut chunks: BTreeMap<[i32; 2], Vec<(Pos, TrapKind)>> = BTreeMap::new();
    for t in camps[i].defences.traps.iter().filter(|t| t.armed && t.kind != TrapKind::QuenchPopper) {
        chunks.entry(super::claims::chunk(t.pos)).or_default().push((t.pos, t.kind));
    }
    for traps in chunks.into_values() {
        if !w.chunk_ticking(traps[0].0) {
            continue;
        }
        let edge = |pick: fn(i32, i32) -> i32| [0, 1, 2].map(|k| traps.iter().map(|t| t.0[k]).reduce(pick).unwrap_or_default());
        let (min, max) = (box_around(edge(i32::min), 1).0, box_around(edge(i32::max), 1).1);
        let bodies: Vec<_> = w.bodies_in(min, max).into_iter().filter(|b| may_hit(camps, i, Weapon::Trap, b)).collect();
        for (pos, kind) in traps {
            let mut on_it = bodies.iter().filter(|b| steps_on(b.feet, pos)).peekable();
            if on_it.peek().is_none() {
                continue;
            }
            camps[i].spring(pos, now, out);
            if let Some(amount) = kind.spikes() {
                out.extend(on_it.map(|b| Effect::Strike { body: b.uuid, amount, hurt: Hurt::Spikes }));
            }
            if let Some(yields) = kind.yields() {
                let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.4, f64::from(pos[2]) + 0.5];
                detonate(camps, i, w, Weapon::Trap, at, yields, false, out);
            }
        }
    }
}
