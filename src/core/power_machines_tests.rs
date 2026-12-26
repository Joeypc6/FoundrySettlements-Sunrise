use super::camp::Camp;
use super::power::{
    BURNT_CABLE_BLOCK, CableMaterial, CableSpec, CableThickness, Face, MeterLine, Packet, PowerEvent, PowerGrid, PowerNode, TransformerPair,
    TransformerState, VoltageTier, chunk_of,
};
use super::power_machines::*;
use super::rules::Rules;
use super::{BlockView, ColonistId, Counts, Pos, Reason, Vec3, Work, World};

struct EmptyWorld;

impl World for EmptyWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { None }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, _: Pos) -> BlockView { BlockView::Air }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn container(&self, _: Pos) -> Option<Counts> { None }
    fn take(&mut self, _: ColonistId, _: Pos, _: super::Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _: ColonistId, _: Pos, _: super::Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
}

fn load_line(grid: &mut PowerGrid, positions: &[[i32; 3]]) {
    for &p in positions {
        grid.on_chunk_load(chunk_of(p));
    }
}

#[test]
fn steam_turbine_lv_matches_gt5u_and_needs_steam() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let gen_pos = [0, 64, 0];
    let cable_pos = [1, 64, 0];
    let light_pos = [2, 64, 0];

    grid.set_node(gen_pos, PowerNode::Generator(GeneratorState::new(GeneratorKind::SteamTurbineLv, Face::East)));
    grid.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)));
    grid.set_node(light_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricLight)));
    load_line(&mut grid, &[gen_pos, cable_pos, light_pos]);

    // No free power: produces nothing without steam.
    let mut events = Vec::new();
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    assert!(events.is_empty());
    let Some(PowerNode::Consumer(c)) = grid.node(light_pos) else { panic!("missing light") };
    assert_eq!(c.stored_eu, 0);

    // Feed GT5u steam tank (capacity 24,000 mB, 7 mB -> 3 EU at LV).
    let Some(PowerNode::Generator(g)) = grid.node_mut(gen_pos) else { panic!("missing turbine") };
    assert_eq!(g.add_steam(30_000), STEAM_TANK_CAPACITY_MB);
    assert_eq!(g.steam_mb, STEAM_TANK_CAPACITY_MB);

    grid.begin_tick();
    grid.step_generators(|_| (false, false), &rules, &mut events);
    assert!(events.is_empty());
    let Some(PowerNode::Consumer(c)) = grid.node(light_pos) else { panic!("missing light") };
    // 32 V packet minus 1 EU/m tin cable loss = 31 EU delivered.
    assert_eq!(c.stored_eu, 31);
}

#[test]
fn combustion_generators_burn_fuel_at_gt5u_lv_and_mv_efficiencies() {
    let mut lv = GeneratorState::new(GeneratorKind::CombustionLv, Face::North);
    let mut mv = GeneratorState::new(GeneratorKind::CombustionMv, Face::North);

    assert_eq!(lv.produce_tick(true, false), 0);
    assert_eq!(mv.produce_tick(true, false), 0);

    let (lv_eu, lv_ret) = lv.add_fuel_item("minecraft:coal").expect("coal accepted");
    assert_eq!(lv_eu, 16_000 * COMBUSTION_LV_EFFICIENCY as u64 / 100);
    assert_eq!(lv_ret, None);

    let (mv_eu, mv_ret) = mv.add_fuel_item("minecraft:coal").expect("coal accepted");
    assert_eq!(mv_eu, 16_000 * COMBUSTION_MV_EFFICIENCY as u64 / 100);
    assert_eq!(mv_ret, None);

    let (_, bucket) = lv.add_fuel_item("minecraft:lava_bucket").expect("lava accepted");
    assert_eq!(bucket, Some("minecraft:bucket"));

    assert_eq!(lv.produce_tick(false, false), VoltageTier::Lv.voltage());
    assert_eq!(mv.produce_tick(false, false), VoltageTier::Mv.voltage());
}

#[test]
fn solar_panel_ulv_is_day_and_weather_dependent() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let solar_pos = [0, 65, 0];
    let light_pos = [0, 64, 0];
    grid.set_node(solar_pos, PowerNode::Generator(GeneratorState::new(GeneratorKind::SolarPanelUlv, Face::Down)));
    grid.set_node(light_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricLight)));
    load_line(&mut grid, &[solar_pos, light_pos]);

    // Night or roofed: 0 EU.
    let mut events = Vec::new();
    grid.begin_tick();
    grid.step_generators(|_| (false, false), &rules, &mut events);
    assert_eq!(match grid.node(light_pos) { Some(PowerNode::Consumer(c)) => c.stored_eu, _ => 999 }, 0);

    // Rainy day: 2 EU/t -> 4 ticks needed to emit one 8 V ULV packet.
    for _ in 0..3 {
        grid.begin_tick();
        grid.step_generators(|_| (true, true), &rules, &mut events);
    }
    assert_eq!(match grid.node(light_pos) { Some(PowerNode::Consumer(c)) => c.stored_eu, _ => 999 }, 0);
    grid.begin_tick();
    grid.step_generators(|_| (true, true), &rules, &mut events);
    assert_eq!(match grid.node(light_pos) { Some(PowerNode::Consumer(c)) => c.stored_eu, _ => 999 }, 8);

    // Clear day: 8 EU/t every tick.
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    assert_eq!(match grid.node(light_pos) { Some(PowerNode::Consumer(c)) => c.stored_eu, _ => 999 }, 16);
}

#[test]
fn mv_generator_overvolts_lv_consumer_and_transformer_steps_down() {
    let rules = Rules::default();

    // Direct MV -> LV freezer: overvoltage explosion.
    let mut bad = PowerGrid::default();
    let gen_pos = [0, 64, 0];
    let cable_pos = [1, 64, 0];
    let freezer_pos = [2, 64, 0];
    let mut mv_gen = GeneratorState::new(GeneratorKind::CombustionMv, Face::East);
    mv_gen.add_fuel_item("minecraft:coal");
    bad.set_node(gen_pos, PowerNode::Generator(mv_gen.clone()));
    bad.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X1, true)));
    bad.set_node(freezer_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    load_line(&mut bad, &[gen_pos, cable_pos, freezer_pos]);

    let mut events = Vec::new();
    bad.begin_tick();
    bad.step_generators(|_| (false, false), &rules, &mut events);
    assert!(events.iter().any(|e| matches!(e, PowerEvent::Overvoltage { pos, .. } if *pos == freezer_pos)));
    assert!(bad.node(freezer_pos).is_none());

    // With LV-MV step-down transformer: safe LV delivery.
    let mut good = PowerGrid::default();
    let xf_pos = [2, 64, 0];
    let lv_cable = [3, 64, 0];
    let safe_freezer = [4, 64, 0];
    good.set_node(gen_pos, PowerNode::Generator(mv_gen));
    good.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Copper, CableThickness::X1, true)));
    good.set_node(xf_pos, PowerNode::Transformer(TransformerState::new(TransformerPair::LvMv, Face::West)));
    good.set_node(lv_cable, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)));
    good.set_node(safe_freezer, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    load_line(&mut good, &[gen_pos, cable_pos, xf_pos, lv_cable, safe_freezer]);

    let mut ok_events = Vec::new();
    good.begin_tick();
    good.step_generators(|_| (false, false), &rules, &mut ok_events);
    good.step_transformers(&rules, &mut ok_events);
    good.step_consumers(&rules);
    assert!(ok_events.is_empty());
    assert!(good.powered_consumers(ConsumerKind::ElectricFreezer).contains(&safe_freezer));
}

#[test]
fn electric_light_powers_on_and_improves_room_light_quality() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let light_pos = [5, 65, 5];
    let mut light = ConsumerState::new(ConsumerKind::ElectricLight);
    light.stored_eu = 4;
    grid.set_node(light_pos, PowerNode::Consumer(light));
    load_line(&mut grid, &[light_pos]);

    let changes = grid.step_consumers(&rules);
    assert_eq!(changes, vec![(light_pos, true)]);

    let mut camp = Camp::new(1, "Test".into(), [5, 64, 5]);
    let world = EmptyWorld;
    let cells = [[5, 64, 5], [6, 64, 5]];

    let dark_sources = super::lights::camp_light_sources(&camp, &world);
    let dark = super::lights::room_light_quality(&cells, &|_| Some(0), &dark_sources).unwrap();
    camp.sync_power(&grid);
    let lit_sources = super::lights::camp_light_sources(&camp, &world);
    let lit = super::lights::room_light_quality(&cells, &|_| Some(0), &lit_sources).unwrap();
    assert!(lit > dark + 0.5, "powered electric light should light the room without torches (dark={dark}, lit={lit})");

    // Drain remaining EU -> turns off and emits lit=false change.
    assert!(grid.step_consumers(&rules).is_empty());
    let off = grid.step_consumers(&rules);
    assert_eq!(off, vec![(light_pos, false)]);
}

#[test]
fn a_power_storm_darkens_lights_and_keeps_their_charge() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let light_pos = [5, 65, 5];
    let mut light = ConsumerState::new(ConsumerKind::ElectricLight);
    light.stored_eu = 4;
    grid.set_node(light_pos, PowerNode::Consumer(light));
    load_line(&mut grid, &[light_pos]);
    assert_eq!(grid.step_consumers(&rules), vec![(light_pos, true)]);
    let kept = |grid: &PowerGrid| match grid.node(light_pos) {
        Some(PowerNode::Consumer(c)) => (c.powered, c.stored_eu),
        _ => (true, 0),
    };
    let before = kept(&grid).1;
    assert!(grid.outage(|c| c == [9, 9]).is_empty(), "another settlement's storm");
    assert_eq!(grid.outage(|_| true), vec![(light_pos, false)]);
    assert_eq!(kept(&grid), (false, before));
    assert!(grid.powered_consumers(ConsumerKind::ElectricLight).is_empty());
    assert!(grid.outage(|_| true).is_empty(), "already dark");
    assert!(grid.step_consumers(&rules).is_empty(), "cut off from the grid");
    assert!(grid.outage(|_| false).is_empty());
    assert_eq!(grid.step_consumers(&rules), vec![(light_pos, true)], "back after the storm");
}

#[test]
fn a_held_settlement_keeps_its_fuel_its_batteries_and_its_lamps() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let (light_pos, gen_pos) = ([5, 65, 5], [9, 65, 5]);
    let mut light = ConsumerState::new(ConsumerKind::ElectricLight);
    light.stored_eu = 4;
    grid.set_node(light_pos, PowerNode::Consumer(light));
    let mut burner = GeneratorState::new(GeneratorKind::CombustionLv, Face::Up);
    burner.fuel_eu = 5_000;
    grid.set_node(gen_pos, PowerNode::Generator(burner));
    load_line(&mut grid, &[light_pos, gen_pos]);
    let step = |grid: &mut PowerGrid| {
        grid.begin_tick();
        grid.step_generators(|_| (true, false), &rules, &mut Vec::new());
        grid.step_consumers(&rules)
    };
    let kept = |grid: &PowerGrid| match (grid.node(light_pos), grid.node(gen_pos)) {
        (Some(PowerNode::Consumer(c)), Some(PowerNode::Generator(g))) => (c.powered, c.stored_eu, g.fuel_eu, g.stored_eu),
        _ => panic!(),
    };
    assert_eq!(step(&mut grid), vec![(light_pos, true)]);
    let before = kept(&grid);
    grid.hold(|_| true);
    for _ in 0..50 {
        assert!(step(&mut grid).is_empty());
    }
    assert_eq!(kept(&grid), before);
    grid.hold(|c| c == [9, 9]);
    step(&mut grid);
    assert!(kept(&grid).2 < before.2, "burns again");
}

#[test]
fn electric_freezer_replaces_ice_upkeep_when_powered() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let pos = [10, 64, 10];
    let mut freezer = ConsumerState::new(ConsumerKind::ElectricFreezer);
    freezer.stored_eu = 16;
    grid.set_node(pos, PowerNode::Consumer(freezer));
    load_line(&mut grid, &[pos]);
    grid.step_consumers(&rules);

    let mut camp = Camp::new(1, "Test".into(), [10, 64, 10]);
    let world = EmptyWorld;
    camp.rt.electric_freezers.push(pos);
    camp.sync_power(&grid);

    assert!(camp.is_electric_freezer(pos));
    assert!(camp.is_freezer(pos));
    assert!(camp.on_active_icebox([pos[0], pos[1] + 1, pos[2]]));
    assert_eq!(camp.container_temp(&world, pos), Some(ELECTRIC_FREEZER_TEMP_C));
    assert!(camp.freezer.boxes.is_empty(), "electric freezer needs no ice box entry or ice upkeep");
    let jade = super::icebox::jade_lines(&camp, pos);
    assert!(jade[0].to_english().contains("-10 C"));
    assert!(crate::core::ui::rtl_tests::arabic(&jade[0]).contains("ناقص 10 °م"), "{}", crate::core::ui::rtl_tests::arabic(&jade[0]));

    // Power off -> no longer a freezer.
    grid.step_consumers(&rules);
    grid.step_consumers(&rules);
    camp.sync_power(&grid);
    assert!(!camp.is_freezer(pos));
    let jade_off = super::icebox::jade_lines(&camp, pos);
    assert!(jade_off[0].to_english().contains("unpowered"));
}

#[test]
fn electric_furnace_smelts_without_coal_and_workshop_speeds_up_jobs() {
    let mut furnace = ConsumerState::new(ConsumerKind::ElectricFurnace);
    assert_eq!(smelt_recipe("minecraft:raw_iron"), Some("minecraft:iron_ingot"));
    assert_eq!(smelt_recipe("minecraft:cobblestone"), Some("minecraft:stone"));
    assert_eq!(smelt_recipe("minecraft:diamond"), None);

    // Unpowered furnace does not complete smelting.
    assert!(!furnace.advance_smelt(true, 100));
    assert_eq!(furnace.smelt_ticks, 0);

    // Powered furnace finishes in ELECTRIC_FURNACE_SMELT_TICKS ticks.
    furnace.stored_eu = 1024;
    let mut done = false;
    for _ in 0..ELECTRIC_FURNACE_SMELT_TICKS {
        furnace.stored_eu = furnace.stored_eu.max(64);
        if furnace.advance_smelt(true, 100) {
            done = true;
        }
    }
    assert!(done);

    // Electric workshop speed bonus: 1.5x within radius for workshop jobs, 1.0x otherwise.
    let mut camp = Camp::new(1, "Test".into(), [0, 64, 0]);
    let ws_pos = [4, 64, 4];
    camp.rt.powered_workshops.push(ws_pos);
    assert_eq!(camp.workshop_power_bonus([6, 64, 6], Work::Craft), ELECTRIC_WORKSHOP_SPEED_MULT);
    assert_eq!(camp.workshop_power_bonus([6, 64, 6], Work::Smith), ELECTRIC_WORKSHOP_SPEED_MULT);
    assert_eq!(camp.workshop_power_bonus([6, 64, 6], Work::Mine), 1.0);
    assert_eq!(camp.workshop_power_bonus([30, 64, 30], Work::Craft), 1.0);
}

#[test]
fn pwr2_nodes_round_trip_json_and_have_all_assets() {
    let mut grid = PowerGrid::default();
    let mut x = 0;
    for id in ALL_GENERATOR_IDS.iter().chain(ALL_CONSUMER_IDS.iter()) {
        let pos = [x, 64, 0];
        let node = PowerNode::from_block(id, Some("east")).expect("known PWR2 block");
        grid.set_node(pos, node);
        grid.on_chunk_load(chunk_of(pos));
        x += 2;
    }

    let json = serde_json::to_string(&grid).expect("serialize");
    let mut restored: PowerGrid = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored.node_count(), ALL_GENERATOR_IDS.len() + ALL_CONSUMER_IDS.len());
    for i in 0..restored.node_count() as i32 {
        let pos = [i * 2, 64, 0];
        restored.on_chunk_load(chunk_of(pos));
        let line = restored.read_meter(pos).expect("meter reading").into_line();
        if (i as usize) < ALL_GENERATOR_IDS.len() {
            assert!(matches!(line, MeterLine::Generator { .. }));
        } else {
            assert!(matches!(line, MeterLine::Consumer { .. }));
        }
    }

    // Verify all PWR2 blocks exist in data, assets, recipes, and EN/DE lang.
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let en: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("assets/foundry_settlements/lang/en_us.json")).unwrap()).unwrap();
    let de: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("assets/foundry_settlements/lang/de_de.json")).unwrap()).unwrap();
    for id in ALL_GENERATOR_IDS.iter().chain(ALL_CONSUMER_IDS.iter()) {
        let path = id.strip_prefix("foundry_settlements:").unwrap();
        for rel in [
            format!("data/foundry_settlements/sunrise/block/{path}.json"),
            format!("data/foundry_settlements/recipe/{path}.json"),
            format!("assets/foundry_settlements/blockstates/{path}.json"),
            format!("assets/foundry_settlements/items/{path}.json"),
        ] {
            assert!(root.join(&rel).is_file(), "{id}: missing {rel}");
        }
        let key = format!("block.foundry_settlements.{path}");
        assert!(en.get(&key).is_some(), "missing EN lang {key}");
        assert!(de.get(&key).is_some(), "missing DE lang {key}");
        assert!(super::fire_materials::foundry(path).is_some(), "missing fire_materials entry for {path}");
    }
    let _ = BlockView::Air;
}

struct RepairWorld {
    blocks: std::collections::HashMap<Pos, String>,
    containers: std::collections::HashMap<Pos, super::Counts>,
}

impl RepairWorld {
    fn new() -> Self {
        Self { blocks: std::collections::HashMap::new(), containers: std::collections::HashMap::new() }
    }
}

impl World for RepairWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { Some([0.0, 64.0, 0.0]) }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, pos: Pos) -> super::BlockView {
        if let Some(id) = self.blocks.get(&pos) {
            return super::BlockView::Block { id: id.clone(), mature: false };
        }
        if pos[1] < 64 {
            super::BlockView::Block { id: "minecraft:stone".into(), mature: false }
        } else {
            super::BlockView::Air
        }
    }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn container(&self, pos: Pos) -> Option<super::Counts> {
        self.containers.get(&pos).cloned()
    }
    fn take(&mut self, _: ColonistId, _: Pos, _: super::Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _: ColonistId, _: Pos, _: super::Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
}

#[test]
fn brownout_sheds_by_priority_and_adds_mood_thoughts() {
    let mut rules = Rules::default();
    let mut grid = PowerGrid::default();
    let gen_pos = [0, 64, 0];
    let cable_pos = [1, 64, 0];
    let ws_pos = [2, 64, 0];
    let furn_pos = [1, 64, 1];
    let light_pos = [1, 64, -1];
    let freeze_pos = [1, 65, 0];

    let mut generator = GeneratorState::new(GeneratorKind::CombustionLv, Face::East);
    generator.fuel_eu = 10_000;
    grid.set_node(gen_pos, PowerNode::Generator(generator));
    grid.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    for (p, kind) in [
        (ws_pos, ConsumerKind::ElectricWorkshop),
        (furn_pos, ConsumerKind::ElectricFurnace),
        (light_pos, ConsumerKind::ElectricLight),
        (freeze_pos, ConsumerKind::ElectricFreezer),
    ] {
        let mut c = ConsumerState::new(kind);
        c.stored_eu = 100;
        grid.set_node(p, PowerNode::Consumer(c));
    }
    load_line(&mut grid, &[gen_pos, cable_pos, ws_pos, furn_pos, light_pos, freeze_pos]);

    // Total demand = 12 + 16 + 2 + 8 = 38 EU/t; LV combustion supplies 32 EU/t -> the light goes, then the workshop.
    let mut events = Vec::new();
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    grid.step_consumers(&rules);
    let shed = |g: &PowerGrid, p: Pos| match g.node(p) {
        Some(PowerNode::Consumer(c)) => c.shed,
        _ => panic!("expected consumer"),
    };
    assert!(shed(&grid, light_pos), "lights go first");
    assert!(shed(&grid, ws_pos), "the light alone leaves 36 > 32");
    assert!(!shed(&grid, furn_pos), "furnace stays on when 24 <= 32");
    assert!(!shed(&grid, freeze_pos), "freezer stays on");

    // Drop supply to 8 EU/t (solar clear day): workshop, furnace, and light shed; freezer kept.
    grid.set_node(gen_pos, PowerNode::Generator(GeneratorState::new(GeneratorKind::SolarPanelUlv, Face::Down)));
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    let light_changes = grid.step_consumers(&rules);
    assert!(shed(&grid, ws_pos));
    assert!(shed(&grid, furn_pos));
    assert!(shed(&grid, light_pos));
    assert!(!shed(&grid, freeze_pos), "freezer kept at 8 EU/t");
    assert!(light_changes.is_empty(), "the light was already dark");

    let mut camp = Camp::new(1, "Grid".into(), [0, 64, 0]);
    camp.recruit(10, "Ada", 0).unwrap();
    camp.sync_power_with_rules(&grid, &rules);
    camp.social(&EmptyWorld, 100);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == super::thoughts::BROWNOUT_DARKNESS.key));
    assert!(!camp.colonists[0].thoughts.list.iter().any(|t| t.key == super::thoughts::BROWNOUT_FOOD_RISK.key));

    // Drop supply to 0 EU/t (night): freezer also sheds and triggers spoiled-food-risk thought.
    grid.begin_tick();
    grid.step_generators(|_| (false, false), &rules, &mut events);
    grid.step_consumers(&rules);
    assert!(shed(&grid, freeze_pos));
    camp.sync_power_with_rules(&grid, &rules);
    camp.social(&EmptyWorld, 200);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == super::thoughts::BROWNOUT_FOOD_RISK.key));

    // With power_brownout disabled, shedding does not shut off consumers.
    rules.power_brownout = false;
    grid.begin_tick();
    grid.step_generators(|_| (false, false), &rules, &mut events);
    grid.step_consumers(&rules);
    assert!(!shed(&grid, ws_pos));
    assert!(!shed(&grid, freeze_pos));
}

#[test]
fn electrician_repairs_burnt_cut_cables_and_exploded_machines() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let burnt_pos = [2, 64, 0];
    let cut_pos = [3, 64, 0];
    let explode_pos = [4, 64, 0];
    let src_pos = [1, 64, 0];

    let tin1 = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true);
    let extra_sink = [3, 64, 1];
    grid.set_node(burnt_pos, PowerNode::cable(tin1));
    grid.set_node(cut_pos, PowerNode::cable(tin1));
    grid.set_node(explode_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    grid.set_node(extra_sink, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricLight)));
    load_line(&mut grid, &[src_pos, burnt_pos, cut_pos, explode_pos, extra_sink]);
    let mut events = Vec::new();
    grid.begin_tick();
    grid.inject_packet(src_pos, Face::East, Packet::new(VoltageTier::Lv.voltage(), 2), &rules, &mut events);
    assert!(matches!(grid.node(burnt_pos), Some(PowerNode::BurntCable)));

    assert!(grid.cut_cable(cut_pos));

    grid.begin_tick();
    grid.inject_packet([4, 64, 1], Face::North, Packet::new(VoltageTier::Mv.voltage(), 1), &rules, &mut events);
    assert!(grid.node(explode_pos).is_none());
    assert_eq!(grid.repairs().len(), 3);

    let saved = serde_json::to_string(&grid).unwrap();
    let restored: PowerGrid = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.repairs(), grid.repairs());

    let mut camp = Camp::new(1, "Sparks".into(), [0, 64, 0]);
    camp.recruit(20, "Volt", 0).unwrap();
    assert_eq!(Work::parse("electrician"), Some(Work::Electrician));
    camp.hire(camp.colonists[0].id, Work::Electrician).unwrap();
    camp.add_zone(super::camp::ZoneKind::Stockpile, [-2, 64, 0], [-2, 64, 0]);
    camp.sync_power_with_rules(&grid, &rules);

    let mut world = RepairWorld::new();
    world.blocks.insert(burnt_pos, BURNT_CABLE_BLOCK.into());
    let mut stock = super::Counts::new();
    stock.insert(tin1.block_id().into(), 4);
    stock.insert(ELECTRIC_FREEZER.into(), 1);
    world.containers.insert([-2, 64, 0], stock);

    camp.plan(&world);
    let repair_jobs: Vec<_> = camp.rt.board.iter().filter(|j| j.key.work() == Work::Electrician).cloned().collect();
    assert_eq!(repair_jobs.len(), 3, "expected 3 electrician repair jobs");

    let burnt_job = repair_jobs.iter().find(|j| j.at == burnt_pos).unwrap();
    let task = camp.stage_job(0, burnt_job, &world, 0).expect("stage burnt cable repair");
    assert!(task.stages.iter().any(|s| matches!(s.action, super::jobs::Action::Take { ref item, .. } if item == tin1.block_id())));
    assert!(task.stages.iter().any(|s| matches!(s.action, super::jobs::Action::Break { pos, .. } if pos == burnt_pos)));
    assert!(task.stages.iter().any(|s| matches!(s.action, super::jobs::Action::Place { pos, ref item, .. } if pos == burnt_pos && item == tin1.block_id())));

    let explode_job = repair_jobs.iter().find(|j| j.at == explode_pos).unwrap();
    let task2 = camp.stage_job(0, explode_job, &world, 0).expect("stage exploded machine repair");
    assert!(!task2.stages.iter().any(|s| matches!(s.action, super::jobs::Action::Break { .. })));
    assert!(task2.stages.iter().any(|s| matches!(s.action, super::jobs::Action::Place { pos, ref item, .. } if pos == explode_pos && item == ELECTRIC_FREEZER)));

    grid.set_node(burnt_pos, PowerNode::cable(tin1));
    assert_eq!(grid.repairs().len(), 2);
}

#[test]
fn town_hall_power_readout_reports_generation_demand_stored_and_brownout() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let gen_pos = [0, 64, 0];
    let cable_pos = [1, 64, 0];
    let light_pos = [2, 64, 0];
    let ws_pos = [1, 64, 1];
    let furn_pos = [1, 64, -1];
    let freeze_pos = [1, 65, 0];

    let mut generator = GeneratorState::new(GeneratorKind::CombustionLv, Face::East);
    generator.fuel_eu = 10_000;
    generator.stored_eu = 64;
    grid.set_node(gen_pos, PowerNode::Generator(generator));
    grid.set_node(cable_pos, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)));
    let mut light = ConsumerState::new(ConsumerKind::ElectricLight);
    light.stored_eu = 100;
    grid.set_node(light_pos, PowerNode::Consumer(light));
    load_line(&mut grid, &[gen_pos, cable_pos, light_pos, ws_pos, furn_pos, freeze_pos]);

    let mut events = Vec::new();
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    grid.step_consumers(&rules);

    let mut camp = Camp::new(1, "HallTest".into(), [0, 64, 0]);
    camp.sync_power_with_rules(&grid, &rules);
    let power = super::hall::power_view(&camp);
    assert_eq!(power.generation_eu, 32);
    assert_eq!(power.demand_eu, 2);
    assert!(power.stored_eu > 0);
    assert!(power.capacity_eu >= power.stored_eu);
    assert!(!power.brownout);
    let ok_text = super::hall::power_readout(&power).english();
    assert!(ok_text.contains("32/2 EU/t") && ok_text.contains("OK"), "{ok_text}");

    grid.set_node(ws_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricWorkshop)));
    grid.set_node(furn_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFurnace)));
    grid.set_node(freeze_pos, PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)));
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut events);
    grid.step_consumers(&rules);
    camp.sync_power_with_rules(&grid, &rules);

    let power = super::hall::power_view(&camp);
    assert_eq!(power.generation_eu, 32);
    assert_eq!(power.demand_eu, 38);
    assert!(power.brownout);
    assert_eq!(power.shed_count, 2, "the light goes first, then the workshop");
    let bo_text = super::hall::power_readout(&power).english();
    assert!(bo_text.contains("32/38 EU/t") && bo_text.contains("BROWNOUT"), "{bo_text}");
}

#[test]
fn brownout_takes_a_light_before_any_machine_or_the_freezer() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    let mut generator = GeneratorState::new(GeneratorKind::CombustionLv, Face::East);
    generator.fuel_eu = 10_000;
    grid.set_node([0, 64, 0], PowerNode::Generator(generator));
    let mut line = vec![[0, 64, 0]];
    let kinds = [
        ConsumerKind::ElectricFreezer,
        ConsumerKind::ElectricFurnace,
        ConsumerKind::RadioTelegraph,
        ConsumerKind::ElectricLight,
        ConsumerKind::ElectricLight,
        ConsumerKind::ElectricLight,
    ];
    for (x, kind) in (1..).zip(kinds) {
        let mut c = ConsumerState::new(kind);
        c.stored_eu = 100;
        grid.set_node([x, 64, 0], PowerNode::Consumer(c));
        line.push([x, 64, 0]);
    }
    load_line(&mut grid, &line);

    // 8 + 16 + 4 + 3 x 2 = 34 EU/t against 32 EU/t: one light covers the gap.
    grid.begin_tick();
    grid.step_generators(|_| (true, false), &rules, &mut Vec::new());
    grid.step_consumers(&rules);
    let shed: Vec<i32> = (1..=6).filter(|&x| matches!(grid.node([x, 64, 0]), Some(PowerNode::Consumer(c)) if c.shed)).collect();
    assert_eq!(shed, vec![4]);
}
