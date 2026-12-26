//! PWR1: Sunrise adapter for GregTech-style electricity (chunk-aware network recomputation,
//! block sync, multimeter right-click, cable burn, overvoltage fire/explosion, and bare-wire shock).
//!
//! Re-entrancy contract:
//! - `chunk_load`, `chunk_unload` and `block_changed` never lock `STATE`; they push onto `QUEUE`
//!   (a short bounded mutex never held across a host call), drained by `level_tick`.
//! - `right_click_block` (multimeter) uses `state::try_with_state` and fails closed when held.

use super::state::{self, State};
use crate::core::power::{
    self, BURNT_CABLE_BLOCK, BreakBy, BurnReason, Face, MULTIMETER_ITEM, MeterLine, PowerEvent, PowerNode, TransformerMode,
};
use crate::core::power_machines::{self, ConsumerKind, GeneratorKind};
use crate::core::rf_converter::{self, RF_CONVERTER_BLOCK};
use crate::core::hydroponics::Greenhouse;
use crate::core::live_wires::LiveWires;
use crate::core::{Pos, fire::Cause};
use crate::tr;
use mod_api::*;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// More than one `/fill` changes: a lost note would leave the old machine in the grid.
const QUEUE_CAP: usize = 40_000;
const WARN_RANGE_SQ: f64 = 48.0 * 48.0;
const SHOCK_INTERVAL: u64 = 10;

/// Hook notifications queued without locking `STATE`, drained on the overworld tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PowerNote {
    ChunkLoad([i32; 2]),
    ChunkUnload([i32; 2]),
    BlockSet { pos: Pos, node: Option<PowerNode> },
    /// The same block facing the same way, with another state (`lit`, `open`): its machine stays.
    BlockFlip { pos: Pos, node: PowerNode, lit: Option<bool> },
    /// A player-hook break by the crew or a sneaking member, queued before the block change it explains.
    Removed { pos: Pos, by: BreakBy },
    RaiderRepair(power::PowerRepairRecord),
}

pub(crate) fn raid_generator_repair(pos: Pos, block_id: &str, props: Vec<(String, String)>, claimed: bool, destroyed: bool) -> Option<power::PowerRepairRecord> {
    if !claimed || !destroyed || !matches!(PowerNode::from_block(block_id, None), Some(PowerNode::Generator(_))) {
        return None;
    }
    Some(power::PowerRepairRecord { pos, block_id: block_id.to_owned(), props, kind: power::PowerRepairKind::ExplodedMachine })
}

pub(crate) fn record_raider_repair(record: power::PowerRepairRecord) {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(PowerNote::RaiderRepair(record));
}

static QUEUE: Mutex<Vec<PowerNote>> = Mutex::new(Vec::new());

/// Read by path searches and shocks without `STATE`; never held across a host call.
static LIVE: Mutex<LiveWires> = Mutex::new(LiveWires::new());
/// Moves whenever a wire goes live or cold, so walkers plan again.
static LIVE_GEN: AtomicU64 = AtomicU64::new(0);

fn live_wires() -> std::sync::MutexGuard<'static, LiveWires> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn note_live_change(changed: bool) {
    if changed {
        LIVE_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn live_wire_at(pos: Pos) -> bool {
    live_wires().contains(pos)
}

pub(super) fn live_generation() -> u64 {
    LIVE_GEN.load(Ordering::Relaxed)
}

fn push_note(note: PowerNote) {
    if let Ok(mut q) = QUEUE.lock() {
        if q.len() < QUEUE_CAP {
            q.push(note);
        }
    }
}

pub(crate) fn take_notes() -> Vec<PowerNote> {
    QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

/// Whether the converter's crafting recipe loads; the recipe's load condition reads it.
static CONVERTER_RECIPE: AtomicBool = AtomicBool::new(true);

struct ConverterRecipe;

impl LoadCondition for ConverterRecipe {
    fn test(&self, _args: &serde_json::Value) -> Result<bool, ConditionError> {
        Ok(CONVERTER_RECIPE.load(Ordering::Relaxed))
    }
}

/// Records what the rule says; true when the loaded recipes are out of date.
pub(crate) fn set_converter_recipe(enabled: bool) -> bool {
    CONVERTER_RECIPE.swap(enabled, Ordering::Relaxed) != enabled
}

/// Server tick: reloads the datapacks when `power_rf_converter` changes, so the recipe follows the rule.
pub fn sync_converter_recipe(host: &mut dyn ServerHost) {
    let Some(Some(enabled)) = state::try_with_state(|s| s.loaded.then_some(s.rules.power_rf_converter)) else { return };
    if set_converter_recipe(enabled) {
        host.commands().run_command("reload");
    }
}

/// `Hooks::break_block`: notes who removed a cable, before the block changes. Never touches `STATE`.
pub fn break_block(host: &mut dyn ServerHost, event: &BreakBlockEvent<'_>) {
    let Some(player) = host.players().acting_player() else { return };
    if !event.state.block().id(&*host).is_some_and(|id| PowerNode::from_block(id, None).is_some()) {
        return;
    }
    let uuid = player.uuid();
    if uuid == super::FAKE_UUID {
        push_note(PowerNote::Removed { pos: event.pos, by: BreakBy::Crew });
        return;
    }
    if player.level(&*host).is_none_or(|level| host.level(super::DIMENSION) != Some(level)) {
        return;
    }
    let sneaking = player
        .body(&*host)
        .is_some_and(|b| b.entity().is_shift_key_down(&*host) == Some(true) || b.entity().is_crouching(&*host) == Some(true));
    if sneaking && super::townhall::member(uuid, event.pos) {
        push_note(PowerNote::Removed { pos: event.pos, by: BreakBy::SneakingMember });
    }
}

/// Applies drained notes to the grid; `on_claim` says whether a colony holds a position.
pub(crate) fn apply_notes(state: &mut State, notes: Vec<PowerNote>, on_claim: impl Fn(Pos) -> bool) {
    let mut removed: Vec<(Pos, BreakBy)> = Vec::new();
    for note in notes {
        match note {
            PowerNote::ChunkLoad(chunk) => state.power.on_chunk_load(chunk),
            PowerNote::ChunkUnload(chunk) => state.power.on_chunk_unload(chunk),
            PowerNote::RaiderRepair(record) => {
                state.power.record_repair(record);
                state.dirty = true;
            }
            PowerNote::Removed { pos, by } => removed.push((pos, by)),
            PowerNote::BlockFlip { pos, node, lit } => {
                state.power.on_chunk_load(power::chunk_of(pos));
                let same = state.power.node(pos).and_then(PowerNode::block_id_and_props).is_some_and(|old| Some(old) == node.block_id_and_props());
                if !same {
                    state.power.set_node(pos, node);
                } else if let (Some(PowerNode::Consumer(c)), Some(lit)) = (state.power.node_mut(pos), lit) {
                    // A lamp switched by a command: the next tick sees the difference and sets the block right.
                    if c.kind.is_lamp() {
                        c.powered = lit;
                    }
                }
                state.dirty = true;
            }
            PowerNote::BlockSet { pos, node } => {
                state.power.on_chunk_load(power::chunk_of(pos));
                match node {
                    Some(n) => {
                        if matches!(n, PowerNode::BurntCable) && on_claim(pos) {
                            state.power.note_burnt(pos);
                        }
                        state.power.set_node(pos, n);
                    }
                    None => {
                        let by = removed.iter().find(|r| r.0 == pos).map_or(BreakBy::Other, |r| r.1);
                        state.power.block_broken(pos, by, on_claim(pos));
                    }
                }
                state.dirty = true;
            }
        }
    }
}

pub fn reset() {
    let _ = take_notes();
    note_live_change(live_wires().clear());
    super::battery::reset_signals();
}

pub fn register(r: &mut dyn Registrar) {
    r.register_load_condition("foundry_settlements:rf_converter_enabled", ConverterRecipe);
    let _ = r.block_entity_type("rf_converter").blocks(&["rf_converter"]).build();
    let block = r.block_key(RF_CONVERTER_BLOCK);
    r.block_energy(
        &block,
        ModEnergyBuffer {
            capacity: rf_converter::MAX_PUSH_BUFFER_RF as i32,
            max_insert: rf_converter::MAX_PUSH_BUFFER_RF as i32,
            max_extract: 0,
            insert_faces: [true; 6],
            extract_faces: [false; 6],
        },
    );
}

/// `Hooks::chunk_load` (server): marks a chunk loaded for lazy network recomputation.
/// Never touches `STATE`.
pub fn chunk_load(dimension: &str, chunk: [i32; 2]) {
    if dimension == super::DIMENSION {
        push_note(PowerNote::ChunkLoad(chunk));
    }
}

/// `Hooks::chunk_unload` (server): marks a chunk unloaded so unloaded cables are never ticked.
/// Never touches `STATE`.
pub fn chunk_unload(dimension: &str, chunk: [i32; 2]) {
    if dimension == super::DIMENSION {
        push_note(PowerNote::ChunkUnload(chunk));
    }
}

/// `Hooks::block_changed` (server): tracks placement/removal of cables, burnt cables, and transformers.
/// Never touches `STATE`.
pub fn block_changed(level: &dyn LevelHost, event: &BlockChangedEvent) {
    if event.dimension != LevelDimension::Overworld {
        return;
    }
    let states = level.block_states();
    let Some(meta) = states.metadata() else { return };
    let (Ok(old), Ok(new)) = (meta.name(event.old.block()), meta.name(event.new.block())) else { return };
    let old_is_power = PowerNode::from_block(old, None).is_some();
    let new_facing = event.new.property(&*meta, "facing").ok().flatten();
    let new_node = PowerNode::from_block(new, new_facing);
    if !old_is_power && new_node.is_none() {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let old_facing = event.old.property(&*meta, "facing").ok().flatten();
    match new_node {
        Some(node) if old == new && old_facing == new_facing => {
            let lit = event.new.property(&*meta, "lit").ok().flatten().map(|v| v == "true");
            push_note(PowerNote::BlockFlip { pos, node, lit });
        }
        node => push_note(PowerNote::BlockSet { pos, node }),
    }
}

/// State-free / `try_with_state` half of the multimeter right-click (callable from `reentry_tests`).
pub(crate) enum MeterAction {
    Reading(MeterLine),
    RfConverter(crate::core::Line),
    Toggled(TransformerMode),
}

pub(crate) fn try_insert_fuel(pos: Pos, item_id: &str, fallback_node: Option<PowerNode>) -> Option<(u64, Option<&'static str>)> {
    state::try_with_state(|state| {
        if state.power.node(pos).is_none() {
            if let Some(node) = fallback_node {
                state.power.on_chunk_load(power::chunk_of(pos));
                state.power.set_node(pos, node);
                state.dirty = true;
            }
        }
        if let Some(PowerNode::Generator(g)) = state.power.node_mut(pos) {
            if let Some(res) = g.add_fuel_item(item_id) {
                state.dirty = true;
                return Some(res);
            }
        }
        None
    })
    .flatten()
}

pub(crate) fn try_meter_action(pos: Pos, crouching: bool, fallback_node: Option<PowerNode>) -> Option<MeterAction> {
    state::try_with_state(|state| {
        if state.power.node(pos).is_none() {
            if let Some(node) = fallback_node {
                state.power.on_chunk_load(power::chunk_of(pos));
                state.power.set_node(pos, node);
                state.dirty = true;
            }
        }
        if crouching {
            if let Some(mode) = state.power.toggle_transformer(pos) {
                state.dirty = true;
                return Some(MeterAction::Toggled(mode));
            }
        }
        if let Some(PowerNode::RfConverter(c)) = state.power.node(pos) {
            return Some(MeterAction::RfConverter(c.readout_line(&state.rules)));
        }
        state.power.read_meter_with_rules(pos, &state.rules).map(|r| MeterAction::Reading(r.into_line()))
    })
    .flatten()
}

/// `Hooks::right_click_block` (server): right-clicking with the multimeter reads voltage, amps,
/// cable loss or transformer EU; sneaking + right-clicking a transformer toggles StepDown/StepUp.
pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.dimension != LevelDimension::Overworld || event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = event.click.stack else {
        return Flow::Continue;
    };
    let Some(item_id) = stack.item().id(&*host) else {
        return Flow::Continue;
    };
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let pos = event.click.pos;
    if item_id != MULTIMETER_ITEM {
        if power_machines::solid_fuel_eu(item_id).is_none() {
            return Flow::Continue;
        }
        let Some(block_state) = level.block_state(&*host, pos) else {
            return Flow::Continue;
        };
        let Some(block_id) = block_state.block().id(&*host) else {
            return Flow::Continue;
        };
        if !matches!(GeneratorKind::from_block_id(block_id), Some(GeneratorKind::CombustionLv | GeneratorKind::CombustionMv)) {
            return Flow::Continue;
        }
        let facing = host.block_states().metadata().and_then(|m| block_state.property(&*m, "facing").ok().flatten().map(str::to_owned));
        let fallback = PowerNode::from_block(block_id, facing.as_deref());
        let Some((added_eu, return_item)) = try_insert_fuel(pos, item_id, fallback) else {
            let _ = player.tell(host, tr!("message.foundry_settlements.power_generator_fuel_full", "Generator fuel buffer is full."));
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        };
        if player.game_mode(&*host) != Some(GameMode::Creative) {
            if let Some(living) = player.body(&*host).and_then(|body| host.living(body.entity())) {
                let _ = living.set_hand_item(host, event.click.hand, stack.clone().shrink(1));
            }
            if let Some(ret_id) = return_item {
                if let Some(ret_stack) = Identifier::parse(ret_id).ok().and_then(|k| host.item_key(&k)).and_then(|k| ItemStack::new(k, 1)) {
                    if let Ok(Some(rest)) = player.give_stack(host, ret_stack) {
                        let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5, rest, 10);
                    }
                }
            }
        }
        let _ = player.tell(host, tr!("message.foundry_settlements.power_generator_fueled", "Added %s EU of fuel to generator.", added_eu));
        *event.cancellation_result = InteractionResult::SuccessServer;
        return Flow::Cancel;
    }
    let fallback = level.block_state(&*host, pos).and_then(|s| {
        let id = s.block().id(&*host)?;
        let facing = host.block_states().metadata().and_then(|m| s.property(&*m, "facing").ok().flatten().map(str::to_owned));
        PowerNode::from_block(id, facing.as_deref()).filter(|n| !matches!(n, PowerNode::NetworkCable))
    });
    if fallback.is_none() {
        return Flow::Continue;
    }
    if !super::battery::spend_player_charge(host, player, power::VoltageTier::Lv, 1) {
        let _ = player.tell(host, tr!("message.foundry_settlements.multimeter_no_charge", "The multimeter needs a charged LV battery."));
        *event.cancellation_result = InteractionResult::SuccessServer;
        return Flow::Cancel;
    }
    let crouching = player.body(&*host).and_then(|body| body.entity().is_crouching(&*host)).unwrap_or(false);
    let Some(action) = try_meter_action(pos, crouching, fallback) else {
        return Flow::Continue;
    };
    let msg = match action {
        MeterAction::Toggled(TransformerMode::StepDown) => {
            tr!("message.foundry_settlements.power_transformer_step_down", "Transformer set to step-down (1A high -> 4A low).")
        }
        MeterAction::Toggled(TransformerMode::StepUp) => {
            tr!("message.foundry_settlements.power_transformer_step_up", "Transformer set to step-up (4A low -> 1A high).")
        }
        MeterAction::Reading(MeterLine::Cable { tier, voltage, max_voltage, amps, max_amps, loss, insulated, net_size }) => {
            if insulated {
                tr!(
                    "message.foundry_settlements.power_meter_cable_insulated",
                    "Cable (%s, insulated): %s/%s V, %s/%s A, loss %s EU/m, network %s blocks.",
                    tier, voltage, max_voltage, amps, max_amps, loss, net_size
                )
            } else {
                tr!(
                    "message.foundry_settlements.power_meter_cable_bare",
                    "Wire (%s, bare): %s/%s V, %s/%s A, loss %s EU/m, network %s blocks.",
                    tier, voltage, max_voltage, amps, max_amps, loss, net_size
                )
            }
        }
        MeterAction::Reading(MeterLine::BurntCable) => {
            tr!("message.foundry_settlements.power_meter_burnt_cable", "Burnt cable: destroyed by overload and carries no power.")
        }
        MeterAction::Reading(MeterLine::Transformer { low_tier, high_tier, step_up, stored_eu, capacity_eu, voltage, amps }) => {
            if step_up {
                tr!(
                    "message.foundry_settlements.power_meter_transformer_up",
                    "Transformer (%s -> %s, step-up): %s/%s EU, last %s V @ %s A.",
                    low_tier, high_tier, stored_eu, capacity_eu, voltage, amps
                )
            } else {
                tr!(
                    "message.foundry_settlements.power_meter_transformer_down",
                    "Transformer (%s -> %s, step-down): %s/%s EU, last %s V @ %s A.",
                    high_tier, low_tier, stored_eu, capacity_eu, voltage, amps
                )
            }
        }
        MeterAction::Reading(MeterLine::Machine { tier, stored_eu, capacity_eu, voltage, amps }) => {
            tr!(
                "message.foundry_settlements.power_meter_machine",
                "Machine (%s): %s/%s EU, last %s V @ %s A.",
                tier, stored_eu, capacity_eu, voltage, amps
            )
        }
        MeterAction::Reading(MeterLine::RfConverter { .. }) => {
            tr!("message.foundry_settlements.power_meter_rf_converter_disabled", "RF->LV Converter: disabled by power_rf_converter rule.")
        }
        MeterAction::RfConverter(line) => super::lang::text(&line),
        MeterAction::Reading(MeterLine::BatteryBuffer { tier, batteries, slots, stored_eu, capacity_eu, comparator, voltage, amps }) => {
            tr!(
                "message.foundry_settlements.power_meter_battery_buffer",
                "Battery Buffer (%s, %s/%s batteries): %s/%s EU, redstone %s/15, last %s V @ %s A.",
                tier, batteries, slots, stored_eu, capacity_eu, comparator, voltage, amps
            )
        }
        MeterAction::Reading(MeterLine::Generator { kind, tier, stored_eu, capacity_eu, fuel_eu, steam_mb, last_eu_out, voltage, amps, .. }) => match kind {
            GeneratorKind::SteamTurbineLv => tr!(
                "message.foundry_settlements.power_meter_steam_turbine",
                "Steam Turbine (%s): %s/%s EU, steam %s mB, out %s EU/t (%s V @ %s A).",
                tier, stored_eu, capacity_eu, steam_mb, last_eu_out, voltage, amps
            ),
            GeneratorKind::CombustionLv | GeneratorKind::CombustionMv => tr!(
                "message.foundry_settlements.power_meter_combustion",
                "Combustion Generator (%s): %s/%s EU, fuel %s EU, out %s EU/t (%s V @ %s A).",
                tier, stored_eu, capacity_eu, fuel_eu, last_eu_out, voltage, amps
            ),
            GeneratorKind::SolarPanelUlv => tr!(
                "message.foundry_settlements.power_meter_solar",
                "Solar Panel (%s): %s/%s EU, out %s EU/t (%s V @ %s A).",
                tier, stored_eu, capacity_eu, last_eu_out, voltage, amps
            ),
        },
        MeterAction::Reading(MeterLine::Consumer { kind, tier, stored_eu, capacity_eu, draw_eu, powered, voltage, amps, .. }) => {
            let status = if powered { "ON" } else { "OFF" };
            match kind {
                ConsumerKind::ElectricLight => tr!(
                    "message.foundry_settlements.power_meter_electric_light",
                    "Electric Light (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::ElectricFreezer => tr!(
                    "message.foundry_settlements.power_meter_electric_freezer",
                    "Electric Freezer (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::ElectricFurnace => tr!(
                    "message.foundry_settlements.power_meter_electric_furnace",
                    "Electric Furnace (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::RadioTelegraph => tr!(
                    "message.foundry_settlements.power_meter_radio_telegraph",
                    "Signal Console (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::TradeBeacon => tr!(
                    "message.foundry_settlements.power_meter_trade_beacon",
                    "Trade Beacon (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::HydroponicBasin => tr!(
                    "message.foundry_settlements.power_meter_hydroponic_basin",
                    "Hydroponic Basin (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::SunLamp => tr!(
                    "message.foundry_settlements.power_meter_sun_lamp",
                    "Sun Lamp (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
                ConsumerKind::SentryTurret | ConsumerKind::HeavyAutocannon | ConsumerKind::LongshotTurret => super::lang::text(&crate::line!(
                    "message.foundry_settlements.power_meter_turret",
                    "%s (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    crate::core::line::Arg::item(kind.block_id()), tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                )),
                ConsumerKind::ElectricWorkshop => tr!(
                    "message.foundry_settlements.power_meter_electric_workshop",
                    "Electric Workshop (%s, %s): %s/%s EU, draw %s EU/t, last %s V @ %s A.",
                    tier, status, stored_eu, capacity_eu, draw_eu, voltage, amps
                ),
            }
        }
    };
    let _ = player.tell(host, msg);
    *event.cancellation_result = InteractionResult::Consume;
    Flow::Cancel
}

/// Overworld tick driver: drains hook notes, recomputes loaded networks, steps transformers,
/// applies cable burns / overvoltage fires, and shocks living entities on bare energized wires.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, time: u64) {
    apply_notes(state, take_notes(), super::townhall::on_claim);

    super::battery::publish_signals(host, level, &state.power, &state.rules);

    super::battery::tick_player_batteries(host, state, time);

    if !state.rules.power_enabled || state.power.is_empty() {
        note_live_change(live_wires().clear());
        for (pos, lit) in state.power.shut_off() {
            let _ = level.set_block_property(host, pos, "lit", if lit { "true" } else { "false" }, BlockUpdateFlags::CLIENTS);
            state.dirty = true;
        }
        share_power(state);
        return;
    }

    // Each settlement's storm and eclipse stay over its own land.
    let scope = crate::core::event_scope::EventScope::of(&state.camps, time, |_| None);
    let storm = scope.skies.iter().any(|s| s.power_outage);
    let over = |chunk: [i32; 2]| storm && scope.sky_at([chunk[0] * 16 + 8, 0, chunk[1] * 16 + 8]).is_some_and(|s| s.power_outage);
    // A settlement whose time stands still burns no fuel and drains no battery.
    let still: Vec<_> = state.camps.iter().filter(|c| c.clock.paused()).map(crate::core::event_scope::Ground::of).collect();
    state.power.hold(|chunk| still.iter().any(|g| crate::core::claims::within(g.heart, chunk, g.radius)));
    for (pos, lit) in state.power.outage(over) {
        let _ = level.set_block_property(host, pos, "lit", if lit { "true" } else { "false" }, BlockUpdateFlags::CLIENTS);
    }

    state.power.begin_tick();
    if state.rules.power_rf_converter {
        pull_rf_for_converters(host, level, state);
    }
    pull_fluids_for_generators(host, level, state);
    let day_time = level.day_time(&*host).unwrap_or(0).rem_euclid(24_000);
    let is_day = !(13_000..23_000).contains(&day_time);
    let dimmed = scope.skies.iter().any(|s| s.eclipse || s.hazy());
    let raining = level.is_raining(&*host).unwrap_or(false);
    let mut events = Vec::new();
    state.power.step_generators(
        |pos| {
            let open = is_day && level.can_see_sky(&*host, [pos[0], pos[1] + 1, pos[2]]) == Some(true);
            crate::core::hazards::solar_light(open, raining, scope.sky_at(pos).filter(|_| dimmed))
        },
        &state.rules,
        &mut events,
    );
    state.power.step_rf_converters(&state.rules, &mut events);
    state.power.step_transformers(&state.rules, &mut events);
    state.power.step_battery_buffers(&state.rules, &mut events);
    state.power.set_night(!is_day);
    let light_changes = state.power.step_consumers(&state.rules);
    step_electric_furnaces(host, level, state);

    for (pos, lit) in light_changes {
        let _ = level.set_block_property(host, pos, "lit", if lit { "true" } else { "false" }, BlockUpdateFlags::CLIENTS);
    }
    for ev in events {
        apply_event(host, level, state, ev);
    }
    super::battery::spawn_scattered(host, level, state);
    if time % 20 == 0 {
        let planted = |pos: Pos| {
            let over = level.block_state(&*host, [pos[0], pos[1] + 1, pos[2]])?;
            Some(over.block().id(&*host).is_some_and(|id| crate::core::crops::def(id).is_some()))
        };
        let wilted = wilt_dry_basins(state, planted);
        // Without neighbour updates: they would uproot the crops around it if the lamps are dark too.
        if let Some(air) = state_of(&*host, "minecraft:air") {
            for pos in wilted {
                let _ = level.set_block(host, [pos[0], pos[1] + 1, pos[2]], air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
            }
        }
    }
    share_power(state);

    note_live_change(live_wires().update(&state.power, &state.rules, time));
}

/// Tells the settlements and the crop hook what runs, from one look at the grid for the greenhouses.
fn share_power(state: &mut State) {
    let green = Arc::new(Greenhouse::of(&state.power, &state.rules));
    for camp in &mut state.camps {
        camp.sync_power_shared(&state.power, &state.rules, &green);
    }
    super::crops::publish_greenhouse(green);
}

/// The basins whose crop has to go; only those are worth a save.
pub(super) fn wilt_dry_basins(state: &mut State, planted: impl FnMut(Pos) -> Option<bool>) -> Vec<Pos> {
    let wilted = state.power.wilting_basins(planted);
    state.dirty |= !wilted.is_empty();
    wilted
}

fn state_of(host: &dyn ServerHost, id: &str) -> Option<BlockState> {
    let key = host.block_key(id)?;
    host.block_states().default_state(key).ok()
}

fn face_to_direction(face: Face) -> Direction {
    match face {
        Face::North => Direction::North,
        Face::South => Direction::South,
        Face::East => Direction::East,
        Face::West => Direction::West,
        Face::Up => Direction::Up,
        Face::Down => Direction::Down,
    }
}

fn drain_self_energy_buffer(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, want: u32) -> u32 {
    if want == 0 {
        return 0;
    }
    let Some(entity) = host.block_entity(level, pos) else { return 0 };
    let Some(data) = entity.data(&*host) else { return 0 };
    let key = JavaString::from("energy");
    let stored = match data.get(&key) {
        Some(Tag::Int(v)) if *v > 0 => *v as u32,
        _ => return 0,
    };
    let take = stored.min(want);
    let rem = (stored - take) as i32;
    let _ = entity.merge_data_quiet(host, Compound::from([(key, Tag::Int(rem))]));
    take
}

fn pull_rf_for_converters(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    let converters = state.power.loaded_rf_converters();
    for (pos, out_face) in converters {
        let want = match state.power.node(pos) {
            Some(PowerNode::RfConverter(c)) => c.want_rf(&state.rules),
            _ => 0,
        };
        if want == 0 {
            continue;
        }
        let mut taken = drain_self_energy_buffer(host, level, pos, want);
        for face in Face::ALL {
            if face == out_face {
                continue;
            }
            let remaining = want.saturating_sub(taken);
            if remaining == 0 {
                break;
            }
            let nb = face.step(pos);
            let side = face_to_direction(face.opposite());
            if let Some(cap) = level.capability(host, &ENERGY, nb, Some(side)) {
                let pulled = host.transaction(|host, tx| cap.extract(host, tx, remaining)).unwrap_or(0);
                taken = taken.saturating_add(pulled);
            }
        }
        if taken > 0 {
            if let Some(PowerNode::RfConverter(c)) = state.power.node_mut(pos) {
                c.accept_rf(taken, state.rules.power_rf_efficiency_percent);
                state.dirty = true;
            }
        }
    }
}

fn pull_fluids_for_generators(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    let gens = state.power.loaded_generators();
    for (pos, kind, out_face) in gens {
        match kind {
            GeneratorKind::SteamTurbineLv => {
                let want = match state.power.node(pos) {
                    Some(PowerNode::Generator(g)) => g.want_steam_mb().min(200),
                    _ => 0,
                };
                if want == 0 {
                    continue;
                }
                let mut taken = 0u32;
                for face in Face::ALL {
                    if face == out_face {
                        continue;
                    }
                    let rem = want.saturating_sub(taken);
                    if rem == 0 {
                        break;
                    }
                    let nb = face.step(pos);
                    let side = face_to_direction(face.opposite());
                    let Some(cap) = level.capability(host, &FLUIDS, nb, Some(side)) else { continue };
                    for slot in 0..cap.size(host) {
                        let Some(res) = cap.resource(host, slot) else { continue };
                        if cap.amount(host, slot) == 0 {
                            continue;
                        }
                        if res.fluid().key().and_then(|k| k.id(&*host)).is_some_and(power_machines::is_steam_fluid) {
                            let got = host.transaction(|h, tx| cap.extract(h, tx, &res, rem)).unwrap_or(0);
                            taken = taken.saturating_add(got);
                            break;
                        }
                    }
                }
                if taken > 0 {
                    if let Some(PowerNode::Generator(g)) = state.power.node_mut(pos) {
                        g.add_steam(taken);
                        state.dirty = true;
                    }
                }
            }
            GeneratorKind::CombustionLv | GeneratorKind::CombustionMv => {
                let want = match state.power.node(pos) {
                    Some(PowerNode::Generator(g)) => g.want_lava_mb().min(100),
                    _ => 0,
                };
                if want == 0 {
                    continue;
                }
                let mut taken = 0u32;
                for face in Face::ALL {
                    if face == out_face {
                        continue;
                    }
                    let rem = want.saturating_sub(taken);
                    if rem == 0 {
                        break;
                    }
                    let nb = face.step(pos);
                    let side = face_to_direction(face.opposite());
                    let Some(cap) = level.capability(host, &FLUIDS, nb, Some(side)) else { continue };
                    for slot in 0..cap.size(host) {
                        let Some(res) = cap.resource(host, slot) else { continue };
                        if cap.amount(host, slot) == 0 {
                            continue;
                        }
                        if res.fluid().key().and_then(|k| k.id(&*host)) == Some("minecraft:lava") {
                            let got = host.transaction(|h, tx| cap.extract(h, tx, &res, rem)).unwrap_or(0);
                            taken = taken.saturating_add(got);
                            break;
                        }
                    }
                }
                if taken > 0 {
                    if let Some(PowerNode::Generator(g)) = state.power.node_mut(pos) {
                        g.add_lava_mb(taken);
                        state.dirty = true;
                    }
                }
            }
            GeneratorKind::SolarPanelUlv => {}
        }
    }
}

fn step_electric_furnaces(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    let furnaces = state.power.loaded_furnaces();
    for pos in furnaces {
        let Some(cap) = level.capability(host, &ITEMS, pos, None) else { continue };
        let mut found: Option<(ItemResource, &'static str)> = None;
        for slot in 0..cap.size(host) {
            let Some(res) = cap.resource(host, slot) else { continue };
            if cap.amount(host, slot) == 0 {
                continue;
            }
            if let Some(out_id) = res.item().id(&*host).and_then(power_machines::smelt_recipe) {
                found = Some((res, out_id));
                break;
            }
        }
        let percent = state.camps.iter().find_map(|c| c.workstation_penalty(pos)).map_or(100, |p| p.work_time_percent);
        let completed = match state.power.node_mut(pos) {
            Some(PowerNode::Consumer(c)) => c.advance_smelt(found.is_some(), percent),
            _ => false,
        };
        if completed {
            if let Some((in_res, out_id)) = found {
                if let Some(out_key) = Identifier::parse(out_id).ok().and_then(|k| host.item_key(&k)) {
                    if let Some(out_stack) = ItemStack::new(out_key, 1) {
                        let out_res = ItemResource::of(&out_stack);
                        let _ = host.transaction(|h, tx| -> Result<(), ()> {
                            if cap.extract(h, tx, &in_res, 1).unwrap_or(0) != 1 {
                                return Err(());
                            }
                            if cap.insert(h, tx, &out_res, 1).unwrap_or(0) != 1 {
                                return Err(());
                            }
                            Ok(())
                        });
                        state.dirty = true;
                    }
                }
            }
        }
    }
}

fn apply_event(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, ev: PowerEvent) {
    match ev {
        PowerEvent::CableBurned { pos, reason } => {
            if let Some(burnt) = state_of(&*host, BURNT_CABLE_BLOCK) {
                let _ = level.set_block(host, pos, burnt, BlockUpdateFlags::CLIENTS);
            }
            state.dirty = true;
            let msg = match reason {
                BurnReason::Overvoltage => {
                    tr!("message.foundry_settlements.power_cable_burn_volt", "A cable burned from overvoltage at (%s, %s, %s)!", pos[0], pos[1], pos[2])
                }
                BurnReason::OverAmps => {
                    tr!("message.foundry_settlements.power_cable_burn_amps", "A cable burned from too many amps at (%s, %s, %s)!", pos[0], pos[1], pos[2])
                }
            };
            warn_nearby(host, pos, msg);
        }
        PowerEvent::Overvoltage { pos, received_v, max_v, explodes } => {
            if let Some(air) = state_of(&*host, "minecraft:air") {
                let _ = level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS);
            }
            state.dirty = true;
            // Start a Foundry fire in the owning colony (if any), and place a visible flame at the spot.
            let _ = super::fire::ignite_in_colony(host, level, state, pos, if explodes { 0.8 } else { 0.4 }, Cause::Spark);
            let _ = super::fire::ignite_visual(host, level, pos);
            let msg = if explodes {
                tr!(
                    "message.foundry_settlements.power_overvolt_explode",
                    "Overvoltage (%s V > %s V)! Machine exploded at (%s, %s, %s)!",
                    received_v, max_v, pos[0], pos[1], pos[2]
                )
            } else {
                tr!(
                    "message.foundry_settlements.power_overvolt_burnout",
                    "Overvoltage (%s V > %s V)! Machine burned out at (%s, %s, %s)!",
                    received_v, max_v, pos[0], pos[1], pos[2]
                )
            };
            warn_nearby(host, pos, msg);
        }
    }
}

fn warn_nearby(host: &mut dyn ServerHost, pos: Pos, msg: Text) {
    for p in host.players().server_players() {
        let Some(at) = p.body(&*host).and_then(|body| body.entity().position(&*host)) else { continue };
        let dx = at[0] - (pos[0] as f64 + 0.5);
        let dy = at[1] - (pos[1] as f64 + 0.5);
        let dz = at[2] - (pos[2] as f64 + 0.5);
        if dx * dx + dy * dy + dz * dz <= WARN_RANGE_SQ {
            let _ = p.tell(host, msg.clone());
        }
    }
}

/// Hurts every living thing on a live bare wire. Runs with `STATE` free, because hurting fires hooks.
pub(super) fn shock_tick(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % SHOCK_INTERVAL != 0 {
        return;
    }
    let live = live_wires().clone();
    let mut bodies: Vec<EntityRef> = Vec::new();
    for (min, max) in live.areas() {
        let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
            if !bodies.contains(&e) {
                bodies.push(e);
            }
            ControlFlow::Continue(())
        });
    }
    for body in bodies {
        let Some(damage) = body.position(&*host).and_then(|at| live.shock_for(at)) else { continue };
        if host.living(body).is_none() || super::kind_of(&*host, body) == "minecraft:armor_stand" || super::animals::table::get(body.id().get()).corpse {
            continue;
        }
        let _ = body.hurt(host, "minecraft:lightning_bolt", damage, None, None);
    }
}

#[cfg(test)]
mod cable_break_tests {
    use super::*;
    use crate::core::power::{CableMaterial, CableSpec, CableThickness, PowerRepairKind};

    fn state_with_cables(at: &[Pos]) -> State {
        let mut state = State::default();
        let spec = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
        for &pos in at {
            state.power.set_node(pos, PowerNode::cable(spec));
        }
        state
    }

    fn broke(pos: Pos) -> PowerNote {
        PowerNote::BlockSet { pos, node: None }
    }

    #[test]
    fn a_lamp_relit_by_the_grid_keeps_its_charge() {
        let pos = [1, 64, 0];
        let kind = power_machines::ConsumerKind::ElectricLight;
        let mut lamp = power_machines::ConsumerState::new(kind);
        lamp.stored_eu = 40;
        lamp.powered = true;
        let mut state = State::default();
        state.power.set_node(pos, PowerNode::Consumer(lamp));
        let announced = PowerNode::Consumer(power_machines::ConsumerState::new(kind));
        let seen = |state: &State| match state.power.node(pos) {
            Some(PowerNode::Consumer(c)) => (c.stored_eu, c.powered),
            _ => panic!("lamp gone"),
        };
        apply_notes(&mut state, vec![PowerNote::BlockFlip { pos, node: announced.clone(), lit: Some(true) }], |_| true);
        assert_eq!(seen(&state), (40, true));
        // A command turned the block off: the grid must notice, and lights it again.
        apply_notes(&mut state, vec![PowerNote::BlockFlip { pos, node: announced.clone(), lit: Some(false) }], |_| true);
        assert_eq!(seen(&state), (40, false));
        // A block set anew is another machine, also when the removal before it was never seen.
        apply_notes(&mut state, vec![PowerNote::BlockSet { pos, node: Some(announced) }], |_| true);
        assert_eq!(seen(&state), (0, false));
    }

    #[test]
    fn only_a_sneaking_member_or_the_crew_removes_a_colony_cable_without_a_repair() {
        let [other, sneak, crew, wild] = [[1, 64, 0], [2, 64, 0], [3, 64, 0], [4, 64, 0]];
        let mut state = state_with_cables(&[other, sneak, crew, wild]);
        let notes = vec![
            broke(other),
            PowerNote::Removed { pos: sneak, by: BreakBy::SneakingMember },
            broke(sneak),
            PowerNote::Removed { pos: crew, by: BreakBy::Crew },
            broke(crew),
            broke(wild),
        ];
        apply_notes(&mut state, notes, |pos| pos != wild);
        assert_eq!(state.power.node_count(), 0);
        let repairs: Vec<_> = state.power.repairs().iter().map(|r| (r.pos, r.kind)).collect();
        assert_eq!(repairs, vec![(other, PowerRepairKind::CutCable)]);
        assert!(state.dirty);
    }

    #[test]
    fn a_sneaking_member_also_drops_a_pending_repair_and_the_crew_keeps_it() {
        let [a, b] = [[1, 64, 0], [2, 64, 0]];
        let mut state = state_with_cables(&[a, b]);
        for pos in [a, b] {
            assert!(state.power.cut_cable(pos));
        }
        let notes = vec![
            PowerNote::Removed { pos: a, by: BreakBy::SneakingMember },
            broke(a),
            PowerNote::Removed { pos: b, by: BreakBy::Crew },
            broke(b),
        ];
        apply_notes(&mut state, notes, |_| true);
        assert_eq!(state.power.repairs().iter().map(|r| r.pos).collect::<Vec<_>>(), vec![b]);
    }

    #[test]
    fn a_grid_saved_before_repairs_loads_and_marks_a_broken_cable() {
        let mut state = state_with_cables(&[[1, 64, 0]]);
        let mut saved = serde_json::to_value(&state.power).unwrap();
        saved.as_object_mut().unwrap().remove("repairs");
        state.power = serde_json::from_value(saved).unwrap();
        apply_notes(&mut state, vec![broke([1, 64, 0])], |_| true);
        assert_eq!(state.power.repairs().len(), 1);
    }

    #[test]
    fn the_recipe_condition_follows_the_rule_and_asks_for_one_reload_per_change() {
        let test = || ConverterRecipe.test(&serde_json::Value::Null).unwrap();
        assert!(!set_converter_recipe(true));
        assert!(test());
        assert!(set_converter_recipe(false));
        assert!(!set_converter_recipe(false));
        assert!(!test());
        assert!(set_converter_recipe(true));
        assert!(test());
        let recipe = include_str!("../../data/foundry_settlements/recipe/rf_converter.json");
        let recipe: serde_json::Value = serde_json::from_str(recipe).unwrap();
        assert_eq!(recipe["neoforge:conditions"][0]["type"], "foundry_settlements:rf_converter_enabled");
    }
}

#[cfg(test)]
mod raid_repair_tests {
    use super::*;

    #[test]
    fn only_destroyed_claimed_generators_get_one_repair_with_original_state() {
        let pos = [17, 64, -4];
        let id = power_machines::COMBUSTION_GEN_MV;
        let props = vec![("facing".to_owned(), "west".to_owned())];
        assert!(raid_generator_repair(pos, id, props.clone(), false, true).is_none());
        assert!(raid_generator_repair(pos, id, props.clone(), true, false).is_none());
        assert!(raid_generator_repair(pos, "minecraft:stone", props.clone(), true, true).is_none());
        let record = raid_generator_repair(pos, id, props.clone(), true, true).unwrap();
        let mut grid = power::PowerGrid::default();
        grid.record_repair(record.clone());
        grid.record_repair(record);
        assert_eq!(grid.repairs().len(), 1);
        assert_eq!(grid.repairs()[0].pos, pos);
        assert_eq!(grid.repairs()[0].block_id, id);
        assert_eq!(grid.repairs()[0].props, props);
        let restored: power::PowerGrid = serde_json::from_str(&serde_json::to_string(&grid).unwrap()).unwrap();
        assert_eq!(restored.repairs(), grid.repairs());
    }
}
