//! BAT1/BAT2: Sunrise adapter for battery items (`foundry_settlements:battery` component,
//! charge bar, tooltip, external self-discharge) and battery buffer interactions (insert,
//! extract, break drops with preserved charge, overvoltage scatter).

use super::lang;
use super::state::{self, State};
use crate::core::Pos;
use crate::core::battery::{
    ALL_BUFFER_IDS, BATTERY_COMPONENT, BatteryBufferSpec, BatteryBufferState, BatteryItem, BatterySpec, ITEM_BAR_MAX_DAMAGE,
    InsertResult,
};
use crate::core::power::{self, PowerGrid, PowerNode};
use crate::core::rules::Rules;
use crate::tr;
use mod_api::text::TextStyle;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const SELF_DISCHARGE_INTERVAL: u64 = 200;
const LAST_SLOT: u32 = 40;

/// Comparator signals published by the level tick: hooks run inside level updates, so they read only this, never `STATE`.
static SIGNALS: Mutex<BTreeMap<Pos, u8>> = Mutex::new(BTreeMap::new());

fn component_id() -> Option<ComponentId> {
    ComponentId::new(BATTERY_COMPONENT)
}

fn tag_u64(tag: Option<&Tag>) -> u64 {
    match tag {
        Some(Tag::Long(v)) => (*v).max(0) as u64,
        Some(Tag::Int(v)) => (*v).max(0) as u64,
        _ => 0,
    }
}

/// Reads battery state from an item resource (single-use ULV defaults full; rechargeable defaults empty).
pub fn read_battery(res: &ItemResource, item_id: &str) -> Option<BatteryItem> {
    let spec = BatterySpec::from_item_id(item_id)?;
    if let Some(tag) = component_id().and_then(|id| res.component(&id)) {
        let stored_eu = tag_u64(tag.get("eu"));
        let last_tick = tag_u64(tag.get("stamp"));
        return Some(BatteryItem { tier: spec.tier, stored_eu, last_tick });
    }
    let stored_eu = if spec.rechargeable { 0 } else { spec.base_capacity_eu };
    Some(BatteryItem { tier: spec.tier, stored_eu, last_tick: 0 })
}

/// Writes battery charge component and vanilla durability bar onto `stack`.
pub fn write_battery(host: &dyn Host, stack: ItemStack, bat: BatteryItem, rules: &Rules) -> ItemStack {
    let Some(id) = component_id() else { return stack };
    let tag = Tag::compound([("eu", Tag::Long(bat.stored_eu as i64)), ("stamp", Tag::Long(bat.last_tick as i64))]);
    let mut res = match ItemResource::of(&stack).with_component(host, &id, tag) {
        Ok(r) => r,
        Err(_) => return stack,
    };
    if let Some(max_dmg) = ComponentId::new("minecraft:max_damage") {
        if let Ok(r) = res.with_component(host, &max_dmg, Tag::Int(ITEM_BAR_MAX_DAMAGE)) {
            res = r;
        }
    }
    if let Some(dmg) = ComponentId::new("minecraft:damage") {
        if let Ok(r) = res.with_component(host, &dmg, Tag::Int(bat.damage_value(rules))) {
            res = r;
        }
    }
    res.to_stack(stack.count()).unwrap_or(stack)
}

/// Builds a single-item stack carrying `bat`'s charge and bar.
pub fn make_battery_stack(host: &dyn Host, bat: BatteryItem, rules: &Rules) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(bat.spec().item_id()).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    let stack = write_battery(host, stack, bat, rules);
    (read_battery(&ItemResource::of(&stack), bat.spec().item_id()) == Some(bat)).then_some(stack)
}

/// Tooltip lines for battery items (client-only; reads stack component, never locks state).
struct BatteryTooltip;

impl TooltipAppender for BatteryTooltip {
    fn append(&self, host: &dyn ClientHost, stack: &ItemStack, _context: &TooltipAppendContext, lines: &mut Vec<(Text, u32)>) {
        let Some(item_id) = stack.item().id(host) else { return };
        let Some(bat) = read_battery(&ItemResource::of(stack), item_id) else { return };
        let defaults = Rules::default();
        for (line, colour) in bat.tooltip_lines(&defaults) {
            let mut style = TextStyle::default();
            style.color = Some(colour.to_owned());
            lines.push((lang::text(&line).with_style(style), u32::MAX));
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    r.register_tooltip_appender(BATTERY_COMPONENT, TooltipPlacement::AfterAll, Arc::new(BatteryTooltip));
    for id in ALL_BUFFER_IDS {
        let key = r.block_key(id);
        r.block_part(key, BufferPart);
    }
}

/// The power grid is keyed by overworld positions only, so no other dimension may reach it.
fn on_grid_level(dimension: &LevelDimension) -> bool {
    matches!(dimension, LevelDimension::Overworld)
}

/// The published signal; reads the snapshot only, so it is safe while `STATE` is held.
fn signal_at(pos: Pos) -> u8 {
    SIGNALS.lock().unwrap_or_else(|e| e.into_inner()).get(&pos).copied().unwrap_or(0)
}

/// Comparator output of the battery buffer blocks; no other block gets this part.
struct BufferPart;

#[mod_api::sunrise_part]
impl BlockPart for BufferPart {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        if on_grid_level(&event.dimension) {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            event.output = i32::from(signal_at(pos));
        }
    }
}

/// The next snapshot and the positions whose comparators must re-read; unloaded buffers keep their old value until loaded.
fn merge_signals(prev: &BTreeMap<Pos, u8>, buffers: &[(Pos, u8, bool)]) -> (BTreeMap<Pos, u8>, Vec<Pos>) {
    let mut changed = Vec::new();
    let next: BTreeMap<Pos, u8> = buffers
        .iter()
        .map(|&(pos, signal, loaded)| {
            let old = prev.get(&pos).copied();
            if !loaded {
                return (pos, old.unwrap_or(signal));
            }
            if old.unwrap_or(0) != signal {
                changed.push(pos);
            }
            (pos, signal)
        })
        .collect();
    changed.extend(prev.iter().filter(|&(pos, &signal)| signal != 0 && !next.contains_key(pos)).map(|(&pos, _)| pos));
    (next, changed)
}

/// Publishes every buffer's signal and notifies the comparators of those that changed.
pub fn publish_signals(host: &mut dyn ServerHost, level: LevelRef, grid: &PowerGrid, rules: &Rules) {
    let buffers = grid.buffer_signals(rules);
    let changed = {
        let mut current = SIGNALS.lock().unwrap_or_else(|e| e.into_inner());
        let (next, changed) = merge_signals(&current, &buffers);
        *current = next;
        changed
    };
    // The lock is released: a comparator calls `analog_output` from inside `update_neighbors`.
    for pos in changed {
        let Some(block_state) = level.block_state(&*host, pos) else { continue };
        let _ = level.update_neighbors(host, pos, block_state, NeighbourUpdate::OutputSignal);
    }
}

/// Drops the snapshot on server stop.
pub fn reset_signals() {
    SIGNALS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn component_types(event: &mut ComponentTypesEvent<'_>) {
    event.register(ComponentType::new(BATTERY_COMPONENT));
}

/// State-safe insertion helper (callable from `reentry_tests`; fails closed when state is held).
pub(crate) fn try_insert_battery(pos: Pos, mut bat: BatteryItem, now_tick: u64, fallback: Option<PowerNode>) -> Option<InsertResult> {
    state::try_with_state(|state| {
        if state.power.node(pos).is_none() {
            if let Some(node) = fallback {
                state.power.on_chunk_load(power::chunk_of(pos));
                state.power.set_node(pos, node);
                state.dirty = true;
            }
        }
        bat.apply_self_discharge(now_tick, &state.rules);
        let rules = state.rules.clone();
        if let Some(PowerNode::BatteryBuffer(buf)) = state.power.node_mut(pos) {
            let res = buf.insert_battery(bat, &rules);
            if matches!(res, InsertResult::Inserted { .. }) {
                state.dirty = true;
            }
            return Some(res);
        }
        None
    })
    .flatten()
}

/// State-safe extraction helper (callable from `reentry_tests`; fails closed when state is held).
pub(crate) fn try_extract_battery(pos: Pos, now_tick: u64) -> Option<(BatteryItem, Rules)> {
    state::try_with_state(|state| {
        let rules = state.rules.clone();
        if let Some(PowerNode::BatteryBuffer(buf)) = state.power.node_mut(pos) {
            let bat = buf.extract_last_battery(now_tick)?;
            state.dirty = true;
            return Some((bat, rules));
        }
        None
    })
    .flatten()
}

/// State-safe break helper: removes buffer node and returns its batteries with charge preserved.
pub(crate) fn try_take_buffer_on_break(pos: Pos, now_tick: u64) -> Option<(Vec<BatteryItem>, Rules)> {
    state::try_with_state(|state| {
        let rules = state.rules.clone();
        if let Some(PowerNode::BatteryBuffer(mut buf)) = state.power.remove_node(pos) {
            state.dirty = true;
            let drops = buf.drop_on_break(now_tick);
            return Some((drops, rules));
        }
        None
    })
    .flatten()
}

/// `Hooks::right_click_block` (server): insert a battery by right-clicking a buffer, or
/// sneak + right-click with an empty hand to extract the last battery with its charge kept.
fn buffer_at(host: &dyn ServerHost, player: PlayerRef, pos: Pos) -> Option<(LevelRef, BatteryBufferState)> {
    let level = player.level(host)?;
    if host.level(super::DIMENSION) != Some(level) {
        return None;
    }
    let at = player.body(host)?.entity().position(host)?;
    let distance_sq: f64 = at.into_iter().zip(pos).map(|(a, b)| (a - f64::from(b) - 0.5).powi(2)).sum();
    if distance_sq > 64.0 {
        return None;
    }
    let state = level.block_state(host, pos)?;
    let id = state.block().id(host)?;
    let facing = host.block_states().metadata().and_then(|meta| state.property(&*meta, "facing").ok().flatten().map(str::to_owned));
    Some((level, BatteryBufferState::from_block(id, facing.as_deref())?))
}

fn may_use_buffer(host: &dyn ServerHost, player: PlayerRef, pos: Pos) -> bool {
    use crate::core::permissions::Action;
    [Action::RightclickBlock, Action::OpenContainer].into_iter().all(|action| {
        super::townhall::may_with(player.uuid(), pos, action, || super::townhall::op_bypass(host, player.uuid()))
    })
}

fn held_battery(host: &dyn ServerHost, player: PlayerRef) -> Option<(LivingRef, ItemStack, BatteryItem)> {
    let living = host.living(player.body(host)?.entity())?;
    let stack = living.with_hand_item(host, Hand::Main, |v| v.project()).flatten()?;
    let battery = read_battery(&ItemResource::of(&stack), stack.item().id(host)?)?;
    Some((living, stack, battery))
}

fn buffer_snapshot(pos: Pos, physical: BatteryBufferState) -> Option<(BatteryBufferState, Rules)> {
    state::try_with_state(|state| {
        let snapshot = match state.power.node(pos) {
            Some(PowerNode::BatteryBuffer(b)) if b.tier == physical.tier && b.slot_count() == physical.slot_count() => b.clone(),
            Some(_) => return None,
            None => physical,
        };
        Some((snapshot, state.rules.clone()))
    }).flatten()
}

pub(crate) fn window_view(host: &dyn ServerHost, player: PlayerRef, pos: Pos) -> Option<(crate::core::ui::view::View, crate::core::ui::build::Targets)> {
    if !may_use_buffer(host, player, pos) {
        return None;
    }
    let (_, physical) = buffer_at(host, player, pos)?;
    let (snapshot, rules) = buffer_snapshot(pos, physical)?;
    let can_insert = held_battery(host, player).is_some_and(|(_, _, battery)| battery.tier == snapshot.tier);
    Some(crate::core::ui::build::battery_buffer_view(&snapshot, &rules, pos, can_insert, true))
}

fn insert_held(host: &mut dyn ServerHost, player: PlayerRef, pos: Pos, slot: usize, mut physical: BatteryBufferState, now: u64) {
    let Some((living, stack, mut battery)) = held_battery(host, player) else { return };
    let consume = player.game_mode(&*host) != Some(GameMode::Creative);
    state::try_with_state(|state| {
        if state.power.battery_slot_reserved(pos, slot) {
            return;
        }
        let buffer = match state.power.node_mut(pos) {
            Some(PowerNode::BatteryBuffer(buffer)) if buffer.tier == physical.tier && buffer.slot_count() == physical.slot_count() => buffer,
            Some(_) => return,
            None => &mut physical,
        };
        if battery.tier != buffer.tier {
            return;
        }
        let Some(vacant @ None) = buffer.slots.get_mut(slot) else { return };
        battery.apply_self_discharge(now, &state.rules);
        battery.stored_eu = battery.stored_eu.min(battery.capacity_eu(&state.rules));
        battery.last_tick = 0;
        // Commit the buffer write only after the host confirms removal from the hand.
        if consume && living.set_hand_item(host, Hand::Main, stack.shrink(1)) != Ok(true) {
            return;
        }
        *vacant = Some(battery);
        if state.power.node(pos).is_none() {
            state.power.on_chunk_load(power::chunk_of(pos));
            state.power.set_node(pos, PowerNode::BatteryBuffer(physical));
        }
        state.dirty = true;
    });
}

fn extract_to_player(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: Pos, slot: usize, now: u64) {
    state::try_with_state(|state| {
        if state.power.battery_slot_reserved(pos, slot) {
            return;
        }
        let Some(PowerNode::BatteryBuffer(buffer)) = state.power.node_mut(pos) else { return };
        let Some(occupied) = buffer.slots.get_mut(slot) else { return };
        let Some(mut battery) = *occupied else { return };
        battery.last_tick = now;
        let Some(stack) = make_battery_stack(&*host, battery, &state.rules) else { return };
        let [x, y, z] = pos.map(|n| f64::from(n) + 0.5);
        // Keep the slot authoritative through the host call. Reentrant battery actions
        // fail closed on the state guard, and failed delivery leaves the charge untouched.
        let delivered = match player.give_stack(host, stack) {
            Ok(None) => true,
            Ok(Some(rest)) => level.spawn_item(host, x, y, z, rest, 10).is_ok_and(|entity| entity.is_some()),
            Err(_) => false,
        };
        if delivered {
            *occupied = None;
            state.dirty = true;
        }
    });
}

pub(crate) fn window_press(host: &mut dyn ServerHost, player: PlayerRef, pos: Pos, slot: usize, extract: bool) {
    if !may_use_buffer(host, player, pos) {
        return;
    }
    let Some((level, physical)) = buffer_at(host, player, pos) else { return };
    let Some((snapshot, _)) = buffer_snapshot(pos, physical.clone()) else { return };
    let Some(current) = snapshot.slots.get(slot) else { return };
    if current.is_some() != extract {
        return;
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    if extract {
        extract_to_player(host, player, level, pos, slot, now);
    } else {
        insert_held(host, player, pos, slot, physical, now);
    }
}

pub(crate) fn predict_buffer_click(host: &dyn ClientHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main || !on_grid_level(&event.click.dimension) {
        return Flow::Continue;
    }
    let is_buffer = host.local_player().and_then(|player| player.body(host)).and_then(|body| body.entity().level(host))
        .and_then(|level| level.block_state(host, event.click.pos))
        .and_then(|state| state.block().id(host))
        .is_some_and(|id| BatteryBufferSpec::from_block_id(id).is_some());
    if !is_buffer {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if !on_grid_level(&event.click.dimension) || event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.click.player) else { return Flow::Continue };
    let pos = event.click.pos;
    let Some((level, physical)) = buffer_at(host, player, pos) else { return Flow::Continue };
    if !may_use_buffer(host, player, pos) {
        *event.cancellation_result = InteractionResult::Fail;
        return Flow::Cancel;
    }

    let crouching = player.body(&*host).and_then(|body| body.entity().is_crouching(&*host)).unwrap_or(false);
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let mut open = true;
    if let Some((snapshot, _)) = buffer_snapshot(pos, physical.clone()) {
        if crouching && event.click.stack.is_none() {
            if let Some(slot) = snapshot.slots.iter().rposition(Option::is_some) {
                extract_to_player(host, player, level, pos, slot, now);
                open = false;
            }
        } else if !crouching && held_battery(host, player).is_some_and(|(_, _, battery)| battery.tier == snapshot.tier) {
            if let Some(slot) = snapshot.slots.iter().position(Option::is_none) {
                insert_held(host, player, pos, slot, physical, now);
                open = false;
            }
        }
    }
    if open {
        if let Err(message) = super::screens::open_battery_buffer(host, player, pos) {
            let _ = player.tell(host, message);
        }
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

/// `Hooks::break_block` (server): drops batteries from a broken buffer with their charge kept.
pub fn break_block(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    // BreakBlockEvent carries no dimension. Resolve it from the acting player before
    // touching the position-keyed Overworld grid.
    let Some(player) = host.players().acting_player() else { return };
    let Some(level) = player.level(&*host) else { return };
    if host.level(super::DIMENSION) != Some(level) {
        return;
    }
    if !event.state.block().id(&*host).is_some_and(|id| BatteryBufferSpec::from_block_id(id).is_some()) {
        return;
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let Some((drops, rules)) = try_take_buffer_on_break(event.pos, now) else { return };
    for bat in drops {
        if let Some(stack) = make_battery_stack(&*host, bat, &rules) {
            let _ = level.spawn_item(
                host,
                f64::from(event.pos[0]) + 0.5,
                f64::from(event.pos[1]) + 0.5,
                f64::from(event.pos[2]) + 0.5,
                stack,
                10,
            );
        }
    }
}

/// Spawns drained batteries scattered by overvoltage explosions.
pub fn spawn_scattered(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    let scattered = state.power.take_scattered_batteries();
    for (pos, bats) in scattered {
        for bat in bats {
            if let Some(stack) = make_battery_stack(&*host, bat, &state.rules) {
                let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5, stack, 10);
            }
        }
    }
}

/// Recover any cargo whose hauling task was interrupted or cleared by a reload.
pub(crate) fn recover_shipments(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if !state.power.has_battery_shipments() {
        return;
    }
    let active: Vec<_> = state.camps.iter().flat_map(|camp| camp.active_battery_swaps()).collect();
    for (courier, pos, mut battery) in state.power.recover_battery_swaps(&active, &mut state.dirty) {
        battery.last_tick = now;
        let Some(stack) = make_battery_stack(&*host, battery, &state.rules) else { continue };
        let [x, y, z] = pos.map(|n| f64::from(n) + 0.5);
        if level.spawn_item(host, x, y, z, stack, 10).is_ok_and(|entity| entity.is_some()) {
            state.power.confirm_battery_recovery_drop(courier);
            state.dirty = true;
        }
    }
}

/// Portable devices draw from one sufficiently charged battery of the device's tier.
pub(crate) fn spend_player_charge(host: &mut dyn ServerHost, player: PlayerRef, tier: power::VoltageTier, eu: u64) -> bool {
    let Some(rules) = state::try_with_state(|state| state.rules.clone()) else { return false };
    if !rules.power_enabled || eu == 0 {
        return false;
    }
    let Some(level) = host.level(super::DIMENSION) else { return false };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let candidate = player.with_inventory(&*host, |inventory| {
        inventory.iter().filter(|(slot, _)| *slot <= LAST_SLOT).find_map(|(slot, view)| {
            let stack = view.project()?;
            let mut battery = read_battery(&ItemResource::of(&stack), stack.item().id(&*host)?)?;
            if battery.tier != tier {
                return None;
            }
            battery.apply_self_discharge(now, &rules);
            if battery.stored_eu < eu || battery.discharge(tier.voltage(), eu).ok()? != eu {
                return None;
            }
            let updated = write_battery(&*host, stack, battery, &rules);
            let written = read_battery(&ItemResource::of(&updated), updated.item().id(&*host)?)?;
            (written == battery).then_some((slot, updated))
        })
    }).flatten();
    candidate.is_some_and(|(slot, updated)| player.set_inventory_slot(host, slot, Some(updated)).is_ok())
}

/// Periodically applies self-discharge to battery items carried in players' inventories.
pub fn tick_player_batteries(host: &mut dyn ServerHost, state: &State, time: u64) {
    if !state.rules.battery_self_discharge || time % SELF_DISCHARGE_INTERVAL != 0 {
        return;
    }
    for p in host.players().server_players() {
        let h: &dyn Host = &*host;
        let stacks: Vec<(u32, ItemStack, String)> = p
            .with_inventory(h, |view| {
                view.iter()
                    .filter(|(slot, _)| *slot <= LAST_SLOT)
                    .filter_map(|(slot, v)| {
                        let id = v.item().id(h)?;
                        BatterySpec::from_item_id(id)?;
                        v.project().map(|s| (slot, s, id.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (slot, stack, id) in stacks {
            let Some(mut bat) = read_battery(&ItemResource::of(&stack), &id) else { continue };
            let before = (bat.stored_eu, bat.last_tick);
            bat.apply_self_discharge(time, &state.rules);
            if (bat.stored_eu, bat.last_tick) != before {
                let updated = write_battery(&*host, stack, bat, &state.rules);
                let _ = p.set_inventory_slot(host, slot, Some(updated));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POS: Pos = [1, 64, 1];

    #[test]
    fn comparator_updates_only_when_the_signal_changes() {
        let step = |prev: &BTreeMap<Pos, u8>, signal| merge_signals(prev, &[(POS, signal, true)]);
        let (empty, changed) = step(&BTreeMap::new(), 0);
        assert!(changed.is_empty());
        let (charged, changed) = step(&empty, 8);
        assert_eq!(changed, vec![POS]);
        let (same, changed) = step(&charged, 8);
        assert!(changed.is_empty());
        let (full, changed) = step(&same, 15);
        assert_eq!(changed, vec![POS]);
        let (drained, changed) = step(&full, 0);
        assert_eq!(changed, vec![POS]);
        assert_eq!(drained.get(&POS), Some(&0));
    }

    #[test]
    fn unloaded_buffers_keep_their_value_until_loaded() {
        let prev = BTreeMap::from([(POS, 4)]);
        let (next, changed) = merge_signals(&prev, &[(POS, 9, false)]);
        assert!(changed.is_empty());
        assert_eq!(next.get(&POS), Some(&4));
        let (next, changed) = merge_signals(&next, &[(POS, 9, true)]);
        assert_eq!(changed, vec![POS]);
        assert_eq!(next.get(&POS), Some(&9));
    }

    #[test]
    fn a_removed_buffer_is_reported_only_if_it_had_a_signal() {
        let (next, changed) = merge_signals(&BTreeMap::from([(POS, 9)]), &[]);
        assert!(next.is_empty());
        assert_eq!(changed, vec![POS]);
        let (next, changed) = merge_signals(&BTreeMap::from([(POS, 0)]), &[]);
        assert!(next.is_empty() && changed.is_empty());
    }

    #[test]
    fn only_the_overworld_reaches_the_buffer_grid() {
        assert!(on_grid_level(&LevelDimension::Overworld));
        assert!(!on_grid_level(&LevelDimension::Nether));
        assert!(!on_grid_level(&LevelDimension::End));
    }

    #[test]
    fn only_buffer_blocks_get_the_comparator_part() {
        assert!(ALL_BUFFER_IDS.iter().all(|id| BatteryBufferSpec::from_block_id(id).is_some()));
        assert!(!ALL_BUFFER_IDS.contains(&crate::core::rf_converter::RF_CONVERTER_BLOCK));
    }

    #[test]
    fn comparator_hook_never_reenters_state() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        SIGNALS.lock().unwrap_or_else(|e| e.into_inner()).insert(POS, 7);
        state::with_state(|_| assert_eq!(signal_at(POS), 7));
        reset_signals();
    }
}
