use super::{CENTER, Mock, block, camp_with};
use crate::core::blueprint::{Blueprint, Part};
use crate::core::camp::BuildOrder;
use crate::core::construction::Kind;
use crate::core::mobs::enderman::TERRAIN_KEY;
use crate::core::roof_collapse::{DAMAGE, WARNING_TICKS};
use crate::core::{BlockView, Pos, World};

/// A 13x13 room (one unsupported middle cell) pasted beside the camp centre.
fn hall(m: &mut Mock) -> ((Pos, Pos), Pos) {
    let [ox, oy, oz] = [CENTER[0] + 20, CENTER[1], CENTER[2]];
    for x in -1..=13 {
        for z in -1..=13 {
            block(m, [ox + x, oy + 2, oz + z], "minecraft:oak_planks");
            if x == -1 || x == 13 || z == -1 || z == 13 {
                block(m, [ox + x, oy, oz + z], "minecraft:oak_planks");
                block(m, [ox + x, oy + 1, oz + z], "minecraft:oak_planks");
            }
        }
    }
    (
        ([ox - 1, oy, oz - 1], [ox + 13, oy + 2, oz + 13]),
        [ox + 6, oy + 2, oz + 6],
    )
}

/// A finished building whose blueprint holds one roof block.
fn standing_roof(at: Pos) -> BuildOrder {
    let block = "minecraft:oak_planks".to_owned();
    let part = Part {
        at: [0, 0, 0],
        block: block.clone(),
        item: block,
        facing: None,
        props: Vec::new(),
    };
    BuildOrder {
        id: 900,
        blueprint: Blueprint {
            name: "test".into(),
            parts: vec![part],
            style: None,
            graves: Vec::new(),
            volume: None,
        },
        origin: at,
        rot: 0,
        staging: None,
        urgent: false,
        done: true,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Default::default(),
        kind: Kind::Build,
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    }
}

#[test]
fn a_wide_roof_warns_first_then_falls_and_hurts_who_is_under_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.time = 1_000;
    // The mock reports full block states, which damage recording reads, only with this on.
    m.raid.on = true;
    let (bounds, middle) = hall(&mut m);
    camp.note_pasted(bounds, 0);
    camp.update_rooms(&m);
    camp.orders.push(standing_roof(middle));
    let id = camp.colonists[0].id;
    m.pos.insert(
        id,
        [
            f64::from(middle[0]) + 0.5,
            f64::from(middle[1] - 2),
            f64::from(middle[2]) + 0.5,
        ],
    );
    let healthy = camp.colonists[0].body.health_fraction();
    let now = m.time();
    camp.fire_event_by_id(&mut m, now, "roof_collapse", None)
        .unwrap();
    assert!(
        camp.fire_event_by_id(&mut m, now, "roof_collapse", None)
            .is_err()
    );

    camp.roof_collapse_step(&mut m, now + WARNING_TICKS - 1);
    assert_ne!(m.block(middle), BlockView::Air);
    camp.roof_collapse_step(&mut m, now + WARNING_TICKS);
    assert_eq!(m.block(middle), BlockView::Air);
    assert!(camp.colonists[0].body.health_fraction() < healthy);
    assert!(camp.trade.events.sagging_roof.is_none());
    assert!(camp.damage.get(middle).is_some());
    assert!(camp.repair_building(middle));
}

#[test]
fn a_pillar_put_up_in_time_saves_the_roof() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.time = 1_000;
    let (bounds, middle) = hall(&mut m);
    camp.note_pasted(bounds, 0);
    camp.update_rooms(&m);
    let now = m.time();
    camp.fire_event_by_id(&mut m, now, "roof_collapse", None)
        .unwrap();
    for dy in 1..=2 {
        block(
            &mut m,
            [middle[0], middle[1] - dy, middle[2]],
            "minecraft:oak_log",
        );
    }
    camp.rescan_rooms(&m);
    camp.roof_collapse_step(&mut m, now + WARNING_TICKS);
    assert_ne!(m.block(middle), BlockView::Air);
    assert!(camp.trade.events.sagging_roof.is_none());
}

#[test]
fn whoever_else_is_under_it_is_hurt_and_a_roof_nobody_drew_gets_a_repair_order() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.time = 1_000;
    m.raid.on = true;
    let (bounds, middle) = hall(&mut m);
    camp.note_pasted(bounds, 0);
    camp.update_rooms(&m);
    let feet = [f64::from(middle[0]) + 0.5, f64::from(middle[1] - 2), f64::from(middle[2]) + 0.5];
    let colonist = camp.colonists[0].uuid;
    // A guest, raider, player or animal; a colonist (hurt through its body); one outside the fall.
    m.living = vec![(900, feet), (colonist, feet), (901, [feet[0] + 40.0, feet[1], feet[2]])];
    let now = m.time();
    camp.fire_event_by_id(&mut m, now, "roof_collapse", None).unwrap();
    camp.roof_collapse_step(&mut m, now + WARNING_TICKS);
    assert_eq!(m.crushed, vec![(900, DAMAGE)]);
    assert_eq!(camp.damage.get(middle).map(|g| g.building), Some(TERRAIN_KEY));
    assert!(camp.repair_building(TERRAIN_KEY));
    assert!(camp.orders.iter().any(|o| o.ghosts && !o.done && o.origin == middle));
}
