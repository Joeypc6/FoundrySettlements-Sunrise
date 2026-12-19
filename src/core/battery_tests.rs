use super::battery::*;
use super::power::{
    CableMaterial, CableSpec, CableThickness, Face, MachineNode, MeterReading, Packet, PowerEvent, PowerGrid, PowerNode,
    VoltageTier, chunk_of,
};
use super::rules::Rules;
use super::power_machines::{ConsumerKind, ConsumerState};
use super::world_file::WorldFile;

fn loaded_grid(positions: &[[i32; 3]]) -> PowerGrid {
    let mut g = PowerGrid::default();
    for &p in positions {
        g.on_chunk_load(chunk_of(p));
    }
    g
}

#[test]
fn battery_tiers_capacities_and_ids_match_gt5u() {
    let r = Rules::default();
    assert_eq!(BatterySpec::for_tier(VoltageTier::Ulv).effective_capacity_eu(r.battery_capacity_percent), 1_000);
    assert!(!BatterySpec::for_tier(VoltageTier::Ulv).rechargeable);
    assert_eq!(BatterySpec::for_tier(VoltageTier::Lv).effective_capacity_eu(r.battery_capacity_percent), 100_000);
    assert!(BatterySpec::for_tier(VoltageTier::Lv).rechargeable);
    assert_eq!(BatterySpec::for_tier(VoltageTier::Mv).effective_capacity_eu(r.battery_capacity_percent), 400_000);
    assert_eq!(BatterySpec::for_tier(VoltageTier::Hv).effective_capacity_eu(r.battery_capacity_percent), 1_600_000);

    // Capacity scaling rule (25..=300)
    assert_eq!(BatterySpec::for_tier(VoltageTier::Lv).effective_capacity_eu(50), 50_000);
    assert_eq!(BatterySpec::for_tier(VoltageTier::Lv).effective_capacity_eu(200), 200_000);

    for id in ALL_BATTERY_IDS {
        let spec = BatterySpec::from_item_id(id).expect("known battery id");
        assert_eq!(spec.item_id(), id);
    }
    for id in ALL_BUFFER_IDS {
        let spec = BatteryBufferSpec::from_block_id(id).expect("known buffer id");
        assert_eq!(spec.block_id(), id);
    }
}

#[test]
fn battery_charges_and_discharges_at_own_tier_only_and_single_use_refuses_recharge() {
    let r = Rules::default();

    // Single-use ULV primitive battery can discharge at ULV, never recharge.
    let mut ulv = BatteryItem::new_full(VoltageTier::Ulv, &r);
    assert_eq!(ulv.discharge(8, 32), Ok(32));
    assert_eq!(ulv.stored_eu, 968);
    assert_eq!(ulv.charge(8, 32, &r), Ok(0));
    assert_eq!(ulv.stored_eu, 968);
    assert!(ulv.charge(32, 32, &r).is_err());

    // LV rechargeable battery charges/discharges at LV only; under-tier ignored, over-tier errors.
    let mut lv = BatteryItem::new_empty(VoltageTier::Lv);
    assert_eq!(lv.charge(8, 8, &r), Ok(0));
    assert_eq!(lv.charge(32, 32, &r), Ok(32));
    assert_eq!(lv.stored_eu, 32);
    assert!(lv.charge(128, 128, &r).is_err());
    assert_eq!(lv.discharge(8, 8), Ok(0));
    assert_eq!(lv.discharge(32, 20), Ok(20));
    assert_eq!(lv.stored_eu, 12);
    assert!(lv.discharge(128, 12).is_err());

    // Capacity cap respected.
    let mut almost_full = BatteryItem::with_charge(VoltageTier::Lv, 99_990, &r);
    assert_eq!(almost_full.charge(32, 32, &r), Ok(10));
    assert_eq!(almost_full.stored_eu, 100_000);
}

#[test]
fn battery_self_discharge_drains_outside_buffer_and_respects_rule() {
    let mut r = Rules::default();
    let mut lv = BatteryItem::new_full(VoltageTier::Lv, &r);
    lv.last_tick = 1_000;

    // 1 Minecraft day (24,000 ticks) loses 2% of 100,000 = 2,000 EU.
    let lost = lv.apply_self_discharge(1_000 + SELF_DISCHARGE_TICKS_PER_DAY, &r);
    assert_eq!(lost, 2_000);
    assert_eq!(lv.stored_eu, 98_000);

    // Turning rule off stops self-discharge.
    r.battery_self_discharge = false;
    let lost_off = lv.apply_self_discharge(1_000 + 3 * SELF_DISCHARGE_TICKS_PER_DAY, &r);
    assert_eq!(lost_off, 0);
    assert_eq!(lv.stored_eu, 98_000);

    // Inside a buffer, last_tick is cleared so no external self-discharge accrues.
    r.battery_self_discharge = true;
    let mut buf = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::East);
    assert_eq!(buf.insert_battery(lv, &r), InsertResult::Inserted { slot: 0 });
    assert_eq!(buf.slots[0].unwrap().last_tick, 0);
}

#[test]
fn battery_buffer_enforces_one_amp_per_slot_in_and_out_through_pwr1_grid() {
    let mut r = Rules::default();
    r.power_cable_loss = false;

    // Layout: source (-1,0,0) -> buffer (0,0,0) [out=East] -> tin 4x cable (1,0,0) -> consumer (2,0,0)
    let src = [-1, 0, 0];
    let buf_pos = [0, 0, 0];
    let cab = [1, 0, 0];
    let sink = [2, 0, 0];
    let mut grid = loaded_grid(&[src, buf_pos, cab, sink]);

    let mut buf = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::East);
    assert_eq!(buf.insert_battery(BatteryItem::new_empty(VoltageTier::Lv), &r), InsertResult::Inserted { slot: 0 });
    assert_eq!(buf.insert_battery(BatteryItem::new_empty(VoltageTier::Lv), &r), InsertResult::Inserted { slot: 1 });
    grid.set_node(buf_pos, PowerNode::BatteryBuffer(buf));
    grid.set_node(cab, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    grid.set_node(sink, PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 4, 10_000)));

    // Charge: 4 A sent from West, but only 2 batteries inside -> accepts 2 A (64 EU).
    grid.begin_tick();
    let mut events = Vec::new();
    let accepted = grid.inject_packet(src, Face::East, Packet::new(32, 4), &r, &mut events);
    assert_eq!(accepted, 2);
    assert!(events.is_empty());
    let Some(PowerNode::BatteryBuffer(b)) = grid.node(buf_pos) else { panic!("buffer missing") };
    assert_eq!(b.total_stored_eu(), 64);

    // Discharge: next tick, 2 charged batteries emit 2 A (64 EU) out East into the consumer.
    grid.begin_tick();
    grid.step_battery_buffers(&r, &mut events);
    assert!(events.is_empty());
    let Some(PowerNode::BatteryBuffer(b)) = grid.node(buf_pos) else { panic!("buffer missing") };
    assert_eq!(b.total_stored_eu(), 0);
    let Some(PowerNode::Machine(m)) = grid.node(sink) else { panic!("sink missing") };
    assert_eq!(m.stored_eu, 64);
}

#[test]
fn battery_buffer_rejects_wrong_tier_and_overvolt_destroys_and_scatters_empty_batteries() {
    let r = Rules::default();
    let src = [-1, 0, 0];
    let buf_pos = [0, 0, 0];
    let mut grid = loaded_grid(&[src, buf_pos]);

    let mut buf = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::East);
    assert_eq!(
        buf.insert_battery(BatteryItem::new_full(VoltageTier::Mv, &r), &r),
        InsertResult::WrongTier { battery_tier: VoltageTier::Mv, buffer_tier: VoltageTier::Lv }
    );
    assert_eq!(buf.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, 50_000, &r), &r), InsertResult::Inserted { slot: 0 });
    grid.set_node(buf_pos, PowerNode::BatteryBuffer(buf));

    // Inject MV (128 V) into LV buffer -> explodes and scatters battery with 0 EU.
    grid.begin_tick();
    let mut events = Vec::new();
    grid.inject_packet(src, Face::East, Packet::new(128, 1), &r, &mut events);
    assert!(grid.node(buf_pos).is_none());
    assert_eq!(
        events,
        vec![PowerEvent::Overvoltage { pos: buf_pos, received_v: 128, max_v: 32, explodes: true }]
    );
    let scattered = grid.take_scattered_batteries();
    assert_eq!(scattered.len(), 1);
    assert_eq!(scattered[0].0, buf_pos);
    assert_eq!(scattered[0].1.len(), 1);
    assert_eq!(scattered[0].1[0].stored_eu, 0);
}

#[test]
fn battery_buffer_break_preserves_charge_and_comparator_tracks_fill_level() {
    let r = Rules::default();
    let mut buf = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::North);
    assert_eq!(buf.comparator_signal(&r), 0);

    buf.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, 50_000, &r), &r);
    buf.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, 50_000, &r), &r);
    // 100,000 / 200,000 = 50% -> comparator 8
    assert_eq!(buf.comparator_signal(&r), 8);
    assert_eq!(buf.time_left_ticks(32), Some(3125));

    // Breaking keeps exact charge and stamps extraction tick.
    let drops = buf.drop_on_break(12_345);
    assert_eq!(drops.len(), 2);
    assert_eq!(drops[0].stored_eu, 50_000);
    assert_eq!(drops[0].last_tick, 12_345);
    assert_eq!(buf.battery_count(), 0);
}

#[test]
fn battery_buffer_survives_world_file_save_and_reload() {
    let r = Rules::default();
    let pos = [10, 64, -5];
    let mut grid = loaded_grid(&[pos]);
    let mut buf = BatteryBufferState::new(VoltageTier::Mv, BufferSize::S9, Face::South);
    buf.insert_battery(BatteryItem::with_charge(VoltageTier::Mv, 250_000, &r), &r);
    grid.set_node(pos, PowerNode::BatteryBuffer(buf));

    let mut wf = WorldFile::default();
    wf.version = super::world_file::VERSION;
    wf.power = grid;
    let encoded = wf.encode();
    let mut decoded: WorldFile = serde_json::from_str(&encoded).expect("world file decodes");
    decoded.power.on_chunk_load(chunk_of(pos));

    let reading = decoded.power.read_meter_with_rules(pos, &r).expect("buffer meter reading");
    assert_eq!(
        reading,
        MeterReading::BatteryBuffer {
            tier: VoltageTier::Mv,
            batteries: 1,
            slots: 9,
            stored_eu: 250_000,
            capacity_eu: 400_000,
            comparator: 9,
            last_voltage: 0,
            last_amps: 0,
        }
    );
    assert_eq!(decoded.power.buffer_summary(&r), (250_000, 400_000));
}

#[test]
fn battery_damage_bar_tooltip_and_portable_draw_work() {
    let r = Rules::default();
    let full = BatteryItem::new_full(VoltageTier::Lv, &r);
    let half = BatteryItem::with_charge(VoltageTier::Lv, 50_000, &r);
    let empty = BatteryItem::new_empty(VoltageTier::Lv);
    assert_eq!(full.damage_value(&r), 0);
    assert_eq!(half.damage_value(&r), 500);
    assert_eq!(empty.damage_value(&r), ITEM_BAR_MAX_DAMAGE);

    let lines = half.tooltip_lines(&r);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].0.to_english().contains("50000/100000 EU (LV)"));

    let mut inv = vec![
        BatteryItem::with_charge(VoltageTier::Ulv, 500, &r),
        BatteryItem::with_charge(VoltageTier::Lv, 40, &r),
        BatteryItem::with_charge(VoltageTier::Lv, 100, &r),
    ];
    let drawn = draw_from_batteries(&mut inv, VoltageTier::Lv, 75);
    assert_eq!(drawn, 75);
    assert_eq!(inv[0].stored_eu, 500);
    assert_eq!(inv[1].stored_eu, 0);
    assert_eq!(inv[2].stored_eu, 65);
}

#[test]
fn buffer_signals_list_only_buffers_with_their_fill_level_and_load_state() {
    let r = Rules::default();
    let (empty, partial, full, cable) = ([0, 64, 0], [1, 64, 0], [2, 64, 0], [3, 64, 0]);
    let unloaded = [160, 64, 0];
    let mut g = loaded_grid(&[empty]);
    let buffer = |eu: u64| {
        let mut b = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::North);
        b.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, eu, &r), &r);
        PowerNode::BatteryBuffer(b)
    };
    g.set_node(empty, buffer(0));
    g.set_node(partial, buffer(50_000));
    g.set_node(full, buffer(100_000));
    g.set_node(unloaded, buffer(100_000));
    g.set_node(cable, PowerNode::BurntCable);
    assert_eq!(g.buffer_signals(&r), vec![(empty, 0, true), (partial, 8, true), (full, 15, true), (unloaded, 15, false)]);
}

#[test]
fn uneven_slots_each_transfer_at_most_once_per_direction_per_tick() {
    let r = Rules::default();
    let mut b = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::East);
    b.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, 100, &r), &r);
    b.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, 1_000, &r), &r);
    assert_eq!(b.accept_packet(32, &r), Ok(32));
    assert_eq!(b.accept_packet(32, &r), Ok(32));
    assert_eq!(b.accept_packet(32, &r), Ok(0));
    assert_eq!(b.slots[0].unwrap().stored_eu, 132);
    assert_eq!(b.slots[1].unwrap().stored_eu, 1_032);
    assert_eq!(b.drain_one_packet(), Some(32));
    assert_eq!(b.drain_one_packet(), Some(32));
    assert_eq!(b.drain_one_packet(), None);
    assert_eq!(b.slots[0].unwrap().stored_eu, 100);
    assert_eq!(b.slots[1].unwrap().stored_eu, 1_000);
    b.reset_tick();
    assert_eq!(b.max_amps_in(&r), 2);
    assert_eq!(b.max_amps_out(), 2);
}

#[test]
fn buffer_overvoltage_is_detected_without_chargeable_slots() {
    let r = Rules::default();
    for tier in [VoltageTier::Lv, VoltageTier::Ulv] {
        for populated in [false, true] {
            let src = [-2, 0, 0];
            let cable = [-1, 0, 0];
            let pos = [0, 0, 0];
            let mut grid = loaded_grid(&[src, cable, pos]);
            let mut b = BatteryBufferState::new(tier, BufferSize::S1, Face::East);
            if populated { b.insert_battery(BatteryItem::new_full(tier, &r), &r); }
            grid.set_node(pos, PowerNode::BatteryBuffer(b));
            grid.set_node(cable, PowerNode::cable(CableSpec::new(CableMaterial::Gold, CableThickness::X4, true)));
            grid.begin_tick();
            let mut events = Vec::new();
            grid.inject_packet(src, Face::East, Packet::new(128, 1), &r, &mut events);
            assert!(events.iter().any(|e| matches!(e, PowerEvent::Overvoltage { pos: p, .. } if *p == pos)));
        }
    }
}

#[test]
fn buffer_accepts_nominal_tier_after_cable_loss_but_rejects_lower_tier() {
    let r = Rules::default();
    let src = [-2, 0, 0];
    let cable = [-1, 0, 0];
    let pos = [0, 0, 0];
    let mut grid = loaded_grid(&[src, cable, pos]);
    let mut b = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::East);
    b.insert_battery(BatteryItem::new_empty(VoltageTier::Lv), &r);
    grid.set_node(pos, PowerNode::BatteryBuffer(b));
    grid.set_node(cable, PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X1, true)));
    grid.begin_tick();
    let mut events = Vec::new();
    assert_eq!(grid.inject_packet(src, Face::East, Packet::new(8, 1), &r, &mut events), 0);
    assert_eq!(grid.inject_packet(src, Face::East, Packet::new(32, 1), &r, &mut events), 1);
    let Some(PowerNode::BatteryBuffer(b)) = grid.node(pos) else { panic!("buffer missing") };
    assert_eq!(b.total_stored_eu(), 32 - u64::from(CableSpec::new(CableMaterial::Copper, CableThickness::X1, true).loss_per_block()));
}

#[test]
fn saved_buffer_powers_freezer_after_source_is_gone() {
    let r = Rules::default();
    let pos = [0, 0, 0];
    let freezer = [1, 0, 0];
    let mut grid = loaded_grid(&[pos, freezer]);
    let mut b = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::East);
    b.insert_battery(BatteryItem::with_charge(VoltageTier::Lv, 320, &r), &r);
    grid.set_node(pos, PowerNode::BatteryBuffer(b));
    grid.set_node(freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    let mut wf = WorldFile::default();
    wf.version = super::world_file::VERSION;
    wf.power = grid;
    let mut loaded: WorldFile = serde_json::from_str(&wf.encode()).unwrap();
    loaded.power.on_chunk_load(chunk_of(pos));
    loaded.power.begin_tick();
    loaded.power.step_battery_buffers(&r, &mut Vec::new());
    loaded.power.step_consumers(&r);
    assert!(loaded.power.powered_consumers(ConsumerKind::ElectricFreezer).contains(&freezer));
    let Some(PowerNode::BatteryBuffer(b)) = loaded.power.node(pos) else { panic!("buffer missing") };
    assert_eq!(b.total_stored_eu(), 288);
}

#[test]
fn battery_haul_reserves_real_charge_and_recovers_after_reload() {
    let rules = Rules::default();
    let source = [0, 64, 0];
    let target = [8, 64, 0];
    let freezer = Face::East.step(target);
    let mut grid = loaded_grid(&[source, target, freezer]);
    let mut supply = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::East);
    let charged = BatteryItem::with_charge(VoltageTier::Lv, 2048, &rules);
    supply.slots[0] = Some(charged);
    let mut dock = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::East);
    let depleted = BatteryItem::new_empty(VoltageTier::Lv);
    dock.slots[0] = Some(depleted);
    grid.set_node(source, PowerNode::BatteryBuffer(supply));
    grid.set_node(target, PowerNode::BatteryBuffer(dock));
    grid.set_node(freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));

    let options = grid.battery_swap_candidates(source, 16);
    assert_eq!(options.len(), 1);
    let swap = options[0];
    let courier = u128::MAX - 7;
    assert!(grid.battery_swap(courier, &swap).is_err());
    grid.battery_swap_pickup(courier, &swap).unwrap();
    assert!(matches!(grid.node(source), Some(PowerNode::BatteryBuffer(b)) if b.slots == [None]));
    assert!(grid.battery_swap_pickup(courier - 1, &swap).is_err());
    assert!(grid.battery_swap_candidates(source, 16).is_empty());
    assert!(grid.battery_swap(courier - 1, &swap).is_err());

    let saved = serde_json::to_string(&grid).unwrap();
    let mut restored: PowerGrid = serde_json::from_str(&saved).unwrap();
    let mut dirty = false;
    assert!(restored.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert!(!dirty);
    restored.on_chunk_load(chunk_of(source));
    assert!(restored.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert!(dirty);
    assert!(matches!(restored.node(source), Some(PowerNode::BatteryBuffer(b)) if b.slots == [Some(charged)]));
    assert!(restored.recover_battery_swaps(&[], &mut dirty).is_empty());

    grid.battery_swap(courier, &swap).unwrap();
    assert!(matches!(grid.node(target), Some(PowerNode::BatteryBuffer(b)) if b.slots == [Some(charged)]));
    assert!(matches!(grid.node(source), Some(PowerNode::BatteryBuffer(b)) if b.slots == [None]));
    assert!(grid.has_battery_shipments());
    assert!(grid.battery_swap(courier, &swap).is_err());
    assert!(grid.battery_swap_return(courier - 1, &swap).is_err());
    grid.battery_swap_return(courier, &swap).unwrap();
    assert!(matches!(grid.node(source), Some(PowerNode::BatteryBuffer(b)) if b.slots == [Some(depleted)]));
    assert!(!grid.has_battery_shipments());
}

#[test]
fn rf_from_another_mod_charges_a_buffer_at_one_amp_of_lv_and_never_flows_back() {
    use super::rf_converter::RfConverterState;
    let mut rules = Rules::default();
    rules.power_cable_loss = false;
    let (converter, buffer_pos) = ([0, 64, 0], [1, 64, 0]);
    let mut grid = loaded_grid(&[converter, buffer_pos]);
    let mut conv = RfConverterState::new(Face::East);
    assert_eq!(conv.accept_rf(342, rules.power_rf_efficiency_percent), 64);
    grid.set_node(converter, PowerNode::RfConverter(conv));
    let mut buffer = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::East);
    for _ in 0..4 {
        buffer.insert_battery(BatteryItem::new_empty(VoltageTier::Lv), &rules);
    }
    grid.set_node(buffer_pos, PowerNode::BatteryBuffer(buffer));

    let mut events = Vec::new();
    for expected in [32, 64] {
        grid.begin_tick();
        grid.step_rf_converters(&rules, &mut events);
        let Some(PowerNode::BatteryBuffer(b)) = grid.node(buffer_pos) else { panic!("buffer missing") };
        assert_eq!(b.total_stored_eu(), expected, "one amp of LV per tick, however many slots are free");
    }
    assert!(events.is_empty());
    let Some(PowerNode::RfConverter(c)) = grid.node(converter) else { panic!("converter missing") };
    assert_eq!(c.stored_eu, 0);

    grid.begin_tick();
    grid.step_battery_buffers(&rules, &mut events);
    let Some(PowerNode::RfConverter(c)) = grid.node(converter) else { panic!("converter missing") };
    assert_eq!(c.stored_eu, 0, "no path turns EU back into RF");
    let Some(PowerNode::BatteryBuffer(b)) = grid.node(buffer_pos) else { panic!("buffer missing") };
    assert_eq!(b.total_stored_eu(), 64, "an unaccepted packet leaves the batteries untouched");
}

struct Haul {
    grid: PowerGrid,
    source: [i32; 3],
    target: [i32; 3],
    charged: BatteryItem,
    depleted: BatteryItem,
    swap: super::jobs::BatterySwap,
    courier: u128,
}

fn haul_fixture() -> Haul {
    let rules = Rules::default();
    let (source, target) = ([0, 64, 0], [8, 64, 0]);
    let freezer = Face::East.step(target);
    let mut grid = loaded_grid(&[source, target, freezer]);
    let charged = BatteryItem::with_charge(VoltageTier::Lv, 2048, &rules);
    let depleted = BatteryItem::new_empty(VoltageTier::Lv);
    let mut supply = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::East);
    supply.slots[0] = Some(charged);
    let mut dock = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S1, Face::East);
    dock.slots[0] = Some(depleted);
    grid.set_node(source, PowerNode::BatteryBuffer(supply));
    grid.set_node(target, PowerNode::BatteryBuffer(dock));
    grid.set_node(freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    let swap = grid.battery_swap_candidates(source, 16)[0];
    Haul { grid, source, target, charged, depleted, swap, courier: 0xC0FFEE }
}

fn slots_of(grid: &PowerGrid, pos: [i32; 3]) -> Vec<Option<BatteryItem>> {
    let Some(PowerNode::BatteryBuffer(b)) = grid.node(pos) else { panic!("buffer missing at {pos:?}") };
    b.slots.clone()
}

fn reload(grid: &PowerGrid, positions: &[[i32; 3]]) -> PowerGrid {
    let mut restored: PowerGrid = serde_json::from_str(&serde_json::to_string(grid).unwrap()).unwrap();
    for &pos in positions {
        restored.on_chunk_load(chunk_of(pos));
    }
    restored
}

#[test]
fn a_completed_haul_swaps_the_charge_into_the_dock_and_returns_the_spent_battery() {
    let mut h = haul_fixture();
    h.grid.battery_swap_pickup(h.courier, &h.swap).unwrap();
    assert_eq!(slots_of(&h.grid, h.source), [None]);
    h.grid.battery_swap(h.courier, &h.swap).unwrap();
    assert_eq!(slots_of(&h.grid, h.target), [Some(h.charged)]);
    h.grid.battery_swap_return(h.courier, &h.swap).unwrap();
    assert_eq!(slots_of(&h.grid, h.source), [Some(h.depleted)]);
    assert!(!h.grid.has_battery_shipments());
    let total: u64 = [h.source, h.target].into_iter().flat_map(|p| slots_of(&h.grid, p)).flatten().map(|b| b.stored_eu).sum();
    assert_eq!(total, h.charged.stored_eu, "the haul neither creates nor loses charge");
}

#[test]
fn cancelling_the_outbound_leg_puts_the_charged_battery_back_in_its_source_slot() {
    let mut h = haul_fixture();
    h.grid.battery_swap_pickup(h.courier, &h.swap).unwrap();
    let mut dirty = false;
    let active = [(h.courier, h.swap)];
    assert!(h.grid.recover_battery_swaps(&active, &mut dirty).is_empty());
    assert!(!dirty && h.grid.has_battery_shipments(), "a live job keeps its cargo");
    assert!(h.grid.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert!(dirty && !h.grid.has_battery_shipments());
    assert_eq!(slots_of(&h.grid, h.source), [Some(h.charged)]);
    assert_eq!(slots_of(&h.grid, h.target), [Some(h.depleted)]);
}

#[test]
fn cancelling_after_the_swap_returns_the_spent_battery_and_keeps_the_dock_charged() {
    let mut h = haul_fixture();
    h.grid.battery_swap_pickup(h.courier, &h.swap).unwrap();
    h.grid.battery_swap(h.courier, &h.swap).unwrap();
    let mut dirty = false;
    assert!(h.grid.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert_eq!(slots_of(&h.grid, h.source), [Some(h.depleted)]);
    assert_eq!(slots_of(&h.grid, h.target), [Some(h.charged)]);
    assert!(!h.grid.has_battery_shipments());
}

#[test]
fn reload_during_the_outbound_leg_resumes_or_recovers_the_cargo_exactly_once() {
    let mut h = haul_fixture();
    h.grid.battery_swap_pickup(h.courier, &h.swap).unwrap();
    let positions = [h.source, h.target];

    let mut resumed = reload(&h.grid, &positions);
    let mut dirty = false;
    assert!(resumed.recover_battery_swaps(&[(h.courier, h.swap)], &mut dirty).is_empty());
    assert!(!dirty && resumed.has_battery_shipments());
    resumed.battery_swap(h.courier, &h.swap).unwrap();
    resumed.battery_swap_return(h.courier, &h.swap).unwrap();
    assert_eq!(slots_of(&resumed, h.source), [Some(h.depleted)]);
    assert_eq!(slots_of(&resumed, h.target), [Some(h.charged)]);

    let mut lost = reload(&h.grid, &positions);
    assert!(lost.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert_eq!(slots_of(&lost, h.source), [Some(h.charged)]);
    assert!(lost.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert_eq!(slots_of(&lost, h.source), [Some(h.charged)], "a second pass cannot duplicate the battery");
}

#[test]
fn reload_during_the_return_leg_returns_the_spent_battery_and_keeps_the_dock_charged() {
    let mut h = haul_fixture();
    h.grid.battery_swap_pickup(h.courier, &h.swap).unwrap();
    h.grid.battery_swap(h.courier, &h.swap).unwrap();
    let positions = [h.source, h.target];

    let mut resumed = reload(&h.grid, &positions);
    let mut dirty = false;
    assert!(resumed.recover_battery_swaps(&[(h.courier, h.swap)], &mut dirty).is_empty());
    resumed.battery_swap_return(h.courier, &h.swap).unwrap();
    assert_eq!(slots_of(&resumed, h.source), [Some(h.depleted)]);

    let mut lost = reload(&h.grid, &positions);
    assert!(lost.recover_battery_swaps(&[], &mut dirty).is_empty());
    assert_eq!(slots_of(&lost, h.source), [Some(h.depleted)]);
    assert_eq!(slots_of(&lost, h.target), [Some(h.charged)]);
    assert!(!lost.has_battery_shipments());
}

#[test]
fn a_lost_source_slot_drops_the_cargo_only_until_the_drop_is_confirmed() {
    let mut h = haul_fixture();
    h.grid.battery_swap_pickup(h.courier, &h.swap).unwrap();
    h.grid.remove_node(h.source);
    let mut dirty = false;
    let drops = h.grid.recover_battery_swaps(&[], &mut dirty);
    assert_eq!(drops, vec![(h.courier, h.source, h.charged)]);
    assert!(h.grid.has_battery_shipments(), "the cargo stays in escrow until the drop spawned");
    assert_eq!(h.grid.recover_battery_swaps(&[], &mut dirty).len(), 1, "a failed spawn is retried");
    h.grid.confirm_battery_recovery_drop(h.courier);
    assert!(!h.grid.has_battery_shipments());
    assert!(h.grid.recover_battery_swaps(&[], &mut dirty).is_empty());
}

#[test]
fn every_battery_buffer_is_in_the_pickaxe_mineable_tag() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/minecraft/tags/block/mineable/pickaxe.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    let tag: serde_json::Value = serde_json::from_str(&text).expect("valid tag json");
    let values: Vec<&str> = tag["values"].as_array().expect("values array").iter().filter_map(|v| v.as_str()).collect();
    for id in ALL_BUFFER_IDS {
        assert!(values.contains(&id), "missing from mineable/pickaxe: {id}");
    }
}

#[test]
fn generator_buffer_freezer_chain_wastes_no_packets_and_runs_the_freezer_until_the_buffer_is_drained() {
    use super::power_machines::{GeneratorKind, GeneratorState};
    let rules = Rules::default();
    let (gen_pos, buf_pos, freezer) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
    let mut grid = loaded_grid(&[gen_pos, buf_pos, freezer]);
    let mut generator = GeneratorState::new(GeneratorKind::CombustionLv, Face::East);
    generator.fuel_eu = 6_688;
    grid.set_node(gen_pos, PowerNode::Generator(generator));
    let mut buffer = BatteryBufferState::new(VoltageTier::Lv, BufferSize::S4, Face::East);
    for _ in 0..4 {
        buffer.insert_battery(BatteryItem::new_empty(VoltageTier::Lv), &rules);
    }
    grid.set_node(buf_pos, PowerNode::BatteryBuffer(buffer));
    grid.set_node(freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));

    let mut events = Vec::new();
    let mut tick = |grid: &mut PowerGrid| {
        grid.begin_tick();
        grid.step_generators(|_| (true, false), &rules, &mut events);
        grid.step_battery_buffers(&rules, &mut events);
        grid.step_consumers(&rules);
    };
    let buffer_eu = |grid: &PowerGrid| match grid.node(buf_pos) {
        Some(PowerNode::BatteryBuffer(b)) => b.total_stored_eu(),
        _ => panic!("buffer missing"),
    };
    let freezer_state = |grid: &PowerGrid| match grid.node(freezer) {
        Some(PowerNode::Consumer(c)) => (c.stored_eu, c.powered),
        _ => panic!("freezer missing"),
    };

    for _ in 0..205 {
        tick(&mut grid);
    }
    assert!(buffer_eu(&grid) >= 3_000, "the buffer keeps the generator surplus instead of losing partial packets: {}", buffer_eu(&grid));
    let (freezer_eu, _) = freezer_state(&grid);
    assert!(freezer_eu <= 640, "the freezer never overfills: {freezer_eu}");

    grid.remove_node(gen_pos);
    let mut powered_ticks = 0;
    for _ in 0..30 {
        tick(&mut grid);
        powered_ticks += u32::from(freezer_state(&grid).1);
    }
    assert_eq!(powered_ticks, 30, "the buffer keeps the freezer running after the generator is gone");

    for _ in 0..2_000 {
        tick(&mut grid);
    }
    assert!(!freezer_state(&grid).1, "the freezer stops once the buffer is drained");
    assert!(buffer_eu(&grid) < 32);
}
