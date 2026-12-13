use super::super::event::*;
use super::super::insects::pick_kind;
use super::super::*;
use crate::core::body::Rng;
use crate::core::camp::Camp;
use crate::core::Pos;
use crate::core::chronicle::What;
use crate::core::thoughts::DAY;

fn camp() -> Camp {
    Camp::new(7, "Deephold", [0, 64, 0])
}

#[test]
fn day_gates_cooldown_and_switches() {
    let rules = Settings::default();
    let mut camp = camp();
    assert!(!can_start(&camp, 9, false, false, &rules));
    assert!(can_start(&camp, 10, false, false, &rules));
    record_outbreak(&mut camp, &[[1, 2, 3]], 10 * DAY + 5);
    assert!(!can_start(&camp, 29, false, false, &rules));
    assert!(can_start(&camp, 30, false, false, &rules));
    assert!(!can_start(&camp, 30, true, false, &rules));
    assert!(!can_start(&camp, 30, false, true, &rules));
    assert!(!can_start(&camp, 30, false, false, &Settings { enabled: false, ..rules }));
}

#[test]
fn forced_refusals_name_their_cause_and_cap_counts_standing_hives() {
    let rules = Settings { max_hives: 2, ..Settings::default() };
    let mut camp = camp();
    assert_eq!(blocked(&camp, false, false, &|_| true, &rules), None);
    assert_eq!(blocked(&camp, true, false, &|_| true, &rules), Some(Refusal::Peaceful));
    assert_eq!(blocked(&camp, false, true, &|_| true, &rules), Some(Refusal::Raid));
    assert_eq!(blocked(&camp, false, false, &|_| true, &Settings { enabled: false, ..rules }), Some(Refusal::Off));
    record_outbreak(&mut camp, &[[1, 2, 3], [5, 2, 3]], 1);
    assert_eq!(blocked(&camp, false, false, &|_| true, &rules), Some(Refusal::Full));
    prune_hives(&mut camp, |p| p == [1, 2, 3]);
    assert_eq!(standing_hives(&camp), 1);
    assert_eq!(blocked(&camp, false, false, &|_| true, &rules), None);
}

#[test]
fn hive_count_follows_raid_level() {
    for (level, expected) in [(0, 1), (149, 1), (150, 2), (750, 6), (5_000, 6)] {
        assert_eq!(hive_count(level), expected);
    }
}

#[test]
fn daily_roll_happens_once_and_succeeds_about_a_third_of_the_time() {
    let rules = Settings::default();
    let mut camp = camp();
    let mut due = 0;
    for day in 10..2_010 {
        daily(&mut camp, day * DAY, false, &rules);
        due += u32::from(camp.infest.search_left == SEARCH_BATCHES);
        camp.infest.search_left = 0;
        daily(&mut camp, day * DAY + 100, false, &rules);
        assert_eq!(camp.infest.search_left, 0);
    }
    assert!((600..800).contains(&due), "{due}");
    daily(&mut camp, 3_000 * DAY, true, &rules);
    assert_eq!(camp.infest.search_left, 0);
}

#[test]
fn outbreak_is_booked() {
    let mut camp = camp();
    assert_eq!(record_outbreak(&mut camp, &[[0, 0, 0], [3, 0, 0]], 50), 1);
    assert_eq!(record_outbreak(&mut camp, &[[40, 0, 0]], 60), 2);
    let mut ids: Vec<_> = camp.infest_sites.iter().map(|s| s.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3);
    assert_eq!((camp.infest.last_outbreak, camp.infest.outbreaks), (60, 2));
    assert_eq!(camp.chronicle.last().map(|e| (e.what, e.name.clone())), Some((What::Infestation, "1".to_owned())));
}

/// Runs a search to its end; returns the result and the most cells any tick looked at.
fn run(camp: &mut Camp, count: usize, weight: &dyn Fn(Pos, &[Pos]) -> f32) -> (Progress, usize, u32) {
    let (mut rng, mut most, mut ticks) = (Rng::new(5), 0, 0);
    let mut drawn = 0i32;
    loop {
        let mut looked = 0;
        let mut draws = 0;
        let progress = advance(&mut camp.infest, count, &mut rng, &mut |_| { draws += 1; drawn += 1; [drawn % 7, 0, 0] }, &mut |p, chosen| { looked += 1; weight(p, chosen) }, &|| false);
        most = most.max(looked).max(draws);
        ticks += 1;
        assert!(ticks < 200, "search never ends");
        if progress != Progress::Searching {
            return (progress, most, ticks);
        }
    }
}

#[test]
fn a_tick_never_looks_at_more_than_64_cells_even_with_repeated_commands() {
    let mut camp = camp();
    begin(&mut camp, 9).unwrap();
    assert_eq!(begin(&mut camp, 9), Err(Refusal::Busy));
    camp.infest.search_left -= 3;
    assert_eq!(begin(&mut camp, 8), Err(Refusal::Busy));
    assert_eq!((camp.infest.search_left, camp.infest.search.by), (SEARCH_BATCHES - 3, Some(9)));
    daily(&mut camp, 500 * DAY, false, &Settings::default());
    assert_eq!((camp.infest.search_left, camp.infest.search.by), (SEARCH_BATCHES - 3, Some(9)));
    let (progress, most, ticks) = run(&mut camp, 6, &|_, _| 0.0);
    assert_eq!((progress, most, ticks), (Progress::Failed, CELLS_PER_TICK, SEARCH_BATCHES - 3));
    assert_eq!(finish(&mut camp.infest), Some(9));
    assert!(begin(&mut camp, 8).is_ok());
}

#[test]
fn extra_hives_are_searched_across_ticks_close_and_apart() {
    let mut camp = camp();
    begin(&mut camp, 1).unwrap();
    let (Progress::Found(hives), most, ticks) = run(&mut camp, 6, &|p, _| f32::from(p[1] == 0 && p[2].abs() < 2)) else { panic!("no hives") };
    assert!(most <= CELLS_PER_TICK && ticks > 2);
    assert!(hives.len() > 1 && hives.len() <= 6);
    for (i, a) in hives.iter().enumerate() {
        assert!((0..3).map(|k| (a[k] - hives[0][k]).pow(2)).sum::<i32>() <= CLUSTER_RADIUS * CLUSTER_RADIUS);
        assert!(hives[..i].iter().all(|b| (0..3).any(|k| (a[k] - b[k]).abs() > 1)));
    }
}

/// A floor of `x` by `z` cells next to a hive at the origin.
fn floor(x: i32, z: i32) -> impl Fn(Pos) -> bool {
    move |p| p[1] == 0 && (1..=x).contains(&p[0]) && (0..z).contains(&p[2])
}

#[test]
fn a_hive_needs_room_for_two_guards_or_none_is_planned() {
    let all = |_: &str| true;
    assert_eq!(plan_guards(&[[0, 0, 0]], &all, &floor(1, 1)), None);
    let guards = plan_guards(&[[0, 0, 0]], &all, &floor(2, 1)).unwrap();
    assert_eq!(guards.iter().map(|g| g.kind).collect::<Vec<_>>(), ["minecraft:silverfish", "minecraft:cave_spider"]);
    assert_ne!(guards[0].cell, guards[1].cell);
    assert_eq!(plan_guards(&[[0, 0, 0], [0, 0, 9]], &all, &floor(2, 1)), None);
    let off = plan_guards(&[[0, 0, 0]], &|k| k == "minecraft:cave_spider", &floor(2, 1)).unwrap();
    assert!(off.iter().all(|g| g.kind == "minecraft:cave_spider"));
    assert_eq!(plan_guards(&[[0, 0, 0]], &|_| false, &floor(4, 4)), None);
}

#[test]
fn spiders_only_need_two_separate_wide_floors() {
    let spiders = |k: &str| k == "minecraft:spider";
    assert_eq!(plan_guards(&[[0, 0, 0]], &spiders, &floor(4, 1)), None);
    assert_eq!(plan_guards(&[[0, 0, 0]], &spiders, &floor(2, 3)), None);
    let guards = plan_guards(&[[0, 0, 0]], &spiders, &floor(2, 4)).unwrap();
    assert_eq!(guards.len(), GUARDS);
    assert!(guards.iter().all(|g| g.kind == "minecraft:spider" && floor(2, 4)(g.cell)));
    assert!((guards[0].cell[2] - guards[1].cell[2]).abs() >= 2);
}

#[test]
fn guard_kinds_take_turns_and_another_kind_takes_an_off_or_oversized_turn() {
    let all = |_: &str| true;
    let turns: Vec<_> = (0..3).map(|i| pick_kind(true, i, &all).unwrap()).collect();
    assert_eq!(turns, ["minecraft:silverfish", "minecraft:cave_spider", "minecraft:spider"]);
    assert_eq!(pick_kind(false, 2, &all), Some("minecraft:cave_spider"));
    for off in INSECTS {
        for index in 0..3 {
            let kind = pick_kind(true, index, &|k| k != off).unwrap();
            assert_ne!(kind, off);
        }
    }
    assert_eq!(pick_kind(true, 0, &|k| k == "minecraft:spider"), Some("minecraft:spider"));
    assert_eq!(pick_kind(false, 0, &|k| k == "minecraft:spider"), None);
}

#[test]
fn no_infestation_starts_with_every_insect_switched_off() {
    let rules = Settings::default();
    let camp = camp();
    assert_eq!(blocked(&camp, false, false, &|_| false, &rules), Some(Refusal::NoInsects));
    for only in INSECTS {
        assert_eq!(blocked(&camp, false, false, &|k| k == only, &rules), None);
    }
}

#[test]
fn a_cramped_floor_is_read_once_per_cell_and_a_spent_tick_carries_on() {
    let calls = std::cell::Cell::new(0);
    let asked = std::cell::Cell::new(0);
    let read = |p: Pos| {
        calls.set(calls.get() + 1);
        p[1] == 0 && p[2] == 0 && p[0] % 2 != 0
    };
    let cache = Cache::new(read);
    let stands = |p: Pos| {
        asked.set(asked.get() + 1);
        cache.get(p)
    };
    let hives: Vec<Pos> = (0..6).map(|i| [i * 2, 0, 0]).collect();
    let first = plan_guards(&hives, &|_| true, &stands);
    let reads = calls.get();
    assert!(asked.get() > 5 * reads, "{} calls, {reads} reads", asked.get());
    assert_eq!(plan_guards(&hives, &|_| true, &stands), first);
    assert_eq!(calls.get(), reads);

    let mut camp = camp();
    begin(&mut camp, 1).unwrap();
    let mut looked = 0;
    let progress = advance(&mut camp.infest, 6, &mut Rng::new(1), &mut |_| [0, 0, 0], &mut |_, _| { looked += 1; 0.0 }, &|| true);
    assert_eq!((progress, looked), (Progress::Searching, 1));
}

mod mining {
    use super::super::super::event::*;
    use super::super::super::{Settings, SiteKind};
    use crate::core::camp::Camp;
    use crate::core::thoughts::DAY;

    fn camp() -> Camp {
        let mut camp = Camp::new(7, "Deephold", [0, 64, 0]);
        camp.rt.infest_rules = Settings { mining_permille: 100, ..Settings::default() };
        camp
    }

    #[test]
    fn mining_needs_depth_the_roll_and_five_days_between() {
        let rules = Settings::default();
        assert!(mining_triggered(-1, 100, 0, &rules, 0));
        assert!(mining_triggered(-1, 100, 0, &rules, 1_000));
        assert!(!mining_triggered(-1, 100, 0, &rules, 1));
        assert!(!mining_triggered(0, 100, 0, &rules, 0));
        assert!(!mining_triggered(-1, 100 + MINING_COOLDOWN - 1, 100, &rules, 0));
        assert!(mining_triggered(-1, 100 + MINING_COOLDOWN, 100, &rules, 0));
        assert_eq!(MINING_COOLDOWN, 5 * DAY);
        assert!(!mining_triggered(-1, 100, 0, &Settings { enabled: false, ..rules }, 0));
        assert!(!mining_triggered(-1, 100, 0, &Settings { mining_permille: 0, ..rules }, 0));
    }

    /// Digs rock until a nest wakes; `None` after 2000 blocks.
    fn dig(camp: &mut Camp, block: &str, y: i32, peaceful: bool) -> Option<u32> {
        (0..2_000).find_map(|x| {
            mined(camp, [x, y, 3], block, 500, peaceful);
            camp.infest.wake.take().map(|(_, n)| n)
        })
    }

    #[test]
    fn deep_rock_wakes_three_to_six_insects_once() {
        let mut deep = camp();
        let n = dig(&mut deep, "minecraft:deepslate", -20, false).expect("a nest wakes");
        assert!((3..=6).contains(&n));
        assert_eq!(deep.infest.last_mining, 500);
        assert_eq!(dig(&mut deep, "minecraft:deepslate", -20, false), None);
        assert!(dig(&mut camp(), "minecraft:deepslate_iron_ore", -20, false).is_some());
        for (block, y, peaceful) in [("minecraft:dirt", -20, false), ("minecraft:stone", 5, false), ("minecraft:stone", -20, true)] {
            assert_eq!(dig(&mut camp(), block, y, peaceful), None, "{block} {y} {peaceful}");
        }
    }

    #[test]
    fn a_hive_block_is_tracked_once_and_pruned_when_gone() {
        let mut camp = camp();
        assert!(track_hive(&mut camp, [1, 2, 3], 0));
        assert!(!track_hive(&mut camp, [1, 2, 3], 4));
        assert!(track_hive(&mut camp, [9, 2, 3], 4));
        assert_eq!(camp.infest_sites.iter().map(|s| (s.kind, s.outbreak)).collect::<Vec<_>>(), [(SiteKind::Hive, None), (SiteKind::Hive, Some(4))]);
        let gone = prune_hives(&mut camp, |p| p == [9, 2, 3]);
        assert_eq!(gone.iter().map(|s| s.pos).collect::<Vec<_>>(), [[9, 2, 3]]);
        assert_eq!(standing_hives(&camp), 1);
    }

    #[test]
    fn a_lost_hive_releases_insects_that_stay_only_while_the_outbreak_has_a_hive() {
        let rules = Settings::default();
        let mut camp = camp();
        track_hive(&mut camp, [1, 2, 3], 4);
        assert_eq!(avengers(&camp, 4, 0, false, &rules), Some(true));
        assert_eq!(avengers(&camp, 5, 0, false, &rules), Some(false));
        prune_hives(&mut camp, |_| true);
        assert_eq!(avengers(&camp, 4, 0, false, &rules), Some(false));
        assert_eq!(avengers(&camp, 4, 1, false, &rules), None);
        assert_eq!(avengers(&camp, 4, 0, true, &rules), None);
        assert_eq!(avengers(&camp, 4, 0, false, &Settings { enabled: false, ..rules }), None);
    }

    #[test]
    fn a_miner_nest_spawns_on_separate_free_cells() {
        let floor = |p: [i32; 3]| p[1] == 0 && p[0].abs() <= 2 && p[2].abs() <= 2;
        let mut taken = Vec::new();
        let guards = plan_spawns([0, 0, 0], 6, 1, &mut taken, &|_| true, &floor);
        assert_eq!(guards.len(), 6);
        for (i, g) in guards.iter().enumerate() {
            assert!(guards[..i].iter().all(|o| o.cell != g.cell));
        }
        assert!(plan_spawns([0, 0, 0], 3, 0, &mut Vec::new(), &|_| false, &floor).is_empty());
    }
}
