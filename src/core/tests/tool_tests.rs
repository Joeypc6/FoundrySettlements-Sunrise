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
