use super::super::event::*;
use super::super::insects::pick_kind;
use super::super::*;
use crate::core::body::Rng;
use crate::core::camp::Camp;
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
fn cluster_stays_close_without_touching_and_outbreak_is_booked() {
    let candidates: Vec<_> = (-10..=10).map(|x| [x, 0, 0]).collect();
    let hives = pick_cluster([0, 0, 0], candidates, 6, &mut Rng::new(1), &|p| p[0] >= 0);
    assert!(hives.iter().all(|h| h[0] >= 0));
    assert!(hives.len() > 1 && hives.len() <= 6);
    for (i, a) in hives.iter().enumerate() {
        assert!(a[0].abs() <= CLUSTER_RADIUS);
        assert!(hives[..i].iter().all(|b| (a[0] - b[0]).abs() > 1));
    }
    let mut camp = camp();
    assert_eq!(record_outbreak(&mut camp, &hives, 50), 1);
    assert_eq!(record_outbreak(&mut camp, &[[40, 0, 0]], 60), 2);
    let mut ids: Vec<_> = camp.infest_sites.iter().map(|s| s.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), hives.len() + 1);
    assert_eq!((camp.infest.last_outbreak, camp.infest.outbreaks), (60, 2));
    assert_eq!(camp.chronicle.last().map(|e| (e.what, e.name.clone())), Some((What::Infestation, "1".to_owned())));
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
