use super::*;
use crate::core::pvp::{Ask, PvpPhase, PvpRaid, Refusal, STAY_TICKS, TICKS_PER_MINUTE, camp_tick, launch, tick};
use crate::core::rules::Rules;
use crate::core::screens::{self, Click, Screen};
use crate::core::ui::pvp::PvpClick;

const HOME: u128 = 7;
const THERE: u128 = 8;
const AWAY: Pos = [640, 64, 0];

fn rules() -> Rules {
    Rules { pvp_raids_enabled: true, ..Rules::default() }
}

fn everyone(_: &[u128]) -> bool {
    true
}

fn world() -> (Vec<Camp>, Mock) {
    let mut m = Mock { time: 100, ..Mock::default() };
    let mut attacker = camp_with(3, &mut m);
    for c in attacker.colonists.iter_mut().take(2) {
        c.hired = Some(Work::Guard);
    }
    let mut defender = Camp::new(THERE, "Brook", AWAY);
    attacker.pvp.pvp_opt_in = true;
    defender.pvp.pvp_opt_in = true;
    (vec![attacker, defender], m)
}

fn pick(camps: &mut [Camp]) -> Vec<ColonistId> {
    let ids: Vec<ColonistId> = camps[0].colonists.iter().map(|c| c.id).take(2).collect();
    for &id in &ids {
        camps[0].pvp_toggle_member(id);
    }
    ids
}

fn send(camps: &mut [Camp], now: u64) -> Result<(), Refusal> {
    launch(camps, 0, 1, &rules(), &everyone, now)
}

fn raid(camps: &[Camp]) -> &PvpRaid {
    camps[0].pvp.outgoing.as_ref().unwrap()
}

#[test]
fn only_guards_and_drafted_colonists_can_be_picked() {
    let (mut camps, _) = world();
    let civilian = camps[0].colonists[2].id;
    camps[0].pvp_toggle_member(civilian);
    assert!(camps[0].rt.pvp.party.is_empty());
    camps[0].colonists[2].drafted = true;
    camps[0].pvp_toggle_member(civilian);
    assert_eq!(camps[0].rt.pvp.party, [civilian]);
    camps[0].pvp_toggle_member(civilian);
    assert!(camps[0].rt.pvp.party.is_empty());
}

#[test]
fn launch_checks_the_party_and_the_target() {
    let (mut camps, _) = world();
    assert_eq!(send(&mut camps, 100), Err(Refusal::EmptyParty));
    pick(&mut camps);
    let small = Rules { pvp_max_party_size: 1, ..rules() };
    assert_eq!(launch(&mut camps, 0, 1, &small, &everyone, 100), Err(Refusal::PartyTooLarge));
    camps[1].pvp.pvp_opt_in = false;
    assert_eq!(send(&mut camps, 100), Err(Refusal::DefenderOptedOut));
    camps[1].pvp.pvp_opt_in = true;
    assert_eq!(send(&mut camps, 100), Ok(()));
    assert_eq!(send(&mut camps, 100), Err(Refusal::AlreadyOut));
    assert_eq!(camps[0].pvp.last_launched_raid_at, Some(100));
    assert!(camps[0].colonist_away_on_pvp(0) && camps[0].colonist_away_on_pvp(1) && !camps[0].colonist_away_on_pvp(2));
    assert!(!camps[0].can_draft(0));
    assert!(camps[1].rt.pvp.horn);
    assert_eq!(camps[1].rt.jail.notes.len(), 1);
}

#[test]
fn the_party_marches_arrives_outside_the_claim_and_returns() {
    let (mut camps, mut m) = world();
    let party = pick(&mut camps);
    send(&mut camps, 100).unwrap();
    let eta = raid(&camps).until;
    assert_eq!(eta, 100 + raid(&camps).travel_ticks);
    tick(&mut camps, &rules(), &everyone, eta - 1);
    assert_eq!(raid(&camps).phase, PvpPhase::Marching);
    assert!(tick(&mut camps, &rules(), &everyone, eta));
    assert_eq!(raid(&camps).phase, PvpPhase::Arrived);
    assert_eq!(camps[1].pvp.last_raided_at, Some(eta));

    m.time = eta;
    camp_tick(&mut camps[0], &mut m);
    assert!(raid(&camps).landed);
    for id in &party {
        let at = m.pos[id];
        let cell = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        assert!(!crate::core::claims::Claim::of(&camps[1]).holds(cell), "{cell:?}");
    }

    let home_at = eta + STAY_TICKS;
    tick(&mut camps, &rules(), &everyone, home_at);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    m.time = raid(&camps).until;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(camps[0].pvp.outgoing, None);
    assert!(party.iter().all(|id| m.pos[id][0] < 32.0));
    assert!(!camps[0].colonist_away_on_pvp(0));
}

#[test]
fn a_recall_while_marching_takes_as_long_as_the_way_out() {
    let (mut camps, mut m) = world();
    pick(&mut camps);
    send(&mut camps, 100).unwrap();
    camps[0].rt.pvp.asks.push(Ask::Recall);
    tick(&mut camps, &rules(), &everyone, 160);
    assert_eq!((raid(&camps).phase, raid(&camps).until), (PvpPhase::Returning, 220));
    m.time = 220;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(camps[0].pvp.outgoing, None);
    assert!(m.placed.is_empty());
}

#[test]
fn a_vanished_target_or_disabled_server_turns_the_party_back() {
    for disabled in [false, true] {
        let (mut camps, _) = world();
        pick(&mut camps);
        send(&mut camps, 100).unwrap();
        let rules = Rules { pvp_raids_enabled: !disabled, ..rules() };
        if !disabled {
            camps.pop();
        }
        tick(&mut camps, &rules, &everyone, 101);
        assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    }
}

#[test]
fn a_raid_on_the_way_locks_the_opt_in_and_survives_a_save() {
    let (mut camps, _) = world();
    pick(&mut camps);
    send(&mut camps, 100).unwrap();
    let later = 100 + 20 * TICKS_PER_MINUTE;
    for i in 0..2 {
        camps[i].rt.jail.notes.clear();
        camps[i].rt.pvp.asks.push(Ask::OptIn(false));
    }
    let before_arrival = later.min(raid(&camps).until - 1);
    tick(&mut camps, &rules(), &everyone, before_arrival);
    assert!(camps[0].pvp.pvp_opt_in && camps[1].pvp.pvp_opt_in);
    let json = serde_json::to_string(&camps[0]).unwrap();
    let restored: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.pvp, camps[0].pvp);
}

#[test]
fn a_window_click_only_queues_and_the_tick_answers() {
    let (mut camps, _) = world();
    pick(&mut camps);
    let click = Click::Pvp(PvpClick::Launch { owner: THERE, name: "Brook".into() });
    screens::apply_by(&mut camps[0], HOME, Screen::Camp, &click, false, &|_, _, _| None);
    assert_eq!(camps[0].pvp.outgoing, None);
    assert!(tick(&mut camps, &rules(), &everyone, 100));
    assert_eq!(raid(&camps).target_name, "Brook");
    assert_eq!(camps[1].pvp.last_member_online_at, 100);
    assert_eq!(camps[0].rt.pvp.targets[0].refusal, Some(Refusal::DefenderAlreadyRaided));
}
