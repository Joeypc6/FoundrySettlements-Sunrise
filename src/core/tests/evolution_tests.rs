//! FACTIONS-EVO E1.

use super::*;
use crate::core::rules::Rules;

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Normal play (FACTIONS-EVO 2.3): per day 1 day of time, 40 colony points, 500 industry points and one
/// kill; one camp destroyed every 30 days.
fn normal_day(day: u32) -> DayInput {
    DayInput { has_colony: true, colony_points: 40.0, industry_points: 500, destroyed: u32::from(day % 30 == 10), kills: 1 }
}

fn normal_play(rules: &Rules, days: u32) -> Evolution {
    let mut e = Evolution::default();
    for day in 0..days {
        e.add_day(rules, &normal_day(day));
    }
    e
}

#[test]
fn evo_formula_and_monotone() {
    let rules = Rules::default();
    let mut e = Evolution::default();
    assert_eq!(e.factor(), 0.0);
    e.time = 1.0;
    assert!(close(e.factor(), 0.5, 1e-12));
    e.time = 3.0;
    assert!(close(e.factor(), 0.75, 1e-12));
    // A small step adds (1 - evo)^2 x dS.
    let before = e.factor();
    let sum = e.sum();
    e.add_day(&rules, &DayInput { kills: 1, ..DayInput::default() });
    let ds = e.sum() - sum;
    assert!(close(ds, 0.00072, 1e-12));
    assert!(close(e.factor() - before, (1.0 - before).powi(2) * ds, 1e-6));
    // It only rises and never reaches 1, even with hostile inputs.
    let mut last = e.factor();
    for day in 0..400 {
        let odd = DayInput { colony_points: if day % 2 == 0 { -50.0 } else { f64::NAN }, ..normal_day(day) };
        e.add_day(&rules, &odd);
        assert!(e.factor() >= last && e.factor() < 1.0);
        last = e.factor();
    }
}

#[test]
fn normal_play_is_half_at_day_60() {
    let rules = Rules::default();
    let e = normal_play(&rules, 60);
    assert!(close(e.sum(), 0.989, 0.001), "{}", e.sum());
    assert!(close(e.factor(), 0.497, 0.002), "{}", e.factor());
    for (days, want) in [(15, 0.2), (40, 0.4), (90, 0.6)] {
        let got = normal_play(&rules, days).factor();
        assert!(close(got, want, 0.012), "day {days}: {got}");
    }
    assert!(close(normal_play(&rules, 120).factor(), 0.66, 0.012));
}

#[test]
fn idle_world_day_60() {
    let rules = Rules::default();
    let mut e = Evolution::default();
    let idle = DayInput { has_colony: true, ..DayInput::default() };
    for _ in 0..60 {
        e.add_day(&rules, &idle);
    }
    assert!(close(e.factor(), 0.28, 0.005), "{}", e.factor());
    for _ in 0..90 {
        e.add_day(&rules, &idle);
    }
    assert!(close(e.factor(), 0.50, 0.005), "{}", e.factor());
    // No colony, no time.
    let mut empty = Evolution::default();
    empty.add_day(&rules, &DayInput::default());
    assert_eq!(empty, Evolution::default());
}

#[test]
fn order_independent_and_lazy_equals_daily() {
    let rules = Rules::default();
    let forward = normal_play(&rules, 100);
    let mut backward = Evolution::default();
    for day in (0..100).rev() {
        backward.add_day(&rules, &normal_day(day));
    }
    assert!(close(forward.factor(), backward.factor(), 1e-12));
    // A hundred idle days at once equal a hundred daily steps.
    let mut daily = Evolution::default();
    for _ in 0..100 {
        daily.add_day(&rules, &DayInput { has_colony: true, ..DayInput::default() });
    }
    let lazy = Evolution { time: 100.0 * 0.0066, ..Evolution::default() };
    assert!(close(daily.factor(), lazy.factor(), 1e-12));
}

#[test]
fn breakdown_sums_to_factor() {
    assert_eq!(Evolution::default().breakdown(), [0.0; 4]);
    let e = normal_play(&Rules::default(), 60);
    let parts = e.breakdown();
    assert!(close(parts.iter().sum(), e.factor(), 1e-12));
    for (got, want) in parts.iter().zip([0.396, 0.240, 0.252, 0.101]) {
        assert!(close(*got, want * e.factor() / e.sum(), 0.001), "{got} {want}");
    }
    let text = e.describe().to_english();
    assert!(text.starts_with("Evolution 0.497 (Iron): time 0.199, "), "{text}");
}

#[test]
fn config_weights_are_used_and_apply_only_forward() {
    let mut rules = Rules::default();
    let all = DayInput { has_colony: true, colony_points: 10.0, industry_points: 1000, destroyed: 1, kills: 1 };
    let mut e = Evolution::default();
    e.add_day(&rules, &all);
    assert!(close(e.time, 0.0066, 1e-12));
    assert!(close(e.colony, 0.0010, 1e-12));
    assert!(close(e.industry, 0.0084, 1e-12));
    assert!(close(e.fighting, 0.029 + 0.00072, 1e-12));
    for (key, value) in [
        ("evolution_time_weight", "1000000"),
        ("evolution_colony_weight", "0"),
        ("evolution_industry_weight", "1000"),
        ("evolution_destroy_weight", "2000"),
        ("evolution_kill_weight", "3000"),
    ] {
        rules.set(key, value).unwrap();
    }
    let before = e;
    e.add_day(&rules, &all);
    assert!(close(e.time - before.time, 1.0, 1e-12));
    assert_eq!(e.colony, before.colony);
    assert!(close(e.industry - before.industry, 0.001, 1e-12));
    assert!(close(e.fighting - before.fighting, 0.005, 1e-12));
    // Off: every sum freezes and nothing is gathered.
    rules.set("evolution_enabled", "false").unwrap();
    let frozen = e;
    e.add_day(&rules, &all);
    assert_eq!(e, frozen);
    let mut today = Today::default();
    assert!(!today.placed(&rules, [0, 0, 0]));
    today.smelted(&rules);
    today.killed(&rules);
    today.destroyed(&rules);
    assert_eq!(today, Today::default());
}

#[test]
fn colony_points_count_the_largest_camp_fully() {
    assert_eq!(camp_points(10, 20, 1000.0), 40.0);
    assert_eq!(colony_points(&[]), 0.0);
    assert_eq!(colony_points(&[40.0]), 40.0);
    assert_eq!(colony_points(&[8.0, 40.0, 12.0]), 45.0);
}

#[test]
fn industry_cap() {
    let mut rules = Rules::default();
    let mut e = Evolution::default();
    e.add_day(&rules, &DayInput { industry_points: 1_000_000, ..DayInput::default() });
    assert!(close(e.industry, 5.0 * 0.0084, 1e-12));
    rules.set("evolution_industry_daily_cap", "3").unwrap();
    let mut today = Today::default();
    assert!(today.placed(&rules, [0, 0, 0]));
    today.smelted(&rules);
    today.smelted(&rules);
    assert_eq!(today.industry, 3);
    assert!(!today.placed(&rules, [1, 0, 0]), "past the cap nothing counts or is remembered");
}

#[test]
fn a_position_counts_once_a_day() {
    let rules = Rules::default();
    let mut s = EvoState::default();
    assert!(s.today.placed(&rules, [4, 64, 4]));
    for _ in 0..10_000 {
        assert!(!s.today.placed(&rules, [4, 64, 4]), "place and break farms nothing");
    }
    assert!(s.today.placed(&rules, [4, 65, 4]));
    assert_eq!(s.today.industry, 2);
    // The next day it counts again.
    s.end_day(&rules, true, 0.0, 0);
    assert_eq!(s.today, Today::default());
    assert!(s.today.placed(&rules, [4, 64, 4]));
}

#[test]
fn the_remembered_positions_are_bounded() {
    let mut rules = Rules::default();
    rules.set("evolution_industry_daily_cap", "1000000").unwrap();
    let mut today = Today::default();
    for x in 0..(MAX_PLACED_POSITIONS as i32 + 10) {
        today.placed(&rules, [x, 0, 0]);
    }
    assert_eq!(today.industry as usize, MAX_PLACED_POSITIONS);
}

#[test]
fn a_day_ends_once_and_takes_workers_and_today() {
    let rules = Rules::default();
    let mut s = EvoState::default();
    assert!(!s.new_day(5 * DAY + 3), "the first tick only notes the day");
    assert!(!s.new_day(6 * DAY - 1));
    assert!(s.new_day(6 * DAY));
    assert!(!s.new_day(6 * DAY + 1));
    assert!(!s.new_day(0), "the day never goes back");
    s.today.killed(&rules);
    s.today.destroyed(&rules);
    s.today.smelted(&rules);
    assert_eq!(s.end_day(&rules, true, 40.0, 8), None);
    assert!(close(s.evolution.industry, 0.162 * 0.0084, 1e-12));
    assert!(close(s.evolution.fighting, 0.029 + 0.00072, 1e-12));
    assert!(close(s.evolution.colony, 0.004, 1e-12));
    // Crossing a threshold is reported once.
    s.evolution.set_permille(199);
    assert_eq!(s.end_day(&rules, true, 40.0, 8), Some(1));
    assert_eq!(s.end_day(&rules, true, 40.0, 8), None);
}

#[test]
fn old_saves_load_at_zero_and_the_state_round_trips() {
    for old in ["", "{}", "garbage", r#"{"evolution":{}}"#] {
        let s = EvoState::decode(old);
        assert_eq!(s.evolution.factor(), 0.0, "{old}");
        assert_eq!(s.day, None);
    }
    assert_eq!(EvoState::decode(r#"{"evolution":{"time":1.0}}"#).evolution.factor(), 0.5);
    // Today's counters are saved; the remembered positions are not.
    let rules = Rules::default();
    let mut s = EvoState::default();
    s.new_day(DAY * 3);
    s.end_day(&rules, true, 12.0, 2);
    s.today.killed(&rules);
    s.today.smelted(&rules);
    assert_eq!(EvoState::decode(&s.encode()), s);
}

#[test]
fn debug_set_keeps_the_shares() {
    let mut e = Evolution::default();
    e.set_permille(650);
    assert!(close(e.factor(), 0.65, 1e-9) && close(e.time, e.sum(), 1e-12));
    let mut e = normal_play(&Rules::default(), 60);
    let share = e.time / e.sum();
    e.set_permille(100);
    assert!(close(e.factor(), 0.1, 1e-9) && close(e.time / e.sum(), share, 1e-12));
    e.set_permille(5000);
    assert!(close(e.factor(), 0.999, 1e-9));
    e.set_permille(0);
    assert_eq!(e.factor(), 0.0);
}

#[test]
fn tier_thresholds() {
    for (evo, want) in [(0.0, 0), (0.1999, 0), (0.2, 1), (0.3999, 1), (0.4, 2), (0.6, 3), (0.8, 4), (0.8999, 4), (0.9, 5), (0.999, 5)] {
        assert_eq!(tier(evo), want, "{evo}");
    }
    assert_eq!((faction_tier(0.0, true), faction_tier(0.5, true), faction_tier(0.5, false)), (0, 1, 2));
    assert_eq!(tier_crossed(2).to_english(), "The factions grow stronger: Iron.");
}

#[test]
fn tier_gear_and_extras() {
    assert_eq!(gear(0).armour, Armour::None);
    assert_eq!((gear(2).armour, gear(2).quality, gear(2).enchanted_weapons), (Armour::Iron, Quality::Good, false));
    assert_eq!((gear(5).armour, gear(5).chief_quality, gear(5).enchanted_weapons), (Armour::DiamondNetheriteChiefs, Quality::Legendary, true));
    // Extras join the MineColonies horde at the higher tiers only.
    for t in 0..2 {
        assert_eq!(extras(t, 100), Extras::default(), "tier {t}");
    }
    assert_eq!(extras(2, 9), Extras::default());
    assert_eq!(extras(2, 10), Extras { witches: 1, evokers: 1, ..Extras::default() });
    assert_eq!(extras(3, 24), Extras { witches: 1, evokers: 1, ravagers: 2, ..Extras::default() });
    assert_eq!(extras(4, 24), Extras { witches: 1, evokers: 1, ravagers: 2, ravager_riders: true, elite_chiefs: 1 });
    assert_eq!(extras(5, 40).elite_chiefs, 4);
    assert_eq!(extras(5, 3).elite_chiefs, 1);
}

#[test]
fn raid_mods_at_0_05_09() {
    let zero = raid_mods(0.0);
    assert_eq!(zero, RaidMods { size_mult: 1.0, nights_mult: 1.0, tier: 0 });
    let half = raid_mods(0.5);
    assert!(close(half.size_mult, 1.75, 1e-12));
    assert_eq!((half.average_nights(14), half.min_nights(10), half.tier), (11, 8, 2));
    let late = raid_mods(0.9);
    assert!(close(late.size_mult, 2.35, 1e-12));
    assert_eq!((late.average_nights(14), late.min_nights(10), late.tier), (8, 6, 5));
    // The floors hold for high configured values.
    assert_eq!((late.average_nights(6), late.min_nights(4)), (5, 3));
}

#[test]
fn the_night_floors_never_raise_a_configured_value() {
    for configured in 0..=40 {
        // evo 0 is the configuration exactly.
        assert_eq!(raid_mods(0.0).average_nights(configured), configured);
        assert_eq!(raid_mods(0.0).min_nights(configured), configured);
        for permille in [1, 200, 500, 900, 999] {
            let m = raid_mods(f64::from(permille) / 1000.0);
            assert!(m.average_nights(configured) <= configured);
            assert!(m.min_nights(configured) <= configured);
        }
    }
    // RAIDS' PC proof: average 2, min 1 stays so at any evolution.
    let late = raid_mods(0.9);
    assert_eq!((late.average_nights(2), late.min_nights(1)), (2, 1));
}
