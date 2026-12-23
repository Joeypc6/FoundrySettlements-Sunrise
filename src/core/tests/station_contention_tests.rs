use super::*;
use crate::core::camp::DirectOrder;
use crate::core::jobs::JobKey;

/// `n` colonists, the last two hired cooks who are already rivals over the station.
fn rival_cooks(n: usize) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(n, &mut m);
    let (a, b) = (camp.colonists[n - 2].id.0, camp.colonists[n - 1].id.0);
    for (i, other) in [(n - 2, b), (n - 1, a)] {
        camp.colonists[i].hired = Some(Work::Cook);
        camp.colonists[i].bonds.note_station(other, [4, 64, -4], 0);
        camp.colonists[i].bonds.adjust_colonist(other, -60);
    }
    (m, camp)
}

#[test]
fn rival_cooks_still_run_urgent_work() {
    let (mut m, mut camp) = rival_cooks(3);
    let patient = camp.colonists[0].id;
    for at in [[3, 64, 3], [6, 64, 3]] {
        m.blocks.insert(
            at,
            BlockView::Block {
                id: "minecraft:red_bed".into(),
                mature: false,
            },
        );
        m.blocks.insert(
            [at[0], at[1], at[2] + 1],
            BlockView::Block {
                id: "minecraft:red_bed".into(),
                mature: false,
            },
        );
        camp.rt.beds.push(at);
    }
    camp.colonists[0].body.blood = 0.15;
    camp.update_downed(0, &mut m, 0);
    let taken = run(&mut camp, &mut m, 400, |c, _| {
        c.colonists[1..].iter().any(|x| {
            matches!(x.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Rescue { patient: p } | JobKey::Treat { patient: p })) if *p == patient.0)
        })
    });
    assert!(
        taken,
        "{:?}",
        camp.colonists
            .iter()
            .map(|c| c.status.to_english())
            .collect::<Vec<_>>()
    );
}

#[test]
fn rival_cooks_still_cook_and_obey_orders() {
    let (mut m, mut camp) = rival_cooks(2);
    let smoker = [4, 64, -4];
    m.blocks.insert(
        smoker,
        BlockView::Block {
            id: "minecraft:smoker".into(),
            mature: false,
        },
    );
    m.containers.insert(smoker, Counts::new());
    stock(&mut m, "minecraft:potato", 4);
    stock(&mut m, "minecraft:coal", 2);
    let loaded = run(&mut camp, &mut m, 1000, |_, m| {
        m.containers[&smoker].get("minecraft:potato") == Some(&4)
    });
    assert!(loaded, "{:?}", m.containers[&smoker]);

    let id = camp.colonists[1].id;
    let goal = [8, 64, 8];
    assert!(camp.command(id, Some(DirectOrder::MoveTo(goal))));
    assert!(run(&mut camp, &mut m, 400, |_, m| block_of(m.pos[&id]) == goal));
}
