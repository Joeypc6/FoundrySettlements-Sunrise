//! #858: the Signal Console, Trade Beacons and Launch Tubes.

use super::*;
use crate::core::camp::Known;
use crate::core::caravan::{CaravanDraft, CaravanState, Purpose, TravelMode};
use crate::core::comms::*;
use crate::core::factions::Why;
use crate::core::orbital_trade::{self, BEACON_HEIGHT, BEACON_RADIUS, DROP_TICKS, in_reach};
use crate::core::permissions::{Action, Rank};
use crate::core::pod_launcher::{self, ANIMAL_MASS, CARGO_POD, COLONIST_MASS, Dest, FUEL, Flight, Launch, POD_MASS};
use crate::core::screens::{Click, may_click};
use crate::core::traders::DAY;
use crate::core::ui::comms::CommsClick;

const OWNER: u128 = 7;
const OTHER: u128 = 8;
const CONSOLE: Pos = [2, 64, 0];
const BEACON: Pos = [10, 65, 12];
const TUBE: Pos = [0, 64, 8];
const IRON: &str = "minecraft:iron_ingot";
const DIRT: &str = "minecraft:dirt";

fn goods(list: &[(&str, u32)]) -> Goods {
    list.iter().map(|&(item, n)| (item.to_owned(), n)).collect()
}

fn everyone(_: &[u128]) -> bool {
    true
}

/// A camp of two with 2000 silver, a powered console and a powered beacon near the stores.
fn camp() -> (Camp, M) {
    let mut m = M { time: 1_000, ..M::default() };
    let mut camp = camp_with(2, 2_000, &mut m);
    camp.colony_id = 1;
    camp.rt.stockpiles = vec![STOCK];
    camp.rt.last_tick = Some(m.time);
    camp.factions.ensure(7, 50);
    camp.rt.powered_telegraphs = vec![CONSOLE];
    camp.rt.powered_beacons = vec![BEACON];
    (camp, m)
}

fn two() -> (Vec<Camp>, M) {
    let (a, m) = camp();
    let mut b = Camp::new(OTHER, "Brook", [640, 64, 0]);
    b.colony_id = 2;
    b.rt.powered_telegraphs = vec![[640, 64, 2]];
    (vec![a, b], m)
}

fn friend(camp: &mut Camp) -> u8 {
    let id = camp.factions.list.iter().find(|f| f.kind == FactionKind::CivilSettlement && !f.locked()).unwrap().id;
    camp.factions.set(id, 100.0);
    assert_eq!(camp.factions.get(id).unwrap().status, Status::Ally);
    id
}

fn goodwill_of(camp: &Camp, id: u8) -> f32 {
    camp.factions.get(id).unwrap().goodwill
}

fn raid(camp: &mut Camp) {
    camp.raids.active = Some(crate::core::raids::Active::default());
}

fn notes(camp: &mut Camp) -> Vec<String> {
    std::mem::take(&mut camp.rt.jail.notes).into_iter().map(|l| l.to_string()).collect()
}

fn ask(camps: &mut [Camp], who: usize, ask: Ask, now: u64) {
    let owner = camps[who].owner;
    camps[who].rt.comms.hails.clear();
    camps[who].comms_ask(owner, ask).unwrap();
    tick(camps, &everyone, now);
}

fn accept(camps: &mut [Camp], who: usize, now: u64) {
    let p = camps[who].rt.comms.inbox[0].clone();
    ask(camps, who, Ask::Answer { from: p.from, id: p.id, accept: true }, now);
}

// ---------------------------------------------------------------- COMMS1

#[test]
fn comms_need_power_and_the_comms_right() {
    let (mut camp, _) = camp();
    let id = friend(&mut camp);
    camp.rt.powered_telegraphs.clear();
    let refused = camp.hail_caravan(OWNER, id, 1_000).unwrap_err();
    assert_eq!(refused.key, "message.foundry_settlements.telegraph_unpowered");
    assert!(camp.comms_ask(OWNER, Ask::Withdraw { id: 1 }).is_err());
    camp.rt.powered_telegraphs = vec![CONSOLE];
    assert_eq!(camp.hail_caravan(99, id, 1_000).unwrap_err().key, "message.foundry_settlements.no_use_comms");
    assert!(!may_click(&camp, 99, &Click::Comms(CommsClick::Caravan(id))));
    assert!(may_click(&camp, OWNER, &Click::Comms(CommsClick::Caravan(id))));
    assert!(camp.hail_caravan(OWNER, id, 1_000).is_ok());
}

#[test]
fn comms_hail_costs_goodwill_and_waits_for_the_cooldown() {
    let (mut camp, _) = camp();
    let id = friend(&mut camp);
    let before = goodwill_of(&camp, id);
    camp.hail_caravan(OWNER, id, 1_000).unwrap();
    assert_eq!(goodwill_of(&camp, id), before + Why::CallCaravan.fixed().unwrap());
    camp.trade.called = None;
    assert!(camp.hail_caravan(OWNER, id, 1_000 + DAY).is_err(), "one caravan in four days");
    assert_eq!(goodwill_of(&camp, id), before - 15.0, "a refusal costs nothing");
}

#[test]
fn comms_aid_comes_only_from_an_ally_in_a_raid_and_only_every_second_day() {
    let (mut camp, mut m) = camp();
    let id = friend(&mut camp);
    assert_eq!(camp.call_aid(OWNER, id, 1_000).unwrap_err().key, "message.foundry_settlements.aid_no_raid");
    raid(&mut camp);
    let before = goodwill_of(&camp, id);
    camp.call_aid(OWNER, id, 1_000).unwrap();
    assert_eq!(goodwill_of(&camp, id), before - 20.0);
    assert!(camp.call_aid(OWNER, id, 1_020).is_err(), "already on the way");
    let aid = camp.comms.aid.unwrap();
    assert!((1_000 + AID_TRAVEL..1_000 + 2 * AID_TRAVEL).contains(&aid.at) && (3..=6).contains(&aid.count));
    camp.comms_step(&mut m, aid.at);
    let fighters: Vec<u128> = camp.trade.guests.iter().filter(|g| g.role == Role::Fighter).map(|g| g.uuid).collect();
    assert_eq!(fighters.len() as u32, aid.count);
    let colour = camp.factions.get(id).unwrap().kind.colour();
    assert!(m.armed.len() == fighters.len() && fighters.iter().all(|f| m.armed[f] == colour), "each comes armed, in its faction's colour");
    camp.factions.set(id, 100.0);
    assert_eq!(camp.call_aid(OWNER, id, aid.at).unwrap_err().key, "message.foundry_settlements.aid_tired");
    assert!(camp.aid_refusal(id, 1_000 + AID_COOLDOWN).is_none());
    camp.factions.set(id, 0.0);
    assert_eq!(camp.aid_refusal(id, 1_000 + AID_COOLDOWN).unwrap().key, "message.foundry_settlements.aid_not_ally");
}

#[test]
fn comms_fighters_go_for_raiders_and_leave_when_the_raid_is_over() {
    let (mut camp, mut m) = camp();
    raid(&mut camp);
    camp.raids.active.as_mut().unwrap().points.push(crate::core::raids::Point { members: vec![serde_json::from_str(r#"{"uuid":55,"kind":"minecraft:pillager"}"#).unwrap()], ..Default::default() });
    m.foes.insert(55, [20.5, 64.0, 0.5]);
    assert!(!camp.fighter_step(&mut m, 1_001, [0.5, 64.0, 0.5]));
    assert_eq!(m.walk.get(&1_001), Some(&[20, 64, 0]));
    assert!(!camp.fighter_step(&mut m, 1_001, [19.5, 64.0, 0.5]));
    assert_eq!((m.hurt.len(), &m.swings[..]), (1, &[1_001][..]), "it hits what stands beside it, and its arm is seen to swing");
    camp.raids.active = None;
    assert!(camp.fighter_step(&mut m, 1_001, [19.5, 64.0, 0.5]));
}

#[test]
fn comms_alliance_takes_both_sides_and_the_right_rank() {
    let (mut camps, _) = two();
    tick(&mut camps, &everyone, 1_000);
    assert_eq!(camps[0].rt.comms.peers.len(), 1);
    camps[0].permissions.set_rank(50, Rank::Member);
    assert!(camps[0].comms_ask(50, Ask::Propose { to: 2, deal: Deal::Alliance }).is_err(), "a member may not make allies");
    ask(&mut camps, 0, Ask::Propose { to: 2, deal: Deal::Alliance }, 1_000);
    assert!(!allied(&camps[0], &camps[1]), "an offer alone changes nothing");
    accept(&mut camps, 1, 1_020);
    assert!(allied(&camps[0], &camps[1]) && camps[0].comms.proposals.is_empty());
    assert_eq!(camps[0].permissions.rank_of(OTHER, OWNER), Rank::Friend);
    ask(&mut camps, 1, Ask::BreakAlliance { with: 1 }, 1_040);
    assert!(!allied(&camps[0], &camps[1]));
}

#[test]
fn comms_nobody_answers_offline_or_without_power() {
    let (mut camps, _) = two();
    let offline = |players: &[u128]| !players.contains(&OTHER);
    camps[0].comms_ask(OWNER, Ask::Propose { to: 2, deal: Deal::Pact }).unwrap();
    tick(&mut camps, &offline, 1_000);
    assert!(camps[0].comms.proposals.is_empty() && !camps[0].rt.comms.peers[0].listening);
    camps[1].rt.powered_telegraphs.clear();
    ask(&mut camps, 0, Ask::Propose { to: 2, deal: Deal::Pact }, 1_020);
    assert!(camps[0].comms.proposals.is_empty());
}

#[test]
fn comms_pact_blocks_raids_and_ends_a_day_after_notice() {
    let (mut camps, _) = two();
    let rules = crate::core::rules::Rules { pvp_raids_enabled: true, ..Default::default() };
    for c in &mut camps {
        c.pvp.pvp_opt_in = true;
    }
    camps[0].colonists[0].hired = Some(Work::Guard);
    let guard = camps[0].colonists[0].id;
    camps[0].pvp_toggle_member(guard);
    assert_eq!(camps[0].rt.pvp.party, [guard]);
    ask(&mut camps, 0, Ask::Propose { to: 2, deal: Deal::Pact }, 1_000);
    accept(&mut camps, 1, 1_020);
    assert!(pact(&camps[0], &camps[1], 1_020) && pact(&camps[1], &camps[0], 1_020));
    let raid = crate::core::pvp::launch(&mut camps, 0, 1, &rules, &everyone, 1_020);
    assert_eq!(raid, Err(crate::core::pvp::Refusal::Pact));
    ask(&mut camps, 0, Ask::BreakPact { with: 2 }, 2_000);
    assert!(pact(&camps[1], &camps[0], 2_000 + PACT_NOTICE - 1), "notice runs for a day");
    tick(&mut camps, &everyone, 2_000 + PACT_NOTICE);
    assert!(!pact(&camps[0], &camps[1], 2_000 + PACT_NOTICE));
    assert!(camps.iter().all(|c| c.comms.pacts.is_empty()));
}

#[test]
fn comms_trade_swaps_held_goods_once_both_paid() {
    let (mut camps, mut m) = two();
    let store: Pos = [645, 64, 5];
    m.containers.insert(store, goods(&[(IRON, 30)]).into_iter().collect());
    camps[1].add_zone(ZoneKind::Stockpile, [644, 64, 4], [646, 64, 6]).unwrap();
    camps[1].rt.stockpiles = vec![store];
    let deal = Deal::Trade { give: goods(&[(SILVER, 100)]), want: goods(&[(IRON, 20)]) };
    ask(&mut camps, 0, Ask::Propose { to: 2, deal }, 1_000);
    assert!(camps[1].rt.comms.inbox.is_empty(), "nothing is offered before the goods are put aside");
    camps[0].comms_step(&mut m, 1_020);
    assert_eq!(silver(&m), 1_900);
    tick(&mut camps, &everyone, 1_040);
    accept(&mut camps, 1, 1_040);
    accept(&mut camps, 1, 1_060);
    camps[1].comms_step(&mut m, 1_080);
    assert_eq!(m.containers[&store].get(IRON), Some(&10), "paid once");
    tick(&mut camps, &everyone, 1_100);
    assert_eq!(camps[0].comms.deliveries[0].goods, goods(&[(IRON, 20)]));
    assert_eq!(camps[1].comms.deliveries[0].goods, goods(&[(SILVER, 100)]));
    assert!(camps[0].comms.proposals.is_empty() && camps[1].comms.payments.is_empty());
}

#[test]
fn comms_held_goods_come_back_when_an_offer_ends() {
    for how in 0..3 {
        let (mut camps, mut m) = two();
        let deal = Deal::Trade { give: goods(&[(SILVER, 100)]), want: Goods::new() };
        ask(&mut camps, 0, Ask::Propose { to: 2, deal }, 1_000);
        camps[0].comms_step(&mut m, 1_020);
        tick(&mut camps, &everyone, 1_040);
        let id = camps[0].comms.proposals[0].id;
        match how {
            0 => ask(&mut camps, 0, Ask::Withdraw { id }, 1_060),
            1 => ask(&mut camps, 1, Ask::Answer { from: 1, id, accept: false }, 1_060),
            _ => {
                tick(&mut camps, &everyone, 1_000 + PROPOSAL_TICKS);
            }
        }
        assert_eq!(camps[0].comms.deliveries.iter().map(|d| d.goods.clone()).collect::<Vec<_>>(), [goods(&[(SILVER, 100)])], "way {how}");
        assert!(camps[0].comms.proposals.is_empty());
    }
}

#[test]
fn comms_a_payment_for_a_withdrawn_offer_goes_back() {
    let (mut camps, _) = two();
    camps[1].comms.payments.push(Payment { to: 1, id: 9, goods: goods(&[(IRON, 5)]) });
    tick(&mut camps, &everyone, 1_000);
    assert_eq!(camps[1].comms.deliveries[0].goods, goods(&[(IRON, 5)]));
    assert!(camps[0].comms.deliveries.is_empty());
}

#[test]
fn comms_offer_the_stock_cannot_cover_is_dropped_and_takes_nothing() {
    let (mut camps, mut m) = two();
    let deal = Deal::Trade { give: goods(&[(SILVER, 100), (IRON, 1)]), want: Goods::new() };
    ask(&mut camps, 0, Ask::Propose { to: 2, deal }, 1_000);
    camps[0].comms_step(&mut m, 1_020);
    assert!(camps[0].comms.proposals.is_empty() && camps[0].comms.deliveries.is_empty());
    assert_eq!(silver(&m), 2_000);
}

#[test]
fn comms_trades_have_sizes() {
    let (mut camps, _) = two();
    let huge = Deal::Trade { give: goods(&[(DIRT, MAX_COUNT + 1)]), want: Goods::new() };
    ask(&mut camps, 0, Ask::Propose { to: 2, deal: huge }, 1_000);
    ask(&mut camps, 0, Ask::Propose { to: 2, deal: Deal::Trade { give: Goods::new(), want: Goods::new() } }, 1_000);
    assert!(camps[0].comms.proposals.is_empty());
    for _ in 0..MAX_PROPOSALS + 2 {
        ask(&mut camps, 0, Ask::Propose { to: 2, deal: Deal::Trade { give: goods(&[(DIRT, 1)]), want: Goods::new() } }, 1_000);
    }
    assert_eq!(camps[0].comms.proposals.len(), MAX_PROPOSALS);
}

#[test]
fn comms_survive_a_save_and_old_saves_load() {
    let (mut camp, _) = camp();
    let plain = serde_json::to_value(&camp).unwrap();
    assert!(plain.get("comms").is_none(), "nothing is written for a quiet console");
    let old: Camp = serde_json::from_value(plain).unwrap();
    assert!(old.comms.is_empty());
    camp.comms.proposals.push(Proposal { id: 3, to: 2, deal: Deal::Trade { give: goods(&[(DIRT, 2)]), want: Goods::new() }, expires: 9, held: true });
    camp.comms.pacts.push(Pact { with: 2, name: "Brook".into(), ends: None });
    camp.comms.flights.push(Flight { dest: Dest::Land([4, 5]), goods: goods(&[(DIRT, 1)]), lands: 77, held: true });
    camp.comms.aid_calls.insert(1, 5);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.comms, camp.comms);
    let early: Flight = serde_json::from_str(r#"{"dest":{"Colony":2},"goods":{},"lands":3}"#).unwrap();
    assert!(!early.held);
}

// ---------------------------------------------------------------- COMMS2

fn ship(camp: &mut Camp, now: u64) {
    assert!(camp.begin_airship(now, DAY, 3));
    let car = camp.trade.caravan.as_mut().unwrap();
    car.purse = 5_000;
    camp.rt.jail.notes.clear();
}

#[test]
fn comms_beacon_lists_only_stores_in_its_radius() {
    assert!(in_reach([0, 64, 0], [BEACON_RADIUS, 64 + BEACON_HEIGHT, 0]));
    assert!(!in_reach([0, 64, 0], [BEACON_RADIUS + 1, 64, 0]) && !in_reach([0, 64, 0], [BEACON_RADIUS, 64, 1]));
    assert!(!in_reach([0, 64, 0], [0, 65 + BEACON_HEIGHT, 0]));
    let (mut camp, mut m) = camp();
    let far: Pos = [-20, 64, 0];
    m.containers.insert(far, goods(&[(IRON, 64)]).into_iter().collect());
    camp.add_zone(ZoneKind::Stockpile, [-21, 64, -1], [-19, 64, 1]).unwrap();
    camp.rt.stockpiles = vec![STOCK, far];
    assert_eq!(camp.beacon_containers(&m), [STOCK]);
    ship(&mut camp, 1_000);
    camp.trade_tick(&mut m, 1_000);
    assert_eq!(camp.rt.trade.stock.get(IRON), None, "iron out of reach cannot be sold");
    camp.rt.powered_beacons.push([-20, 65, 2]);
    assert_eq!(camp.beacon_containers(&m).len(), 2);
    camp.rt.powered_beacons.clear();
    assert!(camp.beacon_containers(&m).is_empty(), "a beacon without power lists nothing");
}

#[test]
fn comms_beacon_respects_private_chests_and_foreign_land() {
    let (mut camp, mut m) = camp();
    m.storage.insert(STOCK);
    assert_eq!(camp.beacon_containers(&m), [STOCK]);
    camp.colony_chests.toggle_keep_out(STOCK);
    assert!(camp.beacon_containers(&m).is_empty());
    camp.colony_chests.toggle_keep_out(STOCK);
    m.foreign.insert(STOCK);
    assert!(camp.beacon_containers(&m).is_empty());
}

#[test]
fn comms_sky_purchase_takes_silver_and_brings_the_goods_by_pod() {
    let (mut camp, mut m) = camp();
    ship(&mut camp, 1_000);
    camp.trade_tick(&mut m, 1_000);
    let offer = camp.trade.caravan.as_ref().unwrap().offers[0].clone();
    let purse = camp.trade.caravan.as_ref().unwrap().purse;
    camp.trade_act(&Act::Buy(0), false, 1_000);
    assert_eq!(silver(&m), 2_000, "the deal waits for the next look at the stores");
    camp.trade_tick(&mut m, 1_100);
    let paid = 2_000 - silver(&m);
    assert!(paid > 0, "{:?}", notes(&mut camp));
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, purse + paid);
    let d = camp.comms.deliveries[0].clone();
    assert_eq!((d.at, d.goods), (1_100 + DROP_TICKS, goods(&[(&offer.item, offer.lot)])));
    assert_eq!(stock_of(&m, &offer.item), 0);
    camp.rt.comms.save = false;
    camp.comms_step(&mut m, 1_100 + DROP_TICKS);
    assert_eq!(m.pods.len(), 1);
    assert!(camp.comms.deliveries.is_empty());
    assert_eq!(stock_of(&m, &offer.item), offer.lot, "stored, not laid on the ground");
    assert!(camp.rt.comms.save && m.dropped.is_empty());
}

#[test]
fn comms_sky_deal_that_cannot_settle_changes_nothing() {
    let (mut camp, mut m) = camp();
    ship(&mut camp, 1_000);
    camp.trade_tick(&mut m, 1_000);
    let car = camp.trade.caravan.clone();
    let stock = m.containers.clone();
    let standing: Vec<f32> = camp.factions.list.iter().map(|f| f.goodwill).collect();
    m.reject_exchange = true;
    camp.trade_act(&Act::Buy(0), false, 1_000);
    camp.trade_tick(&mut m, 1_100);
    assert_eq!((&camp.trade.caravan, &m.containers), (&car, &stock));
    assert!(camp.comms.deliveries.is_empty());
    assert_eq!(camp.factions.list.iter().map(|f| f.goodwill).collect::<Vec<_>>(), standing);
}

#[test]
fn comms_sky_trade_needs_console_beacon_and_a_ship() {
    let (mut camp, _) = camp();
    assert!(camp.sky_refusal().is_none(), "nothing to refuse without a ship");
    ship(&mut camp, 1_000);
    assert!(camp.sky_refusal().is_none());
    camp.rt.powered_beacons.clear();
    assert_eq!(camp.sky_refusal().unwrap().key, "message.foundry_settlements.sky_no_beacon");
    camp.rt.powered_telegraphs.clear();
    assert_eq!(camp.sky_refusal().unwrap().key, "message.foundry_settlements.airship_no_radio");
    let car = camp.trade.caravan.as_mut().unwrap();
    car.kind = Tr::Slaver;
    assert!(!car.accepts_prisoners() && !car.accepts_animals(), "nobody can be handed to a ship");
}

#[test]
fn comms_ships_stay_one_to_two_days_and_all_four_kinds_come() {
    let mut kinds = Vec::new();
    for seed in 0..400u64 {
        assert!((DAY..=2 * DAY).contains(&orbital_trade::pass_ticks(seed)));
        let kind = orbital_trade::ship_kind(seed);
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    assert_eq!(kinds.len(), 4);
}

#[test]
fn comms_pods_land_under_the_open_sky_beside_an_unroofed_beacon() {
    let (mut camp, mut m) = camp();
    let near = |p: Pos, b: Pos| (p[0] - b[0]).abs().max((p[2] - b[2]).abs()) <= 8;
    let spot = orbital_trade::drop_spot(&camp, &m).unwrap();
    assert!(near(spot, BEACON));
    m.roofs.insert([BEACON[0], BEACON[2]]);
    let open: Pos = [-30, 65, 0];
    camp.rt.powered_beacons.push(open);
    let spot = orbital_trade::drop_spot(&camp, &m).unwrap();
    assert!(near(spot, open), "the roofed beacon comes second: {spot:?}");
    for d in [-1, 0, 1] {
        for e in [-1, 0, 1] {
            m.roofs.insert([open[0] + d, open[2] + e]);
        }
    }
    camp.rt.powered_beacons = vec![open];
    let spot = orbital_trade::drop_spot(&camp, &m).unwrap();
    assert!(m.open_sky(spot) && near(spot, open));
}

#[test]
fn comms_a_pod_with_nowhere_to_land_waits_and_keeps_its_goods() {
    let (mut camp, mut m) = camp();
    for x in -120..120 {
        for z in -120..120 {
            m.roofs.insert([x, z]);
        }
    }
    camp.comms.deliver(goods(&[(IRON, 3)]), 1_000);
    for now in [1_000, 1_400, 1_800] {
        camp.comms_step(&mut m, now);
    }
    assert_eq!(camp.comms.deliveries[0].goods, goods(&[(IRON, 3)]));
    assert_eq!(notes(&mut camp).len(), 1, "it says so once");
    m.roofs.clear();
    camp.comms_step(&mut m, 2_200);
    assert_eq!(m.pods.len(), 1);
    assert_eq!(stock_of(&m, IRON), 3);
}

#[test]
fn comms_a_delivery_with_no_room_waits_and_lands_once() {
    let (mut camp, mut m) = camp();
    m.full = true;
    camp.comms.deliver(goods(&[(IRON, 3)]), 1_000);
    for now in [1_000, 1_400, 1_800] {
        camp.comms_step(&mut m, now);
    }
    assert_eq!((m.pods.len(), notes(&mut camp).len()), (1, 2), "one landing, one word about the room");
    let mut camp: Camp = serde_json::from_str::<Camp>(&serde_json::to_string(&camp).unwrap()).map(|c| Camp { rt: camp.rt.clone(), ..c }).unwrap();
    assert_eq!(camp.comms.deliveries[0].goods, goods(&[(IRON, 3)]));
    m.full = false;
    camp.comms_step(&mut m, 2_200);
    assert_eq!((stock_of(&m, IRON), m.pods.len()), (3, 1));
    assert!(camp.comms.deliveries.is_empty());
}

#[test]
fn comms_every_change_of_the_world_asks_for_a_save() {
    let saved = |camp: &mut Camp| std::mem::take(&mut camp.rt.comms.save);
    let (mut camps, mut m) = two();
    camps[0].comms_step(&mut m, 1_000);
    assert!(!saved(&mut camps[0]), "an idle pass saves nothing");
    ask(&mut camps, 0, Ask::Propose { to: 2, deal: Deal::Trade { give: goods(&[(SILVER, 100)]), want: Goods::new() } }, 1_000);
    camps[0].comms_step(&mut m, 1_020);
    assert!(saved(&mut camps[0]), "goods of an offer put aside");
    camps[0].rt.comms.pay.push((2, 1, goods(&[(SILVER, 5)])));
    camps[0].comms_step(&mut m, 1_040);
    assert!(saved(&mut camps[0]), "goods paid");
    let (mut camp, mut m) = pad(1);
    camp.ask_launch(OWNER, Launch::Goods { dest: Dest::Land([500, 0]), goods: goods(&[(DIRT, 4)]) }).unwrap();
    camp.comms_step(&mut m, 1_000);
    assert!(saved(&mut camp), "a launch");
    let lands = camp.comms.flights[0].lands;
    camp.comms_step(&mut m, lands);
    assert!(saved(&mut camp), "a landing on open land");
    camp.comms.deliver(goods(&[(DIRT, 1)]), lands);
    camp.comms_step(&mut m, lands + 20);
    assert!(saved(&mut camp), "a delivery");
    ship(&mut camp, 9_000);
    camp.trade_tick(&mut m, 9_000);
    camp.trade_act(&Act::Buy(0), false, 9_000);
    camp.trade_tick(&mut m, 9_100);
    assert!(saved(&mut camp), "a deal with a ship");
}

#[test]
fn comms_stock_is_counted_only_for_an_open_tab_and_in_one_pass() {
    let (mut camp, mut m) = camp();
    let store = m.containers.get_mut(&STOCK).unwrap();
    for k in 0..30 {
        store.insert(format!("minecraft:thing_{k}"), 2);
    }
    m.reads.set(0);
    for now in [1_000, 1_020, 1_040] {
        camp.comms_step(&mut m, now);
    }
    assert_eq!((m.reads.get(), camp.rt.comms.stock.len()), (0, 0), "nobody looks");
    camp.rt.comms.watched = true;
    camp.comms_step(&mut m, 1_060);
    assert_eq!(camp.rt.comms.stock.len(), 31);
    assert!(camp.rt.comms.redraw && m.reads.get() <= 2, "{} reads", m.reads.get());
    m.reads.set(0);
    camp.comms_step(&mut m, 1_080);
    assert_eq!(m.reads.get(), 0, "the count is kept for a while");
    camp.rt.reserved.insert((STOCK, SILVER.to_owned()), 1_990);
    camp.comms_step(&mut m, 1_060 + STOCK_EVERY);
    assert_eq!(camp.rt.comms.stock[SILVER], 10, "what is reserved is not offered");
    camp.rt.comms.watched = false;
    camp.comms_step(&mut m, 1_400);
    assert!(camp.rt.comms.stock.is_empty());
}

// ---------------------------------------------------------------- COMMS3

/// `camp` with `tubes` Launch Tubes and enough pods and oil.
fn pad(tubes: i32) -> (Camp, M) {
    let (mut camp, mut m) = camp();
    camp.rt.comms.launch_tubes = (0..tubes).map(|k| [TUBE[0] + 2 * k, TUBE[1], TUBE[2]]).collect();
    let store = m.containers.get_mut(&STOCK).unwrap();
    add(store, CARGO_POD, 10);
    add(store, FUEL, 200);
    add(store, DIRT, 64);
    (camp, m)
}

#[test]
fn comms_the_block_scan_finds_launch_tubes_every_time() {
    let (mut camp, mut m) = camp();
    camp.scan(&m);
    assert!(camp.rt.comms.launch_tubes.is_empty());
    m.placed.insert(TUBE, pod_launcher::LAUNCH_TUBE);
    m.placed.insert([TUBE[0] + 1, TUBE[1], TUBE[2]], "minecraft:stone");
    for _ in 0..3 {
        camp.scan(&m);
        assert_eq!(camp.rt.comms.launch_tubes, [TUBE]);
    }
    assert!(camp.rt.dull.contains("minecraft:stone") && !camp.rt.dull.contains(pod_launcher::LAUNCH_TUBE));
}

#[test]
fn comms_pod_range_grows_with_fuel() {
    assert_eq!((pod_launcher::fuel_for(0.0), pod_launcher::fuel_for(100.0), pod_launcher::fuel_for(101.0)), (1, 1, 2));
    assert_eq!((pod_launcher::range_of(7, 4_000), pod_launcher::range_of(70, 4_000)), (700, 4_000));
    for d in [1.0f32, 99.0, 640.0, 3_999.0] {
        assert!(pod_launcher::range_of(pod_launcher::fuel_for(d), 10_000) as f32 >= d);
    }
    assert_eq!(pod_launcher::cost(POD_MASS * 2.0 + 1.0, 250.0), pod_launcher::Cost { pods: 3, fuel: 9 });
    let (mut camp, _) = pad(1);
    camp.rt.rules.pod_max_range = 500;
    assert!(camp.pod_cost(Dest::Land([500, 0]), &goods(&[(DIRT, 1)])).is_ok());
    assert_eq!(camp.pod_cost(Dest::Land([501, 0]), &goods(&[(DIRT, 1)])).unwrap_err().key, "message.foundry_settlements.pod_too_far");
}

#[test]
fn comms_pod_load_is_capped_by_the_tubes() {
    let (mut camp, _) = pad(1);
    let item = crate::core::caravan::item_weight(DIRT);
    let fits = (POD_MASS / item) as u32;
    assert!(camp.pod_cost(Dest::Land([500, 0]), &goods(&[(DIRT, fits.min(MAX_COUNT))])).is_ok());
    let heavy = goods(&[(DIRT, (POD_MASS / item) as u32 + 2)]);
    assert_eq!(camp.pod_cost(Dest::Land([500, 0]), &heavy).unwrap_err().key, "message.foundry_settlements.pod_too_heavy");
    camp.rt.comms.launch_tubes.push([9, 64, 9]);
    assert_eq!(camp.pod_cost(Dest::Land([500, 0]), &heavy).unwrap().pods, 2);
    camp.rt.comms.launch_tubes.clear();
    assert_eq!(camp.pod_cost(Dest::Land([500, 0]), &heavy).unwrap_err().key, "message.foundry_settlements.pod_no_tube");
}

#[test]
fn comms_pod_gift_is_worth_its_silver_and_raises_goodwill() {
    let load = goods(&[(SILVER, 300), (IRON, 10)]);
    assert_eq!(pod_launcher::gift_value(&load), 300 + 10 * traders::value(IRON).unwrap());
    let (mut camp, mut m) = pad(1);
    let id = friend(&mut camp);
    camp.factions.set(id, 0.0);
    assert_eq!(camp.pod_target(Dest::Faction(id)).unwrap_err().key, "message.foundry_settlements.pod_no_base");
    camp.known.push(Known { pos: [400, 0], faction: id, name: "Market".into(), ..Default::default() });
    let mut same = camp.factions.clone();
    camp.ask_launch(OWNER, Launch::Goods { dest: Dest::Faction(id), goods: goods(&[(SILVER, 300)]) }).unwrap();
    camp.comms_step(&mut m, 1_000);
    assert_eq!((silver(&m), stock_of(&m, CARGO_POD), stock_of(&m, FUEL)), (1_700, 9, 196));
    assert_eq!(m.launched, [TUBE]);
    let lands = camp.comms.flights[0].lands;
    assert_eq!(lands, 1_000 + pod_launcher::flight_ticks(400.0));
    camp.comms_step(&mut m, lands);
    same.gift_silver(id, 300.0, lands);
    assert!(goodwill_of(&camp, id) > 0.0);
    assert_eq!(goodwill_of(&camp, id), same.get(id).unwrap().goodwill);
    assert!(camp.comms.flights.is_empty());
}

#[test]
fn comms_a_gift_nobody_pays_for_is_refused() {
    let (mut camp, _) = pad(1);
    let id = friend(&mut camp);
    camp.known.push(Known { pos: [400, 0], faction: id, name: "Market".into(), ..Default::default() });
    let odd = "somemod:pebble";
    assert_eq!(traders::value(odd), None);
    let load = goods(&[(SILVER, 5), (odd, 3)]);
    assert_eq!(camp.pod_cost(Dest::Faction(id), &load).unwrap_err().key, "message.foundry_settlements.pod_unpriced");
    assert!(camp.pod_cost(Dest::Land([400, 0]), &load).is_ok(), "only a gift needs a price");
}

#[test]
fn comms_launch_that_cannot_be_paid_takes_nothing() {
    let (mut camp, mut m) = pad(1);
    m.containers.get_mut(&STOCK).unwrap().insert(FUEL.into(), 1);
    let before = m.containers.clone();
    camp.ask_launch(OWNER, Launch::Goods { dest: Dest::Land([500, 0]), goods: goods(&[(DIRT, 4)]) }).unwrap();
    camp.comms_step(&mut m, 1_000);
    assert_eq!(m.containers, before);
    assert!(camp.comms.flights.is_empty() && m.launched.is_empty());
    m.containers.get_mut(&STOCK).unwrap().insert(FUEL.into(), 50);
    m.roofs.insert([TUBE[0], TUBE[2]]);
    camp.ask_launch(OWNER, Launch::Goods { dest: Dest::Land([500, 0]), goods: goods(&[(DIRT, 4)]) }).unwrap();
    camp.comms_step(&mut m, 1_020);
    assert!(camp.comms.flights.is_empty(), "a roofed tube does not fire");
}

#[test]
fn comms_pods_never_land_on_another_settlements_claim() {
    let (mut camp, mut m) = pad(1);
    let dest = Dest::Land([640, 0]);
    camp.rt.caravan.claims = vec![([640, 64, 0], 4)];
    assert_eq!(camp.pod_cost(dest, &goods(&[(DIRT, 1)])).unwrap_err().key, "message.foundry_settlements.pod_claim");
    let margin = Dest::Land([640 + 5 * 16, 0]);
    assert!(camp.pod_cost(margin, &goods(&[(DIRT, 1)])).is_err(), "one chunk around a claim is kept free");
    camp.rt.caravan.claims.clear();
    camp.ask_launch(OWNER, Launch::Goods { dest, goods: goods(&[(DIRT, 4)]) }).unwrap();
    camp.comms_step(&mut m, 1_000);
    let lands = camp.comms.flights[0].lands;
    camp.rt.caravan.claims = vec![([640, 64, 0], 4)];
    camp.comms_step(&mut m, lands);
    assert!(m.pods.is_empty(), "claimed while the pod was in the air");
    assert_eq!(camp.comms.deliveries[0].goods, goods(&[(DIRT, 4)]), "it comes back");
}

#[test]
fn comms_a_pod_over_land_that_never_loads_turns_back() {
    let (mut camp, mut m) = pad(1);
    m.far_unloaded = true;
    camp.comms.flights.push(Flight { dest: Dest::Land([640, 0]), goods: goods(&[(DIRT, 4)]), lands: 1_000, held: false });
    for now in [1_000, 1_000 + pod_launcher::HOLDING - 20] {
        camp.comms_step(&mut m, now);
        assert!(camp.comms.flights.len() == 1 && m.held.len() == 1);
    }
    let end = 1_000 + pod_launcher::HOLDING;
    camp.comms_step(&mut m, end);
    assert!(camp.comms.flights.is_empty() && m.held.is_empty() && m.pods.is_empty() && m.barrels.is_empty());
    let back = camp.comms.deliveries[0].clone();
    assert_eq!((back.goods, back.at), (goods(&[(DIRT, 4)]), end + pod_launcher::flight_ticks(640.0)));
}

#[test]
fn comms_pod_keeps_the_landing_chunk_only_until_it_is_down() {
    let (mut camp, mut m) = pad(1);
    m.far_unloaded = true;
    camp.comms.flights.push(Flight { dest: Dest::Land([640, 0]), goods: goods(&[(DIRT, 4)]), lands: 1_000, held: false });
    camp.comms_step(&mut m, 1_000);
    assert!(camp.comms.flights[0].held && m.held.len() == 1);
    m.far_unloaded = false;
    camp.comms_step(&mut m, 1_020);
    assert!(m.held.is_empty() && camp.comms.flights.is_empty());
    assert_eq!(m.pods.len(), 1);
    assert_eq!([m.pods[0][0], m.pods[0][2]], [640, 0]);
    assert_eq!(m.barrels, m.pods, "the goods stand in a barrel, not on the ground");
    assert_eq!(m.containers[&m.pods[0]].get(DIRT), Some(&4));
    m.full = true;
    camp.comms.flights.push(Flight { dest: Dest::Land([700, 0]), goods: goods(&[(DIRT, 5)]), lands: 1_040, held: false });
    camp.comms_step(&mut m, 1_040);
    assert_eq!(camp.comms.deliveries[0].goods, goods(&[(DIRT, 5)]), "what no barrel took comes back");
}

#[test]
fn comms_a_big_load_spreads_over_barrels_side_by_side() {
    let (mut camp, mut m) = pad(1);
    m.barrel_holds = Some(10);
    camp.comms.flights.push(Flight { dest: Dest::Land([640, 0]), goods: goods(&[(DIRT, 95)]), lands: 1_000, held: false });
    camp.comms_step(&mut m, 1_000);
    let mut columns: Vec<[i32; 2]> = m.barrels.iter().map(|p| [p[0], p[2]]).collect();
    columns.sort();
    columns.dedup();
    assert_eq!((m.barrels.len(), columns.len()), (8, 8), "no barrel stands on another");
    assert_eq!(camp.comms.deliveries[0].goods, goods(&[(DIRT, 15)]), "the rest flies back");
}

#[test]
fn comms_pods_reach_friends_only() {
    let (mut camps, _) = two();
    let flight = |lands| Flight { dest: Dest::Colony(2), goods: goods(&[(DIRT, 4)]), lands, held: false };
    assert_eq!(camps[0].pod_target(Dest::Colony(2)).unwrap_err().key, "message.foundry_settlements.pod_not_friend");
    camps[0].comms.flights.push(flight(1_000));
    tick(&mut camps, &everyone, 1_000);
    assert!(camps[1].comms.deliveries.is_empty(), "no longer a friend when it arrives");
    assert_eq!(camps[0].comms.deliveries.len(), 1);
    camps[0].permissions.set_rank(OTHER, Rank::Friend);
    camps[1].permissions.set_rank(OWNER, Rank::Friend);
    let links = crate::core::caravan_trade::friends(&camps);
    camps[0].rt.caravan.friends = links[0].clone();
    assert_eq!(camps[0].pod_target(Dest::Colony(2)), Ok([640, 0]));
    camps[0].comms.flights.push(flight(1_020));
    tick(&mut camps, &everyone, 1_020);
    assert_eq!(camps[1].comms.deliveries[0].goods, goods(&[(DIRT, 4)]));
}

#[test]
fn comms_pods_follow_the_server_rules_and_ranks() {
    let (mut camp, _) = pad(1);
    let what = || Launch::Goods { dest: Dest::Land([500, 0]), goods: goods(&[(DIRT, 1)]) };
    assert!(camp.ask_launch(99, what()).is_err());
    camp.rt.rules.pods_enabled = false;
    assert_eq!(camp.ask_launch(OWNER, what()).unwrap_err().key, "message.foundry_settlements.pod_off");
    camp.rt.rules.pods_enabled = true;
    camp.rt.rules.pod_max_flights = 1;
    camp.comms.flights.push(Flight { dest: Dest::Colony(2), goods: Goods::new(), lands: 9_000, held: false });
    assert_eq!(camp.ask_launch(OWNER, what()).unwrap_err().key, "message.foundry_settlements.pod_busy");
}

/// A caravan of one, formed to wait for pods or to walk.
fn party(camp: &mut Camp, m: &M, by_pod: bool) -> u32 {
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    let members: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).take(1).collect();
    let draft = CaravanDraft { purpose: Purpose::Travel { target: [1_000, 64, 0] }, destination: [1_000, 64, 0], members, by_pod, ..Default::default() };
    camp.form_caravan(Some(m), draft, 1_000).unwrap()
}

/// Runs the settlement's own ticks; its people walk at once where they are told to.
fn run(camp: &mut Camp, m: &mut M, ticks: u64) {
    for _ in 0..ticks / 20 {
        m.time += 20;
        camp.tick(m);
        for (id, to) in std::mem::take(&mut m.target) {
            m.pos.insert(id, traders::centre(to));
        }
    }
}

#[test]
fn comms_a_caravan_waits_at_the_tubes_and_flies() {
    let (mut camp, mut m) = pad(2);
    let id = party(&mut camp, &m, true);
    let who = camp.caravan(id).unwrap().members[0];
    m.pos.insert(who, [-20.5, 64.0, -20.5]);
    assert_eq!(camp.party_cost(id).unwrap_err().key, "message.foundry_settlements.pod_gathering");
    assert_eq!(camp.party_mass(id), COLONIST_MASS);
    const { assert!(ANIMAL_MASS + COLONIST_MASS <= POD_MASS, "one pod lifts a rider and an animal") };
    let keep = |camp: &mut Camp| {
        camp.rt.powered_telegraphs = vec![CONSOLE];
        camp.rt.comms.launch_tubes = vec![TUBE, [TUBE[0] + 2, TUBE[1], TUBE[2]]];
    };
    for _ in 0..60 {
        keep(&mut camp);
        run(&mut camp, &mut m, 20);
    }
    keep(&mut camp);
    let c = camp.caravan(id).unwrap();
    assert!(c.state == CaravanState::Packing && c.all_assembled(), "{:?} {:?} {:?}", c.state, c.assembled, m.pos.get(&who));
    let now = m.time + 20;
    camp.ask_launch(OWNER, Launch::Caravan(id)).unwrap();
    camp.comms_step(&mut m, now);
    let c = camp.caravan(id).unwrap();
    assert!(c.trip.flown && !c.trip.by_pod && c.state == CaravanState::Outbound, "{:?}", c.state);
    assert_eq!(c.eta_tick, now + pod_launcher::flight_ticks(1_000.0));
    assert_eq!((stock_of(&m, CARGO_POD), stock_of(&m, FUEL)), (9, 190));
}

#[test]
fn comms_a_member_away_from_the_tubes_stops_the_launch() {
    let (mut camp, mut m) = pad(2);
    let id = party(&mut camp, &m, true);
    let who = camp.caravan(id).unwrap().members[0];
    camp.caravan_mut(id).unwrap().assembled = vec![who];
    m.pos.insert(who, [-20.5, 64.0, -20.5]);
    let before = m.containers.clone();
    camp.ask_launch(OWNER, Launch::Caravan(id)).unwrap();
    camp.comms_step(&mut m, 1_000);
    assert!(camp.caravan(id).unwrap().state == CaravanState::Packing && m.containers == before);
    crate::core::caravan::tick(&mut camp, &m, 1_020);
    assert!(camp.caravan(id).unwrap().assembled.is_empty(), "it has to come back");
}

#[test]
fn comms_a_caravan_told_to_wait_does_not_walk_off_until_it_is_let_go() {
    let (mut camp, mut m) = pad(2);
    let id = party(&mut camp, &m, false);
    let who = camp.caravan(id).unwrap().members[0];
    assert_eq!(camp.party_cost(id).unwrap_err().key, "message.foundry_settlements.pod_not_held");
    camp.hold_for_pods(OWNER, id, true).unwrap();
    m.pos.insert(who, traders::centre([TUBE[0], TUBE[1], TUBE[2] + 1]));
    for now in [1_020, 1_040] {
        crate::core::caravan::tick(&mut camp, &m, now);
    }
    assert_eq!(camp.caravan(id).unwrap().state, CaravanState::Packing);
    camp.hold_for_pods(OWNER, id, false).unwrap();
    m.pos.insert(who, traders::centre(camp.caravan(id).unwrap().assembly));
    crate::core::caravan::tick(&mut camp, &m, 1_060);
    let c = camp.caravan(id).unwrap();
    assert!(c.state == CaravanState::Outbound && !c.trip.flown);
}

#[test]
fn comms_a_led_caravan_or_one_bound_for_a_claim_does_not_fly() {
    let (mut camp, m) = pad(2);
    let id = party(&mut camp, &m, true);
    let c = camp.caravan_mut(id).unwrap();
    c.assembled = c.members.clone();
    assert!(camp.party_cost(id).is_ok());
    camp.rt.caravan.claims = vec![([1_000, 64, 0], 4)];
    assert_eq!(camp.party_cost(id).unwrap_err().key, "message.foundry_settlements.pod_claim");
    camp.rt.caravan.claims.clear();
    camp.caravan_mut(id).unwrap().mode = TravelMode::PlayerLed { player_uuid: OWNER };
    assert_eq!(camp.party_cost(id).unwrap_err().key, "message.foundry_settlements.pod_led");
    assert_eq!(camp.hold_for_pods(OWNER, id, true).unwrap_err().key, "message.foundry_settlements.pod_led");
}

#[test]
fn comms_a_flight_meets_nothing_of_the_road() {
    for flown in [true, false] {
        let (mut camp, m) = pad(1);
        let id = party(&mut camp, &m, false);
        camp.rt.rules.caravan_ambush_chance_percent = 100_000;
        let i = camp.index(camp.caravan(id).unwrap().members[0]).unwrap();
        camp.colonists[i].hunger = 60.0;
        camp.depart_caravan(id, Some(&m), 1_000).unwrap();
        let c = camp.caravan_mut(id).unwrap();
        c.trip.flown = flown;
        c.eta_tick = 9_200;
        c.cargo.insert("minecraft:bread".into(), 4);
        c.cargo.insert(SILVER.into(), 500);
        crate::core::caravan::tick(&mut camp, &m, 9_000);
        let c = camp.caravan(id).unwrap();
        let hunger = camp.colonists[i].hunger;
        if flown {
            assert!(c.trip.ambush.is_none() && c.eta_tick == 9_200 && c.trip.eaten == 0 && hunger == 60.0, "{:?}", c.log);
            assert_eq!(c.cargo.get(SILVER), Some(&500));
        } else {
            assert!(hunger != 60.0 && c.log.len() > 2, "the same trip on foot is not quiet: {:?}", c.log);
        }
    }
}

// ---------------------------------------------------------------- the review of #858

#[test]
fn comms_a_member_may_talk_but_not_send_goods_or_spend_goodwill() {
    let (mut camp, _) = pad(1);
    let id = friend(&mut camp);
    camp.permissions.set_rank(50, Rank::Member);
    camp.permissions.set_rank(51, Rank::Officer);
    raid(&mut camp);
    let load = goods(&[(DIRT, 1)]);
    let trade = Ask::Propose { to: 2, deal: Deal::Trade { give: load.clone(), want: Goods::new() } };
    let launch = Launch::Goods { dest: Dest::Land([500, 0]), goods: load };
    camp.rt.comms.inbox = vec![Incoming { from: 2, name: "Brook".into(), id: 5, deal: Deal::Trade { give: Goods::new(), want: goods(&[(DIRT, 1)]) } }];
    let before = goodwill_of(&camp, id);
    let key = "message.foundry_settlements.comms_rank";
    assert!(camp.can(50, Action::UseComms) && camp.console_refusal(50).is_none());
    assert_eq!(camp.hail_caravan(50, id, 1_000).unwrap_err().key, key);
    assert_eq!(camp.call_aid(50, id, 1_000).unwrap_err().key, key);
    assert_eq!(camp.comms_ask(50, trade.clone()).unwrap_err().key, key);
    assert_eq!(camp.comms_ask(50, Ask::Answer { from: 2, id: 5, accept: true }).unwrap_err().key, key);
    assert_eq!(camp.ask_launch(50, launch.clone()).unwrap_err().key, key);
    assert_eq!(camp.hold_for_pods(50, 1, true).unwrap_err().key, key);
    assert!(camp.rt.comms.asks.is_empty() && camp.rt.comms.launches.is_empty() && goodwill_of(&camp, id) == before);
    for click in [CommsClick::Caravan(id), CommsClick::Aid(id), CommsClick::Launch(launch.clone()), CommsClick::Pods { id: 1, wait: true }] {
        assert!(!may_click(&camp, 50, &Click::Comms(click.clone())) && may_click(&camp, 51, &Click::Comms(click)));
    }
    assert!(may_click(&camp, 50, &Click::Comms(CommsClick::Item)));
    assert!(camp.comms_ask(51, trade).is_ok() && camp.ask_launch(51, launch).is_ok() && camp.call_aid(51, id, 1_000).is_ok());
}

#[test]
fn comms_fighters_who_cannot_come_give_the_goodwill_back() {
    let (mut camp, mut m) = camp();
    let id = friend(&mut camp);
    raid(&mut camp);
    m.no_guests = true;
    let before = goodwill_of(&camp, id);
    camp.call_aid(OWNER, id, 1_000).unwrap();
    let at = camp.comms.aid.unwrap().at;
    camp.comms_step(&mut m, at);
    assert!(camp.comms.aid.is_some(), "it is tried again");
    notes(&mut camp);
    camp.comms_step(&mut m, at + AID_WAIT);
    assert!(camp.comms.aid.is_none() && camp.trade.guests.is_empty());
    assert_eq!(goodwill_of(&camp, id), before);
    assert_eq!(notes(&mut camp).len(), 1);
    assert_eq!(camp.aid_refusal(id, at + AID_WAIT + 20).map(|l| l.key), None, "it may be asked again");
}

#[test]
fn comms_one_sided_pacts_are_mended_and_notice_waits_for_a_paused_side() {
    let (mut camps, _) = two();
    camps[1].comms.pacts.push(Pact { with: 1, name: "Ash".into(), ends: None });
    tick(&mut camps, &everyone, 1_000);
    assert!(camps[0].comms.pacts.len() == 1 && camps[0].rt.comms.peers[0].pact);
    ask(&mut camps, 0, Ask::BreakPact { with: 2 }, 1_020);
    let end = 1_020 + PACT_NOTICE;
    assert!(camps.iter().all(|c| c.comms.pacts[0].ends == Some(end)));
    camps[1].set_running(false, 2_000);
    tick(&mut camps, &everyone, end + 500);
    assert!(pact(&camps[0], &camps[1], end + 500) && camps[0].comms.pacts.len() == 1, "the other side is away");
    camps[1].set_running(true, end + 500);
    tick(&mut camps, &everyone, end + 520);
    let later = camps[1].comms.pacts[0].ends.unwrap();
    assert!(later > end + 520 && camps[0].comms.pacts[0].ends == Some(later), "both end together");
    tick(&mut camps, &everyone, later);
    assert!(camps.iter().all(|c| c.comms.pacts.is_empty()) && !pact(&camps[0], &camps[1], later));
}

#[test]
fn comms_an_alliance_kept_by_higher_ranks_says_so() {
    let (mut camps, _) = two();
    camps[0].permissions.set_rank(OTHER, Rank::Officer);
    camps[1].permissions.set_rank(OWNER, Rank::Member);
    tick(&mut camps, &everyone, 1_000);
    notes(&mut camps[0]);
    ask(&mut camps, 0, Ask::BreakAlliance { with: 2 }, 1_020);
    assert!(allied(&camps[0], &camps[1]));
    assert_eq!(camps[0].rt.jail.notes[0].key, "message.foundry_settlements.comms_rank_higher");
    camps[0].permissions.set_rank(OTHER, Rank::Friend);
    ask(&mut camps, 0, Ask::BreakAlliance { with: 2 }, 1_040);
    assert!(!allied(&camps[0], &camps[1]));
}

#[test]
fn comms_a_withdrawn_offer_cannot_be_sent_again_at_once() {
    let (mut camps, _) = two();
    let offer = || Ask::Propose { to: 2, deal: Deal::Pact };
    ask(&mut camps, 0, offer(), 1_000);
    let id = camps[0].comms.proposals[0].id;
    camps[0].comms_ask(OWNER, Ask::Withdraw { id }).unwrap();
    camps[0].comms_ask(OWNER, offer()).unwrap();
    tick(&mut camps, &everyone, 1_020);
    assert!(camps[0].comms.proposals.is_empty());
    assert_eq!(camps[1].rt.jail.notes.len(), 1, "the other side hears one hail");
    camps[0].comms_ask(OWNER, offer()).unwrap();
    tick(&mut camps, &everyone, 1_000 + HAIL_COOLDOWN);
    assert_eq!(camps[0].comms.proposals.len(), 1);
}

#[test]
fn comms_peers_are_sorted_and_every_page_is_reachable() {
    let (mut camps, _) = two();
    for k in 0..38u32 {
        let mut c = Camp::new(100 + u128::from(k), &format!("Town {:02}", 37 - k), [2_000 + 200 * k as i32, 64, 0]);
        c.colony_id = 10 + k;
        c.rt.powered_telegraphs = if k % 2 == 0 { vec![c.center] } else { Vec::new() };
        camps.push(c);
    }
    tick(&mut camps, &everyone, 1_000);
    let list = &camps[0].rt.comms.peers;
    assert_eq!(list.len(), 39);
    assert!(list.windows(2).all(|p| (!p[0].listening, p[0].name.to_lowercase()) <= (!p[1].listening, p[1].name.to_lowercase())));
    let press = |camp: &mut Camp, right| {
        crate::core::ui::comms::apply(camp, OWNER, crate::core::ui::comms::screen(), &CommsClick::Peers, right);
        camp.rt.comms.desk.page
    };
    assert_eq!([press(&mut camps[0], false), press(&mut camps[0], false), press(&mut camps[0], false), press(&mut camps[0], true)], [1, 2, 0, 2]);
}

#[test]
fn comms_a_ship_never_shows_silver_the_beacons_do_not_list() {
    let (mut camp, mut m) = camp();
    ship(&mut camp, 1_000);
    m.containers.get_mut(&STOCK).unwrap().remove(SILVER);
    camp.trade_tick(&mut m, 1_000);
    let live = crate::core::screens::Live { stock: [(SILVER.to_owned(), 777)].into(), ..Default::default() };
    let shown = |camp: &Camp| format!("{:?}", crate::core::ui::build::view(camp, crate::core::screens::Screen::Trade, OWNER, &live, 0).unwrap().0).contains("777");
    assert!(!shown(&camp));
    camp.trade.caravan = None;
    assert!(shown(&camp), "without a ship the stockpile's silver is shown");
}

// ---------------------------------------------------------------- the tab

#[test]
fn comms_tab_shows_the_console_and_its_clicks_ask_for_rights() {
    use crate::core::ui::registry::{self, Subject, TabCtx, Window};
    let (mut camps, _) = two();
    let tab = registry::by_id(registry::id_of(&crate::core::ui::comms::TAB)).unwrap();
    assert_eq!(tab.window, Window::Colony);
    let live = crate::core::screens::Live::default();
    let shown = |c: &Camp| (tab.visible)(&TabCtx { camp: c, viewer: OWNER, live: &live, subject: Subject::Colony });
    assert!(shown(&camps[0]));
    camps[0].rt.powered_telegraphs.clear();
    assert!(!shown(&camps[0]));
    camps[0].rt.powered_telegraphs = vec![CONSOLE];
    tick(&mut camps, &everyone, 1_000);
    let build = |c: &Camp, viewer: u128| {
        let registry::Page::Rows { build, .. } = tab.page else { panic!("rows") };
        let mut b = crate::core::ui::paper::Rows::new(c, viewer);
        build(&mut b, &TabCtx { camp: c, viewer, live: &live, subject: Subject::Colony });
        crate::core::ui::paper::placed(&b.clicks)
            .filter(|(_, _, c)| **c != Click::Nothing)
            .map(|(row, cell, c)| (crate::core::ui::paper_tests::control_at(&b.rows, row, cell).on, c.clone()))
            .collect::<Vec<_>>()
    };
    let offer = Click::Comms(CommsClick::Ask(Ask::Propose { to: 2, deal: Deal::Alliance }));
    assert!(build(&camps[0], OWNER).contains(&(true, offer.clone())));
    assert!(build(&camps[0], 99).iter().all(|(on, _)| !on), "a stranger can press nothing");
    camps[0].permissions.set_rank(50, Rank::Member);
    assert!(camps[0].can(50, Action::UseComms) && !build(&camps[0], 50).contains(&(true, offer)));
}

#[test]
fn comms_desk_steps_items_and_counts() {
    let (mut camp, mut m) = camp();
    m.containers.get_mut(&STOCK).unwrap().insert(IRON.into(), 5);
    camp.rt.comms.watched = true;
    camp.comms_step(&mut m, 1_000);
    let screen = crate::core::ui::comms::screen();
    let press = |camp: &mut Camp, c: CommsClick, right: bool| crate::core::ui::comms::apply(camp, OWNER, screen, &c, right);
    assert_eq!(camp.rt.comms.desk.item, SILVER);
    press(&mut camp, CommsClick::Item, false);
    assert_eq!(camp.rt.comms.desk.item, IRON);
    press(&mut camp, CommsClick::Count, true);
    press(&mut camp, CommsClick::Load, false);
    press(&mut camp, CommsClick::Load, true);
    assert_eq!((&camp.rt.comms.desk.give, &camp.rt.comms.desk.want), (&goods(&[(IRON, 8)]), &goods(&[(IRON, 8)])));
    press(&mut camp, CommsClick::Clear, false);
    assert!(camp.rt.comms.desk.give.is_empty());
    camp.rt.powered_telegraphs.clear();
    press(&mut camp, CommsClick::Load, false);
    assert!(camp.rt.comms.desk.give.is_empty(), "no power, no load");
}
