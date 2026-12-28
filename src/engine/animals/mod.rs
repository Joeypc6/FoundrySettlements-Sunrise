//! The ANIMALS adapter (specs/ANIMALS.md). S0 owns this file, `table` and `commands`: it fans each
//! hook out to the slice files, so a slice edits only its own file.

pub mod allegiance;
pub mod bond;
pub mod butcher;
pub mod carry;
pub mod commands;
pub mod corpse;
pub mod creeper;
pub mod downed;
pub mod gather;
mod given_wolf;
pub mod goals;
pub mod herd;
pub mod horse;
pub mod horse_recovery;
pub mod hunger;
pub mod lying_client;
pub mod mobrules;
pub mod pens;
pub mod rescue;
pub mod revenge;
pub mod table;
pub mod tame;
pub mod train;
pub mod trained;
pub mod volatile_oil;
pub mod window;

use crate::core::animals::data::AnimalDef;
use crate::core::animals::mobrules::MobRule;
use crate::core::animals::{self, AnimalData, Note, Owner};
use crate::core::events::{is_wild_animal_spawn, wildlife_roll, wildlife_spawn_kept};
use crate::engine::state::State;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

const ANIMAL_MAP: &str = "foundry_settlements:animal";
const MOB_RULES_MAP: &str = "foundry_settlements:mob_rules";
const FOOD_MAP: &str = "foundry_settlements:animal_food";

static SAVED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();

const CODEC: AttachmentCodec<Compound> = AttachmentCodec { encode: |c, _| Ok(Some(c.clone())), decode: |c, _| Ok(c.clone()) };

fn json(tag: &Tag) -> ::serde_json::Value {
    use ::serde_json::{Value, json};
    match tag {
        Tag::Byte(n) => json!(n),
        Tag::Short(n) => json!(n),
        Tag::Int(n) => json!(n),
        Tag::Long(n) => json!(n),
        Tag::Float(bits) => json!(f32::from_bits(*bits)),
        Tag::Double(bits) => json!(f64::from_bits(*bits)),
        Tag::String(s) => s.to_string().map(Value::String).unwrap_or(Value::Null),
        Tag::List(list) => Value::Array(list.iter().map(json).collect()),
        Tag::Compound(c) => Value::Object(c.iter().filter_map(|(k, v)| Some((k.to_string().ok()?, json(v)))).collect()),
        _ => Value::Null,
    }
}

/// A data-map value of the right shape; anything else is refused whole and logged.
pub(crate) fn decoded<T: ::serde::de::DeserializeOwned>(map: &str, tag: &Tag) -> Option<T> {
    ::serde_json::from_value(json(tag)).map_err(|e| log::error!("{map}: a value is refused: {e}")).ok()
}

/// The pack merge: the later compound's fields replace the earlier one's.
fn overlay(existing: &Tag, incoming: &Tag) -> Result<Tag, String> {
    let (Tag::Compound(old), Tag::Compound(new)) = (existing, incoming) else {
        return Err("expected a compound".into());
    };
    let mut merged = old.clone();
    for (k, v) in new.iter() {
        merged.insert(k.clone(), v.clone());
    }
    Ok(Tag::Compound(merged))
}

struct AnimalMap;

impl DataMap for AnimalMap {
    type Entry = EntityTypeKey;
    type Value = AnimalDef;

    fn id(&self) -> &str {
        ANIMAL_MAP
    }

    fn decode(&self, value: &Tag) -> Option<AnimalDef> {
        decoded(ANIMAL_MAP, value)
    }

    fn sync(&self) -> DataMapSync {
        DataMapSync::Optional
    }

    fn merge(&self, _context: &dyn DataMapContext, _entry: &Identifier, existing: &Tag, incoming: &Tag) -> Result<Tag, String> {
        overlay(existing, incoming)
    }
}

struct MobRulesMap;

impl DataMap for MobRulesMap {
    type Entry = EntityTypeKey;
    type Value = MobRule;

    fn id(&self) -> &str {
        MOB_RULES_MAP
    }

    fn decode(&self, value: &Tag) -> Option<MobRule> {
        decoded(MOB_RULES_MAP, value)
    }

    fn merge(&self, _context: &dyn DataMapContext, _entry: &Identifier, existing: &Tag, incoming: &Tag) -> Result<Tag, String> {
        overlay(existing, incoming)
    }
}

struct FoodMap;

impl DataMap for FoodMap {
    type Entry = ItemKey;
    type Value = f32;

    fn id(&self) -> &str {
        FOOD_MAP
    }

    fn decode(&self, value: &Tag) -> Option<f32> {
        decoded(FOOD_MAP, value)
    }
}

/// S0.
pub fn register(r: &mut dyn Registrar) {
    horse_recovery::register(r);
    if let Ok(key) = r.register_attachment_type(AttachmentDescriptor::new(animals::ATTACHMENT, Compound::new).serialize(CODEC)) {
        let _ = SAVED.set(key);
    }
    r.register_data_map(AnimalMap);
    r.register_data_map(MobRulesMap);
    r.register_data_map(FoodMap);
    downed::register(r);
    tame::register(r);
    mobrules::register(r);
    corpse::register(r);
    lying_client::register(r);
    butcher::register(r);
    hunger::register(r);
    volatile_oil::register(r);
    creeper::register(r);
}

fn map_value<T: ::serde::de::DeserializeOwned>(host: &dyn Host, registry: &str, entry: &str, map: &str) -> Option<T> {
    data_map_value(host, registry, entry, map).ok().flatten().and_then(|tag| decoded(map, tag))
}

/// The data-map values of a kind; `None` when it is not tameable. S0.
pub fn def(host: &dyn Host, kind: &str) -> Option<AnimalDef> {
    if crate::core::animals::data::is_refused_kind(kind) {
        return None;
    }
    let mut d: AnimalDef = match map_value(host, "minecraft:entity_type", kind, ANIMAL_MAP) {
        Some(mapped) => mapped,
        None => unlisted(host, kind)?,
    };
    if let Some(size) = crate::engine::health::body_size(host, kind, crate::core::health::Stage::Adult) {
        d.body_size = Some(size);
    }
    Some(d)
}

/// Whether a data map or tag names the kind, rather than the unlisted default.
pub(crate) fn listed(host: &dyn Host, kind: &str) -> bool {
    map_value::<AnimalDef>(host, "minecraft:entity_type", kind, ANIMAL_MAP).is_some()
}

/// The default for a mod's mob nobody listed, read from its spawn group and tags.
fn unlisted(host: &dyn Host, kind: &str) -> Option<AnimalDef> {
    use crate::core::animals::data;
    if !data::is_mod_kind(kind) {
        return None;
    }
    let health = crate::engine::health::known_health(host, kind);
    let excluded = data::NOT_ANIMAL_TAGS.iter().any(|tag| host.entity_type_in_tag(kind, tag));
    unlisted_as(kind, health, category_of(host, kind)?, excluded)
}

/// [`unlisted`] for what is known of the kind; without its health it could be a boss.
fn unlisted_as(kind: &str, health: Option<f32>, category: MobCategory, excluded: bool) -> Option<AnimalDef> {
    use crate::core::animals::data;
    let monster = category == MobCategory::Monster;
    let boss = f64::from(health?) >= data::BOSS_HEALTH && monster;
    data::unlisted(kind, monster, matches!(category, MobCategory::Creature | MobCategory::Axolotls), excluded || boss)
}

/// A kind's spawn group never changes, so a found one is kept.
pub(crate) fn category_of(host: &dyn Host, kind: &str) -> Option<MobCategory> {
    static SEEN: RwLock<BTreeMap<String, MobCategory>> = RwLock::new(BTreeMap::new());
    if let Some(found) = SEEN.read().unwrap_or_else(|e| e.into_inner()).get(kind) {
        return Some(*found);
    }
    let key = host.entity_type_keys().into_iter().find(|&k| k.id(host).is_some_and(|n| n.as_str() == kind))?;
    let category = key.category(host)?;
    SEEN.write().unwrap_or_else(|e| e.into_inner()).insert(kind.to_owned(), category);
    Some(category)
}

/// S0.
pub fn mob_rule(host: &dyn Host, kind: &str) -> Option<MobRule> {
    map_value(host, "minecraft:entity_type", kind, MOB_RULES_MAP)
}

/// Nutrition of an item for animals, when the food map lists it. S0.
pub fn food_value(host: &dyn Host, item: &str) -> Option<f32> {
    map_value(host, "minecraft:item", item, FOOD_MAP)
}

/// The animal's saved data, its clocks past any time its settlement stood still (loaded or not). S0.
pub fn read(host: &mut dyn ServerHost, animal: EntityRef) -> Option<AnimalData> {
    let saved = SAVED.get()?;
    let data = saved.get_existing(host, Holder::Entity(animal.id().get()), |v| v.cloned()).ok()??;
    let Some(Tag::ByteArray(bytes)) = data.get(&JavaString::from("json")) else { return None };
    let mut data: AnimalData = ::serde_json::from_slice(bytes).map_err(|e| log::error!("an animal's saved data can't be read: {e}")).ok()?;
    if let Some(frozen) = frozen_for(&data) {
        data.thaw(frozen);
    }
    Some(data)
}

/// How long the animal's settlement has stood still; `None` for nobody's animal and while that is not known.
fn frozen_for(data: &AnimalData) -> Option<u64> {
    match data.owner {
        Some(Owner::Colony(id)) => crate::engine::timing::frozen(id),
        _ => None,
    }
}

/// Saves the data as of now: with its settlement's time, whoever had the animal before. S0.
pub fn write(host: &mut dyn ServerHost, animal: EntityRef, data: &AnimalData) -> bool {
    let Some(saved) = SAVED.get() else { return false };
    let seen = match data.owner {
        Some(Owner::Colony(_)) => frozen_for(data).unwrap_or(data.frozen_seen),
        _ => 0,
    };
    let Ok(bytes) = ::serde_json::to_vec(&AnimalData { frozen_seen: seen, ..data.clone() }) else { return false };
    let mut out = Compound::new();
    out.insert(JavaString::from("json"), Tag::ByteArray(bytes));
    saved.set(host, Holder::Entity(animal.id().get()), out).is_ok()
}

/// The tameable animal nearest to a player, within 8 blocks. S0.
pub fn nearest(host: &mut dyn ServerHost, player: PlayerRef) -> Option<EntityRef> {
    let host: &dyn Host = host;
    let level = host.level(crate::engine::DIMENSION)?;
    let at = player.body(host)?.entity().position(host)?;
    let (min, max) = ([at[0] - 8.0, at[1] - 8.0, at[2] - 8.0], [at[0] + 8.0, at[1] + 8.0, at[2] + 8.0]);
    let mut best: Option<(f64, EntityRef)> = None;
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        let tameable = e.kind(host).and_then(|k| k.id(host)).is_some_and(|k| def(host, k.as_str()).is_some());
        if let Some(p) = e.position(host).filter(|_| tameable) {
            let d = (0..3).map(|i| (p[i] - at[i]).powi(2)).sum::<f64>();
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, e));
            }
        }
        std::ops::ControlFlow::Continue(())
    });
    best.map(|(_, e)| e)
}

/// The entity with `tag` within 96 blocks of a player (test aid).
pub fn tagged_near(host: &dyn Host, player: PlayerRef, tag: &str) -> Option<EntityRef> {
    let level = host.level(crate::engine::DIMENSION)?;
    let at = player.body(host)?.entity().position(host)?;
    let mut found = None;
    let _ = level.visit_entities_in(host, at.map(|v| v - 96.0), at.map(|v| v + 96.0), &mut |e| {
        if downed::has_tag(host, e, tag) {
            found = Some(e);
            return std::ops::ControlFlow::Break(());
        }
        std::ops::ControlFlow::Continue(())
    });
    found
}

/// Colony numbers, then each slice's work for the tick. S0.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let mut next = state.next_colony.max(state.camps.iter().map(|c| c.colony_id).max().unwrap_or(0));
    for camp in &mut state.camps {
        if camp.colony_id == 0 {
            next += 1;
            camp.colony_id = next;
            state.dirty = true;
        }
    }
    state.next_colony = next;
    allegiance::publish(host, level, state, now);
    table::tick(host, level, now);
    mobrules::level_tick(host, level, state, now);
    downed::level_tick(host, level, state, now);
    corpse::level_tick(host, level, state, now);
    revenge::level_tick(host, level, state, now);
    herd::level_tick(host, level, state, now);
    hunger::level_tick(host, level, state, now);
    pens::level_tick(host, level, state, now);
    rescue::level_tick(host, level, state, now);
    bond::level_tick(host, level, state, now);
    trained::level_tick(host, level, state, now);
    goals::level_tick(host, level, state, now);
    creeper::level_tick(host, level, state, now);
    volatile_oil::level_tick(host, level, state, now);
}

/// What a hook saw while the state was held. S0.
pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    crate::engine::state::with_state(|state| {
        bond::note(host, state, note);
        herd::note(host, state, note);
        tame::note(host, state, note);
        window::note(host, state, note);
    });
}

// ---- hooks (`lib.rs`). None locks the state here.

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    creeper::joined(entity, kind);
    crate::engine::health::meet(host, entity, kind);
    volatile_oil::joined(entity, kind);
    table::join(host, entity, kind);
    mobrules::joined(host, entity, kind);
    downed::joined(host, entity, kind);
    corpse::joined(host, entity, kind);
    carry::joined(host, entity, kind);
    tame::joined(host, entity, kind);
    herd::joined(host, entity, kind);
}

pub fn left(entity: u32) {
    volatile_oil::left(entity);
    table::leave(entity);
    trained::left(entity);
}

pub fn entity_tick(host: &mut HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
    downed::ticked(host, event);
    corpse::ticked(host, event);
    hunger::ticked(host, event);
}

pub fn living_heal(event: &mut LivingHealEvent<'_>) -> Flow {
    if matches!(corpse::healed(event), Flow::Cancel) {
        return Flow::Cancel;
    }
    downed::healed(event)
}

pub fn is_corpse(host: &dyn Host, entity: EntityRef) -> bool {
    corpse::is_corpse(host, entity)
}

pub fn living_death_downed(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    downed::death(host, event)
}

pub fn living_death_corpse(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    corpse::note_kill(host, event);
    let corpse = corpse::death(host, event);
    let creeper = creeper::death(host, event);
    if matches!(corpse, Flow::Cancel) || matches!(creeper, Flow::Cancel) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    corpse::drops(host, event)
}

pub fn incoming_damage(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if matches!(corpse::incoming(level, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    if matches!(allegiance::incoming(level, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    if matches!(mobrules::incoming(level, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    if matches!(creeper::incoming(level, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    downed::incoming(level, event)
}

pub fn damage_post(level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    downed::damaged(level, event);
    revenge::damaged(level, event);
    mobrules::damaged(level, event);
    trained::damaged(level, event);
}

pub fn conversion(host: &mut dyn ServerHost, event: &mut LivingConversionPreEvent<'_>) -> Flow {
    tame::conversion(host, event)
}

pub fn finalize_spawn(host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    if thinned_by_events(host, event) {
        event.spawn_cancelled = true;
        return Flow::Continue;
    }
    mobrules::finalize(host, event)
}

fn is_natural_spawn(reason: SpawnReason) -> bool {
    matches!(reason, SpawnReason::Natural | SpawnReason::ChunkGeneration)
}

fn thinned_by_events(host: &dyn Host, event: &FinalizeSpawnEvent<'_>) -> bool {
    if !is_natural_spawn(event.reason) || event.dimension != crate::engine::DIMENSION {
        return false;
    }
    let pos = [event.pos[0].floor() as i32, event.pos[1].floor() as i32, event.pos[2].floor() as i32];
    let Some((percent, published)) = crate::engine::crops::wildlife_percent_near(pos) else { return false };
    let category = host
        .entity_type_keys()
        .into_iter()
        .find(|&k| k.id(host).is_some_and(|n| n.as_str() == event.kind))
        .and_then(|k| k.category(host));
    let animal = matches!(
        category,
        Some(
            MobCategory::Creature
                | MobCategory::Axolotls
                | MobCategory::Ambient
                | MobCategory::UndergroundWaterCreature
                | MobCategory::WaterCreature
                | MobCategory::WaterAmbient
        )
    );
    is_wild_animal_spawn(animal, def(host, event.kind).as_ref())
        && !wildlife_spawn_kept(percent, wildlife_roll(pos, event.kind, published))
}

pub fn entity_size(host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
    downed::size(host, event);
}

pub fn render_living(host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
    lying_client::render(host, event)
}

pub fn entity_interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    creeper::interact(host, event)
        .or_else(|| butcher::interact(host, event))
        .or_else(|| corpse::interact(host, event))
        .or_else(|| tame::interact(host, event))
        .or_else(|| gather::interact(host, event))
        .or_else(|| hunger::interact(host, event))
        .or_else(|| trained::interact(host, event))
        .or_else(|| window::interact(host, event))
        .or_else(|| downed::interact(host, event))
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    if matches!(downed::change_target(host, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    if matches!(creeper::change_target(host, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    if matches!(allegiance::change_target(host, event), Flow::Cancel) {
        return Flow::Cancel;
    }
    mobrules::change_target(host, event)
}

pub fn explosion_detonate(host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
    volatile_oil::detonate(host, event);
    creeper::detonate(event);
}

pub fn reset() {
    table::reset();
    downed::reset();
    corpse::reset();
    hunger::reset();
    mobrules::reset();
    allegiance::reset();
    creeper::reset();
    volatile_oil::reset();
    revenge::reset();
    trained::reset();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_levels_own_spawns_are_thinned() {
        use SpawnReason::*;
        assert!([Natural, ChunkGeneration].into_iter().all(is_natural_spawn));
        let others = [
            Spawner, TrialSpawner, Reinforcement, Patrol, Structure, Event, Command, SpawnItemUse, MobSummoned,
            Conversion, Breeding, Triggered, Jockey, Dispenser, Bucket, Load, DimensionTravel,
        ];
        assert!(!others.into_iter().any(is_natural_spawn));
    }

    #[test]
    fn an_unlisted_mob_without_an_attribute_row_waits_for_the_health_of_one_met() {
        use crate::engine::health::{learnt_health, note_met};
        let taken = |kind: &str, category| unlisted_as(kind, learnt_health(kind), category, false).is_some();
        let (monster, animal) = (MobCategory::Monster, MobCategory::Creature);

        let small = "testmod:learnt_small";
        assert!(!taken(small, monster) && !taken(small, animal), "unknown");
        // A named boss or a baby met first tells nothing of the kind; a named pet does.
        let speaks = crate::engine::health::speaks_for_kind;
        assert!(speaks(false, false, false) && speaks(false, true, true));
        assert!(!speaks(false, true, false) && !speaks(true, false, false) && !speaks(true, true, true));
        assert!(!note_met(small, 1, 300.0, false) && !note_met(small, 2, 3.0, false));
        assert!(!taken(small, monster) && !taken(small, animal));
        assert!(note_met(small, 3, 14.0, true), "what was read without it is read again");
        assert!(taken(small, monster) && taken(small, animal));
        assert!(!note_met(small, 4, 300.0, false) && taken(small, monster));

        let boss = "testmod:learnt_boss";
        assert!(note_met(boss, 1, 300.0, true));
        assert!(!taken(boss, monster));
        assert!(taken(boss, animal), "the limit is for monsters, as with a kind that has a row");
        assert!(unlisted_as(boss, Some(14.0), animal, true).is_none(), "a tag keeps it out whatever its health");

        // An odd one without a name is outvoted, and counts once however often it loads.
        let odd = "testmod:learnt_odd";
        assert!(note_met(odd, 1, 300.0, true) && !note_met(odd, 1, 300.0, true));
        assert!(!taken(odd, monster));
        assert!(note_met(odd, 2, 14.0, true) && !note_met(odd, 3, 14.0, true));
        assert!(taken(odd, monster) && learnt_health(odd) == Some(14.0));
    }
}
