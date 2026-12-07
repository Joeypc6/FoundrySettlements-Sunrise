//! TS4 (pure): the rates, the one clock, stages, tooltips, warnings and the placed-part ledger.

use super::*;
use crate::core::perish::{DAY, rate};

fn heart() -> &'static str {
    "foundry_settlements:part_heart"
}

#[test]
fn a_held_part_rots_four_times_faster_and_a_freezer_room_stops_it() {
    let held = PartCtx::new(Where::HeldPlayer);
    assert_eq!(part_rate(&held), 4.0);
    assert_eq!(part_rate(&PartCtx::new(Where::HeldSim)), 4.0);
    // cold air outside a freezer room does not help
    assert_eq!(part_rate(&PartCtx { out_c: -5.0, ..held }), 4.0);
    assert_eq!(part_rate(&PartCtx { in_freezer_room: true, room_c: Some(-4.0), ..held }), 0.0);
}

#[test]
fn a_placed_part_follows_the_room_and_open_air_never_preserves() {
    let placed = PartCtx::new(Where::Placed);
    assert_eq!(part_rate(&PartCtx { out_c: -20.0, ..placed }), 1.0, "outdoors: rate(max(out, 10)) in the cold");
    assert_eq!(part_rate(&PartCtx { out_c: 30.0, ..placed }), 1.0);
    assert!((part_rate(&PartCtx { room_c: Some(5.0), ..placed }) - 0.5).abs() < 1e-6, "a cool room: T/10");
    assert_eq!(part_rate(&PartCtx { room_c: Some(20.0), ..placed }), 1.0);
    assert_eq!(part_rate(&PartCtx { room_c: Some(-1.0), in_freezer_room: true, ..placed }), 0.0);
    assert_eq!(part_rate(&PartCtx { on_cold_shelf: true, ..placed }), 0.0, "the shelf on an active ice box");
}

#[test]
fn the_clock_runs_one_to_one_at_rate_one() {
    assert_eq!(part_advance(0.0, 1.0, 96_000), 1.0, "four days at rate 1");
    assert_eq!(part_advance(0.0, 4.0, 24_000), 1.0, "one day in the hands");
    assert_eq!(part_advance(0.25, 0.0, 1_000_000), 0.25, "frozen holds");
}

#[test]
fn carry_then_freezer_keeps_what_the_hands_took() {
    // 6000 ticks in hand (0.25 day... at 4x = 0.25 of the life), then a freezer: no more rot.
    let mut rot = part_advance(0.0, part_rate(&PartCtx::new(Where::HeldSim)), 6_000);
    assert!((rot - 0.25).abs() < 1e-6, "{rot}");
    rot = part_advance(rot, part_rate(&PartCtx { in_freezer_room: true, ..PartCtx::new(Where::Placed) }), 500_000);
    assert!((rot - 0.25).abs() < 1e-6);
}

#[test]
fn stages_follow_the_condition_thresholds() {
    assert_eq!(stage(0.0), Stage::Fresh);
    assert_eq!(stage(0.499), Stage::Fresh);
    assert_eq!(stage(0.5), Stage::Stale);
    assert_eq!(stage(0.999), Stage::Stale);
    assert_eq!(stage(1.0), Stage::Rotten);
    assert_eq!(part_item(heart(), 1.0, 0.5).condition(), Stage::Stale.condition());
    assert!((rot_of_age(part_item(heart(), 1.0, 0.37).age_days) - 0.37).abs() < 1e-6);
}

#[test]
fn player_food_rots_at_a_quarter_of_a_sims_rate() {
    assert_eq!(food_rate_player(20.0, false, true), 0.25);
    assert!((food_rate_player(5.0, false, true) - 0.125).abs() < 1e-6);
    assert_eq!(food_rate_player(-2.0, false, true), 0.0, "frozen food does not rot");
    // a bread (16 days) held by a player for four times the Sim's span rots the same share
    let sim = food_advance(0.0, 16.0, rate(20.0), 24_000);
    let player = food_advance(0.0, 16.0, food_rate_player(20.0, false, true), 96_000);
    assert!((sim - player).abs() < 1e-6);
}

#[test]
fn the_freezer_room_and_the_rule_stop_player_food() {
    assert_eq!(food_rate_player(20.0, true, true), 0.0);
    assert_eq!(food_rate_player(20.0, false, false), 0.0, "heldspoil off");
    assert_eq!(part_rate(&PartCtx::new(Where::HeldPlayer)), 4.0, "the rule never touches parts");
}

#[test]
fn rounding_lets_stacks_that_rot_alike_merge() {
    assert_eq!(round_rot(0.123_4), 0.12);
    assert_eq!(round_rot(0.126), 0.13);
    assert_eq!(round_rot(0.0), 0.0);
}

#[test]
fn the_spoil_text_is_days_then_minutes() {
    assert_eq!(spoil_text(24_000), "1.0 days");
    assert_eq!(spoil_text(2_400), "0.1 days");
    assert_eq!(spoil_text(2_399), "2 min");
    assert_eq!(spoil_text(1), "1 min", "at least a minute");
    assert_eq!(spoil_text(1_200), "1 min");
    assert_eq!(spoil_text(1_201), "2 min", "rounded up");
    assert!(urgent(2_399) && !urgent(2_400));
}

#[test]
fn tooltips_say_rotten_frozen_or_the_time_left() {
    let (rotten, red) = part_tooltip(1.0, 4.0, true);
    assert!(red && rotten.to_english().contains("Rotten"));
    let (frozen, red) = part_tooltip(0.3, 0.0, false);
    assert!(!red && frozen.to_english().contains("Frozen"));
    let (held, _) = part_tooltip(0.0, 4.0, true);
    assert!(held.to_english().contains("4x faster"));
    let (placed, _) = part_tooltip(0.0, 1.0, false);
    assert!(!placed.to_english().contains("4x"));
    let (cold, _) = food_tooltip(0.2, 16.0, 0.0);
    assert!(cold.to_english().contains("Kept fresh"));
}

#[test]
fn warnings_come_once_each_when_the_threshold_is_crossed() {
    assert_eq!(warnings(0.4, 0.6), vec![Warn::Half]);
    assert_eq!(warnings(0.6, 0.9), vec![Warn::Late]);
    assert_eq!(warnings(0.9, 1.2), vec![Warn::Spoiled]);
    assert_eq!(warnings(0.4, 1.2), vec![Warn::Half, Warn::Late, Warn::Spoiled]);
    assert!(warnings(0.6, 0.7).is_empty());
}

#[test]
fn a_stack_catches_up_at_most_the_despawn_time() {
    assert_eq!(lazy_dt(10_000, 9_000), 1_000);
    assert_eq!(lazy_dt(100_000, 0), STAMP_CAP);
    assert_eq!(lazy_dt(5, 10), 0, "a stamp from the future settles nothing");
}

#[test]
fn ids_map_between_item_block_and_kind() {
    assert_eq!(block_of_item(heart()).as_deref(), Some("foundry_settlements:placed_part_heart"));
    assert_eq!(item_of_block("foundry_settlements:placed_part_heart").as_deref(), Some(heart()));
    assert!(block_of_item("minecraft:stone").is_none());
    assert!(is_loose_part(heart()));
    assert!(!is_loose_part("foundry_settlements:bionic_arm"), "a prosthetic is no loose part");
    assert!(kind_of("foundry_settlements:placed_part_heart").is_some());
    assert!(is_part_block(ROTTEN_BLOCK));
}

#[test]
fn every_part_item_has_a_block_and_back() {
    for item in super::super::body::natural_part_items() {
        let block = block_of_item(item).unwrap_or_else(|| panic!("{item} has no block"));
        assert_eq!(item_of_block(&block).as_deref(), Some(item));
    }
}

#[test]
fn the_ledger_caps_refuses_a_taken_cell_and_settles() {
    let mut book = PartBook::default();
    let row = |pos: Pos| PlacedPart { pos, item: heart().into(), hp: 1.0, rot: 0.0, last: 0, owner: None };
    book.add(row([1, 64, 1]), 2).unwrap();
    assert_eq!(book.add(row([1, 64, 1]), 2), Err(BookError::Taken));
    book.add(row([2, 64, 1]), 2).unwrap();
    assert_eq!(book.add(row([3, 64, 1]), 2), Err(BookError::Full));
    // settle at rate 1 for two days: half of the four-day life
    assert_eq!(book.settle([1, 64, 1], 1.0, 48_000), Some(Stage::Stale));
    assert!((book.at([1, 64, 1]).unwrap().rot - 0.5).abs() < 1e-6);
    assert_eq!(book.settle([1, 64, 1], 1.0, 48_000), Some(Stage::Stale), "no time passed");
    assert!((book.at([1, 64, 1]).unwrap().rot - 0.5).abs() < 1e-6);
    assert!(book.remove([9, 9, 9]).is_none());
    assert!(book.remove([2, 64, 1]).is_some());
    assert_eq!(book.parts.len(), 1);
}

#[test]
fn the_ledger_saves_and_older_saves_load_empty() {
    let mut book = PartBook::default();
    book.add(PlacedPart { pos: [1, 2, 3], item: heart().into(), hp: 0.5, rot: 0.25, last: 77, owner: Some(9) }, 10).unwrap();
    let text = serde_json::to_string(&book).unwrap();
    assert_eq!(serde_json::from_str::<PartBook>(&text).unwrap(), book);
    assert_eq!(serde_json::from_str::<PartBook>("{}").unwrap(), PartBook::default());
}

#[test]
fn a_rotten_part_stinks_at_a_quarter_and_only_nearby() {
    assert_eq!(stink_strength(0.99), 0.0);
    assert_eq!(stink_strength(1.0), STINK_STRENGTH);
    assert_eq!(stink_at(STINK_STRENGTH, 0.0), STINK_STRENGTH);
    assert_eq!(stink_at(STINK_STRENGTH, STINK_FULL), STINK_STRENGTH);
    assert!(stink_at(STINK_STRENGTH, 5.5) < STINK_STRENGTH && stink_at(STINK_STRENGTH, 5.5) > 0.0);
    assert_eq!(stink_at(STINK_STRENGTH, STINK_RADIUS), 0.0);
    assert_eq!(stink_at(0.0, 1.0), 0.0);
}

#[test]
fn the_wiki_clock_is_unchanged_for_food() {
    // 1 day of a Sim's food at 20 C is one day of the bread's life.
    assert!((food_advance(0.0, 1.0, rate(20.0), DAY as u64) - 1.0).abs() < 1e-6);
    assert_eq!(ticks_left(0.0, 0.0), None);
    assert_eq!(ticks_left(0.5, 1.0), Some(48_000));
    assert_eq!(food_ticks_left(0.5, 2.0, 1.0), Some(24_000));
}

#[test]
fn only_sturdy_tops_take_a_part() {
    assert!(sturdy_top("minecraft:stone"));
    assert!(sturdy_top("minecraft:oak_planks"));
    assert!(!sturdy_top("minecraft:oak_fence"));
    assert!(!sturdy_top("minecraft:white_carpet"));
    assert!(!sturdy_top("foundry_settlements:placed_part_heart"), "no part on a part");
    assert!(!sturdy_top("minecraft:lava"));
}

#[test]
fn jade_lines_for_a_placed_part() {
    let l = jade_lines("Heart", 0.5, 1.0);
    assert_eq!(l[0].to_english(), "Heart: spoils in 2.0 days");
    assert_eq!(l[1].to_english(), "Not in a freezer: spoiling");
    assert_eq!(jade_lines("Heart", 0.5, 0.0)[0].to_english(), "Heart: frozen, does not spoil");
    assert_eq!(jade_lines("Heart", 1.0, 1.0)[0].to_english(), "Heart: rotten");
    assert_eq!(jade_carrying("Heart", 0.0, 4.0).to_english(), "Carrying Heart (1.0 days)");
}
