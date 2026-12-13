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
    Some(write_battery(host, stack, bat, rules))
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
        if event.dimension == LevelDimension::Overworld {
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
pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let pos = event.click.pos;
    let Some(block_state) = level.block_state(&*host, pos) else {
        return Flow::Continue;
    };
    let Some(block_id) = block_state.block().id(&*host) else {
        return Flow::Continue;
    };
    if BatteryBufferSpec::from_block_id(block_id).is_none() {
        return Flow::Continue;
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;

    if let Some(stack) = event.click.stack {
        let Some(item_id) = stack.item().id(&*host) else {
            return Flow::Continue;
        };
        let Some(bat) = read_battery(&ItemResource::of(stack), item_id) else {
            return Flow::Continue;
        };
        let facing = host.block_states().metadata().and_then(|m| block_state.property(&*m, "facing").ok().flatten().map(str::to_owned));
        let fallback = BatteryBufferState::from_block(block_id, facing.as_deref()).map(PowerNode::BatteryBuffer);
        let Some(res) = try_insert_battery(pos, bat, now, fallback) else {
            return Flow::Continue;
        };
        let msg = match res {
            InsertResult::Inserted { slot } => {
                if player.game_mode(&*host) != Some(GameMode::Creative) {
                    if let Some(living) = host.living(player.entity()) {
                        let _ = living.set_hand_item(host, event.click.hand, stack.clone().shrink(1));
                    }
                }
                tr!("message.foundry_settlements.battery_inserted", "Inserted %s battery into slot %s.", bat.tier.name(), slot + 1)
            }
            InsertResult::Full => tr!("message.foundry_settlements.battery_buffer_full", "Battery buffer is full."),
            InsertResult::WrongTier { battery_tier, buffer_tier } => {
                tr!("message.foundry_settlements.battery_wrong_tier", "Cannot place a %s battery into a %s buffer.", battery_tier.name(), buffer_tier.name())
            }
        };
        let _ = player.tell(host, msg);
        *event.cancellation_result = InteractionResult::SuccessServer;
        return Flow::Cancel;
    }

    if player.entity().is_crouching(&*host).unwrap_or(false) {
        if let Some((bat, rules)) = try_extract_battery(pos, now) {
            if let Some(stack) = make_battery_stack(&*host, bat, &rules) {
                if let Ok(Some(rest)) = player.give_stack(host, stack) {
                    let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5, rest, 10);
                }
            }
            let _ = player.tell(
                host,
                tr!("message.foundry_settlements.battery_extracted", "Removed %s battery (%s/%s EU).", bat.tier.name(), bat.stored_eu, bat.capacity_eu(&rules)),
            );
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
    }
    Flow::Continue
}

/// `Hooks::break_block` (server): drops batteries from a broken buffer with their charge kept.
pub fn break_block(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    let Some(level) = host.level(super::DIMENSION) else { return };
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

/// Periodically applies self-discharge to battery items carried in players' inventories.
pub fn tick_player_batteries(host: &mut dyn ServerHost, level: LevelRef, state: &State, time: u64) {
    if !state.rules.battery_self_discharge || time % SELF_DISCHARGE_INTERVAL != 0 {
        return;
    }
    for p in host.players().server_players() {
        if p.level(&*host) != Some(level) {
            continue;
        }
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
