//! #217: loads `data/<ns>/foundry_health/` on every data reload and answers `/foundry health`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use mod_api::*;

use crate::core::health::{Creature, CreatureBody, FOLDER, HEALTH_PER_SCALE, HealthData, Observed, Stage};
use crate::engine::commands::{Answer, id, word};
use crate::{tr, trx};

static DATA: LazyLock<RwLock<Arc<HealthData>>> = LazyLock::new(|| RwLock::new(Arc::new(HealthData::builtin())));
/// Unlisted types already reported since the last reload.
static REPORTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files = context.list().filter_map(|id| match std::str::from_utf8(context.read(id)?) {
            Ok(text) => Some((id.namespace(), id.path(), text)),
            Err(e) => {
                log::warn!("foundry: health data {id} is not UTF-8: {e}");
                None
            }
        });
        let (data, problems) = HealthData::load(files);
        for problem in problems {
            log::warn!("foundry: health data {problem}");
        }
        Ok(Box::new(move || {
            *DATA.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(data);
            REPORTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:health")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the health data reload listener");
    }
}

fn data() -> Arc<HealthData> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}

/// How many ordinary mobs of a type are asked for their health.
const ASKED: usize = 9;

/// The full health of the mobs met of a type without an attribute row.
#[derive(Default)]
struct Met {
    /// Grown ones without a name of their own, each once.
    usual: Vec<(u128, f32)>,
    /// The first of the others: a baby or a named one can have any health.
    other: Option<f32>,
}

impl Met {
    /// The middle one, so an odd mob does not speak for its type once others are met.
    fn health(&self) -> Option<f32> {
        let mut all: Vec<f32> = self.usual.iter().map(|m| m.1).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len().checked_sub(1)? / 2).copied()
    }
}

static MET: RwLock<BTreeMap<String, Met>> = RwLock::new(BTreeMap::new());

fn row_health(host: &dyn Host, entity: &str) -> Option<f32> {
    host.entity_type_default_attribute(entity, "minecraft:max_health").map(|v| v as f32)
}

/// What ordinary mobs of the type told; `None` until one is met.
pub(super) fn learnt_health(entity: &str) -> Option<f32> {
    MET.read().unwrap_or_else(|e| e.into_inner()).get(entity)?.health()
}

/// As [`learnt_health`], from a baby or a named one while no other is met.
fn met_health(entity: &str) -> Option<f32> {
    let met = MET.read().unwrap_or_else(|e| e.into_inner());
    met.get(entity).and_then(|m| m.health().or(m.other))
}

/// The health of a type by its attribute row or by the mobs met, never a guess.
pub fn known_health(host: &dyn Host, entity: &str) -> Option<f32> {
    row_health(host, entity).or_else(|| learnt_health(entity))
}

/// Notes the health of the mob `who`; true when that changed what is learnt of its type.
pub(super) fn note_met(entity: &str, who: u128, health: f32, usual: bool) -> bool {
    if !health.is_finite() || health <= 0.0 {
        return false;
    }
    let mut all = MET.write().unwrap_or_else(|e| e.into_inner());
    let met = all.entry(entity.to_owned()).or_default();
    let before = met.health();
    if !usual {
        met.other.get_or_insert(health);
    } else if met.usual.len() < ASKED && met.usual.iter().all(|m| m.0 != who) {
        met.usual.push((who, health));
    }
    before != met.health()
}

/// Whether a mob's health tells that of its kind. A name may mark a boss, but a pet is named by its owner:
/// after a restart named pets can be the only ones of their kind around.
pub(super) fn speaks_for_kind(baby: bool, named: bool, tamed: bool) -> bool {
    !baby && (!named || tamed)
}

/// The world closes: another one may hold other mods' numbers.
pub fn reset() {
    MET.write().unwrap_or_else(|e| e.into_inner()).clear();
}

/// A mob joins a level: learns the health of a mod's type that has no attribute row.
pub fn meet(host: &mut dyn ServerHost, mob: EntityRef, entity: &str) {
    if !crate::core::animals::data::is_mod_kind(entity) || row_health(&*host, entity).is_some() {
        return;
    }
    if MET.read().unwrap_or_else(|e| e.into_inner()).get(entity).is_some_and(|m| m.usual.len() >= ASKED) {
        return;
    }
    let Some(living) = host.living(mob) else { return };
    let base = living.attribute_base(&*host, "minecraft:max_health").map(|v| v as f32);
    let health = base.or_else(|| living.max_health(&*host));
    let tamed = mob.tags(&*host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_TAMED));
    let usual = speaks_for_kind(living.baby(&*host) == Some(true), matches!(mob.custom_name(&*host), Ok(Some(_))), tamed);
    let (Some(health), Some(who)) = (health, mob.uuid(host)) else { return };
    if note_met(entity, who, health, usual) {
        // Both were filled without this health.
        REPORTED.lock().unwrap_or_else(|e| e.into_inner()).remove(entity);
        super::filth::forget_species();
    }
}

/// The full health of a type: a mod's mob that is only a content file has no attribute row, yet it lives.
fn type_health(row: Option<f32>, met: Option<f32>, category: MobCategory, tagged: bool) -> Option<f32> {
    row.or(met).or_else(|| (tagged || category != MobCategory::Misc).then_some(HEALTH_PER_SCALE))
}

fn observe(host: &dyn Host, entity: &str) -> Option<Observed> {
    let size = host.entity_type_dimensions(entity)?;
    let category = super::animals::category_of(host, entity)?;
    let tagged = |tag| host.entity_type_in_tag(entity, tag);
    let plan = crate::core::health::PLAN_TAGS.iter().find(|(tag, _)| tagged(tag)).map(|&(_, plan)| plan);
    Some(Observed {
        max_health: type_health(row_health(host, entity), met_health(entity), category, plan.is_some())?,
        width: size.width,
        height: size.height,
        monster: category == MobCategory::Monster,
        animal: matches!(category, MobCategory::Creature | MobCategory::Axolotls),
        aquatic: tagged("minecraft:aquatic")
            || matches!(category, MobCategory::UndergroundWaterCreature | MobCategory::WaterCreature | MobCategory::WaterAmbient),
        ambient: category == MobCategory::Ambient,
        misc: category == MobCategory::Misc,
        undead: tagged("minecraft:undead"),
        arthropod: tagged("minecraft:arthropod"),
        tagged: plan,
    })
}

fn resolve<'a>(data: &'a HealthData, host: &dyn Host, entity: &str) -> Option<Creature<'a>> {
    let creature = data.creature(entity, || observe(host, entity))?;
    if creature.is_fallback() && REPORTED.lock().unwrap_or_else(|e| e.into_inner()).insert(entity.to_owned()) {
        log::info!(
            "foundry: no health data for {entity}; using {} at health scale {:.2}, body size {:.2}",
            creature.entry.body,
            creature.entry.health_scale,
            creature.entry.body_size
        );
    }
    Some(creature)
}

pub fn part_hp(host: &dyn Host, entity: &str, part: &str, stage: Stage) -> Option<f32> {
    resolve(&data(), host, entity)?.part_hp(part, stage)
}

pub fn body_size(host: &dyn Host, entity: &str, stage: Stage) -> Option<f32> {
    Some(resolve(&data(), host, entity)?.body_size(stage))
}

pub fn corpse_hp(host: &dyn Host, entity: &str, stage: Stage) -> Option<f32> {
    Some(resolve(&data(), host, entity)?.corpse_hp(stage))
}

pub fn creature_body(host: &dyn Host, entity: &str, stage: Stage) -> Option<CreatureBody> {
    Some(CreatureBody::from_creature(&resolve(&data(), host, entity)?, stage))
}

pub fn plan_id(host: &dyn Host, entity: &str) -> Option<String> {
    Some(resolve(&data(), host, entity)?.entry.body.clone())
}

pub fn stage_size_factor(host: &dyn Host, entity: &str, stage: Stage) -> f32 {
    resolve(&data(), host, entity).map_or(1.0, |c| c.stage_size_factor(stage))
}

pub fn is_mechanical(host: &dyn Host, entity: &str) -> bool {
    resolve(&data(), host, entity).is_some_and(|c| c.is_mechanical())
}

fn number(v: f32) -> String {
    format!("{}", (v * 100.0).round() / 100.0)
}

fn say(host: &mut dyn ServerHost, line: Text) {
    let _ = host.commands().feedback(line, false);
}

fn show(host: &mut dyn ServerHost, cmd: &CommandInvocation, stage: Stage) -> Answer {
    let Some(entity) = id(cmd, "entity") else { return Ok(0) };
    let data = data();
    let Some(creature) = resolve(&data, &*host, entity) else {
        return Err(Box::new(trx!("message.foundry_settlements.health_none", "%s is not a known creature.", Text::literal(entity.to_owned()))));
    };
    say(
        host,
        tr!(
            "message.foundry_settlements.health_header",
            "%s: body %s, health scale %s, body size %s",
            entity,
            creature.entry.body,
            number(creature.health_scale(stage)),
            number(creature.body_size(stage))
        ),
    );
    if creature.is_fallback() {
        say(host, tr!("message.foundry_settlements.health_estimated", "Estimated: no health data lists this creature."));
    }
    let parts: Vec<String> = creature
        .part_groups(stage)
        .into_iter()
        .map(|(name, count, hp)| if count == 1 { format!("{name} {}", number(hp)) } else { format!("{name} x{count} {}", number(hp)) })
        .collect();
    say(host, tr!("message.foundry_settlements.health_parts", "Part hit points: %s", parts.join(", ")));
    Ok(1)
}

pub fn commands() -> Vec<CommandRegistration> {
    vec![
        Command::op("foundry health <entity:id>", 2).executes(|host, _source, cmd| show(host, cmd, Stage::Adult)),
        Command::op("foundry health <entity:id> <stage:word>", 2).executes(|host, _source, cmd| {
            let value = word(cmd, "stage").unwrap_or_default();
            let stage = Stage::parse(value).ok_or_else(|| {
                Box::new(trx!("message.foundry_settlements.health_bad_stage", "Unknown stage %s. Use adult, juvenile or baby.", Text::literal(value.to_owned())))
            })?;
            show(host, cmd, stage)
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::health::BIRD;

    #[test]
    fn a_mob_whose_type_has_no_attribute_row_still_has_a_body() {
        let text = std::fs::read_to_string("data/foundry_settlements/foundry_health/body/bird.json").unwrap();
        let (data, problems) = HealthData::load([("foundry_settlements", "body/bird", text.as_str())]);
        assert!(problems.is_empty(), "{problems:?}");
        let kind = "testmod:no_row_vulture";
        let scale = || {
            let observed = Observed {
                max_health: type_health(None, met_health(kind), MobCategory::Creature, true)?,
                width: 0.9,
                height: 1.4,
                monster: false,
                animal: true,
                aquatic: false,
                ambient: false,
                misc: false,
                undead: false,
                arthropod: false,
                tagged: Some(BIRD),
            };
            let mut body = CreatureBody::from_creature(&data.creature(kind, || Some(observed))?, Stage::Adult);
            assert!(crate::core::wound_debug::mark(&mut body, "cut", "torso"));
            Some(body.health_scale)
        };
        assert_eq!(scale(), Some(1.0));
        for health in [f32::NAN, 0.0] {
            assert!(!note_met(kind, 1, health, true));
        }
        assert_eq!(scale(), Some(1.0));
        assert!(!note_met(kind, 2, 30.0, false));
        assert_eq!(scale(), Some(1.5), "a baby or a named one tells while no other is met");
        assert!(note_met(kind, 3, 8.0, true));
        assert_eq!(scale(), Some(0.4));
    }

    #[test]
    fn a_type_that_does_not_live_has_no_health() {
        assert_eq!(type_health(None, None, MobCategory::Misc, false), None);
        assert_eq!(type_health(None, None, MobCategory::Misc, true), Some(HEALTH_PER_SCALE));
        assert_eq!(type_health(None, None, MobCategory::Monster, false), Some(HEALTH_PER_SCALE));
        assert_eq!(type_health(Some(50.0), Some(8.0), MobCategory::Creature, true), Some(50.0));
    }
}
