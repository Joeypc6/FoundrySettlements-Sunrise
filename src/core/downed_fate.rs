//! B-downed, pure part: the downed-or-dead roll, the bleed-out clock for downed hostiles, the
//! kidnapped-colonist record and the corpse-event queue. No engine type: the camp wiring comes later.
//! Numbers are the colony sim's where it publishes them and `[proposed]` otherwise (see `specs/B-downed.md`).

use super::body::{Damage, Rng};
use super::prison::Kind;
use super::{short, Pos};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Lowest and highest `weapon_k x damage_k`.
pub const MIN_K: f32 = 0.25;
pub const MAX_K: f32 = 1.5;
/// How many of the latest hits the weapon tier averages over.
pub const HIT_WINDOW: usize = 3;
/// The colony sim's "enemy death on downed chance by PopulationIntent", read at effective population
/// (colonists + 0.5 x prisoners). The chances are sourced; the breakpoints are proposed.
pub const BREAKPOINTS: [(f32, f32); 5] = [(3.0, 0.2632), (5.0, 0.5), (7.0, 0.5657), (10.0, 0.8), (15.0, 0.8667)];
/// An untended downed hostile dies this many ticks after going down (8 Foundry hours).
pub const BLEED_OUT: u64 = 8000;
/// Weapon-tier factors.
pub const K_LOW: f32 = 0.5;
pub const K_MID: f32 = 1.0;
pub const K_HIGH: f32 = 1.5;
/// A kidnapper never carries more than one; the share of raiders that are kidnappers.
pub const KIDNAP_CHANCE: f32 = 0.25;
/// Ticks in a Foundry day.
pub const DAY: u64 = 24_000;
/// The captors' demand arrives this long after the pickup, and the whole window closes after
/// `KIDNAP_WINDOW`.
pub const KIDNAP_DEMAND_AFTER: u64 = DAY;
pub const KIDNAP_WINDOW: u64 = 4 * DAY;
/// The corpse queue keeps at most this many events (the oldest is dropped).
pub const CORPSE_QUEUE_CAP: usize = 64;

/// What the downed creature did: vanilla's `Fate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Downed,
    Dies,
}

/// One hit as the engine reports it (`World::recent_hits`).
#[derive(Clone, Debug, PartialEq)]
pub struct HitCtx {
    /// The attacker's weapon item id; `None` = bare hands.
    pub weapon: Option<String>,
    pub amount: f32,
    pub kind: Damage,
    /// The weapon is enchanted: it counts one tier up.
    pub enchanted: bool,
}

impl HitCtx {
    pub fn new(weapon: Option<&str>, amount: f32, kind: Damage) -> HitCtx {
        HitCtx { weapon: weapon.map(str::to_owned), amount, kind, enchanted: false }
    }
}

/// Everything the death roll needs.
#[derive(Clone, Copy, Debug)]
pub struct RollCtx<'a> {
    /// Effective population: colonists + 0.5 x prisoners (see [`effective_pop`]).
    pub pop: f32,
    /// Vanilla difficulty id: 0 peaceful, 1 easy, 2 normal, 3 hard.
    pub difficulty: u8,
    pub hits: &'a [HitCtx],
}

/// Colonists + half a prisoner each (the Difficulty page's "prisoners count as half a colonist").
pub fn effective_pop(colonists: usize, prisoners: usize) -> f32 {
    colonists as f32 + 0.5 * prisoners as f32
}

/// The base death chance at an effective population: linear through [`BREAKPOINTS`], flat outside.
pub fn base_chance(pop: f32) -> f32 {
    let pts = &BREAKPOINTS;
    if pop <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if pop <= x1 {
            return y0 + (y1 - y0) * (pop - x0) / (x1 - x0);
        }
    }
    pts[pts.len() - 1].1
}

/// The Difficulty page's "enemy death on downed" read as a multiplier: peaceful 0.5, easy 0.9,
/// normal and hard 1.0 (an unknown id is normal).
pub fn difficulty_factor(difficulty: u8) -> f32 {
    match difficulty {
        0 => 0.5,
        1 => 0.9,
        _ => 1.0,
    }
}

/// The weapon tier factor: 0.5 low, 1.0 mid, 1.5 high; an enchanted weapon counts one tier up.
pub fn weapon_tier(weapon: Option<&str>, enchanted: bool) -> f32 {
    let tier: u8 = match weapon.map(short) {
        None => 0,
        Some(w) => {
            if w == "stick" || w == "snowball" || w.starts_with("wooden_") || w.starts_with("stone_") || w.ends_with("_shovel") || w.ends_with("_hoe") {
                0
            } else if w.starts_with("diamond_") || w.starts_with("netherite_") || matches!(w, "trident" | "crossbow" | "mace") {
                2
            } else {
                // iron, golden, copper, bow, and anything unknown.
                1
            }
        }
    };
    match (tier + enchanted as u8).min(2) {
        0 => K_LOW,
        1 => K_MID,
        _ => K_HIGH,
    }
}

/// How much a damage type kills: blunt 0.5, burn 0.75, the rest 1.0.
pub fn damage_k(kind: Damage) -> f32 {
    match kind {
        Damage::Blunt | Damage::Frostbite => 0.5,
        Damage::Burn | Damage::Scratch | Damage::Electric => 0.75,
        Damage::Cut | Damage::Stab | Damage::Bullet | Damage::Bite | Damage::Bomb => 1.0,
    }
}

/// `weapon_k x damage_k` over the last [`HIT_WINDOW`] hits (each averaged by damage), clamped to
/// [`MIN_K`, `MAX_K`]. No hits: a mid weapon and a cut.
pub fn hit_k(hits: &[HitCtx]) -> f32 {
    let recent = &hits[hits.len().saturating_sub(HIT_WINDOW)..];
    if recent.is_empty() {
        return K_MID * 1.0;
    }
    let total: f32 = recent.iter().map(|h| h.amount.max(0.0)).sum();
    let w = |h: &HitCtx| if total > 0.0 { h.amount.max(0.0) / total } else { 1.0 / recent.len() as f32 };
    let wk: f32 = recent.iter().map(|h| w(h) * weapon_tier(h.weapon.as_deref(), h.enchanted)).sum();
    let dk: f32 = recent.iter().map(|h| w(h) * damage_k(h.kind)).sum();
    (wk * dk).clamp(MIN_K, MAX_K)
}

/// The chance that a creature just downed by a hit dies instead.
pub fn p_die(ctx: &RollCtx) -> f32 {
    (base_chance(ctx.pop) * difficulty_factor(ctx.difficulty) * hit_k(ctx.hits)).clamp(0.0, 1.0)
}

/// Rolls a freshly downed non-colonist humanlike: dies or stays downed.
pub fn roll_death(ctx: &RollCtx, rng: &mut Rng) -> Fate {
    if rng.chance(p_die(ctx)) {
        Fate::Dies
    } else {
        Fate::Downed
    }
}

/// The chance that a hit on an already-downed **colonist** kills it (C-downed-colonists' call):
/// `damage_k x (amount / 20) x (1 - max_hp_frac + 0.25)`, clamped. `max_hp_frac` is the colonist's
/// health as a share of its maximum.
pub fn downed_roll_p(amount: f32, kind: Damage, max_hp_frac: f32) -> f32 {
    (damage_k(kind) * (amount / 20.0) * (1.0 - max_hp_frac + 0.25)).clamp(0.0, 1.0)
}

/// Whether a hit on an already-downed colonist kills it.
pub fn downed_roll(amount: f32, kind: Damage, max_hp_frac: f32, rng: &mut Rng) -> bool {
    rng.chance(downed_roll_p(amount, kind, max_hp_frac))
}

/// How the creature went down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownCause {
    /// A hit batch: the only cause that rolls.
    Hit,
    BloodLoss,
    Ailment,
}

impl DownCause {
    pub fn rolls(self) -> bool {
        self == DownCause::Hit
    }
}

/// Whether a downed creature of this captive kind rolls: all of them (raiders, guests, traders,
/// prisoners), never a roster colonist (those use [`downed_roll`] on a repeat hit).
pub fn rolls_for(_kind: Kind) -> bool {
    true
}

/// A downed hostile (runtime).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Downed {
    pub handle: u64,
    pub since: u64,
    pub bleed_until: u64,
}

impl Downed {
    pub fn new(handle: u64, now: u64) -> Downed {
        Downed { handle, since: now, bleed_until: now + BLEED_OUT }
    }
}

/// The downed hostiles and the handles already rolled (both runtime).
#[derive(Clone, Debug, Default)]
pub struct DownedHostiles {
    pub list: Vec<Downed>,
    rolled: HashSet<u64>,
}

impl DownedHostiles {
    /// True the first time `handle` is seen downed: the roll is made once per handle.
    pub fn first_sight(&mut self, handle: u64) -> bool {
        self.rolled.insert(handle)
    }

    /// Records a hostile that survived its roll.
    pub fn add(&mut self, handle: u64, now: u64) {
        if !self.list.iter().any(|d| d.handle == handle) {
            self.list.push(Downed::new(handle, now));
        }
    }

    /// A captured or carried-off hostile stops bleeding.
    pub fn capture(&mut self, handle: u64) {
        self.list.retain(|d| d.handle != handle);
    }

    /// Hostiles whose clock ran out by `now`; they are removed from the list (they die of `BleedOut`).
    pub fn bled_out(&mut self, now: u64) -> Vec<u64> {
        let dead: Vec<u64> = self.list.iter().filter(|d| now >= d.bleed_until).map(|d| d.handle).collect();
        self.list.retain(|d| now < d.bleed_until);
        dead
    }

    /// Ticks until `handle` bleeds out, for "Bleeding out in N min".
    pub fn bleeding_in(&self, handle: u64, now: u64) -> Option<u64> {
        self.list.iter().find(|d| d.handle == handle).map(|d| d.bleed_until.saturating_sub(now))
    }
}

/// A colonist carried off by raiders (saved). The colonist's full record belongs to the camp; the
/// wiring lane fills `record` with it. `record_id` is the roster id the record had.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kidnapped {
    pub record_id: u32,
    pub name: String,
    pub faction: u8,
    pub by_kind: String,
    pub since: u64,
    pub ransom: u32,
    #[serde(default)]
    pub demanded: bool,
}

/// Ransom in silver: 600 + 100 x level.
pub fn ransom_cost(level: u32) -> u32 {
    600 + 100 * level
}

impl Kidnapped {
    /// Whether the captors' message is due.
    pub fn demand_due(&self, now: u64) -> bool {
        !self.demanded && now.saturating_sub(self.since) >= KIDNAP_DEMAND_AFTER
    }

    /// Whether the window has closed (the colonist is lost for good).
    pub fn expired(&self, now: u64) -> bool {
        now.saturating_sub(self.since) >= KIDNAP_WINDOW
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CorpseKind {
    Colonist,
    Hostile,
    Guest,
    Prisoner,
    Animal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeathCause {
    Blood,
    VitalPart,
    DownedRoll,
    BleedOut,
    Execution,
    Combat,
    Other,
}

/// A death, for the corpse spec to drain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CorpseEvent {
    pub id: u64,
    pub kind: CorpseKind,
    pub name: String,
    /// Entity type id.
    pub ty: String,
    pub human: bool,
    pub uuid: Option<u128>,
    pub pos: Pos,
    pub at: u64,
    pub faction: Option<u8>,
    pub cause: DeathCause,
    pub wearing: Vec<String>,
    /// The colonist that killed it (roster id), if known.
    pub killer: Option<u32>,
}

/// The queue of deaths (runtime), capped at [`CORPSE_QUEUE_CAP`].
#[derive(Clone, Debug, Default)]
pub struct CorpseQueue {
    pub events: std::collections::VecDeque<CorpseEvent>,
}

impl CorpseQueue {
    pub fn push(&mut self, e: CorpseEvent) {
        if self.events.len() >= CORPSE_QUEUE_CAP {
            self.events.pop_front();
        }
        self.events.push_back(e);
    }

    pub fn drain(&mut self) -> Vec<CorpseEvent> {
        self.events.drain(..).collect()
    }
}
