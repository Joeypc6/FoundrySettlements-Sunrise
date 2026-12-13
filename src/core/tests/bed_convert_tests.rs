use super::*;
use super::super::blueprint::Part;

fn vanilla_pair(m: &mut Mock, foot: Pos) -> Pos {
    let head = [foot[0], foot[1], foot[2] + 1];
    for (p, part) in [(foot, "foot"), (head, "head")] {
        block(m, p, "minecraft:red_bed");
        m.props.insert((p, "part".into()), part.into());
        m.props.insert((p, "facing".into()), "south".into());
        m.props.insert((p, "occupied".into()), "false".into());
    }
    head
}

fn old_house(camp: &mut Camp, foot: Pos) {
    let mut bp = Blueprint::named("workshop").unwrap();
    bp.parts.retain(|p| !is_bed(&p.block));
    for (dz, part) in [(0, "foot"), (1, "head")] {
        let _ = part;
        bp.parts.push(Part { at: [foot[0], foot[1] - 64, foot[2] + dz], block: "minecraft:red_bed".into(), item: "minecraft:red_bed".into(), facing: Some(0), props: vec![] });
    }
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    camp.orders[0].done = true;
}

fn is_bed(id: &str) -> bool {
    id.ends_with("_bed")
}

#[test]
fn a_finished_old_house_converts_its_beds_in_place_and_the_claim_survives() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    let head = vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    camp.colonists[0].bed = Some(head);
    camp.scan(&m);
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
    for (p, part) in [(foot, "foot"), (head, "head")] {
        assert_eq!(m.block(p).id(), Some("foundry_settlements:single_bed"));
        assert_eq!(m.property(p, "part").as_deref(), Some(part));
        assert_eq!(m.property(p, "facing").as_deref(), Some("south"));
    }
    assert!(camp.orders[0].blueprint.parts.iter().all(|p| !is_bed(&p.block) || p.block == "foundry_settlements:single_bed"));
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    camp.scan(&m);
    assert!(camp.rt.home_beds.contains(&head));
    assert!(camp.plan_sleep(0, 0).is_some());
    assert_eq!(camp.colonists[0].bed, Some(head));
}

#[test]
fn a_slept_in_bed_waits_and_a_player_bed_outside_a_building_is_left_alone() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    let head = vanilla_pair(&mut m, foot);
    let own = vanilla_pair(&mut m, [8, 64, 8]);
    old_house(&mut camp, foot);
    m.props.insert((head, "occupied".into()), "true".into());
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    assert_eq!(m.block(head).id(), Some("minecraft:red_bed"));
    m.props.insert((head, "occupied".into()), "false".into());
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
    assert_eq!(m.block(own).id(), Some("minecraft:red_bed"));
    camp.scan(&m);
    assert!(!camp.rt.home_beds.iter().any(|b| manhattan(*b, own) <= 1), "a player's vanilla bed in the claim is nobody's home");
    assert_eq!(m.block(own).id(), Some("minecraft:red_bed"));
}

#[test]
fn a_bed_waiting_for_conversion_keeps_its_owner_who_then_follows_the_head() {
    let mut m = Mock {
        allow_restore: true,
        ..Default::default()
    };
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    let head = vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    camp.colonists[0].bed = Some(foot);
    camp.scan(&m);
    assert!(!camp.rt.home_beds.contains(&foot) && !camp.rt.home_beds.contains(&head));
    assert!(camp.plan_sleep(0, 0).is_some());
    assert_eq!(camp.colonists[0].bed, Some(foot));
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
    camp.scan(&m);
    assert!(camp.plan_sleep(0, 0).is_some());
    assert_eq!(camp.colonists[0].bed, Some(head));
}

#[test]
fn a_bed_of_an_unfinished_building_is_converted_too_and_the_camp_still_loads() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    camp.orders[0].done = false;
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
    assert_eq!(m.block(foot).id(), Some("foundry_settlements:single_bed"));
    let loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(loaded.orders.len(), 1);
}

#[test]
fn a_claim_on_the_foot_moves_to_the_head_and_a_sleeper_keeps_the_old_bed_until_morning() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(2, &mut m);
    let foot = [2, 64, 2];
    let head = vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    camp.colonists[0].bed = Some(foot);
    camp.colonists[0].asleep = true;
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    assert_eq!(m.block(foot).id(), Some("minecraft:red_bed"));
    assert_eq!(camp.colonists[0].bed, Some(foot));
    camp.colonists[0].asleep = false;
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
    assert_eq!(camp.colonists[0].bed, Some(head));
    camp.scan(&m);
    assert!(camp.plan_sleep(0, 0).is_some());
    assert_eq!(camp.colonists[0].bed, Some(head));
}

#[test]
fn a_colonist_walking_to_the_bed_also_holds_the_conversion_back() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    let head = vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    camp.colonists[0].task = Some(Task::new(TaskKind::Sleep, vec![jobs::Stage::new(head, jobs::Action::Sleep { bed: head })], vec![], 0));
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    camp.colonists[0].task = None;
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
}

#[test]
fn a_neighbouring_claim_is_not_moved_and_a_second_claim_on_one_bed_is_dropped() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(2, &mut m);
    let foot = [2, 64, 2];
    let head = vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    let next = [3, 64, 3];
    camp.colonists[0].bed = Some(next);
    camp.colonists[1].bed = Some(foot);
    assert_eq!(camp.convert_vanilla_beds(&mut m), 1);
    assert_eq!(camp.colonists[0].bed, Some(next));
    assert_eq!(camp.colonists[1].bed, Some(head));
    let mut other = camp_with(2, &mut m);
    old_house(&mut other, foot);
    m.blocks.clear();
    vanilla_pair(&mut m, foot);
    other.colonists[0].bed = Some(head);
    other.colonists[1].bed = Some(foot);
    assert_eq!(other.convert_vanilla_beds(&mut m), 1);
    assert_eq!((other.colonists[0].bed, other.colonists[1].bed), (Some(head), None));
}

#[test]
fn an_order_not_built_yet_and_a_lone_half_are_renamed_without_a_bed_in_the_world() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(1, &mut m);
    old_house(&mut camp, [2, 64, 2]);
    camp.orders[0].done = false;
    block(&mut m, [2, 64, 2], "minecraft:stone");
    block(&mut m, [2, 64, 3], "minecraft:stone");
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    assert!(camp.orders[0].blueprint.parts.iter().all(|p| !is_bed(&p.block) || p.block == "foundry_settlements:single_bed"));
    let mut lone = camp_with(1, &mut m);
    old_house(&mut lone, [2, 64, 2]);
    block(&mut m, [2, 64, 2], "minecraft:red_bed");
    m.props.insert(([2, 64, 2], "part".into()), "foot".into());
    m.props.insert(([2, 64, 2], "facing".into()), "south".into());
    block(&mut m, [2, 64, 3], "minecraft:air");
    assert_eq!(lone.convert_vanilla_beds(&mut m), 0);
    assert!(lone.orders[0].blueprint.parts.iter().all(|p| !is_bed(&p.block) || p.block == "foundry_settlements:single_bed"));
}

#[test]
fn a_world_that_refuses_the_write_keeps_the_old_names_for_next_time() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let foot = [2, 64, 2];
    vanilla_pair(&mut m, foot);
    old_house(&mut camp, foot);
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    assert!(camp.orders[0].blueprint.parts.iter().any(|p| p.block == "minecraft:red_bed"), "a refused write is retried");
}

#[test]
fn no_shipped_blueprint_places_a_vanilla_bed() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "json") { out.push(p) }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_blueprints");
    let mut files = Vec::new();
    walk(&root, &mut files);
    assert!(files.len() > 1000);
    let mut beds = 0;
    for f in files {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        for entry in v["palette"].as_array().into_iter().flatten() {
            for id in [entry[0].as_str(), entry[2].as_str()].into_iter().flatten() {
                assert!(!(id.starts_with("minecraft:") && id.ends_with("_bed")), "{}: {id}", f.display());
                beds += usize::from(id == "foundry_settlements:single_bed");
            }
        }
    }
    assert!(beds > 100);
}

#[test]
fn the_mods_own_beds_of_every_kind_are_never_converted() {
    let mut m = Mock { allow_restore: true, ..Default::default() };
    let mut camp = camp_with(1, &mut m);
    let mut bp = Blueprint::named("workshop").unwrap();
    bp.parts.retain(|p| !is_bed(&p.block));
    let ids = ["foundry_settlements:single_bed", "foundry_settlements:bedroll", "foundry_settlements:sleeping_spot", "foundry_settlements:double_bedroll_left", "foundry_settlements:royal_bed_right"];
    for (k, id) in ids.iter().enumerate() {
        block(&mut m, [2 + k as i32, 64, 2], id);
        bp.parts.push(Part { at: [2 + k as i32, 0, 2], block: (*id).into(), item: (*id).into(), facing: Some(0), props: vec![] });
    }
    camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    camp.orders[0].done = true;
    assert_eq!(camp.convert_vanilla_beds(&mut m), 0);
    for (k, id) in ids.iter().enumerate() {
        assert_eq!(m.block([2 + k as i32, 64, 2]).id(), Some(*id));
    }
}

#[test]
fn a_two_part_bed_in_a_house_converts_whole_in_every_facing_and_either_part_order() {
    for (facing, step) in [("south", [0, 1]), ("north", [0, -1]), ("east", [1, 0]), ("west", [-1, 0])] {
        for head_first in [false, true] {
            let mut m = Mock { allow_restore: true, ..Default::default() };
            let mut camp = camp_with(1, &mut m);
            let foot = [6, 64, 6];
            let head = [foot[0] + step[0], 64, foot[2] + step[1]];
            for (p, part) in [(foot, "foot"), (head, "head")] {
                block(&mut m, p, "minecraft:white_bed");
                m.props.insert((p, "part".into()), part.into());
                m.props.insert((p, "facing".into()), facing.into());
                m.props.insert((p, "occupied".into()), "false".into());
            }
            let mut bp = Blueprint::named("workshop").unwrap();
            bp.parts.retain(|p| !is_bed(&p.block));
            let mut halves = [foot, head];
            if head_first { halves.reverse(); }
            for p in halves {
                bp.parts.push(Part { at: [p[0], p[1] - 64, p[2]], block: "minecraft:white_bed".into(), item: "minecraft:white_bed".into(), facing: Some(0), props: vec![] });
            }
            camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
            camp.orders[0].done = true;
            assert_eq!(camp.convert_vanilla_beds(&mut m), 1, "{facing} head_first={head_first}");
            for (p, part) in [(foot, "foot"), (head, "head")] {
                assert_eq!(m.block(p).id(), Some("foundry_settlements:single_bed"), "{facing} {part}");
                assert_eq!(m.property(p, "part").as_deref(), Some(part));
                assert_eq!(m.property(p, "facing").as_deref(), Some(facing));
            }
        }
    }
}
