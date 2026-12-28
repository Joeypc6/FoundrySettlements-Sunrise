//! ENDGAME1-2 (#927, #928): the ark's parts and research, who commands it, the reactor's siege and pauses, the
//! launch, the Victory Chronicle and the dormant ark.

use super::*;
use crate::core::camp::Workplace;
use crate::core::caravan::{CaravanDraft, CaravanError, CaravanEventKind, CaravanId, CaravanState, Purpose, TravelMode, distance_2d};
use crate::core::caravan_travel;
use crate::core::chronicle::{Means, Victory};
use crate::core::endgame::{self, Ask, PLAQUE, Part, Startup, wave_gap, wave_strength};
use crate::core::permissions::{Action, Permissions, Rank};
use crate::core::raid_tactics::Tactic;
use crate::core::raids::{self, Size};
use crate::core::screens::{self, Click, Screen};
use crate::core::timing::{MC_DAY, MC_HOUR};
use crate::core::ui::{ark, registry};

const OWNER: u128 = 7;
const OFFICER: u128 = 0x0FF;
const NOW: u64 = 1_000 * MC_DAY;
const HELM: Pos = [6, 81, 0];
const REACTOR: Pos = [5, 81, 0];

fn lay(m: &mut Mock, part: Part, at: Pos) {
    block(m, at, part.block());
}

fn build_ark(m: &mut Mock) {
    (0..12).for_each(|x| lay(m, Part::Keel, [x, 80, 0]));
    (0..4).for_each(|x| lay(m, Part::Thruster, [x, 79, 0]));
    lay(m, Part::Reactor, REACTOR);
    lay(m, Part::Helm, HELM);
    lay(m, Part::Berth, [7, 81, 0]);
    lay(m, Part::Berth, [8, 81, 0]);
}

fn learn(camp: &mut Camp) {
    camp.research.done.extend(Part::ALL.map(|p| p.research().to_owned()));
}

/// Five colonists, an officer, every ark research and a finished ark.
fn yard() -> (Camp, Mock) {
    let mut m = Mock { online: vec![OWNER], time: NOW, sets_blocks: true, ..Mock::default() };
    m.raid.on = true;
    let mut camp = camp_with(5, &mut m);
    camp.colony_id = 1;
    camp.raids.beds = 5;
    camp.workplaces = (0..5)
        .map(|i| {
            let origin = [i as i32 * 6, 64, 0];
            Workplace { id: i + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() }
        })
        .collect();
    camp.story.since = NOW - 40 * MC_DAY;
    camp.story.adapted_at = NOW;
    camp.rt.last_tick = Some(NOW);
    camp.rt.stockpiles = vec![STOCK];
    camp.permissions.set_rank(OFFICER, Rank::Officer);
    learn(&mut camp);
    build_ark(&mut m);
    camp.endgame.helm = Some(HELM);
    (camp, m)
}

fn step(camp: &mut Camp, m: &mut Mock, now: u64) {
    m.time = now;
    camp.rt.last_tick = Some(now);
    endgame::tick(camp, m, now);
}

fn started() -> (Camp, Mock, Startup) {
    let (mut camp, mut m) = yard();
    endgame::act(&mut camp, &mut m, OWNER, Ask::Start, NOW).unwrap();
    let s = camp.endgame.startup.unwrap();
    (camp, m, s)
}

/// A yard whose reactor is stable at the returned tick, with no wave left to come.
fn stable() -> (Camp, Mock, u64) {
    let (mut camp, m, s) = started();
    camp.endgame.startup = Some(Startup { seen: s.ready, next_wave: s.ready, ..s });
    (camp, m, s.ready)
}

fn keys(camp: &Camp, m: &Mock) -> Vec<&'static str> {
    let s = endgame::survey(m, HELM).unwrap();
    endgame::problems(camp, &s).iter().map(|l| l.key.rsplit('.').next().unwrap()).collect()
}

fn told(camp: &Camp, key: &str) -> usize {
    camp.rt.jail.notes.iter().filter(|l| l.key.ends_with(key)).count()
}

#[test]
fn the_helm_names_every_missing_extra_and_misplaced_part() {
    let (camp, mut m) = yard();
    assert!(keys(&camp, &m).is_empty());

    for at in [REACTOR, [0, 80, 0], [0, 79, 0]] {
        let kept = m.blocks.insert(at, BlockView::Air).unwrap();
        assert!(keys(&camp, &m).contains(&"ark_missing"), "{at:?}");
        m.blocks.insert(at, kept);
    }
    for x in [7, 8] {
        m.blocks.remove(&[x, 81, 0]);
    }
    assert_eq!(keys(&camp, &m), ["ark_missing"], "no berth");
    build_ark(&mut m);

    lay(&mut m, Part::Reactor, [4, 81, 0]);
    assert_eq!(keys(&camp, &m), ["ark_extra"]);
    m.blocks.remove(&[4, 81, 0]);

    lay(&mut m, Part::Thruster, [20, 79, 5]);
    lay(&mut m, Part::Thruster, [12, 81, 0]);
    let s = endgame::survey(&m, HELM).unwrap();
    assert_eq!(s.of(Part::Thruster).len(), 4, "only parts joined face to face count");
}

#[test]
fn an_ark_stays_on_the_land_whole_and_within_its_size() {
    let (mut camp, mut m) = yard();
    camp.claim_radius = 0;
    (12..20).for_each(|x| lay(&mut m, Part::Keel, [x, 80, 0]));
    assert_eq!(keys(&camp, &m), ["ark_outside"]);
    camp.claim_radius = 4;
    assert!(keys(&camp, &m).is_empty());

    m.blocks.insert([9, 81, 0], BlockView::Unloaded);
    assert!(endgame::survey(&m, HELM).is_none(), "a half-loaded ark is no ark yet");
    assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Start, NOW).unwrap_err().key.ends_with("ark_unloaded"));
    m.blocks.remove(&[9, 81, 0]);

    for x in 0..24 {
        for z in 1..25 {
            lay(&mut m, Part::Keel, [x, 80, z]);
        }
    }
    let s = endgame::survey(&m, HELM).unwrap();
    assert!(s.too_big);
    assert_eq!(Part::ALL.iter().map(|p| s.of(*p).len()).sum::<usize>(), endgame::MAX_PARTS);
}

#[test]
fn every_part_waits_for_its_research() {
    for part in Part::ALL {
        let (mut camp, mut m) = yard();
        camp.research.done.retain(|id| id != part.research());
        assert_eq!(keys(&camp, &m), ["ark_unresearched"], "{part:?}");
        assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Start, NOW).is_err());
        assert!(camp.endgame.startup.is_none());
    }
    let tree = crate::core::research_tree::tree();
    for part in Part::ALL {
        assert!(tree.nodes.iter().any(|n| n.id == part.research()), "{part:?}");
    }
    let mut camp = Camp::new(OWNER, "Young", [0, 64, 0]);
    assert!(!endgame::discovered(&camp));
    camp.research.done.insert(Part::Keel.research().to_owned());
    assert!(endgame::discovered(&camp));
}

#[test]
fn only_the_owner_of_a_shared_settlement_commands_the_ark() {
    let (mut camp, mut m) = yard();
    let id = camp.colonists[0].id;
    for player in [OFFICER, 0xBAD] {
        for ask in [Ask::Start, Ask::Stop, Ask::Launch] {
            assert!(endgame::act(&mut camp, &mut m, player, ask, NOW).unwrap_err().key.ends_with("ark_owner_only"));
        }
        assert!(endgame::toggle_passenger(&mut camp, player, id).is_err());
    }
    assert!(camp.permissions.set(Rank::Officer, Action::StartReactor, true).is_err(), "it cannot be handed out");
    assert!(camp.permissions.set(Rank::Owner, Action::StartReactor, false).is_err(), "nor lost");

    let mut save = serde_json::to_value(&camp.permissions).unwrap();
    for slot in save["flags"].as_array_mut().unwrap() {
        *slot = (slot.as_u64().unwrap() | 1 << Action::StartReactor.id()).into();
    }
    let loaded: Permissions = serde_json::from_value(save).unwrap();
    assert!(loaded.can(OWNER, OWNER, Action::StartReactor));
    assert!(!loaded.can(OFFICER, OWNER, Action::StartReactor), "a save cannot hand it out either");

    assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Start, NOW).is_ok());
    assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Start, NOW).is_err(), "one startup at a time");
    assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Stop, NOW).is_ok());
    assert!(camp.endgame.startup.is_none());
}

#[test]
fn the_siege_lasts_five_to_six_days_and_its_waves_grow_and_close_up() {
    let (mut camp, mut m, s) = started();
    camp.rt.raid_settings.tactics = false;
    let length = s.ready - NOW;
    assert!((5 * MC_DAY..=6 * MC_DAY).contains(&length), "{length}");
    let mut waves = Vec::new();
    for now in (NOW + 20..=s.ready).step_by(20) {
        let before = camp.endgame.startup.unwrap().wave;
        step(&mut camp, &mut m, now);
        let run = camp.endgame.startup.unwrap();
        assert_eq!(run.ready, s.ready, "a watched, whole ark loses no time");
        if run.wave > before {
            assert!(camp.raids.active.is_some(), "the wave is a raid on this settlement");
            waves.push(now);
            camp.raids.active = None;
            m.raid.raiders.clear();
        }
    }
    step(&mut camp, &mut m, s.ready + 20);
    assert_eq!(waves[0], NOW + MC_DAY / 2);
    for (n, pair) in waves.windows(2).enumerate() {
        assert_eq!(pair[1] - pair[0], wave_gap(n as u32).next_multiple_of(20));
    }
    assert!((6..=9).contains(&waves.len()), "{waves:?}");
    assert!(waves.last().unwrap() + MC_DAY / 4 <= s.ready, "the last hours are calm");
    assert_eq!(told(&camp, "ark_wave"), waves.len());
    assert_eq!(told(&camp, "ark_stable"), 1);

    for n in 0..10 {
        assert!(wave_gap(n + 1) <= wave_gap(n) && wave_strength(n + 1) >= wave_strength(n));
    }
    camp.raids.active = None;
    camp.raids.spawn_adjust = 50.0;
    camp.rt.raid_settings.max_raiders = 500;
    camp.story.wealth.items = 300_000.0;
    for told in [true, false] {
        camp.rt.rules.storyteller = told;
        let size = |share| raids::plan_sized(&camp, &m, true, None, Size::Share(share), None).unwrap().0.amount;
        assert!(size(2.0) > size(0.8), "a later wave is bigger, storyteller {told}");
    }
}

#[test]
fn a_wave_waits_for_the_fight_before_it_and_holds_the_reactor() {
    let (mut camp, mut m, s) = started();
    step(&mut camp, &mut m, s.next_wave);
    let first = camp.endgame.startup.unwrap();
    assert_eq!(first.wave, 1);
    assert!(camp.raids.active.is_some());
    step(&mut camp, &mut m, first.next_wave - 20);
    step(&mut camp, &mut m, first.next_wave + 100);
    let held = camp.endgame.startup.unwrap();
    assert_eq!((held.wave, held.ready), (1, s.ready + 120), "the raid is still on");
    camp.raids.active = None;
    step(&mut camp, &mut m, held.next_wave);
    assert_eq!(camp.endgame.startup.unwrap().wave, 2);
}

#[test]
fn no_other_threat_keeps_the_waves_away_and_a_full_server_holds_the_reactor() {
    let (mut camp, mut m, s) = started();
    camp.rt.rules.cap_threats = 0;
    camp.rt.raids_elsewhere = camp.rt.rules.cap_raids_server as _;
    step(&mut camp, &mut m, s.next_wave - 20);
    step(&mut camp, &mut m, s.next_wave + 100);
    let held = camp.endgame.startup.unwrap();
    assert_eq!((held.wave, held.ready), (0, s.ready + 120));
    camp.rt.raids_elsewhere = 0;
    step(&mut camp, &mut m, held.next_wave);
    assert_eq!(camp.endgame.startup.unwrap().wave, 1);
}

#[test]
fn a_wave_that_cannot_come_holds_the_reactor_until_it_does() {
    let (mut camp, mut m, s) = started();
    m.raid.on = false;
    for now in (NOW + 20..=s.ready + 2 * MC_DAY).step_by(20) {
        step(&mut camp, &mut m, now);
    }
    let held = camp.endgame.startup.unwrap();
    assert_eq!((held.wave, held.ready - m.time), (0, s.ready - s.next_wave), "no free siege");
    assert_eq!((told(&camp, "ark_wave_held"), told(&camp, "ark_stable")), (1, 0));

    m.raid.on = true;
    let from = m.time;
    while camp.endgame.startup.unwrap().wave == 0 {
        let now = m.time + 20;
        assert!(now <= from + 200, "it is tried again soon");
        step(&mut camp, &mut m, now);
    }
    assert!(camp.raids.active.is_some());
}

/// A rich settlement whose reactor's first wave just came as `tactic`; the startup is the one before it.
fn first_wave(tactic: Tactic) -> (Camp, Mock, Startup) {
    for k in 0..400 {
        let (mut camp, mut m, s) = started();
        m.sky = true;
        camp.story.wealth.items = 300_000.0;
        step(&mut camp, &mut m, s.next_wave + k * 20);
        if camp.raids.active.as_ref().unwrap().tactic == tactic {
            let run = camp.endgame.startup.unwrap();
            assert_eq!((run.wave, run.ready, run.landing), (1, s.ready, tactic == Tactic::Skyfall));
            return (camp, m, s);
        }
    }
    panic!("no wave came as {tactic:?}");
}

#[test]
fn a_wave_from_the_sky_that_cannot_land_is_due_again() {
    let (mut camp, mut m, s) = first_wave(Tactic::Skyfall);
    let sent = m.time;
    m.raid.on = false;
    while camp.raids.active.is_some() {
        let now = m.time + 20;
        assert!(now < sent + 2_000, "it is called off");
        m.time = now;
        raids::tick(&mut camp, &mut m);
        step(&mut camp, &mut m, now);
    }
    let failed = m.time;
    let again = camp.endgame.startup.unwrap();
    assert_eq!((again.wave, again.landing, again.next_wave), (0, false, failed));
    assert_eq!(again.ready - failed, s.ready - sent, "the wait for them cost nothing");
    assert_eq!(told(&camp, "ark_wave_held"), 1);
    camp.rt.raid_settings.tactics = false;
    for now in (failed + 20..=failed + 2 * MC_DAY).step_by(20) {
        step(&mut camp, &mut m, now);
    }
    assert_eq!(camp.endgame.startup.unwrap().ready - m.time, s.ready - sent, "still held");
    m.raid.on = true;
    for now in (m.time + 20..=m.time + 200).step_by(20) {
        step(&mut camp, &mut m, now);
    }
    assert_eq!(camp.endgame.startup.unwrap().wave, 1);
}

#[test]
fn a_wave_from_the_sky_that_lands_counts() {
    let (mut camp, mut m, s) = first_wave(Tactic::Skyfall);
    let sent = m.time;
    while camp.endgame.startup.unwrap().landing {
        let now = m.time + 20;
        assert!(now < sent + 2_000, "they land");
        m.time = now;
        raids::tick(&mut camp, &mut m);
        step(&mut camp, &mut m, now);
    }
    assert!(!m.raid.raiders.is_empty());
    let run = camp.endgame.startup.unwrap();
    assert_eq!(run.wave, 1);
    assert!(run.ready - s.ready < 1_000, "only the warning is added");
    assert_eq!(told(&camp, "ark_wave_held"), 0);
}

#[test]
fn a_called_off_raid_that_was_no_wave_leaves_the_startup_alone() {
    let (mut camp, _m, s) = started();
    endgame::landing_failed(&mut camp, NOW + 500);
    assert_eq!(camp.endgame.startup, Some(s));
}

#[test]
fn waves_come_in_every_way_a_raid_can() {
    for tactic in [Tactic::Assault, Tactic::Sappers, Tactic::Siege] {
        let (mut camp, mut m, s) = first_wave(tactic);
        let next = camp.endgame.startup.unwrap().next_wave;
        step(&mut camp, &mut m, next - 20);
        step(&mut camp, &mut m, next + 80);
        let held = camp.endgame.startup.unwrap();
        assert_eq!((held.wave, held.ready), (1, s.ready + 100), "{tactic:?}: the next waits for it");
    }
}

#[test]
fn forty_settlements_look_at_their_arks_on_different_ticks_after_a_load() {
    let mut turns = std::collections::BTreeSet::new();
    for id in 0..40 {
        let (mut camp, mut m) = yard();
        camp.rt.stagger = Some(id);
        let first = (NOW..NOW + 101).find(|&now| {
            step(&mut camp, &mut m, now);
            camp.endgame.founded != 0
        });
        turns.insert(first.expect("each has its turn"));
    }
    assert_eq!(turns.len(), 40);
}

#[test]
fn a_passenger_who_becomes_a_prisoner_does_not_keep_the_ark_down() {
    let (mut camp, mut m, now) = stable();
    let ids: Vec<ColonistId> = camp.colonists[..2].iter().map(|c| c.id).collect();
    for id in &ids {
        endgame::toggle_passenger(&mut camp, OWNER, *id).unwrap();
    }
    let cell = crate::core::prison::capture(7, 1, crate::core::prison::Kind::Raider, true, false, Some([0, 0, 0])).unwrap();
    camp.colonists[0].prisoner = Some(cell.prisoner);
    endgame::act(&mut camp, &mut m, OWNER, Ask::Launch, now).unwrap();
    assert_eq!(m.dismissed, [ids[1]]);
    assert!(camp.index(ids[0]).is_some());
}

#[test]
fn a_peaceful_server_has_a_startup_without_raids() {
    let (mut camp, mut m, s) = started();
    m.peaceful = true;
    for now in (NOW + 20..=s.ready + 20).step_by(20) {
        step(&mut camp, &mut m, now);
        assert!(camp.raids.active.is_none());
    }
    assert_eq!(told(&camp, "ark_wave"), 0);
    assert!(camp.endgame.startup.unwrap().stable(m.time));
}

#[test]
fn the_startup_stands_still_while_nobody_is_there() {
    let (mut camp, mut m, s) = started();
    step(&mut camp, &mut m, NOW + 100);
    m.online.clear();
    for now in (NOW + 120..=NOW + 100 + 10 * MC_DAY).step_by(20) {
        step(&mut camp, &mut m, now);
    }
    let away = camp.endgame.startup.unwrap();
    assert_eq!((away.ready, away.next_wave, away.wave), (s.ready + 10 * MC_DAY, s.next_wave + 10 * MC_DAY, 0));
    assert!(camp.raids.active.is_none());

    camp.set_running(false, m.time);
    let back = m.time + 3 * MC_DAY;
    camp.set_running(true, back);
    m.online.push(OWNER);
    step(&mut camp, &mut m, back);
    let resumed = camp.endgame.startup.unwrap();
    assert_eq!((resumed.ready, resumed.next_wave), (away.ready + 3 * MC_DAY, away.next_wave + 3 * MC_DAY), "a paused settlement's time is counted once");

    m.blocks.insert(REACTOR, BlockView::Unloaded);
    step(&mut camp, &mut m, back + 400);
    assert_eq!(camp.endgame.startup.unwrap().ready, resumed.ready + 400, "an unloaded reactor waits and is not lost");
}

#[test]
fn the_reactor_due_command_ends_a_running_startup_in_an_hour() {
    let (mut camp, mut m, s) = started();
    let now = s.seen + 40;
    assert!(endgame::nearly_ready(&mut camp, now));
    let ready = camp.endgame.startup.unwrap().ready;
    assert_eq!(ready, now + MC_HOUR);
    for t in now..=ready + 20 {
        step(&mut camp, &mut m, t);
    }
    assert_eq!(told(&camp, "message.foundry_settlements.ark_stable"), 1);
    assert!(!endgame::nearly_ready(&mut yard().0, now), "nothing runs");
}

#[test]
fn a_slept_night_does_not_shorten_the_siege() {
    let (mut camp, _m, s) = started();
    camp.endgame.founded = NOW - 3 * MC_DAY;
    camp.skip_night(8_000, NOW, NOW);
    assert_eq!(camp.endgame.startup, Some(s));
    assert_eq!(camp.endgame.founded, NOW - 3 * MC_DAY - 8_000);
}

#[test]
fn a_broken_ark_holds_the_reactor_and_a_lost_reactor_ends_the_startup() {
    let (mut camp, mut m, s) = started();
    step(&mut camp, &mut m, NOW + 20);
    m.blocks.insert([0, 79, 0], BlockView::Air);
    step(&mut camp, &mut m, NOW + 520);
    let held = camp.endgame.startup.unwrap();
    assert_eq!((held.ready, held.next_wave), (s.ready + 500, s.next_wave), "raiders do not wait for repairs");
    lay(&mut m, Part::Thruster, [0, 79, 0]);
    step(&mut camp, &mut m, NOW + 1_020);
    assert_eq!(camp.endgame.startup.unwrap().ready, held.ready);

    m.blocks.insert(REACTOR, BlockView::Air);
    step(&mut camp, &mut m, NOW + 1_040);
    assert!(camp.endgame.startup.is_none());
    assert_eq!(told(&camp, "ark_reactor_lost"), 1);
    lay(&mut m, Part::Reactor, REACTOR);
    step(&mut camp, &mut m, s.ready + 40);
    let refused = endgame::act(&mut camp, &mut m, OWNER, Ask::Launch, s.ready + 40).unwrap_err();
    assert!(refused.key.ends_with("ark_not_running"), "it must start anew: {}", refused.key);
}

#[test]
fn the_launch_takes_its_passengers_and_leaves_the_settlement_playing() {
    let (mut camp, mut m, now) = stable();
    camp.endgame.founded = now - 50 * MC_DAY;
    camp.endgame.peak_wealth = 90_000;
    let ids: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    let refused = |camp: &mut Camp, m: &mut Mock, at: u64| endgame::act(camp, m, OWNER, Ask::Launch, at).unwrap_err().key.rsplit('.').next().unwrap();
    assert_eq!(refused(&mut camp, &mut m, now - 1), "ark_not_ready");
    assert_eq!(refused(&mut camp, &mut m, now), "ark_nobody");
    for id in &ids[..3] {
        endgame::toggle_passenger(&mut camp, OWNER, *id).unwrap();
    }
    assert_eq!(refused(&mut camp, &mut m, now), "ark_full");
    endgame::toggle_passenger(&mut camp, OWNER, ids[2]).unwrap();
    let place = m.pos.remove(&ids[1]).unwrap();
    assert_eq!(refused(&mut camp, &mut m, now), "ark_absent");
    m.pos.insert(ids[1], place);
    assert_eq!((camp.colonists.len(), m.dismissed.len()), (5, 0), "a refused launch changes nothing");

    endgame::act(&mut camp, &mut m, OWNER, Ask::Launch, now).unwrap();
    assert_eq!(m.dismissed, ids[..2]);
    assert_eq!(camp.colonists.iter().map(|c| c.id).collect::<Vec<_>>(), ids[2..]);
    assert!(camp.memorials.is_empty(), "nobody died");
    assert_eq!(m.block_id(HELM).as_deref(), Some(PLAQUE));
    assert!((0..12).all(|x| m.block_id([x, 80, 0]).as_deref() != Some(Part::Keel.block())));
    assert!(camp.endgame.startup.is_none() && camp.endgame.passengers.is_empty() && camp.endgame.helm.is_none());
    let [v] = &camp.endgame.victories[..] else { panic!() };
    assert_eq!((v.means, v.days, v.launched.as_slice()), (Means::Ark, 50, ["C0".to_owned(), "C1".to_owned()].as_slice()));
    assert!(v.peak_wealth >= 90_000 && v.settlement == "Test");
    assert_eq!(camp.rt.endgame.news.len(), 1, "every player on the server hears of it");
    assert_eq!(m.persisted, 1, "the launch is saved at once");

    step(&mut camp, &mut m, now + 200);
    build_ark(&mut m);
    camp.endgame.helm = Some(HELM);
    assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Start, now + 400).is_ok(), "the settlement may build another");
}

#[test]
fn the_ark_flies_only_with_the_reactor_that_was_started() {
    let (mut camp, mut m, now) = stable();
    let id = camp.colonists[0].id;
    endgame::toggle_passenger(&mut camp, OWNER, id).unwrap();
    m.blocks.insert(REACTOR, BlockView::Air);
    lay(&mut m, Part::Reactor, [4, 81, 0]);
    assert!(endgame::act(&mut camp, &mut m, OWNER, Ask::Launch, now).unwrap_err().key.ends_with("ark_other_reactor"));
}

#[test]
fn a_plaque_that_cannot_stand_goes_to_the_stockpile() {
    let (mut camp, mut m, now) = stable();
    m.sets_blocks = false;
    let id = camp.colonists[0].id;
    endgame::toggle_passenger(&mut camp, OWNER, id).unwrap();
    endgame::act(&mut camp, &mut m, OWNER, Ask::Launch, now).unwrap();
    let kept = m.containers.remove(&STOCK).unwrap();
    step(&mut camp, &mut m, now + 200);
    assert_eq!(camp.endgame.plaques, 1, "it waits for the stockpile");
    m.containers.insert(STOCK, kept);
    step(&mut camp, &mut m, now + 400);
    assert_eq!(camp.endgame.plaques, 0);
    assert_eq!(m.containers[&STOCK].get(PLAQUE), Some(&1));
}

#[test]
fn the_chronicle_and_a_running_startup_survive_a_save_and_old_saves_load() {
    let (mut camp, mut m, now) = stable();
    let id = camp.colonists[0].id;
    endgame::toggle_passenger(&mut camp, OWNER, id).unwrap();
    endgame::act(&mut camp, &mut m, OWNER, Ask::Launch, now).unwrap();
    build_ark(&mut m);
    camp.endgame.helm = Some(HELM);
    endgame::act(&mut camp, &mut m, OWNER, Ask::Start, now + 20).unwrap();
    let mut save = serde_json::to_value(&camp).unwrap();
    let back: Camp = serde_json::from_value(save.clone()).unwrap();
    assert_eq!(back.endgame, camp.endgame);
    assert!(endgame::discovered(&back));
    let unnamed = Victory { leader: String::new(), ..back.endgame.victories[0].clone() };
    assert!(ark::lines(&unnamed)[0].to_english().contains(", led by -, left"), "an older save may not name its leader");
    let page = ark::lines(&back.endgame.victories[0]);
    assert!(page.iter().any(|l| l.key.ends_with("chronicle_launched")));

    assert!(save.as_object_mut().unwrap().remove("endgame").is_some());
    let old: Camp = serde_json::from_value(save).unwrap();
    assert_eq!(old.endgame, Default::default());
    assert_eq!(serde_json::from_str::<endgame::Endgame>(r#"{"startup":{"ready":5}}"#).unwrap().startup, Some(Startup { ready: 5, ..Startup::default() }));
}

fn boarding(camp: &Camp) -> CaravanDraft {
    CaravanDraft {
        purpose: Purpose::DormantArk,
        destination: camp.endgame.vessel.unwrap(),
        members: camp.colonists[..2].iter().map(|c| c.id).collect(),
        ..Default::default()
    }
}

#[test]
fn the_dormant_ark_lies_far_from_every_settlement_unless_the_server_forbids_it() {
    let (mut camp, mut m) = yard();
    camp.endgame.helm = None;
    step(&mut camp, &mut m, NOW);
    let first = camp.endgame.vessel.unwrap();
    let far = distance_2d(camp.center, first);
    assert!((3_990.0..6_010.0).contains(&far), "{far}");
    step(&mut camp, &mut m, NOW + 100);
    assert_eq!(camp.endgame.vessel, Some(first), "it stays where it is");

    camp.rt.caravan.claims = vec![([first[0] + 100, 64, first[2]], 4)];
    step(&mut camp, &mut m, NOW + 200);
    let next = camp.endgame.vessel.unwrap();
    assert!(distance_2d(camp.rt.caravan.claims[0].0, next) >= endgame::VESSEL_CLEAR);

    camp.rt.rules.dormant_ark = false;
    step(&mut camp, &mut m, NOW + 300);
    assert_eq!(camp.endgame.vessel, None);
    camp.rt.rules.dormant_ark = true;
    camp.research.done.clear();
    step(&mut camp, &mut m, NOW + 400);
    assert_eq!(camp.endgame.vessel, None, "unknown before the helm is");
}

#[test]
fn the_owners_caravan_wins_by_boarding_the_dormant_ark() {
    let (mut camp, mut m) = yard();
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    step(&mut camp, &mut m, NOW);
    let draft = boarding(&camp);
    assert_eq!(camp.dispatch_caravan_by(OFFICER, draft.clone(), NOW), Err(CaravanError::OwnerOnly));
    assert_eq!(camp.dispatch_caravan(draft.clone(), NOW), Err(CaravanError::OwnerOnly));
    let elsewhere = CaravanDraft { destination: [2_000, 64, 0], ..draft.clone() };
    assert_eq!(camp.dispatch_caravan_by(OWNER, elsewhere, NOW), Err(CaravanError::NoTarget));
    let id = camp.dispatch_caravan_by(OWNER, draft.clone(), NOW).unwrap();
    camp.depart_caravan(id, None, NOW).unwrap();
    travel(&mut camp, &mut m, id);
    let c = camp.caravan(id).unwrap();
    assert_eq!(c.state, CaravanState::Returned);
    assert!(c.log.iter().any(|e| e.kind == CaravanEventKind::Boarded));
    assert_eq!((told(&camp, "expedition_boarded"), told(&camp, "expedition_lost")), (1, 0));
    assert_eq!(camp.colonists.len(), 3);
    assert!(camp.memorials.is_empty());
    let [v] = &camp.endgame.victories[..] else { panic!() };
    assert_eq!((v.means, v.launched.len()), (Means::Dormant, 2));
    let now = NOW + 61 * MC_DAY;
    step(&mut camp, &mut m, now);
    assert!(draft.members.iter().all(|id| m.dismissed.contains(id)));
    assert!(m.stowed_entities.is_empty(), "their kept bodies are gone too");
    assert_eq!(m.persisted, 1, "the boarding is saved at once");
    assert_eq!(m.containers[&STOCK].get(PLAQUE), Some(&1));
}

/// Hours on the road until the party's trip is over.
fn travel(camp: &mut Camp, m: &mut Mock, id: CaravanId) {
    for hour in 0..=60 * 24 {
        let now = m.time.max(NOW) + if hour == 0 { 0 } else { 1_000 };
        m.time = now;
        caravan_travel::tick(camp, m, now);
        caravan_travel::lead(camp, m, now);
        if camp.caravan(id).unwrap().state == CaravanState::Returned {
            return;
        }
    }
    panic!("still away: {:?}", camp.caravan(id).unwrap().state);
}

#[test]
fn a_second_caravan_finds_no_dormant_ark_and_comes_home() {
    let (mut camp, mut m) = yard();
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    step(&mut camp, &mut m, NOW);
    let first = boarding(&camp);
    let second = CaravanDraft { members: camp.colonists[2..4].iter().map(|c| c.id).collect(), ..first.clone() };
    let ids: Vec<CaravanId> = [first, second].into_iter().map(|d| camp.dispatch_caravan_by(OWNER, d, NOW).unwrap()).collect();
    for id in &ids {
        camp.depart_caravan(*id, None, NOW).unwrap();
    }
    travel(&mut camp, &mut m, ids[0]);
    travel(&mut camp, &mut m, ids[1]);
    assert_eq!(camp.endgame.victories.len(), 1);
    assert_eq!((camp.endgame.plaques, camp.colonists.len()), (1, 3));
    let c = camp.caravan(ids[1]).unwrap();
    assert!(c.log.iter().any(|e| e.kind == CaravanEventKind::Visited) && !c.log.iter().any(|e| e.kind == CaravanEventKind::Boarded));
    assert_eq!(told(&camp, "expedition_returned"), 1);
}

#[test]
fn a_downed_member_left_far_behind_stays_a_colonist_and_is_brought_home() {
    let (mut camp, mut m) = yard();
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    step(&mut camp, &mut m, NOW);
    let draft = CaravanDraft { mode: TravelMode::PlayerLed { player_uuid: OWNER }, ..boarding(&camp) };
    let (well, downed) = (draft.members[0], draft.members[1]);
    let site = draft.destination.map(f64::from);
    let id = camp.dispatch_caravan_by(OWNER, draft, NOW).unwrap();
    camp.depart_caravan(id, None, NOW).unwrap();
    m.player = Some([0.0, 64.0, 0.0]);
    caravan_travel::lead(&mut camp, &mut m, NOW + 20);
    let lies = [300.0, 64.0, 0.0];
    m.pos.insert(downed, lies);
    caravan_travel::lead(&mut camp, &mut m, NOW + 40);
    camp.rt.downed.push(downed);
    m.pos.remove(&downed);
    m.pos.insert(well, site);
    m.player = Some(site);
    step(&mut camp, &mut m, NOW + 60);
    caravan_travel::lead(&mut camp, &mut m, NOW + 60);
    step(&mut camp, &mut m, NOW + 61);

    assert_eq!(camp.endgame.victories[0].launched, ["C0"]);
    assert!(camp.index(well).is_none() && camp.index(downed).is_some(), "only who was there has left");
    assert_eq!(m.dismissed, [well]);
    assert!(camp.caravan(id).unwrap().trip.stranded.iter().any(|s| s.colonist == Some(downed)), "somebody fetches them");
    assert!(m.held_chunks.contains(&crate::core::claims::chunk([300, 64, 0])));

    m.pos.insert(downed, lies);
    travel(&mut camp, &mut m, id);
    travel(&mut camp, &mut m, id);
    assert!(m.pos[&downed][0] < 100.0, "home again: {:?}", m.pos[&downed]);
    assert!(camp.colonists[camp.index(downed).unwrap()].on_caravan.is_none());
}

#[test]
fn the_ark_page_shows_once_known_and_its_buttons_reach_the_reactor() {
    let (mut camp, mut m) = yard();
    let screen = ark::screen().unwrap();
    let Screen::Tab { tab_id, .. } = screen else { panic!() };
    assert_eq!(tab_id, registry::id_of(&ark::TAB));
    step(&mut camp, &mut m, NOW);
    let press = |camp: &mut Camp, player, code, arg| {
        screens::apply_by(camp, player, screen, &Click::Custom { owner: tab_id, code, arg }, false, &|_, _, _| None);
    };
    press(&mut camp, OFFICER, 1, 0);
    step(&mut camp, &mut m, NOW + 20);
    assert!(camp.endgame.startup.is_none());
    assert!(camp.rt.asks.failed.iter().any(|(p, _)| *p == OFFICER));
    press(&mut camp, OWNER, 1, 0);
    step(&mut camp, &mut m, NOW + 40);
    assert!(camp.endgame.startup.is_some());
    let id = camp.colonists[0].id;
    press(&mut camp, OWNER, 4, id.0);
    assert_eq!(camp.endgame.passengers, [id]);
    press(&mut camp, OWNER, 4, id.0);
    assert!(camp.endgame.passengers.is_empty());
    press(&mut camp, OWNER, 2, 0);
    step(&mut camp, &mut m, NOW + 60);
    assert!(camp.endgame.startup.is_none());
}
