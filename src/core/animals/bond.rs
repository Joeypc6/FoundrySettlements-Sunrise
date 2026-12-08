//! Bonding and nuzzling (spec 6). B1.

use super::{AnimalData, MasterRef};
use crate::core::World;
use crate::core::camp::Camp;
use crate::core::people::Trait;
use crate::core::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};

/// Roll denominator for `try_bond` (`roll` in `0..100_000`).
pub const ROLL_SCALE: u32 = 100_000;

/// Bond chance thresholds out of `ROLL_SCALE` (spec 6 [CS]):
/// taming 1%, training 0.7%, tending 0.4%, near master every 1000 ticks 0.1%.
pub const CHANCE_TAMED: u32 = 1_000;
pub const CHANCE_TRAINED: u32 = 700;
pub const CHANCE_TENDED: u32 = 400;
pub const CHANCE_NEAR: u32 = 100;

/// Interval (ticks) between near-master bond rolls (spec 6).
pub const NEAR_INTERVAL: u64 = 1_000;

/// Max distance (blocks) for near-master bonding (spec 6).
pub const NEAR_RANGE: f64 = 12.0;

/// Max distance (blocks) for nuzzling (spec 6).
pub const NUZZLE_RANGE: f64 = 4.0;

/// Renewal span for situational bond thoughts (renewed every camp pass while true).
pub const BOND_THOUGHT_SPAN: u64 = 400;

/// Bonded animal's master: +5 while true, nulled by Psychopath (spec 6 [CS]).
pub const BONDED_MASTER: ThoughtDef = ThoughtDef {
    key: "bonded_master",
    lang: "thought.foundry_settlements.bonded_master",
    en: "Bonded animal's master",
    raw: 5,
    span: BOND_THOUGHT_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[Trait::Psychopath],
};

/// Not bonded animal's master: -3 while true, nulled by Psychopath (spec 6 [CS]).
pub const BONDED_NOT_MASTER: ThoughtDef = ThoughtDef {
    key: "bonded_not_master",
    lang: "thought.foundry_settlements.bonded_not_master",
    en: "Not bonded animal's master",
    raw: -3,
    span: BOND_THOUGHT_SPAN,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[Trait::Psychopath],
};

/// Bonded animal died: -8 for 20 days, stack 10, nulled by Psychopath (spec 6 [CS]).
pub const BONDED_ANIMAL_DIED: ThoughtDef = ThoughtDef {
    key: "bonded_animal_died",
    lang: "thought.foundry_settlements.bonded_animal_died",
    en: "Bonded animal died",
    raw: -8,
    span: 20 * DAY,
    stack_limit: 10,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[Trait::Psychopath],
};

/// Bonded animal lost (released, taken, gone wild): -8 for 20 days, stack 10, nulled by Psychopath (spec 6 [CS]).
pub const BONDED_ANIMAL_LOST: ThoughtDef = ThoughtDef {
    key: "bonded_animal_lost",
    lang: "thought.foundry_settlements.bonded_animal_lost",
    en: "Bonded animal lost",
    raw: -8,
    span: 20 * DAY,
    stack_limit: 10,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[Trait::Psychopath],
};

/// Nuzzled: +4 for 1 day, stack 10, x0.5 diminishing returns, nulled by Psychopath (spec 6 [CS]).
pub const NUZZLED: ThoughtDef = ThoughtDef {
    key: "nuzzled",
    lang: "thought.foundry_settlements.nuzzled",
    en: "Nuzzled",
    raw: 4,
    span: DAY,
    stack_limit: 10,
    stack_mult: 0.5,
    nullified_by: &[Trait::Psychopath],
};

const PET_NAMES: &[&str] = &[
    "Acorn", "Biscuit", "Bramble", "Cinder", "Clover", "Daisy", "Ember", "Fern",
    "Ginger", "Hazel", "Honey", "Ivy", "Jasper", "Kestrel", "Lark", "Maple",
    "Milo", "Moss", "Nutmeg", "Olive", "Pebble", "Pepper", "Pip", "Quartz",
    "Rowan", "Rusty", "Sage", "Thistle", "Umber", "Willow", "Yarrow", "Zephyr",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Tamed,
    Trained,
    Tended,
    Near,
}

impl Cause {
    /// Threshold out of [`ROLL_SCALE`] (100 000) for this cause (spec 6).
    pub fn threshold(self) -> u32 {
        match self {
            Cause::Tamed => CHANCE_TAMED,
            Cause::Trained => CHANCE_TRAINED,
            Cause::Tended => CHANCE_TENDED,
            Cause::Near => CHANCE_NEAR,
        }
    }
}

/// Deterministic custom name assigned when an unnamed animal forms a bond (spec 6).
pub fn pet_name(uuid: u128) -> &'static str {
    let idx = ((uuid as u64) ^ ((uuid >> 64) as u64)) as usize % PET_NAMES.len();
    PET_NAMES[idx]
}

/// Probability of a nuzzle during a `dt`-tick window for an animal with `nuzzle_hours` (spec 6: mean `nuzzle_hours * 1000` ticks).
pub fn nuzzle_chance(nuzzle_hours: u32, dt: u64) -> f32 {
    if nuzzle_hours == 0 || dt == 0 {
        return 0.0;
    }
    let mean = (nuzzle_hours as f32) * 1000.0;
    (dt as f32 / mean).clamp(0.0, 1.0)
}

/// Rolls (`roll` 0..100000) a bond with `who`. One bond per animal; sets `who` as master by default (spec 6).
pub fn try_bond(data: &mut AnimalData, who: MasterRef, cause: Cause, roll: u32) -> bool {
    if data.bonded.is_some() || data.corpse.is_some() {
        return false;
    }
    if roll < cause.threshold() {
        data.bonded = Some(who);
        data.master = Some(who);
        true
    } else {
        false
    }
}

/// Forces a bond with `who` (for `/foundry animal bond`), setting `who` as master.
pub fn apply_bond(data: &mut AnimalData, who: MasterRef) -> bool {
    if data.corpse.is_some() {
        return false;
    }
    data.bonded = Some(who);
    data.master = Some(who);
    true
}

/// Applies the `nuzzled` thought to colonist `colonist_id` (spec 6).
pub fn nuzzle(camp: &mut Camp, colonist_id: u32, now: u64) -> bool {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.bonding {
        return false;
    }
    let Some(c) = camp.colonists.iter_mut().find(|c| c.id.0 == colonist_id) else {
        return false;
    };
    let traits = c.traits.clone();
    c.thoughts.add(&NUZZLED, now, &traits)
}

/// A bonded animal died or was lost: gives the bonded colonist `bonded_animal_died` or `bonded_animal_lost` (spec 6).
/// Players get messages in the engine, never thoughts.
pub(crate) fn lost(camp: &mut Camp, data: &AnimalData, died: bool, now: u64) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.bonding {
        return;
    }
    let Some(MasterRef::Colonist(cid)) = data.bonded else {
        return;
    };
    let Some(c) = camp.colonists.iter_mut().find(|c| c.id.0 == cid) else {
        return;
    };
    let traits = c.traits.clone();
    let def = if died { &BONDED_ANIMAL_DIED } else { &BONDED_ANIMAL_LOST };
    c.thoughts.add(def, now, &traits);
}

/// The camp tick's bond pass: refreshes `bonded_master` (+5) and `bonded_not_master` (-3) thoughts (spec 6).
pub(crate) fn tick(camp: &mut Camp, _w: &mut dyn World, now: u64) {
    if !camp.rt.animal_rules.animals || !camp.rt.animal_rules.bonding {
        return;
    }
    for c in &mut camp.colonists {
        let who = MasterRef::Colonist(c.id.0);
        let mut has_master = false;
        let mut has_not_master = false;
        for row in &camp.herd {
            if row.data.corpse.is_some() || row.data.owner.is_none() {
                continue;
            }
            if row.data.bonded == Some(who) {
                if row.data.master == Some(who) {
                    has_master = true;
                } else {
                    has_not_master = true;
                }
            }
        }
        let traits = c.traits.clone();
        if has_master {
            c.thoughts.add(&BONDED_MASTER, now, &traits);
        } else {
            c.thoughts.list.retain(|t| t.key != BONDED_MASTER.key);
        }
        if has_not_master {
            c.thoughts.add(&BONDED_NOT_MASTER, now, &traits);
        } else {
            c.thoughts.list.retain(|t| t.key != BONDED_NOT_MASTER.key);
        }
    }
}
