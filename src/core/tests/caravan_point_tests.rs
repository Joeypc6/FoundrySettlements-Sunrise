use super::*;
use crate::core::caravan::{Caravan, CaravanState};

#[test]
fn a_cut_off_assembly_point_moves_where_the_party_can_walk() {
    let mut m = Mock::default();
    m.walk_grid = true;
    let mut camp = camp_with(1, &mut m);
    let members = vec![camp.colonists[0].id];
    let walled = [20, 64, 0];
    camp.caravans.push(Caravan {
        state: CaravanState::Packing,
        members,
        assembly: walled,
        ..Default::default()
    });
    crate::core::caravan::tick(&mut camp, &m, 1);
    assert_eq!(
        camp.caravans[0].assembly, walled,
        "open ground is left alone"
    );

    for (x, z) in (19..=21)
        .flat_map(|x| (-1..=1).map(move |z| (x, z)))
        .filter(|&p| p != (20, 0))
    {
        for y in 64..67 {
            m.blocks.insert(
                [x, y, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
    crate::core::caravan::tick(&mut camp, &m, 1_000);
    assert_eq!(camp.caravans[0].assembly, [15, 64, 0]);
}
