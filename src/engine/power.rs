//! PWR1: Sunrise adapter for GregTech-style electricity (chunk-aware network recomputation,
//! block sync, multimeter right-click, cable burn, overvoltage fire/explosion, and bare-wire shock).
//!
//! Re-entrancy contract:
//! - `chunk_load`, `chunk_unload` and `block_changed` never lock `STATE`; they push onto `QUEUE`
//!   (a short bounded mutex never held across a host call), drained by `level_tick`.
//! - `right_click_block` (multimeter) uses `state::try_with_state` and fails closed when held.

use super::state::{self, State};
use crate::core::power::{
    self, BURNT_CABLE_BLOCK, BurnReason, Face, MULTIMETER_ITEM, MeterLine, PowerEvent, PowerNode, TransformerMode,
};
use crate::core::rf_converter::{self, RF_CONVERTER_BLOCK};
use crate::core::{Pos, fire::Cause};
use crate::tr;
use mod_api::*;
use std::sync::Mutex;

const QUEUE_CAP: usize = 512;
const WARN_RANGE_SQ: f64 = 48.0 * 48.0;
const SHOCK_INTERVAL: u64 = 10;

/// Hook notifications queued without locking `STATE`, drained on the overworld tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PowerNote {
    ChunkLoad([i32; 2]),
    ChunkUnload([i32; 2]),
    BlockSet { pos: Pos, node: Option<PowerNode> },
}

static QUEUE: Mutex<Vec<PowerNote>> = Mutex::new(Vec::new());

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

pub fn reset() {
    let _ = take_notes();
}

pub fn register(r: &mut dyn Registrar) {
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
    push_note(PowerNote::BlockSet { pos, node: new_node });
}

/// State-free / `try_with_state` half of the multimeter right-click (callable from `reentry_tests`).
pub(crate) enum MeterAction {
    Reading(MeterLine),
    RfConverter {
        stored_eu: u32,
        capacity_eu: u32,
        last_rf_in: u32,
        last_eu_out: u32,
        wear_percent: u32,
        worn_out: bool,
        eff_percent: u32,
        enabled: bool,
    },
    Toggled(TransformerMode),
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
        state.power.read_meter_with_rules(pos, &state.rules).map(|r| match r.into_line() {
            MeterLine::RfConverter { stored_eu, capacity_eu, last_rf_in, last_eu_out, wear_percent, worn_out } => MeterAction::RfConverter {
                stored_eu,
                capacity_eu,
                last_rf_in,
                last_eu_out,
                wear_percent,
                worn_out: worn_out && state.rules.power_rf_wear,
                eff_percent: rf_converter::clamp_efficiency(state.rules.power_rf_efficiency_percent),
                enabled: state.rules.power_enabled && state.rules.power_rf_converter,
            },
            line => MeterAction::Reading(line),
        })
    })
    .flatten()
}

/// `Hooks::right_click_block` (server): right-clicking with the multimeter reads voltage, amps,
/// cable loss or transformer EU; sneaking + right-clicking a transformer toggles StepDown/StepUp.
pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = event.click.stack else {
        return Flow::Continue;
    };
    if stack.item().id(&*host) != Some(MULTIMETER_ITEM) {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let pos = event.click.pos;
    let fallback = level.block_state(&*host, pos).and_then(|s| {
        let id = s.block().id(&*host)?;
        let facing = host.block_states().metadata().and_then(|m| s.property(&*m, "facing").ok().flatten().map(str::to_owned));
        PowerNode::from_block(id, facing.as_deref())
    });
    let crouching = player.entity().is_crouching(&*host).unwrap_or(false);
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
        MeterAction::RfConverter { stored_eu, capacity_eu, last_rf_in, last_eu_out, wear_percent, worn_out, eff_percent, enabled } => {
            if !enabled {
                tr!("message.foundry_settlements.power_meter_rf_converter_disabled", "RF->LV Converter: disabled by power_rf_converter rule.")
            } else if worn_out {
                tr!("message.foundry_settlements.power_meter_rf_converter_worn", "RF->LV Converter: worn out (100%% wear) and needs repair.")
            } else {
                let loss_percent = 100u32.saturating_sub(eff_percent);
                tr!(
                    "message.foundry_settlements.power_meter_rf_converter",
                    "RF->LV Converter (%s%% eff, %s%% loss): %s RF/t in -> %s EU/t out, buffer %s/%s EU, wear %s%%.",
                    eff_percent, loss_percent, last_rf_in, last_eu_out, stored_eu, capacity_eu, wear_percent
                )
            }
        }
        MeterAction::Reading(MeterLine::BatteryBuffer { tier, batteries, slots, stored_eu, capacity_eu, comparator, voltage, amps }) => {
            tr!(
                "message.foundry_settlements.power_meter_battery_buffer",
                "Battery Buffer (%s, %s/%s batteries): %s/%s EU, redstone %s/15, last %s V @ %s A.",
                tier, batteries, slots, stored_eu, capacity_eu, comparator, voltage, amps
            )
        }
    };
    let _ = player.tell(host, msg);
    *event.cancellation_result = InteractionResult::Consume;
    Flow::Cancel
}

/// Overworld tick driver: drains hook notes, recomputes loaded networks, steps transformers,
/// applies cable burns / overvoltage fires, and shocks living entities on bare energized wires.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, time: u64) {
    let notes = take_notes();
    if !notes.is_empty() {
        for note in notes {
            match note {
                PowerNote::ChunkLoad(chunk) => state.power.on_chunk_load(chunk),
                PowerNote::ChunkUnload(chunk) => state.power.on_chunk_unload(chunk),
                PowerNote::BlockSet { pos, node } => {
                    state.power.on_chunk_load(power::chunk_of(pos));
                    match node {
                        Some(n) => state.power.set_node(pos, n),
                        None => {
                            state.power.remove_node(pos);
                        }
                    }
                    state.dirty = true;
                }
            }
        }
    }

    if !state.rules.power_enabled || state.power.is_empty() {
        return;
    }

    state.power.begin_tick();
    if state.rules.power_rf_converter {
        pull_rf_for_converters(host, level, state);
    }
    let mut events = Vec::new();
    state.power.step_rf_converters(&state.rules, &mut events);
    state.power.step_transformers(&state.rules, &mut events);
    state.power.step_battery_buffers(&state.rules, &mut events);

    for ev in events {
        apply_event(host, level, state, ev);
    }
    super::battery::spawn_scattered(host, level, state);
    super::battery::tick_player_batteries(host, level, state, time);

    if time % SHOCK_INTERVAL == 0 && state.rules.power_shock_damage {
        let live_wires = state.power.energized_bare_wires(&state.rules);
        if !live_wires.is_empty() {
            apply_shocks(host, &live_wires);
        }
    }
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
        let Some(at) = p.entity().position(&*host) else { continue };
        let dx = at[0] - (pos[0] as f64 + 0.5);
        let dy = at[1] - (pos[1] as f64 + 0.5);
        let dz = at[2] - (pos[2] as f64 + 0.5);
        if dx * dx + dy * dy + dz * dz <= WARN_RANGE_SQ {
            let _ = p.tell(host, msg.clone());
        }
    }
}

fn apply_shocks(host: &mut dyn ServerHost, live_wires: &[(Pos, u32)]) {
    for p in host.players().server_players() {
        let Some(at) = p.entity().position(&*host) else { continue };
        let feet = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let below = [feet[0], feet[1] - 1, feet[2]];
        if let Some(&(_, v)) = live_wires.iter().find(|&&(wpos, _)| wpos == feet || wpos == below) {
            let dmg = power::shock_damage(v);
            if dmg > 0.0 {
                let _ = p.entity().hurt(host, "minecraft:lightning_bolt", dmg, None, None);
            }
        }
    }
}
