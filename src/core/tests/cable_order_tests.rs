//! #148: cable runs from the Build menu are laid by electricians, else by builders, out of held stock.

use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::power::{CableMaterial, CableSpec, CableThickness};

/// A chest holding three tin cables and an order for a run of three at x 8 to 10.
fn cable_run(camp: &mut Camp, m: &mut Mock) -> (u32, &'static str) {
    let cable = CableSpec::new(CableMaterial::Tin, CableThickness::X1, true).block_id();
    for x in 0..=20 {
        for z in 0..=20 {
            m.blocks.insert(
                [x, 63, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
    let chest = [5, 64, 5];
    m.blocks.insert(
        chest,
        BlockView::Block {
            id: "minecraft:chest".into(),
            mature: false,
        },
    );
    m.containers
        .insert(chest, [(cable.to_owned(), 3)].into_iter().collect());
    let claim = crate::core::claims::Claim::of(camp);
    camp.rt
        .colony_chest_scan
        .refresh(&mut camp.colony_chests, &claim, m, 0);
    camp.colony_chests.known.insert(chest);
    let parts = (0..3)
        .map(|x| Part {
            at: [x, 0, 0],
            block: cable.into(),
            item: cable.into(),
            facing: None,
            props: Vec::new(),
        })
        .collect();
    let run = Blueprint {
        name: "cable_run".into(),
        parts,
        style: None,
        graves: Vec::new(),
        volume: None,
    };
    (
        camp.place_order(run, [8, 64, 8], 0, None, &[], None)
            .unwrap(),
        cable,
    )
}

fn run_until_done(camp: &mut Camp, m: &mut Mock, order: u32) -> Vec<ColonistId> {
    for _ in 0..3000 {
        camp.tick(m);
        m.advance();
        if camp.orders.iter().any(|o| o.id == order && o.done) {
            break;
        }
    }
    let o = camp
        .orders
        .iter()
        .find(|o| o.id == order)
        .expect("the order is kept");
    assert!(o.done, "the run is laid");
    o.builders.clone()
}

#[test]
fn a_cable_run_is_laid_by_the_electrician_not_the_builder() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let builder = camp.colonists[0].id;
    let electrician = camp.colonists[1].id;
    camp.colonists[0].priorities.set(Work::Build, 1);
    camp.hire(electrician, Work::Electrician).unwrap();
    let (order, cable) = cable_run(&mut camp, &mut m);

    let laid_by = run_until_done(&mut camp, &mut m, order);
    assert_eq!(
        laid_by,
        vec![electrician],
        "builder {builder:?} stays off it"
    );
    for x in 8..=10 {
        assert_eq!(m.block([x, 64, 8]).id(), Some(cable));
    }
}

#[test]
fn a_builder_lays_a_cable_run_when_there_is_no_electrician() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let builder = camp.colonists[0].id;
    camp.colonists[0].priorities.set(Work::Build, 1);
    let (order, cable) = cable_run(&mut camp, &mut m);

    assert_eq!(run_until_done(&mut camp, &mut m, order), vec![builder]);
    assert_eq!(m.block([10, 64, 8]).id(), Some(cable));
}
