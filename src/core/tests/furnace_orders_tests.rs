use super::*;
use crate::core::furnace_orders::{FurnaceSlots, Refusal};
use crate::core::jobs::{Detail, Job, JobKey};

const SAND: &str = "minecraft:sand";
const GLASS: &str = "minecraft:glass";

fn recipe(kind: &str, input: &str, output: &str, m: &mut Mock) {
    m.registered_recipes.insert(
        (kind.into(), input.into()),
        Recipe {
            inputs: vec![(input.into(), 1)],
            output: output.into(),
            count: 1,
            execution: None,
        },
    );
}

fn setup(block: &str) -> (Mock, Camp, Pos) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    let at = [4, 64, -4];
    m.blocks.insert(
        at,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers.insert(at, Counts::new());
    add(m.containers.get_mut(&STOCK).unwrap(), SAND, 10);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 4);
    recipe("smelting", SAND, GLASS, &mut m);
    match block {
        "minecraft:smoker" => camp.rt.stations = vec![at],
        "minecraft:furnace" => {
            camp.rt.stations = vec![at];
            camp.rt.smelters = vec![at];
        }
        _ => camp.rt.smelters = vec![at],
    }
    (m, camp, at)
}

fn board(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    let mut b = Vec::new();
    camp.plan_furnace_orders(m, &mut b);
    camp.plan_professions(m, &mut b);
    camp.plan_cooking(m, &mut b);
    b
}

#[test]
fn an_ordered_recipe_outside_food_and_ore_loads_a_furnace() {
    let (m, mut camp, _) = setup("minecraft:furnace");
    assert!(
        !board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltLoad { .. })),
        "sand is no automatic intent"
    );
    camp.order_smelt(&m, SAND, 5).unwrap();
    let b = board(&mut camp, &m);
    assert!(b.iter().any(|j| matches!(&j.detail, Detail::SmeltLoad { ore, fuel, .. } if ore == SAND && fuel == "minecraft:coal")));
}

#[test]
fn loaded_orders_count_down_and_the_ordered_input_is_not_unloaded() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    camp.note_furnace_loaded(SAND, 3);
    assert_eq!(camp.furnace_orders[0].count, 2);
    m.containers.insert(
        at,
        Counts::from([(SAND.into(), 3), ("minecraft:coal".into(), 1)]),
    );
    assert!(
        !board(&mut camp, &m).iter().any(|j| matches!(
            &j.detail,
            Detail::SmeltUnload { .. } | Detail::SmeltLoad { .. }
        )),
        "sand in the furnace is input"
    );
    camp.note_furnace_loaded(SAND, 2);
    assert!(camp.furnace_orders.is_empty());
}

#[test]
fn the_output_slot_is_emptied_whatever_it_holds() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    m.containers.insert(at, Counts::from([(GLASS.into(), 4)]));
    m.furnace_slots.insert(
        at,
        FurnaceSlots {
            output: Some((GLASS.into(), 4)),
            ..Default::default()
        },
    );
    assert!(
        board(&mut camp, &m).iter().any(
            |j| matches!(&j.detail, Detail::SmeltUnload { output, count: 4 } if output == GLASS)
        )
    );
}

#[test]
fn a_busy_furnace_is_not_loaded_again() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    m.furnace_slots.insert(
        at,
        FurnaceSlots {
            input: Some((SAND.into(), 2)),
            ..Default::default()
        },
    );
    assert!(
        !board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltLoad { .. }))
    );
}

#[test]
fn a_block_type_without_the_recipe_is_refused() {
    let (m, mut camp, _) = setup("minecraft:smoker");
    assert_eq!(
        camp.order_smelt(&m, SAND, 5),
        Err(Refusal::NoRecipe),
        "a smoker does not smelt sand"
    );
    let (m2, mut none) = {
        let mut m = Mock::default();
        let c = camp_with(1, &mut m);
        (m, c)
    };
    assert_eq!(none.order_smelt(&m2, SAND, 5), Err(Refusal::NoStation));
}

#[test]
fn smoker_and_blast_furnace_take_their_own_recipes() {
    let (mut m, mut camp, _) = setup("minecraft:smoker");
    recipe("smoking", "minecraft:kelp", "minecraft:dried_kelp", &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:kelp", 4);
    camp.order_smelt(&m, "minecraft:kelp", 4).unwrap();
    assert!(
        board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::CookLoad { raw, .. } if raw == "minecraft:kelp"))
    );

    let (mut m, mut camp, _) = setup("minecraft:blast_furnace");
    recipe(
        "blasting",
        "minecraft:iron_pickaxe",
        "minecraft:iron_nugget",
        &mut m,
    );
    add(
        m.containers.get_mut(&STOCK).unwrap(),
        "minecraft:iron_pickaxe",
        1,
    );
    assert_eq!(camp.order_smelt(&m, SAND, 1), Err(Refusal::NoRecipe));
    camp.order_smelt(&m, "minecraft:iron_pickaxe", 1).unwrap();
    assert!(
        board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltLoad { blast: true, .. }))
    );
}

#[test]
fn zero_withdraws_and_old_saves_load() {
    let (m, mut camp, _) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    camp.order_smelt(&m, SAND, 0).unwrap();
    assert!(camp.furnace_orders.is_empty());
    let mut v = serde_json::to_value(&camp).unwrap();
    v.as_object_mut().unwrap().remove("furnace_orders");
    let back: Camp = serde_json::from_value(v).unwrap();
    assert!(back.furnace_orders.is_empty());
}

#[test]
fn an_electric_furnace_keeps_its_last_loaded_input() {
    let (mut m, mut camp, at) = setup(crate::core::power_machines::ELECTRIC_FURNACE);
    camp.rt.powered_furnaces = vec![at];
    camp.order_smelt(&m, SAND, 3).unwrap();
    camp.note_furnace_loaded(SAND, 3);
    assert!(camp.furnace_orders.is_empty());
    m.containers.insert(at, Counts::from([(SAND.into(), 3)]));
    assert!(
        !board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltUnload { .. })),
        "sand is a cooking input, not output"
    );
    m.containers.insert(at, Counts::from([(GLASS.into(), 3)]));
    assert!(
        board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltUnload { output, .. } if output == GLASS))
    );
}

#[test]
fn a_shared_furnace_gets_one_load_job() {
    let (m, mut camp, at) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 5).unwrap();
    let loads = board(&mut camp, &m).iter().filter(|j| matches!(j.key, JobKey::SmeltLoad { station } | JobKey::CookLoad { station } if station == at)).count();
    assert_eq!(loads, 1);
}

fn taken(camp: &mut Camp, m: &Mock, job: &Job, item: &str) -> u32 {
    let task = camp.stage_job(0, job, m, 0).unwrap();
    task.stages
        .iter()
        .filter_map(|s| match &s.action {
            crate::core::jobs::Action::Take { item: i, count, .. } if i == item => Some(*count),
            _ => None,
        })
        .sum()
}

#[test]
fn an_order_for_three_loads_exactly_three() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:coal", 40);
    camp.order_smelt(&m, SAND, 3).unwrap();
    let smelt = board(&mut camp, &m)
        .into_iter()
        .find(|j| matches!(j.key, JobKey::SmeltLoad { .. }))
        .unwrap();
    assert_eq!(taken(&mut camp, &m, &smelt, SAND), 3);
    let cook = Job {
        key: JobKey::CookLoad { station: at },
        at,
        urgent: false,
        detail: Detail::CookLoad {
            raw: SAND.into(),
            fuel: "minecraft:coal".into(),
        },
    };
    assert_eq!(taken(&mut camp, &m, &cook, SAND), 3);
    camp.order_smelt(&m, SAND, 40).unwrap();
    assert_eq!(
        taken(&mut camp, &m, &smelt, SAND),
        4,
        "what is still unreserved limits it"
    );
}

#[test]
fn the_order_list_says_why_an_order_waits() {
    let (mut m, mut camp, _) = setup("minecraft:furnace");
    camp.order_smelt(&m, SAND, 3).unwrap();
    assert_eq!(camp.order_blocker(&m, SAND), None);
    m.containers.get_mut(&STOCK).unwrap().remove(SAND);
    assert_eq!(
        camp.order_blocker(&m, SAND),
        Some(crate::core::furnace_orders::Blocker::NoStock)
    );
    camp.rt.smelters.clear();
    camp.rt.stations.clear();
    assert_eq!(
        camp.order_blocker(&m, SAND),
        Some(crate::core::furnace_orders::Blocker::NoStation)
    );
}

#[test]
fn cobblestone_run_in_an_electric_furnace_unloads_the_stone() {
    let (mut m, mut camp, at) = setup(crate::core::power_machines::ELECTRIC_FURNACE);
    camp.rt.powered_furnaces = vec![at];
    add(
        m.containers.get_mut(&STOCK).unwrap(),
        "minecraft:cobblestone",
        4,
    );
    camp.order_smelt(&m, "minecraft:cobblestone", 4).unwrap();
    assert_eq!(
        camp.order_smelt(&m, "minecraft:diamond", 1),
        Err(Refusal::NoRecipe),
        "outside the machine's table"
    );
    m.containers
        .insert(at, Counts::from([("minecraft:stone".into(), 4)]));
    assert!(board(&mut camp, &m).iter().any(
        |j| matches!(&j.detail, Detail::SmeltUnload { output, .. } if output == "minecraft:stone")
    ));
    m.containers
        .insert(at, Counts::from([("minecraft:cobblestone".into(), 4)]));
    assert!(
        !board(&mut camp, &m)
            .iter()
            .any(|j| matches!(&j.detail, Detail::SmeltUnload { .. }))
    );
}

#[test]
fn two_idle_furnaces_never_load_more_than_the_order() {
    let (mut m, mut camp, at) = setup("minecraft:furnace");
    let second = [6, 64, -4];
    m.blocks.insert(
        second,
        BlockView::Block {
            id: "minecraft:furnace".into(),
            mature: false,
        },
    );
    m.containers.insert(second, Counts::new());
    camp.rt.smelters.push(second);
    camp.rt.stations.push(second);
    camp.order_smelt(&m, SAND, 3).unwrap();
    let jobs: Vec<Job> = board(&mut camp, &m)
        .into_iter()
        .filter(|j| matches!(j.key, JobKey::SmeltLoad { .. }))
        .collect();
    assert_eq!(jobs.len(), 1, "the whole order fits the first furnace");
    let mut other = jobs[0].clone();
    other.key = JobKey::SmeltLoad {
        station: if matches!(other.key, JobKey::SmeltLoad { station } if station == at) {
            second
        } else {
            at
        },
    };
    other.at = match other.key {
        JobKey::SmeltLoad { station } => station,
        _ => unreachable!(),
    };
    let task = camp.stage_job(0, &jobs[0], &m, 0).unwrap();
    camp.colonists[0].task = Some(task);
    assert_eq!(
        camp.ordered_left(SAND),
        Some(0),
        "what is on its way counts"
    );
    assert!(
        camp.stage_job(0, &other, &m, 0).is_err(),
        "the second furnace takes nothing more"
    );
}
