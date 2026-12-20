//! #192: the draft key, and the orders given by right-clicking with an empty hand (sneaking uses things as usual).

use super::state::{State, try_with_state};
use super::{COLONIST, DIMENSION, kind_of, lang, townhall, world};
use crate::core::camp::Camp;
use crate::core::draft::{OrderGate, Refusal, is_baton, is_order_item};
use crate::core::{Line, Pos, Vec3, World};
use crate::line;
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const MOD_ID: &str = "foundry_settlements";
const KEY_ID: &str = "draft";
const NET_DRAFT: &str = "foundry_settlements:draft";
/// How far the key picks a colonist.
const REACH: f64 = 32.0;

/// The request carries nothing: the server works out who is looked at.
static TO_SERVER: OnceLock<ToServer<u8>> = OnceLock::new();
static GATE: Mutex<Option<OrderGate>> = Mutex::new(None);

pub fn register(r: &mut dyn Registrar) {
    r.register_key_mapping(
        KeyRegistration::new(KEY_ID, "key.keyboard.r")
            .label("key.foundry_settlements.draft")
            .category("key.categories.foundry_settlements")
            .context(KeyConflictContext::InGame),
    );
    let token = r.payload_handlers().registrar("1").play_to_server_typed::<u8>(PayloadId(NET_DRAFT.into()), |_, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        toggle_looked_at(host, player);
        Ok(())
    });
    let _ = TO_SERVER.set(token);
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let Ok(mapping) = host.mod_key_mapping(MOD_ID, KEY_ID) else { return };
    if super::placement::is_active() || super::deconstruct::is_active() {
        while mapping.consume_click(host).unwrap_or(false) {}
        return;
    }
    let mut pressed = false;
    while mapping.consume_click(host).unwrap_or(false) {
        pressed = true;
    }
    let Some(token) = TO_SERVER.get().filter(|_| pressed) else { return };
    if let Err(e) = token.send(host, &0) {
        log::warn!("foundry: the draft request wasn't sent: {e:?}");
    }
}

pub fn reset() {
    if let Ok(mut gate) = GATE.lock() {
        gate.take();
    }
}

/// The overworld and its time, when `player` is in it.
fn here(host: &dyn ServerHost, player: PlayerRef) -> Option<(LevelRef, u64)> {
    let level = player.level(host).filter(|&l| host.level(DIMENSION) == Some(l))?;
    Some((level, level.game_time(host).unwrap_or(0).max(0) as u64))
}

fn pass(player: u128, now: u64) -> bool {
    GATE.lock().is_ok_and(|mut g| g.get_or_insert_with(Default::default).pass(player, now))
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &Line) {
    let _ = player.tell(host, lang::text(line));
}

fn toggle_draft_by_uuid(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, now: u64) {
    let who = player.uuid();
    if !pass(who, now) {
        return;
    }
    let bypass = townhall::op_bypass(host, who);
    let _fence = super::potion_execution::fence_orders();
    let said = try_with_state(|s| {
        let camp = s.camps.iter_mut().find(|c| c.by_uuid(uuid).is_some())?;
        let id = camp.by_uuid(uuid)?;
        let c = &camp.colonists[camp.index(id)?];
        let (on, name) = (!c.drafted, c.name.clone());
        let result = camp.draft(who, id, on, bypass);
        let changed = result.is_ok();
        let said = match result {
            Ok(()) if on => line!("message.foundry_settlements.drafted", "%s is drafted.", name),
            Ok(()) => line!("message.foundry_settlements.undrafted", "%s is back to work.", name),
            Err(why) => why.line(),
        };
        s.dirty = true;
        Some((said, changed))
    })
    .flatten();
    if let Some((said, changed)) = said {
        if changed { super::potion_execution::cancel(uuid); }
        drop(_fence);
        tell(host, player, &said);
    }
}

fn toggle_looked_at(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((level, now)) = here(host, player) else { return };
    let Some(me) = player.body(&*host).map(|body| body.entity()) else { return };
    let (Some(eye), Some(view)) = (me.eye_position(&*host), me.view_vector(&*host)) else { return };
    let end = [eye[0] + view[0] * REACH, eye[1] + view[1] * REACH, eye[2] + view[2] * REACH];
    let wall = me.pick(&*host, REACH, false).filter(|h| !h.miss).map(|h| (0..3).map(|k| (h.location[k] - eye[k]).powi(2)).sum::<f64>().sqrt());
    let seen: &dyn Host = &*host;
    let hit = level.ray_trace_nearest_entity(seen, eye, end, 0.3, Some(me), &mut |e| kind_of(seen, e) == COLONIST);
    let Some(hit) = hit.ok().flatten().filter(|h| wall.is_none_or(|w| h.distance <= w)) else { return };
    let Some(uuid) = hit.entity.uuid(host) else { return };
    toggle_draft_by_uuid(host, player, uuid, now);
}

fn commands(camp: &Camp, player: u128, bypass: bool) -> bool {
    camp.colonists.iter().any(|c| c.drafted) && camp.may_draft(player, bypass)
}

/// `None` while the state is held.
pub(crate) fn move_click_core(player: u128, bypass: bool, at: Vec3, block: Pos, locate: impl Fn(u128) -> Option<Vec3>) -> Option<bool> {
    try_with_state(|s| s.camps.iter().any(|c| c.takes_move_click(player, bypass, at, block, &locate)))
}

/// Whether an order on this creature has anyone within reach to hear it; `colonist` is its UUID when it is one. `None` while the state is held.
pub(crate) fn entity_order_core(
    player: u128,
    bypass: bool,
    at: Vec3,
    target: Vec3,
    colonist: Option<u128>,
    locate: impl Fn(u128) -> Option<Vec3>,
) -> Option<bool> {
    try_with_state(|s| s.camps.iter().any(|c| c.takes_entity_click(player, bypass, at, target, colonist, &locate)))
}

/// Runs `order` on every camp with drafted colonists that `player` commands, with a world view of it.
fn each_squad(host: &mut dyn ServerHost, level: LevelRef, now: u64, player: u128, bypass: bool, order: impl Fn(&mut Camp, &dyn World) -> Option<(Result<(), Refusal>, Vec<u128>)>) -> Option<Result<(), Refusal>> {
    let _fence = super::potion_execution::fence_orders();
    let result = try_with_state(|state| {
        let State { camps, cargo, creatures, dirty, .. } = state;
        let mut answer: Option<Result<(), Refusal>> = None;
        let mut affected = Vec::new();
        for camp in camps.iter_mut().filter(|c| commands(c, player, bypass)) {
            let uuids: HashMap<_, _> = camp.colonists.iter().map(|c| (c.id, c.uuid)).collect();
            let entities = uuids.iter().filter_map(|(id, u)| Some((*id, level.entity_by_uuid(&*host, EntityUuid(*u))?))).collect();
            let w = world::SunriseWorld { traversal: camp.colonists.iter().map(|c| (c.id, c.body.traversal())).collect(), host: RefCell::new(&mut *host), level, entities, cargo: &mut *cargo, known: RefCell::new(&mut *creatures), uuids, hands: None, time: now, night: false, power: None };
            let Some((result, actors)) = order(camp, &w) else { continue };
            if result.is_ok() { affected.extend(actors); }
            *dirty = true;
            if answer != Some(Ok(())) {
                answer = Some(result);
            }
        }
        (answer, affected)
    });
    let (answer, affected) = result?;
    for uuid in affected { super::potion_execution::cancel(uuid); }
    answer
}

fn squad_at(camp: &Camp, w: &dyn World, at: Pos) -> Vec<u128> {
    camp.colonists.iter().filter(|c| c.drafted && w.colonist_pos(c.id).is_some_and(|p| crate::core::dist2(p, at) <= crate::core::draft::ORDER_REACH.powi(2))).map(|c| c.uuid).collect()
}

fn held_item_id<'a>(host: &'a dyn ServerHost, stack: Option<&ItemStack>) -> Option<&'a str> {
    stack.filter(|s| s.count() > 0).and_then(|s| s.item().id(host))
}

/// An empty main hand or the command baton, and no sneaking: the click may be an order.
fn orders(host: &dyn ServerHost, player: PlayerRef, hand: Hand, stack: Option<&ItemStack>) -> bool {
    hand == Hand::Main && is_order_item(held_item_id(host, stack)) && player.is_secondary_use_active(host) != Some(true)
}

pub(crate) fn attackable_mob(is_colonist: bool, is_mob: bool, alive: bool) -> bool {
    !is_colonist && is_mob && alive
}

/// A living mob is attacked, a downed colonist is rescued, and a standing colonist clicked with a command baton toggles draft.
pub fn entity_interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = &mut **host;
    let player = host.players().acting_player()?;
    if !orders(host, player, event.hand, event.stack) {
        return None;
    }
    let (level, now) = here(host, player)?;
    let entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let colonist = event.kind == COLONIST;
    let is_mob = host.mob(entity).is_some();
    let alive = entity.is_alive(&*host) == Some(true);
    if !colonist && !attackable_mob(colonist, is_mob, alive) {
        return None;
    }
    let (at, target) = (player.body(&*host)?.entity().position(&*host)?, entity.position(&*host)?);
    let uuid = entity.uuid(host)?;
    let who = player.uuid();
    let bypass = townhall::op_bypass(host, who);
    let near = entity_order_core(who, bypass, at, target, colonist.then_some(uuid), |u| level.entity_by_uuid(&*host, EntityUuid(u))?.position(&*host));
    if near != Some(true) {
        if colonist && is_baton(held_item_id(host, event.stack)) {
            toggle_draft_by_uuid(host, player, uuid, now);
            return Some(InteractionResult::Success);
        }
        return None;
    }
    if !pass(who, now) {
        return Some(InteractionResult::Success);
    }
    let answer = each_squad(host, level, now, who, bypass, |camp, w| {
        if colonist {
            let id = camp.by_uuid(uuid)?;
            let result = camp.order_rescue(w, who, id, bypass);
            let affected = result.as_ref().ok().and_then(|id| camp.index(*id)).map(|i| vec![camp.colonists[i].uuid]).unwrap_or_default();
            Some((result.map(|_| ()), affected))
        } else {
            let affected = w.raider_creature(uuid).map(|target| squad_at(camp, w, crate::core::camp::block_of(target.pos))).unwrap_or_default();
            Some((camp.order_attack(w, who, uuid, bypass).map(|_| ()), affected))
        }
    });
    if let Some(Err(why)) = answer {
        tell(host, player, &why.line());
    }
    Some(InteractionResult::Success)
}

struct MoveClick {
    player: PlayerRef,
    level: LevelRef,
    now: u64,
    bypass: bool,
}

fn move_click(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<MoveClick> {
    let player = host.player(click.player)?;
    if !orders(host, player, click.hand, click.stack) {
        return None;
    }
    let (level, now) = here(host, player)?;
    let at = player.body(&*host)?.entity().position(&*host)?;
    let bypass = townhall::op_bypass(host, player.uuid());
    let near = move_click_core(player.uuid(), bypass, at, click.pos, |u| level.entity_by_uuid(&*host, EntityUuid(u))?.position(&*host));
    (near == Some(true)).then_some(MoveClick { player, level, now, bypass })
}

/// An empty hand reaches the item phase only when forced, and only if the block (a door, a chest, any use) passed the click on.
fn await_block(use_item: &mut TriState) {
    if *use_item != TriState::False {
        *use_item = TriState::True;
    }
}

/// A door or a chest takes its click in the block phase, so no earlier phase may be an order.
fn orders_in(phase: UsePhase) -> bool {
    phase == UsePhase::ItemAfterBlock
}

/// Before the block's own use: nothing is taken yet.
pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) {
    if move_click(host, event.click).is_some() {
        await_block(event.use_item);
    }
}

/// A block that passed the click on is where the drafted move to.
pub fn use_item_on_block(host: &mut dyn ServerHost, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
    if !orders_in(event.phase) {
        return Flow::Continue;
    }
    let Some(MoveClick { player, level, now, bypass }) = move_click(host, event.click) else { return Flow::Continue };
    let who = player.uuid();
    let (pos, face) = (event.click.pos, event.click.hit.face);
    let to: Pos = [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]];
    if pass(who, now) {
        let answer = each_squad(host, level, now, who, bypass, |camp, w| {
            let affected = squad_at(camp, w, to);
            Some((camp.order_move(w, who, to, bypass).map(|_| ()), affected))
        });
        if let Some(Err(why)) = answer {
            tell(host, player, &why.line());
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn door_and_chest_clicks_pass_through_to_the_block() {
        assert!(!orders_in(UsePhase::ItemBeforeBlock));
        assert!(!orders_in(UsePhase::Block));
        assert!(orders_in(UsePhase::ItemAfterBlock), "reached only when the block passed");
    }

    #[test]
    fn an_order_click_only_asks_for_the_phase_after_the_blocks_own_use() {
        let mut use_item = TriState::Default;
        await_block(&mut use_item);
        assert_eq!(use_item, TriState::True);
        let mut denied = TriState::False;
        await_block(&mut denied);
        assert_eq!(denied, TriState::False, "another listener's refusal stands");
    }

    #[test]
    fn living_non_colonist_mobs_are_attackable() {
        assert!(attackable_mob(false, true, true));
        assert!(!attackable_mob(false, true, false));
        assert!(!attackable_mob(false, false, true));
        assert!(!attackable_mob(true, true, true));
    }
}
