//! I2 hive tests.

mod clocks {
    use super::super::super::Hive;
    use super::super::super::hive::*;
    use super::super::super::Settings;

    fn go(hive: &mut Hive, now: u64) -> HiveStep {
        step(hive, now, 20.0, 0, 0, 1, 0, &Settings::default())
    }

    #[test]
    fn an_unscheduled_hive_only_schedules_on_its_first_step() {
        let mut h = Hive::default();
        assert_eq!(go(&mut h, 1_000), HiveStep::default());
        assert_eq!((h.born, h.next_insect, h.next_spread), (1_000, 1_000 + INSECT_TICKS, 1_000 + SPREAD_TICKS));
        assert!((1_000 + JELLY_MIN_TICKS..=1_000 + JELLY_MAX_TICKS).contains(&h.next_jelly));
    }

    #[test]
    fn each_clock_acts_when_due_and_an_unloaded_hive_catches_up_once() {
        let mut h = new_hive(100, 1, (0, 0));
        assert_eq!(go(&mut h, 100 + INSECT_TICKS - 1), HiveStep::default());
        assert!(go(&mut h, 100 + INSECT_TICKS).spawn_insect);
        let late = 10 * SPREAD_TICKS;
        assert_eq!(go(&mut h, late), HiveStep { spawn_insect: true, spread: true, drop_jelly: JELLY_DROP });
        assert_eq!(go(&mut h, late + 1), HiveStep::default());
        assert_eq!((h.next_insect, h.next_spread), (late + INSECT_TICKS, late + SPREAD_TICKS));
    }

    #[test]
    fn jelly_comes_every_10400_to_12000_ticks_until_forty_lie_next_to_the_hive() {
        let rules = Settings::default();
        let (mut h, mut now, mut drops) = (new_hive(1, 3, (0, 0)), 1, Vec::new());
        while drops.len() < 20 {
            let at = h.next_jelly;
            assert!((JELLY_MIN_TICKS..=JELLY_MAX_TICKS).contains(&(at - now)));
            now = at;
            drops.push(step(&mut h, now, 20.0, 0, 0, 1, 39, &rules).drop_jelly);
        }
        assert!(drops.iter().all(|&n| n == JELLY_DROP));
        let at = h.next_jelly;
        assert_eq!(step(&mut h, at, 20.0, 0, 0, 1, JELLY_CROWD, &rules).drop_jelly, 0);
        assert!(h.next_jelly > at);
    }

    #[test]
    fn jelly_by_its_hive_lives_long_enough_for_two_drops() {
        assert_eq!(jelly_extra_life(true, true), JELLY_LIFE_TICKS);
        assert!(JELLY_LIFE_TICKS as u64 > 2 * JELLY_MAX_TICKS);
        for (jelly, beside) in [(true, false), (false, true), (false, false)] {
            assert_eq!(jelly_extra_life(jelly, beside), 0);
        }
    }

    #[test]
    fn a_sleeping_or_switched_off_hive_is_not_awake() {
        let rules = Settings::default();
        assert!(is_awake(20.0, &rules));
        assert!(!is_awake(-20.0, &rules));
        assert!(!is_awake(20.0, &Settings { enabled: false, ..rules }));
    }

    #[test]
    fn caps_hold_insects_and_spread() {
        let rules = Settings { insect_cap: 5, max_hives: 3, ..Settings::default() };
        let run = |here, all, hives, rules: &Settings| {
            let mut h = new_hive(1, 1, (0, 0));
            step(&mut h, SPREAD_TICKS + 1, 20.0, here, all, hives, 0, rules)
        };
        assert!(run(1, 4, 2, &rules).spawn_insect && run(1, 4, 2, &rules).spread);
        assert!(!run(INSECTS_PER_HIVE, 4, 2, &rules).spawn_insect);
        assert!(!run(0, 5, 2, &rules).spawn_insect);
        assert!(!run(0, 0, 3, &rules).spread);
        assert!(!run(0, 0, 0, &Settings { spread: false, ..rules }).spread);
        assert_eq!(run(0, 0, 0, &Settings { enabled: false, ..rules }), HiveStep::default());
    }

    #[test]
    fn a_cold_hive_sleeps_and_keeps_its_clocks() {
        assert!(is_dormant(DORMANT_TEMP_C) && is_dormant(-40.0) && is_dormant(f32::NAN));
        assert!(!is_dormant(-16.9));
        let mut h = new_hive(1, 1, (0, 0));
        let before = h;
        assert_eq!(step(&mut h, 100_000, -20.0, 0, 0, 1, 0, &Settings::default()), HiveStep::default());
        assert_eq!(h, before);
        assert!(go(&mut h, 100_001).spawn_insect);
    }

    #[test]
    fn spread_keeps_clear_of_the_cells_around_a_hive() {
        let others = [[0, 0, 0], [5, 0, 0]];
        for p in [[1, 0, 0], [0, 1, 1], [-1, -1, -1], [4, 0, 1], [0, 0, 0]] {
            assert!(!spread_clear(p, &others), "{p:?}");
        }
        for p in [[2, 0, 0], [0, 2, 0], [3, 0, 2]] {
            assert!(spread_clear(p, &others), "{p:?}");
        }
    }

    #[test]
    fn ageing_brings_clocks_due_without_unscheduling_them() {
        let mut h = new_hive(20_000, 1, (0, 0));
        age(&mut h, 12_000);
        assert!(due(h.next_jelly, 20_000) && due(h.next_insect, 20_000) && !due(h.next_spread, 20_000));
        age(&mut h, 1_000_000);
        assert_eq!((h.next_insect, h.next_spread, h.next_jelly), (1, 1, 1));
        let mut blank = Hive::default();
        age(&mut blank, 5);
        assert_eq!(blank, Hive::default());
    }
}
