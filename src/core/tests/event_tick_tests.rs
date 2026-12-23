use super::{Mock, camp_with, run};
use crate::core::BlockView;

#[test]
fn the_camp_tick_sweeps_the_ash() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.trade.events.ash.until = u64::MAX;
    run(&mut camp, &mut m, 101, |_, _| false);
    assert_eq!(camp.trade.events.ash.row, 3);
}

#[test]
fn a_sick_crop_a_colonist_harvests_does_not_infect_its_replanting() {
    use crate::core::easy_events::Blight;
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let (crop, other) = ([2, 64, 2], [50, 64, 0]);
    m.blocks.insert(
        [2, 63, 2],
        BlockView::Block {
            id: "minecraft:farmland".into(),
            mature: false,
        },
    );
    m.blocks.insert(
        crop,
        BlockView::Block {
            id: "minecraft:wheat".into(),
            mature: true,
        },
    );
    camp.add_zone(crate::core::camp::ZoneKind::Farm, [2, 63, 2], [2, 63, 2])
        .unwrap();
    camp.trade.events.blight = Some(Blight {
        sick: vec![crop, other],
        taken: 2,
        radius: 3,
        next: u64::MAX,
    });
    let cleared = run(&mut camp, &mut m, 3000, |c, _| {
        c.trade
            .events
            .blight
            .as_ref()
            .is_some_and(|b| b.sick == [other])
    });
    assert!(cleared);
}
