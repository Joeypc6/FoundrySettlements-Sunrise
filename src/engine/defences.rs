//! DEF (#851): Sunrise adapter of the traps, turrets, mortars and cover.
//!
//! Re-entrancy: `block_changed` and `break_block` only push onto `NOTES` (never held across a host call), drained by
//! the level tick. The step runs with the state held and hurts nobody; [`apply`] does, once the state is free.

use super::state::try_with_state;
use super::{animals, kind_of, lang};
use crate::core::claims::Claim;
use crate::core::defences::{self, Body, Charge, Device, Effect, Note, STUN_TICKS, Who, is_construct, is_neutral};
use crate::core::mobs::piglins;
use crate::core::permissions::Action;
use crate::core::turrets::TurretKind;
use crate::core::{Creature, Line, Pos, Vec3, cover};
use crate::line;
use mod_api::*;
use std::ops::ControlFlow;
use std::sync::{Mutex, OnceLock};

/// More than one `/fill` changes.
const NOTES_CAP: usize = 40_000;
/// Blocks between two marks of a tracer.
const TRACER_STEP: f64 = 2.0;

#[derive(Default)]
struct Notes {
    /// Devices the crew or a member is taking down.
    taken: Vec<Pos>,
    list: Vec<Note>,
}

static NOTES: Mutex<Notes> = Mutex::new(Notes { taken: Vec::new(), list: Vec::new() });

struct Particles {
    explosion: ParticleKey,
    flame: ParticleKey,
    spark: ParticleKey,
    foam: ParticleKey,
    star: ParticleKey,
    tracer: ParticleKey,
    smoke: ParticleKey,
}

static PARTICLES: OnceLock<Particles> = OnceLock::new();

pub(super) fn register(r: &mut dyn Registrar) {
    let _ = PARTICLES.set(Particles {
        explosion: r.particle_key("minecraft:explosion_emitter"),
        flame: r.particle_key("minecraft:flame"),
        spark: r.particle_key("minecraft:electric_spark"),
        foam: r.particle_key("minecraft:cloud"),
        star: r.particle_key("minecraft:end_rod"),
        tracer: r.particle_key("minecraft:crit"),
        smoke: r.particle_key("minecraft:large_smoke"),
    });
}

fn notes() -> std::sync::MutexGuard<'static, Notes> {
    NOTES.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn take_notes() -> Vec<Note> {
    let mut q = notes();
    q.taken.clear();
    std::mem::take(&mut q.list)
}

pub fn reset() {
    let _ = take_notes();
}

/// What the change of a block from `old` to `new` means for the ledgers.
pub(crate) fn note_change(old: &str, new: &str, pos: Pos) {
    if old == new {
        return;
    }
    let (gone, placed) = (Device::of_block(old), Device::of_block(new));
    if gone.is_none() && placed.is_none() {
        return;
    }
    let mut q = notes();
    if q.list.len() + 2 > NOTES_CAP {
        return;
    }
    if gone.is_some() {
        let taken_down = q.taken.contains(&pos);
        q.list.push(Note::Gone { pos, taken_down });
    }
    if let Some(device) = placed {
        q.list.push(Note::Placed { pos, device });
    }
}

/// `Hooks::block_changed`. Never touches the state.
pub fn block_changed(level: &dyn LevelHost, event: &BlockChangedEvent) {
    if event.dimension != LevelDimension::Overworld {
        return;
    }
    let states = level.block_states();
    let Some(meta) = states.metadata() else { return };
    let (Ok(old), Ok(new)) = (meta.name(event.old.block()), meta.name(event.new.block())) else { return };
    note_change(old, new, [event.pos.x, event.pos.y, event.pos.z]);
}

/// `Hooks::break_block`: a device its own people take down does not blow up. Never touches the state.
pub fn break_block(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    if !event.state.block().id(&*host).is_some_and(|id| Device::of_block(id).is_some()) {
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let uuid = player.uuid();
    let crew = uuid == super::FAKE_UUID;
    let here = player.level(&*host).is_some_and(|level| host.level(super::DIMENSION) == Some(level));
    if crew || (here && super::townhall::member(uuid, event.pos)) {
        notes().taken.push(event.pos);
    }
}

/// The living things between `min` and `max`, as the defences see them.
pub(super) fn bodies(host: &mut dyn ServerHost, level: LevelRef, min: Pos, max: Pos) -> Vec<Body> {
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min.map(f64::from), max.map(|v| f64::from(v) + 1.0), &mut |e| {
        if host.living(e).is_some() && e.is_alive(&*host) == Some(true) {
            found.push(e);
        }
        ControlFlow::Continue(())
    });
    found.into_iter().filter_map(|e| body(host, e)).collect()
}

fn body(host: &mut dyn ServerHost, e: EntityRef) -> Option<Body> {
    let uuid = e.uuid(host)?;
    let host: &dyn ServerHost = &*host;
    let feet = e.position(host)?;
    let height = e.bounding_box(host).map_or(1.8, |[low, high]| high[1] - low[1]);
    let kind = kind_of(host, e);
    let flags = animals::table::get(e.id().get());
    let who = match kind.as_str() {
        _ if flags.downed || flags.corpse => Who::Other,
        super::COLONIST => Who::Colonist,
        "minecraft:player" => {
            let mode = host.player(uuid).and_then(|p| p.game_mode(host));
            if matches!(mode, Some(GameMode::Survival | GameMode::Adventure)) { Who::Player } else { Who::Other }
        }
        _ => match flags.owner {
            Some(owner) => Who::Animal(owner),
            None if super::mobs::golems::is_hostile_target(host, e) && !(is_neutral(&kind) && host.mob(e).and_then(|m| m.target(host)).is_none()) => Who::Foe,
            None => Who::Other,
        },
    };
    let construct = is_construct(&kind);
    let piglin = piglins::is_piglin(&kind).then(|| Creature {
        pos: feet,
        mad: flags.mad,
        carrying_loot: flags.loot,
        prey: super::mobs::piglins::prey_of(host, e),
        kind,
        ..Default::default()
    });
    Some(Body { uuid, feet, height, who, construct, piglin })
}

/// Does to the world what the step decided. Runs with the state free, because hurting fires hooks.
pub(super) fn apply(host: &mut dyn ServerHost, level: LevelRef, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::Strike { body, amount, hurt } => {
                if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(body)) {
                    let _ = e.hurt(host, hurt.damage_type(), amount, None, None);
                }
            }
            Effect::Burn { body, ticks } => {
                if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(body)) {
                    let _ = e.set_remaining_fire_ticks(host, ticks);
                }
            }
            Effect::Pulse { body, construct } => pulse(host, level, body, construct),
            Effect::Boom { at, charge, radius } => boom(host, level, at, charge, radius),
            Effect::Tracer { from, to, kind } => tracer(host, level, from, to, kind),
            Effect::Launch { at } => {
                let _ = level.play_sound(host, "minecraft:entity.firework_rocket.launch", at, SoundSource::Blocks, 3.0, 0.5, None);
                puff(host, level, |p| p.smoke, [at[0], at[1] + 0.8, at[2]], 0.2, 12);
            }
            Effect::Arm { pos, armed } => {
                let value = if armed { "true" } else { "false" };
                let _ = level.set_block_property(host, pos, "armed", value, BlockUpdateFlags::CLIENTS);
            }
            Effect::Remove { pos } => remove(host, level, pos),
        }
    }
}

/// Takes the shield of a body away for a while, and stops a construct in its tracks.
fn pulse(host: &mut dyn ServerHost, level: LevelRef, body: u128, construct: bool) {
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(body)) else { return };
    let Some(living) = host.living(entity) else { return };
    let _ = living.set_absorption(host, 0.0);
    if living.is_blocking(&*host) == Some(true) {
        let _ = living.release_using_item(host);
    }
    if let Some(player) = host.player(body) {
        let _ = player.set_item_cooldown(host, "minecraft:shield", STUN_TICKS);
    }
    if !construct {
        return;
    }
    // One of the Remnant's takes it as any shock, with the same time to adapt.
    if crate::core::mobs::constructs::is_construct(&super::kind_of(&*host, entity)) {
        return super::mobs::constructs::shock(host, level, entity);
    }
    for effect in ["minecraft:slowness", "minecraft:weakness"] {
        if let Some(key) = host.effect_key(effect) {
            let _ = living.add_effect(host, &ActiveEffect::new(key, STUN_TICKS, 9, false, true, true));
        }
    }
}

fn puff(host: &mut dyn ServerHost, level: LevelRef, pick: fn(&Particles) -> ParticleKey, at: Vec3, spread: f64, count: i32) {
    if let Some(particles) = PARTICLES.get() {
        let _ = level.send_particles(host, &ParticleOptions::simple(pick(particles)), None, at, [spread; 3], 0.02, count);
    }
}

fn boom(host: &mut dyn ServerHost, level: LevelRef, at: Vec3, charge: Charge, radius: f64) {
    let spread = radius / 2.0;
    let sound = match charge {
        Charge::Blast | Charge::Starfall => "minecraft:entity.generic.explode",
        Charge::Flame => "minecraft:item.firecharge.use",
        Charge::Pulse => "minecraft:block.beacon.deactivate",
        Charge::Foam => "minecraft:block.fire.extinguish",
    };
    let volume = if charge == Charge::Starfall { 8.0 } else { 2.0 };
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, volume, 1.0, None);
    match charge {
        Charge::Blast => puff(host, level, |p| p.explosion, at, 0.0, 1),
        Charge::Flame => puff(host, level, |p| p.flame, at, spread, 80),
        Charge::Pulse => puff(host, level, |p| p.spark, at, spread, 80),
        Charge::Foam => puff(host, level, |p| p.foam, at, spread, 80),
        Charge::Starfall => {
            puff(host, level, |p| p.explosion, at, spread, 8);
            puff(host, level, |p| p.star, at, spread, 120);
        }
    }
}

fn tracer(host: &mut dyn ServerHost, level: LevelRef, from: Vec3, to: Vec3, kind: TurretKind) {
    let pitch = match kind {
        TurretKind::Sentry => 1.6,
        TurretKind::Autocannon => 1.0,
        TurretKind::Longshot => 0.6,
    };
    let _ = level.play_sound(host, "minecraft:entity.firework_rocket.blast", from, SoundSource::Blocks, 1.5, pitch, None);
    let steps = (defences::distance(from, to) / TRACER_STEP).ceil().max(1.0) as i32;
    for step in 0..=steps {
        let share = f64::from(step) / f64::from(steps);
        puff(host, level, |p| p.tracer, [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * share), 0.0, 1);
    }
}

fn remove(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let there = level.block_state(&*host, pos).and_then(|s| s.block().id(&*host)).is_some_and(|id| Device::of_block(id).is_some());
    let air = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok());
    if let Some(air) = air.filter(|_| there) {
        let _ = level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS);
    }
}

/// `Hooks::right_click_block`: an empty hand reads a device, a sneaking one switches a turret or mortar on or off.
pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.dimension != LevelDimension::Overworld || event.click.hand != Hand::Main || event.click.stack.is_some() {
        return Flow::Continue;
    }
    let pos = event.click.pos;
    let Some(player) = host.player(event.click.player) else { return Flow::Continue };
    let Some(level) = player.level(&*host) else { return Flow::Continue };
    let device = level.block_state(&*host, pos).and_then(|s| s.block().id(&*host)).and_then(Device::of_block);
    let Some(device) = device else { return Flow::Continue };
    let sneaking = player
        .body(&*host)
        .is_some_and(|b| b.entity().is_shift_key_down(&*host) == Some(true) || b.entity().is_crouching(&*host) == Some(true));
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let Some(line) = click(player.uuid(), pos, device, sneaking, now) else { return Flow::Continue };
    let _ = player.tell(host, lang::text(&line));
    *event.cancellation_result = InteractionResult::Consume;
    Flow::Cancel
}

/// The state half of a click on `device`; `None` while the state is held elsewhere.
pub(crate) fn click(who: u128, pos: Pos, device: Device, sneaking: bool, now: u64) -> Option<Line> {
    try_with_state(|state| {
        let Some(i) = state.camps.iter().position(|c| Claim::of(c).holds(pos)) else {
            return line!("message.foundry_settlements.defence_unclaimed", "It stands on no settlement's land, so nobody arms it.");
        };
        let camp = &mut state.camps[i];
        if !camp.admits(who) {
            return line!("message.foundry_settlements.defence_foreign", "It belongs to another settlement.");
        }
        let full = || line!("message.foundry_settlements.defence_full", "This settlement already keeps %s devices.", defences::MAX_DEVICES);
        if camp.defences.device_at(pos) != Some(device) {
            if !camp.register_device(pos, device) {
                return full();
            }
            state.dirty = true;
        }
        if sneaking && !matches!(device, Device::Trap(_)) {
            if !camp.can(who, Action::ManageDefences) {
                return line!("message.foundry_settlements.defence_denied", "Your rank may not command the defences.");
            }
            camp.defences.toggle(pos);
            state.dirty = true;
        }
        camp.device_status(pos, now).unwrap_or_else(full)
    })
}

/// `Hooks::projectile_impact`: an arrow that the cover beside a colonist or raider stops flies past them.
pub fn cover_stops(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) -> bool {
    let shot_at = event.entity_kind == super::COLONIST || super::raid_damage::is_raider(event.entity_kind);
    if !shot_at || !super::hitscan::is_arrow(event.kind) || event.dimension != super::DIMENSION {
        return false;
    }
    let host: &dyn ServerHost = &*host;
    let Some(level) = host.level(super::DIMENSION) else { return false };
    let Some(victim) = event.entity else { return false };
    let Some(feet) = host.entity(victim).and_then(|e| e.position(host)) else { return false };
    let Some(from) = host.entity(event.owner).and_then(|e| e.position(host)) else { return false };
    let full = |p: Pos| level.block_face_sturdy(host, p, BlockFace::Up, SupportType::Full) == Some(true);
    let cover_at = |p: Pos| {
        let id = level.block_state(host, p).and_then(|s| s.block().id(host));
        id.map_or(0.0, |id| cover::of_block(id, full(p), full([p[0], p[1] + 1, p[2]])))
    };
    let chance = cover::chance(&cover_at, crate::core::camp::block_of(feet), from);
    cover::stops(chance, event.projectile, victim)
}
