//! SOCIAL (#906, #907): weddings, parties, funerals, tender nights, affairs and fights between rivals.

use super::*;
use crate::core::backstories::Backstory;
use crate::core::corpses::GRAVE;
use crate::core::kinship::{self, TieKind};
use crate::core::people::{CauseKind, Trait};
use crate::core::recreation::Activity;
use crate::core::schedule::{HourKind, hour_of};
use crate::core::social_days::Couple;
use crate::core::social_events::*;
use crate::core::thoughts::DAY;

const NOW: u64 = 1_000_000;
const SPOT: Pos = [14, 64, 4];
const MORNING: u64 = 4_000;
const AFTERNOON: u64 = 9_000;

fn town(n: usize, day_time: u64) -> (Camp, Mock) {
    let mut m = Mock { time: NOW, day_time: Some(day_time), ..Mock::default() };
    let mut camp = camp_with(n, &mut m);
    camp.rt.last_tick = Some(NOW);
    camp.rt.rules.romance_enabled = false;
    // Each test asks for what it is about.
    (camp.social.next_party, camp.social.next_brawl) = (NOW + 90 * DAY, NOW + 90 * DAY);
    (camp, m)
}

fn ids(camp: &Camp) -> Vec<ColonistId> {
    camp.colonists.iter().map(|c| c.id).collect()
}

/// Colonists 0 and 1 are engaged since `engaged`.
fn betroth(camp: &mut Camp, engaged: u64) -> (ColonistId, ColonistId) {
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    assert!(kinship::add_symmetric_tie(camp, a, b, TieKind::Lover));
    camp.social.couples.push(Couple { engaged: Some(engaged), next_tender: NOW + 90 * DAY, ..Couple::new(a, b, NOW / DAY) });
    (a, b)
}

fn score(camp: &mut Camp, a: ColonistId, b: ColonistId, ab: i32, ba: i32) {
    for (x, y, v) in [(a, b, ab), (b, a, ba)] {
        let i = camp.index(x).unwrap();
        camp.colonists[i].bonds.colonists.insert(y.0, v);
    }
}

fn feels(camp: &Camp, id: ColonistId, key: &str) -> bool {
    camp.colonists[camp.index(id).unwrap()].thoughts.list.iter().any(|t| t.key == key)
}

fn told(camp: &Camp, key: &str) -> usize {
    let full = format!("message.foundry_settlements.{key}");
    camp.rt.jail.notes.iter().filter(|n| n.key == full).count()
}

fn attending(camp: &Camp) -> usize {
    camp.colonists.iter().filter(|c| matches!(c.task.as_ref().map(|t| &t.kind), Some(camp::TaskKind::Recreate { activity: Activity::Gathering, .. }))).count()
}

fn reload(camp: &Camp, m: &Mock) -> Camp {
    let mut again = camp::decode(&camp::encode(camp)).unwrap();
    again.rt.last_tick = Some(m.time);
    again.rt.rules = camp.rt.rules.clone();
    again
}

// ---- weddings

#[test]
fn an_engaged_couple_weds_at_the_wedding_spot_before_its_guests() {
    let (mut camp, mut m) = town(4, MORNING);
    block(&mut m, SPOT, WEDDING_SPOT);
    let (a, b) = betroth(&mut camp, NOW - WEDDING_AFTER);
    let guests = &ids(&camp)[2..];
    assert!(run(&mut camp, &mut m, 1_000, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    assert_eq!(camp.social.gathering.as_ref().unwrap().at, SPOT);
    assert_eq!((attending(&camp), told(&camp, "social_wedding")), (4, 1));
    assert!(!camp.social.married(a, b), "only once it is over");
    assert!(run(&mut camp, &mut m, WEDDING_LASTS + 500, |c, _| c.social.gathering.is_none()));
    assert!(camp.social.married(b, a) && !camp.social.engaged(a, b));
    assert_eq!((told(&camp, "social_married"), attending(&camp)), (1, 0));
    assert!(feels(&camp, a, "just_married") && feels(&camp, b, "just_married") && !feels(&camp, a, "wedding_guest"));
    assert!(guests.iter().all(|&g| feels(&camp, g, "wedding_guest")));
    assert!(camp.trade.events.festivals.iter().any(|f| f.id == "wedding"));
    assert_eq!(camp.trade.events.log.iter().filter(|e| e.id == "wedding").count(), 1);
    run(&mut camp, &mut m, 1_000, |_, _| false);
    assert!(camp.social.gathering.is_none(), "they marry once");
}

#[test]
fn without_a_spot_they_wait_and_then_wed_where_people_meet() {
    let (mut camp, mut m) = town(2, MORNING);
    betroth(&mut camp, NOW - WEDDING_AFTER);
    assert!(!run(&mut camp, &mut m, 600, |c, _| c.social.gathering.is_some()));
    camp.social.couples[0].engaged = Some(NOW - NO_SPOT_AFTER);
    assert!(run(&mut camp, &mut m, 600, |c, _| c.social.gathering.is_some()));
    assert_eq!(camp.social.gathering.as_ref().unwrap().at, camp.hall.unwrap_or(camp.center));
}

#[test]
fn neither_work_hours_nor_bedtime_end_a_ceremony() {
    let (mut camp, mut m) = town(3, MORNING);
    block(&mut m, SPOT, WEDDING_SPOT);
    ordinary_bed(&mut m, [3, 64, 3]);
    let (a, b) = betroth(&mut camp, NOW - WEDDING_AFTER);
    assert!(run(&mut camp, &mut m, 1_000, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    for c in &mut camp.colonists {
        c.day_plan.0.fill(HourKind::Work);
    }
    run(&mut camp, &mut m, 50, |_, _| false);
    assert_eq!(attending(&camp), 3, "the shift starts without them");
    for c in &mut camp.colonists {
        c.day_plan.0.fill(HourKind::Sleep);
    }
    m.night = true;
    run(&mut camp, &mut m, 50, |_, _| false);
    assert_eq!(attending(&camp), 3, "and bed waits");
    assert!(run(&mut camp, &mut m, WEDDING_LASTS + 500, |c, _| c.social.married(a, b)));
}

#[test]
fn a_reload_mid_ceremony_goes_on_with_it() {
    let (mut camp, mut m) = town(3, MORNING);
    block(&mut m, SPOT, WEDDING_SPOT);
    let (a, b) = betroth(&mut camp, NOW - WEDDING_AFTER);
    assert!(run(&mut camp, &mut m, 1_000, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    let mut camp = reload(&camp, &m);
    assert!(run(&mut camp, &mut m, WEDDING_LASTS + 500, |c, _| c.social.gathering.is_none()));
    assert!(camp.social.married(a, b));
}

#[test]
fn a_raid_breaks_the_wedding_off_and_it_is_held_later() {
    let (mut camp, mut m) = town(3, MORNING);
    block(&mut m, SPOT, WEDDING_SPOT);
    let (a, b) = betroth(&mut camp, NOW - WEDDING_AFTER);
    assert!(run(&mut camp, &mut m, 1_000, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    camp.raids.active = Some(Default::default());
    let now = m.time;
    camp.social_events_pass(&mut m, now);
    assert!(camp.social.gathering.is_none() && camp.social.engaged(a, b) && !camp.social.married(a, b));
    assert_eq!((attending(&camp), told(&camp, "social_wedding_off")), (0, 1));
    camp.raids.active = None;
    let again = camp.social.next_ceremony;
    camp.social_events_pass(&mut m, again - 1);
    assert!(camp.social.gathering.is_none());
    camp.social_events_pass(&mut m, again);
    assert!(camp.social.gathering.is_some());
}

#[test]
fn a_partner_who_dies_mid_ceremony_is_still_named() {
    for reloaded in [false, true] {
        let (mut camp, mut m) = town(4, MORNING);
        block(&mut m, SPOT, WEDDING_SPOT);
        let (_, b) = betroth(&mut camp, NOW - WEDDING_AFTER);
        assert!(run(&mut camp, &mut m, 1_000, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
        if reloaded {
            camp = reload(&camp, &m);
        }
        let now = m.time;
        camp.died(b, "minecraft:zombie", [8, 64, 8], now).unwrap();
        camp.social_events_pass(&mut m, now);
        assert!(camp.social.gathering.is_none());
        let note = camp.rt.jail.notes.iter().find(|n| n.key.ends_with("social_wedding_off")).unwrap();
        assert_eq!(note.to_string(), "The wedding of C0 and C1 was broken off.");
    }
}

#[test]
fn a_wedding_spot_placed_after_the_first_survey_is_found() {
    let (mut camp, mut m) = town(1, MORNING);
    block(&mut m, SPOT, "minecraft:stone_bricks");
    camp.scan(&m);
    assert!(camp.rt.dull.contains("minecraft:stone_bricks") && camp.rt.wedding_spots.is_empty());
    let (table, fire) = ([12, 64, 4], [10, 64, 4]);
    block(&mut m, SPOT, WEDDING_SPOT);
    block(&mut m, table, "foundry_settlements:dining_table");
    block(&mut m, fire, "minecraft:campfire");
    for _ in 0..2 {
        camp.scan(&m);
        assert_eq!(camp.rt.wedding_spots, [SPOT]);
        assert!(camp.rt.party_spots.contains(&table) && camp.rt.party_spots.contains(&fire));
    }
}

#[test]
fn a_couple_that_breaks_up_does_not_marry() {
    let (mut camp, mut m) = town(3, MORNING);
    block(&mut m, SPOT, WEDDING_SPOT);
    let (a, b) = betroth(&mut camp, NOW - WEDDING_AFTER);
    assert!(run(&mut camp, &mut m, 1_000, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    score(&mut camp, a, b, -20, 10);
    kinship::daily_pass(&mut camp, m.time, 1);
    assert!(run(&mut camp, &mut m, 400, |c, _| c.social.gathering.is_none()));
    assert_eq!((told(&camp, "social_married"), told(&camp, "social_broke_up")), (0, 1));
}

#[test]
fn a_partner_asleep_by_day_gets_up_for_the_wedding() {
    let (mut camp, mut m) = town(2, MORNING);
    block(&mut m, SPOT, WEDDING_SPOT);
    let (a, _) = betroth(&mut camp, NOW - WEDDING_AFTER);
    camp.scan(&m);
    camp.colonists[0].asleep = true;
    m.asleep.insert(a, [3, 64, 3]);
    camp.social_events_pass(&mut m, NOW);
    assert!(camp.social.gathering.is_some() && !camp.colonists[0].asleep && !m.asleep.contains_key(&a));
    assert_eq!(attending(&camp), 2);
}

// ---- parties

#[test]
fn three_free_people_party_at_the_table_and_grow_closer() {
    let (mut camp, mut m) = town(4, AFTERNOON);
    assert!(hour_of(AFTERNOON) >= 12);
    let table = [12, 64, 6];
    block(&mut m, table, crate::core::furniture::DINING_TABLE);
    camp.social.next_party = NOW;
    let all = ids(&camp);
    assert!(run(&mut camp, &mut m, 1_500, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    assert_eq!(camp.social.gathering.as_ref().unwrap().at, table);
    assert!(run(&mut camp, &mut m, PARTY_LASTS + 500, |c, _| c.social.gathering.is_none()));
    assert!(all.iter().all(|&id| feels(&camp, id, "party_guest")));
    assert!(camp.colonists[0].bonds.causes.values().flatten().any(|c| c.kind == CauseKind::Gathering));
    let gap = camp.social.next_party - m.time;
    assert!((PARTY_GAP.min..=PARTY_GAP.max).contains(&gap), "{gap}");
}

#[test]
fn a_guest_kept_to_an_area_stands_on_its_side_of_the_party() {
    let (mut camp, mut m) = town(4, AFTERNOON);
    block(&mut m, [12, 64, 6], crate::core::furniture::DINING_TABLE);
    let area = camp.area_add(Some("East")).unwrap();
    camp.area_paint(crate::core::areas::Target::Area(area), [14, 60, 0], [20, 70, 12], false).unwrap();
    let id = camp.colonists[0].id;
    camp.area_assign(id, Some(area)).unwrap();
    camp.social.next_party = NOW;
    let stands_east = |c: &Camp| matches!(c.colonists[0].task.as_ref().map(|t| &t.kind), Some(camp::TaskKind::Recreate { activity: Activity::Gathering, spot, .. }) if spot[0] >= 14);
    assert!(run(&mut camp, &mut m, 1_500, |c, _| stands_east(c)));
    assert!(run(&mut camp, &mut m, PARTY_LASTS + 2_000, |c, _| c.social.gathering.is_none()));
    assert!(feels(&camp, id, "party_guest"));
}

#[test]
fn a_party_whose_guests_leave_early_still_counts_for_them() {
    let (mut camp, mut m) = town(3, AFTERNOON);
    camp.social.next_party = NOW;
    assert!(run(&mut camp, &mut m, 1_500, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    let id = camp.colonists[0].id;
    camp.colonists[0].order = Some(DirectOrder::MoveTo([2, 64, 2]));
    camp.abort(0);
    assert!(run(&mut camp, &mut m, PARTY_LASTS + 500, |c, _| c.social.gathering.is_none()));
    assert!(feels(&camp, id, "party_guest") && camp.social.next_party > m.time + DAY);
}

#[test]
fn a_party_needs_three_with_time_for_it() {
    let (mut camp, mut m) = town(3, AFTERNOON);
    camp.social.next_party = NOW;
    camp.colonists[2].day_plan.0.fill(HourKind::Work);
    assert!(!run(&mut camp, &mut m, 800, |c, _| c.social.gathering.is_some()), "one is on shift");
    assert_eq!(told(&camp, "social_party"), 0);
}

#[test]
fn a_called_party_is_refused_soon_after_the_last_and_in_danger() {
    let (mut camp, mut m) = town(3, MORNING);
    let refused = |r: Result<(), Line>| r.unwrap_err().key.rsplit('.').next().unwrap().to_owned();
    camp.social.next_party = NOW + PARTY_CALL + 27_001;
    let wait = camp.call_party(&mut m, NOW).unwrap_err();
    assert_eq!(wait.to_english(), "People want no party yet; ask again in about 28 hours.");
    camp.social.next_party = NOW + PARTY_CALL;
    camp.raids.active = Some(Default::default());
    assert_eq!(refused(camp.call_party(&mut m, NOW)), "party_danger");
    camp.raids.active = None;
    camp.call_party(&mut m, NOW).unwrap();
    assert_eq!(attending(&camp), 3);
    assert_eq!(refused(camp.call_party(&mut m, NOW)), "party_busy");
    let (mut camp, mut m) = town(2, MORNING);
    camp.social.next_party = NOW;
    assert_eq!(refused(camp.call_party(&mut m, NOW)), "party_few");
}

#[test]
fn an_old_settlement_waits_for_its_first_party() {
    let (mut camp, mut m) = town(3, AFTERNOON);
    camp.social.next_party = 0;
    camp.social_events_pass(&mut m, NOW);
    assert!(camp.social.gathering.is_none() && camp.social.next_party > NOW + DAY);
}

// ---- funerals

/// Colonist 0 was a friend of the dead, who now lies in a grave.
fn buried() -> (Camp, Mock, ColonistId, Pos) {
    let (mut camp, mut m) = town(3, MORNING);
    let grave = [6, 64, 3];
    block(&mut m, grave, GRAVE);
    let [a, _, dead] = ids(&camp)[..] else { panic!() };
    score(&mut camp, a, dead, 80, 80);
    camp.colonists.iter_mut().for_each(|c| {
        c.priorities.set(Work::Haul, 1);
    });
    camp.died(dead, "minecraft:zombie", [8, 64, 8], NOW).unwrap();
    camp.colonists[0].memory.recent.clear();
    assert!(run(&mut camp, &mut m, 3_000, |c, _| !c.burials.is_empty()));
    (camp, m, dead, grave)
}

fn grief(camp: &Camp, key: &str) -> i32 {
    camp.colonists[0].thoughts.list.iter().find(|t| t.key == key).unwrap().raw
}

#[test]
fn a_funeral_halves_the_grief_of_those_who_come() {
    let (mut camp, mut m, dead, grave) = buried();
    let a = camp.colonists[0].id;
    let before = (grief(&camp, "my_friend_died"), grief(&camp, "colonist_died"));
    assert!(before.0 <= -10, "{before:?}");
    assert!(run(&mut camp, &mut m, 1_500, |c, _| c.social.gathering.as_ref().is_some_and(|g| g.began)));
    assert_eq!(camp.social.gathering.as_ref().unwrap().at, grave);
    assert!(run(&mut camp, &mut m, FUNERAL_LASTS + 500, |c, _| c.social.gathering.is_none()));
    assert_eq!((grief(&camp, "my_friend_died"), grief(&camp, "colonist_died")), (before.0 / 2, before.1 / 2));
    assert!(feels(&camp, a, "farewell"));
    assert!(camp.social.funerals.is_empty());
    let _ = dead;
}

/// The grave is broken and one set at `to`, and a player sees to the body, which nobody buries again unasked.
fn bury_again(camp: &mut Camp, m: &mut Mock, from: Pos, to: Pos) {
    m.blocks.remove(&from);
    assert!(run(camp, m, 600, |c, _| c.burials.is_empty() && !c.corpses.is_empty()));
    camp.corpses[0].exhumed = false;
    block(m, to, GRAVE);
    assert!(run(camp, m, 4_000, |c, _| !c.burials.is_empty()));
}

#[test]
fn a_body_buried_again_gets_no_second_funeral() {
    let (mut camp, mut m, _, grave) = buried();
    assert!(run(&mut camp, &mut m, FUNERAL_LASTS + 2_000, |c, _| c.memorials[0].funeral));
    bury_again(&mut camp, &mut m, grave, grave);
    assert!(camp.social.funerals.is_empty() && camp.social.gathering.is_none());
}

#[test]
fn a_grave_moved_before_the_funeral_still_gets_one() {
    let (mut camp, mut m, dead, grave) = buried();
    camp.social.gathering = None;
    camp.social.next_ceremony = NOW + 90 * DAY;
    let moved = [9, 64, 3];
    bury_again(&mut camp, &mut m, grave, moved);
    assert!(!camp.memorials[0].funeral);
    let waiting: Vec<_> = camp.social.funerals.iter().map(|f| (f.person, f.grave)).collect();
    assert_eq!(waiting, [(dead.0, moved)]);
    camp.social.next_ceremony = 0;
    assert!(run(&mut camp, &mut m, FUNERAL_LASTS + 3_000, |c, _| c.memorials[0].funeral));
    assert!(camp.social.funerals.is_empty() && feels(&camp, camp.colonists[0].id, "farewell"));
}

#[test]
fn a_funeral_nobody_could_hold_lapses() {
    let (mut camp, mut m, ..) = buried();
    camp.social.gathering = None;
    camp.social.funerals = vec![Funeral { name: camp.burials[0].name.clone(), person: 3, grave: camp.burials[0].grave, lapses: m.time + 100 }];
    m.day_time = Some(18_000);
    camp.social_events_pass(&mut m, camp.social.funerals[0].lapses - 1);
    assert_eq!(camp.social.funerals.len(), 1);
    camp.social_events_pass(&mut m, camp.social.funerals[0].lapses);
    assert!(camp.social.funerals.is_empty());
}

// ---- couples

#[test]
fn partners_in_one_double_bed_have_a_tender_night_now_and_then() {
    let (mut camp, _) = town(2, 18_000);
    let (a, b) = betroth(&mut camp, NOW);
    let beds = [[3, 64, 3], [4, 64, 3]];
    camp.rt.bed_mates = vec![(beds[0], beds[1])];
    camp.social.couples[0].next_tender = NOW;
    for (c, bed) in camp.colonists.iter_mut().zip(beds) {
        c.bed = Some(bed);
    }
    camp.tender_nights(NOW, 0);
    assert!(!feels(&camp, a, "tender_night"), "awake");
    camp.colonists.iter_mut().for_each(|c| c.asleep = true);
    camp.colonists[1].bed = Some([20, 64, 20]);
    camp.tender_nights(NOW, 0);
    assert!(!feels(&camp, a, "tender_night"), "apart");
    camp.colonists[1].bed = Some(beds[1]);
    camp.tender_nights(NOW, 0);
    assert!(feels(&camp, a, "tender_night") && feels(&camp, b, "tender_night"));
    let next = camp.social.couples[0].next_tender;
    assert!((TENDER_GAP.min..=TENDER_GAP.max).contains(&(next - NOW)));
}

#[test]
fn a_night_slept_away_counts_for_a_couple() {
    let (mut camp, _) = town(2, 0);
    let (a, _) = betroth(&mut camp, NOW);
    camp.rt.bed_mates = vec![([3, 64, 3], [4, 64, 3])];
    camp.social.couples[0].next_tender = NOW + 8_000;
    for (c, x) in camp.colonists.iter_mut().zip([3, 4]) {
        (c.bed, c.asleep) = (Some([x, 64, 3]), true);
    }
    camp.skip_night(10_000, NOW, 0);
    assert!(feels(&camp, a, "tender_night"));
}

/// Colonist 0 no longer cares for its partner 1 and is close to 2.
fn drifting(partner_opinion: i32) -> (Camp, Vec<ColonistId>) {
    let (mut camp, _) = town(3, MORNING);
    let all = ids(&camp);
    betroth(&mut camp, NOW);
    camp.social.couples[0].married = true;
    camp.rt.rules.romance_enabled = true;
    camp.rt.rules.romance_percent = 0;
    score(&mut camp, all[0], all[1], 5, partner_opinion);
    score(&mut camp, all[0], all[2], 70, 70);
    (camp, all)
}

#[test]
fn an_affair_found_out_hurts_the_partner_and_ends_a_weak_marriage() {
    let (mut camp, all) = drifting(30);
    let day = (1..200).find(|d| {
        affairs(&mut camp, NOW + d * DAY, 7);
        told(&camp, "social_affair") > 0
    });
    assert!(day.is_some_and(|d| d > 1), "now and then, not at once: {day:?}");
    assert!(feels(&camp, all[1], "betrayed") && !feels(&camp, all[0], "betrayed"));
    kinship::daily_pass(&mut camp, NOW, 7);
    assert_eq!((kinship::lover_of(&camp.kin, all[0]), told(&camp, "social_divorced")), (None, 1));
    assert!(feels(&camp, all[1], "divorced") && camp.social.couples.is_empty());
}

#[test]
fn a_couple_that_still_cares_has_no_affair() {
    let (mut camp, all) = drifting(30);
    score(&mut camp, all[0], all[1], COOLED, 30);
    (1..400).for_each(|d| affairs(&mut camp, NOW + d * DAY, 7));
    assert_eq!(told(&camp, "social_affair"), 0);
}

// ---- fights

/// Two healthy rivals side by side.
fn rivals() -> (Camp, Mock, ColonistId, ColonistId) {
    let (mut camp, mut m) = town(2, MORNING);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    score(&mut camp, a, b, -80, -80);
    camp.social.next_brawl = 0;
    for id in [a, b] {
        m.health.insert(id, (20.0, 20.0));
    }
    (camp, m, a, b)
}

fn pacifist(camp: &mut Camp, i: usize) {
    camp.colonists[i].begin_with(Backstory { childhood: Some("foundry_settlements:farm_child".into()), adulthood: Some("foundry_settlements:pacifist_healer".into()) });
    assert!(camp.colonists[i].incapable_of_violence());
}

fn fights_within(camp: &mut Camp, m: &mut Mock, passes: u64) -> bool {
    (0..passes).any(|k| {
        camp.social_events_pass(m, NOW + k * 200);
        camp.social.brawl.is_some()
    })
}

#[test]
fn rivals_near_each_other_come_to_blows_sooner_or_later() {
    let (mut camp, mut m, a, b) = rivals();
    camp.social_events_pass(&mut m, NOW);
    assert!(camp.social.brawl.is_none(), "not on sight");
    assert!(fights_within(&mut camp, &mut m, 2_000));
    assert!(camp.brawls(a) && camp.brawls(b) && camp.off_board(0));
    assert_eq!(told(&camp, "social_brawl"), 1);

    let cases: [fn(&mut Camp, &mut Mock); 4] = [
        |c, _| {
            let (a, b) = (c.colonists[0].id, c.colonists[1].id);
            score(c, a, b, -39, -39);
        },
        |_, m| {
            m.pos.values_mut().next().unwrap()[0] += 30.0;
        },
        |c, _| c.colonists.iter_mut().for_each(|c| c.traits = vec![Trait::Kind]),
        |_, m| m.health.values_mut().for_each(|h| h.0 = 10.0),
    ];
    for (k, change) in cases.into_iter().enumerate() {
        let (mut camp, mut m, ..) = rivals();
        change(&mut camp, &mut m);
        assert!(!fights_within(&mut camp, &mut m, 2_000), "case {k}");
    }
}

#[test]
fn a_fight_ends_when_one_gives_up_and_kills_nobody() {
    let (mut camp, mut m, a, b) = rivals();
    m.health.insert(b, (17.0, 20.0));
    camp.brawl_now(a, b, &mut m, NOW).unwrap();
    assert!(run(&mut camp, &mut m, BRAWL_LASTS + 100, |c, _| c.social.brawl.is_none()));
    assert!(m.struck.iter().any(|s| s.0 == a) && m.struck.iter().any(|s| s.0 == b), "{:?}", m.struck);
    assert!(m.health.values().all(|h| h.0 > 10.0), "{:?}", m.health);
    assert!(feels(&camp, a, "won_brawl") && feels(&camp, b, "lost_brawl"));
    assert_eq!(told(&camp, "social_brawl_settled") + told(&camp, "social_brawl_over"), 1);
    let opinion = camp.colonists[0].bonds.colonist(b.0);
    assert!([-80 + AIR_CLEARED, -80 + BAD_BLOOD].contains(&opinion), "{opinion}");
    let blows = m.struck.len();
    run(&mut camp, &mut m, 200, |_, _| false);
    assert_eq!(m.struck.len(), blows);
    assert!(camp.social.next_brawl > m.time, "a day of peace at least");
}

#[test]
fn a_fight_both_ways_out_is_seen() {
    let ends: std::collections::BTreeSet<usize> = (0..12)
        .map(|k| {
            let (mut camp, mut m, a, b) = rivals();
            m.time = NOW + k * 777;
            let now = m.time;
            camp.brawl_now(a, b, &mut m, now).unwrap();
            assert!(run(&mut camp, &mut m, BRAWL_LASTS + 100, |c, _| c.social.brawl.is_none()));
            told(&camp, "social_brawl_settled")
        })
        .collect();
    assert_eq!(ends.len(), 2);
}

#[test]
fn one_incapable_of_violence_starts_no_fight_and_runs_from_one() {
    let (mut camp, mut m, a, b) = rivals();
    pacifist(&mut camp, 0);
    pacifist(&mut camp, 1);
    assert!(!fights_within(&mut camp, &mut m, 2_000));
    assert!(camp.brawl_now(a, b, &mut m, NOW).is_err());

    let (mut camp, mut m, a, b) = rivals();
    pacifist(&mut camp, 1);
    camp.brawl_now(a, b, &mut m, NOW).unwrap();
    assert!(camp.social.brawl.unwrap().flees);
    assert!(run(&mut camp, &mut m, BRAWL_LASTS + 100, |c, _| c.social.brawl.is_none()));
    assert!(m.struck.iter().all(|s| s.0 == a), "it never hits back");
    assert_eq!(told(&camp, "social_brawl_settled"), 0);
}

#[test]
fn drafting_a_fighter_or_a_raid_stops_the_fight() {
    for raid in [false, true] {
        let (mut camp, mut m, a, b) = rivals();
        camp.brawl_now(a, b, &mut m, NOW).unwrap();
        run(&mut camp, &mut m, 5, |_, _| false);
        if raid {
            camp.raids.active = Some(Default::default());
        } else {
            camp.colonists[1].drafted = true;
        }
        camp.brawl_watch(&mut m, NOW + 5);
        assert!(camp.social.brawl.is_none());
        assert!(!feels(&camp, a, "won_brawl") && told(&camp, "social_brawl_over") == 0, "nothing was decided");
    }
}

#[test]
fn fire_a_war_party_or_a_caravan_stops_the_fight() {
    let cases: [fn(&mut Camp, usize); 3] = [
        |c, i| c.colonists[i].burning = Some(crate::core::fire::Attached { size: 0.5, next: u64::MAX }),
        |c, i| {
            let party = vec![c.colonists[i].id];
            c.pvp.outgoing = Some(crate::core::pvp::PvpRaid { party, ..Default::default() });
        },
        |c, i| c.colonists[i].on_caravan = Some(1),
    ];
    for (k, change) in cases.into_iter().enumerate() {
        for fighter in [0, 1] {
            let (mut camp, mut m, a, b) = rivals();
            camp.brawl_now(a, b, &mut m, NOW).unwrap();
            change(&mut camp, fighter);
            camp.brawl_watch(&mut m, NOW + 1);
            assert!(camp.social.brawl.is_none(), "case {k}, fighter {fighter}");
            assert!(!feels(&camp, a, "won_brawl") && !feels(&camp, b, "won_brawl"));
        }
    }
}

#[test]
fn children_prisoners_the_burning_and_the_unloaded_do_not_fight() {
    let cases: [fn(&mut Camp, &mut Mock, usize); 4] = [
        |c, _, i| c.colonists[i].child_until = Some(NOW + 90 * DAY),
        |c, _, i| {
            let kind = crate::core::prison::Kind::Raider;
            c.colonists[i].prisoner = Some(crate::core::prison::capture(7, 1, kind, true, false, Some([0, 0, 0])).unwrap().prisoner);
        },
        |c, _, i| c.colonists[i].burning = Some(crate::core::fire::Attached { size: 0.5, next: u64::MAX }),
        |c, m, i| {
            m.pos.remove(&c.colonists[i].id);
        },
    ];
    for (k, change) in cases.into_iter().enumerate() {
        for fighter in [0, 1] {
            let (mut camp, mut m, a, b) = rivals();
            change(&mut camp, &mut m, fighter);
            assert!(camp.brawl_now(a, b, &mut m, NOW).is_err(), "case {k}, fighter {fighter}");
        }
    }
}

#[test]
fn a_fight_goes_on_after_a_reload() {
    let (mut camp, mut m, a, b) = rivals();
    camp.brawl_now(a, b, &mut m, NOW).unwrap();
    run(&mut camp, &mut m, 5, |_, _| false);
    let mut camp = reload(&camp, &m);
    assert!(camp.brawls(a) && camp.brawls(b));
    assert!(run(&mut camp, &mut m, BRAWL_LASTS + 100, |c, _| c.social.brawl.is_none()));
    assert_eq!(told(&camp, "social_brawl_settled") + told(&camp, "social_brawl_over"), 1);
}
