//! STORY1-2 (#881, #882): wealth, raid points, adaptation, the three storytellers' pace, the server's limits,
//! pausing, saves and the Events tab's rows.

use super::*;
use crate::core::camp::Workplace;
use crate::core::events::EventState;
use crate::core::permissions::Rank;
use crate::core::raids::{self, Active, Pending, Start};
use crate::core::rules::Rules;
use crate::core::screens::{Click, Live, Screen};
use crate::core::storyteller::*;
use crate::core::timing::{MC_DAY, WAKE_LEAD};
use crate::core::ui::{event_log, registry, threat};
use crate::core::wealth::{self, SettlementWealth};

const OWNER: u128 = 0xB0B;
const FRIEND: u128 = 0xF00;
const NOW: u64 = 1_000 * MC_DAY;

fn colony(people: u32) -> Camp {
    let mut camp = Camp::new(OWNER, "Told", [0, 64, 0]);
    for i in 0..people {
        camp.enlist(u128::from(i) + 1, &format!("C{i}"), 0);
    }
    camp.raids.beds = people;
    camp.workplaces = (0..people)
        .map(|i| {
            let origin = [i as i32 * 6, 64, 0];
            Workplace { id: i + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() }
        })
        .collect();
    camp.rt.last_tick = Some(NOW);
    camp.rt.last_wealth = Some(NOW);
    camp.rt.downed_seen = true;
    // Old enough for threats at full strength.
    camp.story.since = NOW - 40 * MC_DAY;
    camp.story.adapted_at = NOW;
    camp
}

fn world() -> Mock {
    let mut m = Mock { online: vec![OWNER], time: NOW, ..Mock::default() };
    m.raid.on = true;
    m
}

fn rich(total: f32) -> SettlementWealth {
    SettlementWealth { items: total, ..Default::default() }
}

/// The days on which major threats strike in `days` days; raids wait for nightfall.
fn strikes(teller: Storyteller, seed: u64, days: u64) -> Vec<(f64, f32)> {
    let mut camp = colony(5);
    camp.center[0] = seed as i32 * 97;
    camp.story = StoryState { teller: Some(teller), ..StoryState::default() };
    camp.rt.last_wealth = None;
    let mut m = world();
    let mut out = Vec::new();
    for t in (0..days * MC_DAY).step_by(1_000) {
        let now = NOW - NOW % MC_DAY + t;
        m.time = now;
        camp.story_tick(&m, now);
        let strength = camp.story.next.unwrap().strength;
        match camp.story.due(now) {
            Some(MajorKind::Raid) if t % MC_DAY == 13_000 => assert!(camp.raids.next.take().is_some(), "the raid was not booked"),
            Some(MajorKind::Event) => {}
            _ => continue,
        }
        camp.story_struck(now);
        out.push((t as f64 / MC_DAY as f64, strength));
    }
    out
}

fn gaps(s: &[(f64, f32)]) -> Vec<f64> {
    s.windows(2).map(|p| p[1].0 - p[0].0).collect()
}

#[test]
fn chronicler_brings_one_or_two_threats_in_every_six_days() {
    for seed in 0..20 {
        let s = strikes(Storyteller::Chronicler, seed, 100);
        assert!(gaps(&s).iter().all(|g| (3.0..=6.05).contains(g)), "{s:?}");
        for from in 7..94 {
            let n = s.iter().filter(|x| x.0 >= f64::from(from) && x.0 < f64::from(from) + 6.0).count();
            assert!(n <= 2, "seed {seed} day {from}: {n}");
        }
        assert!((16..=33).contains(&s.len()), "{}", s.len());
        assert!(s.iter().all(|x| x.1 == 1.0));
        assert!(s[0].0 >= 5.0, "a quiet start: {s:?}");
    }
}

#[test]
fn steward_leaves_eight_to_twelve_days_of_peace() {
    for seed in 0..20 {
        let s = strikes(Storyteller::Steward, seed, 100);
        assert!(s.len() >= 7 && gaps(&s).iter().all(|g| (8.0..=12.05).contains(g)), "{s:?}");
        assert!(s.iter().all(|x| x.1 == 1.0));
    }
}

#[test]
fn fortune_does_anything_but_never_three_in_a_row() {
    let (mut close, mut long, mut weak, mut strong) = (0, 0, 0, 0);
    for seed in 0..20 {
        let s = strikes(Storyteller::Fortune, seed, 100);
        let g = gaps(&s);
        assert!(g.iter().all(|g| (0.5..=9.05).contains(g)), "{g:?}");
        assert!(g.windows(2).all(|p| p[0] >= 1.5 || p[1] >= 3.0), "a breather after two close ones: {g:?}");
        assert!(s.iter().all(|x| (0.5..=1.5).contains(&x.1)));
        close += g.iter().filter(|g| **g < 1.5).count();
        long += g.iter().filter(|g| **g > 5.0).count();
        weak += s.iter().filter(|x| x.1 < 0.7).count();
        strong += s.iter().filter(|x| x.1 > 1.3).count();
    }
    assert!(close > 0 && long > 0 && weak > 0 && strong > 0, "{close} {long} {weak} {strong}");
}

#[test]
fn points_rise_with_wealth_and_people() {
    let mut camp = colony(5);
    let mut last = 0;
    for total in [0.0, 5_000.0, 50_000.0, 100_000.0, 400_000.0, 1_000_000.0] {
        camp.story.wealth = rich(total);
        let points = camp.raid_points(1.0, NOW);
        assert!(points >= last, "{total}: {points} after {last}");
        last = points;
    }
    assert_eq!(last, 4_200 + 5 * 200);
    camp.story.wealth = rich(1e12);
    assert_eq!(camp.raid_points(1.0, NOW), last, "flat past the last point");
    camp.story.wealth = rich(0.0);
    assert_eq!(camp.raid_points(1.0, NOW), 75);
    assert!(colony(20).raid_points(1.0, NOW) > colony(10).raid_points(1.0, NOW));
    assert_eq!(colony(2).raid_points(1.0, NOW), 0, "too small to be threatened");
    camp.colonists[0].hired = Some(Work::Guard);
    camp.colonists[1].child_until = Some(NOW + 1);
    assert_eq!(camp.fighters(), 4.5);
}

#[test]
fn a_young_settlement_meets_weaker_threats() {
    let mut camp = colony(10);
    let old = camp.raid_points(1.0, NOW);
    camp.story.since = NOW;
    let young = camp.raid_points(1.0, NOW);
    assert_eq!((young, old), (90, 150));
    assert!(camp.raid_points(1.0, NOW + 10 * MC_DAY) > young);
}

#[test]
fn the_server_bounds_difficulty_and_the_storytellers_whims() {
    let mut camp = colony(20);
    let base = camp.raid_points(1.0, NOW);
    camp.story.level = Some(ThreatLevel::Brutal);
    assert_eq!(camp.raid_points(1.0, NOW), base * 220 / 100);
    assert_eq!(camp.raid_points(1.5, NOW), base * 250 / 100, "330 % is over the server's 250 %");
    camp.rt.rules.threat_max_percent = 80;
    assert_eq!(camp.raid_points(1.0, NOW), base * 80 / 100);
    camp.story.level = Some(ThreatLevel::Calm);
    camp.rt.rules.threat_min_percent = 60;
    assert_eq!(camp.raid_points(1.0, NOW), base * 60 / 100);
    camp.rt.rules.threat_min_percent = 200;
    assert_eq!(camp.raid_points(1.0, NOW), base * 80 / 100, "the upper bound wins");
}

#[test]
fn a_loss_lowers_the_adaptation_at_once_and_calm_days_give_it_back() {
    let mut s = StoryState { adapted_at: NOW, since: NOW, ..StoryState::default() };
    s.lost(Loss::Gone, 10, NOW);
    assert!((s.adaptation - 0.8).abs() < 1e-5);
    s.adapt(NOW + MC_DAY);
    assert!((s.adaptation - 0.8).abs() < 1e-5, "a day of grief first");
    s.adapt(NOW + 3 * MC_DAY);
    assert!((s.adaptation - 0.9).abs() < 1e-4, "{}", s.adaptation);
    s.adapt(NOW + 10 * MC_DAY);
    assert!((s.adaptation - 1.1).abs() < 1e-4, "two days to 1, then five slower ones: {}", s.adaptation);
    s.adapt(NOW + 200 * MC_DAY);
    assert_eq!(s.adaptation, ADAPT_MAX);
    let mut small = StoryState::default();
    small.lost(Loss::Gone, 3, NOW);
    assert!(small.adaptation < 0.8, "a small settlement feels it more");
    for _ in 0..20 {
        small.lost(Loss::Downed, 3, NOW);
    }
    assert_eq!(small.adaptation, ADAPT_MIN);
}

#[test]
fn deaths_kidnappings_and_colonists_going_down_count_as_losses() {
    let mut camp = colony(10);
    let mut m = world();
    let points = camp.raid_points(1.0, NOW);
    camp.died(camp.colonists[0].id, "generic", [0, 64, 0], NOW);
    let after_death = camp.story.adaptation;
    assert!(after_death < 1.0 && camp.raid_points(1.0, NOW) < points);
    camp.colonist_taken(camp.colonists[0].id);
    let after_taken = camp.story.adaptation;
    assert!(after_taken < after_death);
    let spine = camp.colonists[0].body.parts.iter().position(|p| p.kind == crate::core::body::Kind::Spine).unwrap();
    camp.colonists[0].body.parts[spine].state = crate::core::body::State::Missing;
    camp.update_downed(0, &mut m, NOW);
    assert!(camp.colonist_downed(camp.colonists[0].id));
    let after_down = camp.story.adaptation;
    assert!(after_down < after_taken);
    // The first look after a load finds the same colonist down again.
    camp.rt.downed.clear();
    camp.rt.downed_seen = false;
    camp.update_downed(0, &mut m, NOW);
    assert_eq!(camp.story.adaptation, after_down);
}

#[test]
fn wealth_counts_goods_buildings_and_people() {
    let mut camp = colony(4);
    let mut m = world();
    let chest = [3, 64, 3];
    camp.rt.stockpiles = vec![chest];
    let goods = [("minecraft:iron_ingot", 10), (crate::core::silver::SILVER, 100), ("minecraft:cobblestone", 50_000), ("minecraft:dirt", 640)];
    m.containers.insert(chest, goods.into_iter().map(|(k, n)| (k.to_owned(), n)).collect());
    let w = wealth::count(&camp, &m);
    assert_eq!(w.items, 150.0 + 100.0 + 1_728.0, "one chest's worth of cobblestone, no price for dirt");
    assert_eq!(w.buildings, 4.0 * 400.0);
    assert_eq!(w.colonists_and_animals, 4_000.0);
    assert_eq!(w.total(), w.items + w.buildings + w.colonists_and_animals);
}

#[test]
fn wealth_is_counted_on_the_settlements_turn_and_kept_while_unloaded() {
    let mut camp = colony(4);
    let mut m = world();
    camp.rt.last_wealth = None;
    camp.rt.stagger = Some(7);
    camp.story_tick(&m, NOW);
    let first = camp.story.wealth;
    assert!(first.total() > 0.0);
    camp.workplaces[0].tier = 5;
    let turn = camp.rt.last_wealth.unwrap() + WEALTH_EVERY;
    camp.story_tick(&m, turn - 1);
    assert_eq!(camp.story.wealth, first, "not every tick");
    m.blocks.insert(camp.center, BlockView::Unloaded);
    camp.story_tick(&m, turn);
    assert_eq!(camp.story.wealth, first, "unloaded chests are no poverty");
    m.blocks.remove(&camp.center);
    camp.story_tick(&m, turn + WEALTH_EVERY);
    assert!(camp.story.wealth.buildings > first.buildings);
}

fn due(camp: &mut Camp, kind: MajorKind) {
    camp.story.next = Some(Major { at: NOW, kind, strength: 1.0 });
}

#[test]
fn a_due_raid_comes_at_nightfall_with_the_raiders_its_points_buy() {
    let mut camp = colony(8);
    let mut m = world();
    camp.story.wealth = rich(60_000.0);
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    assert_eq!(camp.raids.next, Some(Pending::default()), "booked, so the colony is warned");
    raids::tick(&mut camp, &mut m);
    assert!(camp.raids.active.is_none(), "not by day");
    let points = camp.planned_points(NOW);
    m.night = true;
    raids::tick(&mut camp, &mut m);
    let amount = camp.raids.active.as_ref().expect("a raid").amount;
    assert_eq!(amount, raids::amount_for_points(points, 0, 1.0));
    assert!(amount > 5 && amount < 24, "{amount}");
    assert_eq!((camp.story.last, camp.story.count), (Some(NOW), 1));
    assert!(camp.story.next.unwrap().at > NOW);
}

#[test]
fn a_poor_settlement_is_raided_by_few_and_a_tiny_one_by_nobody() {
    let m = world();
    let camp = colony(4);
    assert_eq!(raids::plan(&camp, &m, false, None, None, None).unwrap().0.amount, 1);
    let mut tiny = colony(2);
    assert_eq!(raids::plan(&tiny, &m, false, None, None, None).unwrap_err(), Start::TooSmall);
    due(&mut tiny, MajorKind::Raid);
    tiny.story_tick(&m, NOW);
    assert_eq!(tiny.raids.next, None);
    assert!(tiny.story.next.unwrap().at > NOW, "put off");
}

#[test]
fn wealth_past_the_raider_cap_makes_the_raiders_stronger() {
    let mut camp = colony(8);
    let m = world();
    camp.story.wealth = rich(1_000_000.0);
    let (a, adjust) = raids::plan(&camp, &m, false, None, None, None).unwrap();
    assert_eq!((a.amount, adjust), (24, 2.0));
}

#[test]
fn the_server_holds_raids_back_at_its_cap() {
    let mut camp = colony(8);
    let m = world();
    camp.rt.raids_elsewhere = Rules::default().cap_raids_server as u32;
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    assert_eq!(camp.raids.next, None);
    assert_eq!(camp.story.due(NOW), Some(MajorKind::Raid), "it waits for its turn");
    camp.rt.raids_elsewhere -= 1;
    camp.story_tick(&m, NOW + 1);
    assert!(camp.raids.next.is_some());
}

#[test]
fn a_kind_of_threat_that_is_switched_off_gives_way_to_the_other() {
    let m = world();
    let mut camp = colony(8);
    camp.raids.enabled = false;
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    assert_eq!(camp.story.due(NOW), Some(MajorKind::Event));
    camp.rt.rules.events_threat_big = false;
    camp.story_tick(&m, NOW);
    assert_eq!(camp.story.due(NOW), None, "neither: put off");
    camp.raids.enabled = true;
    due(&mut camp, MajorKind::Event);
    camp.story_tick(&m, NOW);
    assert_eq!(camp.story.due(NOW), Some(MajorKind::Raid));
}

#[test]
fn big_events_come_only_from_the_storyteller() {
    let mut camp = super::events_framework_tests::test_camp(8);
    camp.rt.downed_seen = true;
    camp.story.wealth = rich(60_000.0);
    let mut m = world();
    camp.trade.events.next_at = NOW;
    let big = |camp: &Camp| camp.trade.events.last_big_threat_at.is_some();
    for day in 0..60 {
        camp.trade.events.next_at = NOW + day * MC_DAY;
        camp.events_step(&mut m, NOW + day * MC_DAY);
    }
    assert!(!big(&camp), "the schedule leaves them alone");
    let now = NOW + 60 * MC_DAY;
    camp.story.next = Some(Major { at: now, kind: MajorKind::Event, strength: 1.0 });
    camp.events_step(&mut m, now);
    assert!(camp.story.next.unwrap().at > now, "it struck or was put off");
}

#[test]
fn a_big_event_that_cannot_come_is_put_off_and_never_turns_into_a_raid() {
    let mut m = world();
    // Early on a grieving settlement has too small a budget for any big event.
    let now = 5 * MC_DAY;
    let mut camp = super::events_framework_tests::test_camp(4);
    camp.story.adaptation = ADAPT_MIN;
    let mut resting = super::events_framework_tests::test_camp(8);
    resting.trade.events.last_big_threat_at = Some(now - 1);
    for camp in [&mut camp, &mut resting] {
        camp.story.since = 1;
        camp.story.next = Some(Major { at: now, kind: MajorKind::Event, strength: 1.0 });
        m.time = now;
        camp.events_step(&mut m, now);
        assert_eq!((camp.story.last, camp.story.count), (None, 1), "nothing struck");
        assert!(camp.story.next.unwrap().at >= now + 3 * MC_DAY);
        camp.story_tick(&m, now);
        assert_eq!(camp.raids.next, None);
    }
}

fn nightfall(camp: &mut Camp, m: &mut Mock) {
    for night in [false, true] {
        m.night = night;
        raids::tick(camp, m);
    }
}

#[test]
fn a_raid_with_nowhere_to_spawn_gives_way_and_later_threats_still_come() {
    let mut m = world();
    m.raid.on = false;
    let mut camp = colony(8);
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    assert!(camp.raids.next.is_some());
    nightfall(&mut camp, &mut m);
    assert_eq!((camp.raids.next.clone(), camp.story.due(NOW)), (None, Some(MajorKind::Event)));

    camp.rt.rules.events_threat_big = false;
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    nightfall(&mut camp, &mut m);
    assert_eq!((camp.raids.next.clone(), camp.story.due(NOW)), (None, None), "put off");
    assert!(camp.raids.active.is_none());

    m.raid.on = true;
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    nightfall(&mut camp, &mut m);
    assert!(camp.raids.active.is_some(), "the next one comes");
}

#[test]
fn a_raid_waits_while_everybody_is_away_from_the_settlement() {
    let mut m = world();
    let mut camp = colony(8);
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    let planned = camp.story.next;
    let ground = [camp.center].into_iter().chain(camp.workplaces.iter().map(|w| w.origin));
    m.blocks.extend(ground.map(|p| (p, BlockView::Unloaded)));
    for _ in 0..3 {
        nightfall(&mut camp, &mut m);
        assert!(camp.raids.active.is_none());
        assert_eq!((camp.raids.next.clone(), camp.story.next), (Some(Pending::default()), planned));
    }
    m.blocks.clear();
    nightfall(&mut camp, &mut m);
    assert!(camp.raids.active.is_some(), "it comes the first night somebody is home");
}

#[test]
fn a_stuck_omen_raid_does_not_hold_the_storyteller_up() {
    let mut m = world();
    m.raid.on = false;
    let mut camp = colony(8);
    let omen = Pending { forced: true, omen: true, day_at: None };
    camp.raids.next = Some(omen.clone());
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    nightfall(&mut camp, &mut m);
    assert_eq!((camp.raids.next.clone(), camp.story.due(NOW)), (Some(omen), Some(MajorKind::Event)));
}

#[test]
fn a_peaceful_world_puts_no_raid_in_the_way_of_events() {
    let mut m = world();
    m.peaceful = true;
    let mut camp = colony(8);
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    assert_eq!(camp.story.due(NOW), Some(MajorKind::Event));
}

#[test]
fn choosing_after_a_threat_was_put_off_brings_none_at_once() {
    let mut camp = colony(2);
    let m = world();
    camp.story.teller = Some(Storyteller::Chronicler);
    camp.story.since = NOW - 20 * MC_DAY;
    camp.story.planned_from = NOW - 18 * MC_DAY;
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    camp.enlist(90, "New", NOW);
    camp.enlist(91, "Newer", NOW);
    let day = NOW + MC_DAY;
    let mut offline = camp.clone();
    camp.choose_storyteller(Storyteller::Steward, day);
    assert!((NOW + 8 * MC_DAY..=NOW + 11 * MC_DAY).contains(&camp.story.next.unwrap().at));
    assert_eq!(camp.story.last, None);

    offline.set_running(false, day);
    offline.set_running(true, day + 30 * MC_DAY);
    offline.choose_storyteller(Storyteller::Steward, day + 30 * MC_DAY);
    assert_eq!(offline.story.next.unwrap().at, camp.story.next.unwrap().at + 30 * MC_DAY, "the count stands still too");
}

#[test]
fn a_raid_is_followed_by_a_breather_that_grows_with_the_losses() {
    use crate::core::raid_run::{self, Ending};
    for (lost, mercy, days) in [(0, false, 1.5), (2, false, 3.0), (9, true, 5.0)] {
        let mut camp = colony(8);
        let mut m = world();
        camp.story.teller = Some(Storyteller::Fortune);
        assert_eq!(raids::start(&mut camp, &mut m, false, None, None), Start::Started);
        // Fortune's shortest gap runs out while the raiders are still here.
        camp.story.next = Some(Major { at: NOW + MC_DAY / 2, kind: MajorKind::Event, strength: 1.0 });
        let over = NOW + MC_DAY;
        m.time = over;
        camp.story_tick(&m, over);
        camp.events_step(&mut m, over);
        assert_eq!(camp.story.count, 1, "one threat at a time");
        let active = camp.raids.active.as_mut().unwrap();
        (active.lost, active.mercy) = (lost, mercy);
        raid_run::end(&mut camp, &mut m, if mercy { Ending::Mercy } else { Ending::Nightfall });
        let until = over + (days * MC_DAY as f64) as u64;
        assert_eq!(camp.story.next.unwrap().at, until, "{lost} lost");
        for teller in Storyteller::ALL.into_iter().chain([Storyteller::Fortune]) {
            camp.choose_storyteller(teller, over);
            assert!(camp.story.next.unwrap().at >= until, "{teller:?} keeps the breather");
        }
        camp.story.hasten(2 * MC_DAY, over, WAKE_LEAD);
        assert!(camp.story.next.unwrap().at >= until, "so do the scouts");
        camp.story_struck(over);
        assert!(camp.story.next.unwrap().at >= until, "and whatever is planned in it");
    }
}

#[test]
fn a_faction_demand_and_its_raid_are_one_threat() {
    use crate::core::faction_demand::{self, ANSWER_TICKS, Demand, Want};
    use crate::core::factions::FactionKind;
    let mut camp = colony(8);
    let mut m = world();
    camp.factions.ensure(42, 50);
    let faction = FactionKind::Barbarians.slot();
    camp.factions.set(faction, -100.0);
    camp.story_struck(NOW);
    let want = Want::Goods { item: "minecraft:bread".into(), count: 5 };
    camp.trade.events.demand = Some(Demand { serial: 7, faction, want, left: ANSWER_TICKS, seen: NOW, answer: Some(false), refused: false });
    let before = camp.story.clone();
    m.time = NOW + 20;
    faction_demand::step(&mut camp, &mut m, NOW + 20);
    assert!(camp.raids.active.is_some() && camp.trade.events.demand.is_none());
    assert_eq!(camp.story, before);
}

#[test]
fn a_bad_omen_raid_waits_for_the_servers_cap_and_an_operators_does_not() {
    use crate::core::mobs::illagers;
    let mut m = world();
    let mut camp = colony(8);
    camp.rt.mob_rules.illager_raids = true;
    camp.rt.raids_elsewhere = Rules::default().cap_raids_server as u32;
    let mut operators = camp.clone();
    assert!(illagers::omen(&mut camp, &[7], &[], NOW));
    nightfall(&mut camp, &mut m);
    assert!(camp.raids.active.is_none() && camp.raids.next.as_ref().is_some_and(|p| p.omen), "it waits");
    camp.rt.raids_elsewhere -= 1;
    nightfall(&mut camp, &mut m);
    assert!(camp.raids.active.is_some());

    assert!(raids::book(&mut operators, &m));
    assert!(illagers::omen(&mut operators, &[7], &[], NOW), "an omen leaves the operator's raid as it is");
    nightfall(&mut operators, &mut m);
    assert!(operators.raids.active.is_some());
}

#[test]
fn colonists_away_with_a_caravan_do_not_count_as_fighters() {
    use crate::core::caravan::{CaravanDraft, ExpeditionKind, Purpose};
    let mut camp = colony(8);
    let (fighters, points) = (camp.fighters(), camp.raid_points(1.0, NOW));
    let members = vec![camp.colonists[0].id, camp.colonists[1].id];
    let purpose = Purpose::Expedition { site: None, kind: ExpeditionKind::Scout };
    let id = camp.form_caravan(None, CaravanDraft { purpose, destination: [2000, 64, 0], members, ..Default::default() }, NOW).unwrap();
    assert_eq!(camp.fighters(), fighters, "still packing at home");
    camp.depart_caravan(id, None, NOW).unwrap();
    assert_eq!(camp.fighters(), fighters - 2.0);
    assert!(camp.raid_points(1.0, NOW) < points);
}

#[test]
fn nothing_draws_near_while_everybody_is_offline() {
    let mut camp = colony(8);
    camp.story.next = Some(Major { at: NOW + 500, kind: MajorKind::Raid, strength: 1.0 });
    camp.story.last = Some(NOW - MC_DAY);
    camp.story.adaptation = 0.6;
    let before = camp.story.clone();
    camp.set_running(false, NOW);
    for day in 1..=30 {
        camp.tick_paused(NOW + day * MC_DAY);
    }
    let back = NOW + 30 * MC_DAY;
    camp.set_running(true, back);
    assert_eq!(camp.story.next.unwrap().at, back + 500);
    assert_eq!(camp.story.last, Some(back - MC_DAY));
    assert_eq!(camp.raid_points(1.0, back), { let mut c = colony(8); c.story = before; c.raid_points(1.0, NOW) }, "no older either");
    camp.story.adapt(back);
    assert_eq!(camp.story.adaptation, 0.6, "offline days are not calm days");
    assert_eq!(camp.raids.next, None);
}

#[test]
fn a_slept_night_counts_but_leaves_time_to_wake() {
    let mut camp = colony(8);
    camp.story.next = Some(Major { at: NOW + 5_000, kind: MajorKind::Event, strength: 1.0 });
    camp.skip_night(11_000, NOW, 6 * MC_DAY);
    assert_eq!(camp.story.next.unwrap().at, NOW + WAKE_LEAD);
    camp.story.next = Some(Major { at: NOW + 50_000, kind: MajorKind::Event, strength: 1.0 });
    camp.skip_night(11_000, NOW, 6 * MC_DAY);
    assert_eq!(camp.story.next.unwrap().at, NOW + 39_000);
}

#[test]
fn choosing_back_and_forth_puts_no_threat_off() {
    let mut camp = colony(8);
    camp.choose_storyteller(Storyteller::Chronicler, NOW);
    camp.story_struck(NOW);
    let planned = camp.story.next;
    let later = NOW + 2 * MC_DAY;
    camp.choose_storyteller(Storyteller::Steward, later);
    assert!(camp.story.next.unwrap().at >= NOW + 8 * MC_DAY);
    camp.choose_storyteller(Storyteller::Chronicler, later);
    assert_eq!(camp.story.next, planned);
    let at = planned.unwrap().at;
    camp.choose_storyteller(Storyteller::Steward, at);
    assert_eq!(camp.story.next, planned, "already here");
}

#[test]
fn an_undecided_settlement_follows_the_servers_rules() {
    let mut camp = colony(8);
    assert_eq!((camp.storyteller(), camp.threat_level()), (Storyteller::Chronicler, ThreatLevel::Normal));
    camp.rt.rules.events_narrator = "chaotic".into();
    camp.rt.rules.events_difficulty = "hard".into();
    assert_eq!((camp.storyteller(), camp.threat_level()), (Storyteller::Fortune, ThreatLevel::Hard));
    let world = camp.event_settings();
    camp.story.teller = Some(Storyteller::Steward);
    camp.story.level = Some(ThreatLevel::Calm);
    let own = camp.event_settings();
    assert_ne!((own.narrator, own.difficulty), (world.narrator, world.difficulty));
    camp.rt.rules.storyteller = false;
    assert_eq!(camp.event_settings(), world);
}

#[test]
fn an_old_save_starts_a_fresh_story_and_a_new_one_keeps_its_own() {
    let mut save = serde_json::to_value(colony(8)).unwrap();
    assert!(save.as_object_mut().unwrap().remove("story").is_some());
    let mut old: Camp = serde_json::from_value(save).unwrap();
    assert_eq!(old.story, StoryState::default());
    let m = world();
    old.story_tick(&m, NOW);
    assert!(old.story.next.unwrap().at >= NOW + 5 * MC_DAY, "a loaded world gets its quiet days too");

    let mut camp = colony(8);
    camp.choose_storyteller(Storyteller::Fortune, NOW);
    camp.story.level = Some(ThreatLevel::Hard);
    camp.story_struck(NOW);
    camp.story_loss(Loss::Gone, NOW);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.story, camp.story);
    let partial: StoryState = serde_json::from_str(r#"{"teller":"steward"}"#).unwrap();
    assert_eq!(partial, StoryState { teller: Some(Storyteller::Steward), ..StoryState::default() });
    assert_eq!(serde_json::from_str::<EventState>(r#"{"next_at":0,"count":0,"last":{}}"#).unwrap(), EventState::default());

    let rules = Rules::decode(r#"{"research_speed": 250}"#);
    assert_eq!((rules.storyteller, rules.threat_min_percent, rules.threat_max_percent, rules.cap_raids_server), (true, 25, 250, 4));
}

fn events_screen() -> Screen {
    Screen::Tab { window: registry::Window::Colony, target: 0, tab_id: registry::id_of(&event_log::TAB) }
}

/// #883: the sum of no goods or rooms is a negative zero, which the tab showed as "-0".
#[test]
fn a_bare_settlement_has_no_negative_wealth_on_the_events_tab() {
    let mut camp = Camp::new(OWNER, "Bare", [0, 64, 0]);
    camp.story.wealth = wealth::count(&camp, &world());
    let (view, _) = crate::core::ui::build::view(&camp, events_screen(), OWNER, &Live::default(), 0).unwrap();
    let rows = format!("{:?}", view.body);
    assert!(rows.contains("wealth_items") && !rows.contains("\"-0\""), "{rows}");
}

#[test]
fn the_events_tab_shows_threats_and_only_managers_choose() {
    let mut camp = colony(8);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    // The tellers, then the difficulties: whether each can be pressed, and whether it is the one in force.
    let clicks = |camp: &Camp, viewer: u128| -> Vec<(bool, bool)> {
        let (view, targets) = crate::core::ui::build::view(camp, events_screen(), viewer, &Live::default(), 0).unwrap();
        let crate::core::ui::view::Body::Zones(page) = view.body else { panic!() };
        let own = |c: &Click| matches!(c, Click::Custom { code: threat::TELLER | threat::LEVEL, .. });
        crate::core::ui::paper::placed(&targets.rows)
            .filter(|(_, _, c)| own(c))
            .map(|(row, cell, _)| crate::core::ui::paper_tests::control_at(&page.rows, row, cell))
            .map(|shown| (shown.on, shown.marked))
            .collect()
    };
    let shown = clicks(&camp, OWNER);
    assert_eq!(shown.len(), Storyteller::ALL.len() + ThreatLevel::ALL.len());
    assert!(shown.iter().all(|(on, _)| *on), "{shown:?}");
    let marked = |part: &[(bool, bool)]| part.iter().filter(|(_, marked)| *marked).count();
    let (tellers, levels) = shown.split_at(Storyteller::ALL.len());
    assert_eq!((marked(tellers), marked(levels)), (1, 1), "one of each is in force");
    assert!(clicks(&camp, FRIEND).iter().all(|(on, _)| !on));
    let owner = registry::tab_id(event_log::TAB.id).unwrap();
    let press = |camp: &mut Camp, player, code, arg| {
        registry::press(camp, owner, &registry::Press { player, screen: events_screen(), code, arg, right: false });
    };
    press(&mut camp, FRIEND, threat::TELLER, Storyteller::Fortune as u32);
    press(&mut camp, FRIEND, threat::LEVEL, ThreatLevel::Calm as u32);
    assert_eq!((camp.story.teller, camp.story.level), (None, None));
    camp.permissions.set_rank(FRIEND, Rank::Officer);
    press(&mut camp, FRIEND, threat::TELLER, Storyteller::Fortune as u32);
    press(&mut camp, OWNER, threat::LEVEL, ThreatLevel::Calm as u32);
    press(&mut camp, OWNER, threat::TELLER, 99);
    press(&mut camp, OWNER, threat::LEVEL, 99);
    assert_eq!((camp.story.teller, camp.story.level), (Some(Storyteller::Fortune), Some(ThreatLevel::Calm)));
    camp.rt.rules.storyteller = false;
    assert!(clicks(&camp, OWNER).is_empty());
}

#[test]
fn with_the_rule_off_the_old_schedule_runs() {
    let mut camp = colony(8);
    camp.rt.rules.storyteller = false;
    let m = world();
    due(&mut camp, MajorKind::Raid);
    camp.story_tick(&m, NOW);
    assert_eq!(camp.raids.next, None);
    camp.raids.nights_since = 20;
    assert_eq!(raids::status(&camp, &m).chance, 1.0);
    camp.rt.rules.storyteller = true;
    assert_eq!(raids::status(&camp, &m).chance, 0.0);
    assert_eq!(camp.raids.active, None::<Active>);
}
