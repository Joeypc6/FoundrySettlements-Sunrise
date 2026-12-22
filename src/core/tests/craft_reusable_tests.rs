use super::*;
use crate::core::recipes::run::MachineBatch;

const AT: Pos = [-5, 64, -5];
const MACHINE: &str = "ae2:inscriber";
const METAL: &str = "test:metal";
const INGOT: &str = "test:ingot_mold";
const PLATE: &str = "test:plate_mold";

fn batch(mold: &str, output: &str) -> MachineBatch {
    MachineBatch {
        machine: MACHINE.into(),
        inputs: vec![(METAL.into(), 1)],
        outputs: vec![(output.into(), 1)],
        ticks: 200,
        powered: false,
        reusable: vec![(mold.into(), 1)],
    }
}

fn setup() -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: MACHINE.into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    for (item, n) in [(METAL, 2), (INGOT, 1), (PLATE, 1)] {
        stock(&mut m, item, n);
    }
    (m, camp)
}

fn inside(m: &Mock, item: &str) -> u32 {
    m.containers[&AT].get(item).copied().unwrap_or(0)
}

fn loads(camp: &mut Camp, m: &mut Mock, mold: &str) -> bool {
    run(camp, m, 3000, |_, m| {
        inside(m, mold) == 1 && inside(m, METAL) == 1
    })
}

fn process(m: &mut Mock, output: &str) {
    let c = m.containers.get_mut(&AT).unwrap();
    c.remove(METAL);
    add(c, output, 1);
}

#[test]
fn molds_are_swapped_between_steps_and_end_in_storage() {
    let (mut m, mut camp) = setup();
    camp.start_machine_run(batch(INGOT, "test:cast"));
    camp.start_machine_run(batch(PLATE, "test:plate"));
    assert!(loads(&mut camp, &mut m, INGOT));
    assert_eq!(inside(&m, PLATE), 0);
    process(&mut m, "test:cast");
    assert!(loads(&mut camp, &mut m, PLATE));
    assert_eq!(inside(&m, INGOT), 0);
    process(&mut m, "test:plate");
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, INGOT) == 1
        && in_stock(m, PLATE) == 1
        && in_stock(m, "test:plate") == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn a_tool_the_next_batch_needs_stays_in_until_that_batch_is_cancelled() {
    let (mut m, mut camp) = setup();
    camp.start_machine_run(batch(INGOT, "test:cast"));
    let second = camp.start_machine_run(batch(INGOT, "test:cast"));
    assert!(loads(&mut camp, &mut m, INGOT));
    process(&mut m, "test:cast");
    assert!(run(&mut camp, &mut m, 3000, |c, _| c.machine_runs.len() == 1));
    assert_eq!(inside(&m, INGOT), 1);
    assert_eq!(camp.machine_runs[0].held, vec![(INGOT.to_owned(), 1)]);
    assert!(camp.cancel_machine_run(second));
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, INGOT) == 1
        && in_stock(m, METAL) == 1));
    assert!(m.containers[&AT].is_empty());
}

#[test]
fn a_cancelled_loaded_batch_returns_its_mold() {
    let (mut m, mut camp) = setup();
    let id = camp.start_machine_run(batch(INGOT, "test:cast"));
    assert!(loads(&mut camp, &mut m, INGOT));
    camp.cancel_machine_run(id);
    assert!(run(&mut camp, &mut m, 3000, |c, m| c
        .machine_runs
        .is_empty()
        && in_stock(m, INGOT) == 1
        && in_stock(m, METAL) == 2));
    assert!(m.containers[&AT].is_empty());
}
