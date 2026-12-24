//! Slaughter and butchering (spec 3.3, 5.7). A3.

use super::carry::set_no_gravity;
use super::downed::{game_time, has_tag};
use crate::core::animals::butcher::is_axe_id;
use crate::core::animals::corpse::{self as body, Stage};
use crate::core::animals::TAG_CORPSE;
use crate::core::{ColonistId, Pos, Reason};
use crate::engine::world::SunriseWorld;
use mod_api::*;
use std::sync::OnceLock;

const AXES_TAG: &str = "minecraft:axes";
const BURNT_FIRE_TICKS: i32 = 40;
const PLAYER_BUTCHER_DAMAGE: f32 = 1000.0;

static POOF: OnceLock<ParticleKey> = OnceLock::new();

/// Registers the butcher poof particle handle. A3.
pub fn register(r: &mut dyn Registrar) {
    let _ = POOF.set(r.particle_key("minecraft:poof"));
}

fn is_corpse(host: &dyn Host, entity: EntityRef) -> bool {
    super::table::get(entity.id().get()).corpse || has_tag(host, entity, TAG_CORPSE)
}

fn is_axe(host: &dyn Host, item: ItemKey) -> bool {
    if let Some(tag_key) = Identifier::parse(AXES_TAG).ok().and_then(|id| host.tags().key(&id)) {
        if host.tags().is_in_tag(item, tag_key.typed::<ItemKey>()) == Some(true) {
            return true;
        }
    }
    item.id(host).is_some_and(is_axe_id)
}

fn spawn_butcher_poof(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    let Some(&key) = POOF.get() else {
        return;
    };
    let options = ParticleOptions::simple(key);
    let _ = level.send_particles(host, &options, None, at, [0.3, 0.1, 0.3], 0.01, 4);
}

fn wear_player_hand(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, hand: Hand) {
    if player.game_mode(&*host) == Some(GameMode::Creative) {
        return;
    }
    let Some(body) = player.body(&*host) else { return };
    let Some(living) = host.living(body.entity()) else { return };
    let Some(stack) = living.with_hand_item(&*host, hand, |v| v.project()).flatten() else { return };
    if let Ok(worn) = stack.hurt_and_break(host, level, 1, None) {
        let _ = living.set_hand_item(host, hand, worn);
    }
}

/// Forces a lethal blow on `animal` so knock-out rolls are skipped and a corpse stays when `animal_corpses` is on (spec 5.7). A3.
pub fn slaughter(w: &mut SunriseWorld<'_, '_>, _c: ColonistId, animal: EntityRef) -> Result<(), Reason> {
    let host = &mut **w.host.get_mut();
    if animal.is_alive(&*host) != Some(true) {
        return Err(Reason::Unloaded);
    }
    if is_corpse(&*host, animal) {
        return Ok(());
    }
    let def = animal.kind(&*host).and_then(|k| k.id(&*host)).and_then(|kind| super::def(&*host, kind.as_str()));
    let data = super::read(host, animal).unwrap_or_default();
    if !crate::core::animals::herd::may_slaughter(&data, def.as_ref()) {
        return Err(Reason::Refused("never slaughtered".into()));
    }
    super::corpse::mark_kill(host, animal, true);
    animal.kill(host).map(|_| ()).map_err(|_| Reason::Refused("couldn't slaughter".into()))
}

fn stage_size_scale(host: &dyn Host, entity: EntityRef) -> f32 {
    let Some(kind) = entity.kind(host).and_then(|k| k.id(host)) else { return 1.0 };
    let stage = if host.living(entity).and_then(|l| l.baby(host)) == Some(true) {
        crate::core::health::Stage::Baby
    } else {
        crate::core::health::Stage::Adult
    };
    crate::engine::health::stage_size_factor(host, kind.as_str(), stage)
}

/// Colonist butchering of `body` at `table` with cook efficiency `factor`: uses `kill()` (no XP / player-only drops) (spec 3.3). A3.
pub fn butcher(w: &mut SunriseWorld<'_, '_>, _c: ColonistId, body_entity: EntityRef, table: Pos, factor: f32) -> Result<(), Reason> {
    let level = w.level;
    let now = w.time;
    let host = &mut **w.host.get_mut();
    if body_entity.is_alive(&*host) != Some(true) {
        return Err(Reason::Unloaded);
    }
    if !is_corpse(&*host, body_entity) {
        return Err(Reason::Refused("not a corpse".into()));
    }
    let corpse_state = super::read(host, body_entity).and_then(|d| d.corpse);
    let stage = corpse_state.map(|cs| body::stage(&cs)).unwrap_or(Stage::Fresh);
    let parts_factor = corpse_state.map_or(1.0, |cs| body::parts_yield_factor(cs.missing_parts));
    let effective = factor.max(0.0) * body::yield_factor(stage) * stage_size_scale(&*host, body_entity) * parts_factor;
    let roll = super::tame::next_roll(now ^ u64::from(body_entity.id().get()));
    let bones = body::bones_for(stage, roll);
    let burnt = corpse_state.is_some_and(|cs| cs.burnt);
    let drop_at = [f64::from(table[0]) + 0.5, f64::from(table[1]) + 1.0, f64::from(table[2]) + 0.5];

    super::corpse::begin_butchering(host, body_entity, effective, bones, drop_at);
    if burnt {
        let _ = body_entity.set_remaining_fire_ticks(host, BURNT_FIRE_TICKS);
    }
    set_no_gravity(host, body_entity, false);
    super::table::set_corpse(host, body_entity, false);
    body_entity.kill(host).map_err(|_| Reason::Refused("couldn't butcher".into()))?;
    spawn_butcher_poof(host, level, drop_at);
    Ok(())
}

/// Player sneak + right-click a corpse with an axe: 100% of stage drops, XP and player-only drops, 1 durability (spec 3.3). A3.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    let id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(id)?;
    if !is_corpse(&*host, entity) {
        return None;
    }
    let player = host.players().acting_player()?;
    let player_entity = player.body(&*host)?.entity();
    let sneaking = player_entity.is_shift_key_down(&*host) == Some(true) || player_entity.is_crouching(&*host) == Some(true);
    if !sneaking {
        return None;
    }
    let stack = event.stack?;
    if !is_axe(&*host, stack.item()) {
        return None;
    }

    let now = game_time(&*host);
    let corpse_state = super::read(host, entity).and_then(|d| d.corpse);
    let stage = corpse_state.map(|cs| body::stage(&cs)).unwrap_or(Stage::Fresh);
    let parts_factor = corpse_state.map_or(1.0, |cs| body::parts_yield_factor(cs.missing_parts));
    let factor = body::yield_factor(stage) * stage_size_scale(&*host, entity) * parts_factor;
    let roll = super::tame::next_roll(now ^ u64::from(entity.id().get()));
    let bones = body::bones_for(stage, roll);
    let burnt = corpse_state.is_some_and(|cs| cs.burnt);
    let at = entity.position(&*host).unwrap_or_default();

    super::corpse::begin_butchering(host, entity, factor, bones, at);
    if burnt {
        let _ = entity.set_remaining_fire_ticks(host, BURNT_FIRE_TICKS);
    }
    set_no_gravity(host, entity, false);
    super::table::set_corpse(host, entity, false);

    let hurt_ok = entity.hurt(host, "minecraft:player_attack", PLAYER_BUTCHER_DAMAGE, Some(player_entity), Some(player_entity)) == Some(true);
    if !hurt_ok || entity.is_alive(&*host) == Some(true) {
        let _ = entity.kill(host);
    }
    if let Some(level) = player.level(&*host).or_else(|| host.level(crate::engine::DIMENSION)) {
        wear_player_hand(host, level, player, event.hand);
        spawn_butcher_poof(host, level, [at[0], at[1] + 0.5, at[2]]);
    }
    Some(InteractionResult::SuccessServer)
}

/// Probe for `reentry_tests`: confirms butcher hooks only touch `table` and `corpse` locks, never `with_state`.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::table::get(id);
    super::corpse::probe(id);
}
