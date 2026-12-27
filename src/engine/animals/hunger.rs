//! Animal hunger, grazing, feed troughs and feeding spots (spec 5A). N1.

use crate::core::animals::data::AnimalDef;
use crate::core::animals::hunger::{
    self as core_hunger, DEFAULT_FOOD_NUTRITION, GRAZE_NUTRITION, HUNGER_PASS_TICKS, Hunger, SEEK_RADIUS, TROUGH_CAP,
};
use crate::core::animals::{AnimalData, FEED_TROUGH, FEEDING_SPOT, Flags, Owner, Settings, TAG_CORPSE, TAG_DOWNED, TAG_TAMED};
use crate::core::{ColonistId, Pos, Reason, short};
use crate::engine::state::{State, try_with_state};
use crate::engine::world::SunriseWorld;
use crate::{tr, trx};
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock, RwLock};

const ATTR_MOVE: &str = "minecraft:movement_speed";
const MALNUTRITION_MOD_ID: &str = "foundry_settlements:malnutrition";
const EAT_REACH_SQ: f64 = 6.25; // 2.5 blocks

static SNAPSHOT: RwLock<Option<Settings>> = RwLock::new(None);
static PENDING_PASS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static HAPPY: OnceLock<ParticleKey> = OnceLock::new();

pub(crate) fn snapshot_settings() -> Settings {
    SNAPSHOT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_default()
}

fn publish_settings(settings: Settings) {
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = Some(settings);
}

fn queue_pass(entity_id: u32) {
    let mut guard = PENDING_PASS.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.contains(&entity_id) {
        guard.push(entity_id);
    }
}

fn take_pending() -> Vec<u32> {
    let mut guard = PENDING_PASS.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *guard)
}

/// Clears module-local state on server stop.
pub fn reset() {
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = None;
    PENDING_PASS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Reentry test probe: exercises every lock touched by `ticked` and `interact` without taking `with_state`.
#[cfg(test)]
pub(crate) fn probe(entity_id: u32) {
    let _ = super::table::get(entity_id);
    let _ = snapshot_settings();
    queue_pass(entity_id);
    let _ = take_pending();
}

fn game_time(host: &dyn Host) -> u64 {
    host.level(crate::engine::DIMENSION)
        .and_then(|l| l.game_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

fn entity_block_pos(host: &dyn Host, entity: EntityRef) -> Pos {
    entity
        .block_position(host)
        .or_else(|| entity.position(host).map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]))
        .unwrap_or([0, 0, 0])
}

fn live_flags(host: &dyn Host, entity: EntityRef) -> Flags {
    let mut f = super::table::get(entity.id().get());
    if let Some(tags) = entity.tags(host) {
        f.tamed |= tags.contains(TAG_TAMED);
        f.downed |= tags.contains(TAG_DOWNED);
        f.corpse |= tags.contains(TAG_CORPSE);
    }
    if !f.baby {
        f.baby = host.living(entity).and_then(|l| l.baby(host)) == Some(true);
    }
    f
}

fn is_food_key(host: &dyn Host, def: &AnimalDef, item: ItemKey) -> bool {
    let id_str = item.id(host);
    for entry in def.foods() {
        if let Some(tag_name) = entry.strip_prefix('#') {
            let matched = Identifier::parse(tag_name)
                .ok()
                .and_then(|id| host.tags().key(&id))
                .and_then(|k| host.tags().is_in_tag(item, k.typed::<ItemKey>()))
                == Some(true);
            if matched {
                return true;
            }
        } else if id_str == Some(entry.as_str()) {
            return true;
        }
    }
    false
}

fn is_food_id(host: &dyn Host, def: &AnimalDef, item_id: &str) -> bool {
    for entry in def.foods() {
        if let Some(tag_name) = entry.strip_prefix('#') {
            let item_key = Identifier::parse(item_id).ok().and_then(|id| host.item_key(&id));
            let tag_key = Identifier::parse(tag_name).ok().and_then(|id| host.tags().key(&id));
            if let (Some(ik), Some(tk)) = (item_key, tag_key) {
                if host.tags().is_in_tag(ik, tk.typed::<ItemKey>()) == Some(true) {
                    return true;
                }
            }
        } else if entry == item_id {
            return true;
        }
    }
    false
}

fn nutrition_of(host: &dyn Host, item_id: &str) -> f32 {
    super::food_value(host, item_id).unwrap_or(DEFAULT_FOOD_NUTRITION)
}

fn consume_hand_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    if player.game_mode(&*host) == Some(GameMode::Creative) {
        return true;
    }
    let Some(body) = player.body(&*host) else {
        return false;
    };
    let Some(living) = host.living(body.entity()) else {
        return false;
    };
    let Some(stack) = living.with_hand_item(&*host, hand, |v| v.project()).flatten() else {
        return false;
    };
    living.set_hand_item(host, hand, stack.shrink(1)).is_ok()
}

fn spawn_happy(host: &mut dyn ServerHost, entity: EntityRef) {
    super::tame::spawn_particles(host, entity, HAPPY.get(), 5);
}

/// Applies or clears the malnutrition movement speed modifier (`x(1 - severity / 2)`).
fn sync_malnutrition_speed(host: &mut dyn ServerHost, entity: EntityRef, malnutrition: f32) {
    let Some(living) = host.living(entity) else { return };
    let Ok(id) = Identifier::parse(MALNUTRITION_MOD_ID) else { return };
    let delta = core_hunger::malnutrition_speed_delta(malnutrition);
    if delta.abs() < 1e-4 {
        let _ = living.remove_attribute_modifier(host, ATTR_MOVE, &id);
    } else {
        let _ = living.replace_attribute_modifier(
            host,
            ATTR_MOVE,
            AttributeModifier::new(id, delta, AttributeOperation::AddMultipliedTotal),
            ModifierLifetime::Transient,
        );
    }
}

/// Slows baby growth by giving back the unearned portion of vanilla `Age` (spec 5A).
fn apply_baby_growth_slowdown(host: &mut dyn ServerHost, entity: EntityRef, stage: Hunger, dt: u64) {
    let factor = stage.growth_factor();
    if factor >= 1.0 || dt == 0 {
        return;
    }
    let give_back = ((dt as f32) * (1.0 - factor)).round() as i32;
    if give_back <= 0 {
        return;
    }
    let Some(nbt) = entity.nbt(host) else { return };
    let Some(Tag::Int(age)) = nbt.get(&JavaString::from("Age")) else { return };
    if *age >= 0 {
        return;
    }
    let new_age = age.saturating_sub(give_back).min(-1);
    let mut patch = Compound::new();
    patch.insert(JavaString::from("Age"), Tag::Int(new_age));
    let _ = entity.merge_nbt(host, patch);
}

pub(crate) fn mob_griefing(host: &dyn ServerHost) -> bool {
    match host.game_rule("minecraft:mob_griefing").or_else(|_| host.game_rule("mobGriefing")) {
        Ok(GameRuleValue::Bool(v)) => v,
        _ => true,
    }
}

// -------------------------------------------------------------------------------------- Feed trough block part

/// Player interaction with `foundry_settlements:feed_trough` (spec 5A).
pub struct FeedTroughPart;

fn trough_fill_core(pos: Pos, player: u128, item: &str) -> Option<Option<(u32, u32)>> {
    try_with_state(|state| {
        let i = state
            .camps
            .iter()
            .position(|c| crate::core::claims::Claim::of(c).holds(pos))
            .or_else(|| state.camps.iter().position(|c| c.admits(player)))?;
        let camp = &mut state.camps[i];
        let added = camp.troughs.fill(pos, item, 1);
        if added > 0 {
            state.dirty = true;
        }
        Some((added, camp.troughs.total_at(pos)))
    })
}

fn trough_total_core(pos: Pos) -> Option<u32> {
    try_with_state(|state| state.camps.iter().map(|c| c.troughs.total_at(pos)).max().unwrap_or(0))
}

#[mod_api::sunrise_part]
impl BlockPart for FeedTroughPart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let click = &event.click;
        let item = click.stack.and_then(|s| s.item().id(&*host).map(str::to_owned))?;
        if super::food_value(&*host, &item).is_none() {
            return None;
        }
        let (pos, player) = (click.pos, click.player);
        let Some(result) = trough_fill_core(pos, player, &item) else {
            return Some(InteractionResult::Pass);
        };
        let Some(p) = host.player(player) else {
            return Some(InteractionResult::Pass);
        };
        match result {
            None => {
                let _ = p.tell(host, tr!("message.foundry_settlements.feed_trough_no_camp", "No colony keeps this feed trough."));
                Some(InteractionResult::Consume)
            }
            Some((0, _)) => {
                let _ = p.tell(host, tr!("message.foundry_settlements.feed_trough_full", "The feed trough is full."));
                Some(InteractionResult::Consume)
            }
            Some((_, total)) => {
                if !consume_hand_one(host, p, click.hand) {
                    return Some(InteractionResult::Fail);
                }
                let _ = p.tell(
                    host,
                    trx!(
                        "message.foundry_settlements.feed_trough_added",
                        "Feed trough: %s added (%s/%s).",
                        Text::literal(short(&item).replace('_', " ")),
                        Text::literal(total.to_string()),
                        Text::literal(TROUGH_CAP.to_string())
                    ),
                );
                Some(InteractionResult::SuccessServer)
            }
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let Some(total) = trough_total_core(event.click.pos) else {
            return Some(InteractionResult::Pass);
        };
        let Some(p) = host.player(event.click.player) else {
            return Some(InteractionResult::Pass);
        };
        let msg = if total == 0 {
            tr!("message.foundry_settlements.feed_trough_empty", "Feed trough: empty.")
        } else {
            trx!(
                "message.foundry_settlements.feed_trough_status",
                "Feed trough: %s/%s.",
                Text::literal(total.to_string()),
                Text::literal(TROUGH_CAP.to_string())
            )
        };
        let _ = p.tell(host, msg);
        Some(InteractionResult::SuccessServer)
    }
}

/// N1: registers the feed trough block part and particle handle.
pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(FEED_TROUGH);
    r.block_part(key, FeedTroughPart);
    let _ = HAPPY.set(r.particle_key("minecraft:happy_villager"));
}

// -------------------------------------------------------------------------------------- Hooks

/// N1: staggered 200-tick hunger pass per loaded tamed animal (never takes state lock).
pub fn ticked(host: &mut HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    let host: &mut dyn ServerHost = *host;
    let flags = super::table::get(event.entity);
    if !flags.tamed || flags.corpse {
        return;
    }
    let Some(level) = host.level(event.dimension) else { return };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    if now.wrapping_add(u64::from(event.entity)) % HUNGER_PASS_TICKS != 0 {
        return;
    }
    let settings = snapshot_settings();
    if !settings.animals {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    let mut data = super::read(host, entity).unwrap_or_default();
    if breathe_ash(host, level, entity, event.kind, &mut data) {
        queue_pass(event.entity);
    }
    if !settings.hunger {
        return;
    }
    let Some(def) = super::def(&*host, event.kind) else { return };

    // Initialize hunger for animals tamed before hunger ran (e.g., vanilla adoption or old save).
    if data.fed_at == 0 && data.food == 0.0 && data.malnutrition == 0.0 {
        data.food = core_hunger::max_food(&def, flags.baby);
        data.fed_at = now;
        let _ = super::write(host, entity, &data);
        return;
    }

    // A settlement whose time stands still feeds nobody, so nobody gets hungry (`read` moved the clock along).
    if matches!(data.owner, Some(Owner::Colony(id)) if crate::engine::timing::colony_paused(id) || !crate::engine::timing::known()) {
        return;
    }

    let dt = now.saturating_sub(data.fed_at);
    if dt > HUNGER_PASS_TICKS * 2 {
        core_hunger::catch_up_unloaded(&mut data, &def, flags.baby, dt, &settings);
    } else if dt > 0 {
        core_hunger::advance(&mut data, &def, flags.baby, dt, &settings);
    }
    data.fed_at = now;
    let _ = super::write(host, entity, &data);

    let stage = core_hunger::hunger_stage(&data, &def, flags.baby);
    sync_malnutrition_speed(host, entity, data.malnutrition);
    if flags.baby {
        apply_baby_growth_slowdown(host, entity, stage, dt.min(HUNGER_PASS_TICKS * 2));
    }

    if core_hunger::is_starvation_dead(&data)
        || core_hunger::is_starvation_downed(&data)
        || core_hunger::needs_food(&data, &def, flags.baby)
    {
        queue_pass(event.entity);
    }
}

/// HAZARDS1: toxic ash sickens a struck settlement's animal without a roof, and it recovers under one; the undead
/// and golems don't breathe. Whether it must die of it.
fn breathe_ash(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, kind: &str, data: &mut AnimalData) -> bool {
    if matches!(data.owner, Some(Owner::Colony(id)) if crate::engine::timing::colony_paused(id) || !crate::engine::timing::known()) {
        return false;
    }
    let Some(at) = entity.position(&*host).map(|p| p.map(|v| v.floor() as i32)) else { return false };
    let falling = level.dimension().id(&*host) == Some(crate::engine::DIMENSION)
        && crate::engine::crops::ash_sickens(at, data.owner)
        && !host.entity_type_in_tag(kind, "minecraft:undead")
        && !crate::engine::health::is_mechanical(&*host, kind);
    if !falling && data.ash == 0.0 {
        return false;
    }
    let covered = |dy: i32| level.block_state(&*host, [at[0], at[1] + 1 + dy, at[2]]).is_some_and(|s| host.block_states().is_air(s) == Some(false));
    let out = falling && !crate::core::deteriorate::roof_scan(covered);
    data.ash = crate::core::ash_fall::advance(data.ash, out, HUNGER_PASS_TICKS as f32);
    let _ = super::write(host, entity, data);
    data.ash >= 1.0
}

/// N1: plain right-click with accepted food hand-feeds a hungry tamed animal, and blocks breeding when not Fed.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    let entity_id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(entity_id)?;
    let flags = live_flags(&*host, entity);
    if !flags.tamed || flags.corpse {
        return None;
    }
    let settings = snapshot_settings();
    if !settings.animals || !settings.hunger {
        return None;
    }
    let player = host.players().acting_player()?;
    let player_entity = player.body(&*host)?.entity();
    let sneaking = player_entity.is_shift_key_down(&*host) == Some(true) || player_entity.is_crouching(&*host) == Some(true);
    if sneaking {
        return None;
    }
    let stack = event.stack?;
    let def = super::def(&*host, event.kind)?;
    if !is_food_key(&*host, &def, stack.item()) {
        return None;
    }
    let item_id = stack.item().id(&*host)?.to_owned();
    let mut data = super::read(host, entity).unwrap_or_default();
    let max = core_hunger::max_food(&def, flags.baby);
    let stage = core_hunger::hunger_stage(&data, &def, flags.baby);

    // Only a Fed, full animal breeds; otherwise the food click hand-feeds it.
    if stage != Hunger::Fed || data.food < max * 0.95 {
        if !consume_hand_one(host, player, event.hand) {
            return Some(InteractionResult::Fail);
        }
        let nutrition = nutrition_of(&*host, &item_id);
        core_hunger::eat_nutrition(&mut data, &def, flags.baby, nutrition);
        data.fed_at = game_time(&*host);
        let _ = super::write(host, entity, &data);
        spawn_happy(host, entity);
        return Some(InteractionResult::SuccessServer);
    }
    None
}

// -------------------------------------------------------------------------------------- Level tick (eating, grazing, troughs, starvation)

fn check_broken_troughs(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    for camp in &mut state.camps {
        let positions = camp.troughs.positions();
        for pos in positions {
            let Some(bs) = level.block_state(&*host, pos) else {
                continue; // Unloaded chunk: leave ledger intact.
            };
            if bs.block().id(&*host) == Some(FEED_TROUGH) {
                continue;
            }
            let dropped = camp.troughs.remove(pos);
            if dropped.is_empty() {
                continue;
            }
            state.dirty = true;
            for (item, mut count) in dropped {
                let Some(key) = Identifier::parse(&item).ok().and_then(|id| host.item_key(&id)) else {
                    continue;
                };
                while count > 0 {
                    let n = count.min(64);
                    count -= n;
                    if let Some(stack) = ItemStack::new(key, n) {
                        let _ = level.spawn_item(
                            host,
                            f64::from(pos[0]) + 0.5,
                            f64::from(pos[1]) + 0.5,
                            f64::from(pos[2]) + 0.5,
                            stack,
                            10,
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn is_graze_foliage(id: &str) -> bool {
    matches!(id, "minecraft:short_grass" | "minecraft:tall_grass" | "minecraft:fern")
}

pub(super) fn is_graze_ground(id: &str) -> bool {
    id == "minecraft:grass_block"
}

fn in_allowed_bounds(state: &State, uuid: Option<u128>, animal_pos: Pos, target: Pos) -> bool {
    crate::core::animals::pens::may_feed(&state.camps, uuid, animal_pos, target)
}

#[allow(clippy::too_many_arguments)]
fn try_eat_from_trough(
    host: &mut dyn ServerHost,
    state: &mut State,
    entity: EntityRef,
    uuid: Option<u128>,
    pos: [f64; 3],
    block_pos: Pos,
    def: &AnimalDef,
    baby: bool,
    data: &mut AnimalData,
) -> bool {
    let mut best: Option<(f64, usize, Pos)> = None;
    for (ci, camp) in state.camps.iter().enumerate() {
        for tp in camp.troughs.positions() {
            if (tp[0] - block_pos[0]).abs() > SEEK_RADIUS || (tp[2] - block_pos[2]).abs() > SEEK_RADIUS {
                continue;
            }
            if !in_allowed_bounds(state, uuid, block_pos, tp) {
                continue;
            }
            if camp.troughs.food_at(tp, |item| is_food_id(&*host, def, item)).is_none() {
                continue;
            }
            let d2 = (f64::from(tp[0]) + 0.5 - pos[0]).powi(2)
                + (f64::from(tp[1]) + 0.5 - pos[1]).powi(2)
                + (f64::from(tp[2]) + 0.5 - pos[2]).powi(2);
            if best.is_none_or(|(bd, _, _)| d2 < bd) {
                best = Some((d2, ci, tp));
            }
        }
    }
    let Some((d2, ci, tp)) = best else { return false };
    if d2 <= EAT_REACH_SQ {
        let mut ate = false;
        while !core_hunger::is_full(data, def, baby) {
            let Some(item) = state.camps[ci].troughs.food_at(tp, |it| is_food_id(&*host, def, it)) else {
                break;
            };
            if !state.camps[ci].troughs.eat(tp, &item) {
                break;
            }
            let nutrition = nutrition_of(&*host, &item);
            core_hunger::eat_nutrition(data, def, baby, nutrition);
            state.dirty = true;
            ate = true;
        }
        if ate {
            spawn_happy(host, entity);
        }
        ate
    } else {
        if let Some(mob) = host.mob(entity) {
            let _ = mob.move_to(host, [f64::from(tp[0]) + 0.5, f64::from(tp[1]), f64::from(tp[2]) + 0.5], 1.1);
        }
        true
    }
}

#[allow(clippy::too_many_arguments)]
fn try_eat_loose_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &State,
    entity: EntityRef,
    uuid: Option<u128>,
    pos: [f64; 3],
    block_pos: Pos,
    def: &AnimalDef,
    baby: bool,
    data: &mut AnimalData,
) -> bool {
    let r = f64::from(SEEK_RADIUS);
    let min = [pos[0] - r, pos[1] - 4.0, pos[2] - r];
    let max = [pos[0] + r, pos[1] + 4.0, pos[2] + r];
    let mut best: Option<(f64, EntityRef, String, u32, [f64; 3])> = None;
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if let Some(ie) = host.item_entity(e) {
            if let (Some(Some((id, count))), Some(ip)) = (
                ie.with_stack(&*host, |v| v.project().and_then(|s| Some((s.item().id(&*host)?.to_owned(), s.count())))),
                e.position(&*host),
            ) {
                let ib = [ip[0].floor() as i32, ip[1].floor() as i32, ip[2].floor() as i32];
                if count > 0 && is_food_id(&*host, def, &id) && in_allowed_bounds(state, uuid, block_pos, ib) {
                    let d2 = (ip[0] - pos[0]).powi(2) + (ip[1] - pos[1]).powi(2) + (ip[2] - pos[2]).powi(2);
                    if best.as_ref().is_none_or(|(bd, _, _, _, _)| d2 < *bd) {
                        best = Some((d2, e, id, count, ip));
                    }
                }
            }
        }
        std::ops::ControlFlow::Continue(())
    });

    let Some((d2, item_e, item_id, count, ip)) = best else {
        return false;
    };
    if d2 <= EAT_REACH_SQ {
        let nutrition = nutrition_of(&*host, &item_id);
        let mut eaten = 0u32;
        while eaten < count && !core_hunger::is_full(data, def, baby) {
            core_hunger::eat_nutrition(data, def, baby, nutrition);
            eaten += 1;
        }
        if eaten > 0 {
            let ib = [ip[0].floor() as i32, ip[1].floor() as i32, ip[2].floor() as i32];
            let on_spot = level.block_state(&*host, ib).and_then(|s| s.block().id(&*host)) == Some(FEEDING_SPOT);
            let _ = item_e.discard(host);
            let rem = count - eaten;
            if rem > 0 {
                if let Some(stack) = Identifier::parse(&item_id)
                    .ok()
                    .and_then(|id| host.item_key(&id))
                    .and_then(|k| ItemStack::new(k, rem))
                {
                    if let Ok(Some(new_e)) = level.spawn_item(host, ip[0], ip[1], ip[2], stack, 10) {
                        if on_spot {
                            let _ = new_e.merge_nbt(host, laid_feed());
                        }
                    }
                }
            }
            spawn_happy(host, entity);
            return true;
        }
        false
    } else {
        if let Some(mob) = host.mob(entity) {
            let _ = mob.move_to(host, ip, 1.1);
        }
        true
    }
}

#[allow(clippy::too_many_arguments)]
fn try_graze(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &State,
    entity: EntityRef,
    uuid: Option<u128>,
    pos: [f64; 3],
    block_pos: Pos,
    def: &AnimalDef,
    baby: bool,
    data: &mut AnimalData,
) -> bool {
    if !def.grazes() {
        return false;
    }
    let grief = mob_griefing(&*host);

    // 1. Check immediate foliage at feet or adjacent, or grass_block directly underfoot.
    let immediate_foliage = [
        block_pos,
        [block_pos[0] + 1, block_pos[1], block_pos[2]],
        [block_pos[0] - 1, block_pos[1], block_pos[2]],
        [block_pos[0], block_pos[1], block_pos[2] + 1],
        [block_pos[0], block_pos[1], block_pos[2] - 1],
    ];
    for p in immediate_foliage {
        if !in_allowed_bounds(state, uuid, block_pos, p) {
            continue;
        }
        if level.block_state(&*host, p).and_then(|s| s.block().id(&*host)).is_some_and(is_graze_foliage) {
            if grief {
                let _ = level.remove_block(host, p, false);
            }
            core_hunger::eat_nutrition(data, def, baby, GRAZE_NUTRITION);
            spawn_happy(host, entity);
            return true;
        }
    }

    let underfoot = [block_pos[0], block_pos[1] - 1, block_pos[2]];
    if in_allowed_bounds(state, uuid, block_pos, block_pos)
        && level.block_state(&*host, underfoot).and_then(|s| s.block().id(&*host)).is_some_and(is_graze_ground)
    {
        if grief {
            let dirt = {
                let states = host.block_states();
                states.metadata().and_then(|m| m.default_state(m.key("minecraft:dirt")?).ok())
            };
            if let Some(dirt_state) = dirt {
                let _ = level.set_block(host, underfoot, dirt_state, BlockUpdateFlags::CLIENTS);
            }
        }
        core_hunger::eat_nutrition(data, def, baby, GRAZE_NUTRITION);
        spawn_happy(host, entity);
        return true;
    }

    // 2. Otherwise search within SEEK_RADIUS (sampled on a coarse spiral/ring) and walk to the nearest grazeable spot.
    let mut best: Option<(i32, Pos)> = None;
    for dx in (-SEEK_RADIUS..=SEEK_RADIUS).step_by(2) {
        for dz in (-SEEK_RADIUS..=SEEK_RADIUS).step_by(2) {
            if dx == 0 && dz == 0 {
                continue;
            }
            let cand = [block_pos[0] + dx, block_pos[1], block_pos[2] + dz];
            if !in_allowed_bounds(state, uuid, block_pos, cand) {
                continue;
            }
            let d2 = dx * dx + dz * dz;
            if best.is_some_and(|(bd, _)| d2 >= bd) {
                continue;
            }
            let foliage = level.block_state(&*host, cand).and_then(|s| s.block().id(&*host)).is_some_and(is_graze_foliage);
            let ground = !foliage
                && level
                    .block_state(&*host, [cand[0], cand[1] - 1, cand[2]])
                    .and_then(|s| s.block().id(&*host))
                    .is_some_and(is_graze_ground);
            if foliage || ground {
                best = Some((d2, cand));
            }
        }
    }
    if let Some((_, target)) = best {
        if let Some(mob) = host.mob(entity) {
            let _ = mob.move_to(host, [f64::from(target[0]) + 0.5, pos[1], f64::from(target[2]) + 0.5], 1.0);
        }
        return true;
    }
    false
}

fn sync_herd_data(state: &mut State, uuid: u128, data: &AnimalData) {
    for camp in &mut state.camps {
        if let Some(row) = camp.herd.iter_mut().find(|r| r.uuid == uuid) {
            row.data.food = data.food;
            row.data.malnutrition = data.malnutrition;
            row.data.fed_at = data.fed_at;
        }
    }
}

/// N1: publishes rules, drops items from broken troughs, and runs starvation/eating for flagged animals.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let settings = Settings::of(&state.rules);
    publish_settings(settings);

    check_broken_troughs(host, level, state);

    let pending = take_pending();
    if pending.is_empty() || !settings.animals {
        return;
    }

    let mut seen = HashSet::new();
    for entity_id in pending {
        if !seen.insert(entity_id) {
            continue;
        }
        let Some(entity) = host.entity(entity_id) else { continue };
        if entity.is_alive(&*host) != Some(true) {
            continue;
        }
        let flags = live_flags(&*host, entity);
        if !flags.tamed || flags.corpse {
            continue;
        }
        let Some(mut data) = super::read(host, entity) else { continue };
        if data.ash >= 1.0 {
            super::corpse::mark_kill(host, entity, true);
            let _ = entity.kill(host);
            continue;
        }
        if !settings.hunger {
            continue;
        }
        let kind = crate::engine::kind_of(&*host, entity);
        let Some(def) = super::def(&*host, &kind) else { continue };

        if core_hunger::is_starvation_dead(&data) {
            super::corpse::mark_kill(host, entity, true);
            let _ = entity.kill(host);
            continue;
        }

        if core_hunger::is_starvation_downed(&data) {
            if !flags.downed {
                let _ = super::downed::knock_out(host, entity);
            }
            // Keep the animal downed until malnutrition drops below 0.8 (spec 5A).
            if let Some(mut fresh) = super::read(host, entity) {
                let min_until = now.saturating_add(HUNGER_PASS_TICKS * 2);
                if fresh.down_until < min_until {
                    fresh.down_until = min_until;
                    let _ = super::write(host, entity, &fresh);
                }
            }
            continue;
        }

        if flags.downed || !core_hunger::needs_food(&data, &def, flags.baby) {
            continue;
        }

        let Some(pos) = entity.position(&*host) else { continue };
        let block_pos = entity_block_pos(&*host, entity);
        let uuid = entity.uuid(host);
        let before = data.food;

        let acted = try_eat_from_trough(host, state, entity, uuid, pos, block_pos, &def, flags.baby, &mut data)
            || try_eat_loose_item(host, level, state, entity, uuid, pos, block_pos, &def, flags.baby, &mut data)
            || try_graze(host, level, state, entity, uuid, pos, block_pos, &def, flags.baby, &mut data);

        if acted && (data.food - before).abs() > 1e-6 {
            data.fed_at = now;
            let _ = super::write(host, entity, &data);
            if let Some(u) = uuid {
                sync_herd_data(state, u, &data);
            }
        }
    }
}

// -------------------------------------------------------------------------------------- Colonist world actions & command

/// N1: colonist hand-feeds `animal` one `item` from its cargo.
pub fn feed(w: &mut SunriseWorld<'_, '_>, c: ColonistId, animal: EntityRef, item: &str) -> Result<(), Reason> {
    let colonist_uuid = *w.uuids.get(&c).ok_or(Reason::Unloaded)?;
    let now = w.time;
    let host = &mut **w.host.get_mut();
    let kind = animal
        .kind(&*host)
        .and_then(|k| k.id(&*host))
        .map(|n| n.as_str().to_owned())
        .ok_or_else(|| Reason::Refused("unknown animal".into()))?;
    let def = super::def(&*host, &kind).ok_or_else(|| Reason::Refused("not an animal".into()))?;
    if !is_food_id(&*host, &def, item) {
        return Err(Reason::Refused("wrong food".into()));
    }
    let consumed = w
        .cargo
        .get_mut(&colonist_uuid)
        .and_then(|cargo| cargo.take_one(&*host, item))
        .is_some();
    if !consumed {
        return Err(Reason::WaitingFor(item.to_owned()));
    }
    let flags = live_flags(&*host, animal);
    let mut data = super::read(host, animal).unwrap_or_default();
    let nutrition = nutrition_of(&*host, item);
    core_hunger::eat_nutrition(&mut data, &def, flags.baby, nutrition);
    data.fed_at = now;
    let _ = super::write(host, animal, &data);
    if let Some(living) = host.living(animal) {
        let _ = living.heal(host, core_hunger::FEED_HEAL);
    }
    spawn_happy(host, animal);
    Ok(())
}

/// Above the spot's tallest box: a stack spawned inside it is pushed off the spot, which then reads as empty.
const LAID_FEED_HEIGHT: f64 = 0.3;

/// Laid-out feed never despawns and isn't thrown like a drop.
fn laid_feed() -> Compound {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("Age"), Tag::Short(-32768));
    nbt.insert(JavaString::from("Motion"), Tag::List(vec![Tag::Double(0.0f64.to_bits()); 3]));
    nbt
}

/// N1: colonist takes up to `count` of `item` from cargo for a feed trough or drops it on a feeding spot (`Age -32768`).
pub fn stock(w: &mut SunriseWorld<'_, '_>, c: ColonistId, at: Pos, item: &str, count: u32) -> Result<u32, Reason> {
    if count == 0 {
        return Ok(0);
    }
    let colonist_uuid = *w.uuids.get(&c).ok_or(Reason::Unloaded)?;
    let level = w.level;
    let host = &mut **w.host.get_mut();
    let block_id = level.block_state(&*host, at).and_then(|s| s.block().id(&*host)).map(str::to_owned);
    let is_trough = block_id.as_deref() == Some(FEED_TROUGH);
    let is_spot = block_id.as_deref() == Some(FEEDING_SPOT);
    if !is_trough && !is_spot {
        return Err(Reason::Refused("no trough or feeding spot there".into()));
    }
    let mut taken = 0u32;
    if let Some(cargo) = w.cargo.get_mut(&colonist_uuid) {
        for _ in 0..count {
            if cargo.take_one(&*host, item).is_some() {
                taken += 1;
            } else {
                break;
            }
        }
    }
    if taken == 0 {
        return Err(Reason::WaitingFor(item.to_owned()));
    }
    if is_spot {
        let Some(stack) = Identifier::parse(item)
            .ok()
            .and_then(|id| host.item_key(&id))
            .and_then(|k| ItemStack::new(k, taken))
        else {
            return Err(Reason::Refused("unknown item".into()));
        };
        if let Ok(Some(item_e)) = level.spawn_item(
            host,
            f64::from(at[0]) + 0.5,
            f64::from(at[1]) + LAID_FEED_HEIGHT,
            f64::from(at[2]) + 0.5,
            stack,
            10,
        ) {
            let _ = item_e.merge_nbt(host, laid_feed());
        }
    }
    Ok(taken)
}

/// N1: `/foundry animal food <permille>` (0..=1000).
pub fn set_food(host: &mut dyn ServerHost, animal: EntityRef, permille: u32) -> bool {
    let kind = crate::engine::kind_of(&*host, animal);
    let Some(def) = super::def(&*host, &kind) else {
        return false;
    };
    let flags = live_flags(&*host, animal);
    let mut data = super::read(host, animal).unwrap_or_default();
    let max = core_hunger::max_food(&def, flags.baby);
    data.food = max * (permille.min(1000) as f32 / 1000.0);
    data.fed_at = game_time(&*host);
    if !super::write(host, animal, &data) {
        return false;
    }
    if core_hunger::needs_food(&data, &def, flags.baby) {
        queue_pass(animal.id().get());
    }
    true
}

#[cfg(test)]
mod feed_tests {
    use super::*;

    #[test]
    fn laid_feed_starts_above_the_spot() {
        let block: ::serde_json::Value = ::serde_json::from_str(include_str!("../../../data/foundry_settlements/sunrise/block/feeding_spot.json")).unwrap();
        let boxes = block["shapes"]["values"].as_object().unwrap().values().flat_map(|facing| facing.as_array().unwrap());
        let top = boxes.filter_map(|b| b[4].as_f64()).fold(0.0, f64::max);
        assert!(top > 0.0 && LAID_FEED_HEIGHT >= top, "spot top {top}");
    }

    #[test]
    fn laid_feed_neither_despawns_nor_moves() {
        let nbt = laid_feed();
        assert!(matches!(nbt.get(&JavaString::from("Age")), Some(Tag::Short(-32768))));
        let Some(Tag::List(motion)) = nbt.get(&JavaString::from("Motion")) else { panic!("no motion") };
        assert!(motion.len() == 3 && motion.iter().all(|v| matches!(v, Tag::Double(0))));
    }
}
