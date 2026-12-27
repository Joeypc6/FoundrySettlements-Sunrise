//! GEAR (#853): the world side of the combat devices: their looks and sounds, rockets going off, a raider turned
//! on its own and a burnt brain.
//!
//! Rockets burst from the server tick end, where no state is held; the damage hook reads only [`FRENZIED`], and
//! [`detonate`] tries for the state and spares everyone when it is held.

use super::state::try_with_state;
use crate::core::animals::Owner;
use crate::core::garments::Quality;
use crate::core::utility_gear::{Blast, GearFx, Struck, rocket_hurts};
use crate::core::{Pos, Vec3};
use mod_api::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};

const MAX_BLASTS: usize = 32;
const DAMAGE: &str = "minecraft:damage";

static BLASTS: Mutex<Vec<Blast>> = Mutex::new(Vec::new());
/// The rocket going off now: its settlement's `colony_id` and whether a raider fired it.
static BURSTING: Mutex<Option<(u32, bool)>> = Mutex::new(None);
/// Raiders turned on their own, by entity id.
static FRENZIED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
static FX_KEYS: OnceLock<HashMap<&'static str, ParticleKey>> = OnceLock::new();

const DUST: &str = "minecraft:dust";
const SPARK: &str = "minecraft:electric_spark";
const SMOKE: &str = "minecraft:campfire_cosy_smoke";
const CLOUD: &str = "minecraft:cloud";
const FLAME: &str = "minecraft:flame";
const PUFF: &str = "minecraft:large_smoke";
const WARD_TINT: [f32; 4] = [0.45, 0.85, 1.0, 1.0];
/// Points of the ring around a ward.
const RING: u32 = 12;

pub fn register(r: &mut dyn Registrar) {
    let _ = FX_KEYS.set([DUST, SPARK, SMOKE, CLOUD, FLAME, PUFF].into_iter().map(|id| (id, r.particle_key(id))).collect());
}

/// The particles of a device: which, how far they spread, their speed and number.
fn looks(fx: GearFx) -> &'static [(&'static str, [f64; 3], f64, i32)] {
    match fx {
        GearFx::Ward => &[(DUST, [0.45, 0.6, 0.45], 0.0, 4)],
        GearFx::WardHit => &[(SPARK, [0.5, 0.7, 0.5], 0.1, 10)],
        GearFx::WardBreak => &[(SPARK, [0.6, 0.8, 0.6], 0.4, 40), (CLOUD, [0.4, 0.6, 0.4], 0.05, 8)],
        GearFx::SmokeBurst => &[(CLOUD, [1.0, 0.5, 1.0], 0.1, 40), (SMOKE, [2.0, 0.8, 2.0], 0.01, 30)],
        GearFx::Smoke => &[(SMOKE, [2.2, 1.0, 2.2], 0.005, 12), (CLOUD, [2.2, 1.0, 2.2], 0.01, 10)],
        GearFx::RodCharge => &[(SPARK, [0.3, 0.3, 0.3], 0.05, 6)],
        GearFx::RodFire => &[(SPARK, [0.3, 0.6, 0.3], 0.5, 40)],
        GearFx::RocketWarning => &[(FLAME, [0.3, 0.3, 0.3], 0.02, 12)],
        GearFx::RocketLaunch => &[(PUFF, [0.3, 0.2, 0.3], 0.05, 20), (FLAME, [0.2, 0.2, 0.2], 0.05, 10)],
        GearFx::RocketTrail => &[(PUFF, [0.05, 0.05, 0.05], 0.0, 2), (FLAME, [0.05, 0.05, 0.05], 0.0, 1)],
    }
}

fn heard(fx: GearFx) -> Option<(&'static str, f32, f32)> {
    match fx {
        GearFx::Ward | GearFx::Smoke | GearFx::RodCharge | GearFx::RocketTrail => None,
        GearFx::WardHit => Some(("minecraft:block.amethyst_block.hit", 1.0, 1.4)),
        GearFx::WardBreak => Some(("minecraft:block.glass.break", 1.2, 0.8)),
        GearFx::SmokeBurst => Some(("minecraft:block.fire.extinguish", 1.0, 0.7)),
        GearFx::RodFire => Some(("minecraft:entity.lightning_bolt.impact", 1.0, 1.6)),
        GearFx::RocketWarning => Some(("minecraft:entity.tnt.primed", 4.0, 0.6)),
        GearFx::RocketLaunch => Some(("minecraft:entity.firework_rocket.launch", 4.0, 0.6)),
    }
}

pub(super) fn fx(host: &mut dyn ServerHost, level: LevelRef, fx: GearFx, at: Vec3) {
    let Some(keys) = FX_KEYS.get() else { return };
    let worn = matches!(fx, GearFx::Ward | GearFx::WardHit | GearFx::WardBreak | GearFx::SmokeBurst);
    let middle = if worn { [at[0], at[1] + 1.0, at[2]] } else { at };
    for (id, spread, speed, count) in looks(fx) {
        let mut options = ParticleOptions::simple(keys[id]);
        if *id == DUST {
            options = options.with_color(WARD_TINT);
        }
        let _ = level.send_particles(host, &options, None, middle, *spread, *speed, *count);
        if fx == GearFx::Ward {
            for k in 0..RING {
                let turn = f64::from(k) / f64::from(RING) * std::f64::consts::TAU;
                let _ = level.send_particles(host, &options, None, [at[0] + turn.cos() * 0.95, at[1] + 1.0, at[2] + turn.sin() * 0.95], [0.0; 3], 0.0, 1);
            }
        }
    }
    if let Some((sound, volume, pitch)) = heard(fx) {
        level.play_sound(host, sound, middle, SoundSource::Neutral, volume, pitch, None);
    }
}

/// The charges already used of a device's stack.
pub(super) fn used(stack: &ItemStack) -> u32 {
    let damage = ComponentId::new(DAMAGE).and_then(|id| ItemResource::of(stack).component(&id));
    match damage {
        Some(Tag::Int(n)) => n.max(0) as u32,
        _ => 0,
    }
}

/// `stack` as a device of `quality` with `used` charges gone.
pub(super) fn dress(host: &dyn Host, stack: ItemStack, quality: Quality, used: u32) -> Option<ItemStack> {
    let stack = super::stack_quality::with_quality(host, stack, quality);
    if used == 0 {
        return Some(stack);
    }
    ItemResource::of(&stack).with_component(host, &ComponentId::new(DAMAGE)?, Tag::Int(used as i32)).ok()?.to_stack(stack.count())
}

pub(super) fn queue_blast(blast: Blast) {
    let mut queue = BLASTS.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() < MAX_BLASTS {
        queue.push(blast);
    }
}

/// Who `entity` is to a rocket; None: a thing, which rockets leave alone.
pub(super) fn struck(host: &mut dyn ServerHost, entity: EntityRef) -> Option<Struck> {
    let living = host.living(entity)?;
    let kind = super::kind_of(&*host, entity);
    let uuid = entity.uuid(host)?;
    if let Some(faction) = super::faction_npcs::faction_of(&*host, entity) {
        return Some(Struck::Faction(faction));
    }
    match kind.as_str() {
        "minecraft:armor_stand" | "minecraft:mannequin" => return None,
        "minecraft:player" => return Some(Struck::Player(uuid)),
        super::COLONIST => return Some(Struck::Colonist(uuid)),
        "minecraft:villager" | "minecraft:wandering_trader" | "minecraft:trader_llama" | "minecraft:iron_golem" => return Some(Struck::Guest),
        _ => {}
    }
    let owner = super::animals::read(host, entity).and_then(|d| d.owner).or_else(|| living.owner(&*host).map(Owner::Player));
    Some(owner.map_or(Struck::Foe, Struck::Animal))
}

/// `explosion_detonate` of a rocket: only whom it may hurt stays in the blast.
pub fn detonate(host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
    let Some((colony, hostile)) = *BURSTING.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    let hit: Vec<Option<(Struck, Pos)>> = event
        .entities
        .iter()
        .map(|&e| {
            let at = e.position(&*host)?;
            Some((struck(host, e)?, at.map(|v| v.floor() as i32)))
        })
        .collect();
    let hurt = judge(colony, hostile, &hit);
    let mut hurt = hurt.into_iter();
    event.entities.retain(|_| hurt.next() == Some(true));
}

fn judge(colony: u32, hostile: bool, hit: &[Option<(Struck, Pos)>]) -> Vec<bool> {
    try_with_state(|s| hit.iter().map(|h| h.is_some_and(|(who, at)| rocket_hurts(&s.camps, colony, hostile, who, at))).collect()).unwrap_or_default()
}

/// Sets off the rockets that landed this tick; they break no block.
pub(super) fn fire_blasts(host: &mut dyn ServerHost, level: LevelRef) {
    if BLASTS.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        return;
    }
    if try_with_state(|_| ()).is_none() {
        return;
    }
    for b in std::mem::take(&mut *BLASTS.lock().unwrap_or_else(|e| e.into_inner())) {
        let shooter = level.entity_by_uuid(&*host, EntityUuid(b.shooter));
        *BURSTING.lock().unwrap_or_else(|e| e.into_inner()) = Some((b.colony, b.hostile));
        let blast = level.explode(host, shooter, b.at, b.radius, false, ExplosionInteraction::None, ExplosionSettings::default());
        *BURSTING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Err(e) = blast {
            log::warn!("foundry: a rocket's blast was refused: {e:?}");
        }
    }
}

pub(super) fn frenzied(id: u32) -> bool {
    FRENZIED.lock().unwrap_or_else(|e| e.into_inner()).contains(&id)
}

pub(super) fn turn_on(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, wild: bool, foe: Option<u128>) {
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
    let id = entity.id().get();
    let was = {
        let mut all = FRENZIED.lock().unwrap_or_else(|e| e.into_inner());
        if wild { !all.insert(id) } else { all.remove(&id) }
    };
    if !wild && !was {
        return;
    }
    let target = foe.and_then(|u| level.entity_by_uuid(&*host, EntityUuid(u))).and_then(|e| host.living(e));
    if wild && target.is_none() {
        return;
    }
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_target(host, target);
    }
}

pub(super) fn forget(id: u32) {
    FRENZIED.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

pub(super) fn reset() {
    FRENZIED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    BLASTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *BURSTING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
const PROBE: Blast = Blast { at: [0.0; 3], radius: 2.0, shooter: 1, colony: 2, hostile: false };

/// What the damage hook and the rocket queue do, as the re-entrancy test runs it with the state held. The caller
/// takes `QUEUE_TEST_LOCK` before the state, as every other test does: the other way round two tests hang.
#[cfg(test)]
pub(crate) fn held_probe(id: u32) {
    reset();
    assert!(!frenzied(id));
    forget(id);
    queue_blast(PROBE);
    assert!(judge(PROBE.colony, false, &[Some((Struck::Foe, [0; 3]))]).is_empty(), "nobody is hurt while the state is held");
    assert!(try_with_state(|_| ()).is_none(), "the blasts wait while the state is held");
    assert_eq!(BLASTS.lock().unwrap_or_else(|e| e.into_inner()).len(), 1);
    reset();
}

#[cfg(test)]
mod gear_tests {
    use super::*;

    #[test]
    fn the_rocket_queue_is_bounded() {
        let _lock = super::super::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        for _ in 0..MAX_BLASTS + 5 {
            queue_blast(PROBE);
        }
        assert_eq!(BLASTS.lock().unwrap().len(), MAX_BLASTS);
        reset();
    }

    #[test]
    fn a_rockets_launch_and_a_wards_end_are_heard() {
        for loud in [GearFx::RocketWarning, GearFx::RocketLaunch] {
            assert!(heard(loud).unwrap().1 >= 4.0, "{loud:?} carries far");
        }
        assert!(heard(GearFx::WardBreak).is_some());
        assert!(!looks(GearFx::Ward).is_empty() && !looks(GearFx::Smoke).is_empty());
    }
}
