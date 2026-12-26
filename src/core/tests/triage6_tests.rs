//! PC round 109a: the failures reproduced against the Mock, with walkers that keep to the ground.

use super::*;
use crate::core::blueprint::Blueprint;
use crate::core::camp::Camp;

const LUMBER1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/lumber1.json");
const ORIGIN: Pos = [0, 100, 30];

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.to_owned(), mature: false }
}

/// The tester's flat site (flattened up to z = 30) with the world's own hill and trees north of it.
fn pc_site(m: &mut Mock) {
    for x in -20..=20 {
        for z in 12..=44 {
            for y in 96..99 {
                m.blocks.insert([x, y, z], solid("minecraft:dirt"));
            }
            m.blocks.insert([x, 99, z], solid("minecraft:grass_block"));
        }
        for z in 33..=44 {
            m.blocks.insert([x, 100, z], solid("minecraft:grass_block"));
        }
        for z in 31..=36 {
            for y in 102..=104 {
                m.blocks.insert([x, y, z], solid("minecraft:pale_oak_leaves"));
            }
        }
    }
}

fn lumber1() -> Blueprint {
    Blueprint::from_import("lumber_hut_1", "medievaloak", LUMBER1).unwrap()
}

/// PC hut-repair-1437: "removing workplace #4", and 121 s later it was still listed.
#[test]
fn a_remove_order_takes_the_lumber_hut_down_within_the_testers_two_minutes() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    m.grounded = Some(4);
    pc_site(&mut m);
    let mut camp = camp_with(2, &mut m);
    camp.center = [0, 100, 22];
    camp.zones.clear();
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    for (k, id) in ids.iter().enumerate() {
        m.pos.insert(*id, [k as f64 + 0.5, 100.0, 23.5]);
    }
    let order = camp.add_order(lumber1(), ORIGIN, 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, part) in o.blueprint.parts.iter().enumerate() {
        m.blocks.insert(o.part_pos(i), solid(&part.block));
    }
    assert!(camp.finish_order(order, m.time));
    let wid = camp.workplaces[0].id;
    camp.hire(ids[0], Work::Lumber).unwrap();
    let remove = camp.remove_building(wid, None, |_, _, _| Some(lumber1())).unwrap();
    let done = run(&mut camp, &mut m, 2400, |c, _| c.workplaces.is_empty());
    let standing = (0..o.blueprint.parts.len()).filter(|&i| m.block(o.part_pos(i)) != BlockView::Air).count();
    assert!(done, "{standing}/{} parts stand, {} broken; {:?}; fails {:?}", o.blueprint.parts.len(), m.broken.len(), camp.order_report(remove, &m), camp.rt.fails);
}

const TAVERN1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/tavern1.json");

/// PC cleaning-1440: the decal blocks are `replaceable`, and the world read every replaceable block as air,
/// so the camp never saw filth in the game (the Mock shows decals as blocks).
#[test]
fn the_registered_decals_are_not_read_as_air() {
    for (id, json) in [
        ("foundry_settlements:blood", include_str!("../../../data/foundry_settlements/sunrise/block/blood.json")),
        ("foundry_settlements:vomit", include_str!("../../../data/foundry_settlements/sunrise/block/vomit.json")),
        ("foundry_settlements:filth", include_str!("../../../data/foundry_settlements/sunrise/block/filth.json")),
    ] {
        let block: serde_json::Value = serde_json::from_str(json).unwrap();
        let replaceable = block["properties"]["replaceable"].as_bool().unwrap_or(false);
        assert!(!crate::core::reads_as_air(id, false, replaceable), "{id} must be seen to be cleaned");
    }
    assert!(crate::core::reads_as_air("minecraft:short_grass", false, true));
    assert!(crate::core::reads_as_air("minecraft:air", true, true));
    assert!(!crate::core::reads_as_air("minecraft:lava", false, true));
    assert!(!crate::core::reads_as_air("minecraft:stone", false, false));
}

/// The tester's cleaning setup: a camp founded at z = -4, a tavern at z = 20 (past the 16 blocks the litter
/// scan reaches), fresh recruits with no priority changes, filth inside the tavern and outdoors by the camp.
#[test]
fn fresh_recruits_clean_a_rooms_filth_without_any_priority_change() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    pc_site(&mut m);
    for x in -20..=20 {
        for z in -12..12 {
            m.blocks.insert([x, 99, z], solid("minecraft:grass_block"));
        }
    }
    let mut camp = camp_with(2, &mut m);
    camp.center = [0, 100, -4];
    camp.zones.clear();
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    for (k, id) in ids.iter().enumerate() {
        m.pos.insert(*id, [k as f64 + 0.5, 100.0, -3.5]);
    }
    let tavern = Blueprint::from_import("tavern_1", "medievaloak", TAVERN1).unwrap();
    let order = camp.add_order(tavern, [0, 100, 20], 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, part) in o.blueprint.parts.iter().enumerate() {
        let at = o.part_pos(i);
        m.blocks.insert(at, solid(&part.block));
        if let Some((p, _, _)) = crate::core::blueprint::second_half(&part.block, at, part.facing) {
            m.blocks.insert(p, solid(&part.block));
        }
    }
    assert!(camp.finish_order(order, m.time));
    camp.rescan_rooms(&m);
    // Three decals on the floor of one of the tavern's rooms, wherever the scan finds it.
    let room = camp.rt.rooms.rooms.iter().max_by_key(|r| r.floor).expect("the tavern has a room").clone();
    let mut floor: Vec<Pos> = room.cells.iter().copied().filter(|p| m.block(*p) == BlockView::Air && m.block([p[0], p[1] - 1, p[2]]) != BlockView::Air).collect();
    floor.sort_unstable();
    let inside = [floor[0], floor[floor.len() / 2], floor[floor.len() - 1]];
    assert!(inside.iter().all(|p| (p[2] - camp.center[2]).abs() > 16), "past the old scan: {inside:?}");
    for (p, kind) in inside.iter().zip(["blood", "vomit", "filth"]) {
        m.blocks.insert(*p, solid(&format!("foundry_settlements:{kind}")));
    }
    let outside = [8, 100, -8];
    m.blocks.insert(outside, solid("foundry_settlements:filth"));
    let cells: Vec<Pos> = inside.iter().copied().chain([outside]).collect();
    let rooms = run(&mut camp, &mut m, 3000, |_, m| inside.iter().all(|p| m.block(*p) == BlockView::Air) || m.block(outside) == BlockView::Air);
    assert!(rooms && m.block(outside) != BlockView::Air, "the room's first");
    let clean = run(&mut camp, &mut m, 3000, |_, m| cells.iter().all(|p| m.block(*p) == BlockView::Air));
    assert!(clean, "board {:?}; {}", camp.rt.board.iter().map(|j| &j.key).collect::<Vec<_>>(), camp.colonists[0].status);
}

/// A 5 x 5 cobblestone hut: planks at y = 99, walls y = 100..=101, a roof at y = 102. Inside: x 9..=11, z 31..=33.
fn hut(m: &mut Mock) -> (Pos, Pos) {
    for x in 8..=12 {
        for z in 30..=34 {
            m.blocks.insert([x, 99, z], solid("minecraft:oak_planks"));
            if x == 8 || x == 12 || z == 30 || z == 34 {
                for y in 100..=101 {
                    m.blocks.insert([x, y, z], solid("minecraft:cobblestone"));
                }
            }
            m.blocks.insert([x, 102, z], solid("minecraft:oak_planks"));
        }
    }
    ([8, 100, 30], [12, 102, 34])
}

/// PC temp-1459: "heaters 1 [Furnace off]" with a fuelled fireplace beside the player: a scan read the
/// fireplace (and ice) as wall, and only looked for heat among the room's open cells.
#[test]
fn a_fireplace_and_ice_in_a_room_are_its_heat_and_cold() {
    use crate::core::rooms::{Building, Hint, RoomBook, Space};
    use crate::core::temperature::Source;
    struct Sp<'a>(&'a Mock);
    impl Space for Sp<'_> {
        fn block(&self, p: Pos) -> BlockView {
            self.0.block(p)
        }
    }
    let mut m = Mock::default();
    let bounds = hut(&mut m);
    m.blocks.insert([9, 100, 31], solid("foundry_settlements:fireplace"));
    m.blocks.insert([10, 100, 32], solid("minecraft:ice"));
    // An ice block in the wall is building material: it must not be taken for a cooler (coolers melt away).
    m.blocks.insert([8, 100, 32], solid("minecraft:ice"));
    let mut book = RoomBook::default();
    book.sync(&[Building { id: 1, bounds, hint: Hint::default() }], 1000);
    book.update(&Sp(&m), 1000, 4);
    let mut sources = book.rooms.first().expect("the hut is a room").thermal.sources.clone();
    sources.sort_by_key(|s| s.0);
    assert_eq!(sources, vec![([9, 100, 31], Source::Fireplace), ([10, 100, 32], Source::Ice)]);
}

/// The tester sets the fireplace with `/setblock` (no place event) and fuels it by hand: the fuelling
/// itself must bring the room up to date, and the room warm.
#[test]
fn a_fireplace_placed_by_command_warms_the_room_once_fuelled() {
    use crate::core::temperature::{Climate, Dim, Source};
    let mut m = Mock::default();
    m.time = 1_000_000;
    m.climate = Some(Climate { biome_t: 0.0, frozen: false, raining: false, day_time: 20_000, dim: Dim::Overworld, y: 100, season_c: 0.0 });
    pc_site(&mut m);
    let mut camp = camp_with(1, &mut m);
    camp.center = [0, 100, 20];
    camp.zones.clear();
    m.pos.insert(camp.colonists[0].id, [60.0, 100.0, 60.0]);
    let tavern = Blueprint::from_import("tavern_1", "medievaloak", TAVERN1).unwrap();
    let order = camp.add_order(tavern, [0, 100, 20], 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, part) in o.blueprint.parts.iter().enumerate() {
        let at = o.part_pos(i);
        m.blocks.insert(at, solid(&part.block));
        if let Some((p, _, _)) = crate::core::blueprint::second_half(&part.block, at, part.facing) {
            m.blocks.insert(p, solid(&part.block));
        }
    }
    assert!(camp.finish_order(order, m.time));
    camp.rescan_rooms(&m);
    let room = camp.rt.rooms.rooms.iter().max_by_key(|r| r.floor).expect("the tavern has a room").clone();
    let beside = |p: &Pos| [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().filter(|d| room.cells.contains(&[p[0] + d[0], p[1], p[2] + d[1]])).count();
    let mut floor: Vec<Pos> = room.cells.iter().copied().filter(|p| m.block(*p) == BlockView::Air && m.block([p[0], p[1] - 1, p[2]]) != BlockView::Air && beside(p) >= 3).collect();
    floor.sort_unstable();
    let fire = floor[0];
    m.blocks.insert(fire, solid("foundry_settlements:fireplace"));
    assert!(camp.feed_fireplace(fire, "minecraft:coal"));
    let full = camp.heating.fuel_left(fire);
    let mut temps = Vec::new();
    for _ in 0..10 {
        m.time += 120;
        camp.update_rooms(&m);
        temps.extend(camp.rt.rooms.rooms.iter().find(|r| r.thermal.sources.contains(&(fire, Source::Fireplace))).and_then(|r| r.t_c));
    }
    let listed = camp.rt.rooms.rooms.iter().any(|r| r.thermal.sources.contains(&(fire, Source::Fireplace)));
    assert!(listed, "the fireplace is not a source of any room; temps {temps:?}");
    assert!(camp.heating.fuel_left(fire) < full, "it never burned; temps {temps:?}");
    assert!(temps.last() > temps.first(), "no warmer: {temps:?}");
}

/// PC rot-1458: the ice box kept its beef (rot 0 %), but no line of `/foundry rot` said which container
/// was the ice box.
#[test]
fn the_rot_report_names_the_ice_box() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let (boxed, chest) = ([8, 100, 6], [6, 100, 6]);
    camp.freezer.boxes.push(crate::core::icebox::IceBox::new(boxed));
    camp.ledger.put_new(boxed, "minecraft:beef", 4, 100, 0);
    camp.ledger.put_new(chest, "minecraft:beef", 4, 100, 0);
    let report = camp.rot_report();
    assert!(report.iter().any(|l| l.starts_with("(8 100 6) ice box: beef x4 rot 0%")), "{report:?}");
    assert!(report.iter().any(|l| l.starts_with("(6 100 6) beef x4")), "{report:?}");
}

/// The tester's line-up: Ada at x = 0, Bram 4 blocks off, Cora 45 off, by entity UUID.
fn lineup(camp: &Camp) -> impl Fn(u128) -> Option<[f64; 3]> + use<> {
    let spots: Vec<(u128, [f64; 3])> = camp.colonists.iter().zip([0.5, 4.5, 45.5]).map(|(c, x)| (c.uuid, [x, 100.0, 0.5])).collect();
    move |uuid| spots.iter().find(|s| s.0 == uuid).map(|s| s.1)
}

fn has(camp: &Camp, i: usize, key: &str) -> bool {
    camp.colonists.iter().find(|c| c.name == ["Ada", "Bram", "Cora"][i]).is_some_and(|c| c.thoughts.list.iter().any(|t| t.key == key))
}

/// PC death-thoughts-1462: Ada was killed about 100 ticks after the camp was founded; the first social
/// pass with colonists in it had not run, so nobody's position was known and Bram witnessed nothing.
#[test]
fn a_death_before_the_first_social_pass_still_has_its_witnesses() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(3, &mut m);
    for (c, name) in camp.colonists.iter_mut().zip(["Ada", "Bram", "Cora"]) {
        c.name = name.to_owned();
    }
    camp.rt.last_pos.clear();
    let at = lineup(&camp);
    camp.see_colonists(at);
    let ada = camp.colonists[0].id;
    camp.died(ada, "minecraft:generic_kill", [0, 100, 0], m.time);
    assert!(has(&camp, 1, "colonist_died") && has(&camp, 2, "colonist_died"));
    assert!(has(&camp, 1, "witnessed_ally_death"), "Bram stood 4 blocks off");
    assert!(!has(&camp, 2, "witnessed_ally_death"), "Cora stood 45 blocks off");
}

/// The same run: the traveller of `/foundry visit` is not an event guest, so killing them was nobody's loss.
#[test]
fn a_killed_traveller_is_mourned_and_gone() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(3, &mut m);
    for (c, name) in camp.colonists.iter_mut().zip(["Ada", "Bram", "Cora"]) {
        c.name = name.to_owned();
    }
    camp.visitor_arrived(999, "Dana", m.time);
    let at = lineup(&camp);
    camp.see_colonists(at);
    assert!(camp.guest_died(999, Some([0, 100, 0]), m.time), "the traveller is the camp's");
    assert!(camp.visitor.is_none());
    assert!(has(&camp, 1, "traveler_died") && has(&camp, 2, "traveler_died"));
    assert!(has(&camp, 1, "witnessed_outsider_death"));
    assert!(!has(&camp, 2, "witnessed_outsider_death"));
    assert!(!camp.guest_died(999, None, m.time), "only once");
}

/// A `/setblock` of a decal, as the camp then reads it: through the registered block's own properties and
/// the engine's rule for what is air.
fn setblock_decal(m: &mut Mock, at: Pos, kind: &str) {
    let json = match kind {
        "blood" => include_str!("../../../data/foundry_settlements/sunrise/block/blood.json"),
        "vomit" => include_str!("../../../data/foundry_settlements/sunrise/block/vomit.json"),
        _ => include_str!("../../../data/foundry_settlements/sunrise/block/filth.json"),
    };
    let block: serde_json::Value = serde_json::from_str(json).unwrap();
    let id = format!("foundry_settlements:{kind}");
    if !crate::core::reads_as_air(&id, false, block["properties"]["replaceable"].as_bool().unwrap_or(false)) {
        m.blocks.insert(at, solid(&id));
    }
}

/// PC cleaning-1461 replayed: the same camp, tavern, cells and priorities, the filth set by command after the
/// camp is up, walkers keeping to the ground. Both had Clean 1 and nothing was cleaned in 615 s.
#[test]
fn the_pc_runs_setblock_filth_is_tidied_by_a_colonist_with_clean_priority_set() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    m.grounded = Some(4);
    pc_site(&mut m);
    for x in -20..=20 {
        for z in -12..12 {
            m.blocks.insert([x, 99, z], solid("minecraft:grass_block"));
        }
    }
    let mut camp = camp_with(2, &mut m);
    camp.center = [0, 100, -4];
    camp.zones.clear();
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    for (k, id) in ids.iter().enumerate() {
        m.pos.insert(*id, [k as f64 + 0.5, 100.0, -2.5]);
    }
    let tavern = Blueprint::from_import("tavern_1", "medievaloak", TAVERN1).unwrap();
    let order = camp.add_order(tavern, [0, 100, 20], 0, None).unwrap();
    let o = camp.orders.iter().find(|o| o.id == order).unwrap().clone();
    for (i, part) in o.blueprint.parts.iter().enumerate() {
        let at = o.part_pos(i);
        m.blocks.insert(at, solid(&part.block));
        if let Some((p, _, _)) = crate::core::blueprint::second_half(&part.block, at, part.facing) {
            m.blocks.insert(p, solid(&part.block));
        }
    }
    assert!(camp.finish_order(order, m.time));
    // `/foundry priority <name> clean 1`.
    let clean = Work::parse("clean").expect("the command's work name");
    for i in 0..camp.colonists.len() {
        camp.colonists[i].priorities.set(clean, 1);
    }
    run(&mut camp, &mut m, 60, |_, _| false);
    let cells = [[3, 100, 21], [5, 100, 23], [4, 100, 22]];
    for (at, kind) in cells.iter().zip(["blood", "vomit", "filth"]) {
        assert_eq!(m.block(*at), BlockView::Air, "the tester's cell {at:?} is free in the tavern");
        setblock_decal(&mut m, *at, kind);
    }
    let done = run(&mut camp, &mut m, 6000, |_, m| cells.iter().all(|p| m.filth_at(*p).is_none()));
    assert!(done, "broken {:?}; litter {:?}; {}; at {:?}; fails {:?}", m.broken, camp.rt.litter, camp.colonists[0].status, m.pos.values().collect::<Vec<_>>(), camp.rt.fails);
}
