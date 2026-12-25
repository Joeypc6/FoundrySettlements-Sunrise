use super::events_framework_tests::test_camp;
use super::river_flood_tests::{AIR, BASALT, EVENT_LAVA, LAVA, Land, RUNNING, STONE, TORCH, WATER};
use crate::core::Pos;
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::events::EventState;
use crate::core::lava_flow::{
    LavaFlow, MAX_SOURCES, MIN_SOURCES, MOLTEN_TICKS, STEP_TICKS, WARNING_TICKS, plan_flow,
    volcanic_biome,
};
use crate::core::river_flood::{FloodCell, FloodPart, Fluid, chunk_of, plan_event};
use std::collections::BTreeMap;

#[test]
fn only_volcanic_and_nether_biomes_count() {
    for id in [
        "minecraft:basalt_deltas",
        "minecraft:crimson_forest",
        "example:volcanic_peaks",
    ] {
        assert!(volcanic_biome(id), "{id}");
    }
    for id in ["minecraft:plains", "minecraft:river", "netherlands:meadow"] {
        assert!(!volcanic_biome(id), "{id}");
    }
}

#[test]
fn the_plan_is_capped_and_keeps_clear_of_builds_fluids_and_drops() {
    let camp = test_camp(2);
    let c = camp.center;
    let vent = [c[0] + 24, 64, c[2]];
    let mut w = Land::default();
    assert_eq!(plan_flow(&camp, &w, vent).len(), MAX_SOURCES);
    for bad in [TORCH, WATER, LAVA] {
        w.set(vent, bad);
        assert!(plan_flow(&camp, &w, vent).is_empty());
    }
    w.blocks.clear();
    w.set([vent[0] + 1, 63, vent[2]], AIR);
    assert!(plan_flow(&camp, &w, vent).is_empty());
    w.blocks.clear();
    let mut near = camp.clone();
    near.zones.push(Zone::new(1, ZoneKind::Farm, vent, vent));
    assert!(plan_flow(&near, &w, vent).is_empty());
}

/// Four cells around a corner where four chunks meet.
const CELLS: [Pos; 4] = [[31, 64, 15], [32, 64, 15], [31, 64, 16], [32, 64, 16]];
/// When the last of [`CELLS`] is poured, and when a flow over them ends.
const LAST: u64 = WARNING_TICKS + 3 * STEP_TICKS;
const END: u64 = LAST + MOLTEN_TICKS;

/// A flow over [`CELLS`] that has its warning on tick 0.
fn warned() -> (Land, Vec<Camp>) {
    let (mut w, mut camp) = (Land::default(), test_camp(2));
    camp.colony_id = 1;
    let cells = CELLS.iter().zip(0..).map(|(&pos, i)| FloodCell {
        pos,
        plant: None,
        ground: None,
        due: Some(WARNING_TICKS + i * STEP_TICKS),
    });
    let flow = FloodPart {
        until: END,
        camp: camp.colony_id,
        home: camp.center,
        fluid: Fluid::Lava,
        cells: cells.collect(),
    };
    assert!(plan_event(&mut w, flow));
    camp.trade.events.lava.push(LavaFlow {
        until: END,
        ..LavaFlow::default()
    });
    (w, vec![camp])
}

/// Every tick from `from` to `to` on which a flow of these tests can do something.
fn ticks(from: u64, to: u64) -> impl Iterator<Item = u64> {
    (from..=to).step_by(50)
}

/// The same flow with all its lava poured.
fn molten() -> (Land, Vec<Camp>) {
    let (mut w, mut camps) = warned();
    w.run(&mut camps, ticks(0, LAST + 50));
    assert_eq!(w.all(EVENT_LAVA).len(), CELLS.len());
    (w, camps)
}

fn stones(cells: &[Pos]) -> BTreeMap<Pos, &'static str> {
    cells.iter().map(|&p| (p, BASALT)).collect()
}

#[test]
fn it_warns_pours_slowly_cools_and_survives_a_save() {
    let mut camps = vec![test_camp(2)];
    let mut w = Land::default();
    assert!(camps[0].start_lava_flow(&mut w, 0, 7, None));
    assert!(!camps[0].start_lava_flow(&mut w, 0, 7, None));
    let parts = w.records.values().flat_map(|r| &r.parts);
    let planned: usize = parts.map(|p| p.cells.len()).sum();
    assert!((MIN_SOURCES..=MAX_SOURCES).contains(&planned));
    w.run(&mut camps, [WARNING_TICKS - 1]);
    assert!(w.blocks.is_empty());
    for n in 0..planned {
        w.run(&mut camps, [WARNING_TICKS + n as u64 * STEP_TICKS]);
        assert_eq!(w.all(EVENT_LAVA).len(), n + 1);
    }
    let sources = w.all(EVENT_LAVA);
    let saved = serde_json::to_string(&camps[0].trade.events).unwrap();
    camps[0].trade.events = serde_json::from_str(&saved).unwrap();
    let end = WARNING_TICKS + (planned as u64 - 1) * STEP_TICKS + MOLTEN_TICKS;
    w.run(&mut camps, [end - 1]);
    assert_eq!(w.all(EVENT_LAVA), sources);
    // What ran from the sources dries and leaves no stone.
    assert!(w.all(RUNNING).len() > 10);
    w.run(&mut camps, [end]);
    assert_eq!(w.blocks, stones(&sources));
    assert!(camps[0].trade.events.lava.is_empty() && w.records.is_empty());
}

#[test]
fn nothing_more_is_poured_near_a_hole_dug_meanwhile() {
    let (mut w, mut camps) = warned();
    w.run(&mut camps, [WARNING_TICKS]);
    let hole = [35, 63, 15];
    w.set(hole, AIR);
    w.run(&mut camps, ticks(WARNING_TICKS + 50, LAST + 50));
    // The second cell is the only one within three blocks of the hole.
    assert_eq!(w.all(EVENT_LAVA), [CELLS[0], CELLS[2], CELLS[3]]);
    w.run(&mut camps, ticks(LAST + 100, END));
    let mut left = stones(&[CELLS[0], CELLS[2], CELLS[3]]);
    left.insert(hole, AIR);
    assert_eq!(w.blocks, left);
}

#[test]
fn nothing_is_poured_once_the_land_is_another_colonys() {
    // Both halls moved: the vents are in the claim of the second colony only.
    let (mut w, mut camps) = warned();
    camps[0].hall = Some([-64, 64, 0]);
    camps.push(test_camp(2));
    camps[1].colony_id = 2;
    camps[1].hall = Some([80, 64, 0]);
    w.run(&mut camps, ticks(0, END + 1000));
    assert!(w.blocks.is_empty() && w.records.is_empty());

    // Only the edge of what the lava reaches is another colony's.
    let (mut w, mut camps) = warned();
    w.foreign = Some(34);
    w.run(&mut camps, ticks(0, END + 1000));
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn a_late_flow_still_pours_one_source_at_a_time() {
    let (mut w, mut camps) = warned();
    w.unloaded.extend(CELLS.map(chunk_of));
    let back = LAST + 1000;
    w.run(&mut camps, ticks(0, back - 50));
    w.unloaded.clear();
    for now in ticks(back, back + 1000) {
        w.run(&mut camps, [now]);
        let steps = (now - back) / STEP_TICKS + 1;
        assert_eq!(
            w.all(EVENT_LAVA).len(),
            CELLS.len().min(steps as usize),
            "{now}"
        );
    }
    w.run(&mut camps, [END]);
    assert_eq!(w.blocks, stones(&CELLS));
}

#[test]
fn a_vent_beside_an_unloaded_chunk_waits_for_it() {
    let (mut w, mut camps) = warned();
    w.unloaded.insert(chunk_of(CELLS[1]));
    w.run(&mut camps, ticks(0, LAST + 1000));
    assert!(w.blocks.is_empty());
    w.unloaded.clear();
    w.run(&mut camps, ticks(LAST + 1050, LAST + 3000));
    assert_eq!(w.all(EVENT_LAVA).len(), CELLS.len());

    // It never comes later than the flow lasts.
    let (mut w, mut camps) = warned();
    w.unloaded.insert(chunk_of(CELLS[1]));
    w.run(&mut camps, ticks(0, END));
    w.unloaded.clear();
    w.run(&mut camps, ticks(END + 50, END + 1000));
    assert!(w.blocks.is_empty() && w.records.is_empty());
}

#[test]
fn while_the_camps_cannot_be_read_events_only_end() {
    let (mut w, _) = molten();
    let later = FloodPart {
        until: END + 2000,
        camp: 1,
        home: [0, 64, 0],
        fluid: Fluid::Lava,
        cells: vec![FloodCell {
            pos: [60, 64, 0],
            plant: None,
            ground: None,
            due: Some(END + 100),
        }],
    };
    assert!(plan_event(&mut w, later.clone()));
    w.set([60, 64, 40], EVENT_LAVA);
    w.run_paused(ticks(LAST + 100, END + 1000));
    assert_eq!(w.blocks, stones(&CELLS));
    let kept: Vec<&FloodPart> = w.records.values().flat_map(|r| &r.parts).collect();
    assert_eq!(kept, [&later]);
    w.run_paused(ticks(END + 1050, END + 2050));
    assert_eq!(w.blocks, stones(&CELLS));
    assert!(w.records.is_empty());
}

#[test]
fn lava_cools_without_the_trade_pass_the_events_or_a_camp() {
    let (mut w, mut camps) = molten();
    let mut gone = w.clone();
    camps[0].rt.rules.events_enabled = false;
    w.run(&mut camps, ticks(LAST + 100, END));
    assert_eq!(w.blocks, stones(&CELLS));
    assert!(camps[0].trade.events.lava.is_empty());
    gone.run(&mut [], ticks(LAST + 100, END));
    assert_eq!(gone.blocks, stones(&CELLS));
    assert!(gone.records.is_empty());
}

#[test]
fn whatever_a_player_puts_in_the_lava_stays() {
    let (mut w, mut camps) = molten();
    let own = [
        (CELLS[0], LAVA),
        (CELLS[1], TORCH),
        (CELLS[2], STONE),
        ([33, 64, 16], LAVA),
    ];
    for (p, id) in own {
        w.set(p, id);
    }
    w.run(&mut camps, ticks(LAST + 100, END + 1000));
    let mut left = stones(&CELLS[3..]);
    left.extend(own);
    assert_eq!(w.blocks, left);
    assert!(w.records.is_empty());
}

#[test]
fn unloaded_lava_cools_whenever_its_chunk_comes_back() {
    let (mut w, mut camps) = molten();
    w.unloaded.insert(chunk_of(CELLS[1]));
    w.run(&mut camps, ticks(LAST + 100, END + 1000));
    assert!(camps[0].trade.events.lava.is_empty());
    assert_eq!(w.all(EVENT_LAVA), [CELLS[1]]);
    w.unloaded.clear();
    w.run(&mut [], [1_000_000]);
    assert_eq!(w.blocks, stones(&CELLS));
    assert!(w.records.is_empty());
}

/// Neighbouring chunks may be on disk as of different ticks, and the camp may be gone.
#[test]
fn a_crash_at_any_point_leaves_no_event_lava() {
    let (mut w, mut camps) = warned();
    let mut saves = vec![w.clone()];
    for now in ticks(WARNING_TICKS, END).filter(|t| t % STEP_TICKS == 0) {
        w.run(&mut camps, [now]);
        if now <= LAST || now >= END - STEP_TICKS {
            saves.push(w.clone());
        }
    }
    for a in &saves {
        for b in &saves {
            let mut back = Land::mixed(a, b, |c| c[0] < 2);
            back.run(&mut [], [LAST, END, END + 1]);
            assert!(back.all(EVENT_LAVA).is_empty() && back.all(RUNNING).is_empty());
            assert!(back.blocks.keys().all(|p| CELLS.contains(p)));
            assert!(back.records.is_empty());
        }
    }
}

#[test]
fn a_flow_from_an_older_save_ends_at_once() {
    let mut saved = serde_json::to_value(EventState::default()).unwrap();
    saved.as_object_mut().unwrap().remove("lava");
    let without: EventState = serde_json::from_value(saved).unwrap();
    assert!(without.lava.is_empty());

    let mut w = Land::default();
    // The third source got a player's block; the last cell was never poured, so its lava is a player's.
    for (p, id) in CELLS.into_iter().zip([LAVA, LAVA, STONE, LAVA]) {
        w.set(p, id);
    }
    let mut camps = vec![test_camp(2)];
    camps[0].trade.events.lava = serde_json::from_value(serde_json::json!([
        {"next": 1000, "cells": CELLS, "placed": 3, "cool_at": null, "reach": 3},
        {"next": 1, "cells": [[0, 64, 0]], "placed": 0}
    ]))
    .unwrap();
    w.unloaded.insert(chunk_of(CELLS[1]));
    w.run(&mut camps, [100]);
    assert_eq!(camps[0].trade.events.lava[0].cells, CELLS[1..2]);
    assert_eq!((w.at(CELLS[0]), w.at(CELLS[1])), (BASALT, LAVA));
    w.unloaded.clear();
    w.run(&mut camps, [101]);
    let mut left = stones(&CELLS[..2]);
    left.extend([(CELLS[2], STONE), (CELLS[3], LAVA)]);
    assert_eq!(w.blocks, left);
    assert!(camps[0].trade.events.lava.is_empty());
}
