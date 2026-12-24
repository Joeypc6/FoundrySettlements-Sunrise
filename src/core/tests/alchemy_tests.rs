//! #755: the alchemical medicine order (a child of `tests`, so it shares its mock).

use super::*;
use crate::core::alchemy::{BLOOD_MAGIC, SLATE};
use crate::core::bionics::BENCH;
use crate::core::body::{HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
use crate::core::fabrication::{self, Refusal};
use crate::core::jobs::JobKey;

/// A smith, a bench, the research, Blood Magic, and stock for two brews.
fn brewery(m: &mut Mock) -> Camp {
    let mut camp = camp_with(1, m);
    for c in &mut camp.colonists {
        for w in Work::ALL {
            c.priorities.set(w, 0);
        }
        c.priorities.set(Work::Smith, 1);
        c.set_skill(Work::Smith, 4);
    }
    m.blocks.insert(
        [3, 64, 3],
        BlockView::Block {
            id: BENCH.into(),
            mature: false,
        },
    );
    m.installed.push(BLOOD_MAGIC.into());
    stock(m, HERBAL_MEDICINE, 4);
    stock(m, SLATE, 2);
    camp.research.grant("foundry/medicine");
    camp.plan(m);
    camp
}

fn brewing(camp: &Camp) -> bool {
    camp.colonists[0]
        .task
        .as_ref()
        .is_some_and(|t| matches!(t.kind, TaskKind::Job(JobKey::Fabricate { .. })) && t.worked > 0)
}

#[test]
fn the_order_brews_one_medicine_from_its_recorded_ingredients() {
    let mut m = Mock::default();
    let mut camp = brewery(&mut m);
    camp.order_part("brewed_medicine", 1).unwrap();
    assert!(
        run(&mut camp, &mut m, 8000, |_, m| in_stock(
            m,
            INDUSTRIAL_MEDICINE
        ) == 1),
        "{}",
        camp.colonists[0].status
    );
    run(&mut camp, &mut m, 1500, |_, _| false);
    assert_eq!(
        (
            total(&m, INDUSTRIAL_MEDICINE),
            total(&m, HERBAL_MEDICINE),
            total(&m, SLATE)
        ),
        (1, 2, 1)
    );
    assert!(camp.fabrication.is_empty());
}

#[test]
fn a_missing_mod_or_ingredient_names_the_blocker() {
    let mut m = Mock::default();
    let mut camp = brewery(&mut m);
    let brew = fabrication::find("brewed_medicine").unwrap();
    m.containers.get_mut(&STOCK).unwrap().remove(SLATE);
    let gap = camp.fabrication_gap(brew, &m.containers[&STOCK]);
    assert_eq!(gap, Some(Reason::WaitingFor(SLATE.into()).line()));
    m.installed.clear();
    camp.plan(&m);
    assert_eq!(
        camp.order_part("brewed_medicine", 1),
        Err(Refusal::NeedsBloodMagic)
    );
    assert_eq!(
        camp.fabrication_gap(brew, &m.containers[&STOCK]),
        Some(Refusal::NeedsBloodMagic.line())
    );
}

#[test]
fn a_cancelled_brew_uses_nothing_up() {
    let mut m = Mock::default();
    let mut camp = brewery(&mut m);
    camp.order_part("brewed_medicine", 1).unwrap();
    assert!(
        run(&mut camp, &mut m, 8000, |c, _| brewing(c)),
        "{}",
        camp.colonists[0].status
    );
    camp.unorder_part("brewed_medicine", 1);
    run(&mut camp, &mut m, 4000, |_, _| false);
    assert_eq!(
        (
            total(&m, INDUSTRIAL_MEDICINE),
            total(&m, HERBAL_MEDICINE),
            total(&m, SLATE)
        ),
        (0, 4, 2)
    );
}

#[test]
fn a_reload_mid_brew_makes_no_second_medicine() {
    let mut m = Mock::default();
    let mut camp = brewery(&mut m);
    camp.order_part("brewed_medicine", 1).unwrap();
    assert!(
        run(&mut camp, &mut m, 8000, |c, _| brewing(c)),
        "{}",
        camp.colonists[0].status
    );
    let mut camp: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    run(&mut camp, &mut m, 12000, |_, _| false);
    assert_eq!(
        (
            total(&m, INDUSTRIAL_MEDICINE),
            total(&m, HERBAL_MEDICINE),
            total(&m, SLATE)
        ),
        (1, 2, 1)
    );
}
