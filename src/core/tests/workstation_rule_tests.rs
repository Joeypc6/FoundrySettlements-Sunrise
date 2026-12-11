use crate::core::blueprint::{self, Blueprint, Part};
use crate::core::building;
use crate::core::camp::Camp;
use crate::core::workstation_rule::*;
use crate::core::Pos;
use std::path::Path;

const BENCH: &str = "foundry_settlements:fabrication_bench";
const BLUEPRINTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/foundry_settlements/foundry_blueprints"
);

fn read(style: &str, file: &str) -> String {
    std::fs::read_to_string(Path::new(BLUEPRINTS).join(style).join(file)).unwrap()
}

fn building_bp(style: &str, id: &str, level: u8) -> Blueprint {
    let name = if building::work_of(id).is_some() {
        format!("{id}_hut_{level}")
    } else {
        format!("{id}_{level}")
    };
    Blueprint::from_import(&name, style, &read(style, &format!("{id}{level}.json"))).unwrap()
}

fn block(id: &str) -> Blueprint {
    Blueprint {
        name: id.to_owned(),
        parts: vec![Part {
            at: [0, 0, 0],
            block: id.to_owned(),
            item: id.to_owned(),
            facing: None,
            props: vec![],
        }],
        style: None,
        graves: vec![],
        volume: None,
    }
}

fn camp_with(bp: &Blueprint, origin: Pos) -> Camp {
    let mut camp = Camp::new(7, "Ashford", [8, 64, 8]);
    camp.research.done.extend(
        crate::core::research_tree::tree()
            .nodes
            .iter()
            .map(|n| n.id.clone()),
    );
    camp.place_order(bp.clone(), origin, 0, None, &[], None)
        .unwrap();
    camp
}

#[test]
fn data_names_real_buildings_and_blocks() {
    for (block, ids) in &rules().blocks {
        assert!(!ids.is_empty(), "{block}");
        for id in ids {
            assert!(
                building::file_id(id).is_some(),
                "{block}: unknown building {id}"
            );
        }
    }
    assert!(
        belongs(BENCH, "smith")
            && belongs(BENCH, "blacksmith")
            && !belongs(BENCH, "residence")
            && !belongs(BENCH, "bogus")
    );
}

#[test]
fn outside_penalty_doubles_time_and_drops_one_tier() {
    let p = rules().outside;
    assert_eq!(p.scale_ticks(180), 360);
    assert_eq!((p.lower(4), p.lower(0)), (3, 0));
}

#[test]
fn no_shipped_blueprint_puts_a_production_block_in_the_wrong_building() {
    let camp = Camp::new(7, "Ashford", [8, 64, 8]);
    let mut checked = 0;
    for style in std::fs::read_dir(BLUEPRINTS)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
    {
        let style = style.file_name().to_string_lossy().into_owned();
        for file in std::fs::read_dir(Path::new(BLUEPRINTS).join(&style))
            .unwrap()
            .flatten()
        {
            let file = file.file_name().to_string_lossy().into_owned();
            let Some(stem) = file.strip_suffix(".json") else {
                continue;
            };
            let Some(split) = stem.find(|c: char| c.is_ascii_digit()) else {
                continue;
            };
            let (id, level) = stem.split_at(split);
            let bp = building_bp(&style, id, level.parse().unwrap());
            assert_eq!(
                check_blueprint(&camp, &bp, [0, 64, 0], 0),
                None,
                "{style}/{file}"
            );
            checked += 1;
        }
    }
    assert!(checked > 500, "{checked}");
    for name in std::iter::once("workshop".to_owned()).chain(
        crate::core::Work::ALL
            .iter()
            .flat_map(|w| (1..=blueprint::MAX_TIER).map(move |t| format!("{}_hut_{t}", w.name()))),
    ) {
        if let Some(bp) = Blueprint::named(&name) {
            assert_eq!(check_blueprint(&camp, &bp, [0, 64, 0], 0), None, "{name}");
        }
    }
}

#[test]
fn a_misplaced_production_block_in_a_building_blueprint_is_caught() {
    let camp = Camp::new(7, "Ashford", [8, 64, 8]);
    let mut bp = building_bp("medievaloak", "residence", 1);
    bp.parts.push(Part {
        at: [1, 1, 1],
        block: BENCH.into(),
        item: BENCH.into(),
        facing: None,
        props: vec![],
    });
    let v = check_blueprint(&camp, &bp, [0, 64, 0], 0).unwrap();
    assert_eq!(
        (v.block.as_str(), &v.site),
        (BENCH, &Site::Building("residence".into()))
    );
    assert!(v
        .line()
        .to_english()
        .contains("fabrication bench can't stand in a"));
    let mut smithy = building_bp("medievaloak", "smith", 1);
    smithy.parts.push(bp.parts.last().unwrap().clone());
    assert_eq!(check_blueprint(&camp, &smithy, [0, 64, 0], 0), None);
}

#[test]
fn a_block_inside_a_house_is_wrong_inside_its_own_building_right_and_outside_slow() {
    let house = camp_with(&building_bp("medievaloak", "residence", 1), [20, 64, 20]);
    let inside = house.orders[0].part_pos(0);
    assert_eq!(
        house.site_at(inside),
        Some(Site::Building("residence".into()))
    );
    assert_eq!(house.workstation_verdict(BENCH, inside), Verdict::Wrong);
    assert_eq!(
        house.workstation_verdict(BENCH, [500, 64, 500]),
        Verdict::Outside
    );
    assert!(check_blueprint(&house, &block(BENCH), inside, 0).is_some());
    assert!(check_blueprint(&house, &block(BENCH), [500, 64, 500], 0).is_none());

    let smithy = camp_with(&building_bp("medievaloak", "smith", 1), [20, 64, 20]);
    let inside = smithy.orders[0].part_pos(0);
    assert_eq!(smithy.workstation_verdict(BENCH, inside), Verdict::Right);
    assert!(check_blueprint(&smithy, &block(BENCH), inside, 0).is_none());
    assert!(check_blueprint(
        &smithy,
        &block("foundry_settlements:butcher_table"),
        inside,
        0
    )
    .is_some());
}

#[test]
fn penalty_shows_in_jade_work_time_and_one_notice_for_existing_blocks() {
    let mut camp = camp_with(&building_bp("medievaloak", "residence", 1), [20, 64, 20]);
    let inside = camp.orders[0].part_pos(0);
    assert_eq!(
        camp.workstation_penalty(inside),
        None,
        "not seen by a scan yet"
    );
    camp.rt.production = vec![(inside, BENCH.into()), ([500, 64, 500], BENCH.into())];
    assert_eq!(camp.workstation_ticks(inside, 100), 200);
    assert_eq!(camp.workstation_ticks([500, 64, 500], 100), 200);
    assert_eq!(camp.workstation_ticks([1, 1, 1], 100), 100);
    assert!(camp.workstation_lines(inside)[0]
        .to_english()
        .contains("200%% of the time"));
    camp.notice_misplaced_workstations();
    camp.notice_misplaced_workstations();
    assert_eq!(camp.rt.notices.len(), 1);
    assert!(camp.rt.notices[0]
        .to_english()
        .starts_with("2 production blocks"));
    let saved: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(saved.workstation_notice);
}

#[test]
fn electric_machines_are_ruled_and_slowed_outside() {
    use crate::core::power_machines::{ConsumerKind, ConsumerState, ELECTRIC_FURNACE, ELECTRIC_FURNACE_SMELT_TICKS, ELECTRIC_WORKSHOP, ELECTRIC_WORKSHOP_SPEED_MULT};
    assert!(belongs(ELECTRIC_FURNACE, "smith") && !belongs(ELECTRIC_FURNACE, "residence"));
    assert!(belongs(ELECTRIC_WORKSHOP, "craft") && !belongs(ELECTRIC_WORKSHOP, "residence"));
    assert!(!is_production("foundry_settlements:stirling_generator") && !is_production("minecraft:smoker"));

    let mut furnace = ConsumerState::new(ConsumerKind::ElectricFurnace);
    furnace.stored_eu = 1_000_000;
    let ticks = (1..).find(|_| furnace.advance_smelt(true, 200)).unwrap();
    assert_eq!(ticks, ELECTRIC_FURNACE_SMELT_TICKS * 2);

    let mut camp = camp_with(&building_bp("medievaloak", "residence", 1), [20, 64, 20]);
    let inside = camp.orders[0].part_pos(0);
    camp.rt.production = vec![(inside, ELECTRIC_WORKSHOP.into()), ([500, 64, 500], ELECTRIC_WORKSHOP.into())];
    camp.rt.powered_workshops = vec![inside];
    assert_eq!(camp.workshop_power_bonus(inside, crate::core::Work::Craft), 1.0, "a misplaced workshop gives no bonus");
    camp.rt.powered_workshops = vec![[501, 64, 501]];
    assert_eq!(camp.workshop_power_bonus([501, 64, 501], crate::core::Work::Craft), ELECTRIC_WORKSHOP_SPEED_MULT, "unscanned blocks are not penalised");
}
