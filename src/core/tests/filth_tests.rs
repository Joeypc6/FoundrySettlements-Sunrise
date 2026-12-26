//! FILTH (FL1): the table, thickness stacking, where filth may lie, the camp's index, the write cap, old
//! decals, and the block's data and art.

use super::*;
use crate::core::filth::{self, BLOCK, FilthIndex, Kind, PER_CAMP, PER_CHUNK, Stacked, stack};
use crate::core::rules::Rules;

const AT: Pos = [10, 64, 10];

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

fn lies(m: &Mock, p: Pos) -> Option<(Kind, u8)> {
    m.filth_at(p)
}

fn count(m: &Mock) -> usize {
    m.blocks.keys().filter(|p| m.filth_at(**p).is_some()).count()
}

#[test]
fn every_kinds_table_row() {
    // key, beauty indoor / outdoor, cleanliness, work, max, rain.
    let want: [(&str, f32, f32, f32, u32, u8, bool); 14] = [
        ("dirt", -15.0, -5.0, -5.0, 35, 5, true),
        ("sand", -15.0, -5.0, -5.0, 35, 5, false),
        ("blood", -30.0, -9.0, -10.0, 70, 5, true),
        ("insect_blood", -40.0, -12.0, -15.0, 80, 5, true),
        ("vomit", -40.0, -12.0, -15.0, 70, 5, true),
        ("ash", -12.0, -4.0, -15.0, 70, 5, false),
        ("rubble", -15.0, -5.0, -5.0, 35, 5, false),
        ("rock_rubble", -15.0, -5.0, -5.0, 35, 5, false),
        ("slime", -25.0, -8.0, -5.0, 70, 5, true),
        ("animal_filth", -15.0, -5.0, -5.0, 35, 5, true),
        ("bile", -50.0, -15.0, -20.0, 80, 5, true),
        ("fuel", -10.0, -3.0, -15.0, 70, 1, true),
        ("trash", -15.0, -5.0, -5.0, 35, 5, false),
        ("foam", -4.0, -1.0, -2.0, 35, 1, true),
    ];
    for (kind, row) in Kind::ALL.into_iter().zip(want) {
        let d = kind.def();
        assert_eq!((d.key, d.beauty, d.beauty_out, d.clean, d.work, d.max, d.rain), row);
        assert_eq!(Kind::from_key(d.key), Some(kind));
        assert_eq!(Kind::of_block(d.id), Some(kind));
        // The room stats read the same numbers off the pseudo id.
        assert_eq!(beauty::beauty_of(d.id, None), d.beauty, "{}", d.key);
        assert_eq!(beauty::cleanliness_of(d.id), d.clean, "{}", d.key);
        assert!(beauty::is_filth_block(d.id) && beauty::is_filth(d.id));
        assert!(crate::core::chores::is_litter(d.id, Some("minecraft:oak_planks")));
        assert_eq!(crate::core::wealth::value(d.id, None), 0.0);
    }
    let days: Vec<f32> = Kind::ALL.iter().map(|k| k.def().days).collect();
    assert_eq!(days, vec![47.5, 47.5, 37.5, 37.5, 37.5, 12.5, 47.5, 47.5, 37.5, 47.5, 37.5, 37.5, 47.5, 1.0]);
}

#[test]
fn thickness_stacks() {
    use Kind::*;
    assert_eq!(stack(None, Dirt, 1), Stacked::Set(Dirt, 1));
    assert_eq!(stack(None, Blood, 9), Stacked::Set(Blood, 5), "never past the maximum");
    // The same kind thickens to 5, then is full.
    let mut level = 1;
    while let Stacked::Set(_, next) = stack(Some((Blood, level)), Blood, 1) {
        level = next;
    }
    assert_eq!(level, 5);
    assert_eq!(stack(Some((Blood, 5)), Blood, 1), Stacked::Full);
    assert_eq!(stack(Some((Blood, 4)), Blood, 3), Stacked::Set(Blood, 5));
    // A dirtier kind takes the cell and keeps the thickness.
    assert_eq!(stack(Some((Dirt, 4)), Vomit, 1), Stacked::Set(Vomit, 4));
    assert_eq!(stack(Some((Dirt, 1)), Vomit, 2), Stacked::Set(Vomit, 2));
    // One no dirtier leaves it be.
    assert_eq!(stack(Some((Vomit, 1)), Dirt, 3), Stacked::Weaker);
    assert_eq!(stack(Some((Dirt, 1)), Sand, 3), Stacked::Weaker, "equal is not worse");
    // A fuel puddle is one level.
    assert_eq!(stack(None, Fuel, 3), Stacked::Set(Fuel, 1));
    assert_eq!(stack(Some((Dirt, 4)), Fuel, 2), Stacked::Set(Fuel, 1));
    assert_eq!(stack(Some((Fuel, 1)), Fuel, 1), Stacked::Full);
}

#[test]
fn filth_thickens_then_moves_aside_and_a_weaker_kind_goes_beside() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    assert!(camp.add_filth(&mut m, AT, Kind::Blood, 3));
    assert!(camp.add_filth(&mut m, AT, Kind::Blood, 3));
    assert_eq!((lies(&m, AT), count(&m)), (Some((Kind::Blood, 5)), 1));
    // Full: the next blood goes to the first neighbour.
    assert!(camp.add_filth(&mut m, AT, Kind::Blood, 1));
    assert_eq!(lies(&m, [11, 64, 10]), Some((Kind::Blood, 1)));
    // Dirt is weaker than blood: past both blood cells, to the next neighbour.
    assert!(camp.add_filth(&mut m, AT, Kind::Dirt, 1));
    assert_eq!(lies(&m, [9, 64, 10]), Some((Kind::Dirt, 1)));
    assert_eq!(lies(&m, AT), Some((Kind::Blood, 5)));
    // A full drip stays put: one pool, nothing spreads.
    assert!(!camp.add_drip(&mut m, AT));
    assert_eq!(count(&m), 3);
    assert_eq!(camp.filth.len(), 3);
}

#[test]
fn a_new_cell_needs_plain_air_over_a_sturdy_safe_floor() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    // Plants and water under the cell's name of air are never overwritten.
    for dx in -1..=1 {
        for dz in -1..=1 {
            m.soft.insert([10 + dx, 64, 10 + dz]);
        }
    }
    assert!(!camp.add_filth(&mut m, AT, Kind::Dirt, 1));
    m.soft.remove(&[11, 64, 11]);
    assert!(camp.add_filth(&mut m, AT, Kind::Dirt, 1));
    assert_eq!(lies(&m, [11, 64, 11]), Some((Kind::Dirt, 1)));
    // Not on lava, a decal, a body, a fence (no full top) or open air.
    for below in ["minecraft:lava", "foundry_settlements:filth_dirt", "foundry_settlements:corpse", "minecraft:oak_fence"] {
        let mut m = Mock::default();
        let mut camp = camp_with(0, &mut m);
        for dx in -1..=1 {
            for dz in -1..=1 {
                m.blocks.insert([10 + dx, 63, 10 + dz], solid(below));
            }
        }
        assert!(!camp.add_filth(&mut m, AT, Kind::Blood, 1), "{below}");
        assert_eq!(lies(&m, AT), None);
    }
    assert!(!camp.add_filth(&mut m, [10, 90, 10], Kind::Dirt, 1));
}

#[test]
fn filth_appears_on_colony_land_only_but_fire_leaves_ash_anywhere() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let edge = (camp.claim_radius + 1) * 16;
    let outside = [camp.center[0] + edge + 8, 64, camp.center[2]];
    assert!(!camp.filth_claim(outside));
    assert!(!camp.add_filth(&mut m, outside, Kind::Blood, 1));
    assert_eq!(count(&m), 0);
    assert_eq!(filth::burnt(&mut m, outside, Kind::Ash), Some(outside));
    assert_eq!(lies(&m, outside), Some((Kind::Ash, 1)));
    // The rule off: nothing new, on the land too.
    camp.rt.filth.settings = filth::Settings { off: true, ..Default::default() };
    assert!(!camp.add_filth(&mut m, AT, Kind::Blood, 1));
}

#[test]
fn the_index_caps_a_chunk_and_a_camp() {
    let mut index = FilthIndex::default();
    for i in 0..PER_CHUNK as i32 {
        assert!(index.insert([i % 16, 64, i / 16]));
    }
    assert!(!index.insert([15, 70, 15]), "the chunk is full");
    assert!(index.insert([0, 64, 0]), "a known cell still counts");
    assert_eq!(index.len(), PER_CHUNK);
    let mut chunk = 1;
    while index.len() < PER_CAMP {
        for i in 0..PER_CHUNK as i32 {
            index.insert([chunk * 16 + i % 16, 64, i / 16]);
        }
        chunk += 1;
    }
    assert!(!index.insert([1000 * 16, 64, 0]), "the camp is full");
    assert_eq!(index.len(), PER_CAMP);
}

#[test]
fn a_full_chunk_only_thickens_until_stale_entries_free_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    for i in 0..PER_CHUNK as i32 {
        assert!(camp.add_filth(&mut m, [i % 8 * 2, 64, i / 8 * 2], Kind::Dirt, 1));
    }
    assert_eq!(camp.filth.len(), PER_CHUNK);
    let free = [1, 64, 1];
    let before = count(&m);
    // No new cell in this chunk: a neighbour that has filth thickens instead.
    assert!(camp.add_filth(&mut m, free, Kind::Dirt, 1));
    assert_eq!((count(&m), lies(&m, free)), (before, None));
    // One entry's block is gone (a player broke it): it is dropped and the cell opens.
    m.blocks.remove(&[14, 64, 14]);
    assert!(camp.add_filth(&mut m, free, Kind::Dirt, 1));
    assert_eq!(lies(&m, free), Some((Kind::Dirt, 1)));
    assert!(!camp.filth.contains([14, 64, 14]));
}

#[test]
fn the_index_survives_a_save_and_prunes_stale_entries_when_read() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    camp.add_filth(&mut m, AT, Kind::Blood, 2);
    camp.add_filth(&mut m, [-20, 64, 3], Kind::Ash, 1);
    let saved = serde_json::to_string(&camp).unwrap();
    let mut loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.filth, camp.filth);
    let mut cells = loaded.filth_cells(&m);
    cells.sort();
    assert_eq!(cells, vec![([-20, 64, 3], Kind::Ash, 1), (AT, Kind::Blood, 2)]);
    m.blocks.remove(&AT);
    assert_eq!(loaded.filth_cells(&m).len(), 1);
    assert_eq!(loaded.filth.len(), 1);
    // An unloaded cell is kept.
    m.blocks.insert([-20, 64, 3], BlockView::Unloaded);
    assert!(loaded.filth_cells(&m).is_empty());
    assert_eq!(loaded.filth.len(), 1);
    // An older save has no index.
    let mut old: serde_json::Value = serde_json::from_str(&saved).unwrap();
    old.as_object_mut().unwrap().remove("filth");
    assert!(serde_json::from_value::<Camp>(old).unwrap().filth.is_empty());
}

#[test]
fn new_filth_is_capped_per_tick_and_the_rest_waits() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    camp.rt.filth.allowance = Some(filth::WRITES_PER_TICK);
    for i in 0..80 {
        let accepted = camp.add_filth(&mut m, [i % 10 * 3, 64, i / 10 * 3], Kind::Dirt, 1);
        assert_eq!(accepted, (i as usize) < filth::WRITES_PER_TICK as usize + filth::QUEUE_MAX, "{i}");
    }
    assert_eq!((count(&m), camp.rt.filth.queue.len()), (8, filth::QUEUE_MAX));
    camp.filth_tick(&mut m);
    assert_eq!(count(&m), 8, "this tick's share is spent");
    camp.rt.filth.allowance = Some(filth::WRITES_PER_TICK);
    camp.filth_tick(&mut m);
    assert_eq!(count(&m), 16);
    // Other camps' waiting writes fill the same queue.
    camp.rt.filth.allowance = Some(0);
    camp.rt.filth.others = filth::QUEUE_MAX - camp.rt.filth.queue.len();
    assert!(!camp.add_filth(&mut m, AT, Kind::Dirt, 1));
    // Cleaning is never held back.
    assert!(camp.clear_filth(&mut m, [0, 64, 0]));
    assert_eq!(count(&m), 15);
}

#[test]
fn a_scan_adopts_filth_and_converts_old_decals_under_the_cap() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let (blood, vomit, ash) = ([2, 64, 2], [4, 64, 4], [6, 64, 6]);
    m.blocks.insert(blood, solid(filth::OLD_BLOOD));
    m.blocks.insert(vomit, solid(filth::OLD_VOMIT));
    m.blocks.insert(ash, solid(Kind::Ash.id()));
    camp.plan(&m);
    assert_eq!(camp.filth.len(), 3);
    camp.rt.filth.allowance = Some(1);
    camp.filth_tick(&mut m);
    assert_eq!(camp.rt.filth.old.len(), 1, "one write this tick");
    camp.rt.filth.allowance = None;
    camp.filth_tick(&mut m);
    assert_eq!(m.block(blood).id(), Some(Kind::Blood.id()));
    assert_eq!(m.block(vomit).id(), Some(Kind::Vomit.id()));
    assert_eq!(lies(&m, vomit), Some((Kind::Vomit, 1)));
    assert!(camp.rt.filth.old.is_empty());
}

#[test]
fn a_filled_room_is_dirty_at_once_and_clearing_it_restores_it() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(0, &mut m);
    let b = hut(&mut m, &mut camp);
    camp.rescan_rooms(&m);
    let clean = camp.rt.rooms.room_at(b).expect("a room").stats.cleanliness;
    let n = camp.fill_filth(&mut m, b, Kind::Vomit).expect("in a room");
    let room = camp.rt.rooms.room_at(b).unwrap().clone();
    assert_eq!((n, room.filth), (room.floor, room.floor));
    assert!((room.stats.cleanliness - (clean - 15.0)).abs() < 1e-4, "{}", room.stats.cleanliness);
    assert_eq!(camp.filth.len(), n as usize);
    assert_eq!(camp.clear_filth_around(&mut m, b), n);
    assert!((camp.rt.rooms.room_at(b).unwrap().stats.cleanliness - clean).abs() < 1e-4);
    assert!(camp.filth.is_empty());
    assert_eq!(camp.fill_filth(&mut m, [40, 64, 40], Kind::Vomit), None);
}

#[test]
fn a_job_line_names_the_kind_never_the_pseudo_id() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.add_filth(&mut m, AT, Kind::RockRubble, 1);
    camp.plan(&m);
    let job = camp.rt.board.iter().find(|j| matches!(j.key, jobs::JobKey::Tidy { pos } if pos == AT)).expect("a cleaning job");
    let line = crate::core::camp::describe(job).to_english();
    assert!(line.contains("Rock rubble") && !line.contains("filth_"), "{line}");
}

#[test]
fn the_pseudo_id_never_reads_as_air() {
    for id in Kind::ALL.iter().map(|k| k.id()).chain(beauty::FILTH_BLOCKS) {
        assert!(!crate::core::reads_as_air(id, false, true), "{id}");
    }
}

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn json(rel: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))).unwrap()
}

#[test]
fn the_block_declares_every_kind_and_level_with_art_and_names() {
    let block = json("data/foundry_settlements/sunrise/block/filth.json");
    assert_eq!(block["template"], "minecraft:snow");
    assert_eq!(block["properties"]["random_ticks"], true);
    assert_eq!(block["properties"]["replaceable"], true);
    let kinds: Vec<&str> = block["state_properties"]["kind"]["values"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert_eq!(kinds, Kind::ALL.iter().map(|k| k.key()).collect::<Vec<_>>());
    assert_eq!(kinds[0], "dirt", "old `filth` blocks load as dirt");
    assert_eq!(block["state_properties"]["level"]["values"], serde_json::json!(["1", "2", "3", "4", "5"]));
    assert_eq!(block["default_state"], serde_json::json!({"kind": "dirt", "level": "1"}));
    let variants = json("assets/foundry_settlements/blockstates/filth.json");
    assert_eq!(variants["variants"].as_object().unwrap().len(), 70);
    let langs = [json("assets/foundry_settlements/lang/en_us.json"), json("assets/foundry_settlements/lang/de_de.json")];
    for kind in Kind::ALL {
        for level in 1..=5 {
            let name = format!("filth_{}_{level}", kind.key());
            let turns = variants["variants"][format!("kind={},level={level}", kind.key())].as_array().expect("a variant");
            if kind == Kind::Blood {
                // NEW-BLOOD2: 3 noise variants x 4 Y rotations = 12 entries sharing the single base stain texture.
                assert_eq!(turns.len(), 12, "{name}");
                for t in turns {
                    let model = t["model"].as_str().expect("model string");
                    let short = model.strip_prefix("foundry_settlements:block/").expect("our block model");
                    assert!(short.starts_with(&name), "{model}");
                    assert!(root().join(format!("assets/foundry_settlements/models/block/{short}.json")).is_file(), "{short}");
                }
                assert!(root().join("assets/foundry_settlements/textures/block/filth_blood_1.png").is_file(), "base blood texture");
            } else {
                assert!(turns.len() == 4 && turns.iter().all(|t| t["model"] == format!("foundry_settlements:block/{name}")), "{name}");
                assert!(root().join(format!("assets/foundry_settlements/models/block/{name}.json")).is_file(), "{name}");
                assert!(root().join(format!("assets/foundry_settlements/textures/block/{name}.png")).is_file(), "{name}");
            }
        }
        assert_eq!(langs[0][kind.def().lang], kind.def().en);
        assert!(langs[1][kind.def().lang].is_string(), "{}", kind.key());
    }
    assert_eq!(langs[0]["filth.foundry_settlements.blood_pool"], "Blood pool");
    assert!(langs[1]["filth.foundry_settlements.blood_pool"].is_string());
    assert!(BLOCK.ends_with(":filth") && langs[0]["block.foundry_settlements.filth"].is_string());
}

#[test]
fn the_filth_rules_have_their_bounds() {
    let mut r = Rules::default();
    for key in ["filth", "filth_weathering", "rubble_slows_players"] {
        assert_eq!(r.get(key).as_deref(), Some("true"), "{key}");
        assert!(r.set(key, "false").is_ok());
    }
    assert_eq!(r.get("filth_tracking_percent").as_deref(), Some("100"));
    assert!(r.set("filth_tracking_percent", "500").is_ok());
    assert!(r.set("filth_tracking_percent", "501").is_err());
    assert!(r.set("filth_tracking_percent", "-1").is_err());
    assert_eq!(r.get("filth_blood_percent").as_deref(), Some("100"));
    assert!(r.set("filth_blood_percent", "300").is_ok());
    assert!(r.set("filth_blood_percent", "301").is_err());
    assert!(r.set("filth_blood_percent", "-1").is_err());
    assert_eq!(filth::Settings::of(&r), filth::Settings { off: true, tracking_percent: 500, blood_percent: 300 });
    // Older saved rules load with the defaults.
    assert!(Rules::decode("{}").filth);
    assert_eq!(Rules::decode("{}").filth_blood_percent, 100);
}

#[test]
fn blood_at_max_level_spills_into_adjacent_cell_to_grow_pool() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    assert!(camp.add_filth(&mut m, AT, Kind::Blood, 5));
    assert_eq!(lies(&m, AT), Some((Kind::Blood, 5)));
    assert!(filth::is_blood_pool(Kind::Blood, 5));
    // Pre-seed a non-first neighbour with blood level 1: overflow prefers thickening existing blood first.
    let south = [AT[0], AT[1], AT[2] + 1];
    assert!(camp.add_filth(&mut m, south, Kind::Blood, 1));
    assert!(camp.add_filth(&mut m, AT, Kind::Blood, 3));
    assert_eq!(lies(&m, south), Some((Kind::Blood, 2)), "spill-on-full thickens adjacent blood by 1");
    // Fill south to 5; next spill from AT widens onto the first empty neighbour.
    assert!(camp.add_filth(&mut m, south, Kind::Blood, 3));
    assert_eq!(lies(&m, south), Some((Kind::Blood, 5)));
    assert!(camp.add_filth(&mut m, AT, Kind::Blood, 2));
    assert_eq!(lies(&m, [AT[0] + 1, AT[1], AT[2]]), Some((Kind::Blood, 1)));
}

#[test]
fn partial_clean_steps_blood_pool_down_level_by_level() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    let spot = hut(&mut m, &mut camp);
    camp.rescan_rooms(&m);
    let clean_before = camp.rt.rooms.room_at(spot).unwrap().stats.cleanliness;
    assert!(camp.add_filth(&mut m, spot, Kind::Blood, 5));
    assert!(camp.rt.rooms.room_at(spot).unwrap().stats.cleanliness < clean_before);
    for expected in [4u8, 3, 2, 1] {
        let done = camp.scrub(0, &mut m, spot, 100).unwrap();
        assert!(!done, "partial clean keeps scrubbing at level {expected}");
        assert_eq!(lies(&m, spot), Some((Kind::Blood, expected)));
        assert_eq!(filth::is_blood_pool(Kind::Blood, expected), expected >= 3);
    }
    let done = camp.scrub(0, &mut m, spot, 200).unwrap();
    assert!(done, "final scrub clears the cell");
    assert_eq!(lies(&m, spot), None);
    assert!((camp.rt.rooms.room_at(spot).unwrap().stats.cleanliness - clean_before).abs() < 1e-4);
}

#[test]
fn filth_blood_percent_zero_suppresses_new_blood_only() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    camp.rt.filth.settings.blood_percent = 0;
    assert!(!camp.add_filth(&mut m, AT, Kind::Blood, 2));
    assert!(!camp.add_drip(&mut m, AT));
    assert!(!camp.defer_filth(AT, Kind::Blood, 3));
    assert!(!camp.combat_blood(&mut m, AT, "minecraft:player_attack", 10.0));
    assert!(!camp.surgery_blood(&mut m, AT, true, false));
    assert_eq!(lies(&m, AT), None);
    // Non-blood filth is unaffected.
    assert!(camp.add_filth(&mut m, AT, Kind::Dirt, 2));
    assert_eq!(lies(&m, AT), Some((Kind::Dirt, 2)));
    assert!(camp.add_filth(&mut m, AT, Kind::Vomit, 1));
    assert_eq!(lies(&m, AT), Some((Kind::Vomit, 2)));
}

/// A closed 5 x 5 plank hut registered as a finished building; a floor cell inside it.
fn hut(m: &mut Mock, camp: &mut Camp) -> Pos {
    use crate::core::rooms::pasted_bounds;
    let mut offsets = Vec::new();
    for x in 0..5 {
        for z in 0..5 {
            for y in 0..4 {
                if x == 0 || x == 4 || z == 0 || z == 4 || y == 0 || y == 3 {
                    offsets.push([x, y, z]);
                }
            }
        }
    }
    let origin = [20, 63, 20];
    for o in &offsets {
        m.blocks.insert([origin[0] + o[0], origin[1] + o[1], origin[2] + o[2]], solid("minecraft:oak_planks"));
    }
    let bounds = pasted_bounds(&offsets, origin, 0);
    camp.note_pasted(bounds, m.time);
    [22, 64, 22]
}
