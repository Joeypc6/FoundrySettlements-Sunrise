//! Eating from a store passed on the way to something else (#676).

use super::*;

const BREAD: &str = "minecraft:bread";
const PAST: Vec3 = [8.5, 64.0, 10.5];

/// A colonist walking past the stockpile chest to an item twenty blocks on.
fn passing(hunger: f32, at: Vec3, bread: u32) -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    m.containers.get_mut(&STOCK).unwrap().insert(BREAD.into(), bread);
    camp.colonists[0].hunger = hunger;
    let id = camp.colonists[0].id;
    m.pos.insert(id, at);
    m.loose.push(Loose { handle: 3, item: "minecraft:dirt".into(), count: 1, pos: [30.5, 64.0, 10.5] });
    let stage = jobs::Stage::new([30, 64, 10], jobs::Action::PickUp { handle: 3 });
    camp.colonists[0].task = Some(Task::new(TaskKind::Job(JobKey::Collect { handle: 3 }), vec![stage], vec![], m.time));
    (camp, m)
}

/// The bread left after ten ticks of that walk.
fn left(camp: &mut Camp, m: &mut Mock, at: Vec3) -> u32 {
    let start = m.time;
    for tick in 1..=10 {
        camp.run_stage(0, m, at, start + tick);
    }
    m.containers[&STOCK].get(BREAD).copied().unwrap_or(0)
}

#[test]
fn a_colonist_below_the_snack_level_eats_from_a_store_it_passes() {
    let (mut camp, mut m) = passing(50.0, PAST, 64);
    assert_eq!(left(&mut camp, &mut m, PAST), 63, "one meal, not one a tick");
    assert!(camp.colonists[0].hunger > 50.0);
    assert!(matches!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(_))), "it walks on");
}

#[test]
fn passing_meals_go_on_to_the_snack_level_and_waste_nothing() {
    let (mut camp, mut m) = passing(10.0, PAST, 64);
    for _ in 0..5 {
        left(&mut camp, &mut m, PAST);
        m.time += 10;
    }
    let (hunger, bread) = (camp.colonists[0].hunger, left(&mut camp, &mut m, PAST));
    assert!(hunger >= SNACK, "one bread was not enough, nor left at that: {hunger}");
    assert!((2..64).contains(&(64 - bread)) && camp.colonists[0].hunger == hunger, "and no more: {bread}");
    // At vanilla values a stew gives fifty: at 55 it would spill over, at 45 it fits.
    for (food, taken) in [(55.0, 0), (45.0, 1)] {
        let (mut camp, mut m) = passing(food, PAST, 0);
        camp.rt.rules.food_rebalance = false;
        m.containers.get_mut(&STOCK).unwrap().insert("minecraft:rabbit_stew".into(), 64);
        left(&mut camp, &mut m, PAST);
        assert_eq!(64 - m.containers[&STOCK]["minecraft:rabbit_stew"], taken, "at {food}");
    }
}

#[test]
fn passing_food_follows_the_rules_of_a_meal() {
    let (mut camp, mut m) = passing(SNACK, PAST, 64);
    assert_eq!(left(&mut camp, &mut m, PAST), 64, "not hungry enough");
    let (mut camp, mut m) = passing(50.0, PAST, 64);
    camp.diet.forbidden.insert(BREAD.into());
    assert_eq!(left(&mut camp, &mut m, PAST), 64, "forbidden");
    let (mut camp, mut m) = passing(50.0, PAST, 64);
    camp.rt.reserved.insert((STOCK, BREAD.into()), 64);
    assert_eq!(left(&mut camp, &mut m, PAST), 64, "spoken for");
    let (mut camp, mut m) = passing(50.0, PAST, 2);
    assert_eq!(left(&mut camp, &mut m, PAST), 2, "the larder is short");
    let far = [3.5, 64.0, 10.5];
    let (mut camp, mut m) = passing(50.0, far, 64);
    assert_eq!(left(&mut camp, &mut m, far), 64, "no detour");
    let (mut camp, mut m) = passing(50.0, PAST, 64);
    m.blocks.insert([9, 64, 10], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    m.blocks.insert([9, 65, 10], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    assert_eq!(left(&mut camp, &mut m, PAST), 64, "a wall between");
}

#[test]
fn a_walker_far_from_every_store_reads_nothing() {
    let far = [30.5, 64.0, 40.5];
    let (mut camp, mut m) = passing(50.0, far, 64);
    camp.colony_chests.known.insert([3, 64, 40]);
    let reads = |m: &Mock| (m.block_reads.get(), m.container_reads.get());
    let before = reads(&m);
    let start = m.time;
    for tick in 1..=10 {
        camp.eat_in_passing(0, &mut m, far, start + tick);
    }
    assert_eq!(reads(&m), before, "no store in reach: no chest listed, no permission asked");
    // Beside the store the same calls do look, and it eats.
    for tick in 11..=20 {
        camp.eat_in_passing(0, &mut m, PAST, start + tick);
    }
    assert_ne!(reads(&m), before);
    assert_eq!(m.containers[&STOCK][BREAD], 63);
}
