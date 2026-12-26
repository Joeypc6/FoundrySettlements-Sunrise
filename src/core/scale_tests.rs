//! SCALE1-3 (#864, #865, #866): pacing and paused settlements, staggered passes and caps, event scoping.

use super::camp::{Camp, HUNGRY};
use super::claims::Claim;
use super::event_scope::{EventScope, Ground, REACH, Target, Weapon, may_target, owner_of};
use super::event_structures::{Pending, Then};
use super::events::{LightOffsetEffect, PowerOutageEffect, TempOffsetEffect};
use super::permissions::Rank;
use super::pvp::{PvpPhase, PvpRaid};
use super::rules::Rules;
use super::temperature::{Climate, Dim};
use super::scheduler::{self, Cap, Laps, PARTS, Part, Pass, Perf, TICK_BUDGET, WINDOW};
use super::timing::{self, MC_DAY, SettlementClock, WAKE_LEAD, night_skip, settle};

const A: u128 = 0xA1;
const B: u128 = 0xB2;
const GUEST: u128 = 0xC3;
const NOW: u64 = 100_000;

fn camp(owner: u128, name: &str, id: u32, x: i32) -> Camp {
    let mut c = Camp::new(owner, name, [x, 64, 0]);
    c.colony_id = id;
    c.rt.last_tick = Some(NOW);
    for k in 0..2 {
        c.recruit(owner * 100 + k, &format!("{name}{k}"), 0).unwrap();
    }
    c.colonists.iter_mut().for_each(|p| p.traits.clear());
    c
}

fn reload(c: &Camp) -> Camp {
    serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap()
}

fn raid(from: &mut Camp, to: &Camp, phase: PvpPhase) {
    from.pvp.outgoing = Some(PvpRaid { target_owner: to.owner, target_name: to.name.clone(), phase, ..PvpRaid::default() });
}

// ---- SCALE1

#[test]
fn a_minecraft_day_stands_for_three_and_a_half_days_of_the_story() {
    assert_eq!(MC_DAY, 24_000);
    assert_eq!(timing::story_days(7), 2 * MC_DAY);
    for span in [timing::DISEASE, timing::INSPIRATION, timing::SEASON, timing::WITHDRAWAL, timing::THREAT_GAP, timing::STARTUP] {
        assert!(span.min >= MC_DAY && span.min < span.max);
        for roll in [0, 1, 12_345, u64::MAX] {
            assert!((span.min..=span.max).contains(&span.at(roll)));
        }
    }
}

#[test]
fn only_a_jump_to_morning_counts_as_a_slept_night() {
    let bed = (5 * MC_DAY + 13_000, NOW);
    assert_eq!(night_skip(bed, (6 * MC_DAY, NOW + 1)), 10_999);
    assert_eq!(night_skip(bed, (bed.0 + 1, NOW + 1)), 0, "time only ran");
    assert_eq!(night_skip(bed, (5 * MC_DAY, NOW + 1)), 0, "set back");
    assert_eq!(night_skip(bed, (6 * MC_DAY + 6_000, NOW + 1)), 0, "/time set noon");
    assert_eq!(night_skip(bed, (9 * MC_DAY, NOW + 1)), 0, "days at once");
    assert_eq!(night_skip((6 * MC_DAY - 5, NOW), (6 * MC_DAY + 5, NOW + 10)), 0, "an ordinary dawn");
}

#[test]
fn a_skipped_night_starves_and_breaks_nobody() {
    let mut c = camp(A, "Oak", 1, 0);
    c.colonists[0].hunger = HUNGRY + 8.0;
    c.colonists[0].recreation.level = HUNGRY + 6.0;
    c.colonists[0].rest = 20.0;
    c.colonists[0].asleep = true;
    c.colonists[1].hunger = 3.0;
    c.trade.events.next_at = NOW + 5_000;
    c.mob_events.next_at = NOW + 200;
    let (body, breaks) = (c.colonists[0].body.clone(), c.colonists[0].mind.active.is_some());
    c.skip_night(10_999, NOW, 6 * MC_DAY);
    let [sleeper, starving] = &c.colonists[..] else { panic!() };
    assert!(sleeper.hunger > HUNGRY && sleeper.hunger < HUNGRY + 8.0, "{}", sleeper.hunger);
    assert!(sleeper.recreation.level > HUNGRY);
    assert!(sleeper.rest > 20.0, "slept");
    assert_eq!(starving.hunger, 3.0, "no worse than it went to bed");
    assert_eq!((sleeper.body.clone(), sleeper.mind.active.is_some()), (body, breaks));
    assert_eq!(c.trade.events.next_at, NOW + WAKE_LEAD, "due in the night, so soon after it");
    assert_eq!(c.mob_events.next_at, NOW + 200, "never later than it was");
}

#[test]
fn a_night_skip_leaves_a_paused_settlement_alone() {
    let mut c = camp(A, "Oak", 1, 0);
    c.set_running(false, NOW);
    let before = serde_json::to_string(&c).unwrap();
    c.skip_night(10_999, NOW, 6 * MC_DAY);
    assert_eq!(serde_json::to_string(&c).unwrap(), before);
}

#[test]
fn people_are_held_while_paused_and_let_go_after() {
    assert_eq!(timing::hold(true, false, false), Some(true));
    assert_eq!(timing::hold(true, true, true), None, "held already");
    assert_eq!(timing::hold(false, true, true), Some(false), "also one that loads long after");
    assert_eq!(timing::hold(false, false, true), None, "still for a reason of its own");
    assert_eq!(timing::hold(true, false, true), None, "and it stays that way");
    assert_eq!(timing::hold(false, false, false), None);
}

#[test]
fn deadlines_wait_while_a_settlement_is_paused_even_across_a_restart() {
    let mut c = camp(A, "Oak", 1, 0);
    c.trade.events.next_at = NOW + 700;
    c.trade.events.power_outages.push(PowerOutageEffect { id: "storm".into(), until: NOW + 300 });
    c.colonists[0].last_slept = NOW - 5_000;
    c.colonists[0].child_until = Some(NOW + 50);
    c.herd.clear();
    let hunger = c.colonists[0].hunger;

    assert!(c.set_running(false, NOW));
    assert!(!c.set_running(false, NOW + 1), "already paused");
    for t in 1..=1_000 {
        c.tick_paused(NOW + t);
    }
    let mut c = reload(&c);
    assert_eq!(c.clock.paused_since, Some(NOW));
    // The server was off, or the chunk of time was missed: it is made up for in one go.
    c.tick_paused(NOW + 40_000);
    assert!(c.set_running(true, NOW + 50_000));
    assert!(!c.clock.paused());
    assert_eq!(c.clock.frozen, 50_000);
    assert_eq!(c.trade.events.next_at, NOW + 50_700);
    assert_eq!(c.trade.events.power_outages[0].until, NOW + 50_300);
    assert_eq!(c.colonists[0].last_slept, NOW + 45_000);
    assert_eq!(c.colonists[0].child_until, Some(NOW + 50_050));
    assert_eq!(c.colonists[0].hunger, hunger);
    assert_eq!(c.rt.last_tick, Some(NOW + 50_000), "no catching up");
}

#[test]
fn a_stamp_of_zero_still_means_never() {
    let mut c = camp(A, "Oak", 1, 0);
    c.trade.events.last_big_threat_at = None;
    c.trade.events.next_at = 0;
    c.set_running(false, NOW);
    c.set_running(true, NOW + 500);
    assert_eq!((c.trade.events.next_at, c.trade.events.last_big_threat_at), (0, None));
}

#[test]
fn an_abandoned_settlement_is_still_abandoned_while_paused() {
    let mut c = camp(A, "Oak", 1, 0);
    c.rt.managers_in_range = Some(false);
    c.set_running(false, NOW);
    c.tick_paused(NOW + 100);
    assert_eq!(c.away_ticks, 100);
}

#[test]
fn a_settlement_runs_while_any_of_its_people_is_online() {
    let rules = Rules::default();
    let mut camps = vec![camp(A, "Oak", 1, 0), camp(B, "Elm", 2, 2_000)];
    camps[1].permissions.set_rank(GUEST, Rank::Member);
    assert!(settle(&mut camps, &rules, &[A], NOW));
    assert_eq!([camps[0].clock.paused(), camps[1].clock.paused()], [false, true]);
    assert!(settle(&mut camps, &rules, &[A, GUEST], NOW + 20), "a member is enough");
    assert!(!camps[1].clock.paused());
    camps[1].permissions.set_rank(GUEST, Rank::Visitor);
    settle(&mut camps, &rules, &[A, GUEST], NOW + 40);
    assert!(camps[1].clock.paused(), "a visitor is not");

    let target = reload(&camps[1]);
    raid(&mut camps[0], &target, PvpPhase::default());
    settle(&mut camps, &rules, &[A], NOW + 60);
    assert!(!camps[1].clock.paused(), "raided by players");
    camps[0].pvp.outgoing = None;
    settle(&mut camps, &Rules { offline_pause: false, ..Rules::default() }, &[], NOW + 80);
    assert!(camps.iter().all(|c| !c.clock.paused()), "switched off by the server");
}

#[test]
fn an_old_save_runs_with_the_rules_caps() {
    let mut save = serde_json::to_value(camp(A, "Oak", 1, 0)).unwrap();
    let fields = save.as_object_mut().unwrap();
    fields.remove("clock");
    fields.remove("caps");
    let c: Camp = serde_json::from_value(save).unwrap();
    assert_eq!(c.clock, SettlementClock::default());
    assert!(c.caps.is_empty());
    assert_eq!(Cap::ALL.map(|cap| c.cap_of(cap)), [40, Rules::default().raid_max_raiders as u32, 1, 5, 2]);
    let mut rules = serde_json::to_value(Rules::default()).unwrap();
    rules.as_object_mut().unwrap().retain(|k, _| k != "offline_pause" && !k.starts_with("cap_"));
    let rules: Rules = serde_json::from_value(rules).unwrap();
    assert!(rules.offline_pause);
    assert_eq!((rules.cap_turrets, rules.cap_sieges, rules.cap_threats, rules.cap_quests), (40, 1, 5, 2));
}

// ---- SCALE2

#[test]
fn neighbouring_settlements_take_different_ticks() {
    for every in [20u64, 100, 200] {
        let mut load = vec![0; every as usize];
        for id in 1..=(every as u32 * 3) {
            assert_eq!(scheduler::bucket(id, every), scheduler::bucket(id, every));
            load[scheduler::bucket(id, every) as usize] += 1;
        }
        assert!(load.iter().all(|n| *n == 3), "every {every}: {load:?}");
    }
    assert_eq!(scheduler::bucket(9, 0), 0);
}

#[test]
fn no_settlement_misses_a_turn() {
    for id in 0..64 {
        let turns: Vec<u64> = (NOW..NOW + 20 * 50).filter(|t| scheduler::due(*t, 20, id)).collect();
        assert_eq!(turns.len(), 50);
        assert!(turns.windows(2).all(|w| w[1] - w[0] == 20));
    }
}

#[test]
fn a_stamped_pass_falls_into_its_turn_and_never_comes_late() {
    for (id, every) in [(1, 40), (17, 40), (39, 100), (250, 200)] {
        let (mut last, mut runs) = (NOW, Vec::new());
        for t in NOW..NOW + every * 20 {
            if t == NOW || t - last >= every {
                last = scheduler::mark(t, every, Some(id), Pass::Plan);
                assert!(last <= t && t - last < every);
                runs.push(t);
            }
        }
        assert!(runs.windows(2).all(|w| w[1] - w[0] <= every), "{runs:?}");
        assert!(runs[1..].windows(2).all(|w| w[1] - w[0] == every), "{runs:?}");
        assert!(runs.len() as u64 >= 20);
    }
    let marks: Vec<u64> = (1..=8).map(|id| scheduler::mark(NOW, 40, Some(id), Pass::Plan)).collect();
    assert_eq!(marks.iter().collect::<std::collections::BTreeSet<_>>().len(), 8, "{marks:?}");
    assert_eq!(scheduler::mark(NOW, 40, None, Pass::Plan), NOW);
    assert_eq!(scheduler::mark(3, 40, Some(20), Pass::Threats), 3, "a world too young for an earlier turn");
}

#[test]
fn an_operators_cap_stands_before_the_rule_and_is_saved() {
    let mut c = camp(A, "Oak", 1, 0);
    c.rt.rules.cap_quests = 3;
    assert!(c.has_room(Cap::Quests, 2) && !c.has_room(Cap::Quests, 3));
    c.set_cap(Cap::Quests, Some(1));
    c.set_cap(Cap::Turrets, Some(9_999));
    let mut c = reload(&c);
    assert_eq!((c.cap_of(Cap::Quests), c.cap_of(Cap::Turrets)), (1, 500));
    c.rt.rules.cap_quests = 3;
    c.set_cap(Cap::Quests, None);
    assert_eq!(c.cap_of(Cap::Quests), 3);
    for cap in Cap::ALL {
        assert_eq!(Cap::parse(cap.key()), Some(cap));
        c.set_cap(cap, Some(0));
        assert_eq!(c.cap_of(cap), cap.bounds().0);
    }
    c.set_cap(Cap::Sieges, Some(3));
    assert_eq!(c.cap_of(Cap::Sieges), 1, "one siege camp at a time, so on or off");
    assert_eq!(Cap::parse("cows"), None);
}

#[test]
fn a_threat_counts_until_it_is_over() {
    let mut c = camp(A, "Oak", 1, 0);
    assert_eq!(c.active_threats(), 0);
    c.set_cap(Cap::Threats, Some(1));
    assert!(c.has_room(Cap::Threats, c.active_threats()));
    c.raids.active = Some(super::raids::Active::default());
    assert_eq!(c.active_threats(), 1);
    assert!(!c.has_room(Cap::Threats, c.active_threats()));
    c.raids.active = None;
    for (then, threats) in [(Then::Nothing, 0), (Then::SiegeCamp(3), 1)] {
        c.trade.events.structures = vec![Pending { then, template: String::new(), spot: [0; 3], size: [1; 3], center: [0; 3], ring: [0, 0], seed: 0, tries: 0, announce: None, asked: false }];
        assert_eq!(c.active_threats(), threats, "{then:?} waits to be placed");
    }
}

#[test]
fn perf_reports_the_last_full_window() {
    let mut perf = Perf::default();
    assert_eq!(perf.report().ticks, 0);
    let mut spent = [0; PARTS];
    spent[Part::Plan as usize] = 1_000;
    perf.settlement(4, &spent);
    perf.end_tick(&spent);
    assert_eq!(perf.report().ticks, 1, "the running window before there is a full one");
    spent[Part::Plan as usize] = TICK_BUDGET + 1;
    perf.settlement(4, &spent);
    perf.end_tick(&spent);
    for _ in 2..WINDOW {
        perf.end_tick(&[0; PARTS]);
    }
    perf.end_tick(&[7; PARTS]);
    let r = perf.report();
    assert_eq!((r.ticks, r.over_budget), (WINDOW, 1));
    assert_eq!(r.parts[Part::Plan as usize].worst, TICK_BUDGET + 1);
    assert_eq!(r.settlements[&4].total, TICK_BUDGET + 1_001);
    assert_eq!(r.average(r.tick), (TICK_BUDGET + 1_001) / WINDOW);
    for (i, part) in Part::ALL.into_iter().enumerate() {
        assert_eq!(part as usize, i);
    }
    let mut laps = Laps::start();
    laps.take_over(&[5; PARTS]);
    assert_eq!(laps.spent, [5; PARTS]);
}

// ---- SCALE3

/// Two settlements whose events would reach each other: 160 blocks apart.
fn neighbours() -> Vec<Camp> {
    vec![camp(A, "Oak", 1, 0), camp(B, "Elm", 2, 160)]
}

#[test]
fn a_claim_beats_the_nearer_centre() {
    let camps = neighbours();
    let mut grounds: Vec<Ground> = camps.iter().map(Ground::of).collect();
    assert_eq!(owner_of(&grounds, [10, 0]), Some(0));
    assert_eq!(owner_of(&grounds, [150, 0]), Some(1));
    grounds[0].radius = 6;
    assert_eq!(owner_of(&grounds, [100, 0]), Some(0), "claimed by the first, nearer to the second");
    assert_eq!(owner_of(&grounds, [160 + REACH, 0]), Some(1));
    assert_eq!(owner_of(&grounds, [161 + REACH, 0]), None);
    assert_eq!(owner_of(&[], [0, 0]), None);
}

#[test]
fn one_settlements_events_stop_at_its_neighbours_land() {
    let mut camps = neighbours();
    let until = NOW + 1_000;
    let e = &mut camps[0].trade.events;
    e.light_offsets.push(LightOffsetEffect { id: "eclipse".into(), delta: -15, until });
    e.power_outages.push(PowerOutageEffect { id: "storm".into(), until });
    e.temp_offsets.push(TempOffsetEffect { id: "cold".into(), delta_c: -20.0, until });
    let mild = Climate { biome_t: 0.8, frozen: false, raining: false, day_time: 2_000, dim: Dim::Overworld, y: 64, season_c: -2.0 };
    let scope = EventScope::of(&camps, NOW, |_| Some(mild));
    let (here, there) = (scope.sky_at([0, 64, 0]).unwrap(), scope.sky_at([160, 64, 0]).unwrap());
    assert!(here.eclipse && here.power_outage && here.cold_snap);
    assert_eq!(here.outdoor_c, Some(-5.0));
    assert!(!there.eclipse && !there.power_outage && !there.cold_snap);
    assert_eq!((there.outdoor_c, there.light_offset), (Some(15.0), 0));
    assert_eq!(scope.sky_at([5_000, 64, 0]), None);

    let over = EventScope::of(&camps, until, |_| None);
    assert!(!over.sky_at([0, 64, 0]).unwrap().eclipse);
    camps[0].set_running(false, NOW);
    let paused = EventScope::of(&camps, NOW, |_| Some(mild));
    assert!(!paused.sky_at([0, 64, 0]).unwrap().power_outage, "a paused settlement has no event weather");
}

#[test]
fn weapons_spare_allies_guests_and_strangers() {
    let mut camps = neighbours();
    let here = [5, 64, 5];
    let hits = |camps: &[Camp], t| may_target(camps, 0, Weapon::Turret, t, here);
    assert!(hits(&camps, Target::Foe));
    for safe in [Target::Player(A), Target::Player(B), Target::Player(GUEST), Target::Settlement(1), Target::Settlement(2), Target::Settlement(99)] {
        assert!(!hits(&camps, safe), "{safe:?}");
    }
    for rank in [Rank::Officer, Rank::Member, Rank::Friend, Rank::Visitor] {
        camps[0].permissions.set_rank(GUEST, rank);
        assert!(!hits(&camps, Target::Player(GUEST)), "{rank:?}");
    }
    camps[0].permissions.set_rank(GUEST, Rank::Hostile);
    assert!(!hits(&camps, Target::Player(GUEST)), "a mark alone is no war");
    assert!(!may_target(&camps, 7, Weapon::Trap, Target::Foe, here), "no such settlement");
}

fn allow_pvp(camps: &mut [Camp], on: bool) {
    camps.iter_mut().for_each(|c| c.rt.rules.pvp_raids_enabled = on);
}

#[test]
fn a_player_marked_hostile_is_a_target_only_where_pvp_is_on_and_both_opted_in() {
    let mut camps = neighbours();
    camps[0].permissions.set_rank(B, Rank::Hostile);
    let (home, theirs) = ([5, 64, 5], [160, 64, 0]);
    let hits = |camps: &[Camp], at| [Weapon::Turret, Weapon::Trap].map(|w| may_target(camps, 0, w, Target::Player(B), at));
    let opt = |camps: &mut [Camp], a, b| (camps[0].pvp.pvp_opt_in, camps[1].pvp.pvp_opt_in) = (a, b);
    opt(&mut camps, true, true);
    assert_eq!(hits(&camps, home), [false; 2], "PvP is off on the server");
    allow_pvp(&mut camps, true);
    for (a, b) in [(false, false), (true, false), (false, true)] {
        opt(&mut camps, a, b);
        assert_eq!(hits(&camps, home), [false; 2], "{a} {b}");
    }
    opt(&mut camps, true, true);
    assert_eq!(hits(&camps, home), [true; 2]);
    assert_eq!(hits(&camps, theirs), [false; 2], "not on their own land in peace");
    let target = reload(&camps[1]);
    raid(&mut camps[0], &target, PvpPhase::default());
    assert_eq!(hits(&camps, theirs), [true; 2]);
    allow_pvp(&mut camps, false);
    assert_eq!(hits(&camps, home), [false; 2], "switched off during the raid");
}

#[test]
fn a_hostile_player_is_safe_in_a_second_settlement_that_did_not_opt_in() {
    let mut camps = neighbours();
    let homestead = [5_000, 64, 0];
    camps.push(camp(GUEST, "Ash", 3, homestead[0]));
    camps[2].permissions.set_rank(B, Rank::Officer);
    camps[0].permissions.set_rank(B, Rank::Hostile);
    allow_pvp(&mut camps, true);
    (camps[0].pvp.pvp_opt_in, camps[1].pvp.pvp_opt_in) = (true, true);
    assert!(crate::core::claims::Claim::of(&camps[2]).holds(homestead));
    for weapon in [Weapon::Turret, Weapon::Trap] {
        assert!(!may_target(&camps, 0, weapon, Target::Player(B), homestead));
        assert!(may_target(&camps, 0, weapon, Target::Player(B), [2_500, 64, 0]), "out in the wild");
    }
}

#[test]
fn a_pvp_raid_makes_the_two_sides_targets_and_nobody_else() {
    let mut camps = neighbours();
    camps.push(camp(GUEST, "Ash", 3, 5_000));
    allow_pvp(&mut camps, true);
    let target = reload(&camps[0]);
    raid(&mut camps[1], &target, PvpPhase::default());
    let at = [5, 64, 5];
    assert!(may_target(&camps, 0, Weapon::Trap, Target::Player(B), at));
    assert!(may_target(&camps, 0, Weapon::Turret, Target::Settlement(2), at));
    assert!(may_target(&camps, 1, Weapon::Turret, Target::Settlement(1), at));
    assert!(!may_target(&camps, 0, Weapon::Turret, Target::Player(GUEST), at));
    assert!(!may_target(&camps, 0, Weapon::Turret, Target::Settlement(3), at));
    raid(&mut camps[1], &target, PvpPhase::Returning);
    assert!(!may_target(&camps, 0, Weapon::Trap, Target::Player(B), at), "the raid is over");
}

#[test]
fn gear_rockets_hurt_only_whom_the_weapon_rule_allows() {
    use super::animals::Owner;
    use super::event_scope::enemy_players;
    use super::utility_gear::{Struck, rocket_hurts};
    let mut camps = neighbours();
    for (camp, uuid) in camps.iter_mut().zip([501, 502]) {
        camp.enlist(uuid, "Ann", 0);
    }
    let here = [5, 64, 5];
    let hurts = |camps: &[Camp], hostile, who| rocket_hurts(camps, 1, hostile, who, here);
    let safe = [Struck::Player(A), Struck::Player(B), Struck::Player(GUEST), Struck::Colonist(501), Struck::Colonist(502), Struck::Colonist(9), Struck::Animal(Owner::Player(B)), Struck::Animal(Owner::Colony(2)), Struck::Faction(1), Struck::Guest];
    for who in safe {
        assert!(!hurts(&camps, false, who), "{who:?}");
    }
    assert!(hurts(&camps, false, Struck::Foe) && enemy_players(&camps, 0).is_empty());
    for (who, hit) in [(Struck::Player(A), true), (Struck::Player(B), false), (Struck::Player(GUEST), false), (Struck::Colonist(501), true), (Struck::Colonist(502), false), (Struck::Guest, false)] {
        assert_eq!(hurts(&camps, true, who), hit, "a raider's: {who:?}");
    }
    assert!(!rocket_hurts(&camps, 1, true, Struck::Player(A), [160, 64, 0]), "the neighbour's land is spared");
    assert!(!rocket_hurts(&camps, 99, false, Struck::Foe, here), "no such settlement");

    let target = reload(&camps[0]);
    raid(&mut camps[1], &target, PvpPhase::default());
    camps[0].permissions.set_rank(GUEST, Rank::Hostile);
    camps.push(camp(GUEST, "Ash", 3, 5_000));
    camps[0].pvp.pvp_opt_in = true;
    let foes = [Struck::Player(B), Struck::Colonist(502), Struck::Player(GUEST)];
    camps[2].pvp.pvp_opt_in = true;
    assert_eq!(foes.map(|who| hurts(&camps, false, who)), [false; 3], "PvP is off on the server");
    assert!(enemy_players(&camps, 0).is_empty());
    allow_pvp(&mut camps, true);
    camps[2].pvp.pvp_opt_in = false;
    assert_eq!(foes.map(|who| hurts(&camps, false, who)), [true, true, false], "the marked guest did not opt in");
    assert_eq!(enemy_players(&camps, 0), [B].into());
    camps[2].pvp.pvp_opt_in = true;
    assert_eq!(foes.map(|who| hurts(&camps, false, who)), [true; 3]);
    assert_eq!(enemy_players(&camps, 0), [B, GUEST].into());
    assert!(!hurts(&camps, false, Struck::Player(A)), "the owner");
}

#[test]
fn a_mortar_never_lands_on_a_neighbour_at_peace() {
    let mut camps = neighbours();
    let there = [160, 64, 0];
    assert!(Claim::of(&camps[1]).holds(there));
    for area in [Weapon::Mortar, Weapon::DropPod] {
        assert!(!may_target(&camps, 0, area, Target::Foe, there));
        assert!(may_target(&camps, 0, area, Target::Foe, [5, 64, 5]));
        assert!(may_target(&camps, 0, area, Target::Foe, [4_000, 64, 0]), "open country");
    }
    assert!(may_target(&camps, 0, Weapon::Turret, Target::Foe, there), "a raider just over the border");
    allow_pvp(&mut camps, true);
    let target = reload(&camps[1]);
    raid(&mut camps[0], &target, PvpPhase::default());
    assert!(may_target(&camps, 0, Weapon::Mortar, Target::Settlement(2), there));
    camps[1].set_running(false, NOW);
    assert!(!may_target(&camps, 0, Weapon::Mortar, Target::Settlement(2), there), "nobody shells a paused settlement");
    camps[0].set_running(false, NOW);
    assert!(!may_target(&camps, 0, Weapon::Turret, Target::Foe, [5, 64, 5]), "nor does one shoot");
}

#[test]
fn every_settlement_reads_every_changed_block() {
    use super::rooms::{ChangeLog, MAX_CHANGES};
    let mut log = ChangeLog::new();
    let (mut a, mut b) = (0, 0);
    log.push([1, 0, 0]);
    log.push([2, 0, 0]);
    assert_eq!(log.since(&mut a), [[1, 0, 0], [2, 0, 0]]);
    assert_eq!(log.since(&mut b), [[1, 0, 0], [2, 0, 0]], "the first reader took nothing away");
    assert!(log.since(&mut a).is_empty(), "told once");
    log.push([3, 0, 0]);
    assert_eq!(log.since(&mut a), [[3, 0, 0]]);
    for x in 0..MAX_CHANGES as i32 {
        log.push([x, 9, 9]);
    }
    let late = log.since(&mut b);
    assert_eq!((late.len(), late[0]), (MAX_CHANGES, [0, 9, 9]), "the oldest are gone, the log stays small");
    assert!(log.since(&mut b).is_empty());
    let mut other_run = u64::MAX;
    assert_eq!(log.since(&mut other_run).len(), MAX_CHANGES);
}
