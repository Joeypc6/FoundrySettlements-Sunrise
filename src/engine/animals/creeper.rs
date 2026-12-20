//! The creeper rework (spec 9B). K1.

use crate::core::animals::creeper::{self as core, BURST, Blast, KIND, PER_TICK, QUEUE_MAX};
use crate::core::animals::volatile_oil::Source;
use crate::core::animals::{Owner, Settings};
use crate::core::claims::Claim;
use crate::core::permissions::Action;
use crate::engine::state::{State, try_with_state};
use super::volatile_oil::{bypasses, fire_setting, shielded};
use mod_api::*;
use std::collections::VecDeque;
use std::sync::{Mutex, RwLock};

struct DeathBlast {
    id: u32,
    at: [f64; 3],
    blast: Blast,
    killer: Option<Owner>,
    owner: Option<Owner>,
}

/// A creeper that swelled: it leaves no death event, so its body is laid the next tick.
struct SwellBody {
    id: u32,
    at: [f64; 3],
    name: Option<Text>,
    powered: bool,
}

static SETTINGS: RwLock<Option<Settings>> = RwLock::new(None);
static DEATHS: Mutex<VecDeque<DeathBlast>> = Mutex::new(VecDeque::new());
static SWELLS: Mutex<VecDeque<SwellBody>> = Mutex::new(VecDeque::new());
static BURNING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn settings() -> Settings {
    SETTINGS.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}

fn push<T>(queue: &Mutex<VecDeque<T>>, item: T) {
    let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() < QUEUE_MAX {
        queue.push_back(item);
    }
}

fn take<T>(queue: &Mutex<VecDeque<T>>) -> Vec<T> {
    let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
    let n = queue.len().min(PER_TICK);
    queue.drain(..n).collect()
}

fn is_creeper(host: &dyn Host, entity: EntityRef) -> bool {
    entity.kind(host).and_then(|k| k.id(host)).is_some_and(|k| k.as_str() == KIND)
}

/// The player or colony behind a kill: the attacker itself, or whoever owns the animal that attacked.
fn killer_of(host: &mut dyn ServerHost, causing: i32) -> Option<Owner> {
    let id = u32::try_from(causing).ok().filter(|id| *id > 0)?;
    let entity = host.entity(id)?;
    if entity.kind(&*host).and_then(|k| k.id(&*host)).is_some_and(|k| k.as_str() == "minecraft:player") {
        return entity.uuid(host).map(Owner::Player);
    }
    super::table::get(id).owner.or_else(|| host.living(entity).and_then(|l| l.owner(&*host)).map(Owner::Player))
}

fn powered(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    entity.nbt(host).is_some_and(|nbt| matches!(nbt.get(&JavaString::from("powered")), Some(Tag::Byte(1))))
}

/// Only an Overworld creeper that nobody is butchering blasts.
fn may_blast(level: Option<LevelRef>, overworld: Option<LevelRef>, butchered: bool) -> bool {
    !butchered && level.is_some() && level == overworld
}

/// K1.
pub fn register(_r: &mut dyn Registrar) {}

/// K1.
pub fn death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    if event.kind != KIND {
        return Flow::Continue;
    }
    let Some(entity) = host.entity(event.entity) else { return Flow::Continue };
    let butchered = super::corpse::butchering_pending(event.entity);
    if !may_blast(entity.level(&*host), host.level(crate::engine::DIMENSION), butchered) {
        return Flow::Continue;
    }
    let charged = powered(host, entity);
    if let (Some(blast), Some(at)) = (core::death_blast(event.source.damage_type, charged, &settings()), entity.position(&*host)) {
        let killer = killer_of(host, event.source.causing);
        let owner = super::table::get(event.entity).owner;
        push(&DEATHS, DeathBlast { id: event.entity, at, blast, killer, owner });
    }
    Flow::Continue
}

/// K1.
pub fn incoming(_level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if event.source.damage_type != BURST {
        return Flow::Continue;
    }
    if let Err(e) = event.container.set_new_damage(core::BURST_DAMAGE) {
        log::warn!("foundry: creeper burst damage not set: {e:?}");
    }
    if !core::burns_victims(&settings()) {
        return Flow::Continue;
    }
    let Ok(id) = u32::try_from(event.entity) else { return Flow::Continue };
    let mut burning = BURNING.lock().unwrap_or_else(|e| e.into_inner());
    if burning.len() < QUEUE_MAX * 4 && !burning.contains(&id) {
        burning.push(id);
    }
    Flow::Continue
}

/// K1: a tamed creeper targets nobody, whoever hits it.
pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    let entity = event.mob.entity();
    if event.new_target.is_some() && settings().animals && super::table::get(entity.id().get()).tamed && is_creeper(host, entity) {
        *event.new_target = None;
    }
    Flow::Continue
}

/// K1: only the owner may light a tamed creeper.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    let id = u32::try_from(event.entity).ok()?;
    let flags = super::table::get(id);
    let held = event.stack?.item().id(&*host)?.to_owned();
    if !flags.tamed || !settings().animals || !core::is_lighter(&held) || !is_creeper(&*host, host.entity(id)?) {
        return None;
    }
    let player = host.players().acting_player()?.uuid();
    let manages = |colony| {
        try_with_state(|s| {
            s.camps.iter().find(|c| c.colony_id == colony).is_some_and(|c| c.permissions.can_with_bypass(player, c.owner, Action::ManageHuts, false))
        })
        .unwrap_or(false)
    };
    (!core::may_light(flags.owner, player, manages)).then_some(InteractionResult::Fail)
}

/// K1.
pub fn griefing(host: &dyn Host, event: &mut EntityMobGriefingEvent) {
    let health = host.living(event.entity).and_then(|l| l.health(host)).unwrap_or(0.0);
    if core::swell_spares_blocks(&settings(), super::table::get(event.entity.id().get()).corpse, health) && is_creeper(host, event.entity) {
        event.can_grief = false;
    }
}

/// K1.
pub fn explosion_start(host: &mut dyn ServerHost, event: &mut ExplosionStartEvent<'_>) -> Flow {
    let blast = event.explosion;
    let rules = settings();
    if !core::keeps_body(&rules) || blast.dimension != DimensionKey::OVERWORLD || blast.damage_type == BURST {
        return Flow::Continue;
    }
    let Some(entity) = blast.source else { return Flow::Continue };
    if !is_creeper(&*host, entity) || super::table::get(entity.id().get()).corpse || entity.is_alive(&*host) != Some(true) {
        return Flow::Continue;
    }
    let Some(at) = entity.position(&*host) else { return Flow::Continue };
    let name = entity.custom_name(&*host).ok().flatten();
    let powered = powered(host, entity);
    push(&SWELLS, SwellBody { id: entity.id().get(), at, name, powered });
    Flow::Continue
}

fn lay_body(host: &mut dyn ServerHost, level: LevelRef, body: SwellBody) {
    // A blast another mod cancelled left the creeper standing.
    if !core::keeps_body(&settings()) || host.entity(body.id).is_some_and(|e| e.is_alive(&*host) == Some(true)) {
        return;
    }
    let Some(entity) = level.spawn_mob(host, KIND, body.at, SpawnReason::Conversion) else { return };
    if let Some(name) = body.name {
        if let Err(e) = entity.set_custom_name(host, Some(name)) {
            log::warn!("foundry: creeper body name not kept: {e:?}");
        }
    }
    if body.powered {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("powered"), Tag::Byte(1));
        let _ = entity.merge_nbt(host, nbt);
    }
    super::corpse::place(host, entity, KIND);
}

fn burst(host: &mut dyn ServerHost, level: LevelRef, state: &State, death: DeathBlast) {
    let claims: Vec<Claim> = state.camps.iter().map(Claim::of).collect();
    let by = core::blast_source(death.killer, death.owner, |owner| {
        state.camps.iter().find(|c| match owner {
            Owner::Colony(id) => c.colony_id == id,
            Owner::Player(player) => c.owner == player,
        }).map(|c| c.center)
    });
    let bypass = matches!(by, Source::Thrown(Some(p)) if bypasses(&*host, p, state.rules.op_bypass_level));
    let burns = fire_setting(&*host, state.rules.fire_spread);
    let plan = core::death_plan(&claims, by, death.at, death.blast.power, bypass, burns);
    let source = host.entity(death.id).filter(|e| e.level(&*host) == Some(level));
    let breaks = death.blast.break_blocks && plan.allowed;
    let interaction = if breaks { ExplosionInteraction::Mob } else { ExplosionInteraction::None };
    let settings = ExplosionSettings { damage_type: Some(BURST.into()), ..Default::default() };
    let fire = death.blast.fire && plan.fire;
    let shield = (!plan.allowed).then_some((claims, by, bypass));
    if let Err(e) = shielded(shield, || level.explode(host, source, death.at, death.blast.power, fire, interaction, settings)) {
        log::warn!("foundry: creeper death blast refused: {e:?}");
    }
}

/// K1.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, _now: u64) {
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = Some(Settings::of(&state.rules));
    if host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    for id in std::mem::take(&mut *BURNING.lock().unwrap_or_else(|e| e.into_inner())) {
        if let Some(entity) = host.entity(id) {
            let _ = entity.set_remaining_fire_ticks(host, core::BURST_FIRE_TICKS);
        }
    }
    for body in take(&SWELLS) {
        lay_body(host, level, body);
    }
    for death in take(&DEATHS) {
        burst(host, level, state, death);
    }
}

/// The probe the re-entry table runs: every lock the death hooks take, with no state and no host.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = settings();
    push(&DEATHS, DeathBlast { id, at: [0.0; 3], blast: Blast { power: 1.0, fire: false, break_blocks: false }, killer: None, owner: None });
    let _ = take(&DEATHS);
    let _ = take(&SWELLS);
    let _ = BURNING.lock().unwrap_or_else(|e| e.into_inner()).len();
}

/// K1.
pub fn reset() {
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = None;
    DEATHS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    SWELLS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    BURNING.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nether_or_butchered_creeper_does_not_blast() {
        let overworld = Some(LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD));
        let nether = Some(LevelRef::new(WorldEpoch::new(1), DimensionKey::NETHER));
        assert!(may_blast(overworld, overworld, false));
        assert!(!may_blast(nether, overworld, false));
        assert!(!may_blast(None, None, false));
        assert!(!may_blast(overworld, overworld, true));
    }
}
