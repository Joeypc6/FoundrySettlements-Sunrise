//! KIDNAP K2: captivity moods — taken, held refresh, home again, confirmed death, turned, and rules keys.

use super::*;
use crate::core::captive_thoughts::{self, THOUGHT_DEFS};
use crate::core::captivity::{self, AdvanceCtx};
use crate::core::death_thoughts::{MY_FAMILY_DIED, MY_LOVER_DIED};
use crate::core::kidnap::{CaptiveState, DeathCause, NewsKind};
use crate::core::kinship::{Tie, TieKind};
use crate::core::people::Trait;
use crate::core::thoughts::{self, CATHARSIS, DAY};

fn col_mut(camp: &mut Camp, id: ColonistId) -> &mut crate::core::camp::Colonist {
    let i = camp.index(id).unwrap();
    &mut camp.colonists[i]
}

fn has(camp: &Camp, id: ColonistId, key: &str, now: u64) -> bool {
    let i = camp.index(id).unwrap();
    camp.colonists[i].thoughts.list.iter().any(|t| t.key == key && t.until > now)
}

fn count_key(camp: &Camp, id: ColonistId, key: &str) -> usize {
    let i = camp.index(id).unwrap();
    camp.colonists[i].thoughts.list.iter().filter(|t| t.key == key).count()
}

fn until_of(camp: &Camp, id: ColonistId, key: &str) -> Option<u64> {
    let i = camp.index(id).unwrap();
    camp.colonists[i].thoughts.list.iter().find(|t| t.key == key).map(|t| t.until)
}

fn total(camp: &Camp, id: ColonistId, now: u64) -> i32 {
    let i = camp.index(id).unwrap();
    camp.colonists[i].thoughts.total(now, &camp.colonists[i].traits)
}

#[test]
fn one_thought_by_strongest_tie() {
    let mut m = Mock::default();
    let mut camp = camp_with(7, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let (victim, lover, family, friend, rival, stranger, psycho) =
        (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6]);
    // Lover also has high friend bond and sibling tie would be weaker: lover must win with exactly 1 thought.
    camp.kin.push(Tie { a: lover, b: victim, kind: TieKind::Lover });
    col_mut(&mut camp, lover).bonds.colonists.insert(victim.0, 80);
    // Family also has rival bond: family > rival.
    camp.kin.push(Tie { a: family, b: victim, kind: TieKind::Sibling });
    col_mut(&mut camp, family).bonds.colonists.insert(victim.0, -60);
    // Friend, rival, stranger, psychopath.
    col_mut(&mut camp, friend).bonds.colonists.insert(victim.0, 60);
    col_mut(&mut camp, rival).bonds.colonists.insert(victim.0, -60);
    col_mut(&mut camp, psycho).traits = vec![Trait::Psychopath];
    camp.kin.push(Tie { a: psycho, b: victim, kind: TieKind::ParentOf });

    let now = 1000;
    captivity::take_colonist(&mut camp, &mut m, victim, 3, now).unwrap();

    // Every observer got at most one thought (psychopath gets none).
    for obs in [lover, family, friend, rival, stranger] {
        assert_eq!(camp.colonists[camp.index(obs).unwrap()].thoughts.list.len(), 1, "one thought for {obs:?}");
    }
    assert!(has(&camp, lover, "kidnapped_lover", now));
    assert_eq!(total(&camp, lover, now), -28);
    assert!(has(&camp, family, "kidnapped_family", now));
    assert_eq!(total(&camp, family, now), -24);
    assert!(has(&camp, friend, "kidnapped_friend", now));
    assert_eq!(total(&camp, friend, now), -16);
    assert!(has(&camp, rival, "my_rival_lost", now));
    assert_eq!(total(&camp, rival, now), 20);
    assert!(has(&camp, stranger, "kidnapped_colonist", now));
    assert_eq!(total(&camp, stranger, now), -6);
    assert_eq!(camp.colonists[camp.index(psycho).unwrap()].thoughts.list.len(), 0);
    assert_eq!(total(&camp, psycho, now), 0);

    // Every new thought def is registered in thoughts::KNOWN.
    for d in THOUGHT_DEFS {
        assert!(thoughts::find(d.key).is_some(), "missing in KNOWN: {}", d.key);
    }
    assert!(thoughts::find(MY_LOVER_DIED.key).is_some());
    assert!(thoughts::find(MY_FAMILY_DIED.key).is_some());
}

#[test]
fn held_thought_extends_without_stacking() {
    let mut m = Mock::default();
    let mut camp = camp_with(5, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let (victim, lover, family, friend, stranger) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
    camp.kin.push(Tie { a: lover, b: victim, kind: TieKind::Lover });
    camp.kin.push(Tie { a: family, b: victim, kind: TieKind::ParentOf });
    col_mut(&mut camp, friend).bonds.colonists.insert(victim.0, 60);

    let start = 1000;
    captivity::take_colonist(&mut camp, &mut m, victim, 3, start).unwrap();

    // Refresh daily for 8 days: lover/family/friend extend in place (still 1 thought, never stacked);
    // stranger caps at 6 days and expires by day 7.
    for day in 1..=5 {
        let now = start + day * DAY;
        camp.social(&m, now);
        assert_eq!(count_key(&camp, lover, "kidnapped_lover"), 1);
        assert_eq!(count_key(&camp, family, "kidnapped_family"), 1);
        assert_eq!(count_key(&camp, friend, "kidnapped_friend"), 1);
        assert_eq!(count_key(&camp, stranger, "kidnapped_colonist"), 1);
        assert_eq!(total(&camp, lover, now), -28, "day {day}: no stacking");
        assert!(has(&camp, stranger, "kidnapped_colonist", now), "day {day}");
    }
    let day7 = start + 7 * DAY;
    camp.social(&m, day7);
    assert_eq!(count_key(&camp, lover, "kidnapped_lover"), 1);
    assert_eq!(count_key(&camp, family, "kidnapped_family"), 1);
    assert_eq!(count_key(&camp, friend, "kidnapped_friend"), 1);
    assert!(has(&camp, lover, "kidnapped_lover", day7));
    assert!(has(&camp, family, "kidnapped_family", day7));
    assert!(has(&camp, friend, "kidnapped_friend", day7));
    assert!(!has(&camp, stranger, "kidnapped_colonist", day7), "stranger caps at 6 days");
    assert_eq!(until_of(&camp, lover, "kidnapped_lover"), Some(day7 + 2 * DAY));

    // Once news is Joined, refresh_held stops extending even for a lover.
    camp.kidnapped[0].news.what = NewsKind::Joined;
    let day10 = start + 10 * DAY;
    camp.social(&m, day10);
    assert!(!has(&camp, lover, "kidnapped_lover", day10));
}

#[test]
fn home_removes_by_key_and_source() {
    let mut m = Mock::default();
    let mut camp = camp_with(7, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let (v1, v2, lover, family, friend, rival, stranger) =
        (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6]);
    camp.kin.push(Tie { a: lover, b: v1, kind: TieKind::Lover });
    camp.kin.push(Tie { a: family, b: v1, kind: TieKind::Sibling });
    col_mut(&mut camp, friend).bonds.colonists.insert(v1.0, 60);
    col_mut(&mut camp, rival).bonds.colonists.insert(v1.0, -60);

    // Unrelated thought sharing the exact same source as v1 must survive removal.
    col_mut(&mut camp, lover)
        .thoughts
        .add_def(&CATHARSIS, CATHARSIS.raw, 1000, &[], Some(v1.0));

    captivity::take_colonist(&mut camp, &mut m, v1, 3, 1000).unwrap();
    captivity::take_colonist(&mut camp, &mut m, v2, 3, 1000).unwrap();
    assert_eq!(camp.kidnapped.len(), 2);

    // Return v1 via outpost rescue (from_outpost = true).
    m.raid.on = true;
    camp.kidnapped[0].flags |= crate::core::kidnap::FLAG_OUTPOST_RESCUE;
    let home_at = 2000;
    assert!(captivity::restore_home(&mut camp, &mut m, 0, home_at));

    // v1's kidnapped thoughts are gone; v2's kidnapped thoughts remain; unrelated catharsis with v1's source remains.
    assert!(!has(&camp, lover, "kidnapped_lover", home_at));
    assert!(has(&camp, lover, "kidnapped_colonist", home_at), "v2 thought kept (different source)");
    assert!(has(&camp, lover, "catharsis", home_at), "unrelated thought with same source kept");
    assert!(has(&camp, lover, "home_lover", home_at));
    assert!(has(&camp, family, "home_family", home_at));
    assert!(has(&camp, friend, "home_friend", home_at));
    assert!(!has(&camp, rival, "my_rival_lost", home_at));
    assert!(!has(&camp, rival, "home_colonist", home_at));
    assert!(has(&camp, stranger, "home_colonist", home_at));

    // Outpost returnee gets rescued_from_captivity (+36) AND home_colonist (+8), NOT rescued.
    assert!(has(&camp, v1, "rescued_from_captivity", home_at));
    assert!(has(&camp, v1, "home_colonist", home_at));
    assert!(!has(&camp, v1, "rescued", home_at));
    assert_eq!(total(&camp, v1, home_at), 44);
    assert_eq!(until_of(&camp, v1, "rescued_from_captivity"), Some(home_at + 30 * DAY));
    assert_eq!(until_of(&camp, lover, "home_lover"), Some(home_at + 6 * DAY));
}

#[test]
fn death_only_when_learned() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let (victim, lover, family, stranger) = (ids[0], ids[1], ids[2], ids[3]);
    camp.kin.push(Tie { a: lover, b: victim, kind: TieKind::Lover });
    camp.kin.push(Tie { a: family, b: victim, kind: TieKind::ParentOf });
    camp.rt.last_pos.insert(family, camp.center);

    let now = 1000;
    captivity::take_colonist(&mut camp, &mut m, victim, 3, now).unwrap();

    // Captive dies secretly (death news chance = 0): NO death thoughts, NO memorial, kidnapped thoughts stay.
    camp.rt.rules.captive_death_news_percent = 0;
    camp.kidnapped[0].state = CaptiveState::Dead { cause: DeathCause::Executed };
    camp.kidnapped[0].state_hour = 24;
    camp.kidnapped[0].hours = 48;
    let events = captivity::advance(
        &mut camp.kidnapped[0],
        &camp.rt.rules,
        AdvanceCtx { world_seed: 1, camp_seed: 2, has_tied_kin: true },
    );
    assert!(events.is_empty());
    assert!(camp.memorials.is_empty());
    assert!(!has(&camp, lover, "my_lover_died", now));
    assert!(!has(&camp, stranger, "colonist_died", now));
    assert!(has(&camp, lover, "kidnapped_lover", now));

    // Now the colony learns of the death: kidnapped thoughts removed, memorial added, mourning applied without witness.
    let learn_at = 5000;
    captive_thoughts::on_learned_death(&mut camp, victim.0, "C0", learn_at);
    assert_eq!(camp.memorials.len(), 1);
    assert_eq!(camp.memorials[0].cause, "died in captivity");
    assert!(camp.corpses.is_empty(), "no corpse for captivity death");
    assert!(!has(&camp, lover, "kidnapped_lover", learn_at));
    assert!(has(&camp, lover, "colonist_died", learn_at));
    assert!(has(&camp, lover, "my_lover_died", learn_at));
    assert!(!has(&camp, lover, "witnessed_ally_death", learn_at));
    assert!(has(&camp, family, "colonist_died", learn_at));
    assert!(has(&camp, family, "my_family_died", learn_at));
    assert!(!has(&camp, family, "witnessed_family_death", learn_at), "no witness thought for captivity death");
    assert!(has(&camp, stranger, "colonist_died", learn_at));
    // Lover tie ended after mourning was applied.
    assert!(camp.kin.iter().all(|t| !(t.kind == TieKind::Lover && (t.a == victim || t.b == victim))));
}

#[test]
fn lover_and_family_death() {
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let (dead, lover, sibling, friend, rival, psycho) =
        (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]);
    // Lover also has friend bond; sibling also has rival bond; kin ties must replace friend/rival.
    camp.kin.push(Tie { a: lover, b: dead, kind: TieKind::Lover });
    col_mut(&mut camp, lover).bonds.colonists.insert(dead.0, 80);
    camp.kin.push(Tie { a: sibling, b: dead, kind: TieKind::Sibling });
    col_mut(&mut camp, sibling).bonds.colonists.insert(dead.0, -60);
    col_mut(&mut camp, friend).bonds.colonists.insert(dead.0, 60);
    col_mut(&mut camp, rival).bonds.colonists.insert(dead.0, -60);
    col_mut(&mut camp, psycho).traits = vec![Trait::Psychopath];
    camp.kin.push(Tie { a: psycho, b: dead, kind: TieKind::ParentOf });

    // Put lover, sibling, and friend near the death spot.
    let at = [10, 64, 10];
    camp.rt.last_pos.insert(lover, [12, 64, 10]);
    camp.rt.last_pos.insert(sibling, [12, 64, 10]);
    camp.rt.last_pos.insert(friend, [12, 64, 10]);

    let now = 500;
    camp.died(dead, "minecraft:zombie", at, now);

    // Lover: colonist_died (-3) + witnessed_ally_death (-5) + my_lover_died (-20) = -28 raw = -56 mood.
    assert!(has(&camp, lover, "my_lover_died", now));
    assert!(!has(&camp, lover, "my_friend_died", now));
    assert!(has(&camp, lover, "witnessed_ally_death", now));
    assert_eq!(until_of(&camp, lover, "my_lover_died"), Some(now + 30 * DAY));
    assert_eq!(total(&camp, lover, now), (-3 - 5 - 20) * 2);

    // Nearby sibling: colonist_died (-3) + witnessed_family_death (-6, NOT ally) + my_family_died (-14, NOT rival) = -23 raw = -46 mood.
    assert!(has(&camp, sibling, "my_family_died", now));
    assert!(!has(&camp, sibling, "my_rival_died", now));
    assert!(has(&camp, sibling, "witnessed_family_death", now));
    assert!(!has(&camp, sibling, "witnessed_ally_death", now));
    assert_eq!(until_of(&camp, sibling, "my_family_died"), Some(now + 30 * DAY));
    assert_eq!(total(&camp, sibling, now), (-3 - 6 - 14) * 2);

    // Non-kin friend and rival behave as before.
    assert!(has(&camp, friend, "my_friend_died", now));
    assert!(has(&camp, friend, "witnessed_ally_death", now));
    assert!(has(&camp, rival, "my_rival_died", now));
    // Psychopath relative ignores death & witness thoughts.
    assert_eq!(total(&camp, psycho, now), 0);
}

#[test]
fn mood_keys_apply() {
    let mut m = Mock::default();
    let mut camp = camp_with(5, &mut m);
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let (victim, lover, family, friend, stranger) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
    camp.kin.push(Tie { a: lover, b: victim, kind: TieKind::Lover });
    camp.kin.push(Tie { a: family, b: victim, kind: TieKind::Sibling });
    col_mut(&mut camp, friend).bonds.colonists.insert(victim.0, 60);

    // Override rule keys to non-default values and verify every K2 path reads Rules.
    camp.rt.rules.mood_kidnapped_lover = -25;
    camp.rt.rules.mood_kidnapped_family = -19;
    camp.rt.rules.mood_kidnapped_friend = -11;
    camp.rt.rules.mood_kidnapped_colonist = -5;
    camp.rt.rules.mood_home_lover = 21;
    camp.rt.rules.mood_home_family = 17;
    camp.rt.rules.mood_home_friend = 13;
    camp.rt.rules.mood_home_colonist = 7;
    camp.rt.rules.mood_rescued_from_captivity = 23;
    camp.rt.rules.mood_turned_lover = -18;
    camp.rt.rules.mood_turned_family = -15;
    camp.rt.rules.mood_turned_friend = -9;
    camp.rt.rules.mood_turned_colonist = -4;
    camp.rt.rules.mood_my_lover_died = -30;
    camp.rt.rules.mood_my_family_died = -22;

    // 1. Taken thoughts use Rules::mood_kidnapped_*.
    captivity::take_colonist(&mut camp, &mut m, victim, 3, 1000).unwrap();
    assert_eq!(total(&camp, lover, 1000), -50);
    assert_eq!(total(&camp, family, 1000), -38);
    assert_eq!(total(&camp, friend, 1000), -22);
    assert_eq!(total(&camp, stranger, 1000), -10);

    // 2. Turned thoughts replace taken thoughts and use Rules::mood_turned_*.
    captive_thoughts::on_learned_turned(&mut camp, victim.0, 2000);
    assert!(!has(&camp, lover, "kidnapped_lover", 2000));
    assert!(has(&camp, lover, "turned_lover", 2000));
    assert_eq!(until_of(&camp, lover, "turned_lover"), Some(2000 + 10 * DAY));
    assert_eq!(total(&camp, lover, 2000), -36);
    assert_eq!(total(&camp, family, 2000), -30);
    assert_eq!(total(&camp, friend, 2000), -18);
    assert_eq!(total(&camp, stranger, 2000), -8);

    // clear_turned removes turned thoughts by key+source.
    captive_thoughts::clear_turned(&mut camp, victim.0);
    assert_eq!(total(&camp, lover, 2000), 0);
    assert_eq!(total(&camp, stranger, 2000), 0);

    // 3. Outpost return uses Rules::mood_rescued_from_captivity and Rules::mood_home_*.
    m.raid.on = true;
    camp.kidnapped[0].flags |= crate::core::kidnap::FLAG_OUTPOST_RESCUE;
    assert!(captivity::restore_home(&mut camp, &mut m, 0, 3000));
    assert_eq!(total(&camp, victim, 3000), (23 + 7) * 2);
    assert_eq!(total(&camp, lover, 3000), 42);
    assert_eq!(total(&camp, family, 3000), 34);
    assert_eq!(total(&camp, friend, 3000), 26);
    assert_eq!(total(&camp, stranger, 3000), 14);

    // 4. Death uses Rules::mood_my_lover_died and Rules::mood_my_family_died.
    for obs in [lover, family] {
        col_mut(&mut camp, obs).thoughts.list.clear();
    }
    camp.died(victim, "minecraft:zombie", [0, 64, 0], 4000);
    assert_eq!(total(&camp, lover, 4000), (-3 - 30) * 2);
    assert_eq!(total(&camp, family, 4000), (-3 - 22) * 2);
}
