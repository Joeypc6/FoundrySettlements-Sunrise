//! PWR1 unit tests: voltage tiers, GT5U cable specs, packet routing with per-block loss,
//! amperage overload cable burn, overvoltage machine/cable destruction, transformers (1A<->4A),
//! chunk-load network recomputation (never ticking unloaded chunks), shock damage, multimeter,
//! and save/load round-trip.

use super::power::{
    ALL_CABLE_IDS, ALL_TRANSFORMER_IDS, BURNT_CABLE_BLOCK, BurnReason, CableMaterial, CableSpec,
    CableThickness, Face, MachineNode, MeterReading, Packet, PowerEvent, PowerGrid, PowerNode,
    TransformerMode, TransformerPair, TransformerState, VoltageTier, chunk_of, shock_damage,
};
use super::rules::Rules;
use super::world_file::WorldFile;

#[test]
fn voltage_tiers_match_gt5u_and_step_between_ulv_and_hv() {
    assert_eq!(VoltageTier::Ulv.voltage(), 8);
    assert_eq!(VoltageTier::Lv.voltage(), 32);
    assert_eq!(VoltageTier::Mv.voltage(), 128);
    assert_eq!(VoltageTier::Hv.voltage(), 512);

    assert_eq!(VoltageTier::Ulv.step_down(), None);
    assert_eq!(VoltageTier::Ulv.step_up(), Some(VoltageTier::Lv));
    assert_eq!(VoltageTier::Lv.step_up(), Some(VoltageTier::Mv));
    assert_eq!(VoltageTier::Mv.step_up(), Some(VoltageTier::Hv));
    assert_eq!(VoltageTier::Hv.step_up(), None);
    assert_eq!(VoltageTier::Hv.step_down(), Some(VoltageTier::Mv));

    assert_eq!(VoltageTier::for_voltage(8), Some(VoltageTier::Ulv));
    assert_eq!(VoltageTier::for_voltage(32), Some(VoltageTier::Lv));
    assert_eq!(VoltageTier::for_voltage(128), Some(VoltageTier::Mv));
    assert_eq!(VoltageTier::for_voltage(512), Some(VoltageTier::Hv));
    assert_eq!(VoltageTier::for_voltage(513), None);
}

#[test]
fn cable_specs_match_gt5u_tin_copper_gold_and_round_trip_ids() {
    for id in ALL_CABLE_IDS {
        let spec = CableSpec::from_block_id(id).expect(id);
        assert_eq!(spec.block_id(), id);
    }
    for id in ALL_TRANSFORMER_IDS {
        let pair = TransformerPair::from_block_id(id).expect(id);
        assert_eq!(pair.block_id(), id);
    }

    // Tin: LV (32 V), 1A base, loss 1 insulated / 2 bare.
    let tin1_ins = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    let tin4_bare = CableSpec::new(CableMaterial::Tin, CableThickness::X4, false);
    assert_eq!((tin1_ins.max_voltage(), tin1_ins.max_amps(), tin1_ins.loss_per_block(), tin1_ins.can_shock()), (32, 1, 1, false));
    assert_eq!((tin4_bare.max_voltage(), tin4_bare.max_amps(), tin4_bare.loss_per_block(), tin4_bare.can_shock()), (32, 4, 2, true));

    // Copper: MV (128 V), 1A base, loss 2 insulated / 4 bare.
    let cu2_ins = CableSpec::new(CableMaterial::Copper, CableThickness::X2, true);
    assert_eq!((cu2_ins.max_voltage(), cu2_ins.max_amps(), cu2_ins.loss_per_block(), cu2_ins.can_shock()), (128, 2, 2, false));

    // Gold: HV (512 V), 3A base (1x=3A, 2x=6A, 4x=12A), loss 2 insulated / 4 bare.
    let au1_ins = CableSpec::new(CableMaterial::Gold, CableThickness::X1, true);
    let au4_bare = CableSpec::new(CableMaterial::Gold, CableThickness::X4, false);
    assert_eq!((au1_ins.max_voltage(), au1_ins.max_amps(), au1_ins.loss_per_block(), au1_ins.can_shock()), (512, 3, 2, false));
    assert_eq!((au4_bare.max_voltage(), au4_bare.max_amps(), au4_bare.loss_per_block(), au4_bare.can_shock()), (512, 12, 4, true));
}

#[test]
fn packet_routing_applies_per_block_cable_loss_and_respects_rule() {
    let mut grid = PowerGrid::default();
    let rules = Rules::default();
    grid.on_chunk_load([0, 0]);

    // Source at (0, 64, 0) -> 4x 1x Tin insulated cables at x=1..=4 -> LV machine at (5, 64, 0).
    let tin = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    for x in 1..=4 {
        grid.set_node([x, 64, 0], PowerNode::cable(tin));
    }
    grid.set_node([5, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 2, 1000)));

    let mut events = Vec::new();
    grid.begin_tick();
    let sent = grid.inject_packet([0, 64, 0], Face::East, Packet::new(32, 1), &rules, &mut events);
    assert_eq!(sent, 1);
    assert!(events.is_empty());
    // 32 V - (4 blocks * 1 EU/block) = 28 EU delivered.
    let Some(PowerNode::Machine(m)) = grid.node([5, 64, 0]) else { panic!("machine missing") };
    assert_eq!(m.stored_eu, 28);

    // With `power_cable_loss = false`, full 32 EU is delivered.
    let mut no_loss = Rules::default();
    no_loss.power_cable_loss = false;
    grid.begin_tick();
    let sent2 = grid.inject_packet([0, 64, 0], Face::East, Packet::new(32, 1), &no_loss, &mut events);
    assert_eq!(sent2, 1);
    let Some(PowerNode::Machine(m)) = grid.node([5, 64, 0]) else { panic!("machine missing") };
    assert_eq!(m.stored_eu, 28 + 32);
}

#[test]
fn amperage_overload_burns_weakest_cable_into_burnt_cable() {
    let mut grid = PowerGrid::default();
    let rules = Rules::default();
    grid.on_chunk_load([0, 0]);

    // 4x Tin (4A) -> 1x Tin (1A bottleneck at x=2) -> 4x Tin (4A) -> LV machine (4A max).
    let tin4 = CableSpec::new(CableMaterial::Tin, CableThickness::X4, true);
    let tin1 = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    grid.set_node([1, 64, 0], PowerNode::cable(tin4));
    grid.set_node([2, 64, 0], PowerNode::cable(tin1));
    grid.set_node([3, 64, 0], PowerNode::cable(tin4));
    grid.set_node([4, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 4, 1000)));

    let mut events = Vec::new();
    grid.begin_tick();
    // Send 2 A: first amp succeeds, second amp overloads the 1x Tin bottleneck at (2, 64, 0).
    let sent = grid.inject_packet([0, 64, 0], Face::East, Packet::new(32, 2), &rules, &mut events);
    assert_eq!(sent, 2);
    assert_eq!(events, vec![PowerEvent::CableBurned { pos: [2, 64, 0], reason: BurnReason::OverAmps }]);
    assert_eq!(grid.node([2, 64, 0]), Some(&PowerNode::BurntCable));
    assert!(matches!(grid.node([1, 64, 0]), Some(PowerNode::Cable { .. })));
    assert!(matches!(grid.node([3, 64, 0]), Some(PowerNode::Cable { .. })));
    assert_eq!(PowerNode::from_block(BURNT_CABLE_BLOCK, None), Some(PowerNode::BurntCable));
}

#[test]
fn overvoltage_destroys_machine_and_respects_explosion_rule() {
    let mut grid = PowerGrid::default();
    let mut rules = Rules::default();
    grid.on_chunk_load([0, 0]);

    // Copper cable (MV 128V) feeds an LV machine (32V max).
    let cu = CableSpec::new(CableMaterial::Copper, CableThickness::X1, true);
    grid.set_node([1, 64, 0], PowerNode::cable(cu));
    grid.set_node([2, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 2, 1000)));

    let mut events = Vec::new();
    grid.begin_tick();
    grid.inject_packet([0, 64, 0], Face::East, Packet::new(128, 1), &rules, &mut events);
    // Delivered voltage = 128 - 2 = 126 V > 32 V -> explodes = true!
    assert_eq!(events, vec![PowerEvent::Overvoltage { pos: [2, 64, 0], received_v: 126, max_v: 32, explodes: true }]);
    assert_eq!(grid.node([2, 64, 0]), None, "destroyed machine removed from grid");

    // With `power_overvolt_explodes = false`, machine still burns out with `explodes: false`.
    rules.power_overvolt_explodes = false;
    grid.set_node([2, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 2, 1000)));
    events.clear();
    grid.begin_tick();
    grid.inject_packet([0, 64, 0], Face::East, Packet::new(128, 1), &rules, &mut events);
    assert_eq!(events, vec![PowerEvent::Overvoltage { pos: [2, 64, 0], received_v: 126, max_v: 32, explodes: false }]);

    // Sending MV (128 V) into a Tin cable (32 V max) burns the cable for overvoltage.
    let tin = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    grid.set_node([1, 64, 2], PowerNode::cable(tin));
    grid.set_node([2, 64, 2], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 2, 1000)));
    events.clear();
    grid.begin_tick();
    grid.inject_packet([0, 64, 2], Face::East, Packet::new(128, 1), &rules, &mut events);
    assert_eq!(events, vec![PowerEvent::CableBurned { pos: [1, 64, 2], reason: BurnReason::Overvoltage }]);
    assert_eq!(grid.node([1, 64, 2]), Some(&PowerNode::BurntCable));
}

#[test]
fn transformer_steps_down_1a_to_4a_and_steps_up_4a_to_1a() {
    let mut grid = PowerGrid::default();
    let mut rules = Rules::default();
    rules.power_cable_loss = false;
    grid.on_chunk_load([0, 0]);

    // StepDown LV-MV transformer at (2, 64, 0), HV face = West (towards x=1).
    let tf = TransformerState::new(TransformerPair::LvMv, Face::West);
    grid.set_node([1, 64, 0], PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X1, true)));
    grid.set_node([2, 64, 0], PowerNode::Transformer(tf));
    grid.set_node([3, 64, 0], PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    grid.set_node([4, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 4, 1000)));

    let mut events = Vec::new();
    grid.begin_tick();
    // Feed 1A of MV (128 V) into HV face (West).
    let sent = grid.inject_packet([0, 64, 0], Face::East, Packet::new(128, 1), &rules, &mut events);
    assert_eq!(sent, 1);
    assert!(events.is_empty());
    // Step transformer: should emit 4A of LV (32 V each = 128 EU) out East into the LV machine.
    grid.step_transformers(&rules, &mut events);
    assert!(events.is_empty());
    let Some(PowerNode::Machine(m)) = grid.node([4, 64, 0]) else { panic!("machine missing") };
    assert_eq!(m.stored_eu, 128);
    assert_eq!(m.last_voltage, 32);
    assert_eq!(m.last_amps, 4);

    // Toggle to StepUp: 4A LV (32 V) in from East -> 1A MV (128 V) out West into MV machine.
    assert_eq!(grid.toggle_transformer([2, 64, 0]), Some(TransformerMode::StepUp));
    grid.set_node([0, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Mv, 1, 1000)));
    grid.remove_node([4, 64, 0]);

    grid.begin_tick();
    let sent_up = grid.inject_packet([4, 64, 0], Face::West, Packet::new(32, 4), &rules, &mut events);
    assert_eq!(sent_up, 4);
    grid.step_transformers(&rules, &mut events);
    assert!(events.is_empty());
    let Some(PowerNode::Machine(mv_sink)) = grid.node([0, 64, 0]) else { panic!("mv sink missing") };
    assert_eq!(mv_sink.stored_eu, 128);
    assert_eq!(mv_sink.last_voltage, 128);
    assert_eq!(mv_sink.last_amps, 1);
}

#[test]
fn chunk_load_and_unload_recompute_networks_without_ticking_unloaded_chunks() {
    let mut grid = PowerGrid::default();
    let rules = Rules::default();
    let tin = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);

    // Cable in chunk [0, 0] at x=15, adjacent cable in chunk [1, 0] at x=16, machine at x=17.
    assert_eq!(chunk_of([15, 64, 0]), [0, 0]);
    assert_eq!(chunk_of([16, 64, 0]), [1, 0]);
    grid.set_node([15, 64, 0], PowerNode::cable(tin));
    grid.set_node([16, 64, 0], PowerNode::cable(tin));
    grid.set_node([17, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 1, 1000)));

    // Only chunk [0, 0] is loaded: chunk [1, 0] must NOT be routed into or ticked!
    grid.on_chunk_load([0, 0]);
    let mut events = Vec::new();
    grid.begin_tick();
    assert_eq!(grid.network_count(), 1);
    assert_eq!(grid.networks()[0].cables.len(), 1);
    let sent = grid.inject_packet([14, 64, 0], Face::East, Packet::new(32, 1), &rules, &mut events);
    assert_eq!(sent, 0, "must not route into unloaded chunk");

    // Load chunk [1, 0]: network recomputes to span both chunks and delivers power.
    grid.on_chunk_load([1, 0]);
    grid.begin_tick();
    assert_eq!(grid.network_count(), 1);
    assert_eq!(grid.networks()[0].cables.len(), 2);
    let sent = grid.inject_packet([14, 64, 0], Face::East, Packet::new(32, 1), &rules, &mut events);
    assert_eq!(sent, 1);
    let Some(PowerNode::Machine(m)) = grid.node([17, 64, 0]) else { panic!("machine missing") };
    assert_eq!(m.stored_eu, 30);

    // Unload chunk [1, 0]: network shrinks back to 1 cable and never ticks the unloaded machine.
    grid.on_chunk_unload([1, 0]);
    grid.begin_tick();
    assert_eq!(grid.networks()[0].cables.len(), 1);
    let sent_after = grid.inject_packet([14, 64, 0], Face::East, Packet::new(32, 1), &rules, &mut events);
    assert_eq!(sent_after, 0);
}

#[test]
fn bare_wire_shock_scales_by_voltage_and_multimeter_reads_nodes() {
    assert_eq!(shock_damage(0), 0.0);
    assert!(shock_damage(8) < shock_damage(32));
    assert!(shock_damage(32) < shock_damage(128));
    assert!(shock_damage(128) < shock_damage(512));

    let mut grid = PowerGrid::default();
    let mut rules = Rules::default();
    grid.on_chunk_load([0, 0]);

    let bare_tin = CableSpec::new(CableMaterial::Tin, CableThickness::X1, false);
    let ins_tin = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    grid.set_node([1, 64, 0], PowerNode::cable(bare_tin));
    grid.set_node([2, 64, 0], PowerNode::cable(ins_tin));
    grid.set_node([3, 64, 0], PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 1, 1000)));

    let mut events = Vec::new();
    grid.begin_tick();
    assert_eq!(grid.inject_packet([0, 64, 0], Face::East, Packet::new(32, 1), &rules, &mut events), 1);

    // Bare wire shocks, insulated cable does not.
    assert_eq!(grid.shock_at([1, 64, 0], &rules), 2.0);
    assert_eq!(grid.shock_at([2, 64, 0], &rules), 0.0);

    // Disabling `power_shock_damage` suppresses shock.
    rules.power_shock_damage = false;
    assert_eq!(grid.shock_at([1, 64, 0], &rules), 0.0);

    // Multimeter reads cable voltage, amps, and network size.
    assert_eq!(
        grid.read_meter([1, 64, 0]),
        Some(MeterReading::Cable { spec: bare_tin, last_voltage: 32, last_amps: 1, network_size: 2 })
    );
}

#[test]
fn power_grid_survives_world_file_save_and_reload() {
    let mut file = WorldFile::default();
    file.power.set_node([10, 64, -5], PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X2, true)));
    let mut tf = TransformerState::new(TransformerPair::MvHv, Face::South);
    tf.mode = TransformerMode::StepUp;
    tf.stored_eu = 256;
    file.power.set_node([11, 64, -5], PowerNode::Transformer(tf.clone()));

    let encoded = file.encode();
    let decoded: WorldFile = serde_json::from_str(&encoded).expect("world.json decodes");
    assert_eq!(decoded.power.node_count(), 2);
    assert_eq!(
        decoded.power.node([10, 64, -5]),
        Some(&PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X2, true)))
    );
    assert_eq!(decoded.power.node([11, 64, -5]), Some(&PowerNode::Transformer(tf)));

    // Legacy world.json without a `power` field still loads cleanly with an empty grid.
    let legacy: WorldFile = serde_json::from_str(r#"{"version":1}"#).expect("legacy world.json decodes");
    assert!(legacy.power.is_empty());
}
