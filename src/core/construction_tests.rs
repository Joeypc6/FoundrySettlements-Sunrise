//! B3-construction: stages, order kinds, priority and claims.

use super::blueprint::{self, Blueprint, Part};
use super::camp::*;
use super::construction::{self, Kind, Stage};
use super::jobs::Detail;
use super::*;

fn part(at: Pos, block: &str) -> Part {
    Part { at, block: block.to_owned(), item: block.to_owned(), facing: None, props: vec![] }
}

/// An order of the given blocks at [0, 64, 0]; the parts are in the given order.
fn order_of(camp: &mut Camp, parts: &[(Pos, &str)]) -> BuildOrder {
    let bp = Blueprint { name: "test".into(), parts: parts.iter().map(|(at, b)| part(*at, b)).collect(), style: None, graves: Vec::new(), volume: None };
    let id = camp.add_order(bp, [0, 64, 0], 0, None).unwrap();
    camp.orders.iter().find(|o| o.id == id).unwrap().clone()
}

fn place_jobs(camp: &Camp) -> Vec<(Pos, String)> {
    camp.rt.board.iter().filter_map(|j| if let Detail::Place { pos, block, .. } = &j.detail { Some((*pos, block.clone())) } else { None }).collect()
}

fn fill(m: &mut Mock, o: &BuildOrder, only: impl Fn(usize) -> bool) {
    for i in 0..o.blueprint.parts.len() {
        if only(i) {
            m.blocks.insert(o.part_pos(i), BlockView::Block { id: o.blueprint.parts[i].block.clone(), mature: false });
        }
    }
}

const STONE: &str = "minecraft:stone";
const TORCH: &str = "minecraft:wall_torch";

#[test]
fn classify_reads_the_stage_table() {
    use construction::{Class, classify};
    assert_eq!(classify("minecraft:oak_planks"), Class::Solid);
    assert_eq!(classify("minecraft:oak_door"), Class::NonSolid);
    assert_eq!(classify("minecraft:soul_torch"), Class::NonSolid);
    assert_eq!(classify("minecraft:ladder"), Class::NonSolid);
    assert_eq!(classify("minecraft:red_bed"), Class::Decor);
    assert_eq!(classify("minecraft:potted_poppy"), Class::Decor);
    assert_eq!(classify("minecraft:sand"), Class::WeakSolid);
    assert_eq!(classify("minecraft:black_concrete_powder"), Class::WeakSolid);
    assert_eq!(classify("minecraft:oak_fence"), Class::Solid);
}

#[test]
fn torches_doors_and_ladders_wait_until_solids_are_done() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    // Non-solids first in the importer's order: they must still wait.
    let mut parts = vec![([0, 1, 0], TORCH), ([1, 1, 0], "minecraft:oak_door"), ([2, 1, 0], "minecraft:ladder")];
    for x in 0..8 {
        parts.push(([x, 0, 1], STONE));
    }
    let o = order_of(&mut camp, &parts);
    camp.tick(&mut m);
    let jobs = place_jobs(&camp);
    assert!(!jobs.is_empty());
    assert!(jobs.iter().all(|(_, b)| b == STONE), "{jobs:?}");
    assert_eq!(camp.orders[0].stage, Stage::Solid);
    // The solids stand: now the attached blocks go up.
    fill(&mut m, &o, |i| i >= 3);
    camp.rt.last_plan = None;
    camp.tick(&mut m);
    let jobs = place_jobs(&camp);
    assert_eq!(jobs.len(), 3, "{jobs:?}");
    assert!(jobs.iter().all(|(_, b)| b != STONE));
    assert_eq!(camp.orders[0].stage, Stage::NonSolid);
}

#[test]
fn sand_goes_last_in_solid_and_bottom_up() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let o = order_of(&mut camp, &[([0, 3, 0], "minecraft:sand"), ([1, 0, 0], STONE), ([2, 1, 0], "minecraft:sand"), ([3, 2, 0], STONE), ([4, 2, 0], "minecraft:gravel")]);
    let open: Vec<usize> = (0..5).collect();
    let v = construction::visible_parts(&o, &open, false);
    assert_eq!(v, vec![1, 3, 2, 4, 0], "stone, then sand/gravel by height");
}

#[test]
fn stage_does_not_advance_while_a_part_is_open() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let o = order_of(&mut camp, &[([0, 0, 0], STONE), ([1, 0, 0], TORCH), ([2, 0, 0], "minecraft:red_bed")]);
    assert_eq!(construction::current_stage(&o, &[0, 1, 2]), Some(Stage::Solid));
    assert_eq!(construction::next_stage(&o, &[0, 1, 2]), Some(Stage::NonSolid));
    assert_eq!(construction::current_stage(&o, &[1, 2]), Some(Stage::NonSolid));
    assert_eq!(construction::current_stage(&o, &[2]), Some(Stage::Decor));
    assert_eq!(construction::current_stage(&o, &[]), None);
    // A block broken later pulls the order back to the solid stage.
    assert_eq!(construction::current_stage(&o, &[0, 2]), Some(Stage::Solid));
    assert_eq!(construction::visible_parts(&o, &[1, 2], false), vec![1]);
}

#[test]
fn old_saves_start_at_solid() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let o = order_of(&mut camp, &[([0, 0, 0], STONE)]);
    let mut v = serde_json::to_value(&o).unwrap();
    for k in ["stage", "kind", "priority", "claimed_by", "claimed_hut"] {
        v.as_object_mut().unwrap().remove(k);
    }
    let old: BuildOrder = serde_json::from_value(v).unwrap();
    assert_eq!((old.stage, old.kind, old.priority, old.claimed_by, old.claimed_hut), (Stage::Solid, Kind::Build, 0, None, None));
}

/// A finished hut with every block standing.
fn built_hut(camp: &mut Camp, m: &mut Mock) -> (u32, BuildOrder) {
    let id = camp.place_order(blueprint::hut(Work::Farm, 1), [0, 64, 0], 0, None, &[], None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    fill(m, &o, |_| true);
    assert!(camp.finish_order(id, 1));
    (camp.workplaces[0].id, o)
}

#[test]
fn repair_replaces_only_missing_parts() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let (wid, o) = built_hut(&mut camp, &mut m);
    let solid: Vec<usize> = (0..o.blueprint.parts.len()).filter(|&i| construction::classify(&o.blueprint.parts[i].block) == construction::Class::Solid).take(3).collect();
    for &i in &solid {
        m.blocks.remove(&o.part_pos(i));
    }
    let id = camp.repair(wid, None, |_, _, _| None).unwrap();
    assert_eq!(camp.orders.iter().find(|o| o.id == id).unwrap().kind, Kind::Repair);
    camp.tick(&mut m);
    let jobs = place_jobs(&camp);
    let mut want: Vec<Pos> = solid.iter().map(|&i| o.part_pos(i)).collect();
    want.sort();
    let mut got: Vec<Pos> = jobs.iter().map(|j| j.0).collect();
    got.sort();
    assert_eq!(got, want);
    assert!(!camp.rt.board.iter().any(|j| matches!(j.detail, Detail::Clear { .. })), "a repair clears nothing");
    // A second order at the same hut is refused while it is open.
    assert!(camp.repair(wid, None, |_, _, _| None).is_err());
}

#[test]
fn remove_clears_top_down_and_deletes_the_workplace_and_refunds_half() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let (wid, o) = built_hut(&mut camp, &mut m);
    camp.hire(camp.colonists[0].id, Work::Farm).unwrap();
    camp.hire_at(camp.colonists[0].id, wid).unwrap();
    let id = camp.remove_building(wid, None, |_, _, _| None).unwrap();
    assert_eq!(camp.orders.iter().find(|o| o.id == id).unwrap().kind, Kind::Remove);
    assert!(run(&mut camp, &mut m, 60_000, |c, _| c.orders.iter().find(|o| o.id == id).unwrap().done));
    let ys: Vec<i32> = m.broken.iter().map(|p| p[1]).collect();
    assert_eq!(ys.first(), ys.iter().max(), "the top layer goes first");
    // Top-down within the job window: a block never goes while a window's worth of higher ones stand.
    assert!(ys.iter().enumerate().all(|(k, y)| ys[k + 1..].iter().filter(|later| *later > y).count() < PLACE_WINDOW), "{ys:?}");
    assert!(camp.workplaces.is_empty(), "the workplace is deleted");
    assert!(camp.colonists[0].workplace.is_none() && camp.colonists[0].hired.is_none(), "its workers are let go");
    for i in 0..o.blueprint.parts.len() {
        let p = o.part_pos(i);
        // FILTH-FL2: a removed block may leave rubble.
        assert!(m.block(p) == BlockView::Air || m.filth_at(p).is_some_and(|f| f.0 == crate::core::filth::Kind::Rubble), "{p:?}");
    }
    // Half the bill comes back (rounded down), paid to the stockpile or spilled.
    let want: Counts = o.blueprint.bill().into_iter().map(|(k, n)| (k, n / 2)).filter(|x| x.1 > 0).collect();
    assert_eq!(construction::refund(&o), want);
    assert!(!want.is_empty());
}

#[test]
fn remove_stages_a_pickaxe_for_rock_and_leaves_other_blocks_barehanded() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let o = order_of(&mut camp, &[([0, 0, 0], "minecraft:stone"), ([1, 0, 0], "minecraft:oak_planks")]);
    camp.orders[0].kind = Kind::Remove;
    fill(&mut m, &o, |_| true);
    let mut board = Vec::new();
    camp.plan_remove(0, &m, &mut board, 1);
    let clears: Vec<_> = board.iter().filter_map(|job| match &job.detail {
        Detail::Clear { tool } => Some((job.at, *tool)),
        _ => None,
    }).collect();
    let uses_tool = clears.iter().any(|(at, tool)| {
        o.blueprint.parts.iter().enumerate().any(|(i, part)| {
            o.part_pos(i) == *at
                && super::site::dug_with(&part.block) == Some(ToolKind::Pickaxe)
                && *tool == Some(ToolKind::Pickaxe)
        })
    });
    let barehanded = clears.iter().any(|(at, tool)| {
        o.blueprint.parts.iter().enumerate().any(|(i, part)| {
            o.part_pos(i) == *at && super::site::dug_with(&part.block).is_none() && tool.is_none()
        })
    });
    assert!(uses_tool, "{clears:?}");
    assert!(barehanded, "{clears:?}");
}

#[test]
fn finishing_a_remove_order_queues_the_refund() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let (wid, o) = built_hut(&mut camp, &mut m);
    let id = camp.remove_building(wid, None, |_, _, _| None).unwrap();
    assert!(camp.finish_order(id, 2));
    assert_eq!(camp.rt.refunds, construction::refund(&o));
    assert!(camp.workplaces.is_empty());
}

#[test]
fn highest_priority_unclaimed_order_is_picked() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let a = camp.recruit(1, "A", 0).unwrap();
    let b = camp.recruit(2, "B", 0).unwrap();
    let ids: Vec<u32> = (0..3).map(|k| camp.add_order(Blueprint { name: "t".into(), parts: vec![part([0, 0, 0], STONE)], style: None, graves: Vec::new(), volume: None }, [k * 200, 64, 0], 0, None).unwrap()).collect();
    assert_eq!(construction::pick_order(&camp.orders, a), Some(0), "ties go to the oldest");
    assert_eq!(camp.set_priority(ids[1], 3).unwrap(), 3);
    assert_eq!(camp.set_priority(ids[2], 3).unwrap(), 3);
    assert_eq!(construction::pick_order(&camp.orders, a), Some(1), "highest, then oldest");
    camp.orders[1].claimed_by = Some(b);
    assert_eq!(construction::pick_order(&camp.orders, a), Some(2), "a claimed order is not available");
    assert_eq!(construction::pick_order(&camp.orders, b), Some(1), "its own claim is");
    // Urgent ranks as 100 and the list clamps to -9..=99.
    camp.orders[0].urgent = true;
    assert_eq!(construction::pick_order(&camp.orders, a), Some(0));
    assert_eq!(camp.set_priority(ids[2], 1000).unwrap(), 99);
    assert_eq!(camp.set_priority(ids[2], -50).unwrap(), -9);
    assert!(camp.set_priority(9999, 1).is_err());
}

#[test]
fn same_hut_builders_can_share_an_order_and_stale_claims_are_released() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    let o = order_of(&mut camp, &[([0, 0, 0], STONE)]);
    camp.orders[0].claimed_by = Some(a);
    camp.colonists[0].priorities.set(Work::Build, 1);
    camp.colonists[1].priorities.set(Work::Build, 1);
    camp.orders[0].claimed_hut = None;
    camp.colonists[0].workplace = None;
    camp.colonists[1].workplace = None;
    // Builders at the same hut can share the order's open block jobs.
    camp.tick(&mut m);
    let job = camp.rt.board.iter().find(|j| matches!(j.detail, Detail::Place { .. })).cloned().unwrap();
    assert!(camp.claim_allows(&camp.colonists[0], &job));
    assert!(camp.claim_allows(&camp.colonists[1], &job));
    camp.colonists[1].workplace = Some(42);
    assert!(!camp.claim_allows(&camp.colonists[1], &job));
    camp.colonists[1].workplace = None;
    camp.remove(a);
    camp.release_stale_claims();
    assert_eq!(camp.orders.iter().find(|x| x.id == o.id).unwrap().claimed_by, None);
    assert!(camp.claim_allows(&camp.colonists[0], &job));
    assert_eq!(camp.colonists[0].id, b);
}

#[test]
fn a_builder_claims_the_order_it_starts() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let o = order_of(&mut camp, &[([2, 0, 0], STONE)]);
    m.cargo.entry(camp.colonists[0].id).or_default().insert(STONE.into(), 4);
    assert!(run(&mut camp, &mut m, 400, |c, _| c.orders[0].claimed_by.is_some()));
    assert_eq!(camp.orders[0].claimed_by, Some(camp.colonists[0].id));
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.orders.iter().find(|x| x.id == o.id).unwrap().done));
    // Done: the claim is let go on the next plan.
    camp.rt.last_plan = None;
    camp.tick(&mut m);
    assert_eq!(camp.orders[0].claimed_by, None);
}

#[test]
fn place_time_uses_block_place_speed_level() {
    assert_eq!(construction::place_time(30, 0.0), 30);
    assert_eq!(construction::place_time(30, 0.5), 20, "effect 0.5 gives 2/3 of the base time");
    assert_eq!(construction::place_time(30, 1.0), 15);
    assert_eq!(construction::place_time(1, 2.0), 1, "never below one tick");
    assert_eq!(construction::break_time(10, 1.0), 5);
}

#[test]
fn builder_mode_manual_ignores_stages() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let o = order_of(&mut camp, &[([0, 1, 0], TORCH), ([1, 0, 0], STONE)]);
    assert_eq!(construction::visible_parts(&o, &[0, 1], false), vec![1]);
    assert_eq!(construction::visible_parts(&o, &[0, 1], true), vec![0, 1], "manual: the importer's order, no stages");
    // The hut setting turns it on.
    camp.orders[0].claimed_hut = Some(5);
    assert!(!camp.builder_manual(&camp.orders[0]));
    camp.modules.settings.entry(5).or_default().insert("builder_mode".into(), "manual".into());
    assert!(!camp.builder_manual(&camp.orders[0]), "a stored Manual counts as Automatic until BUILDER_MODE is researched");
    camp.research.grant(crate::core::research_tree::tree().nodes.iter().find(|n| n.effects.iter().any(|e| e.id == "minecolonies:effects/buildermodeunlock")).unwrap().id.as_str());
    assert!(camp.builder_manual(&camp.orders[0]));
    camp.tick(&mut m);
    assert_eq!(place_jobs(&camp).len(), 2, "both parts are on the board in manual mode");
}

#[test]
fn order_report_names_kind_stage_priority_and_builder() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let o = order_of(&mut camp, &[([0, 0, 0], STONE), ([1, 0, 0], TORCH)]);
    camp.set_priority(o.id, 2).unwrap();
    camp.tick(&mut m);
    let lines: Vec<String> = camp.order_report(o.id, &m).iter().map(|l| l.to_english()).collect();
    assert!(lines[1].contains("Build") && lines[1].contains("Solid") && lines[1].contains("priority 2") && lines[1].contains("waiting for a builder"), "{lines:?}");
}

#[test]
fn a_block_the_builder_sets_directly_makes_its_place_sound() {
    use construction::{Placing, put_block};
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [0.5, 64.0, 0.5]);
    const STAIRS: &str = "minecraft:oak_stairs";
    for item in [STAIRS, STONE] {
        add(m.cargo.entry(id).or_default(), item, 2);
    }
    let set = |pos, item| Placing { pos, item, block: item, yaw: None, props: &[] };
    put_block(&mut m, id, true, &set([2, 64, 0], STAIRS)).unwrap();
    assert_eq!(m.sounds, vec![[2, 64, 0]]);
    // Already standing: nothing placed, nothing heard.
    put_block(&mut m, id, true, &set([2, 64, 0], STAIRS)).unwrap();
    assert_eq!(m.sounds.len(), 1);
    // A clicked-in block plays through the click itself: no second sound.
    m.blocks.insert([1, 63, 0], BlockView::Block { id: STONE.into(), mature: false });
    put_block(&mut m, id, true, &set([1, 64, 0], STONE)).unwrap();
    assert!(!m.direct.iter().any(|d| d.0 == [1, 64, 0]), "clicked in");
    assert_eq!(m.sounds.len(), 1);
    // One the click can't do (out of reach) is set directly and heard.
    put_block(&mut m, id, true, &set([30, 70, 0], STONE)).unwrap();
    assert_eq!(m.sounds.last(), Some(&[30, 70, 0]));
    // Refused land: silent.
    m.protected.push([3, 64, 0]);
    assert!(put_block(&mut m, id, true, &set([3, 64, 0], STAIRS)).is_err());
    assert_eq!(m.sounds.len(), 2);
}

#[test]
fn the_place_sound_is_as_loud_and_high_as_vanillas_block_item() {
    // Stone: volume 1, pitch 1 -> 1.0 / 0.8, heard within 16 blocks.
    assert_eq!(construction::place_sound_levels(1.0, 1.0), (1.0, 0.8));
    // A quieter sound type stays quieter.
    let (volume, pitch) = construction::place_sound_levels(0.3, 1.0);
    assert!((volume - 0.65).abs() < 1e-6 && (pitch - 0.8).abs() < 1e-6, "{volume} {pitch}");
}
