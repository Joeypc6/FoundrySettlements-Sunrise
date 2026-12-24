use super::*;

fn dig_ticks_with(tool: &str) -> u32 {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    block(&mut m, [3, 64, 3], "minecraft:stone");
    stock(&mut m, tool, 1);
    camp.add_zone(ZoneKind::Mine, [3, 64, 3], [3, 64, 3]).unwrap();
    let mut n = 0;
    while m.broken.is_empty() && n < 3000 {
        camp.tick(&mut m);
        m.advance();
        n += 1;
    }
    assert!(!m.broken.is_empty(), "{tool} never dug it: {}", camp.colonists[0].status);
    n
}

#[test]
fn a_mine_job_digs_at_the_pace_of_the_pickaxe_in_hand() {
    let (wood, diamond) = (dig_ticks_with("minecraft:wooden_pickaxe"), dig_ticks_with("minecraft:diamond_pickaxe"));
    assert!(wood >= diamond + 10, "wooden {wood} ticks, diamond {diamond} ticks");
}

#[test]
fn felling_goes_on_with_a_spare_axe_after_one_breaks() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    for y in 65..68 {
        block(&mut m, [3, y, 3], "minecraft:oak_log");
    }
    m.cargo.entry(id).or_default().insert("minecraft:stone_axe".into(), 1);
    camp.felled(id, [3, 64, 3], "minecraft:oak_log", &mut m, Some("minecraft:iron_axe"));
    assert_eq!(m.broken.len(), 3, "the trunk came down");
    assert_eq!(m.equipment[&id].get(&Slot::MainHand).map(String::as_str), Some("minecraft:stone_axe"));
}

#[test]
fn felling_stops_when_no_axe_is_left() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    block(&mut m, [3, 65, 3], "minecraft:oak_log");
    camp.felled(id, [3, 64, 3], "minecraft:oak_log", &mut m, Some("minecraft:iron_axe"));
    assert!(m.broken.is_empty());
}

#[test]
fn a_tool_is_fetched_from_a_colony_chest_outside_the_stockpile() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let chest = [5, 64, 5];
    block(&mut m, chest, "minecraft:chest");
    m.containers.insert(chest, Counts::from([("minecraft:iron_pickaxe".to_owned(), 1)]));
    camp.colony_chests.known.insert(chest);
    let found = camp.source_where(&m, chest, |k| ToolKind::Pickaxe.matches(k));
    assert_eq!(found, Some((chest, "minecraft:iron_pickaxe".to_owned())));
}

#[test]
fn stone_waits_for_the_right_tool_and_a_shovel_is_not_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    block(&mut m, [3, 64, 3], "minecraft:stone");
    stock(&mut m, "minecraft:iron_shovel", 1);
    camp.add_zone(ZoneKind::Mine, [3, 64, 3], [3, 64, 3]).unwrap();
    run(&mut camp, &mut m, 600, |_, _| false);
    assert!(m.broken.is_empty(), "a shovel dug stone");
    stock(&mut m, "minecraft:iron_pickaxe", 1);
    assert!(run(&mut camp, &mut m, 4000, |_, m| !m.broken.is_empty()), "{}", camp.colonists[0].status);
}

#[test]
fn the_colonist_switches_to_the_tool_the_work_needs() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:iron_shovel".into());
    m.cargo.entry(id).or_default().insert("minecraft:iron_pickaxe".into(), 1);
    assert_eq!(camp.ready_tool(id, &mut m, ToolKind::Pickaxe).as_deref(), Ok("minecraft:iron_pickaxe"));
    assert_eq!(m.equipment[&id].get(&Slot::MainHand).map(String::as_str), Some("minecraft:iron_pickaxe"));
}

#[test]
fn a_tier_above_wood_is_asked_of_axes_too() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.cargo.entry(id).or_default().insert("minecraft:stone_axe".into(), 1);
    let iron = crate::core::ores::ToolTier::Iron;
    assert!(camp.ready_tool_tier(id, &mut m, ToolKind::Axe, iron, "minecraft:oak_log").is_err());
    m.cargo.entry(id).or_default().insert("minecraft:iron_axe".into(), 1);
    assert_eq!(camp.ready_tool_tier(id, &mut m, ToolKind::Axe, iron, "minecraft:oak_log").as_deref(), Ok("minecraft:iron_axe"));
}

#[test]
fn a_broken_pickaxe_is_replaced_from_stock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    block(&mut m, [3, 64, 3], "minecraft:stone");
    block(&mut m, [4, 64, 3], "minecraft:stone");
    stock(&mut m, "minecraft:iron_pickaxe", 2);
    camp.add_zone(ZoneKind::Mine, [3, 64, 3], [4, 64, 3]).unwrap();
    assert!(run(&mut camp, &mut m, 4000, |_, m| m.broken.len() == 1), "{}", camp.colonists[0].status);
    m.equipment.entry(id).or_default().remove(&Slot::MainHand);
    m.cargo.entry(id).or_default().remove("minecraft:iron_pickaxe");
    assert!(run(&mut camp, &mut m, 8000, |_, m| m.broken.len() == 2), "{}", camp.colonists[0].status);
    assert_eq!(in_stock(&m, "minecraft:iron_pickaxe"), 0);
}

#[test]
fn a_refused_block_order_names_its_reason_by_lang_key() {
    use crate::core::jobs::BlockOrderKind;
    use crate::core::line::Arg;
    let why = |result: Result<u32, Reason>| match result.unwrap_err().line().args.first() {
        Some(Arg::Line(reason)) => reason.key,
        _ => "",
    };
    let brk = |id: &str| BlockOrderKind::Break { expect: id.into() };
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    block(&mut m, [3, 64, 3], "minecraft:stone");
    camp.add_block_order(&m, 7, [3, 64, 3], brk("minecraft:stone")).unwrap();
    assert_eq!(why(camp.add_block_order(&m, 7, [3, 64, 3], brk("minecraft:stone"))), "status.foundry_settlements.why_already_ordered");
    assert_eq!(why(camp.add_block_order(&m, 7, [4, 64, 3], brk("minecraft:bedrock"))), "status.foundry_settlements.why_cannot_break");
    assert_eq!(why(camp.add_block_order(&m, 7, STOCK, brk("minecraft:chest"))), "status.foundry_settlements.why_part_of_colony");
    camp.add_zone(ZoneKind::Restricted, [5, 64, 5], [5, 64, 5]).unwrap();
    assert_eq!(why(camp.add_block_order(&m, 7, [5, 64, 5], brk("minecraft:stone"))), "status.foundry_settlements.why_restricted");
}
