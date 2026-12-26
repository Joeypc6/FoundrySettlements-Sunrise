//! RAIDS R0: level, size, schedule, adaptation, culture, spawn point, rules and saves. Numbers are
//! MineColonies' (`RaidManager.java`, `Horde.java`).

use super::*;
use crate::core::evolution::raid_mods;
use crate::core::raids::*;
use crate::core::rules::Rules;

const OWNER: u128 = 0xB0B;

/// A camp of `people` colonists, `beds` home beds and a hut at each of `tiers`, 60 blocks apart.
pub(super) fn colony(people: u32, beds: u32, tiers: &[u8]) -> Camp {
    let mut camp = Camp::new(OWNER, "Raided", [0, 64, 0]);
    for i in 0..people {
        camp.enlist(u128::from(i) + 1, &format!("C{i}"), 0);
    }
    camp.rt.beds = (0..beds as i32).map(|i| [i * 3, 64, 5]).collect();
    camp.raids.beds = beds;
    // These tests are about MineColonies' own schedule and sizes.
    camp.rt.rules.storyteller = false;
    for (i, &tier) in tiers.iter().enumerate() {
        let origin = [i as i32 * 6, 64, 0];
        camp.workplaces.push(Workplace { id: i as u32 + 1, work: Work::Build, tier, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() });
    }
    camp
}

pub(super) fn online() -> Mock {
    Mock { online: vec![OWNER], ..Mock::default() }
}

fn night(can_raid: bool, roll: f64) -> NightCx {
    NightCx { can_raid, night_only: true, min_nights: 10, average_nights: 14, beds: 10, roll, day_at: 4000 }
}

fn raid(beds: u32) -> Active {
    Active { amount: 5, beds, nights_left: NIGHTS_LEFT, ..Active::default() }
}

#[test]
fn raid_level_formula() {
    // 8 colonists (5 each), huts 1/2/3/5 (5, 5, 6, 10), 5 research (15), 8 of 10 beds filled.
    assert_eq!(level_of(&[0; 8], &[1, 2, 3, 5], 5, 10), 64);
    let mut camp = colony(8, 10, &[1, 2, 3, 5]);
    camp.research.done.extend((0..5).map(|i| format!("r{i}")));
    assert_eq!(colony_level(&camp, home_beds(&camp)), 64);
    // More colonists than beds does not raise it; a skill sum of 100 adds one per colonist.
    assert_eq!(level_of(&[100; 8], &[], 0, 4), 48);
    // A finished residence counts at its highest level, once.
    assert_eq!(buildings(&camp).len(), 4);
}

#[test]
fn below_75_is_too_small() {
    let small = colony(8, 10, &[1, 2, 3, 5]);
    assert_eq!(plan(&small, &online(), false, None, None, None).unwrap_err(), Start::TooSmall);
    // Level 74 and 75: 8 colonists (40) and level-1 huts of 5 each, with a research for the rest.
    assert_eq!(level_of(&[0; 8], &[1; 5], 3, 8), 74);
    assert_eq!(level_of(&[0; 8], &[1; 7], 0, 8), 75);
    let big = colony(8, 8, &[1; 8]);
    assert_eq!(colony_level(&big, 8), 80);
    assert!(plan(&big, &online(), false, None, None, None).is_ok());
    // A forced raid skips the level.
    assert!(plan(&small, &online(), true, None, None, None).is_ok());
}

#[test]
fn amount_formula() {
    // The start difficulty 7 at the default config on normal is 0.9 (MineColonies' 7/10 + 0.2).
    assert!((diff_mod(7, 5, 2, 1.0) - 0.9).abs() < 1e-9);
    let one = diff_mod(8, 5, 2, 1.0);
    assert!((one - 1.0).abs() < 1e-9);
    assert!((diff_mod(8, 5, 1, 1.0) - 0.5).abs() < 1e-9, "easy halves");
    assert!((diff_mod(8, 5, 3, 1.0) - 1.5).abs() < 1e-9, "hard is half again");
    assert!((diff_mod(8, 10, 2, 1.0) - 2.0).abs() < 1e-9, "config 10 doubles");
    assert!((diff_mod(14, 5, 2, 1.0) - 1.6).abs() < 1e-9);
    // 120 / 60 = 2, times 0.85 or 1.15, floored, plus one.
    assert_eq!(amount(120, one, 0, 0.0, 24, 1.0), 2);
    assert_eq!(amount(120, one, 0, 1.0, 24, 1.0), 3);
    // Two players add 10%.
    assert_eq!(amount(1200, one, 2, 0.5, 80, 1.0), 23);
    // The cap is max + 1, and only then the difficulty follows the overflow.
    assert_eq!(amount(100_000, one, 0, 0.5, 24, 1.0), 25);
    assert!((spawn_adjust(25, 24) - 25.0 / 24.0).abs() < 1e-9);
    assert!((spawn_adjust(24, 24) - 1.0).abs() < 1e-9);
    assert!((spawn_adjust(3, 24) - 1.0).abs() < 1e-9);
}

#[test]
fn adaptive_step() {
    let after = |difficulty: u8, beds: u32, lost: u32| {
        let mut s = RaidState { difficulty, ..RaidState::default() };
        s.begin(Active { lost, ..raid(beds) });
        s.finish(14, true).unwrap();
        s.nightfall(&night(false, 0.0));
        (s.difficulty, s.extra_days)
    };
    assert_eq!(after(7, 10, 2), (6, 6), "20% lost");
    assert_eq!(after(7, 10, 4), (5, 6), "40% lost");
    assert_eq!(after(7, 25, 1), (8, 0), "4% lost");
    assert_eq!(after(7, 10, 1), (7, 0), "10% lost changes nothing");
    assert_eq!(after(14, 10, 0).0, 14);
    assert_eq!(after(1, 10, 10).0, 1);
}

#[test]
fn raid_start_resets_nights_and_adapts_next_nightfall() {
    let mut s = RaidState { nights_since: 12, next: Some(Pending::default()), ..RaidState::default() };
    s.begin(raid(10));
    assert_eq!((s.nights_since, s.next.clone(), s.history.len()), (0, None, 1));
    // A nightfall while it runs: nothing adapts and the count stays at 0.
    s.nightfall(&night(true, 0.0));
    assert_eq!((s.nights_since, s.difficulty), (0, 7));
    // It ends before the next nightfall, which then follows it, once.
    assert_eq!(s.finish(14, true), Some(Outcome { mercy: false, held_off: true }));
    s.nightfall(&night(true, 0.0));
    assert_eq!((s.nights_since, s.difficulty), (1, 8));
    s.nights_since = 0;
    s.nightfall(&night(true, 0.0));
    assert_eq!(s.difficulty, 8, "one raid is followed once");
    // A raid peaceful ended changes nothing.
    s.begin(raid(10));
    s.finish(14, false);
    s.nightfall(&night(true, 0.0));
    assert_eq!(s.difficulty, 8);
    // History keeps eight.
    for _ in 0..12 {
        s.begin(raid(10));
        s.finish(14, true);
    }
    assert_eq!(s.history.len(), HISTORY);
}

#[test]
fn losses_count_double_for_civilians_and_half_ends_it() {
    let mut s = RaidState::default();
    assert!(!s.lost_colonist(false), "no raid, nothing counts");
    s.begin(raid(8));
    assert!(!s.lost_colonist(true));
    assert!(!s.lost_colonist(false), "3 of 8");
    assert!(!s.lost_colonist(true), "4 of 8 is not above half");
    assert!(s.lost_colonist(true), "5 of 8");
    assert_eq!(s.finish(14, true), Some(Outcome { mercy: true, held_off: false }));
    assert_eq!(s.extra_days, 28);
    // The next nightfall's step keeps the longer mercy delay.
    s.nightfall(&night(true, 0.0));
    assert_eq!((s.extra_days, s.difficulty), (28, 3));
}

#[test]
fn a_dead_or_carried_off_colonist_counts_in_a_raid() {
    let mut camp = colony(8, 8, &[]);
    camp.colonists[0].hired = Some(Work::Guard);
    camp.raids.begin(raid(8));
    let (guard, civilian, third) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);
    camp.died(guard, "raider", [0, 64, 0], 10);
    assert_eq!(camp.raids.active.as_ref().unwrap().lost, 1);
    camp.colonist_taken(civilian);
    assert_eq!(camp.raids.active.as_ref().unwrap().lost, 3);
    camp.died(third, "raider", [0, 64, 0], 11);
    assert!(camp.raids.active.as_ref().unwrap().mercy, "5 of 8");
}

#[test]
fn night_chance() {
    assert!(!raid_this_night(9, 10, 14, 0, 0.0), "before the minimum");
    assert!(raid_this_night(10, 10, 14, 0, 0.2));
    assert!(!raid_this_night(10, 10, 14, 0, 0.3));
    let mut rng = crate::core::body::Rng::new(7);
    let hits = (0..10_000).filter(|_| raid_this_night(12, 10, 14, 0, f64::from(rng.f32()))).count();
    assert!((2200..2800).contains(&hits), "about a quarter: {hits}");
    assert!(!raid_this_night(16, 10, 14, 0, 0.99));
    assert!(raid_this_night(17, 10, 14, 0, 0.99), "past average + 2");
    assert!(!raid_this_night(15, 10, 14, 6, 0.0), "extra days wait");
    assert!(raid_this_night(5, 5, 3, 0, 0.99), "min above average does not divide by zero");
    // The status line's chance is for the nightfall to come.
    let s = RaidState { nights_since: 8, ..RaidState::default() };
    assert_eq!(s.chance(true, 10, 14), 0.0);
    let s = RaidState { nights_since: 9, ..RaidState::default() };
    assert_eq!(s.chance(true, 10, 14), 0.25);
    assert_eq!(s.chance(false, 10, 14), 0.0);
    assert_eq!(RaidState { nights_since: 16, ..RaidState::default() }.chance(true, 10, 14), 1.0);
}

#[test]
fn can_raid_refusals() {
    let mut camp = colony(8, 8, &[1; 8]);
    let mut m = online();
    assert!(can_raid(&camp, &m));
    m.peaceful = true;
    assert!(!can_raid(&camp, &m));
    m.peaceful = false;
    camp.rt.raid_settings.enabled = false;
    assert!(!can_raid(&camp, &m));
    camp.rt.raid_settings.enabled = true;
    camp.raids.enabled = false;
    assert!(!can_raid(&camp, &m));
    camp.raids.enabled = true;
    m.online.clear();
    assert!(!can_raid(&camp, &m), "nobody online");
    camp.permissions.set_rank(42, crate::core::permissions::Rank::Friend);
    m.online = vec![42];
    assert!(!can_raid(&camp, &m), "a friend is no officer");
    camp.permissions.set_rank(42, crate::core::permissions::Rank::Officer);
    assert!(can_raid(&camp, &m), "an officer counts");
}

#[test]
fn peaceful_never_raids() {
    let mut camp = colony(8, 8, &[1; 8]);
    let m = Mock { peaceful: true, ..online() };
    assert!(!book(&mut camp, &m));
    assert_eq!(camp.raids.next, None);
    assert_eq!(plan(&camp, &m, true, None, None, None).unwrap_err(), Start::CannotRaid, "not even forced");
    assert_eq!(status(&camp, &m).chance, 0.0);
}

/// One day and its nightfall through `raids::tick`.
fn pass_a_night(camp: &mut Camp, m: &mut Mock) {
    m.night = false;
    m.time += 1000;
    tick(camp, m);
    m.night = true;
    m.time += 1000;
    tick(camp, m);
    tick(camp, m);
}

#[test]
fn the_tick_counts_each_nightfall_once() {
    // No buildings: there is no spawn point, so nothing can start and a waiting raid stays.
    let mut camp = colony(8, 8, &[]);
    camp.rt.raid_settings.min_nights = 1;
    camp.rt.raid_settings.average_nights = 2;
    let mut m = online();
    m.night = true;
    tick(&mut camp, &mut m);
    assert_eq!(camp.raids.nights_since, 0, "loading at night is no nightfall");
    pass_a_night(&mut camp, &mut m);
    assert_eq!(camp.raids.nights_since, 1);
    assert_eq!(camp.raids.next, Some(Pending::default()), "1 night, chance 1 in max(1, 2 - 1)");
    // "Too small" uses the waiting raid up.
    pass_a_night(&mut camp, &mut m);
    assert_eq!((camp.raids.next.clone(), camp.raids.nights_since), (None, 2));
    // A booked raid with nowhere to spawn waits on.
    assert!(book(&mut camp, &m));
    pass_a_night(&mut camp, &mut m);
    assert_eq!(camp.raids.next, Some(Pending { forced: true, ..Pending::default() }));
    assert_eq!(camp.raids.active, None);
}

#[test]
fn night_only_off_sets_a_time_of_day() {
    let mut s = RaidState { next: Some(Pending::default()), ..RaidState::default() };
    assert_eq!(s.nightfall(&NightCx { night_only: false, ..night(true, 0.0) }), None, "not at nightfall");
    assert_eq!(s.next, Some(Pending { day_at: Some(4000), ..Pending::default() }));
    assert_eq!(s.nightfall(&night(true, 0.0)), Some(Pending::default()), "night only: now");
}

#[test]
fn horde_composition() {
    let of = |n| {
        let h = Horde::of(n);
        (h.melee, h.archers, h.chiefs, h.total())
    };
    assert_eq!(of(1), (0, 1, 1, 2));
    assert_eq!(of(2), (0, 1, 1, 2));
    assert_eq!(of(10), (6, 3, 1, 10));
    assert_eq!(of(24), (15, 7, 2, 24));
    assert_eq!([4, 5, 10, 20].map(|n| Horde::of(n).size()), [1, 2, 3, 4]);
}

#[test]
fn big_raid_splits_at_20() {
    assert_eq!([1, 19, 20, 39, 40, 45].map(spawn_points_wanted), [1, 1, 1, 1, 2, 2]);
    assert_eq!(per_point(45, 2), 23);
    assert_eq!(per_point(45, 1), 45);
}

#[test]
fn culture_table() {
    let plain = Biome::default();
    let taiga = Biome { taiga: true, ..plain };
    let desert = Biome { desert: true, ..plain };
    let jungle = Biome { jungle: true, ..plain };
    let dry = |want, biome, rand, coin| choose_culture(want, biome, rand, coin, |_| false);
    let wet = |want, biome, rand, coin| choose_culture(want, biome, rand, coin, |_| true);
    assert_eq!(wet(None, taiga, 50, 0.9), (Culture::Norsemen, true));
    assert_eq!(wet(None, plain, 1, 0.9), (Culture::Norsemen, true));
    assert_eq!(wet(None, desert, 50, 0.9), (Culture::Pirate, true), "water first");
    assert_eq!(dry(None, desert, 50, 0.9), (Culture::Egyptian, false));
    assert_eq!(dry(None, plain, 3, 0.9), (Culture::Egyptian, false));
    assert_eq!(dry(None, jungle, 50, 0.9), (Culture::Amazon, false));
    assert_eq!(dry(None, plain, 5, 0.9), (Culture::Amazon, false));
    assert_eq!(dry(None, taiga, 50, 0.9), (Culture::Norsemen, false));
    assert_eq!(dry(None, plain, 7, 0.9), (Culture::Norsemen, false));
    assert_eq!(dry(None, plain, 50, 0.5), (Culture::Barbarian, false));
    assert_eq!(dry(None, plain, 50, 0.2), (Culture::Norsemen, false));
    // A culture already decided keeps it, by ship when it sails.
    assert_eq!(dry(Some(Culture::Pirate), desert, 3, 0.9), (Culture::Pirate, false));
    assert_eq!(wet(Some(Culture::Egyptian), taiga, 0, 0.9), (Culture::Egyptian, false));
    assert_eq!(wet(Some(Culture::Norsemen), plain, 50, 0.9), (Culture::Norsemen, true));
    assert_eq!(wet(Some(Culture::Pirate), taiga, 0, 0.9), (Culture::Pirate, true));
}

#[test]
fn faction_sets_culture() {
    assert_eq!([3, 5, 6, 7, 8].map(culture_of_faction), [Culture::Pirate, Culture::Amazon, Culture::Barbarian, Culture::Egyptian, Culture::Norsemen].map(Some));
    assert_eq!([0, 1, 2, 4].map(culture_of_faction), [None; 4]);
    // Before FACTIONS-EVO F1 no faction is picked: pirates are faction 3, the others none.
    assert_eq!(pick_faction(&Default::default(), 1), None);
    assert_eq!(raid_faction(None, Culture::Pirate), Some(3));
    assert_eq!(raid_faction(None, Culture::Barbarian), None);
    assert_eq!(raid_faction(Some(2), Culture::Barbarian), Some(2));
}

#[test]
fn raider_ids_cover_every_culture() {
    for c in Culture::ALL {
        let types = if c == Culture::Construct { 4 } else { 3 };
        assert_eq!(RAIDERS.iter().chain(&crate::core::mobs::illagers::UNITS).filter(|r| r.1 == c).count(), types, "{c:?}");
        assert_eq!(Culture::from_key(c.key()), Some(c));
    }
    assert_eq!(raider("foundry_settlements:pharao"), Some((Culture::Egyptian, Role::Chief)));
    assert_eq!(raider("minecraft:zombie"), None);
}

#[test]
fn spawn_point_distance() {
    let site = |level, class| [Site { at: [0, 64, 0], level, class }];
    for (class, level, least) in [(Class::Home, 3, 47), (Class::GuardTower, 5, 70), (Class::TownHall, 2, 51), (Class::Other, 4, 43)] {
        assert!(spawn_allowed(&site(level, class), [least - 10, 64, 10]), "{class:?} {least}");
        assert!(!spawn_allowed(&site(level, class), [least - 11, 64, 10]), "{class:?} {least}");
    }
    assert!(spawn_allowed(&site(0, Class::Home), [1, 64, 0]), "level 0 does not count");
    // On open ground the point is past the buildings, standing on the floor.
    let camp = colony(8, 8, &[1; 8]);
    let sites = buildings(&camp);
    let m = Mock::default();
    for seed in 0..20 {
        let p = spawn_point(&m, camp.center, &sites, &mut crate::core::body::Rng::new(seed)).expect("flat ground");
        assert!(spawn_allowed(&sites, p), "{p:?}");
        assert_eq!(p[1], 64);
    }
    assert_eq!(spawn_point(&m, camp.center, &[], &mut crate::core::body::Rng::new(1)), None);
}

#[test]
fn a_plan_holds_the_raid() {
    let camp = colony(8, 8, &[1; 8]);
    let (a, adjust) = plan(&camp, &online(), false, Some(Culture::Pirate), Some(45), None).expect("planned");
    assert_eq!((a.culture, a.faction, a.amount, a.beds, a.nights_left), (Culture::Pirate, Some(3), 45, 8, NIGHTS_LEFT));
    assert_eq!(a.points.len(), 2);
    assert_eq!(a.points[0].horde, Horde::of(23));
    assert!(!a.points[0].ship, "no ships before R8");
    assert!((a.diff_mod - 0.9).abs() < 1e-9);
    assert!((adjust - 1.0).abs() < 1e-9, "a command's count never scales the difficulty");
}

#[test]
fn evo_zero_is_identity() {
    let none = raid_mods(0.0);
    assert_eq!((none.size_mult, none.tier), (1.0, 0));
    for configured in [1, 2, 3, 5, 10, 14, 30, 50] {
        assert_eq!((none.min_nights(configured), none.average_nights(configured)), (configured, configured));
    }
}

#[test]
fn evolution_makes_raids_bigger_and_closer() {
    let mut camp = colony(8, 8, &[1; 8]);
    let m = online();
    camp.raids.nights_since = 7;
    assert_eq!(status(&camp, &m).chance, 0.0, "8 is under the minimum of 10");
    let (plain, _) = plan(&camp, &m, true, None, None, None).expect("planned");
    camp.rt.evolution = 0.9;
    assert!(status(&camp, &m).chance > 0.0, "the minimum is now 6 nights");
    let (late, _) = plan(&camp, &m, true, None, None, None).expect("planned");
    assert_eq!((plain.tier, late.tier), (0, 5));
    assert!(late.amount > plain.amount, "{} {}", late.amount, plain.amount);
}

#[test]
fn raid_rules_are_ranged_and_reach_the_camp() {
    let mut r = Rules::default();
    let s = Settings::default();
    assert_eq!((s.enabled, s.difficulty, s.max_raiders, s.night_only, s.kidnapping), (true, 5, 24, true, true));
    assert_eq!((s.min_nights, s.average_nights, s.break_blocks, s.break_doors), (10, 14, true, true));
    for (key, bad, good) in [
        ("raid_difficulty", "11", "0"),
        ("raid_max_raiders", "5", "80"),
        ("raid_max_raiders", "81", "6"),
        ("raid_min_nights", "0", "30"),
        ("raid_average_nights", "51", "1"),
    ] {
        assert!(r.set(key, bad).is_err(), "{key} {bad}");
        r.set(key, good).unwrap_or_else(|e| panic!("{key} {good}: {}", e.to_english()));
    }
    for key in ["raids_enabled", "raid_night_only", "raid_kidnapping", "raid_break_blocks", "raid_break_doors"] {
        r.set(key, "off").unwrap();
        assert_eq!(r.get(key).as_deref(), Some("false"));
    }
    let s = Settings::of(&r);
    assert_eq!((s.enabled, s.night_only, s.kidnapping, s.break_blocks, s.break_doors), (false, false, false, false, false));
    assert_eq!((s.difficulty, s.max_raiders, s.min_nights, s.average_nights), (0, 6, 30, 1));
    assert_eq!(Rules::decode(&r.encode()), r);
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert_eq!(Settings::of(&old), Settings::default());
}

#[test]
fn state_round_trip_and_old_save() {
    let mut camp = colony(2, 2, &[1]);
    camp.raids.difficulty = 11;
    camp.raids.next = Some(Pending { forced: true, day_at: Some(3), ..Pending::default() });
    camp.raids.begin(Active {
        culture: Culture::Amazon,
        points: vec![Point { spawn: [1, 64, 2], horde: Horde::of(5), members: vec![Member { uuid: 7, kind: "foundry_settlements:amazon".into(), elite: false, turned_record: None }], restore: vec![Replaced { pos: [1, 64, 2], block: "minecraft:air".into(), props: vec![], placed: "minecraft:campfire".into() }], ..Point::default() }],
        ..raid(2)
    });
    let colonist = camp.colonists[0].clone();
    let look = colonist.look_id();
    camp.kidnapped.push(crate::core::kidnap::KidnappedRecord::new(
        crate::core::downed_fate::Kidnapped { record_id: 1, name: "C0".into(), faction: 3, by_kind: "pirate".into(), since: 5, ransom: 70, demanded: false },
        colonist,
        look,
        5,
    ));
    let text = crate::core::camp::encode_all(std::slice::from_ref(&camp));
    let back = crate::core::camp::decode_all(&text).expect("decodes");
    assert_eq!(back[0].raids, camp.raids);
    assert_eq!(back[0].kidnapped.len(), 1);

    // A save from before raids.
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let o = value[0].as_object_mut().unwrap();
    for key in ["raids", "raid_ai", "kidnapped"] {
        o.remove(key);
    }
    let old = crate::core::camp::decode_all(&value.to_string()).expect("an old save loads");
    assert_eq!(old[0].raids, RaidState::default());
    assert_eq!((old[0].raids.difficulty, old[0].raids.enabled, old[0].raids.nights_since), (7, true, 0));
    assert!(old[0].kidnapped.is_empty());
    let partial: RaidState = serde_json::from_str(r#"{"difficulty": 9}"#).unwrap();
    assert_eq!(partial, RaidState { difficulty: 9, ..RaidState::default() });
}

// ---------------------------------------------------------------------------------------------
// R2: the runtime
// ---------------------------------------------------------------------------------------------

use crate::core::raid_run;

/// A colony with a raid of `n` barbarians out; the world's time is a raid step.
fn raided(n: u32) -> (Camp, Mock) {
    let mut camp = colony(8, 8, &[1; 8]);
    let mut m = online();
    m.raid.on = true;
    m.time = 1000;
    camp.raids.beds = 8;
    assert_eq!(start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(n)), Start::Started);
    (camp, m)
}

fn active(camp: &Camp) -> &Active {
    camp.raids.active.as_ref().expect("a raid")
}

fn uuids(camp: &Camp) -> Vec<u128> {
    active(camp).points.iter().flat_map(|p| p.members.iter().map(|m| m.uuid)).collect()
}

fn run_at(camp: &mut Camp, m: &mut Mock, time: u64) {
    m.time = time;
    raid_run::tick(camp, m);
}

fn said(camp: &Camp, key: &str) -> usize {
    camp.rt.jail.notes.iter().filter(|l| l.key == format!("message.foundry_settlements.{key}")).count()
}

fn fires_standing(m: &Mock) -> usize {
    m.blocks.values().filter(|b| b.id() == Some(raid_run::CAMPFIRE)).count()
}

#[test]
fn a_launch_puts_the_raid_out_and_warns() {
    let (camp, m) = raided(20);
    let a = active(&camp);
    assert_eq!((a.initial, a.phase, a.updated), (20, Phase::Preparing, 1000));
    assert_eq!(m.raid.raiders.len(), 20);
    let kinds = |k: &str| a.points[0].members.iter().filter(|m| m.kind == format!("foundry_settlements:{k}")).count();
    assert_eq!((kinds("chiefbarbarian"), kinds("archerbarbarian"), kinds("barbarian")), (2, 6, 12));
    assert_eq!((a.points[0].campfires.len(), a.points[0].restore.len(), fires_standing(&m)), (4, 4, 4), "one fire for five");
    let spawn = a.points[0].spawn;
    for fire in &a.points[0].campfires {
        let d = f64::from((fire[0] - spawn[0]).pow(2) + (fire[2] - spawn[2]).pow(2)).sqrt();
        assert!((2.0..=8.0).contains(&d), "{d}");
        assert!(m.raid.raiders.values().all(|r| r.1 != [f64::from(fire[0]) + 0.5, f64::from(fire[1] + 1), f64::from(fire[2]) + 0.5]), "nobody on a fire");
    }
    assert_eq!(said(&camp, "raid_warning_huge"), 1);
    assert_eq!(m.raid.horns, ["foundry_settlements:raid.raid_alert"]);
    assert_eq!(m.raid.bars.get(&(camp.center, 1000)), Some(&1.0));
    assert_eq!((camp.raids.history.len(), camp.raids.next.clone()), (1, None));
    // A small one sounds the early horn; Egyptians have their own.
    let (small, m) = raided(4);
    assert_eq!(said(&small, "raid_warning_small"), 1);
    assert_eq!(m.raid.horns, ["foundry_settlements:raid.raid_alert_early"]);
}

#[test]
fn a_pause_during_a_raid_leaves_one_bar_and_the_end_takes_it_down() {
    let (mut camp, mut m) = raided(20);
    run_at(&mut camp, &mut m, 1020);
    camp.set_running(false, 1020);
    camp.tick_paused(5000);
    camp.set_running(true, 9000);
    let history = camp.raids.history.clone();
    run_at(&mut camp, &mut m, 9020);
    assert_eq!(m.raid.bars.keys().collect::<Vec<_>>(), [&(camp.center, 1000)]);
    assert_eq!(camp.raids.history, history);
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Peaceful);
    assert!(m.raid.bars.is_empty());
}

#[test]
fn no_raid_is_announced_when_nobody_comes() {
    let mut camp = colony(8, 8, &[1; 8]);
    let mut m = online();
    m.raid.on = true;
    // The live cap holds the tier's extras too.
    assert_eq!(start(&mut camp, &mut m, true, None, Some(60)), Start::Started);
    assert!(raid_run::alive(active(&camp)) <= 25);
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Peaceful);
    m.raid.on = false;
    camp.rt.jail.notes.clear();
    assert_eq!(start(&mut camp, &mut m, true, None, Some(5)), Start::NoSpawnPoint);
    assert_eq!(camp.raids.active, None);
    assert!(camp.rt.jail.notes.is_empty() && m.raid.bars.is_empty());
}

#[test]
fn compass_directions() {
    let way = |x, z| raid_run::direction([0, 64, 0], [x, 64, z]).key.rsplit('.').next().unwrap();
    assert_eq!([way(0, -9), way(9, -9), way(9, 0), way(9, 9), way(0, 9), way(-9, 9), way(-9, 0), way(-9, -9)], ["north", "north_east", "east", "south_east", "south", "south_west", "west", "north_west"]);
}

#[test]
fn prep_ends_on_hit_or_timer() {
    let (mut camp, mut m) = raided(10);
    let spawn = active(&camp).points[0].spawn;
    let near = spawn[0].pow(2) + (spawn[2]).pow(2) < 100 * 100;
    let wait: u64 = if near { 3000 } else { 1500 };
    run_at(&mut camp, &mut m, 1000 + wait - 20);
    assert_eq!(active(&camp).phase, Phase::Preparing);
    run_at(&mut camp, &mut m, 1000 + wait);
    assert_eq!(active(&camp).phase, Phase::Raiding);

    // Camped far out, three updates are enough; close by it takes six.
    for (x, wait) in [(150, 1500u64), (60, 3000)] {
        let (mut camp, mut m) = raided(10);
        camp.raids.active.as_mut().unwrap().points[0].spawn = [x, 64, 0];
        run_at(&mut camp, &mut m, 1000 + wait - 20);
        assert_eq!(active(&camp).phase, Phase::Preparing, "{x}");
        run_at(&mut camp, &mut m, 1000 + wait);
        assert_eq!(active(&camp).phase, Phase::Raiding, "{x}");
    }

    let (mut camp, _) = raided(10);
    assert!(!raid_run::hit(&mut camp, 999_999), "not a raider of this raid");
    assert_eq!(active(&camp).phase, Phase::Preparing);
    let one = uuids(&camp)[0];
    assert!(raid_run::hit(&mut camp, one));
    assert_eq!(active(&camp).phase, Phase::Raiding);
}

#[test]
fn ends_below_ten_percent() {
    let (mut camp, mut m) = raided(20);
    let all = uuids(&camp);
    for &u in &all[..18] {
        assert!(raid_run::died(&mut camp, u));
    }
    assert!(!raid_run::died(&mut camp, all[0]), "once");
    assert_eq!(said(&camp, "raid_few"), 1, "said once, from five down");
    run_at(&mut camp, &mut m, 1020);
    assert_eq!(raid_run::alive(active(&camp)), 2, "two of twenty is not under a tenth");
    assert_eq!(m.raid.glowing, all[18..].iter().copied().collect(), "under 15% they glow");
    assert_eq!(m.raid.bars.get(&(camp.center, 1000)), Some(&0.1));
    raid_run::died(&mut camp, all[18]);
    run_at(&mut camp, &mut m, 1040);
    assert_eq!(camp.raids.active, None);
    assert_eq!(m.raid.removed, [all[19]], "the last one is sent away");
    assert!(m.raid.bars.is_empty());
    assert_eq!((fires_standing(&m), camp.raids.restore.len()), (0, 0));
    assert_eq!(said(&camp, "raid_beaten_barbarian"), 1);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key.starts_with("message.foundry_settlements.raid_won_")).count(), 1);
    assert_eq!(m.raid.horns.last().map(String::as_str), Some("foundry_settlements:raid.raid_won"));
    let record = camp.raids.history.last().unwrap();
    assert_eq!((record.amount, record.dead_raiders, record.lost, record.settled), (20, 19, 0, false));
    // The next nightfall follows it: nobody was lost, so the next one is harder.
    camp.raids.nightfall(&night(true, 0.9));
    assert_eq!(camp.raids.difficulty, START_DIFFICULTY + 1);
}

#[test]
fn fourth_nightfall_ends() {
    let (mut camp, mut m) = raided(10);
    for fall in 1..=3 {
        raid_run::nightfall(&mut camp, &mut m);
        run_at(&mut camp, &mut m, 1000 + fall * 20);
        assert!(camp.raids.active.is_some(), "nightfall {fall}");
    }
    raid_run::nightfall(&mut camp, &mut m);
    run_at(&mut camp, &mut m, 2000);
    assert_eq!(camp.raids.active, None);
    assert_eq!(m.raid.removed.len(), 10);
    assert_eq!(said(&camp, "raid_beaten_barbarian"), 0, "they were not beaten");
}

#[test]
fn mercy_over_half() {
    let (mut camp, mut m) = raided(10);
    let lost: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    for &id in &lost[..2] {
        camp.died(id, "raider", [0, 64, 0], 1001);
    }
    run_at(&mut camp, &mut m, 1020);
    assert!(camp.raids.active.is_some(), "4 of 8 is not above half");
    camp.died(lost[2], "raider", [0, 64, 0], 1021);
    run_at(&mut camp, &mut m, 1040);
    assert_eq!(camp.raids.active, None);
    assert_eq!((said(&camp, "raid_mercy"), camp.raids.extra_days), (1, 2 * camp.rt.raid_settings.average_nights as u32));
}

#[test]
fn peaceful_ends_raid() {
    let (mut camp, mut m) = raided(10);
    m.peaceful = true;
    run_at(&mut camp, &mut m, 1001);
    assert_eq!(camp.raids.active, None);
    assert_eq!((m.raid.removed.len(), m.raid.bars.len(), fires_standing(&m)), (10, 0, 0));
    assert_eq!(said(&camp, "raid_peace"), 1);
    assert_eq!(m.raid.horns.len(), 1, "no victory horn");
    camp.raids.nightfall(&night(true, 0.9));
    assert_eq!((camp.raids.difficulty, camp.raids.extra_days), (START_DIFFICULTY, 0), "nothing to learn from it");
}

#[test]
fn unloaded_respawns_captured_does_not() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    // One walks out of the loaded world, one is carried to a cell (discarded all the same).
    let (gone, taken) = (all[0], all[1]);
    let kind = m.raid.raiders.remove(&gone).unwrap().0;
    assert!(raid_run::captured(&mut camp, taken));
    m.raid.raiders.remove(&taken);
    run_at(&mut camp, &mut m, 1480);
    assert_eq!(m.raid.next, 10, "not before the update");
    run_at(&mut camp, &mut m, 1500);
    assert_eq!(m.raid.next, 11, "one comes back");
    assert_eq!(m.raid.raiders.get(&11).map(|r| r.0), Some(kind));
    assert!(raid_run::on_roster(&camp, 11) && !raid_run::on_roster(&camp, gone) && !raid_run::on_roster(&camp, taken));
    assert_eq!((raid_run::alive(active(&camp)), active(&camp).initial, active(&camp).dead_raiders), (9, 10, 0));
    run_at(&mut camp, &mut m, 2000);
    assert_eq!(m.raid.next, 11, "all are there");
}

#[test]
fn a_ravagers_rider_is_on_the_roster() {
    let mut camp = colony(8, 8, &[1; 8]);
    let mut m = online();
    m.raid.on = true;
    camp.rt.evolution = 0.8;
    assert!(raid_mods(camp.rt.evolution).tier >= 4);
    camp.rt.raid_settings.max_raiders = 60;
    assert_eq!(start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(24)), Start::Started);
    let members = &active(&camp).points[0].members;
    let ravagers = members.iter().filter(|m| m.kind == "minecraft:ravager").count();
    assert!(ravagers > 0);
    assert_eq!(members.len(), m.raid.raiders.len(), "riders included");
}

#[test]
fn camp_fires_are_restored_when_their_ground_loads_and_players_blocks_stay() {
    let (mut camp, mut m) = raided(20);
    let fires = active(&camp).points[0].campfires.clone();
    block(&mut m, fires[0], "minecraft:chest");
    m.blocks.insert(fires[1], BlockView::Unloaded);
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Nightfall);
    assert_eq!(m.blocks.get(&fires[0]).and_then(|b| b.id()), Some("minecraft:chest"));
    assert_eq!(camp.raids.restore.iter().map(|r| r.pos).collect::<Vec<_>>(), [fires[1]]);
    block(&mut m, fires[1], raid_run::CAMPFIRE);
    run_at(&mut camp, &mut m, 2000);
    assert_eq!((fires_standing(&m), camp.raids.restore.len()), (0, 0));
}

#[test]
fn each_raid_key_ranged() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("raid_difficulty", 5, 0, 10),
        ("raid_max_raiders", 24, 6, 80),
        ("raid_min_nights", 10, 1, 30),
        ("raid_average_nights", 14, 1, 50),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key} below low");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key} above high");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
    }
    for (key, default) in [
        ("raids_enabled", true),
        ("raid_night_only", true),
        ("raid_kidnapping", true),
        ("raid_break_blocks", true),
        ("raid_break_doors", true),
        ("raid_doctors_shelter", false),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        let flipped = (!default).to_string();
        r.set(key, &flipped).unwrap();
        assert_eq!(r.get(key), Some(flipped), "{key}");
        assert!(r.set(key, "maybe").is_err(), "{key}");
    }
    let s = Settings::of(&r);
    assert!(s.doctors_shelter);
    assert!(!Settings::of(&Rules::decode("{}")).doctors_shelter, "older saves default doctors_shelter to false");
}

#[test]
fn raids_guide_page_has_en_and_de_lang_keys() {
    let en: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).expect("en_us.json");
    let de: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/de_de.json")).expect("de_de.json");
    let lines = crate::engine::guide_pages::PAGES.iter().find(|p| p.0 == "raids").map(|p| p.1).expect("raids guide page");
    let mut keys: Vec<String> = vec!["guide.foundry_settlements.raids".into()];
    for n in 0..lines {
        keys.push(format!("guide.foundry_settlements.raids.{n}"));
    }
    for k in [
        "message.foundry_settlements.raids_camp_off",
        "message.foundry_settlements.raids_world_off",
        "message.foundry_settlements.raids_on",
        "message.foundry_settlements.raids_off",
        "message.foundry_settlements.raid_none_active",
        "message.foundry_settlements.raid_ended",
        "message.foundry_settlements.rally_denied",
        "message.foundry_settlements.rally_none",
        "message.foundry_settlements.rally_called",
    ] {
        keys.push(k.into());
    }
    for key in &keys {
        assert!(en.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "missing en_us key {key}");
        assert!(de.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "missing de_de key {key}");
    }
}

#[test]
fn no_raid_comes_to_a_colony_with_nobody_free() {
    let mut camp = colony(1, 1, &[1]);
    assert!(can_raid(&camp, &online()));
    assert!(camp.imprison(0, [0, 64, 4], 50));
    assert!(!can_raid(&camp, &online()));
}

#[test]
fn no_infestation_is_rolled_for_a_colony_with_nobody_free() {
    let rolled = |mut camp: Camp| {
        let mut w = Mock::default();
        (10..200).any(|day| {
            crate::core::infest::tick(&mut camp, &mut w, day * 24_000);
            camp.infest.search_left > 0
        })
    };
    let mut held = colony(1, 1, &[1]);
    assert!(rolled(held.clone()));
    assert!(held.imprison(0, [0, 64, 4], 50));
    assert!(!rolled(held));
}
