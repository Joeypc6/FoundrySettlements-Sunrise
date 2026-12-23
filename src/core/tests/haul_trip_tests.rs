//! #341: a haul trip takes several ground stacks, within the slots, and unloads them all.

use super::*;
use crate::core::jobs::{Action, Detail, Job, Stage};

fn lying(m: &mut Mock, item: &str, stacks: u64, count: u32, pos: Vec3) {
    for k in 0..stacks {
        m.loose.push(Loose {
            handle: 100 + k,
            item: item.into(),
            count,
            pos,
        });
    }
}

fn pickups(camp: &Camp) -> usize {
    camp.colonists[0].task.as_ref().map_or(0, |t| {
        t.stages
            .iter()
            .filter(|s| matches!(s.action, Action::PickUp { .. }))
            .count()
    })
}

#[test]
fn one_trip_takes_all_the_stacks_and_unloads_them_without_loss() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    lying(&mut m, "minecraft:cobblestone", 5, 20, [3.5, 64.0, 2.5]);
    assert!(run(&mut camp, &mut m, 2000, |_, m| m
        .cargo
        .get(&id)
        .and_then(|c| c.get("minecraft:cobblestone"))
        == Some(&100)));
    assert_eq!(
        in_stock(&m, "minecraft:cobblestone"),
        0,
        "all five in hand before the first unload"
    );
    assert!(run(&mut camp, &mut m, 2000, |_, m| in_stock(
        m,
        "minecraft:cobblestone"
    ) == 100));
    assert!(m.loose.is_empty());
    assert_eq!(total(&m, "minecraft:cobblestone"), 100);
}

#[test]
fn unstackable_items_take_a_slot_each() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.stack_sizes.insert("minecraft:saddle".into(), 1);
    lying(&mut m, "minecraft:saddle", 20, 1, [3.5, 64.0, 2.5]);
    assert!(run(&mut camp, &mut m, 200, |c, _| pickups(c) > 0));
    assert_eq!(pickups(&camp), 15);
    assert!(run(&mut camp, &mut m, 4000, |_, m| in_stock(
        m,
        "minecraft:saddle"
    ) == 20));
    assert_eq!(total(&m, "minecraft:saddle"), 20);
}

#[test]
fn a_delivery_from_the_ground_takes_further_stacks_up_to_its_count() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    lying(&mut m, "minecraft:oak_log", 4, 10, [10.5, 64.0, 10.5]);
    let item = "minecraft:oak_log".to_string();
    let job = Job {
        key: JobKey::Collect { handle: 100 },
        at: [10, 64, 10],
        urgent: false,
        detail: Detail::Deliver {
            item: item.clone(),
            count: 25,
            to: STAGING,
        },
    };
    let mut stages = vec![
        Stage::new([10, 64, 10], Action::PickUp { handle: 100 }),
        Stage::new(
            STAGING,
            Action::Put {
                to: STAGING,
                face: Face::Up,
                item,
                count: 10,
            },
        ),
    ];
    let mut extra = Vec::new();
    camp.more_ground(0, &m, &job, &mut stages, &mut extra);
    assert_eq!(
        stages
            .iter()
            .filter(|s| matches!(s.action, Action::PickUp { .. }))
            .count(),
        3
    );
    assert!(matches!(
        stages.last().unwrap().action,
        Action::Put { count: 30, .. }
    ));
    assert!(extra.is_empty());
}

#[test]
fn a_ranch_only_handler_takes_only_the_further_eggs() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.rules.task_queue = false;
    for (handle, item, x) in [(1, "minecraft:egg", 2.5), (2, "minecraft:egg", 3.5), (3, "minecraft:cobblestone", 4.5)] {
        m.loose.push(Loose { handle, item: item.into(), count: 1, pos: [x, 64.0, 2.5] });
    }
    camp.rt.laid_items = [1, 2].into_iter().collect();
    for work in Work::ALL {
        camp.colonists[0].priorities.set(work, 0);
    }
    camp.colonists[0].priorities.set(Work::Ranch, 3);
    let job = Job { key: JobKey::Collect { handle: 1 }, at: [2, 64, 2], urgent: false, detail: Detail::Collect { item: "minecraft:egg".into() } };
    assert_eq!(camp.stage_job(0, &job, &m, 1).unwrap().extra, vec![JobKey::Collect { handle: 2 }]);
    camp.colonists[0].priorities.set(Work::Haul, 3);
    let both = vec![JobKey::Collect { handle: 2 }, JobKey::Collect { handle: 3 }];
    assert_eq!(camp.stage_job(0, &job, &m, 1).unwrap().extra, both);
}
