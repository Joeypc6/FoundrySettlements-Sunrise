//! The fabrication bench (BN1): recipes' gates, the research chain, the smith's job in the mock world,
//! the window's clicks and the block's files (a child of `tests`, so it shares its mock).

use super::*;
use crate::core::bionics::{self, ADVANCED, BENCH, BIONICS, PROSTHETICS};
use crate::core::fabrication::{MAX_COUNT, Refusal};
use crate::core::jobs::{Action, JobKey};
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::ui::build;
use crate::core::ui::view::Body;
use crate::core::research_tree as rt;

const BENCH_AT: Pos = [3, 64, 3];

fn id(short: &str) -> String {
    format!("foundry_settlements:{short}")
}

fn bench(m: &mut Mock, at: Pos) {
    m.blocks.insert(at, BlockView::Block { id: BENCH.into(), mature: false });
}

/// The materials of `n` pieces of `item`, into the stockpile.
fn materials(m: &mut Mock, item: &str, n: u32) {
    for (i, k) in bionics::find(item).unwrap().ingredients {
        stock(m, i, k * n);
    }
}

/// A camp of `n` colonists who smith and nothing else, with a bench.
fn workshop(n: usize, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    for c in &mut camp.colonists {
        for w in Work::ALL {
            c.priorities.set(w, 0);
        }
        c.priorities.set(Work::Smith, 1);
    }
    bench(m, BENCH_AT);
    camp
}

#[test]
fn efficiencies_match_the_table() {
    for (item, want) in [
        ("peg_leg", 0.6), ("wooden_hand", 0.6), ("simple_prosthetic_arm", 0.5), ("simple_prosthetic_leg", 0.85), ("cochlear_implant", 0.65),
        ("bionic_arm", 1.25), ("bionic_leg", 1.25), ("bionic_eye", 1.25), ("bionic_ear", 1.25), ("bionic_spine", 1.0), ("bionic_heart", 1.25),
        ("bionic_stomach", 1.25), ("advanced_bionic_arm", 1.35), ("advanced_bionic_leg", 1.35), ("advanced_bionic_eye", 1.35),
        ("relic_arm", 1.5), ("relic_leg", 1.5), ("relic_eye", 1.5),
    ] {
        assert_eq!(bionics::efficiency_of(bionics::find(item).unwrap().id), Some(want), "{item}");
    }
}

#[test]
fn each_tier_has_its_research() {
    for d in &bionics::DEFS {
        let want = match d.tier {
            bionics::Tier::Wooden => "",
            bionics::Tier::Simple => PROSTHETICS,
            bionics::Tier::Bionic => BIONICS,
            bionics::Tier::Advanced => ADVANCED,
            // Nothing to research: nobody makes them.
            bionics::Tier::Relic => "",
        };
        assert_eq!(d.research, want, "{}", d.id);
        assert!(d.research.is_empty() || rt::tree().node(d.research).is_some(), "{}: no such node", d.id);
    }
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    assert_eq!(camp.order_part("peg_leg", 1), Ok(1));
    assert_eq!(camp.order_part("wooden_hand", 1), Ok(1));
    for (item, node) in [("simple_prosthetic_arm", PROSTHETICS), ("bionic_arm", BIONICS), ("advanced_bionic_arm", ADVANCED)] {
        assert_eq!(camp.order_part(item, 1), Err(Refusal::NeedsResearch(node)), "{item}");
        camp.research.grant(node);
        assert_eq!(camp.order_part(item, 1), Ok(1), "{item}");
    }
    assert_eq!(Refusal::NeedsResearch(BIONICS).line().to_english(), "Needs the Bionics research first");
}

#[test]
fn the_research_chain_asks_for_its_parents_medicine_and_a_university() {
    let t = rt::tree();
    let node = |id: &str| t.node(id).unwrap();
    assert_eq!(node(PROSTHETICS).parent.as_deref(), Some("foundry/metallurgy"));
    assert_eq!(node(BIONICS).parent.as_deref(), Some(PROSTHETICS));
    assert_eq!(node(BIONICS).research_reqs, vec!["foundry/medicine".to_owned()]);
    assert_eq!(node(ADVANCED).parent.as_deref(), Some(BIONICS));
    assert_eq!(node(ADVANCED).research_reqs, vec!["civilian/hamlet".to_owned()]);
    assert!(node(BIONICS).building_reqs.iter().any(|r| r.buildings == ["university"]));
    assert!(t.node("civilian/hamlet").is_some());
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let why = |camp: &Camp, id: &str| rt::blocked(camp, node(id)).map(|l| l.to_english()).unwrap_or_default();
    assert_eq!(why(&camp, PROSTHETICS), "Needs the Metallurgy research first");
    camp.research.grant(PROSTHETICS);
    assert_eq!(why(&camp, BIONICS), "Needs the Medicine research first");
    camp.research.grant("Medicine");
    assert!(why(&camp, BIONICS).contains("University"), "{}", why(&camp, BIONICS));
}

#[test]
fn orders_add_up_cap_and_come_off() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    assert_eq!(camp.order_part("minecraft:stick", 1), Err(Refusal::Unknown));
    assert_eq!(camp.order_part("peg_leg", 3), Ok(3));
    assert_eq!(camp.order_part(&id("peg_leg"), 100), Ok(MAX_COUNT));
    assert_eq!(camp.order_part("peg_leg", 1), Err(Refusal::Full));
    assert_eq!(camp.fabrication.bills.len(), 1);
    assert_eq!(camp.unorder_part("peg_leg", 10), MAX_COUNT - 10);
    assert_eq!(camp.unorder_part("peg_leg", 99), 0);
    assert!(camp.fabrication.is_empty());
}

#[test]
fn a_smith_makes_the_ordered_part_from_stock_and_stores_it() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    materials(&mut m, "peg_leg", 3);
    camp.order_part("peg_leg", 1).unwrap();
    let made = run(&mut camp, &mut m, 6000, |_, m| in_stock(m, &id("peg_leg")) == 1);
    assert!(made, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
    assert!(camp.fabrication.is_empty(), "the order is counted off");
    let last = camp.recent.made.as_ref().expect("the finished piece is recorded");
    assert_eq!((&last.by, &last.item), (&camp.colonists[0].name, &id("peg_leg")));
    assert!(last.station.is_some(), "{last:?}");
    // One piece's materials, no more.
    assert_eq!((in_stock(&m, "minecraft:stick"), in_stock(&m, "minecraft:leather")), (12, 2));
    assert!(camp.colonists[0].xp.0[Work::Smith.index()] > 0);
    run(&mut camp, &mut m, 1500, |_, _| false);
    assert_eq!(total(&m, &id("peg_leg")), 1);
}

#[test]
fn a_data_only_work_factor_slows_the_bench() {
    let ticks = |rows: std::sync::Arc<materials::MaterialData>| {
        let mut m = Mock::default();
        let mut camp = workshop(1, &mut m);
        m.material_rows = rows;
        materials(&mut m, "peg_leg", 1);
        camp.order_part("peg_leg", 1).unwrap();
        let made = run(&mut camp, &mut m, 6000, |_, m| in_stock(m, &id("peg_leg")) == 1);
        assert!(made, "{}", camp.colonists[0].status);
        m.time
    };
    let first = bionics::find("peg_leg").unwrap().ingredients[0].0;
    let (plain, slow) = (ticks(Default::default()), ticks(super::material_data_tests::mythril(&[first], &[])));
    assert!(slow > plain, "{plain} {slow}");
}

#[test]
fn nothing_is_made_without_a_bench_or_materials_and_a_waiting_order_blocks_no_other() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    m.blocks.remove(&BENCH_AT);
    materials(&mut m, "peg_leg", 1);
    camp.order_part("peg_leg", 1).unwrap();
    run(&mut camp, &mut m, 1500, |_, _| false);
    assert_eq!(total(&m, &id("peg_leg")), 0, "no bench");
    // An order with nothing to make it from stands first in line; the one behind it is still worked.
    camp.research.grant(PROSTHETICS);
    camp.colonists[0].set_skill(Work::Smith, 5);
    camp.fabrication.bills.clear();
    camp.order_part("simple_prosthetic_arm", 1).unwrap();
    camp.order_part("peg_leg", 1).unwrap();
    bench(&mut m, BENCH_AT);
    let made = run(&mut camp, &mut m, 8000, |_, m| in_stock(m, &id("peg_leg")) == 1);
    assert!(made, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
    assert_eq!(camp.fabrication.queued(&id("simple_prosthetic_arm")), 1);
    let arm = bionics::find("simple_prosthetic_arm").unwrap();
    assert_eq!(camp.fabrication_gap(arm, &m.containers[&STOCK]).map(|l| l.to_english()), Some("Waiting for iron ingot".into()));
}

#[test]
fn the_job_waits_for_research_and_for_skill() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    materials(&mut m, "simple_prosthetic_arm", 1);
    let item = id("simple_prosthetic_arm");
    camp.research.grant(PROSTHETICS);
    camp.colonists[0].set_skill(Work::Smith, 5);
    camp.order_part(&item, 1).unwrap();
    // The research gone (an old save, a reset): the standing order is not worked.
    camp.research.done.remove(PROSTHETICS);
    run(&mut camp, &mut m, 2000, |_, _| false);
    assert_eq!(total(&m, &item), 0, "no research, no part");
    camp.research.grant(PROSTHETICS);
    camp.colonists[0].set_skill(Work::Smith, 2);
    run(&mut camp, &mut m, 2000, |_, _| false);
    assert_eq!(total(&m, &item), 0, "skill 2 of 3");
    let arm = bionics::find(&item).unwrap();
    assert_eq!(camp.fabrication_gap(arm, &m.containers[&STOCK]).map(|l| l.to_english()), Some("Needs a smith with skill 3".into()));
    camp.colonists[0].set_skill(Work::Smith, 3);
    let made = run(&mut camp, &mut m, 12000, |_, m| in_stock(m, &item) == 1);
    assert!(made, "{} / {:?}", camp.colonists[0].status, m.containers[&STOCK]);
}

#[test]
fn two_benches_never_make_more_than_was_ordered() {
    let mut m = Mock::default();
    let mut camp = workshop(2, &mut m);
    bench(&mut m, [-3, 64, 3]);
    materials(&mut m, "peg_leg", 4);
    camp.order_part("peg_leg", 1).unwrap();
    run(&mut camp, &mut m, 8000, |_, _| false);
    assert_eq!(total(&m, &id("peg_leg")), 1);
    // Two on order: both benches work at once.
    camp.order_part("peg_leg", 2).unwrap();
    let both = run(&mut camp, &mut m, 8000, |c, _| c.colonists.iter().filter(|x| matches!(x.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Fabricate { .. })))).count() == 2);
    assert!(both, "two smiths, two benches");
    run(&mut camp, &mut m, 8000, |c, _| c.fabrication.is_empty());
    run(&mut camp, &mut m, 600, |_, _| false);
    assert_eq!(total(&m, &id("peg_leg")), 3);
}

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Walls two blocks high on the given sides of the bench at `at`.
fn wall(m: &mut Mock, at: Pos, sides: &[(i32, i32)]) {
    for &(dx, dz) in sides {
        for dy in 0..2 {
            m.blocks.insert([at[0] + dx, at[1] + dy, at[2] + dz], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
}

fn work_cell(c: &Camp) -> Option<Pos> {
    c.colonists[0].task.as_ref()?.stages.iter().find(|s| matches!(s.action, Action::Fabricate { .. })).map(|s| s.at)
}

#[test]
fn a_bench_walled_on_three_sides_is_worked_from_the_fourth() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    wall(&mut m, BENCH_AT, &SIDES[..3]);
    materials(&mut m, "peg_leg", 1);
    camp.order_part("peg_leg", 1).unwrap();
    assert!(run(&mut camp, &mut m, 2000, |c, _| work_cell(c).is_some()), "{}", camp.colonists[0].status);
    assert_eq!(work_cell(&camp), Some([BENCH_AT[0], BENCH_AT[1], BENCH_AT[2] - 1]));
    assert!(run(&mut camp, &mut m, 6000, |_, m| in_stock(m, &id("peg_leg")) == 1), "{}", camp.colonists[0].status);
}

#[test]
fn a_walled_in_bench_says_so_and_nothing_is_carried_back_and_forth() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    wall(&mut m, BENCH_AT, &SIDES);
    materials(&mut m, "peg_leg", 1);
    camp.order_part("peg_leg", 1).unwrap();
    assert!(!run(&mut camp, &mut m, 3000, |_, m| in_stock(m, "minecraft:stick") < 6), "nothing is fetched");
    let peg = bionics::find("peg_leg").unwrap();
    assert_eq!(camp.fabrication_gap(peg, &m.containers[&STOCK]).map(|l| l.to_english()), Some("No room to work at the bench".into()));
    assert!(camp.bench_jade(BENCH_AT).iter().any(|l| l.to_english() == "No room to work at the bench"));
}

#[test]
fn a_bench_no_way_leads_to_is_given_up_after_trying_each_side_with_one_trip() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    materials(&mut m, "peg_leg", 1);
    // Far enough that no side counts as reached from the way there.
    let far = [14, 64, -6];
    m.blocks.remove(&BENCH_AT);
    bench(&mut m, far);
    m.unreachable = SIDES.iter().map(|&(dx, dz)| [far[0] + dx, far[1], far[2] + dz]).collect();
    camp.order_part("peg_leg", 1).unwrap();
    let key = JobKey::Fabricate { bench: far };
    assert!(run(&mut camp, &mut m, 4000, |c, _| c.blocked(&key) == Some(&Reason::NoBenchRoom)), "{} {:?}", camp.colonists[0].status, camp.rt.fails);
    assert!(run(&mut camp, &mut m, 600, |_, m| in_stock(m, "minecraft:stick") == 6), "the inputs go back once");
    assert!(!run(&mut camp, &mut m, 1500, |_, m| in_stock(m, "minecraft:stick") < 6), "and are not fetched again");
    assert!(camp.bench_room_gap().is_some());
}

#[test]
fn a_walled_in_bench_leaves_the_order_to_a_free_one() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    let other = [-3, 64, 3];
    bench(&mut m, other);
    wall(&mut m, BENCH_AT, &SIDES);
    materials(&mut m, "peg_leg", 1);
    camp.order_part("peg_leg", 1).unwrap();
    assert!(run(&mut camp, &mut m, 6000, |_, m| in_stock(m, &id("peg_leg")) == 1), "{}", camp.colonists[0].status);
    assert!(camp.bench_room_gap().is_none());
}

#[test]
fn a_smith_who_strays_during_the_work_is_walked_back() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    materials(&mut m, "peg_leg", 1);
    camp.order_part("peg_leg", 1).unwrap();
    assert!(run(&mut camp, &mut m, 2000, |c, _| c.colonists[0].task.as_ref().is_some_and(|t| t.worked > 30_000)), "{}", camp.colonists[0].status);
    // The villager brain strolls off, well past reach.
    let who = camp.colonists[0].id;
    m.pos.insert(who, [BENCH_AT[0] as f64 + 9.0, 64.0, BENCH_AT[2] as f64]);
    camp.tick(&mut m);
    assert!(camp.colonists[0].task.as_ref().is_some_and(|t| t.worked > 30_000), "{}", camp.colonists[0].status);
    assert!(run(&mut camp, &mut m, 3000, |_, m| in_stock(m, &id("peg_leg")) == 1), "{}", camp.colonists[0].status);
}

#[test]
fn a_silver_floor_tile_costs_seventy_silver_at_the_bench() {
    use crate::core::fabrication::SILVER_TILE;
    use crate::core::silver::SILVER;
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    stock(&mut m, SILVER, 69);
    camp.order_part("silver_tile", 1).unwrap();
    run(&mut camp, &mut m, 3000, |_, _| false);
    assert_eq!((total(&m, SILVER_TILE), total(&m, SILVER)), (0, 69), "69 coins are one short");
    stock(&mut m, SILVER, 31);
    assert!(run(&mut camp, &mut m, 6000, |_, m| in_stock(m, SILVER_TILE) == 1), "{}", camp.colonists[0].status);
    assert_eq!(total(&m, SILVER), 30);
}

#[test]
fn a_withdrawn_order_uses_nothing_up() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    materials(&mut m, "peg_leg", 1);
    camp.order_part("peg_leg", 1).unwrap();
    let working = run(&mut camp, &mut m, 6000, |_, m| in_stock(m, "minecraft:stick") == 0);
    assert!(working, "{}", camp.colonists[0].status);
    camp.unorder_part("peg_leg", 1);
    run(&mut camp, &mut m, 4000, |_, _| false);
    assert_eq!(total(&m, &id("peg_leg")), 0);
    assert_eq!((total(&m, "minecraft:stick"), total(&m, "minecraft:leather")), (6, 1));
}

#[test]
fn the_orders_save_and_old_saves_load() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let old = serde_json::to_string(&camp).unwrap();
    assert!(!old.contains("fabrication"), "no orders, nothing written");
    camp.order_part("peg_leg", 2).unwrap();
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.fabrication, camp.fabrication);
    let loaded: Camp = serde_json::from_str(&old).unwrap();
    assert!(loaded.fabrication.is_empty());
}

#[test]
fn the_window_orders_with_a_left_click_and_takes_off_with_a_right_one() {
    let mut m = Mock::default();
    let mut camp = workshop(1, &mut m);
    let owner = camp.owner;
    let (view, targets) = build::view(&camp, Screen::Bench, owner, &Live::default(), 0).unwrap();
    let Body::Bench(paper) = view.body else { panic!("not the bench window") };
    let texts = crate::core::ui::paper_tests::texts_of(&paper);
    assert!(texts.iter().any(|t| t == "Needs the Bionics research first"), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Peg Leg (") && t.ends_with("%)")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "6 sticks, 1 leather | skill 0"), "{texts:?}");
    let peg = Click::Fabricate { def: 0 };
    assert!(targets.offers(&peg));
    assert_eq!(screens::apply(&mut camp, Screen::Bench, &peg, false), Some(Screen::Bench));
    screens::apply(&mut camp, Screen::Bench, &peg, false);
    assert_eq!(camp.fabrication.queued(&id("peg_leg")), 2);
    screens::apply(&mut camp, Screen::Bench, &peg, true);
    assert_eq!(camp.fabrication.queued(&id("peg_leg")), 1);
    // A locked recipe's click orders nothing (the server checks, whatever the client sends).
    let bionic = bionics::DEFS.iter().position(|d| d.id == id("bionic_arm")).unwrap() as u8;
    screens::apply(&mut camp, Screen::Bench, &Click::Fabricate { def: bionic }, false);
    screens::apply(&mut camp, Screen::Bench, &Click::Fabricate { def: 200 }, false);
    assert_eq!(camp.fabrication.total(), 1);
    // Ordering needs the right to manage crafting orders.
    assert_eq!(screens::click_needs(&peg), Some(crate::core::permissions::Action::ManageBills));
}

#[test]
fn the_bench_block_is_complete() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let json = |p: &str| -> serde_json::Value { serde_json::from_str(&read(p)).unwrap_or_else(|e| panic!("{p}: {e}")) };
    assert_eq!(BENCH, "foundry_settlements:fabrication_bench");
    for p in [
        "data/foundry_settlements/sunrise/block/fabrication_bench.json",
        "data/foundry_settlements/loot_table/blocks/fabrication_bench.json",
        "assets/foundry_settlements/blockstates/fabrication_bench.json",
        "assets/foundry_settlements/items/fabrication_bench.json",
    ] {
        json(p);
    }
    assert_eq!(json("data/foundry_settlements/recipe/fabrication_bench.json")["result"]["id"], BENCH);
    let model = json("assets/foundry_settlements/models/block/fabrication_bench.json");
    for (_, t) in model["textures"].as_object().unwrap() {
        let name = t.as_str().unwrap().rsplit('/').next().unwrap();
        assert!(root.join(format!("assets/foundry_settlements/textures/block/{name}.png")).is_file(), "{name}");
    }
    for list in ["data/foundry_settlements/sunrise/creative_tab/main.json", "data/minecraft/tags/block/mineable/pickaxe.json"] {
        assert!(read(list).contains(BENCH), "{list}");
    }
    for lang in ["en_us", "de_de"] {
        let l = json(&format!("assets/foundry_settlements/lang/{lang}.json"));
        assert!(l.get("block.foundry_settlements.fabrication_bench").is_some(), "{lang}");
        for d in &bionics::DEFS {
            assert!(l.get(format!("item.foundry_settlements.{}", crate::core::short(d.id))).is_some(), "{lang} {}", d.id);
            for (i, _) in d.ingredients {
                assert!(l.get(format!("ui.foundry_settlements.bench_mat_{}", crate::core::short(i))).is_some(), "{lang} {i}");
            }
        }
        for n in 0..crate::engine::guide_pages::PAGES.iter().find(|p| p.0 == "bionics").unwrap().1 {
            assert!(l.get(format!("guide.foundry_settlements.bionics.{n}")).is_some(), "{lang} guide {n}");
        }
    }
}
