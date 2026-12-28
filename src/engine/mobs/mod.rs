pub mod apiary;
pub mod beasts;
pub mod boss;
pub mod commands;
pub mod constructs;
pub mod cure;
pub mod dangers;
pub mod enderman;
pub mod events;
pub mod golems;
pub mod illagers;
pub mod pack;
pub mod pets;
pub mod phantom;
pub mod piglins;
pub mod predator;
pub mod risen;
pub mod seller;
pub mod target;
pub mod water;
pub mod witch;

use crate::core::mobs::{Note, TAG_RISEN, WATER_LIFE_MAP, WaterLife};
use crate::engine::animals::table;
use crate::engine::state::State;
use mod_api::*;

struct WaterLifeMap;

impl DataMap for WaterLifeMap {
    type Entry = EntityTypeKey;
    type Value = WaterLife;

    fn id(&self) -> &str {
        WATER_LIFE_MAP
    }

    fn decode(&self, value: &Tag) -> Option<WaterLife> {
        let Tag::String(s) = value else {
            return None;
        };
        let text = s.to_string().ok()?;
        ::serde_json::from_value(::serde_json::Value::String(text)).ok()
    }
}

pub fn water_life(host: &dyn Host, kind: &str) -> Option<WaterLife> {
    let tag = data_map_value(host, "minecraft:entity_type", kind, WATER_LIFE_MAP).ok().flatten()?;
    let Tag::String(s) = tag else {
        return None;
    };
    let text = s.to_string().ok()?;
    ::serde_json::from_value(::serde_json::Value::String(text)).ok()
}

pub fn register(r: &mut dyn Registrar) {
    r.register_data_map(WaterLifeMap);
    pack::register(r);
    pets::register(r);
    predator::register(r);
    beasts::register(r);
    apiary::register(r);
    risen::register(r);
    cure::register(r);
    phantom::register(r);
    enderman::register(r);
    witch::register(r);
    golems::register(r);
    events::register(r);
    piglins::register(r);
    illagers::register(r);
    dangers::register(r);
    boss::register(r);
    seller::register(r);
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    table::publish_rules(&state.rules.mobs);
    target::level_tick(host, level, state, now);
    pack::level_tick(host, level, state, now);
    pets::level_tick(host, level, state, now);
    predator::level_tick(host, level, state, now);
    beasts::level_tick(host, level, state, now);
    apiary::level_tick(host, level, state, now);
    risen::level_tick(host, level, state, now);
    cure::level_tick(host, level, state, now);
    phantom::level_tick(host, level, state, now);
    enderman::level_tick(host, level, state, now);
    witch::level_tick(host, level, state, now);
    golems::level_tick(host, level, state, now);
    events::level_tick(host, level, state, now);
    piglins::level_tick(host, level, state, now);
    illagers::level_tick(host, level, state, now);
    dangers::level_tick(host, level, state, now);
    boss::level_tick(host, level, state, now);
    seller::level_tick(host, state, now);
}

pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    crate::engine::state::with_state(|state| {
        golems::note(host, state, note);
        boss::note(host, state, note);
        risen::note(host, state, note);
        enderman::note(host, state, note);
        witch::note(host, state, note);
        piglins::note(host, state, note);
    });
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    beasts::joined(host, entity, kind);
    golems::joined(host, entity, kind);
    risen::joined(host, entity, kind);
    illagers::joined(host, entity, kind);
    constructs::joined(host, entity, kind);
    phantom::joined(&*host, entity, kind);
}

pub fn left(entity: u32) {
    golems::left(entity);
    beasts::left(entity);
    witch::left(entity);
    enderman::left(entity);
}

pub fn finalize_spawn(host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    if matches!(beasts::finalize_spawn(host, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    witch::finalize_spawn(host, event)
}

pub fn entity_travel(host: &dyn Host, event: &EntityTravelToDimensionEvent<'_>) -> Flow {
    risen::travel(host, event)
}

pub fn mob_despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    beasts::mob_despawn(host, event);
    risen::mob_despawn(host, event);
    enderman::mob_despawn(host, event);
}

pub fn baby_entity_spawn(host: &mut dyn ServerHost, event: &mut BabyEntitySpawnEvent<'_>) -> Flow {
    beasts::baby_entity_spawn(host, event)
}

pub fn entity_place(host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) {
    golems::entity_place(host, event);
}

pub fn living_conversion_pre(host: &mut dyn ServerHost, event: &mut LivingConversionPreEvent<'_>) -> Flow {
    if host.entity(event.entity).and_then(|e| e.tags(&*host)).is_some_and(|t| t.contains(TAG_RISEN)) {
        return Flow::Cancel;
    }
    risen::conversion(host, event)
}

pub fn living_incoming_damage(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    golems::incoming_damage(level, event)
}

pub fn living_damage_post(level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    beasts::damage_post(level, event);
    witch::damage_post(level, event);
    piglins::damage_post(event);
}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    pack::living_death(host, event);
    predator::living_death(host, event);
    risen::living_death(host, event);
    enderman::living_death(host, event);
    piglins::living_death(host, event);
    illagers::living_death(host, event);
    dangers::living_death(host, event);
    boss::living_death(host, event);
    Flow::Continue
}

pub fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    risen::living_drops(host, event);
    beasts::living_drops(host, event)
}

pub fn living_change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    if matches!(constructs::change_target(host, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    if matches!(piglins::change_target(host, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    witch::change_target(host, event)
}

pub fn entity_mob_griefing(host: &dyn Host, event: &mut EntityMobGriefingEvent) {
    beasts::mob_griefing(host, event);
}

pub fn entity_interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    witch::interact(host, event).or_else(|| piglins::interact(host, event))
}

pub fn player_spawn_phantoms(host: &mut dyn ServerHost, event: &mut PlayerSpawnPhantomsEvent<'_>) -> Option<PhantomSpawnResult> {
    pets::player_spawn_phantoms(host, event).or_else(|| phantom::player_spawn_phantoms(host, event))
}

pub fn living_destroy_block(host: &mut dyn ServerHost, event: &mut LivingDestroyBlockEvent<'_>) -> Flow {
    enderman::destroy_block(host, event)
}

pub fn entity_change_block(host: &mut dyn ServerHost, event: &mut EntityChangeBlockEvent<'_>) {
    enderman::change_block(host, event);
}

pub fn ender_entity_teleport(context: &dyn LoopContext, event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
    enderman::teleport(context, event)
}

pub fn reset() {
    pack::reset();
    constructs::reset();
    pets::reset();
    predator::reset();
    beasts::reset();
    apiary::reset();
    risen::reset();
    cure::reset();
    phantom::reset();
    enderman::reset();
    witch::reset();
    golems::reset();
    events::reset();
    super::colonist_requests::reset();
    piglins::reset();
    illagers::reset();
    dangers::reset();
    boss::reset();
    super::wild::reset();
}
