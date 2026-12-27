use super::build_menu::{self, LockReason};
use super::camp::Camp;
use super::hall::{self, Txt};
use super::jade_view::converter_line;
use super::placement::block_blueprint;
use super::research_effects::RF_CONVERTER_RESEARCH;
use super::power_machines::{ConsumerKind, ConsumerState, GeneratorKind, GeneratorState};
use super::battery::{BatteryBufferState, BatteryItem, BufferSize};
use super::power::{
    CableMaterial, CableSpec, CableThickness, Face, MachineNode, MeterReading, Packet, PowerEvent, PowerGrid, PowerNode, TransformerMode,
    TransformerPair, TransformerState, VoltageTier, chunk_of,
};
use super::rf_converter::{
    self, BUFFER_CAPACITY_EU, MAX_WEAR_TICKS, RF_CONVERTER_BLOCK, RfConverterState, clamp_efficiency,
};
use super::rules::Rules;

fn loaded_grid(positions: &[[i32; 3]]) -> PowerGrid {
    let mut g = PowerGrid::default();
    for &p in positions {
        g.on_chunk_load(chunk_of(p));
    }
    g
}

#[test]
fn sixteen_rf_gives_exactly_three_eu_at_75_percent() {
    let mut c = RfConverterState::new(Face::East);
    assert_eq!(c.accept_rf(16, 75), 3);
    assert_eq!(c.stored_eu, 3);
    assert_eq!(c.scaled_eu_rem, 0);
    assert_eq!(c.last_rf_in, 16);

    assert_eq!(c.accept_rf(32, 75), 6);
    assert_eq!(c.stored_eu, 9);
    assert_eq!(c.scaled_eu_rem, 0);
}

#[test]
fn fractional_rf_is_buffered_and_never_rounded_up() {
    let mut c = RfConverterState::new(Face::East);
    let mut total_eu = 0u32;
    for i in 1..=16u32 {
        let gained = c.accept_rf(1, 75);
        total_eu += gained;
        let expected_floor = (i * 75) / 400;
        assert_eq!(total_eu, expected_floor, "after {i} RF at 75%");
    }
    assert_eq!(total_eu, 3);
    assert_eq!(c.scaled_eu_rem, 0);

    // Small pulses broken and replaced never yield free EU.
    for small in 1..=5u32 {
        let mut fresh = RfConverterState::new(Face::North);
        assert_eq!(fresh.accept_rf(small, 75), 0);
        assert_eq!(fresh.stored_eu, 0);
    }

    // Even at maximum 90% efficiency, small inputs never round up.
    let mut c90 = RfConverterState::new(Face::North);
    for i in 1..=40u32 {
        c90.accept_rf(1, 90);
        assert_eq!(c90.stored_eu, (i * 90) / 400);
    }
}

#[test]
fn output_is_capped_at_one_amp_of_lv() {
    let conv_pos = [0, 64, 0];
    let cable_pos = [1, 64, 0];
    let sink_pos = [2, 64, 0];
    let mut grid = loaded_grid(&[conv_pos, cable_pos, sink_pos]);
    let mut conv = RfConverterState::new(Face::East);
    conv.stored_eu = BUFFER_CAPACITY_EU;
    grid.set_node(conv_pos, PowerNode::RfConverter(conv));
    grid.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    grid.set_node(sink_pos, PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 4, 256)));

    let mut rules = Rules::default();
    rules.power_cable_loss = false;
    let mut events = Vec::new();
    grid.begin_tick();
    grid.step_rf_converters(&rules, &mut events);

    assert!(events.is_empty());
    let Some(PowerNode::Machine(m)) = grid.node(sink_pos) else { panic!("missing sink") };
    assert_eq!(m.stored_eu, 32);
    assert_eq!(m.last_amps, 1);
    let Some(PowerNode::RfConverter(c)) = grid.node(conv_pos) else { panic!("missing converter") };
    assert_eq!(c.stored_eu, BUFFER_CAPACITY_EU - 32);
    assert_eq!(c.last_eu_out, 32);
}

#[test]
fn efficiency_rule_is_clamped_to_at_most_90_percent() {
    let mut rules = Rules::default();
    assert_eq!(rules.power_rf_efficiency_percent, 75);
    assert!(rules.set("power_rf_efficiency_percent", "100").is_err());
    assert!(rules.set("power_rf_efficiency_percent", "91").is_err());
    assert!(rules.set("power_rf_efficiency_percent", "9").is_err());
    assert!(rules.set("power_rf_efficiency_percent", "90").is_ok());
    assert_eq!(rules.power_rf_efficiency_percent, 90);
    assert!(rules.set("power_rf_efficiency_percent", "10").is_ok());
    assert_eq!(rules.power_rf_efficiency_percent, 10);

    assert_eq!(clamp_efficiency(100), 90);
    assert_eq!(clamp_efficiency(250), 90);
    assert_eq!(clamp_efficiency(0), 10);

    // Core math enforces the 90% ceiling even if a save file is hand-edited above 90.
    let mut c = RfConverterState::new(Face::North);
    assert_eq!(c.accept_rf(40, 100), 9);
}

#[test]
fn no_path_converts_eu_back_to_rf() {
    let src_pos = [2, 64, 0];
    let cable_pos = [1, 64, 0];
    let conv_pos = [0, 64, 0];
    let mut grid = loaded_grid(&[src_pos, cable_pos, conv_pos]);
    grid.set_node(conv_pos, PowerNode::RfConverter(RfConverterState::new(Face::East)));
    grid.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)));

    let rules = Rules::default();
    let mut events = Vec::new();
    grid.begin_tick();
    let sent_lv = grid.inject_packet(src_pos, Face::West, Packet::new(VoltageTier::Lv.voltage(), 1), &rules, &mut events);
    let sent_ulv = grid.inject_packet(src_pos, Face::West, Packet::new(VoltageTier::Ulv.voltage(), 1), &rules, &mut events);

    assert_eq!(sent_lv, 0);
    assert_eq!(sent_ulv, 0);
    assert!(events.is_empty());
    let Some(PowerNode::RfConverter(c)) = grid.node(conv_pos) else { panic!("converter should remain") };
    assert_eq!(c.stored_eu, 0);
    assert_eq!(c.scaled_eu_rem, 0);
}

#[test]
fn higher_tier_voltage_into_output_explodes_converter() {
    let src_pos = [2, 64, 0];
    let cable_pos = [1, 64, 0];
    let conv_pos = [0, 64, 0];
    let mut grid = loaded_grid(&[src_pos, cable_pos, conv_pos]);
    grid.set_node(conv_pos, PowerNode::RfConverter(RfConverterState::new(Face::East)));
    grid.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X1, true)));

    let mut rules = Rules::default();
    rules.power_cable_loss = false;
    let mut events = Vec::new();
    grid.begin_tick();
    let sent = grid.inject_packet(src_pos, Face::West, Packet::new(VoltageTier::Mv.voltage(), 1), &rules, &mut events);

    assert_eq!(sent, 1);
    assert!(grid.node(conv_pos).is_none());
    assert_eq!(
        events,
        vec![PowerEvent::Overvoltage {
            pos: conv_pos,
            received_v: VoltageTier::Mv.voltage(),
            max_v: VoltageTier::Lv.voltage(),
            explodes: true,
        }]
    );
}

#[test]
fn buffer_and_remainder_are_lost_when_block_is_broken() {
    let pos = [4, 64, 4];
    let mut grid = loaded_grid(&[pos]);
    let mut conv = RfConverterState::new(Face::South);
    conv.accept_rf(21, 75);
    assert_eq!(conv.stored_eu, 3);
    assert_eq!(conv.scaled_eu_rem, 375);
    grid.set_node(pos, PowerNode::RfConverter(conv));

    assert!(grid.remove_node(pos).is_some());
    let fresh = PowerNode::from_block(RF_CONVERTER_BLOCK, Some("south")).expect("from_block");
    grid.set_node(pos, fresh);

    let Some(PowerNode::RfConverter(c)) = grid.node(pos) else { panic!("missing converter") };
    assert_eq!(c.stored_eu, 0);
    assert_eq!(c.scaled_eu_rem, 0);
}

#[test]
fn wear_and_config_rules_control_converter_operation() {
    let conv_pos = [0, 64, 0];
    let sink_pos = [1, 64, 0];
    let mut grid = loaded_grid(&[conv_pos, sink_pos]);
    let mut conv = RfConverterState::new(Face::East);
    conv.stored_eu = 64;
    conv.wear = MAX_WEAR_TICKS;
    grid.set_node(conv_pos, PowerNode::RfConverter(conv));
    grid.set_node(sink_pos, PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 1, 128)));

    let mut rules = Rules::default();
    let mut events = Vec::new();
    grid.begin_tick();
    assert_eq!(
        match grid.node(conv_pos) {
            Some(PowerNode::RfConverter(c)) => c.want_rf(&rules),
            _ => 999,
        },
        0
    );
    grid.step_rf_converters(&rules, &mut events);
    let Some(PowerNode::Machine(m)) = grid.node(sink_pos) else { panic!("missing sink") };
    assert_eq!(m.stored_eu, 0);

    // Disabling power_rf_wear lets a worn converter run again.
    rules.power_rf_wear = false;
    grid.step_rf_converters(&rules, &mut events);
    let Some(PowerNode::Machine(m)) = grid.node(sink_pos) else { panic!("missing sink") };
    assert_eq!(m.stored_eu, 32);

    // Repairing restores operation even with power_rf_wear enabled.
    rules.power_rf_wear = true;
    if let Some(PowerNode::RfConverter(c)) = grid.node_mut(conv_pos) {
        c.repair();
        assert!(!c.is_worn_out());
    }
    // Turning off power_rf_converter halts existing converters.
    rules.power_rf_converter = false;
    grid.step_rf_converters(&rules, &mut events);
    let Some(PowerNode::Machine(m)) = grid.node(sink_pos) else { panic!("missing sink") };
    assert_eq!(m.stored_eu, 32);
}

#[test]
fn multimeter_reads_converter_and_grid_round_trips_json() {
    let pos = [3, 64, -2];
    let mut grid = loaded_grid(&[pos]);
    let mut conv = RfConverterState::new(Face::West);
    conv.accept_rf(rf_converter::max_rf_per_tick(75), 75);
    grid.set_node(pos, PowerNode::RfConverter(conv));

    let reading = grid.read_meter(pos);
    assert!(matches!(reading, Some(MeterReading::RfConverter { last_rf_in: 171, stored_eu: 32, .. })));

    let json = serde_json::to_string(&grid).expect("serialize");
    let reloaded: PowerGrid = serde_json::from_str(&json).expect("deserialize");
    let Some(PowerNode::RfConverter(c)) = reloaded.node(pos) else { panic!("reloaded converter missing") };
    assert_eq!(c.out_face, Face::West);
    assert_eq!(c.stored_eu, 32);
    assert_eq!(c.scaled_eu_rem, 25);
}

#[test]
fn jade_and_multimeter_read_the_same_line() {
    let pos = [3, 64, 3];
    let mut grid = loaded_grid(&[pos]);
    let mut conv = RfConverterState::new(Face::East);
    conv.accept_rf(16, 75);
    grid.set_node(pos, PowerNode::RfConverter(conv.clone()));

    let mut rules = Rules::default();
    let line = converter_line(&grid, pos, &rules).expect("converter line");
    assert_eq!(line, conv.readout_line(&rules));
    assert_eq!(
        Txt::from(&line).english(),
        "RF->LV Converter (75%% eff, 25%% loss): 16 RF/t in -> 0 EU/t out, buffer 3/64 EU, wear 0%%."
    );
    assert!(converter_line(&grid, [0, 0, 0], &rules).is_none());
    assert_eq!(grid.converter_readouts(&rules), vec![line.clone()]);

    rules.power_rf_converter = false;
    let off = converter_line(&grid, pos, &rules).expect("converter line");
    assert_eq!(off.key, "message.foundry_settlements.power_meter_rf_converter_disabled");
    rules.power_rf_converter = true;
    conv.wear = MAX_WEAR_TICKS;
    assert_eq!(conv.readout_line(&rules).key, "message.foundry_settlements.power_meter_rf_converter_worn");
}

#[test]
fn colonists_need_metallurgy_to_build_a_converter() {
    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    let id = format!("block:{RF_CONVERTER_BLOCK}");
    let plan = block_blueprint(RF_CONVERTER_BLOCK, RF_CONVERTER_BLOCK);
    assert_eq!(plan.parts[0].facing, Some(2));
    let entry = build_menu::find_entry(&camp, &id, |_| false).expect("converter entry");
    assert!(matches!(entry.locked, Some(LockReason::Research(_))));
    let refused = camp.add_order(plan.clone(), [4, 64, 0], 0, None).expect_err("locked");
    assert_eq!(refused.key, "error.foundry_settlements.needs_research");
    assert!(camp.orders.is_empty());

    camp.research.grant(RF_CONVERTER_RESEARCH);
    let entry = build_menu::find_entry(&camp, &id, |_| false).expect("converter entry");
    assert_eq!(entry.locked, None);
    assert!(camp.add_order(plan, [4, 64, 0], 0, None).is_ok());
}

#[test]
fn power_summary_lists_converter_supply_as_external() {
    let conv_pos = [0, 64, 0];
    let sink_pos = [1, 64, 0];
    let mut grid = loaded_grid(&[conv_pos, sink_pos]);
    let mut conv = RfConverterState::new(Face::East);
    conv.accept_rf(rf_converter::max_rf_per_tick(75), 75);
    grid.set_node(conv_pos, PowerNode::RfConverter(conv));
    grid.set_node(sink_pos, PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 1, 128)));

    let rules = Rules::default();
    grid.step_rf_converters(&rules, &mut Vec::new());
    let summary = grid.colony_summary([0, 64, 0], 16, &rules);
    assert_eq!((summary.external_rf_in, summary.external_eu), (171, 32));
    assert_eq!(summary.generation_eu, 32);

    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    camp.rt.power = summary;
    let line = hall::external_readout(&hall::power_view(&camp)).expect("external line");
    assert_eq!(line.english(), "External (RF converters): 171 RF/t in, 32 EU/t");
    camp.rt.power = Default::default();
    assert!(hall::external_readout(&hall::power_view(&camp)).is_none());
}

#[test]
fn worn_converter_is_listed_for_the_electrician_until_serviced() {
    let pos = [2, 64, 0];
    let mut grid = loaded_grid(&[pos]);
    let mut conv = RfConverterState::new(Face::East);
    conv.wear = MAX_WEAR_TICKS;
    grid.set_node(pos, PowerNode::RfConverter(conv));

    let mut rules = Rules::default();
    assert_eq!(grid.worn_converters([0, 64, 0], 16, &rules), vec![pos]);
    assert!(grid.worn_converters([100, 64, 0], 16, &rules).is_empty());
    rules.power_rf_wear = false;
    assert!(grid.worn_converters([0, 64, 0], 16, &rules).is_empty());
    rules.power_rf_wear = true;

    let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
    camp.sync_power_with_rules(&grid, &rules);
    assert_eq!(camp.rt.worn_converters, vec![pos]);

    grid.service_converter(pos).expect("service");
    camp.sync_power_with_rules(&grid, &rules);
    assert!(camp.rt.worn_converters.is_empty());
    assert!(grid.service_converter([9, 64, 9]).is_err());
}

#[test]
fn a_converter_below_a_packet_a_tick_does_not_brown_the_grid_out_between_packets() {
    let conv = [0, 64, 0];
    let cables = [[1, 64, 0], [2, 64, 0]];
    let freezer = [3, 64, 0];
    let lamp = [2, 64, 1];
    let mut grid = loaded_grid(&[conv, cables[0], cables[1], freezer, lamp]);
    grid.set_node(conv, PowerNode::RfConverter(RfConverterState::new(Face::East)));
    let tin = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    for p in cables {
        grid.set_node(p, PowerNode::cable(tin));
    }
    grid.set_node(freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    grid.set_node(lamp, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricLight)));

    // 70 RF/t is 13 EU/t, more than the 10 the two draw, but a packet only leaves every third tick.
    let rules = Rules::default();
    for tick in 0..300 {
        grid.begin_tick();
        if let Some(PowerNode::RfConverter(c)) = grid.node_mut(conv) {
            let rf = c.want_rf(&rules).min(70);
            c.accept_rf(rf, rules.power_rf_efficiency_percent);
        }
        grid.step_rf_converters(&rules, &mut Vec::new());
        grid.step_consumers(&rules);
        if tick >= 200 {
            for pos in [freezer, lamp] {
                assert!(matches!(grid.node(pos), Some(PowerNode::Consumer(c)) if c.powered), "{pos:?} off at tick {tick}");
            }
        }
    }
}

fn two_converters_and_workshops(workshops: i32) -> (PowerGrid, [Pos3; 2], Vec<Pos3>) {
    let convs = [[0, 64, 0], [0, 64, 1]];
    let cables = [[1, 64, 0], [1, 64, 1]];
    let shops: Vec<Pos3> = [[2, 64, 0], [2, 64, 1], [1, 64, 2]][..workshops as usize].to_vec();
    let all: Vec<Pos3> = convs.iter().chain(&cables).chain(&shops).copied().collect();
    let mut grid = loaded_grid(&all);
    for p in convs {
        grid.set_node(p, PowerNode::RfConverter(RfConverterState::new(Face::East)));
    }
    for p in cables {
        grid.set_node(p, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    }
    for &p in &shops {
        grid.set_node(p, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricWorkshop)));
    }
    (grid, convs, shops)
}

type Pos3 = [i32; 3];

fn feed_tick(grid: &mut PowerGrid, convs: &[Pos3], rf: &[u32], rules: &Rules) {
    grid.begin_tick();
    for (&p, &rf) in convs.iter().zip(rf) {
        if let Some(PowerNode::RfConverter(c)) = grid.node_mut(p) {
            let take = c.want_rf(rules).min(rf);
            c.accept_rf(take, rules.power_rf_efficiency_percent);
        }
    }
    grid.step_rf_converters(rules, &mut Vec::new());
    grid.step_consumers(rules);
}

#[test]
fn converters_taking_turns_do_not_hide_a_brownout() {
    let rules = Rules { power_rf_efficiency_percent: 80, power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(3);
    // 80 RF/t is 16 EU/t each, the second a tick later, so their packets alternate: 32 EU/t for a demand of 36.
    feed_tick(&mut grid, &convs, &[80, 0], &rules);
    let mut shed_ticks = 0;
    for tick in 0..1600 {
        feed_tick(&mut grid, &convs, &[80, 80], &rules);
        if tick >= 100 {
            let shed = shops.iter().filter(|&&p| matches!(grid.node(p), Some(PowerNode::Consumer(c)) if c.shed)).count();
            assert!(shed <= 1, "{shed} shed at tick {tick}");
            shed_ticks += shed;
            let shown = grid.colony_summary([0, 64, 0], 8, &rules).external_eu;
            assert!((30..=32).contains(&shown), "{shown} EU/t shown at tick {tick}");
        }
    }
    // 4 of the 12 EU/t the third workshop needs are missing.
    assert!((300..=900).contains(&shed_ticks), "shed for {shed_ticks} of 1500 ticks");
}

#[test]
fn a_converter_whose_source_stops_soon_feeds_nothing() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(1);
    for _ in 0..100 {
        feed_tick(&mut grid, &convs, &[70, 0], &rules);
    }
    assert!(matches!(grid.node(shops[0]), Some(PowerNode::Consumer(c)) if c.powered && !c.shed));
    for _ in 0..60 {
        feed_tick(&mut grid, &convs, &[0, 0], &rules);
    }
    assert_eq!(grid.colony_summary([0, 64, 0], 8, &rules).external_eu, 0);
    assert!(matches!(grid.node(shops[0]), Some(PowerNode::Consumer(c)) if !c.powered));
}

#[test]
fn a_stronger_source_ends_the_brownout() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(3);
    for _ in 0..200 {
        feed_tick(&mut grid, &convs, &[70, 70], &rules);
    }
    for _ in 0..600 {
        feed_tick(&mut grid, &convs, &[170, 170], &rules);
    }
    for _ in 0..200 {
        feed_tick(&mut grid, &convs, &[170, 170], &rules);
        assert!(shops.iter().all(|&p| matches!(grid.node(p), Some(PowerNode::Consumer(c)) if !c.shed)));
    }
}

#[test]
fn a_source_that_grows_to_just_enough_ends_the_brownout() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(3);
    for _ in 0..400 {
        feed_tick(&mut grid, &convs, &[80, 80], &rules);
    }
    // 96 RF/t is 18 EU/t each, exactly the demand of 36.
    for _ in 0..600 {
        feed_tick(&mut grid, &convs, &[96, 96], &rules);
    }
    for tick in 0..1000 {
        feed_tick(&mut grid, &convs, &[96, 96], &rules);
        assert!(shops.iter().all(|&p| matches!(grid.node(p), Some(PowerNode::Consumer(c)) if !c.shed)), "shed at tick {tick}");
        assert_eq!(grid.colony_summary([0, 64, 0], 8, &rules).external_eu, 36);
    }
}

#[test]
fn a_full_idle_converter_forgets_a_stopped_source() {
    let rules = Rules::default();
    let (mut grid, convs, _) = two_converters_and_workshops(0);
    for _ in 0..200 {
        feed_tick(&mut grid, &convs, &[70, 0], &rules);
    }
    for tick in 0..1000 {
        feed_tick(&mut grid, &convs, &[0, 0], &rules);
        if tick >= 40 {
            assert_eq!(grid.colony_summary([0, 64, 0], 8, &rules).external_eu, 0, "tick {tick}");
        }
    }
    // What is left in the buffer runs a new workshop for a moment only.
    let shop = [1, 64, 2];
    grid.set_node(shop, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricWorkshop)));
    for tick in 0..1000 {
        feed_tick(&mut grid, &convs, &[0, 0], &rules);
        if tick >= 60 {
            assert!(matches!(grid.node(shop), Some(PowerNode::Consumer(c)) if c.shed && !c.powered), "still on at tick {tick}");
        }
    }
}

#[test]
fn a_full_strength_source_after_an_outage_ends_the_brownout() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(1);
    for _ in 0..40 {
        feed_tick(&mut grid, &convs, &[0, 0], &rules);
    }
    for tick in 0..2000 {
        feed_tick(&mut grid, &convs, &[171, 0], &rules);
        if tick >= 200 {
            assert!(matches!(grid.node(shops[0]), Some(PowerNode::Consumer(c)) if c.powered && !c.shed), "off at tick {tick}");
            assert_eq!(grid.colony_summary([0, 64, 0], 8, &rules).external_eu, 32, "tick {tick}");
        }
    }
}

/// Every steady source, load and history: enough power ends the brownout for good, too little is spread over what is on.
#[test]
fn the_brownout_follows_the_source_whatever_came_before() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let eu = |rf: u32| (rf * 75).min(32 * 400);
    let feeds = [[70, 0], [128, 0], [150, 0], [171, 0], [400, 0], [66, 66], [80, 80], [96, 96], [128, 128], [170, 170], [171, 171], [171, 30], [40, 171], [33, 100]];
    let histories: [&[(u32, [u32; 2])]; 6] = [
        &[],
        &[(40, [0, 0])],
        &[(400, [20, 20])],
        &[(400, [171, 171]), (100, [0, 0])],
        &[(400, [171, 171])],
        &[(400, [80, 80]), (7, [0, 0]), (300, [60, 0])],
    ];
    let mut wrong = Vec::new();
    for feed in feeds {
        for (h, history) in histories.iter().enumerate() {
            for load in 1..=3 {
                let (mut grid, convs, shops) = two_converters_and_workshops(load);
                for &(ticks, rf) in *history {
                    for _ in 0..ticks {
                        feed_tick(&mut grid, &convs, &rf, &rules);
                    }
                }
                for _ in 0..1200 {
                    feed_tick(&mut grid, &convs, &feed, &rules);
                }
                let (mut shed, mut least, mut most) = (0, u32::MAX, 0);
                for _ in 0..1200 {
                    feed_tick(&mut grid, &convs, &feed, &rules);
                    shed += shops.iter().filter(|&&p| matches!(grid.node(p), Some(PowerNode::Consumer(c)) if c.shed || !c.powered)).count() as u32;
                    let shown = grid.colony_summary([0, 64, 0], 8, &rules).external_eu;
                    (least, most) = (least.min(shown), most.max(shown));
                }
                let gives = (eu(feed[0]) + eu(feed[1])) / 400;
                let needs = 12 * load as u32;
                // Each missing 12 EU/t is one workshop off; charging and running take turns, so leave some room.
                let missing = needs.saturating_sub(gives) * 100;
                if (missing == 0 && shed > 0) || (missing > 200 && (shed < missing / 2 || shed > missing * 2)) || most > gives + 1 || least + 1 < gives.min(needs) {
                    wrong.push(format!("{feed:?} RF/t after history {h}, {load} workshops: gives {gives}, off for {shed} ticks in 1200, shows {least} to {most}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_source_that_comes_in_pulses_keeps_the_grid_on() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(1);
    // 160 RF every other tick is 15 EU/t for a demand of 12.
    for tick in 0..2000 {
        feed_tick(&mut grid, &convs, &[if tick % 2 == 0 { 160 } else { 0 }, 0], &rules);
        if tick >= 100 {
            assert!(matches!(grid.node(shops[0]), Some(PowerNode::Consumer(c)) if !c.shed), "shed at tick {tick}");
        }
    }
}

#[test]
fn a_source_switched_on_and_off_keeps_the_grid_on() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let mut wrong = Vec::new();
    for gives in [27, 32] {
        for on in [1, 3, 7, 10, 20, 33, 40, 60] {
            for off in [1, 4, 10, 20, 30, 40, 60] {
                // Half EU/t on average: 13.5 or 16 for a demand of 12. A converter takes 171 RF/t at most.
                let rf = (gives * 200 * (on + off) as u32).div_ceil(75 * on as u32);
                if rf > 171 {
                    continue;
                }
                let (mut grid, convs, shops) = two_converters_and_workshops(1);
                let mut dark = 0;
                for tick in 0..6500 {
                    feed_tick(&mut grid, &convs, &[if tick % (on + off) < on { rf } else { 0 }, 0], &rules);
                    dark += u32::from(tick >= 5000 && !matches!(grid.node(shops[0]), Some(PowerNode::Consumer(c)) if c.powered && !c.shed));
                }
                if dark > 0 {
                    wrong.push(format!("{rf} RF/t {on} on {off} off: dark for {dark} of 1500"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_weak_second_source_does_not_shed_a_charged_workshop() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(1);
    // 11.6 and 0.75 EU/t for a demand of 12: the second converter is often full for a whole window.
    for tick in 0..6000 {
        feed_tick(&mut grid, &convs, &[62, 4], &rules);
        if tick >= 2000 {
            assert!(matches!(grid.node(shops[0]), Some(PowerNode::Consumer(c)) if c.powered && !c.shed), "off at tick {tick}");
        }
    }
}

#[test]
fn spare_power_brings_back_the_machine_that_was_shed_and_never_takes_from_the_others() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(2);
    let freezer = shops[0];
    grid.set_node(freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    // 80 RF/t is 15 EU/t: the freezer needs 8, the workshop 12.
    let (mut back, mut off) = (0, 0);
    for tick in 0..6000 {
        feed_tick(&mut grid, &convs, &[80, 0], &rules);
        if tick < 1000 {
            continue;
        }
        assert!(matches!(grid.node(freezer), Some(PowerNode::Consumer(c)) if c.powered && !c.shed), "freezer off at tick {tick}");
        match grid.node(shops[1]) {
            Some(PowerNode::Consumer(c)) if c.powered && !c.shed => back += 1,
            _ => off += 1,
        }
    }
    assert!(back > 1500 && off > 1000, "workshop on for {back}, off for {off} ticks");
}

#[test]
fn spare_power_goes_to_the_most_important_machine_not_the_nearest() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    // 43 to 63 RF/t is 8 to 11.8 EU/t: enough for the freezer, too little for the workshop.
    for (near, far) in [(0, 1), (1, 0)] {
        for rf in [43, 53, 63] {
            let (mut grid, convs, shops) = two_converters_and_workshops(2);
            assert!(matches!(grid.node(shops[near]), Some(PowerNode::Consumer(_))));
            grid.set_node(shops[far], PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
            for _ in 0..100 {
                feed_tick(&mut grid, &convs, &[0, 0], &rules);
            }
            let mut off = 0;
            for tick in 0..7000 {
                feed_tick(&mut grid, &convs, &[rf, 0], &rules);
                off += u32::from(tick >= 1000 && !matches!(grid.node(shops[far]), Some(PowerNode::Consumer(c)) if c.powered && !c.shed));
            }
            assert!(off <= 120, "{rf} RF/t, freezer at {far}: off for {off} of 6000 ticks");
        }
    }
}

#[test]
fn a_pause_of_the_source_does_not_leave_the_freezer_off() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    for freezer in [0, 1] {
        for rf in [72, 80, 84] {
            for pause in [20, 40, 60, 120] {
                let (mut grid, convs, shops) = two_converters_and_workshops(2);
                grid.set_node(shops[freezer], PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
                for tick in 0..1000 + pause {
                    feed_tick(&mut grid, &convs, &[if tick < 1000 { rf } else { 0 }, 0], &rules);
                }
                for tick in 0..4000 {
                    feed_tick(&mut grid, &convs, &[rf, 0], &rules);
                    let on = matches!(grid.node(shops[freezer]), Some(PowerNode::Consumer(c)) if c.powered && !c.shed);
                    assert!(tick < 1000 || on, "{rf} RF/t, pause {pause}, freezer at {freezer}: off at tick {tick}");
                }
            }
        }
    }
}

#[test]
fn a_shed_furnace_stops_and_keeps_its_charge() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = two_converters_and_workshops(1);
    let furnace = shops[0];
    grid.set_node(furnace, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFurnace)));
    // 53 RF/t is 9.9 EU/t: the furnace needs 16 while it smelts.
    let (mut smelted, mut off) = (0, 0);
    for _ in 0..7000 {
        feed_tick(&mut grid, &convs, &[53, 0], &rules);
        let Some(PowerNode::Consumer(c)) = grid.node_mut(furnace) else { panic!("furnace gone") };
        let (shed, before) = (c.shed, c.stored_eu);
        smelted += u32::from(c.advance_smelt(true, 100));
        assert!(!shed || c.stored_eu == before, "a shed furnace spent its charge");
        off += u32::from(shed);
    }
    assert!((30..=45).contains(&smelted) && off > 1500, "smelted {smelted}, off for {off} of 7000 ticks");
}

/// Two converters, a solar panel and the machines, by day or by night. Fails when the panel is gone.
fn mixed_tick(grid: &mut PowerGrid, convs: &[Pos3], rf: u32, day: bool, rules: &Rules) {
    grid.begin_tick();
    if let Some(PowerNode::RfConverter(c)) = grid.node_mut(convs[0]) {
        let take = c.want_rf(rules).min(rf);
        c.accept_rf(take, rules.power_rf_efficiency_percent);
    }
    grid.step_generators(|_| (day, false), rules, &mut Vec::new());
    grid.step_rf_converters(rules, &mut Vec::new());
    grid.step_consumers(rules);
    assert!(matches!(grid.node(PANEL), Some(PowerNode::Generator(_))), "the panel was destroyed");
}

/// On the freezer: beside a cable a converter's packet would destroy it.
const PANEL: Pos3 = [2, 65, 0];

fn solar_grid(second: ConsumerKind) -> (PowerGrid, [Pos3; 2], Vec<Pos3>) {
    let (mut grid, convs, shops) = two_converters_and_workshops(2);
    grid.set_node(shops[0], PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    grid.set_node(shops[1], PowerNode::Consumer(ConsumerState::new(second)));
    grid.set_node(PANEL, PowerNode::Generator(GeneratorState::new(GeneratorKind::SolarPanelUlv, Face::Down)));
    (grid, convs, shops)
}

fn runs(grid: &PowerGrid, pos: Pos3) -> bool {
    matches!(grid.node(pos), Some(PowerNode::Consumer(c)) if c.powered && !c.shed)
}

#[test]
fn a_solar_panel_beside_an_idle_converter_runs_the_freezer_again_in_the_morning() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (mut grid, convs, shops) = solar_grid(ConsumerKind::ElectricLight);
    for tick in 0..400 {
        mixed_tick(&mut grid, &convs, 0, tick < 200, &rules);
    }
    assert!(!runs(&grid, shops[0]), "the night did not drain the freezer");
    for tick in 0..1000 {
        mixed_tick(&mut grid, &convs, 0, true, &rules);
        assert!(tick < 500 || runs(&grid, shops[0]), "freezer off at tick {tick}");
    }
}

#[test]
fn a_returning_source_is_used_beside_a_solar_panel() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    for (second, pause) in [ConsumerKind::ElectricWorkshop, ConsumerKind::ElectricLight].into_iter().flat_map(|k| [20, 40, 100, 400].map(|p| (k, p))) {
        let (mut grid, convs, shops) = solar_grid(second);
        for tick in 0..1000 + pause {
            mixed_tick(&mut grid, &convs, if tick < 1000 { 171 } else { 0 }, true, &rules);
        }
        for tick in 0..2000 {
            mixed_tick(&mut grid, &convs, 171, true, &rules);
            assert!(tick < 1000 || shops.iter().all(|&p| runs(&grid, p)), "{second:?}, pause {pause}: a machine is off at tick {tick}");
        }
    }
}

#[test]
fn a_machine_no_packet_gets_to_does_not_keep_the_others_off() {
    // Behind another machine, and past so much bare cable that the whole packet is lost.
    let behind: (Vec<Pos3>, Pos3, Pos3) = (vec![[1, 64, 0]], [2, 64, 0], [3, 64, 0]);
    let far: (Vec<Pos3>, Pos3, Pos3) = ((1..=17).map(|x| [x, 64, 0]).collect(), [1, 64, 1], [18, 64, 0]);
    for (cables, near, cut_off) in [behind, far] {
        let conv = [0, 64, 0];
        let mut all = cables.clone();
        all.extend([conv, near, cut_off]);
        let mut grid = loaded_grid(&all);
        grid.set_node(conv, PowerNode::RfConverter(RfConverterState::new(Face::East)));
        for &p in &cables {
            grid.set_node(p, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, false)));
        }
        grid.set_node(near, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricWorkshop)));
        grid.set_node(cut_off, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
        let rules = Rules::default();
        for _ in 0..100 {
            feed_tick(&mut grid, &[conv], &[0], &rules);
        }
        // 100 RF/t is under the 20 EU/t both would draw, and plenty for the one that can be fed.
        let mut off = 0;
        for tick in 0..2000 {
            feed_tick(&mut grid, &[conv], &[100], &rules);
            off += u32::from(tick >= 500 && !matches!(grid.node(near), Some(PowerNode::Consumer(c)) if c.powered && !c.shed));
        }
        assert_eq!(off, 0, "{} cables: the machine in reach was off", cables.len());
    }
}

/// A converter facing east into a tin cable at x 1, `relay` at x 2, a cable at x 3 and then the machines.
fn behind_a_relay(relay: PowerNode, after: CableMaterial, machines: &[(Pos3, ConsumerKind)]) -> PowerGrid {
    let mut all = vec![[0, 64, 0], [1, 64, 0], [2, 64, 0], [3, 64, 0]];
    all.extend(machines.iter().map(|&(p, _)| p));
    let mut grid = loaded_grid(&all);
    grid.set_node([0, 64, 0], PowerNode::RfConverter(RfConverterState::new(Face::East)));
    grid.set_node([1, 64, 0], PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)));
    grid.set_node([2, 64, 0], relay);
    grid.set_node([3, 64, 0], PowerNode::cable(CableSpec::new(after, CableThickness::X4, true)));
    for &(p, kind) in machines {
        grid.set_node(p, PowerNode::Consumer(ConsumerState::new(kind)));
    }
    grid
}

fn transformer(pair: TransformerPair, mode: TransformerMode, hv_face: Face) -> PowerNode {
    let mut state = TransformerState::new(pair, hv_face);
    state.mode = mode;
    PowerNode::Transformer(state)
}

#[test]
fn a_converters_packets_pass_the_relays_that_take_them() {
    use TransformerMode::{StepDown, StepUp};
    let buffer = |tier: VoltageTier, out: Face, battery: bool| {
        let mut state = BatteryBufferState::new(tier, BufferSize::S1, out);
        state.slots[0] = battery.then(|| BatteryItem::new_empty(tier));
        PowerNode::BatteryBuffer(state)
    };
    let light = [4, 64, 0];
    let cases = [
        ("step down", transformer(TransformerPair::LvMv, StepDown, Face::West), CableMaterial::Tin, true),
        ("wrong face", transformer(TransformerPair::LvMv, StepDown, Face::East), CableMaterial::Tin, false),
        ("128 V into tin", transformer(TransformerPair::MvHv, StepDown, Face::West), CableMaterial::Tin, false),
        ("128 V into copper", transformer(TransformerPair::MvHv, StepDown, Face::West), CableMaterial::Copper, true),
        ("step up", transformer(TransformerPair::LvMv, StepUp, Face::East), CableMaterial::Copper, true),
        ("32 V into an 8 V face", transformer(TransformerPair::UlvLv, StepUp, Face::East), CableMaterial::Tin, false),
        ("buffer", buffer(VoltageTier::Lv, Face::East, true), CableMaterial::Tin, true),
        ("buffer without a battery", buffer(VoltageTier::Lv, Face::East, false), CableMaterial::Tin, false),
        ("MV buffer", buffer(VoltageTier::Mv, Face::East, true), CableMaterial::Copper, false),
    ];
    for (name, relay, after, reached) in cases {
        let grid = behind_a_relay(relay, after, &[(light, ConsumerKind::ElectricLight)]);
        assert_eq!(grid.rf_search([0, 64, 0], &Rules::default()).consumers.contains(&light), reached, "{name}");
    }
}

#[test]
fn a_shortage_behind_a_transformer_keeps_the_more_important_machine_running() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let conv = [0, 64, 0];
    let (shop, freezer) = ([3, 64, 1], [5, 64, 0]);
    let step_down = transformer(TransformerPair::LvMv, TransformerMode::StepDown, Face::West);
    // The workshop is the nearer one behind the transformer, so only shedding feeds the freezer.
    let mut grid = behind_a_relay(step_down, CableMaterial::Tin, &[(shop, ConsumerKind::ElectricWorkshop), (freezer, ConsumerKind::ElectricFreezer)]);
    grid.set_node([4, 64, 0], PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    // Enough for the freezer's 8 EU/t, not for the workshop's 12 beside it.
    let (mut freezer_off, mut shop_on) = (0, 0);
    for tick in 0..8000 {
        feed_tick(&mut grid, &[conv], &[70], &rules);
        grid.step_transformers(&rules, &mut Vec::new());
        if tick >= 3000 {
            let runs = |p| matches!(grid.node(p), Some(PowerNode::Consumer(c)) if c.powered && !c.shed);
            freezer_off += u32::from(!runs(freezer));
            shop_on += u32::from(runs(shop));
        }
    }
    assert_eq!(freezer_off, 0);
    assert!(shop_on > 0, "the workshop never ran again");
}

#[test]
fn a_spare_packet_never_burns_a_thin_cable_behind_the_transformer() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let conv = [0, 64, 0];
    let (shop, freezer) = ([3, 64, 1], [5, 64, 0]);
    let step_down = transformer(TransformerPair::LvMv, TransformerMode::StepDown, Face::West);
    let mut grid = behind_a_relay(step_down, CableMaterial::Tin, &[(shop, ConsumerKind::ElectricWorkshop), (freezer, ConsumerKind::ElectricFreezer)]);
    for x in [3, 4] {
        grid.set_node([x, 64, 0], PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)));
    }
    let (mut events, mut spared) = (Vec::new(), 0);
    let fed = |grid: &PowerGrid, p| matches!(grid.node(p), Some(PowerNode::Consumer(c)) if c.shed && c.stored_eu > 0);
    for _ in 0..8000 {
        feed_tick(&mut grid, &[conv], &[70], &rules);
        grid.step_transformers(&rules, &mut events);
        spared += u32::from(fed(&grid, shop) || fed(&grid, freezer));
        assert!(!events.iter().any(|e| matches!(e, PowerEvent::CableBurned { .. })), "a cable burned");
    }
    assert!(spared > 0, "no spare packet went out");
}

#[test]
fn a_full_transformer_spares_a_packet_only_when_its_converter_has_nowhere_for_one() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let (conv, relay, shop, freezer) = ([0, 64, 0], [2, 64, 0], [3, 64, 1], [1, 64, 2]);
    let step_down = transformer(TransformerPair::LvMv, TransformerMode::StepDown, Face::West);
    let mut grid = behind_a_relay(step_down, CableMaterial::Tin, &[(shop, ConsumerKind::ElectricWorkshop), (freezer, ConsumerKind::ElectricFreezer)]);
    grid.set_node([1, 64, 1], PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    // A shortage, so the converter's reach is known.
    for _ in 0..50 {
        feed_tick(&mut grid, &[conv], &[20], &rules);
    }
    // The transformer full, the workshop shed and empty; the converter holds a packet or two.
    let spared = |grid: &mut PowerGrid, freezer_full: bool| {
        grid.begin_tick();
        let Some(PowerNode::Transformer(t)) = grid.node_mut(relay) else { panic!("no transformer") };
        t.stored_eu = t.capacity_eu();
        let Some(PowerNode::Consumer(c)) = grid.node_mut(shop) else { panic!("no workshop") };
        (c.shed, c.stored_eu) = (true, 0);
        let Some(PowerNode::Consumer(c)) = grid.node_mut(freezer) else { panic!("no freezer") };
        (c.shed, c.stored_eu) = (false, if freezer_full { c.capacity_eu() } else { 0 });
        let Some(PowerNode::RfConverter(c)) = grid.node_mut(conv) else { panic!("no converter") };
        c.stored_eu = BUFFER_CAPACITY_EU;
        grid.step_rf_converters(&rules, &mut Vec::new());
        grid.step_transformers(&rules, &mut Vec::new());
        matches!(grid.node(shop), Some(PowerNode::Consumer(c)) if c.stored_eu > 0)
    };
    assert!(!spared(&mut grid, false), "the freezer before the transformer waits");
    assert!(spared(&mut grid, true), "nobody else wants it");
}

#[test]
fn the_reach_is_searched_only_in_a_shortage_and_again_when_the_grid_changes() {
    let rules = Rules { power_cable_loss: false, ..Rules::default() };
    let conv = [0, 64, 0];
    let relay = [2, 64, 0];
    let step_down = transformer(TransformerPair::LvMv, TransformerMode::StepDown, Face::West);
    let mut grid = behind_a_relay(step_down, CableMaterial::Tin, &[([4, 64, 0], ConsumerKind::ElectricWorkshop), ([3, 64, 1], ConsumerKind::ElectricFreezer)]);
    let run = |grid: &mut PowerGrid, rf: u32, ticks: u32| {
        for _ in 0..ticks {
            feed_tick(grid, &[conv], &[rf], &rules);
            grid.step_transformers(&rules, &mut Vec::new());
        }
        grid.rf_searches
    };
    let cable = |grid: &mut PowerGrid, y| grid.set_node([3, y, 0], PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    let warm = run(&mut grid, 1000, 100);
    cable(&mut grid, 65);
    assert_eq!(run(&mut grid, 1000, 100), warm, "searched with power to spare");
    let short = run(&mut grid, 20, 100);
    assert_eq!(short, warm + 1, "one search when the shortage starts");
    assert_eq!(run(&mut grid, 20, 100), short, "searched again with nothing changed");
    // Turned to step up it would push its charge at 128 V into the tin: it is not stepped until turned back.
    grid.toggle_transformer(relay);
    for _ in 0..10 {
        feed_tick(&mut grid, &[conv], &[20], &rules);
    }
    assert_eq!(grid.rf_searches, short + 1, "a toggled transformer");
    grid.toggle_transformer(relay);
    assert_eq!(run(&mut grid, 20, 10), short + 2, "turned back");
    cable(&mut grid, 66);
    assert_eq!(run(&mut grid, 20, 10), short + 3, "a new cable");
}
