//! `mobs_tests::illagers`.

use crate::core::camp::Camp;
use crate::core::mobs::illagers::{self, PILLAGER, QUIET, SCOUT_TICKS, UNITS, VINDICATOR};
use crate::core::raiders::{self, EVOKER, RAVAGER};
use crate::core::raids::{self, Culture, Horde};

fn colony() -> Camp {
    Camp::new(100, "camp", [0, 64, 0])
}

#[test]
fn units_are_the_vanilla_types_with_an_elite_boss_and_ravagers() {
    for (kind, culture, role) in UNITS {
        assert_eq!(raiders::kind_of(culture, role), kind);
        assert_eq!(raids::member(kind), Some((culture, role)));
        assert_eq!(
            raids::raider(kind),
            None,
            "hooks must not take wild {kind} for a raider"
        );
        assert_eq!(raiders::unit_id(kind), Some(kind));
    }
    let list = &raiders::units(Culture::Illager, &[Horde::of(24)], 0, 24)[0];
    assert!(list.iter().any(|u| u.kind == PILLAGER) && list.iter().any(|u| u.kind == VINDICATOR));
    assert!(list.iter().any(|u| u.kind == EVOKER && u.elite));
    assert_eq!(
        list.iter()
            .filter(|u| u.kind == RAVAGER && u.rider == Some(PILLAGER))
            .count(),
        2
    );
}

#[test]
fn raid_scaling_covers_the_boss_but_not_a_tier_extra_evoker() {
    assert!(raiders::stats(EVOKER, 0, 1.0, false).is_none());
    assert_eq!(raiders::stats(EVOKER, 0, 1.0, true).unwrap().health, 30.0);
    assert!(raiders::stats(PILLAGER, 0, 1.0, false).is_some());
    assert_eq!(
        raiders::loadout(PILLAGER, 5, false),
        raiders::Loadout::default()
    );
}

#[test]
fn faction_and_key_map_both_ways() {
    assert_eq!(raids::culture_of_faction(10), Some(Culture::Illager));
    assert_eq!(raids::raid_faction(None, Culture::Illager), Some(10));
    assert_eq!(Culture::from_key("illager"), Some(Culture::Illager));
}

#[test]
fn nothing_picks_them_until_an_outpost_scouts_or_an_omen_and_never_with_the_rule_off() {
    let mut camp = colony();
    assert!(!illagers::may_pick_illager(&camp, 0));
    assert!(!illagers::found_outpost(&mut camp, [700, 64, 0]));
    assert!(illagers::found_outpost(&mut camp, [500, 64, 0]));
    assert!(
        !illagers::found_outpost(&mut camp, [520, 64, 0]),
        "the same outpost"
    );
    assert_eq!(illagers::pick(&camp, 0, 0), Some(10));
    assert_eq!(illagers::pick(&camp, 0, 1), None);
    camp.rt.mob_rules.illager_raids = false;
    assert!(!illagers::may_pick_illager(&camp, 0));
    assert!(!illagers::scouted(&mut camp) && !illagers::omen(&mut camp, &[1], 0));
}

#[test]
fn a_patrol_that_stays_scouts_and_brings_the_raid_two_nights_sooner() {
    let mut camp = colony();
    assert!(!illagers::patrol_seen(&mut camp, &[1, 2], 100));
    assert!(
        !illagers::patrol_seen(&mut camp, &[], 200),
        "killed whole: forgotten"
    );
    assert!(!illagers::patrol_seen(&mut camp, &[1], 300 + SCOUT_TICKS));
    let nights = camp.raids.nights_since;
    assert!(illagers::patrol_seen(
        &mut camp,
        &[1],
        300 + 2 * SCOUT_TICKS
    ));
    assert_eq!(camp.raids.nights_since, nights + 2);
    assert!(illagers::may_pick_illager(&camp, 0));
    assert!(
        !illagers::patrol_seen(&mut camp, &[1], 300 + 3 * SCOUT_TICKS),
        "once"
    );
    illagers::launched(&mut camp, Culture::Illager);
    assert!(!illagers::may_pick_illager(&camp, 0));
}

#[test]
fn bad_omen_books_one_certain_raid() {
    let mut camp = colony();
    assert!(illagers::omen(&mut camp, &[7], 0));
    assert!(camp.raids.next.as_ref().is_some_and(|p| p.forced));
    assert!(!illagers::omen(&mut camp, &[7], 20), "the same effect");
    assert_eq!(illagers::pick(&camp, 0, 1), Some(10));
}

#[test]
fn a_cleared_outpost_stops_them_for_twenty_days() {
    let mut camp = colony();
    illagers::found_outpost(&mut camp, [200, 0, 0]);
    assert!(
        !illagers::destroy_outpost(&mut camp, [200, 0, 0], 5),
        "the captain lives"
    );
    assert!(illagers::captain_slain(&mut camp, [210, 70, 0]));
    assert!(illagers::destroy_outpost(&mut camp, [200, 0, 0], 5));
    illagers::scouted(&mut camp);
    assert!(!illagers::may_pick_illager(&camp, 5 + QUIET - 1));
    assert!(illagers::may_pick_illager(&camp, 5 + QUIET));
}

#[test]
fn state_saves_and_old_saves_load() {
    let mut camp = colony();
    illagers::found_outpost(&mut camp, [200, 0, 0]);
    let text = serde_json::to_string(&camp.illagers).unwrap();
    assert_eq!(
        serde_json::from_str::<illagers::IllagerState>(&text).unwrap(),
        camp.illagers
    );
    assert!(
        serde_json::from_str::<illagers::IllagerState>("{}")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_cleared_outpost_pleases_a_known_enemy_of_the_illagers_and_its_marker_follows_the_rule() {
    use crate::core::camp::Known;
    use crate::core::diplomacy::Roster;
    use crate::core::factions::{ENEMY_CAMP_DESTROYED, FactionKind, Why};
    use crate::core::presence::reward_enemies;
    use crate::core::sites::{SiteKey, SiteState};

    let roster = Roster::new(55);
    let mut camp = colony();
    roster.apply(&mut camp.factions, 50);
    let friend = FactionKind::CivilSettlement.slot();
    let id = FactionKind::Illagers.slot();
    let enemies = roster.enemies_of(id);
    assert!(enemies.contains(&friend));
    let why = Why::EnemyCampDestroyed;
    assert!(reward_enemies(&mut camp, &enemies, id, [200, 0], why, 5).is_empty(), "not known");
    camp.remember_site(Known {
        key: SiteKey::Seed { set: 0, cx: 30, cz: 30 },
        pos: [500, 500],
        faction: friend,
        name: "NearTown".into(),
        state: SiteState::Inhabited,
        seen_day: 1,
    });
    let before = camp.factions.get(friend).unwrap().goodwill;
    assert_eq!(reward_enemies(&mut camp, &enemies, id, [200, 0], why, 5), vec![friend]);
    let after = camp.factions.get(friend).unwrap().goodwill;
    assert!((after - before - ENEMY_CAMP_DESTROYED).abs() < 1e-4);

    let marked = |camp: &Camp| crate::core::markers::markers(camp).iter().any(|m| m.id == "illager-200-0");
    illagers::found_outpost(&mut camp, [200, 0, 0]);
    assert!(marked(&camp));
    camp.rt.mob_rules.illager_raids = false;
    assert!(!marked(&camp));
}
