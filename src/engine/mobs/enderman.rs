use crate::core::claims::Claim;
use crate::core::damage::Settings;
use crate::core::mobs::enderman as rules;
use crate::engine::mobs::pack::{carrier_of, drop_pack, pack_key_of};
use crate::core::mobs::phantom::is_night_time;
use crate::core::mobs::traits::MobTag;
use crate::core::mobs::{peaceful_due, Note, TAG_LOOT};
use crate::core::modules::item_name;
use crate::core::placement::CellState;
use crate::core::thoughts::DAY;
use crate::core::Pos;
use crate::engine::animals::{self, table};
use crate::engine::state::State;
use mod_api::*;

const EVERY: u64 = 100;
const KIND: &str = "minecraft:enderman";
/// Blocks past the claim the scan still reaches.
const REACH: i32 = 64;
const FLEE: i32 = 28;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    crate::engine::damage::set_recording(Settings::of(&state.rules).records());
    if host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    if !peaceful_due(peaceful, now, EVERY) {
        return;
    }
    let day_time = level.day_time(&*host).unwrap_or(0).max(0) as u64;
    settle_carriers(host, level, state, peaceful, now);
    if peaceful || !is_night_time(day_time) {
        return;
    }
    for camp in 0..state.camps.len() {
        if state.camps[camp].clock.paused() {
            continue;
        }
        let claim = Claim::of(&state.camps[camp]);
        for entity in nearby(&*host, level, &claim, REACH, usize::MAX, |e| is_enderman(&*host, e)) {
            visit(host, level, state, camp, &claim, entity, day_time / DAY, now);
        }
    }
}

/// Loaded carriers, however far they fled: peaceful gives the loot back, time takes it with them. A cargo
/// entry whose carrier is not found stays, as an unloaded carrier looks the same as a gone one.
fn settle_carriers(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, peaceful: bool, now: u64) {
    let keys: Vec<u128> = state.cargo.keys().copied().collect();
    for key in keys {
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(carrier_of(key))) else { continue };
        if !is_enderman(&*host, entity) {
            continue;
        }
        let mut data = animals::read(host, entity).unwrap_or_default();
        let expired = data.loot_until != 0 && now >= data.loot_until;
        if data.pack_key != key || !(peaceful || expired) {
            continue;
        }
        if peaceful {
            let at = entity.position(&*host).unwrap_or_default();
            drop_pack(host, level, state, key, at);
        } else {
            log::info!("foundry: an Enderman's loot is gone with it");
            state.cargo.remove(&key);
        }
        data.pack_key = 0;
        let _ = animals::write(host, entity, &data);
        let _ = entity.discard(host);
        state.dirty = true;
    }
}

fn is_enderman(host: &dyn Host, entity: EntityRef) -> bool {
    entity.kind(host).and_then(|k| k.id(host)).is_some_and(|k| k.as_str() == KIND)
}

pub fn mob_despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    let entity = event.mob.entity();
    let kind = crate::engine::kind_of(host, entity);
    let carrier = kind == KIND || animals::def(host, &kind).is_some_and(|d| d.thief().is_some());
    if carrier && entity.tags(host).is_some_and(|tags| tags.contains(TAG_LOOT)) {
        *event.result = Despawn::Deny;
    }
}

/// Live entities `keep` accepts within `reach` blocks of the claim, at most `cap`.
pub(super) fn nearby(
    host: &dyn Host,
    level: LevelRef,
    claim: &Claim,
    reach: i32,
    cap: usize,
    keep: impl Fn(EntityRef) -> bool,
) -> Vec<EntityRef> {
    let [x, y, z] = claim.heart();
    let r = f64::from(claim.radius.saturating_mul(16).saturating_add(reach));
    let min = [f64::from(x) - r, f64::from(y) - 64.0, f64::from(z) - r];
    let max = [f64::from(x) + r, f64::from(y) + 64.0, f64::from(z) + r];
    let mut found = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if e.is_alive(host) == Some(true) && keep(e) {
            found.push(e);
        }
        if found.len() < cap {
            std::ops::ControlFlow::Continue(())
        } else {
            std::ops::ControlFlow::Break(())
        }
    });
    found
}

#[allow(clippy::too_many_arguments)]
fn visit(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, camp: usize, claim: &Claim, entity: EntityRef, night: u64, now: u64) {
    let mut data = animals::read(host, entity).unwrap_or_default();
    if data.pack_key != 0 {
        return;
    }
    let inside = entity.position(&*host).is_some_and(|p| claim.holds(block_of(p)));
    if !inside || data.theft_night == night + 1 || table::get(entity.id().get()).tamed || state.camps[camp].rt.stockpiles.is_empty() {
        return;
    }
    let Some(uuid) = entity.uuid(host) else { return };
    data.theft_night = night + 1;
    // Nothing is taken from a mob that cannot remember it: the kill drop hangs on this data.
    if !animals::write(host, entity, &data) {
        return;
    }
    if rules::theft_roll(uuid, night, state.rules.enderman_theft_percent) {
        let stockpiles: Vec<Pos> = state.camps[camp].rt.stockpiles.iter().copied().filter(|&p| claim.holds(p)).collect();
        let first = (uuid as u64 ^ night) as usize % stockpiles.len().max(1);
        for k in 0..stockpiles.len() {
            let at = stockpiles[(first + k) % stockpiles.len()];
            let amount = |item: &str, gear: bool, _food: bool, held: u32| {
                if rules::may_steal_item(item, gear) { rules::theft_amount(held) } else { 0 }
            };
            let Some((stack, item, n)) = take(host, level, at, amount) else { continue };
            let key = pack_key_of(uuid);
            state.cargo.entry(key).or_default().stacks.push(stack);
            data.pack_key = key;
            data.loot_until = now + rules::LOOT_TICKS;
            state.camps[camp].rt.jail.notes.push(crate::line!(
                "message.foundry_settlements.mobs_enderman_took",
                "An Enderman took %s x%s.",
                item_name(&item),
                n
            ));
            state.dirty = true;
            table::set_mob_tag(host, entity, MobTag::Loot, true);
            if let Some(mob) = host.mob(entity) {
                let _ = mob.set_persistence_required(host);
            }
            flee(host, level, entity, at, uuid);
            break;
        }
    }
    let _ = animals::write(host, entity, &data);
}

/// Takes out of the first slot of `at` for which `amount(item, gear, food, held)` is above 0.
pub(super) fn take(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Pos,
    amount: impl Fn(&str, bool, bool, u32) -> u32,
) -> Option<(ItemStack, String, u32)> {
    first_wanted(host, level, at, amount, true).and_then(|(stack, item, n)| Some((stack?, item, n)))
}

/// Whether [`take`] would find anything at `at`.
pub(super) fn offers(host: &mut dyn ServerHost, level: LevelRef, at: Pos, amount: impl Fn(&str, bool, bool, u32) -> u32) -> bool {
    first_wanted(host, level, at, amount, false).is_some()
}

fn first_wanted(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Pos,
    amount: impl Fn(&str, bool, bool, u32) -> u32,
    extract: bool,
) -> Option<(Option<ItemStack>, String, u32)> {
    let cap = level.capability(host, &ITEMS, at, None)?;
    for i in 0..cap.size(host) {
        let held = cap.amount(host, i);
        if held == 0 {
            continue;
        }
        let Some(res) = cap.resource(host, i) else { continue };
        let Some(item) = crate::engine::state::logical_item_id(host, &res) else { continue };
        let Some(one) = res.to_stack(1) else { continue };
        let has = |id: &str| {
            ComponentId::new(id).is_some_and(|c| res.component(&c).is_some() || host.item_default_component(one.item(), id).is_some())
        };
        let want = amount(&item, has("minecraft:max_damage") || has("minecraft:equippable"), has("minecraft:food"), held);
        if want == 0 {
            continue;
        }
        if !extract {
            return Some((None, item, want));
        }
        let got = host.transaction(|h, tx| cap.extract(h, tx, &res, want).map_err(|_| ())).unwrap_or(0);
        if let Some(stack) = (got > 0).then(|| res.to_stack(got)).flatten() {
            return Some((Some(stack), item, got));
        }
    }
    None
}

/// Beside the container, then well away from it; a spot without footing is skipped.
fn flee(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, from: Pos, uuid: u128) {
    const DIRS: [[i32; 2]; 8] = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
    let turn = uuid as usize % DIRS.len();
    for distance in [1, FLEE] {
        let spot = (0..DIRS.len()).find_map(|k| {
            let [dx, dz] = DIRS[(turn + k) % DIRS.len()];
            standing(host, level, [from[0] + dx * distance, from[1], from[2] + dz * distance])
        });
        if let Some([x, y, z]) = spot {
            let _ = entity.teleport_to(host, [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5], None);
        }
    }
}

/// The nearest cell of the column an Enderman can stand in.
fn standing(host: &mut dyn ServerHost, level: LevelRef, [x, y, z]: Pos) -> Option<Pos> {
    let mut at = |dy: i32| crate::engine::world::cell_state(host, level, [x, y + dy, z]);
    [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6]
        .into_iter()
        .find(|&dy| {
            matches!(at(dy - 1), CellState::Solid { .. }) && (0..3).all(|up| matches!(at(dy + up), CellState::Air))
        })
        .map(|dy| [x, y + dy, z])
}

fn block_of(p: [f64; 3]) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

pub fn left(_entity: u32) {}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

/// The take goal asks this hook only: this engine never sends `entity_change_block_pre` for it.
pub fn destroy_block(host: &mut dyn ServerHost, event: &mut LivingDestroyBlockEvent<'_>) -> Flow {
    let pos = event.pos;
    let id = |host: &dyn ServerHost, state: BlockState| state.block().id(host).map(str::to_owned).unwrap_or_default();
    let from = id(&*host, event.state);
    let claimed = host.entity(event.entity).and_then(|e| e.level(&*host))
        .is_some_and(|level| Some(level) == host.level(crate::engine::DIMENSION))
        && crate::engine::townhall::on_claim(event.pos);
    let (from_air, to_air) = (from == "minecraft:air", true);
    if !rules::takes(event.kind, claimed, from_air, to_air) {
        return Flow::Continue;
    }
    let mut props = Vec::new();
    if let Some(meta) = host.block_states().metadata() {
        let _ = event.state.visit_properties(&*meta, &mut |k, v| props.push((k.to_owned(), v.to_owned())));
    }
    let container = host.level(crate::engine::DIMENSION).is_some_and(|l| l.capability(host, &ITEMS, pos, None).is_some());
    // #522: the block a Break order waits for stays for the colonist.
    let ordered = crate::engine::state::try_with_state(|state| state.camps.iter().any(|c| c.break_ordered(pos))).unwrap_or(false);
    if rules::blocks_pickup(event.kind, claimed, from_air, to_air, ordered || rules::is_protected_block(&from, container), crate::engine::damage::recording() && rules::is_repairable(&from, &props)) {
        return Flow::Cancel;
    }
    crate::engine::damage::taken(pos, from, props);
    Flow::Continue
}

pub fn change_block(_host: &mut dyn ServerHost, _event: &mut EntityChangeBlockEvent<'_>) {}

pub fn teleport(_context: &dyn LoopContext, _event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
