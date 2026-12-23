//! `mobs_tests::illagers`.

use crate::core::camp::Camp;
use crate::core::colony_build::needs_build;
use crate::core::expansion::{EpochContext, run_epochs};
use crate::core::factions::FactionKind;
use crate::core::rules::Rules;
use crate::core::sites::{RegionState, SiteKey, SiteState};
use crate::core::thoughts::DAY;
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
    assert!(!illagers::scouted(&mut camp) && !illagers::omen(&mut camp, &[1], &[], 0));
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
    assert!(illagers::omen(&mut camp, &[7], &[], 0));
    assert!(camp.raids.next.as_ref().is_some_and(|p| p.forced));
    assert!(!illagers::omen(&mut camp, &[7], &[], 20), "the same effect");
    assert_eq!(illagers::pick(&camp, 0, 1), Some(10));
    assert!(!illagers::omen(&mut camp, &[], &[], 40), "stepped out of the claim");
    assert!(!illagers::omen(&mut camp, &[7], &[], 60), "back in with the same effect");
    assert!(!illagers::omen(&mut camp, &[], &[7], 80));
    assert!(illagers::omen(&mut camp, &[7], &[], 100), "a new effect");
}

#[test]
fn a_pending_vex_sweep_survives_a_restart() {
    let mut camp = colony();
    camp.illagers.evokers.push(5);
    illagers::ended(&mut camp, Culture::Illager);
    let text = serde_json::to_string(&camp.illagers).unwrap();
    let loaded: illagers::IllagerState = serde_json::from_str(&text).unwrap();
    assert!(loaded.sweep_vexes);
    assert_eq!(loaded.evokers, [5]);
}

#[test]
fn one_world_site_per_outpost_however_many_colonies_find_it() {
    let (mut first, mut second) = (colony(), Camp::new(200, "other", [100, 64, 0]));
    let mut region = RegionState::new();
    for camp in [&mut first, &mut second] {
        assert!(illagers::found_outpost(camp, [208, 0, 16]));
        let (site, _) = region.outpost([208, 16], None);
        assert!(illagers::agree(camp, &site, 3));
        assert!(!illagers::agree(camp, &site, 4), "nothing new");
    }
    assert_eq!(region.sites.len(), 1);
    let site = &region.sites[0];
    assert_eq!(site.key, SiteKey::Outpost { cx: 13, cz: 1 });
    assert_eq!(site.faction, FactionKind::Illagers.slot());
    assert_eq!(site.state, SiteState::Inhabited);
    assert!(!needs_build(site), "the structure is already there");
    for camp in [&first, &second] {
        assert_eq!(camp.known.len(), 1);
        assert_eq!((camp.known[0].key, camp.known[0].pos), (site.key, [208, 16]));
        assert_eq!(camp.known[0].name, site.name);
    }
    assert!(!site.name.is_empty());

    let (ruined, changed) = region.outpost([208, 16], Some(50));
    assert!(changed && ruined.state == SiteState::Ruined && ruined.ruined_at == Some(50));
    assert!(!region.outpost([208, 16], Some(60)).1, "ruined once");
    assert!(illagers::agree(&mut second, &ruined, 9));
    assert!(second.illagers.outposts[0].destroyed);
    assert_eq!(second.known[0].state, SiteState::Ruined);
    assert!(!illagers::may_pick_illager(&second, 1_000_000));
}

#[test]
fn a_ruined_outpost_is_never_resettled() {
    let mut rules = Rules::default();
    rules.faction_resettle_days = 1;
    let mut region = RegionState::new();
    region.outpost([208, 16], Some(0));
    for epochs in 1..=200 {
        let ctx = EpochContext {
            seed: 42,
            region: [0, 0],
            now: epochs * rules.faction_expansion_days.max(1) as u64 * DAY,
            evo: 0.5,
            rules: &rules,
            roster: None,
            claims: &[],
            world_spawn: [0, 0],
        };
        run_epochs(&mut region, &ctx);
    }
    let outpost = region.sites.iter().find(|s| s.is_outpost()).unwrap();
    assert_eq!((outpost.state, outpost.faction), (SiteState::Ruined, FactionKind::Illagers.slot()));
    assert_eq!(region.expanded_to, 200);
}

#[test]
fn outpost_sites_save_and_load_with_older_region_files() {
    let mut region = RegionState::new();
    region.outpost([-40, 25], None);
    let loaded = RegionState::decode(&region.encode()).unwrap();
    assert_eq!(loaded, region);
    assert_eq!(loaded.sites[0].key, SiteKey::Outpost { cx: -3, cz: 1 });
    let old = RegionState::decode(r#"{"version":1,"sites":[{"key":{"Founded":{"epoch":1,"n":0}}}]}"#).unwrap();
    assert_eq!(old.sites[0].key, SiteKey::Founded { epoch: 1, n: 0 });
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
    use crate::core::factions::{ENEMY_CAMP_DESTROYED, Why};
    use crate::core::presence::reward_enemies;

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
