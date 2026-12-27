//! DEF2 (#885): powered turrets. They need grid power and rounds, see their target, and blow up when destroyed.

use super::camp::{Camp, block_of};
use super::cover;
use super::defences::{Body, Charge, Effect, Hurt, Need, Yield, centre, detonate, distance, may_hit};
use super::event_scope::Weapon;
use super::power_machines::ConsumerKind;
use super::recreation::roll;
use super::scheduler::{self, Cap};
use super::{Pos, Vec3, Work, World};
use serde::{Deserialize, Serialize};

/// Ticks between two looks for targets.
pub const SCAN_EVERY: u64 = 10;
/// A turret this close to one that blows up goes too.
pub const CHAIN: i32 = 2;
/// Candidates a turret checks its sight to per look.
const LOOKS: usize = 4;
pub const EXPLOSION: Yield = Yield { charge: Charge::Blast, radius: 4.0, damage: 18.0 };

pub const SENTRY: &str = "foundry_settlements:sentry_turret";
pub const AUTOCANNON: &str = "foundry_settlements:heavy_autocannon";
pub const LONGSHOT: &str = "foundry_settlements:longshot_turret";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurretKind {
    Sentry,
    Autocannon,
    Longshot,
}

/// How a turret shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gun {
    pub range: f64,
    /// Nothing closer is shot at.
    pub min_range: f64,
    pub damage: f32,
    pub every: u64,
    /// The chance to hit up close, and at full range.
    pub accuracy: [f64; 2],
}

impl TurretKind {
    pub const ALL: [TurretKind; 3] = [TurretKind::Sentry, TurretKind::Autocannon, TurretKind::Longshot];

    pub const fn block_id(self) -> &'static str {
        match self {
            TurretKind::Sentry => SENTRY,
            TurretKind::Autocannon => AUTOCANNON,
            TurretKind::Longshot => LONGSHOT,
        }
    }

    pub fn from_block_id(id: &str) -> Option<TurretKind> {
        TurretKind::ALL.into_iter().find(|k| k.block_id() == id)
    }

    pub const fn consumer(self) -> ConsumerKind {
        match self {
            TurretKind::Sentry => ConsumerKind::SentryTurret,
            TurretKind::Autocannon => ConsumerKind::HeavyAutocannon,
            TurretKind::Longshot => ConsumerKind::LongshotTurret,
        }
    }

    pub const fn gun(self) -> Gun {
        match self {
            TurretKind::Sentry => Gun { range: 20.0, min_range: 0.0, damage: 4.0, every: 10, accuracy: [0.9, 0.5] },
            TurretKind::Autocannon => Gun { range: 28.0, min_range: 3.0, damage: 10.0, every: 20, accuracy: [0.85, 0.55] },
            TurretKind::Longshot => Gun { range: 44.0, min_range: 8.0, damage: 24.0, every: 80, accuracy: [0.95, 0.85] },
        }
    }

    pub const fn hurt(self) -> Hurt {
        match self {
            TurretKind::Sentry | TurretKind::Autocannon => Hurt::Round,
            TurretKind::Longshot => Hurt::Slug,
        }
    }

    /// Rounds one barrel lasts for.
    pub const fn magazine(self) -> u32 {
        match self {
            TurretKind::Sentry => 200,
            TurretKind::Autocannon => 120,
            TurretKind::Longshot => 40,
        }
    }

    /// A new barrel and its rounds.
    pub const fn need(self) -> Need {
        match self {
            TurretKind::Sentry => Need { work: Work::Haul, items: Some(("minecraft:iron_ingot", 4)), ticks: 80 },
            TurretKind::Autocannon => Need { work: Work::Haul, items: Some(("foundry_settlements:steel", 4)), ticks: 100 },
            TurretKind::Longshot => Need { work: Work::Smith, items: Some(("foundry_settlements:uranium", 3)), ticks: 120 },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turret {
    pub pos: Pos,
    pub kind: TurretKind,
    #[serde(default)]
    pub ammo: u32,
    #[serde(default = "on")]
    pub on: bool,
    #[serde(default)]
    pub next_shot: u64,
}

pub(crate) fn on() -> bool {
    true
}

impl Turret {
    /// A new turret has no rounds: breaking one and setting it up again must not refill it.
    pub fn new(pos: Pos, kind: TurretKind) -> Turret {
        Turret { pos, kind, ammo: 0, on: true, next_shot: 0 }
    }

    /// Whether a colonist should bring a new barrel.
    pub fn low(&self) -> bool {
        self.ammo * 4 <= self.kind.magazine()
    }

    fn muzzle(&self) -> Vec3 {
        [f64::from(self.pos[0]) + 0.5, f64::from(self.pos[1]) + 1.1, f64::from(self.pos[2]) + 0.5]
    }
}

/// The chance to hit at `away` blocks somebody behind `cover`.
pub fn hit_chance(gun: &Gun, away: f64, cover: f64) -> f64 {
    let [near, far] = gun.accuracy;
    (near + (far - near) * (away / gun.range).clamp(0.0, 1.0)) * (1.0 - cover)
}

impl Camp {
    /// The turrets that shoot at whoever comes into range.
    pub fn live_turrets(&self) -> impl Iterator<Item = &Turret> {
        let d = &self.rt.defences;
        self.defences.turrets.iter().take(self.cap_of(Cap::Turrets) as usize).filter(|t| t.on && t.ammo > 0 && d.powered.contains(&t.pos))
    }

    /// Whether the turret at `pos` is among those the settlement's cap lets work: the ones built first.
    pub fn working_turret(&self, pos: Pos) -> bool {
        self.defences.turrets.iter().take(self.cap_of(Cap::Turrets) as usize).any(|t| t.pos == pos)
    }
}

pub(crate) fn step(camps: &mut [Camp], i: usize, w: &mut dyn World, now: u64, out: &mut Vec<Effect>) {
    if !scheduler::due(now, SCAN_EVERY, camps[i].colony_id) {
        return;
    }
    let camp = &camps[i];
    let ready: Vec<Turret> = camp.live_turrets().filter(|t| now >= t.next_shot && w.chunk_ticking(t.pos)).cloned().collect();
    let Some(first) = ready.first() else { return };
    let (mut min, mut max) = (first.pos, first.pos);
    for t in &ready {
        let r = t.kind.gun().range.ceil() as i32;
        min = [0, 1, 2].map(|k| min[k].min(t.pos[k] - r));
        max = [0, 1, 2].map(|k| max[k].max(t.pos[k] + r));
    }
    let (foes, others): (Vec<Body>, Vec<Body>) = w.bodies_in(min, max).into_iter().partition(|b| may_hit(camps, i, Weapon::Turret, b));
    if foes.is_empty() {
        return;
    }
    for t in ready {
        let (gun, from) = (t.kind.gun(), t.muzzle());
        let mut near: Vec<(f64, &Body)> = foes.iter().map(|b| (distance(from, b.middle()), b)).filter(|(d, _)| (gun.min_range..=gun.range).contains(d)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.uuid.cmp(&b.1.uuid)));
        let aim = near.into_iter().take(LOOKS).find(|(_, b)| {
            w.clear_between(from, b.middle()) && super::ranged::clear_line(from, b.middle(), others.iter().map(|o| o.feet))
        });
        let Some((away, body)) = aim else { continue };
        let shelter = cover::chance(&|p| cover::of_world(w, p), block_of(body.feet), from);
        let seed = now ^ (t.pos[0] as u64) << 40 ^ (t.pos[1] as u64) << 20 ^ (t.pos[2] as u64).rotate_left(7);
        let hits = (roll(seed) % 10_000) as f64 / 10_000.0 < hit_chance(&gun, away, shelter);
        if hits {
            out.push(Effect::Strike { body: body.uuid, amount: gun.damage, hurt: t.kind.hurt() });
        }
        let mut to = body.middle();
        if !hits {
            to[1] += 1.5;
        }
        out.push(Effect::Tracer { from, to, kind: t.kind });
        if let Some(own) = camps[i].defences.turrets.iter_mut().find(|o| o.pos == t.pos) {
            own.ammo -= 1;
            own.next_shot = now + gun.every;
        }
    }
}

/// The turret at `pos` was destroyed: it blows up and tears down the turrets right next to it, each of which blows up once its block is gone.
pub(crate) fn blow_up(camps: &mut [Camp], i: usize, w: &mut dyn World, pos: Pos, out: &mut Vec<Effect>) {
    camps[i].defences.forget(pos);
    let near = |p: Pos| (0..3).all(|k| (p[k] - pos[k]).abs() <= CHAIN);
    out.extend(camps[i].defences.turrets.iter().filter(|t| near(t.pos)).map(|t| Effect::Remove { pos: t.pos }));
    detonate(camps, i, w, Weapon::Turret, centre(pos), EXPLOSION, true, out);
}
