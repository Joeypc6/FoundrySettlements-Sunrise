//! #148: the Power tab lists generation and use per tier, stored EU and every warning.

use super::camp::Camp;
use super::power::{
    CableMaterial, CableSpec, CableThickness, Face, MachineNode, Packet, PowerGrid, PowerNode,
    VoltageTier, chunk_of,
};
use super::power_machines::{ConsumerKind, ConsumerState, GeneratorKind, GeneratorState};
use super::rules::Rules;
use super::screens::{Live, Screen};
use super::ui::registry::{self, Window};
use super::ui::{build, power_tab};
use super::{Pos, hall, jade_view};

/// An LV combustion generator feeding a line that wants 38 EU/t of the 32 it gives.
fn short_grid(rules: &Rules) -> PowerGrid {
    let mut grid = PowerGrid::default();
    let mut generator = GeneratorState::new(GeneratorKind::CombustionLv, Face::East);
    generator.fuel_eu = 10_000;
    let nodes: [(Pos, PowerNode); 6] = [
        ([0, 64, 0], PowerNode::Generator(generator)),
        (
            [1, 64, 0],
            PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X4, true)),
        ),
        (
            [2, 64, 0],
            PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricWorkshop)),
        ),
        (
            [1, 64, 1],
            PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFurnace)),
        ),
        (
            [1, 64, -1],
            PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricLight)),
        ),
        (
            [1, 65, 0],
            PowerNode::Consumer(ConsumerState::new(ConsumerKind::ElectricFreezer)),
        ),
    ];
    for (p, node) in nodes {
        grid.on_chunk_load(chunk_of(p));
        grid.set_node(p, node);
    }
    grid.set_node([5, 64, 0], PowerNode::BurntCable);
    grid.begin_tick();
    grid.step_generators(|_| (true, false), rules, &mut Vec::new());
    grid.step_consumers(rules);
    grid
}

fn english(camp: &Camp) -> Vec<(String, bool)> {
    power_tab::lines(&hall::power_view(camp))
        .into_iter()
        .map(|(t, warning)| (t.english(), warning))
        .collect()
}

#[test]
fn the_power_tab_reports_tiers_stored_energy_and_warnings() {
    let rules = Rules::default();
    let mut camp = Camp::new(1, "Power".into(), [0, 64, 0]);
    camp.sync_power_with_rules(&short_grid(&rules), &rules);

    let lines = english(&camp);
    let warnings: Vec<&str> = lines
        .iter()
        .filter(|(_, w)| *w)
        .map(|(t, _)| t.as_str())
        .collect();
    assert!(
        lines
            .iter()
            .any(|(t, _)| t == "LV: makes 32 EU/t, uses 38 EU/t"),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|(t, _)| t.starts_with("Stored: ")),
        "{lines:?}"
    );
    assert_eq!(
        warnings,
        [
            "Overload: machines need 38 EU/t, sources make 32 EU/t",
            "Brownout: 2 machines are off",
            "Burnt or broken cables waiting for an Electrician: 1",
        ]
    );
}

#[test]
fn jade_reads_volts_amps_and_stored_energy_of_cables_and_machines() {
    let rules = Rules::default();
    let mut grid = PowerGrid::default();
    grid.on_chunk_load([0, 0]);
    grid.set_node(
        [1, 64, 0],
        PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)),
    );
    grid.set_node(
        [2, 64, 0],
        PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 1, 1000)),
    );
    grid.set_node([3, 64, 0], PowerNode::BurntCable);
    grid.begin_tick();
    grid.inject_packet(
        [0, 64, 0],
        Face::East,
        Packet::new(32, 1),
        &rules,
        &mut Vec::new(),
    );
    let read =
        |x| jade_view::power_line(&grid, [x, 64, 0], &rules).map(|l| hall::Txt::from(l).english());

    assert_eq!(read(1).as_deref(), Some("Cable: 32 of 32 V, 1 of 1 A"));
    assert_eq!(read(2).as_deref(), Some("31 V, 1 A, 31 of 1000 EU"));
    assert_eq!(read(3).as_deref(), Some("Burnt cable, no power"));
    assert_eq!(read(4), None);
}

#[test]
fn the_power_tab_shows_in_the_town_hall_only_with_a_grid() {
    let rules = Rules::default();
    let mut camp = Camp::new(1, "Power".into(), [0, 64, 0]);
    let shown = |camp: &Camp| {
        let view = build::view(camp, Screen::Camp, camp.owner, &Live::default(), 0)
            .expect("the town hall")
            .0;
        registry::shown(Window::Colony, view.hidden_tabs).any(|(_, t)| t.id == power_tab::TAB.id)
    };
    assert!(!shown(&camp));
    camp.sync_power_with_rules(&short_grid(&rules), &rules);
    assert!(shown(&camp));

    let tab_id = registry::tab_id(power_tab::TAB.id).expect("registered");
    let page = Screen::Tab {
        window: Window::Colony,
        target: 0,
        tab_id,
    };
    assert!(build::view(&camp, page, camp.owner, &Live::default(), 0).is_some());
}
