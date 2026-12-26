use super::*;
use crate::core::kidnap::CaptiveState;
use crate::core::pvp::{Ask, PvpPhase, PvpRaid, Refusal, STAY_TICKS, TICKS_PER_MINUTE, camp_tick, launch, tick};
use crate::core::rules::Rules;
use crate::core::screens::{self, Click, Screen};
use crate::core::silver::SILVER;
use crate::core::blueprint::Blueprint;
use crate::core::camp::Workplace;
use crate::core::prison::Order;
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

/// Lands the party of two, fills the defender's stockpile and lays one of its colonists down.
fn standoff() -> (Vec<Camp>, Mock, Vec<ColonistId>, ColonistId, u64) {
    let (mut camps, mut m) = world();
    let party = pick(&mut camps);
    let victim = camps[1].recruit(500, "Vera", 0).unwrap();
    m.pos.insert(victim, [640.0, 64.0, 0.0]);
    camps[1].rt.downed.push(victim);
    let store = [641, 64, 0];
    camps[1].rt.stockpiles = [store].into_iter().collect();
    m.containers.insert(store, Counts::from([("minecraft:iron_ingot".to_owned(), 200)]));
    send(&mut camps, 100).unwrap();
    let eta = raid(&camps).until;
    tick(&mut camps, &rules(), &everyone, eta);
    camps[0].pvp.outgoing.as_mut().unwrap().landed = true;
    (camps, m, party, victim, eta + STAY_TICKS)
}

/// The party has sacked the stores, so it takes plunder and captives with it.
fn sacked(camps: &mut [Camp]) {
    camps[0].pvp.outgoing.as_mut().unwrap().battle.won = true;
}

#[test]
fn a_withdrawing_party_brings_plunder_home_and_leaves_a_captive_record() {
    let (mut camps, mut m, _, victim, end) = standoff();
    sacked(&mut camps);
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    assert_eq!(camps[1].index(victim), None);
    assert_eq!(camps[1].kidnapped[0].state, CaptiveState::Captured { by: HOME });
    assert_eq!(camps[1].kidnapped[0].info.name, "Vera");
    tick(&mut camps, &rules(), &everyone, end + 20);
    assert_eq!(raid(&camps).loot["minecraft:iron_ingot"], 200);

    let json = serde_json::to_string(&camps[0]).unwrap();
    let restored: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.pvp, camps[0].pvp);

    camps[0].rt.stockpiles = vec![STOCK];
    m.time = raid(&camps).until;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(camps[0].pvp.outgoing, None);
    assert_eq!(m.containers[&STOCK]["minecraft:iron_ingot"], 200);
}

#[test]
fn downed_attackers_are_captured_by_the_defender_and_carry_nothing() {
    let (mut camps, mut m, party, _, end) = standoff();
    camps[0].rt.downed.extend(party.iter().copied());
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    for i in 0..2 {
        camp_tick(&mut camps[i], &mut m);
    }
    assert_eq!(camps[0].kidnapped.len(), 2);
    assert!(camps[0].kidnapped.iter().all(|r| r.state == CaptiveState::Captured { by: THERE }));
    assert!(camps[1].kidnapped.is_empty() && camps[1].rt.pvp.seized.is_empty());
}

#[test]
fn no_captives_when_the_server_forbids_kidnapping() {
    let (mut camps, mut m, _, victim, end) = standoff();
    let rules = Rules { pvp_allow_kidnap: false, ..rules() };
    sacked(&mut camps);
    tick(&mut camps, &rules, &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    assert!(camps[1].index(victim).is_some() && camps[1].kidnapped.is_empty());
}

#[test]
fn plunder_leaves_stacks_with_components_and_waits_for_home_storage() {
    let (mut camps, mut m, _, _, end) = standoff();
    let store = [641, 64, 0];
    m.containers.insert(store, Counts::from([("minecraft:iron_sword".to_owned(), 3)]));
    m.patterned_stored.insert((store, "minecraft:iron_sword".to_owned()), 2);
    sacked(&mut camps);
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    assert_eq!(m.containers[&store]["minecraft:iron_sword"], 2);
    tick(&mut camps, &rules(), &everyone, end + 20);

    camps[0].rt.stockpiles = Vec::new();
    m.time = raid(&camps).until;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(camps[0].pvp.outgoing, None);
    assert_eq!(camps[0].pvp.unstored["minecraft:iron_sword"], 1);

    camps[0].rt.stockpiles = vec![STOCK];
    camp_tick(&mut camps[0], &mut m);
    assert!(camps[0].pvp.unstored.is_empty());
    assert_eq!(m.containers[&STOCK]["minecraft:iron_sword"], 1);
}

#[test]
fn a_party_with_every_member_down_retreats_early() {
    let (mut camps, _, party, _, end) = standoff();
    camps[0].rt.downed.extend(party.iter().copied().take(1));
    tick(&mut camps, &rules(), &everyone, end - 100);
    assert_eq!(raid(&camps).phase, PvpPhase::Arrived);
    camps[0].rt.downed.extend(party.iter().copied().skip(1));
    tick(&mut camps, &rules(), &everyone, end - 80);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
}

#[test]
fn both_colonies_see_the_raid_on_the_map_until_the_retreat() {
    let (mut camps, _) = world();
    pick(&mut camps);
    send(&mut camps, 100).unwrap();
    tick(&mut camps, &rules(), &everyone, 101);
    for i in 0..2 {
        let marks = crate::core::markers::markers(&camps[i]);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].pos, raid(&camps).approach);
    }
    camps[0].rt.pvp.asks.push(Ask::Recall);
    tick(&mut camps, &rules(), &everyone, 120);
    assert!((0..2).all(|i| crate::core::markers::markers(&camps[i]).is_empty()));
}

/// Vera is held by the attacker, who has asked 12 silver; the defender has 20.
fn ransom_due() -> (Vec<Camp>, Mock, ColonistId, u64) {
    let (mut camps, mut m, _, victim, end) = standoff();
    sacked(&mut camps);
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    camps[0].rt.pvp.asks.push(Ask::Demand { captive: "vera".into(), silver: 12 });
    tick(&mut camps, &rules(), &everyone, end + 20);
    camps[1].rt.stockpiles = [[641, 64, 0]].into_iter().collect();
    m.containers.insert([641, 64, 0], Counts::from([(SILVER.to_owned(), 20)]));
    (camps, m, victim, end)
}

#[test]
fn a_ransom_in_silver_survives_a_reload_and_reaches_the_captor() {
    let (mut camps, mut m, victim, end) = ransom_due();
    assert_eq!(camps[1].kidnapped[0].demand.map(|d| d.amount), Some(12));
    crate::core::ransom::queue_pay(&mut camps[1], victim.0, THERE).unwrap();
    crate::core::ransom::queue_pay(&mut camps[1], victim.0, THERE).unwrap();
    crate::core::ransom::process_queue(&mut camps[1], &mut m, end);
    assert_eq!(m.containers[&[641, 64, 0]][SILVER], 8);
    assert!(matches!(camps[1].kidnapped[0].state, CaptiveState::Escaping { safe: true, .. }));
    let json = serde_json::to_string(&camps[1]).unwrap();
    let restored: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.pvp.ransom_due, camps[1].pvp.ransom_due);
    tick(&mut camps, &rules(), &everyone, end + 40);
    assert!(camps[1].pvp.ransom_due.is_empty());
    assert_eq!(camps[0].pvp.unstored[SILVER], 12);
}

#[test]
fn a_ransom_is_returned_when_the_captor_colony_is_gone() {
    let (mut camps, mut m, victim, end) = ransom_due();
    crate::core::ransom::queue_pay(&mut camps[1], victim.0, THERE).unwrap();
    crate::core::ransom::process_queue(&mut camps[1], &mut m, end);
    camps.remove(0);
    tick(&mut camps, &rules(), &everyone, end + 40);
    assert_eq!(camps[0].pvp.unstored[SILVER], 12);
}

#[test]
fn only_the_captor_can_price_a_captive_once_within_limits() {
    let (mut camps, _, _, end) = ransom_due();
    for (who, silver) in [(0, 30), (0, 0), (0, 6_401), (1, 5)] {
        camps[who].rt.pvp.asks.push(Ask::Demand { captive: "Vera".into(), silver });
    }
    tick(&mut camps, &rules(), &everyone, end + 40);
    assert_eq!(camps[1].kidnapped[0].demand.map(|d| d.amount), Some(12));
}

fn add_cells(camp: &mut Camp) {
    let json = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/prison1.json");
    let bp = Blueprint::from_import("warden_hut_1", "medievaloak", json).unwrap();
    let order = camp.add_order(bp, [20, 64, 20], 0, None).unwrap();
    camp.orders.iter_mut().find(|o| o.id == order).unwrap().done = true;
    let station = camp.orders[0].at([0, 0, 0]);
    camp.workplaces.push(Workplace { id: 50, work: Work::Warden, tier: 1, origin: [20, 64, 20], rot: 0, station, upgrading: None, style: None, building: String::new() });
}

/// Vera is captured; the party's captor has a prison and is back home.
fn brought_home() -> (Vec<Camp>, Mock, ColonistId, u64) {
    let (mut camps, mut m, _, victim, end) = standoff();
    add_cells(&mut camps[0]);
    m.jail_open = true;
    sacked(&mut camps);
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    tick(&mut camps, &rules(), &everyone, end + 20);
    m.time = raid(&camps).until;
    camp_tick(&mut camps[0], &mut m);
    let home = m.time;
    tick(&mut camps, &rules(), &everyone, home + 20);
    m.time = home + 20;
    camp_tick(&mut camps[0], &mut m);
    (camps, m, victim, home + 20)
}

fn stand_in(camps: &[Camp]) -> Option<ColonistId> {
    camps[0].pvp.held.first().and_then(|h| h.prisoner)
}

#[test]
fn a_captive_is_put_in_a_cell_only_once_the_party_is_home() {
    let (mut camps, mut m, _, victim, end) = standoff();
    add_cells(&mut camps[0]);
    m.jail_open = true;
    sacked(&mut camps);
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    tick(&mut camps, &rules(), &everyone, end + 20);
    camp_tick(&mut camps[0], &mut m);
    assert_eq!((camps[0].pvp.held.len(), stand_in(&camps)), (1, None));
    assert_eq!(camps[1].kidnapped[0].info.record_id, victim.0);

    let (camps, _, _, _) = brought_home();
    let id = stand_in(&camps).unwrap();
    let cell = camps[0].jail_cells()[0].cot;
    let i = camps[0].index(id).unwrap();
    assert_eq!(camps[0].colonists[i].name, "Vera");
    assert_eq!(camps[0].colonists[i].prisoner.as_ref().map(|p| p.cot), Some(cell));
    let restored: Camp = serde_json::from_str(&serde_json::to_string(&camps[0]).unwrap()).unwrap();
    assert_eq!(restored.pvp.held, camps[0].pvp.held);
}

#[test]
fn a_held_captive_takes_no_warden_orders_and_cannot_be_sold() {
    let (mut camps, mut m, _, now) = brought_home();
    let id = stand_in(&camps).unwrap();
    assert!(!camps[0].set_prisoner_order(id, Order::Execute));
    assert_eq!(camps[0].sell_prisoner(&mut m, id, now), None);
    assert!(camps[0].index(id).is_some());
}

#[test]
fn a_ransomed_captive_leaves_the_cell() {
    let (mut camps, mut m, victim, now) = brought_home();
    let id = stand_in(&camps).unwrap();
    camps[0].rt.pvp.asks.push(Ask::Demand { captive: "1".into(), silver: 12 });
    tick(&mut camps, &rules(), &everyone, now + 20);
    camps[1].rt.stockpiles = [[641, 64, 0]].into_iter().collect();
    m.containers.insert([641, 64, 0], Counts::from([(SILVER.to_owned(), 20)]));
    crate::core::ransom::queue_pay_by_name(&mut camps[1], &victim.0.to_string(), THERE).unwrap();
    crate::core::ransom::process_queue(&mut camps[1], &mut m, now + 20);
    tick(&mut camps, &rules(), &everyone, now + 40);
    camp_tick(&mut camps[0], &mut m);
    assert!(camps[0].index(id).is_none() && camps[0].pvp.held.is_empty());
    assert!(m.dismissed.contains(&id));
}

#[test]
fn a_captive_that_dies_in_the_cell_is_dead_at_home() {
    let (mut camps, _, _, now) = brought_home();
    let id = stand_in(&camps).unwrap();
    camps[0].died(id, "minecraft:generic", [0, 64, 0], now);
    tick(&mut camps, &rules(), &everyone, now + 20);
    assert!(matches!(camps[1].kidnapped[0].state, CaptiveState::Dead { .. }));
    assert!(camps[0].pvp.held.is_empty());
}

#[test]
fn captives_with_one_name_are_told_apart_by_number() {
    let (mut camps, _, _, end) = ransom_due();
    let mut twin = camps[1].kidnapped[0].clone();
    twin.info.record_id += 100;
    twin.demand = None;
    camps[1].kidnapped.push(twin);
    camps[1].kidnapped[0].demand = None;
    camps[0].rt.jail.notes.clear();
    camps[0].rt.pvp.asks.push(Ask::Demand { captive: "Vera".into(), silver: 30 });
    tick(&mut camps, &rules(), &everyone, end + 40);
    assert!(camps[1].kidnapped.iter().all(|r| r.demand.is_none()));
    let second = camps[0].pvp.held[1].number.to_string();
    camps[0].rt.pvp.asks.push(Ask::Demand { captive: second, silver: 30 });
    tick(&mut camps, &rules(), &everyone, end + 60);
    assert_eq!(camps[1].kidnapped[0].demand, None);
    assert_eq!(camps[1].kidnapped[1].demand.map(|d| d.amount), Some(30));
}

#[test]
fn an_emerald_era_demand_and_payment_load_as_silver() {
    let (mut camps, mut m, victim, end) = ransom_due();
    let mut camp = serde_json::to_value(&camps[1]).unwrap();
    camp["kidnapped"][0].as_object_mut().unwrap().remove("in_silver");
    let restored: Camp = serde_json::from_value(camp).unwrap();
    assert_eq!(restored.kidnapped[0].demand.map(|d| d.amount), Some(120));
    let again: Camp = serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
    assert_eq!(again.kidnapped[0].demand.map(|d| d.amount), Some(120));

    crate::core::ransom::queue_pay(&mut camps[1], victim.0, THERE).unwrap();
    crate::core::ransom::process_queue(&mut camps[1], &mut m, end);
    let mut pvp = serde_json::to_value(&camps[1].pvp).unwrap();
    let due = pvp["ransom_due"][0].as_object_mut().unwrap();
    due.remove("silver");
    due.insert("emeralds".into(), 12.into());
    let old: crate::core::pvp::ColonyPvpState = serde_json::from_value(pvp).unwrap();
    assert_eq!(old.ransom_due[0].silver, 120);
}

#[test]
fn a_held_captive_cannot_be_sold_to_a_slaver_through_the_trade_window() {
    use crate::core::prison::Kind as PrisonKind;
    use crate::core::traders::{Act, Caravan, Kind, SILVER};
    let (mut camps, _, _, now) = brought_home();
    let held = stand_in(&camps).unwrap();
    let cot = camps[0].jail_cells()[0].cot;
    let own = camps[0].add_prisoner(701, "Raider", PrisonKind::Raider, cot, now);
    camps[0].trade.caravan = Some(Caravan {
        kind: Kind::Slaver, sky: false,
        name: "Oswin".into(),
        uuid: 0x9999,
        arrived: 0,
        leaves: now + 100_000,
        purse: 10_000,
        offers: Vec::new(),
        captives: Vec::new(),
        spot: [0, 64, 0],
        edge: [40, 64, 0],
        departing: false,
        met: true,
        missing: 0,
        faction: 0,
        pack_animals: Vec::new(),
    });

    let (_, targets) = crate::core::ui::build::view(&camps[0], Screen::Trade, HOME, &screens::Live::default(), 0).unwrap();
    assert!(targets.rows.contains(&Click::Trade(Act::TogglePrisoner(own))));
    assert!(!targets.rows.contains(&Click::Trade(Act::TogglePrisoner(held))));

    camps[0].trade_act(&Act::TogglePrisoner(held), false, now);
    assert!(!camps[0].trade_act(&Act::Accept, false, now));
    camps[0].rt.trade.cart.sell_prisoners.push(held);
    assert!(!camps[0].trade_act(&Act::Accept, false, now));
    assert!(camps[0].index(held).is_some());
    assert_eq!(camps[0].rt.trade.stock.get(SILVER).copied().unwrap_or(0), 0);
}

#[test]
fn a_prison_break_is_not_announced_for_a_held_captive() {
    let (mut camps, mut m, _, now) = brought_home();
    m.pos.insert(stand_in(&camps).unwrap(), [0.0, 64.0, 0.0]);
    assert!(!camps[0].can_plot_break());
    camps[0].jail_save.plot = Some(now);
    camps[0].rt.jail.notes.clear();
    let cells = camps[0].jail_cells();
    camps[0].plot_step(&mut m, now, &cells);
    assert!(camps[0].rt.jail.notes.iter().all(|l| l.key != "message.foundry_settlements.prison_break"));
}

fn thought_until(camp: &Camp, id: ColonistId, key: &str) -> Option<u64> {
    camp.colonists[camp.index(id).unwrap()].thoughts.list.iter().find(|t| t.key == key).map(|t| t.until)
}

fn reload(camps: &[Camp]) -> Vec<Camp> {
    camps.iter().map(|c| serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap()).collect()
}

/// Both sides save and reload before the raid ends and again before the attacker hears the result.
fn raid_thoughts(beaten: bool) {
    let (mut camps, mut m, party, victim, end) = standoff();
    let witness = camps[1].recruit(501, "Odo", 0).unwrap();
    let mut camps = reload(&camps);
    camps[1].rt.stockpiles = [[641, 64, 0]].into_iter().collect();
    camps[1].rt.downed.push(victim);
    if beaten {
        camps[0].rt.downed.extend(party.iter().copied());
    } else {
        sacked(&mut camps);
    }
    let stay_home = camps[0].colonists[2].id;
    tick(&mut camps, &rules(), &everyone, end);
    m.time = end;
    camp_tick(&mut camps[1], &mut m);
    let (theirs, ours) = if beaten { ("held_off_raid", "raid_failed") } else { ("raiders_broke_us", "raid_paid_off") };
    let defender_until = thought_until(&camps[1], witness, theirs).expect("the defender's thought");

    let mut camps = reload(&camps);
    assert_eq!(thought_until(&camps[1], witness, theirs), Some(defender_until));
    tick(&mut camps, &rules(), &everyone, end + 20);
    let attacker_until = thought_until(&camps[0], stay_home, ours).expect("the attacker's thought");
    for other in ["held_off_raid", "raiders_broke_us", "raid_paid_off", "raid_failed"] {
        assert_eq!(thought_until(&camps[0], stay_home, other).is_some(), other == ours, "{other}");
        assert_eq!(thought_until(&camps[1], witness, other).is_some(), other == theirs, "{other}");
    }

    let mut camps = reload(&camps);
    tick(&mut camps, &rules(), &everyone, end + 40);
    camp_tick(&mut camps[1], &mut m);
    assert_eq!(thought_until(&camps[0], stay_home, ours), Some(attacker_until));
    assert_eq!(thought_until(&camps[1], witness, theirs), Some(defender_until));
}

#[test]
fn a_raid_that_takes_goods_gives_both_colonies_their_thought_once() {
    raid_thoughts(false);
}

#[test]
fn a_beaten_raid_gives_both_colonies_their_thought_once() {
    raid_thoughts(true);
}

#[test]
fn a_party_killed_to_the_last_still_ends_the_raid_for_both_colonies() {
    let (mut camps, mut m, party, _, end) = standoff();
    let witness = camps[1].recruit(501, "Odo", 0).unwrap();
    let stay_home = camps[0].colonists[2].id;
    camps[0].colonists.retain(|c| !party.contains(&c.id));
    let now = end - 100;
    m.time = now;
    camp_tick(&mut camps[0], &mut m);
    tick(&mut camps, &rules(), &everyone, now);
    camp_tick(&mut camps[1], &mut m);
    camp_tick(&mut camps[0], &mut m);
    tick(&mut camps, &rules(), &everyone, now + 20);
    assert!(thought_until(&camps[1], witness, "held_off_raid").is_some());
    assert!(thought_until(&camps[0], stay_home, "raid_failed").is_some());
    assert!(camps[0].pvp.outgoing.is_none());
}
