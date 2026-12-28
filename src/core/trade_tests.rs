//! Traders (RC2) and random events (RC3) against a small mock world: the caravan schedule, prices, a
//! trade that moves silver and goods, the slaver's captives, hirelings, and the four events with
//! their cooldowns, shelter, rescue and capture.

use super::blueprint::Blueprint;
use super::camp::*;
use super::events::{self, Guest, Kind as Ev, Rescue, Role};
use super::factions::{FactionKind, Status};
use super::goodwill::{self, Killer};
use super::jail::Duty;
use super::prison;
use super::silver::{EMERALD, SILVER};
use super::traders::{self, Act, Kind as Tr};
use super::*;
use std::collections::HashMap;

const PRISON1: &str = include_str!("../../data/foundry_settlements/foundry_blueprints/medievaloak/prison1.json");
const ORIGIN: Pos = [20, 64, 20];
const STOCK: Pos = [10, 64, 10];
const BED: Pos = [5, 64, 5];

#[derive(Default)]
struct M {
    time: u64,
    pos: HashMap<ColonistId, Vec3>,
    target: HashMap<ColonistId, Pos>,
    containers: HashMap<Pos, Counts>,
    cargo: HashMap<ColonistId, Counts>,
    guests: HashMap<u128, Vec3>,
    walk: HashMap<u128, Pos>,
    named: HashMap<u128, String>,
    removed: Vec<u128>,
    raiders: Vec<Pos>,
    creatures: Vec<Creature>,
    jailed: Vec<(String, Pos)>,
    dropped: Vec<String>,
    bed: bool,
    next: u128,
    /// Ticks per step (20 unless a test spans days).
    stride: u64,
    reject_exchange: bool,
    storage: std::collections::HashSet<Pos>,
    foreign: std::collections::HashSet<Pos>,
    reject_destination: Option<Pos>,
    /// COMMS: columns with no open sky, pods that landed or rose, chunks kept loaded and raiders.
    roofs: std::collections::HashSet<[i32; 2]>,
    pods: Vec<Pos>,
    barrels: Vec<Pos>,
    full: bool,
    barrel_holds: Option<u32>,
    placed: HashMap<Pos, &'static str>,
    reads: std::cell::Cell<u32>,
    no_guests: bool,
    armed: BTreeMap<u128, String>,
    swings: Vec<u128>,
    launched: Vec<Pos>,
    far_unloaded: bool,
    held: std::collections::HashSet<Pos>,
    foes: HashMap<u128, Vec3>,
    hurt: Vec<(u128, f32)>,
}

#[path = "tests/comms_tests.rs"]
mod comms_tests;

fn add(c: &mut Counts, item: &str, n: u32) {
    *c.entry(item.to_owned()).or_default() += n;
}

impl World for M {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.pos.get(&c).copied()
    }
    fn walk_to(&mut self, c: ColonistId, target: Pos, _speed: f64) {
        self.target.insert(c, target);
    }
    fn stop(&mut self, c: ColonistId) {
        self.target.remove(&c);
    }
    fn block(&self, p: Pos) -> BlockView {
        if let Some(id) = self.placed.get(&p) { return BlockView::Block { id: (*id).into(), mature: false }; }
        if self.bed && p == BED {
            return BlockView::Block { id: "minecraft:red_bed".into(), mature: false };
        }
        if p[1] < 64 { BlockView::Block { id: "minecraft:dirt".into(), mature: false } } else { BlockView::Air }
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.reads.set(self.reads.get() + 1);
        self.containers.get(&p).cloned()
    }
    fn is_colony_storage(&self, p: Pos) -> bool { self.storage.contains(&p) }
    fn open_sky(&self, p: Pos) -> bool { p[1] >= 64 && !self.roofs.contains(&[p[0], p[2]]) }
    fn chunk_ticking(&self, p: Pos) -> bool { !self.far_unloaded || p[0].abs().max(p[2].abs()) < 200 }
    fn hold_chunk(&mut self, at: Pos, hold: bool) -> bool { if hold { self.held.insert(at) } else { self.held.remove(&at) } }
    fn surface(&self, _x: i32, _z: i32) -> Option<i32> { Some(64) }
    fn pod_land(&mut self, at: Pos) { self.pods.push(at); }
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        self.barrels.push(at);
        id == "minecraft:barrel" && self.containers.insert(at, Counts::new()).is_none()
    }
    fn pod_launch(&mut self, tubes: &[Pos]) { self.launched.extend(tubes); }
    fn raider_pos(&self, uuid: u128) -> Option<Vec3> { self.foes.get(&uuid).copied() }
    fn raider_hurt(&mut self, uuid: u128, amount: f32) { self.hurt.push((uuid, amount)); }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool { self.foreign.contains(&p) }
    fn cargo(&self, c: ColonistId) -> Counts {
        self.cargo.get(&c).cloned().unwrap_or_default()
    }
    fn take(&mut self, c: ColonistId, from: Pos, _f: Face, item: &str, n: u32) -> Result<u32, Reason> {
        let cont = self.containers.get_mut(&from).ok_or(Reason::NoStation)?;
        let got = cont.get(item).copied().unwrap_or(0).min(n);
        if got > 0 {
            let left = cont[item] - got;
            if left == 0 { cont.remove(item); } else { cont.insert(item.to_owned(), left); }
        }
        add(self.cargo.entry(c).or_default(), item, got);
        Ok(got)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _p: Pos, _i: &str, _y: Option<f32>, _pr: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn harvest(&mut self, _c: ColonistId, _p: Pos) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn use_on(&mut self, _c: ColonistId, _p: Pos, _i: &str) -> Result<(), Reason> {
        Err(Reason::Refused("no".into()))
    }
    fn eat(&mut self, _c: ColonistId, _i: &str) -> Result<u32, Reason> {
        Ok(1)
    }
    fn sleep(&mut self, _c: ColonistId, _b: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn creatures(&self, _a: Pos, _r: i32) -> Vec<Creature> {
        self.creatures.clone()
    }
    fn jail(&mut self, name: &str, cot: Pos) -> Result<u128, Reason> {
        self.jailed.push((name.to_owned(), cot));
        self.next += 1;
        Ok(7_000 + self.next)
    }
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        if self.no_guests { return Err(Reason::Unloaded); }
        self.next += 1;
        let uuid = 1_000 + self.next;
        self.guests.insert(uuid, at);
        self.named.insert(uuid, name.to_owned());
        Ok(uuid)
    }
    fn drop_item(&mut self, _p: Pos, item: &str) -> bool {
        self.dropped.push(item.to_owned());
        true
    }
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        self.guests.get(&uuid).copied()
    }
    fn guest_arm(&mut self, uuid: u128, colour: &str) {
        self.armed.insert(uuid, colour.to_owned());
    }
    fn guest_swing(&mut self, uuid: u128) {
        self.swings.push(uuid);
    }
    fn guest_walk(&mut self, uuid: u128, target: Pos, _speed: f64) {
        self.walk.insert(uuid, target);
    }
    fn guest_place(&mut self, uuid: u128, at: Vec3) {
        if let Some(p) = self.guests.get_mut(&uuid) {
            *p = at;
        }
        self.walk.remove(&uuid);
    }
    fn guest_rename(&mut self, uuid: u128, name: &str) {
        self.named.insert(uuid, name.to_owned());
    }
    fn guest_remove(&mut self, uuid: u128) {
        self.guests.remove(&uuid);
        self.removed.push(uuid);
    }
    fn spawn_raiders(&mut self, at: Pos, n: u32) -> u32 {
        for _ in 0..n {
            self.raiders.push(at);
        }
        n
    }
    fn stock_take(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let Some(c) = self.containers.get_mut(&at) else { return 0 };
        let got = c.get(item).copied().unwrap_or(0).min(n);
        if got > 0 {
            let left = c[item] - got;
            if left == 0 { c.remove(item); } else { c.insert(item.to_owned(), left); }
        }
        got
    }
    fn stock_give(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        if self.full { return 0; }
        let n = if self.barrels.contains(&at) { n.min(self.barrel_holds.unwrap_or(n)) } else { n };
        let Some(c) = self.containers.get_mut(&at) else { return 0 };
        add(c, item, n);
        n
    }
    fn stock_exchange(&mut self, take: &[(Pos, String, u32)], give: &[(Pos, String, u32)]) -> bool {
        if give.iter().any(|(pos, _, _)| self.reject_destination == Some(*pos)) { return false; }
        let mut next = self.containers.clone();
        for (pos, item, n) in take {
            let Some(stock) = next.get_mut(pos) else { return false };
            let have = stock.get(item).copied().unwrap_or(0);
            if have < *n { return false; }
            stock.insert(item.clone(), have - n);
        }
        for (pos, item, n) in give {
            let Some(stock) = next.get_mut(pos) else { return false };
            add(stock, item, *n);
        }
        if self.reject_exchange { return false; }
        self.containers = next;
        true
    }
}

#[test]
fn colonist_exchange_rechecks_storage_access_before_settlement() {
    for foreign in [false, true] {
        let mut m = M::default();
        let mut camp = camp_with(1, 2000, &mut m);
        m.storage.insert(STOCK);
        arrived(&mut camp, &mut m, Tr::Bulk);
        let car = camp.trade.caravan.clone().unwrap();
        let offer = car.offers[0].clone();
        camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
        let mut board = Vec::new();
        camp.plan_colonist_trade(&m, &mut board);
        assert!(!board.is_empty());
        if foreign { m.foreign.insert(STOCK); } else { camp.colony_chests.toggle_keep_out(STOCK); }
        let stock = m.containers.clone();
        assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
        assert_eq!(m.containers, stock);
        assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    }
}

#[test]
fn colonist_exchange_does_not_deposit_into_excluded_storage() {
    let mut m = M::default();
    let mut camp = camp_with(1, 2000, &mut m);
    let excluded = [11, 64, 10];
    m.containers.insert(excluded, Counts::new());
    m.storage.insert(excluded);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let offer = car.offers[0].clone();
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
    camp.colony_chests.toggle_keep_out(excluded);
    m.reject_destination = Some(STOCK);
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(m.containers, stock);
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
}

#[test]
fn colonist_sale_rechecks_storage_access_before_settlement() {
    let mut m = M::default();
    let mut camp = camp_with(1, 2000, &mut m);
    m.storage.insert(STOCK);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ingot", 20);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    camp.trade.limits.insert("minecraft:iron_ingot".into(), traders::TradeLimit { buy_to: None, sell_to: Some(0) });
    let mut board = Vec::new();
    camp.plan_colonist_trade(&m, &mut board);
    let count = match &board[0].detail {
        super::jobs::Detail::Trade { count, buy: false, .. } => *count,
        _ => panic!("expected sell job"),
    };
    camp.colony_chests.toggle_keep_out(STOCK);
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, car.uuid, "minecraft:iron_ingot", count, false, 0));
    assert_eq!(m.containers, stock);
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
}

#[test]
fn colonist_exchange_rejects_removed_stockpile_zone() {
    let mut m = M::default();
    let mut camp = camp_with(1, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let offer = car.offers[0].clone();
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
    let mut board = Vec::new();
    camp.plan_colonist_trade(&m, &mut board);
    assert!(!board.is_empty());
    camp.zones.retain(|z| z.kind != ZoneKind::Stockpile);
    assert!(camp.rt.stockpiles.contains(&STOCK));
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(m.containers, stock);
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
}

impl M {
    /// One step: 20 ticks pass; colonists and guests walk 20 blocks' worth (a block a tick, kept to a few).
    fn advance(&mut self) {
        self.time += if self.stride == 0 { 20 } else { self.stride };
        for (c, t) in self.target.clone() {
            let Some(p) = self.pos.get_mut(&c) else { continue };
            let goal = [t[0] as f64 + 0.5, t[1] as f64, t[2] as f64 + 0.5];
            for k in 0..3 {
                p[k] += (goal[k] - p[k]).clamp(-6.0, 6.0);
            }
        }
        for (g, t) in self.walk.clone() {
            let Some(p) = self.guests.get_mut(&g) else { continue };
            let goal = [t[0] as f64 + 0.5, t[1] as f64, t[2] as f64 + 0.5];
            for k in 0..3 {
                p[k] += (goal[k] - p[k]).clamp(-6.0, 6.0);
            }
        }
    }
}

/// A camp of `n` colonists with a stockpile of `silver`.
fn camp_with(n: usize, silver: u32, m: &mut M) -> Camp {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    for k in 0..n {
        let id = camp.recruit(100 + k as u128, &format!("C{k}"), 0).unwrap();
        m.pos.insert(id, [2.0 + k as f64, 64.0, 2.0]);
    }
    for c in &mut camp.colonists {
        c.plain_story();
        c.traits.clear();
        c.priorities = Priorities([0; WORKS]);
    }
    let mut stock = Counts::new();
    add(&mut stock, SILVER, silver);
    m.containers.insert(STOCK, stock);
    camp.add_zone(ZoneKind::Stockpile, [9, 64, 9], [11, 64, 11]).unwrap();
    camp
}

fn with_prison(camp: &mut Camp) {
    let bp = Blueprint::from_import("warden_hut_1", "medievaloak", PRISON1).unwrap();
    let id = camp.add_order(bp, ORIGIN, 0, None).unwrap();
    camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
    let station = camp.orders[0].at([0, 0, 0]);
    camp.workplaces.push(Workplace { id: 50, work: Work::Warden, tier: 1, origin: ORIGIN, rot: 0, station, upgrading: None, style: None, building: String::new() });
}

fn tavern(camp: &mut Camp) {
    let bp: Blueprint = serde_json::from_str(
        r#"{"name":"tavern_1","parts":[{"at":[0,0,0],"block":"minecraft:oak_planks","item":"minecraft:oak_planks"},{"at":[6,0,6],"block":"minecraft:oak_planks","item":"minecraft:oak_planks"}]}"#,
    )
    .unwrap();
    let id = camp.add_order(bp, [30, 64, 30], 0, None).unwrap();
    camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
}

/// Ticks (20 at a time) until `until` holds, or `steps` ran out.
fn run(camp: &mut Camp, m: &mut M, steps: u32, until: impl Fn(&Camp, &M) -> bool) -> bool {
    for _ in 0..steps {
        camp.tick(m);
        if until(camp, m) {
            return true;
        }
        m.advance();
    }
    false
}

fn silver(m: &M) -> u32 {
    m.containers[&STOCK].get(SILVER).copied().unwrap_or(0)
}

fn stock_of(m: &M, item: &str) -> u32 {
    m.containers[&STOCK].get(item).copied().unwrap_or(0)
}

/// A caravan of `kind` arrived and standing at its spot.
fn arrived(camp: &mut Camp, m: &mut M, kind: Tr) {
    camp.rt.trade.force_caravan = Some(kind);
    assert!(run(camp, m, 400, |c, _| c.trade.caravan.as_ref().is_some_and(|k| k.met)), "caravan walked in");
}

// ---------------------------------------------------------------- rules

#[test]
fn caravans_come_about_five_a_year_six_days_apart_and_not_in_the_first_five_days() {
    let mut total = 0;
    for seed in 0..40u64 {
        let days: Vec<u64> = (0..60).map(|k| traders::arrival_day(seed * 7919, k)).collect();
        assert!(days[0] >= traders::FIRST_DAY, "none in the first days: {}", days[0]);
        for w in days.windows(2) {
            assert!(w[1] - w[0] >= traders::MIN_GAP_DAYS, "6+ days apart: {w:?}");
        }
        total += days.iter().filter(|d| **d < 600).count();
    }
    // Ten years: about fifty caravans each.
    let mean = total as f64 / 40.0 / 10.0;
    assert!((4.0..=6.5).contains(&mean), "about five a 60-day year, got {mean}");
}

#[test]
fn friendlier_neighbours_send_more() {
    use super::factions::visit_chance;
    assert_eq!(visit_chance(0), 0.0);
    assert!((visit_chance(1) - 0.6).abs() < 1e-9 && (visit_chance(3) - 0.866_666_666_666).abs() < 1e-9);
    assert!((visit_chance(9) - 1.0).abs() < 1e-9);
}

#[test]
fn the_colony_sells_at_sixty_and_buys_at_one_forty_percent_better_with_skill() {
    // A diamond is worth 120 silver.
    assert_eq!(traders::value("minecraft:diamond"), Some(120));
    assert_eq!(traders::sell_price("minecraft:diamond", 1, 1), Some(72));
    assert_eq!(traders::buy_price("minecraft:diamond", 1, 1), Some(168));
    // Skill helps both ways.
    assert!(traders::sell_price("minecraft:diamond", 1, 10) > traders::sell_price("minecraft:diamond", 1, 1));
    assert!(traders::buy_price("minecraft:diamond", 1, 10) < traders::buy_price("minecraft:diamond", 1, 1));
    // Nothing is an item the traders won't take.
    assert_eq!(traders::sell_price("minecraft:dirt", 1, 5), None);
}

#[test]
fn no_trade_loop_makes_silver_from_nothing() {
    for k in Tr::ALL {
        for o in traders::make_offers(k, 12345) {
            for level in [1, 5, 10] {
                let cost = traders::buy_price(&o.item, o.lot, level).unwrap();
                let back = traders::sell_price(&o.item, o.lot, level).unwrap();
                assert!(back <= cost, "{} at level {level}: bought for {cost}, sold for {back}", o.item);
            }
        }
    }
    // Selling a lot of a cheap item never pays more than 60% of its value either.
    for item in ["minecraft:wheat", "minecraft:cobblestone", "minecraft:bread", "minecraft:iron_ingot"] {
        let n = traders::sell_lot(item);
        let got = traders::sell_price(item, n, 1).unwrap();
        assert!(f64::from(got) <= f64::from(traders::value(item).unwrap()) * f64::from(n) * 0.6 + 1e-6);
    }
}

#[test]
fn each_kind_brings_its_own_goods() {
    for k in Tr::ALL {
        let offers = traders::make_offers(k, 99);
        assert!((5..=8).contains(&offers.len()) || offers.len() == 6, "{k:?}: {}", offers.len());
        assert!(offers.iter().all(|o| o.lot >= 1 && (1..=3).contains(&o.left) && traders::value(&o.item).is_some()));
    }
    let combat: Vec<_> = traders::make_offers(Tr::Combat, 7).into_iter().map(|o| o.item).collect();
    assert!(combat.iter().all(|i| ["sword", "bow", "arrow", "helmet", "chestplate", "leggings", "boots", "shield", "crossbow", "apple", "axe", "beef", "medicine", "ward_belt", "smoke_satchel"].iter().any(|k| i.contains(k))), "{combat:?}");
    let exotic: Vec<_> = traders::make_offers(Tr::Exotic, 7).into_iter().map(|o| o.item).collect();
    assert!(exotic.iter().all(|i| !i.contains("wheat") && !i.contains("cobble")), "{exotic:?}");
    assert!(Tr::Exotic.purse(5) > Tr::Combat.purse(5));
}

// ---------------------------------------------------------------- the caravan at the camp

#[test]
fn a_caravan_walks_in_from_the_edge_to_the_meeting_spot() {
    let mut m = M::default();
    let mut camp = camp_with(3, 500, &mut m);
    camp.rt.trade.force_caravan = Some(Tr::Bulk);
    camp.tick(&mut m);
    let car = camp.trade.caravan.clone().expect("a caravan came");
    let at = m.guests[&car.uuid];
    let d = ((at[0] - f64::from(camp.center[0])).powi(2) + (at[2] - f64::from(camp.center[2])).powi(2)).sqrt();
    assert!(d >= f64::from(camp.radius), "starts at the colony's edge, {d} blocks out");
    assert!(m.named[&car.uuid].contains("Bulk goods"));
    assert_eq!(car.kind, Tr::Bulk);
    assert!(car.offers.len() >= 5 && car.purse >= 800);
    assert!(run(&mut camp, &mut m, 200, |c, _| c.trade.caravan.as_ref().is_some_and(|k| k.met)), "reaches the spot");
    let notes: Vec<String> = camp.rt.jail.notes.iter().map(|l| l.to_english()).collect();
    assert!(notes.iter().any(|n| n.contains("A caravan of")) && notes.iter().any(|n| n.contains("ready to trade")), "{notes:?}");
}

#[test]
fn colonist_exchange_rejects_changed_or_removed_limit_after_planning() {
    let mut m = M::default();
    let mut camp = camp_with(1, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let item = car.offers[0].item.clone();
    camp.trade.limits.insert(item.clone(), traders::TradeLimit { buy_to: Some(4), sell_to: None });
    let mut board = Vec::new();
    camp.plan_colonist_trade(&m, &mut board);
    let (trader, item, count, buy) = match &board[0].detail {
        super::jobs::Detail::Trade { trader, item, count, buy } => (*trader, item.clone(), *count, *buy),
        _ => panic!("expected trade job"),
    };
    let stock = m.containers.clone();
    camp.trade.limits.get_mut(&item).unwrap().buy_to = Some(count - 1);
    assert!(!camp.colonist_exchange(&mut m, trader, &item, count, buy, 0));
    camp.trade.limits.remove(&item);
    assert!(!camp.colonist_exchange(&mut m, trader, &item, count, buy, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    assert_eq!(m.containers, stock);
    assert!(camp.rt.trade.moves.is_empty());
}

#[test]
fn colonist_exchange_rejects_stock_changes_after_planning() {
    let mut m = M::default();
    let mut camp = camp_with(1, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let item = car.offers[0].item.clone();
    camp.trade.limits.insert(item.clone(), traders::TradeLimit { buy_to: Some(4), sell_to: None });
    let mut board = Vec::new();
    camp.plan_colonist_trade(&m, &mut board);
    let (trader, count) = match &board[0].detail {
        super::jobs::Detail::Trade { trader, count, .. } => (*trader, *count),
        _ => panic!("expected trade job"),
    };
    add(m.containers.get_mut(&STOCK).unwrap(), &item, 1);
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, trader, &item, count, true, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    assert_eq!(m.containers, stock);

    let sell_item = "minecraft:iron_ingot";
    add(m.containers.get_mut(&STOCK).unwrap(), sell_item, 10);
    camp.trade.limits.clear();
    camp.trade.limits.insert(sell_item.into(), traders::TradeLimit { buy_to: None, sell_to: Some(6) });
    board.clear();
    camp.plan_colonist_trade(&m, &mut board);
    let (trader, count) = match &board[0].detail {
        super::jobs::Detail::Trade { trader, count, buy: false, .. } => (*trader, *count),
        _ => panic!("expected sell job"),
    };
    m.containers.get_mut(&STOCK).unwrap().insert(sell_item.into(), 9);
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, trader, sell_item, count, false, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    assert_eq!(m.containers, stock);
}

#[test]
fn colonist_exchange_rejects_failed_transfer_without_settlement() {
    let mut m = M::default();
    let mut camp = camp_with(3, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let offer = car.offers[0].clone();
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
    let stock = m.containers.clone();
    m.reject_exchange = true;
    assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    assert_eq!(m.containers, stock);
    assert!(camp.rt.trade.moves.is_empty());
}

#[test]
fn colonist_exchange_rejects_short_stock_and_departed_trader() {
    let mut m = M::default();
    let mut camp = camp_with(3, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let offer = car.offers[0].clone();
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
    m.containers.get_mut(&STOCK).unwrap().remove(SILVER);
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    assert_eq!(m.containers, stock);
    m.guests.remove(&car.uuid);
    assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
}

#[test]
fn colonist_exchange_commits_payment_and_goods_together() {
    let mut m = M::default();
    let mut camp = camp_with(3, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let offer = car.offers[0].clone();
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
    let price = traders::buy_price(&offer.item, offer.lot, camp.social_level()).unwrap();
    assert!(camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(silver(&m), 2_000 - price);
    assert_eq!(stock_of(&m, &offer.item), offer.lot);
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, car.purse + price);
    assert_eq!(camp.trade.caravan.as_ref().unwrap().offers[0].left, offer.left - 1);
    assert!(camp.rt.trade.moves.is_empty());
}

#[test]
fn colonist_walks_to_caravan_and_buys_up_to_limit() {
    let mut m = M::default();
    let mut camp = camp_with(1, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    let offer = camp.trade.caravan.as_ref().unwrap().offers[0].clone();
    let limit = offer.lot.min(4);
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(limit), sell_to: None });
    assert!(run(&mut camp, &mut m, 500, |_, w| stock_of(w, &offer.item) == limit));
}

#[test]
fn colonist_sells_only_stock_above_limit() {
    let mut m = M::default();
    let mut camp = camp_with(1, 0, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ingot", 10);
    arrived(&mut camp, &mut m, Tr::Bulk);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    camp.trade.limits.insert("minecraft:iron_ingot".into(), traders::TradeLimit { buy_to: None, sell_to: Some(6) });
    assert!(run(&mut camp, &mut m, 500, |_, w| stock_of(w, "minecraft:iron_ingot") == 6));
    assert!(silver(&m) > 0);
}

#[test]
fn trade_limits_round_trip_and_legacy_state_loads() {
    let mut state = traders::TradeState::default();
    state.limits.insert("minecraft:wheat".into(), traders::TradeLimit { buy_to: Some(8), sell_to: Some(20) });
    let mut data = serde_json::to_value(&state).unwrap();
    let restored: traders::TradeState = serde_json::from_value(data.clone()).unwrap();
    assert_eq!(restored.limits["minecraft:wheat"].buy_to, Some(8));
    data.as_object_mut().unwrap().remove("limits");
    let old: traders::TradeState = serde_json::from_value(data).unwrap();
    assert!(old.limits.is_empty());
}

#[test]
fn colonist_exchange_respects_reserved_stock() {
    let mut m = M::default();
    let mut camp = camp_with(3, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    let offer = car.offers[0].clone();
    camp.trade.limits.insert(offer.item.clone(), traders::TradeLimit { buy_to: Some(offer.lot), sell_to: None });
    camp.reserve(STOCK, SILVER, 2_000);
    let stock = m.containers.clone();
    assert!(!camp.colonist_exchange(&mut m, car.uuid, &offer.item, offer.lot, true, 0));
    assert_eq!(camp.trade.caravan.as_ref(), Some(&car));
    assert_eq!(m.containers, stock);
}

#[test]
fn buying_pays_silver_and_stocks_the_pile() {
    let mut m = M::default();
    let mut camp = camp_with(3, 2000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let offer = camp.trade.caravan.as_ref().unwrap().offers[0].clone();
    let price = traders::buy_price(&offer.item, offer.lot, camp.social_level()).unwrap();
    assert!(camp.trade_act(&Act::Buy(0), false, m.time));
    assert_eq!(camp.trade.caravan.as_ref().unwrap().offers[0].left, offer.left - 1);
    // The moves happen at the next pass.
    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!(silver(&m), 2_000 - price);
    assert_eq!(stock_of(&m, &offer.item), offer.lot);
    assert!(camp.trade.caravan.as_ref().unwrap().purse >= price);
}

#[test]
fn buying_without_the_silver_changes_nothing() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    arrived(&mut camp, &mut m, Tr::Exotic);
    assert!(!camp.trade_act(&Act::Buy(0), false, m.time));
    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!(silver(&m), 0);
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("does not hold")));
}

#[test]
fn selling_takes_goods_and_pays_in_silver_within_the_traders_purse() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ingot", 40);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let purse = camp.trade.caravan.as_ref().unwrap().purse;
    let level = camp.social_level();
    let n = traders::sell_lot("minecraft:iron_ingot");
    let price = traders::sell_price("minecraft:iron_ingot", n, level).unwrap();
    assert!(price >= 1);
    assert!(camp.trade_act(&Act::Sell("minecraft:iron_ingot".into()), false, m.time));
    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!(stock_of(&m, "minecraft:iron_ingot"), 40 - n);
    assert_eq!(silver(&m), price);
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, purse - price);
    // A right click sells it all, until the purse runs out.
    camp.trade.caravan.as_mut().unwrap().purse = 3;
    assert!(!camp.trade_act(&Act::Sell("minecraft:iron_ingot".into()), true, m.time));
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("can't pay")));
}

#[test]
fn something_worth_less_than_one_silver_is_refused() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:cobblestone", 1);
    arrived(&mut camp, &mut m, Tr::Bulk);
    assert!(!camp.trade_act(&Act::Sell("minecraft:cobblestone".into()), false, m.time));
    assert_eq!(stock_of(&m, "minecraft:cobblestone"), 1);
}

#[test]
fn a_better_talker_gets_better_prices() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    assert_eq!(camp.social_level(), 1);
    camp.colonists[1].xp.0[Work::Farm.index()] = people::xp_for(10);
    let better = camp.social_level();
    assert!(better > 1);
    assert!(traders::sell_price("minecraft:iron_sword", 1, better) >= traders::sell_price("minecraft:iron_sword", 1, 1));
    assert_eq!(camp.talker().unwrap().0, "C1");
}

#[test]
fn the_caravan_leaves_after_its_stay_and_takes_its_people_away() {
    let mut m = M::default();
    let mut camp = camp_with(3, 500, &mut m);
    arrived(&mut camp, &mut m, Tr::Combat);
    let uuid = camp.trade.caravan.as_ref().unwrap().uuid;
    let escorts: Vec<u128> = camp.trade.guests.iter().map(|g| g.uuid).collect();
    assert!(!escorts.is_empty() && escorts.iter().all(|e| m.guests.contains_key(e)));
    m.time = camp.trade.caravan.as_ref().unwrap().leaves;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.trade.caravan.is_none()), "left");
    assert!(m.removed.contains(&uuid), "the trader's entity is gone");
    assert!(escorts.iter().all(|e| m.removed.contains(e)), "so are the guards");
    assert!(camp.trade.guests.is_empty());
    // No trade with nobody there.
    assert!(!camp.trade_act(&Act::Buy(0), false, m.time));
}

#[test]
fn the_schedule_brings_the_first_caravan_after_five_days_and_a_second_six_days_later() {
    let mut m = M::default();
    m.stride = 600;
    let mut camp = camp_with(3, 0, &mut m);
    let mut came: Vec<u64> = Vec::new();
    let mut last = false;
    for _ in 0..(40 * 40) {
        camp.tick(&mut m);
        // The tax collector comes by its own event (#453), not by this schedule.
        let here = camp.trade.caravan.as_ref().is_some_and(|c| c.kind != Tr::TaxCollector);
        if here && !last {
            came.push(m.time);
        }
        last = here;
        m.advance();
        if came.len() >= 3 {
            break;
        }
    }
    assert!(came.len() >= 2, "two caravans in forty days: {came:?}");
    assert!(came[0] >= 5 * traders::DAY, "none in the first five days: {}", came[0]);
    assert!(came[1] - came[0] >= 6 * traders::DAY - traders::DAY, "six or more days apart: {came:?}");
}

#[test]
fn killing_the_trader_ends_the_caravan() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let uuid = camp.trade.caravan.as_ref().unwrap().uuid;
    assert!(camp.guest_lost(uuid));
    assert!(camp.trade.caravan.is_none());
    run(&mut camp, &mut m, 3, |_, _| false);
    assert!(camp.trade.guests.is_empty(), "the guards went too");
    assert!(!camp.guest_lost(uuid));
}

// ---------------------------------------------------------------- slavers and hirelings

#[test]
fn a_slavers_captive_goes_to_a_free_cell_where_the_warden_can_recruit_them() {
    let mut m = M::default();
    let mut camp = camp_with(3, 3000, &mut m);
    with_prison(&mut camp);
    arrived(&mut camp, &mut m, Tr::Slaver);
    let cap = camp.trade.caravan.as_ref().unwrap().captives[0].clone();
    assert!(camp.trade_act(&Act::Captive(0), false, m.time));
    run(&mut camp, &mut m, 3, |c, _| !c.prisoners().is_empty());
    let prisoners = camp.prisoners();
    assert_eq!(prisoners.len(), 1, "locked in");
    let p = camp.colonists[prisoners[0]].prisoner.clone().unwrap();
    assert_eq!(p.kind, cap.kind);
    assert_eq!(m.jailed.len(), 1);
    assert_eq!(p.order, prison::Order::ReduceResistance);
    let id = camp.colonists[prisoners[0]].id;
    assert!(camp.set_prisoner_order(id, prison::Order::Recruit), "the jail's recruit path");
    assert_eq!(silver(&m), 3_000 - cap.price);
    assert!(camp.trade.caravan.as_ref().unwrap().captives.iter().all(|c| c.name != cap.name));
}

#[test]
fn a_captive_needs_a_free_cell() {
    let mut m = M::default();
    let mut camp = camp_with(3, 3000, &mut m);
    arrived(&mut camp, &mut m, Tr::Slaver);
    assert!(!camp.trade_act(&Act::Captive(0), false, m.time), "no prison at all");
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("No free prison cell")));
    // Only a slaver sells captives.
    let mut m2 = M::default();
    let mut camp2 = camp_with(3, 3000, &mut m2);
    with_prison(&mut camp2);
    arrived(&mut camp2, &mut m2, Tr::Bulk);
    assert!(!camp2.trade_act(&Act::Captive(0), false, m2.time));
}

#[test]
fn a_hireling_joins_for_a_fee_with_the_skill_they_came_with() {
    let mut m = M::default();
    let mut camp = camp_with(3, 1000, &mut m);
    let edge = camp.edge_spot(&m, 1).unwrap();
    let g = events::hireable(&camp, &mut m, 0, edge, false, 424_242).unwrap();
    let Role::Hireable { skill, level, fee, .. } = g.role.clone() else { panic!() };
    let uuid = g.uuid;
    camp.trade.guests.push(g);
    camp.tick(&mut m);
    let ok = camp.trade_act(&Act::Hire(uuid), false, m.time);
    assert!(ok, "{:?} stock {:?}", camp.rt.jail.notes.last().map(|l| l.to_english()), camp.rt.trade.stock);
    let c = camp.colonists.iter().find(|c| c.uuid == uuid).expect("on the roster").clone();
    assert_eq!(c.skill(skill), level, "keeps their skill");
    assert!(camp.trade.guests.iter().all(|g| g.uuid != uuid));
    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!(silver(&m), 1_000 - fee);
    assert_eq!(m.named[&uuid], c.name.clone(), "the entity got the plain name");
}

#[test]
fn hiring_needs_the_fee_and_room() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    let edge = camp.edge_spot(&m, 1).unwrap();
    let g = events::hireable(&camp, &mut m, 0, edge, false, 7).unwrap();
    let uuid = g.uuid;
    camp.trade.guests.push(g);
    camp.tick(&mut m);
    assert!(!camp.trade_act(&Act::Hire(uuid), false, m.time), "no silver");
    assert_eq!(camp.colonists.len(), 3);
    // A full camp refuses even a free hire.
    let cap = camp.cap();
    for k in 0..cap {
        let _ = camp.recruit(500 + k as u128, &format!("X{k}"), 0);
    }
    assert!(!camp.trade_act(&Act::Hire(uuid), false, m.time));
}

#[test]
fn a_tavern_visitor_joins_free_after_a_days_stay() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    assert!(!camp.event_ok(Ev::Visitor, 0), "no tavern, no visitors");
    tavern(&mut camp);
    assert!(camp.tavern_spot().is_some());
    assert!(camp.event_ok(Ev::Visitor, 0));
    camp.rt.trade.force_event = Some(Ev::Visitor);
    assert!(run(&mut camp, &mut m, 100, |c, _| c.trade.guests.iter().any(|g| g.stay_from.is_some())), "walked to the tavern");
    let g = camp.trade.guests[0].clone();
    assert!(matches!(g.role, Role::Hireable { tavern: true, .. }));
    assert!(!events::stay_done(&g, m.time), "too early");
    // Without the fee and without a stay: refused.
    assert!(!camp.trade_act(&Act::Hire(g.uuid), false, m.time));
    // A day later: free, and told.
    m.time = g.stay_from.unwrap() + events::TAVERN_STAY;
    run(&mut camp, &mut m, 3, |_, _| false);
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("would join you free")));
    assert!(camp.trade_act(&Act::Hire(g.uuid), false, m.time));
    assert!(camp.colonists.iter().any(|c| c.uuid == g.uuid));
    assert_eq!(camp.trade.guests.len(), 0);
}

#[test]
fn a_visitor_nobody_hires_leaves() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    tavern(&mut camp);
    camp.rt.trade.force_event = Some(Ev::Visitor);
    assert!(run(&mut camp, &mut m, 100, |c, _| !c.trade.guests.is_empty()));
    let uuid = camp.trade.guests[0].uuid;
    m.time = camp.trade.guests[0].leaves;
    assert!(run(&mut camp, &mut m, 600, |c, _| c.trade.guests.is_empty()));
    assert!(m.removed.contains(&uuid));
}

// ---------------------------------------------------------------- events

#[test]
fn no_random_event_in_the_first_days_and_the_same_seed_gives_the_same_events() {
    let run_one = || {
        let mut m = M::default();
        m.stride = 600;
        let mut camp = camp_with(3, 0, &mut m);
        let mut first = None;
        for _ in 0..(12 * 40) {
            camp.tick(&mut m);
            if first.is_none() && (camp.trade.events.count > 0 || !camp.trade.guests.is_empty()) {
                first = Some(m.time);
            }
            m.advance();
        }
        (first, camp.trade.events.count, camp.trade.events.next_at)
    };
    let a = run_one();
    assert!(a.0.is_none_or(|t| t >= events::FIRST_EVENT_DAY * traders::DAY), "first event {:?}", a.0);
    assert!(a.1 >= 1, "an event came in twelve days: {a:?}");
    assert_eq!(a, run_one(), "seeded");
}

#[test]
fn an_event_has_a_cooldown() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    assert!(camp.event_ok(Ev::Wanderer, 0));
    camp.rt.trade.force_event = Some(Ev::Wanderer);
    camp.tick(&mut m);
    assert_eq!(camp.trade.events.last.get("wanderer"), Some(&m.time));
    assert!(!camp.event_ok(Ev::Wanderer, m.time + 2 * traders::DAY), "cooling down");
    assert!(camp.event_ok(Ev::Wanderer, m.time + 4 * traders::DAY) || !camp.trade.guests.is_empty());
    for k in Ev::ALL {
        assert!(k.cooldown() >= 3 * traders::DAY);
        assert_eq!(Ev::parse(k.key()), Some(k));
    }
}

#[test]
fn a_wanderer_walks_in_and_joins_with_their_skill() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Wanderer);
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists.len() == 4), "joined");
    let c = camp.colonists.last().unwrap().clone();
    assert!(c.xp.0.iter().any(|x| *x > 0), "with a skill");
    assert!(camp.trade.guests.is_empty());
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("joined the camp")));
    run(&mut camp, &mut m, 2, |_, _| false);
    assert_eq!(m.named[&c.uuid], c.name);
}

#[test]
fn a_wanderer_finding_the_camp_full_moves_on() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Wanderer);
    camp.tick(&mut m);
    let cap = camp.cap();
    for k in 0..cap {
        let _ = camp.recruit(500 + k as u128, &format!("X{k}"), 0);
    }
    let uuid = camp.trade.guests[0].uuid;
    assert!(run(&mut camp, &mut m, 800, |c, _| c.trade.guests.is_empty()), "moved on");
    assert!(m.removed.contains(&uuid));
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("camp full")));
}

#[test]
fn a_refugee_is_chased_by_raiders_shelters_and_joins() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Refugee);
    camp.tick(&mut m);
    assert!((2..=4).contains(&m.raiders.len()), "raiders behind them: {}", m.raiders.len());
    let uuid = camp.trade.guests[0].uuid;
    // The raiders are near: no shelter yet.
    m.creatures.push(Creature { handle: 1, kind: "minecraft:pillager".into(), pos: [3.0, 64.0, 3.0], hostile: true, can_breed: false, woolly: false, ..Default::default() });
    run(&mut camp, &mut m, 60, |_, _| false);
    assert!(matches!(camp.trade.guests[0].role, Role::Refugee { sheltered: None, .. }), "still chased");
    // The guards beat them: safe, then they ask to join.
    m.creatures.clear();
    assert!(run(&mut camp, &mut m, 200, |c, _| c.trade.guests.is_empty()), "joined after sheltering");
    assert!(camp.colonists.iter().any(|c| c.uuid == uuid));
    let notes: Vec<String> = camp.rt.jail.notes.iter().map(|l| l.to_english()).collect();
    assert!(notes.iter().any(|n| n.contains("is safe")) && notes.iter().any(|n| n.contains("thanks the camp")), "{notes:?}");
}

#[test]
fn a_refugee_the_raiders_kill_is_mourned() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Refugee);
    camp.tick(&mut m);
    let uuid = camp.trade.guests[0].uuid;
    assert!(camp.guest_lost(uuid));
    assert!(camp.trade.guests.is_empty());
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("was killed")));
}

#[test]
fn a_crash_survivor_is_carried_to_a_bed_and_may_join() {
    let mut m = M::default();
    m.bed = true;
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Crash);
    camp.tick(&mut m);
    assert!(camp.trade.guests.iter().any(|g| matches!(g.role, Role::Survivor { rescue: Rescue::Down, .. })));
    let uuid = camp.trade.guests[0].uuid;
    assert!(!m.walk.contains_key(&uuid), "downed: they don't walk");
    // Someone is sent, carries them, lays them in the bed.
    assert!(run(&mut camp, &mut m, 300, |c, _| matches!(c.trade.guests.first().map(|g| &g.role), Some(Role::Survivor { rescue: Rescue::Resting { .. }, .. }))), "rescued");
    let at = m.guests[&uuid];
    assert!((at[0] - 5.5).abs() < 1.5 && (at[2] - 5.5).abs() < 1.5, "in the bed: {at:?}");
    assert!(camp.colonists.iter().all(|c| !matches!(c.duty, Some(Duty::Rescue { .. }))), "the carrier is free again");
    // After the rest they decide: join or thank and go.
    let healed = camp.trade.guests[0].clone();
    let Role::Survivor { rescue: Rescue::Resting { since, .. }, .. } = healed.role else { panic!() };
    m.time = since + events::HEAL_FOR;
    assert!(run(&mut camp, &mut m, 600, |c, _| c.trade.guests.is_empty()), "decided");
    let notes: Vec<String> = camp.rt.jail.notes.iter().map(|l| l.to_english()).collect();
    assert!(notes.iter().any(|n| n.contains("lies in a bed")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("asks to stay") || n.contains("moves on")), "{notes:?}");
}

/// B-4: the carried and healed survivor who asks to stay feels "Rescued".
#[test]
fn a_survivor_who_joins_after_the_rescue_feels_rescued() {
    let mut joined = 0;
    for n in 3..6 {
        let mut m = M::default();
        m.bed = true;
        let mut camp = camp_with(n, 0, &mut m);
        camp.rt.trade.force_event = Some(Ev::Crash);
        camp.tick(&mut m);
        assert!(run(&mut camp, &mut m, 300, |c, _| matches!(c.trade.guests.first().map(|g| &g.role), Some(Role::Survivor { rescue: Rescue::Resting { .. }, .. }))), "rescued");
        let Some(Role::Survivor { rescue: Rescue::Resting { since, .. }, .. }) = camp.trade.guests.first().map(|g| g.role.clone()) else { panic!() };
        m.time = since + events::HEAL_FOR;
        assert!(run(&mut camp, &mut m, 600, |c, _| c.trade.guests.is_empty()), "decided");
        if camp.colonists.len() > n {
            joined += 1;
            let c = camp.colonists.last().unwrap();
            assert!(c.thoughts.list.iter().any(|t| t.key == "rescued"), "the survivor who joined feels rescued");
        }
    }
    assert!(joined > 0, "some survivor joined, so the thought was checked");
}

#[test]
fn a_survivor_with_no_bed_waits_and_dies_after_two_days() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Crash);
    camp.tick(&mut m);
    let uuid = camp.trade.guests[0].uuid;
    run(&mut camp, &mut m, 30, |_, _| false);
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("No free bed")));
    assert!(camp.colonists.iter().all(|c| c.duty.is_none()), "nobody sent without a bed");
    m.time = camp.trade.guests[0].leaves;
    assert!(run(&mut camp, &mut m, 10, |c, _| c.trade.guests.is_empty()));
    assert!(m.removed.contains(&uuid));
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("died")));
}

#[test]
fn a_survivor_can_be_captured_into_a_cell_instead() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    with_prison(&mut camp);
    camp.rt.trade.force_event = Some(Ev::Crash);
    camp.tick(&mut m);
    assert_eq!(camp.set_survivor_capture(true), 1);
    assert!(run(&mut camp, &mut m, 400, |c, _| !c.prisoners().is_empty()), "locked up");
    assert!(camp.trade.guests.is_empty());
    assert_eq!(m.jailed.len(), 1);
    let p = camp.colonists[camp.prisoners()[0]].prisoner.clone().unwrap();
    assert!(p.kind.guilty() == false);
    assert_eq!(camp.set_survivor_capture(false), 0, "nobody downed any more");
}

#[test]
fn the_carrier_gives_up_when_the_bed_goes_away() {
    let mut m = M::default();
    m.bed = true;
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Crash);
    camp.tick(&mut m);
    run(&mut camp, &mut m, 8, |c, _| c.colonists.iter().any(|c| c.duty.is_some()));
    m.bed = false;
    run(&mut camp, &mut m, 400, |_, _| false);
    assert!(camp.colonists.iter().all(|c| c.duty.is_none()), "free again");
    assert!(camp.trade.guests.iter().all(|g| matches!(g.role, Role::Survivor { rescue: Rescue::Down | Rescue::Carried, .. })));
}

#[test]
fn guests_who_vanish_are_dropped() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.rt.trade.force_event = Some(Ev::Wanderer);
    camp.tick(&mut m);
    let uuid = camp.trade.guests[0].uuid;
    m.guests.remove(&uuid);
    assert!(run(&mut camp, &mut m, 200, |c, _| c.trade.guests.is_empty()));
}

#[test]
fn the_trade_state_survives_a_save() {
    let mut m = M::default();
    let mut camp = camp_with(3, 500, &mut m);
    arrived(&mut camp, &mut m, Tr::Slaver);
    camp.trade.guests.push(Guest { uuid: 9, name: "Ivo".into(), role: Role::Survivor { skill: Work::Farm, level: 3, rescue: Rescue::Resting { since: 5, bed: [1, 2, 3] }, capture: true }, ..Guest::default() });
    let json = serde_json::to_string(&camp).unwrap();
    let back: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(back.trade.caravan, camp.trade.caravan);
    assert_eq!(back.trade.guests, camp.trade.guests);
    assert_eq!(back.factions, camp.factions);
    // An old save has none of it.
    let old = json.replace("\"trade\":", "\"zz\":");
    let back: Camp = serde_json::from_str(&old).unwrap();
    assert_eq!(back.trade.legacy_goodwill, 50);
    assert!(back.trade.caravan.is_none());
}

#[test]
fn the_trade_page_lists_goods_hirelings_and_what_the_colony_can_sell() {
    let mut m = M::default();
    let mut camp = camp_with(3, 800, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ingot", 20);
    arrived(&mut camp, &mut m, Tr::Slaver);
    run(&mut camp, &mut m, 2, |_, _| false);
    let (_, page) = crate::core::ui::build::view(&camp, screens::Screen::Trade, camp.owner, &screens::Live::default(), 0).unwrap();
    let clicks: Vec<_> = page.clicks().filter_map(|c| if let screens::Click::Trade(a) = c { Some(a.clone()) } else { None }).collect();
    let first_offer = camp.trade.caravan.as_ref().unwrap().offers[0].item.clone();
    assert!(clicks.iter().any(|a| matches!(a, Act::AdjustItem { item, .. } if *item == first_offer)), "the trader's goods");
    assert!(clicks.iter().any(|a| matches!(a, Act::ToggleCaptive(0))), "the slaver's captives");
    assert!(clicks.iter().any(|a| matches!(a, Act::AdjustItem { item, .. } if item == "minecraft:iron_ingot")), "what the colony can sell");
    assert!(!clicks.iter().any(|a| matches!(a, Act::AdjustItem { item, .. } if item == SILVER)), "silver is the currency, not goods");
    assert!(clicks.iter().any(|a| matches!(a, Act::Accept)), "accept button");
    assert!(clicks.iter().any(|a| matches!(a, Act::Reset)), "reset button");
    // A click through the screen's own `apply` adjusts cart and accepts the trade.
    let before = camp.trader_item_count(&first_offer);
    let next = screens::apply(&mut camp, screens::Screen::Trade, &screens::Click::Trade(Act::AdjustItem { item: first_offer.clone(), delta: 1 }), false);
    assert_eq!(next, Some(screens::Screen::Trade));
    assert_eq!(camp.rt.trade.cart.item_qty(&first_offer), 1);
    let next = screens::apply(&mut camp, screens::Screen::Trade, &screens::Click::Trade(Act::Accept), false);
    assert_eq!(next, Some(screens::Screen::Trade));
    assert_eq!(camp.trader_item_count(&first_offer), before - 1);
}

#[test]
fn debug_names_parse() {
    for k in Tr::ALL {
        assert_eq!(Tr::parse(&k.key().to_uppercase()), Some(k));
    }
    assert_eq!(Tr::parse("nope"), None);
    assert_eq!(Ev::parse("crash"), Some(Ev::Crash));
    assert!(events::kinds_line().to_english().contains("refugee"));
}

// ---------------------------------------------------------------- FACTIONS-EVO F2

fn goodwill(camp: &Camp, id: u8) -> f32 {
    camp.factions.get(id).unwrap().goodwill
}

fn crash(camp: &mut Camp, m: &mut M) -> (u128, u8) {
    m.advance();
    camp.rt.trade.force_event = Some(Ev::Crash);
    camp.tick(m);
    let g = camp.trade.guests.iter().find(|g| matches!(g.role, Role::Survivor { .. })).unwrap();
    (g.uuid, g.faction.expect("a survivor has a faction"))
}

#[test]
fn a_caravan_belongs_to_a_friendly_faction_and_so_do_its_people() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.tick(&mut m);
    arrived(&mut camp, &mut m, Tr::Combat);
    let car = camp.trade.caravan.as_ref().unwrap();
    assert_eq!(car.faction, FactionKind::RoughUnion.slot(), "only the rough union sends combat traders here");
    assert!(camp.trade.guests.iter().all(|g| g.faction == Some(car.faction)));
    for roll in 0..60 {
        let id = camp.factions.pick_friendly(roll, 2).unwrap();
        assert_ne!(camp.factions.get(id).unwrap().status, Status::Hostile);
    }
}

#[test]
fn every_five_hundred_silver_traded_is_a_point() {
    let mut m = M::default();
    let mut camp = camp_with(3, 20_000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    run(&mut camp, &mut m, 3, |_, _| false);
    let faction = camp.trade.caravan.as_ref().unwrap().faction;
    let before = goodwill(&camp, faction);
    let mut spent = 0;
    for i in 0..camp.trade.caravan.as_ref().unwrap().offers.len() {
        let have = camp.rt.trade.stock[SILVER];
        while camp.trade_act(&Act::Buy(i), false, m.time) {}
        spent += have - camp.rt.trade.stock[SILVER];
    }
    assert!(spent >= 500, "{spent}");
    assert!(goodwill(&camp, faction) - before >= (spent / 500) as f32, "{spent}");
}

#[test]
fn a_killed_trader_costs_the_killers_camps_twenty() {
    let mut m = M::default();
    let mut camps = vec![camp_with(3, 0, &mut m)];
    camps.push(Camp::new(7, "Second", [900, 64, 0]));
    camps.push(Camp::new(99, "Other", [-900, 64, 0]));
    camps[0].tick(&mut m);
    for k in 1..3 {
        camps[k].factions = camps[0].factions.clone();
    }
    arrived(&mut camps[0], &mut m, Tr::Bulk);
    let (uuid, faction) = camps[0].trade.caravan.as_ref().map(|c| (c.uuid, c.faction)).unwrap();
    camps[0].factions.set(faction, 0.0);
    camps[1].factions.set(faction, 0.0);
    camps[2].factions.set(faction, 0.0);
    goodwill::member_killed(&mut camps, uuid, Killer::Player(7), m.time);
    assert!(goodwill(&camps[0], faction) < -19.0 && goodwill(&camps[1], faction) < -19.0);
    assert_eq!(goodwill(&camps[2], faction), 0.0);
}

#[test]
fn only_an_allied_visitors_death_costs_goodwill() {
    let mut m = M::default();
    let mut camps = vec![camp_with(3, 0, &mut m)];
    let colonist = camps[0].colonists[0].uuid;
    camps[0].tick(&mut m);
    let (uuid, faction) = crash(&mut camps[0], &mut m);
    camps[0].factions.set(faction, 10.0);
    goodwill::member_killed(&mut camps, uuid, Killer::Colonist(colonist), m.time);
    assert_eq!(goodwill(&camps[0], faction), 10.0);
    camps[0].factions.set(faction, 90.0);
    goodwill::member_killed(&mut camps, uuid, Killer::Colonist(colonist), m.time);
    assert!(goodwill(&camps[0], faction) < 86.0);
}

#[test]
fn a_survivor_sent_home_healed_is_worth_sixteen() {
    let mut m = M::default();
    m.bed = true;
    let mut camp = camp_with(3, 0, &mut m);
    camp.tick(&mut m);
    let (_, faction) = crash(&mut camp, &mut m);
    assert_eq!(camp.send_home(), 1);
    assert!(run(&mut camp, &mut m, 300, |c, _| matches!(c.trade.guests.first().map(|g| &g.role), Some(Role::Survivor { rescue: Rescue::Resting { .. }, .. }))));
    let before = goodwill(&camp, faction);
    let Role::Survivor { rescue: Rescue::Resting { since, .. }, .. } = camp.trade.guests[0].role else { panic!() };
    m.time = since + events::HEAL_FOR;
    assert!(run(&mut camp, &mut m, 600, |c, _| c.trade.guests.is_empty()));
    assert!(goodwill(&camp, faction) - before > 15.0);
    assert_eq!(camp.colonists.len(), 3, "sent home, not recruited");
}

#[test]
fn stripping_a_downed_survivor_drops_their_clothes_once_and_costs_forty() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.tick(&mut m);
    let (uuid, faction) = crash(&mut camp, &mut m);
    let at = block_of(m.guests[&uuid]);
    let before = goodwill(&camp, faction);
    let who = camp.downed_member_near(&m, at, 8).unwrap();
    let now = m.time;
    assert_eq!(camp.strip_member(&mut m, who, now).map(|s| s.1), Some(faction));
    assert_eq!(m.dropped.len(), 2);
    assert!(goodwill(&camp, faction) - before < -39.0);
    assert_eq!(camp.downed_member_near(&m, at, 8), None);
}

#[test]
fn stripping_a_prisoner_twice_only_applies_once() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    with_prison(&mut camp);
    camp.tick(&mut m);
    let faction = FactionKind::CivilGuild.slot();
    let cot = camp.jail_cells()[0].cot;
    let id = camp.add_prisoner_of(556, "Bea", prison::Kind::Innocent, Some(faction), cot, m.time);
    m.pos.insert(id, [cot[0] as f64 + 0.5, cot[1] as f64, cot[2] as f64 + 0.5]);
    camp.factions.set(faction, 50.0);
    let now = m.time;
    assert_eq!(camp.strip_member(&mut m, goodwill::Downed::Prisoner(id), now).map(|s| s.1), Some(faction));
    let drops_after_first = m.dropped.len();
    let gw_after_first = goodwill(&camp, faction);
    assert!(gw_after_first <= 10.0);
    assert_eq!(camp.strip_member(&mut m, goodwill::Downed::Prisoner(id), now), None);
    assert_eq!(m.dropped.len(), drops_after_first);
    assert_eq!(goodwill(&camp, faction), gw_after_first);
}

#[test]
fn executing_a_prisoner_of_a_friendly_faction_costs_twenty() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    with_prison(&mut camp);
    camp.tick(&mut m);
    let faction = FactionKind::CivilGuild.slot();
    let cot = camp.jail_cells()[0].cot;
    let id = camp.add_prisoner_of(555, "Ann", prison::Kind::Innocent, Some(faction), cot, m.time);
    camp.factions.set(faction, 20.0);
    camp.colonists.iter_mut().find(|c| c.id == id).unwrap().prisoner.as_mut().unwrap().order = prison::Order::Execute;
    assert!(run(&mut camp, &mut m, 5, |c, _| c.colonists.len() == 3));
    assert!(goodwill(&camp, faction) < 1.0);
}

#[test]
fn a_stranger_in_a_cell_angers_nobody() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    camp.tick(&mut m);
    let before = camp.factions.clone();
    let id = camp.add_stranger(556, "Wim", [1, 64, 1], m.time);
    assert_eq!(camp.colonists.iter().find(|c| c.id == id).unwrap().prisoner.as_ref().unwrap().faction_id(), None);
    assert_eq!(camp.factions, before);
}

#[test]
fn a_gift_takes_silver_and_leaves_emeralds_in_the_stockpile() {
    let mut m = M::default();
    let mut camp = camp_with(3, 400, &mut m);
    camp.tick(&mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), EMERALD, 50);
    let guild = FactionKind::CivilGuild.slot();
    let now = m.time;
    assert!(camp.send_gift(&mut m, guild, 401, now).is_err(), "emeralds don't count");
    assert!(camp.send_gift(&mut m, FactionKind::Pirates.slot(), 40, now).is_err());
    assert!(camp.send_gift(&mut m, guild, 400, now).unwrap() > 0.0);
    assert_eq!(silver(&m), 0);
    assert_eq!(stock_of(&m, EMERALD), 50);
}

#[test]
fn a_called_caravan_costs_fifteen_and_comes_within_a_day() {
    let mut m = M::default();
    m.stride = 600;
    let mut camp = camp_with(3, 0, &mut m);
    camp.tick(&mut m);
    let guild = FactionKind::CivilGuild.slot();
    let before = goodwill(&camp, guild);
    let asked = m.time;
    camp.call_caravan(guild, asked).unwrap();
    assert!(goodwill(&camp, guild) - before < -14.0);
    assert!(camp.call_caravan(FactionKind::CivilSettlement.slot(), asked).is_err(), "one at a time");
    assert!(run(&mut camp, &mut m, 60, |c, _| c.trade.caravan.is_some()));
    assert!(m.time <= asked + traders::DAY + 600);
    assert_eq!(camp.trade.caravan.as_ref().unwrap().faction, guild);
    assert!(camp.trade.called.is_none());
}

#[test]
fn an_evolution_day_counts_free_colonists_workers_and_stock_wealth() {
    let mut m = M::default();
    let mut camp = camp_with(2, 1000, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:diamond", 100);
    camp.colonists[0].hired = Some(Work::ALL[0]);
    camp.rt.stockpiles = vec![STOCK];
    assert_eq!(super::evolution::camp_day(&camp, &m), (2.0 + 1200.0 / 100.0, 1));
}

#[test]
fn stray_settler_adoption_inside_outside_and_nearest_claim() {
    use super::strays::{self, Stray, StrayKind};
    let mut m = M::default();
    let mut near = Camp::new(1, "Near", [0, 64, 0]);
    near.claim_radius = 4;
    let mut far = Camp::new(2, "Far", [32, 64, 0]);
    far.claim_radius = 4;
    let mut camps = vec![far, near];
    m.guests.insert(101, [4.5, 64.0, 0.5]);
    m.guests.insert(102, [500.5, 64.0, 500.5]);
    m.guests.insert(103, [4.5, 64.0, 0.5]);
    let mut list = vec![
        Stray { uuid: 101, name: "Bob".into(), what: StrayKind::Settler { skill: Work::Research, level: 6 }, dimension: "minecraft:overworld".into(), named: false },
        Stray { uuid: 102, name: "Out".into(), what: StrayKind::Settler { skill: Work::Farm, level: 2 }, dimension: "minecraft:overworld".into(), named: false },
        Stray { uuid: 103, name: "Nether".into(), what: StrayKind::Settler { skill: Work::Smith, level: 4 }, dimension: "minecraft:the_nether".into(), named: false },
        Stray { uuid: 104, name: "Unloaded".into(), what: StrayKind::Settler { skill: Work::Cook, level: 2 }, dimension: "minecraft:overworld".into(), named: false },
    ];
    assert_eq!(strays::adopt(&mut list, &mut camps, &mut m, 100), 1);
    assert_eq!(list.iter().map(|s| s.uuid).collect::<Vec<_>>(), vec![102, 103, 104]);
    assert!(camps[0].trade.guests.is_empty(), "farther overlapping claim did not win");
    assert_eq!(camps[1].trade.guests.len(), 1, "nearest claim won");
    assert_eq!(camps[1].trade.guests[0].name, "Bob");
    assert_eq!(camps[1].trade.guests[0].role, Role::Settler { skill: Work::Research, level: 6 });
}

#[test]
fn empty_camp_adopts_settler_and_hires_free() {
    use super::strays::{self, Stray, StrayKind};
    let mut m = M::default();
    let mut camps = vec![Camp::new(1, "Hall", [0, 64, 0])];
    assert!(camps[0].colonists.is_empty());
    m.guests.insert(201, [2.5, 64.0, 2.5]);
    let mut list = vec![Stray { uuid: 201, name: "Mira".into(), what: StrayKind::Settler { skill: Work::Build, level: 4 }, dimension: "minecraft:overworld".into(), named: false }];
    assert_eq!(strays::adopt(&mut list, &mut camps, &mut m, 50), 1);
    assert!(list.is_empty());
    assert_eq!(camps[0].trade.guests.len(), 1);
    assert!(camps[0].trade_act(&Act::Hire(201), false, 60));
    assert!(camps[0].trade.guests.is_empty());
    assert_eq!(camps[0].colonists.len(), 1);
    assert_eq!(camps[0].colonists[0].name, "Mira");
    assert_eq!(camps[0].colonists[0].xp.0[Work::Build.index()], super::people::xp_for(4));
}

#[test]
fn settler_unloaded_for_600_scans_is_still_listed_and_never_expires() {
    let mut m = M::default();
    let mut camp = camp_with(1, 0, &mut m);
    camp.trade.guests.push(Guest {
        uuid: 301,
        name: "Bram".into(),
        role: Role::Settler { skill: Work::Farm, level: 4 },
        arrived: 0,
        leaves: 100,
        edge: [0, 64, 0],
        ..Guest::default()
    });
    for _ in 0..600 {
        m.time += traders::SCAN;
        let t = m.time;
        camp.trade_tick(&mut m, t);
    }
    assert_eq!(camp.trade.guests.len(), 1);
    assert_eq!(camp.trade.guests[0].uuid, 301);
    assert!(!camp.trade.guests[0].leaving);
}

#[test]
fn cured_guest_never_leaves_and_walks_home_outside_claim() {
    let mut m = M::default();
    let mut camp = camp_with(1, 0, &mut m);
    camp.hall = Some([0, 64, 0]);
    m.guests.insert(302, [200.5, 64.0, 200.5]);
    camp.trade.guests.push(Guest {
        uuid: 302,
        name: "CuredOne".into(),
        role: Role::Cured,
        arrived: 0,
        leaves: 10,
        edge: [200, 64, 200],
        ..Guest::default()
    });
    m.time = 100;
    let t = m.time;
    camp.trade_tick(&mut m, t);
    assert_eq!(camp.trade.guests.len(), 1);
    assert_eq!(m.walk.get(&302), Some(&[0, 64, 0]));
    m.guests.remove(&302);
    for _ in 0..100 {
        m.time += traders::SCAN;
        let t = m.time;
        camp.trade_tick(&mut m, t);
    }
    assert_eq!(camp.trade.guests.len(), 1);
}

#[test]
fn stray_trader_starts_bulk_caravan_or_joins_as_escort() {
    use super::strays::{self, Stray, StrayKind};
    let mut m = M::default();
    let empty = Camp::new(1, "Empty", [0, 64, 0]);
    let active = camp_with(1, 500, &mut m);
    let mut camps = vec![empty, active];
    // Near the empty camp only: stays a stray.
    m.guests.insert(401, [5.5, 64.0, 5.5]);
    // Far from the active camp (>128 blocks): stays a stray.
    m.guests.insert(402, [300.5, 64.0, 300.5]);
    let mut list = vec![
        Stray { uuid: 401, name: "Solo".into(), what: StrayKind::Trader, dimension: "minecraft:overworld".into(), named: false },
        Stray { uuid: 402, name: "Far".into(), what: StrayKind::Trader, dimension: "minecraft:overworld".into(), named: false },
    ];
    assert_eq!(strays::adopt(&mut list, &mut camps[..1], &mut m, 100), 0, "empty camp does not adopt trader");
    assert_eq!(strays::adopt(&mut list[1..].to_vec(), &mut camps[1..], &mut m, 100), 0, "trader beyond 128 blocks stays stray");
    // Now two traders near the active camp: first becomes Bulk lead, second joins as Escort.
    m.guests.insert(403, [15.5, 64.0, 15.5]);
    m.guests.insert(404, [18.5, 64.0, 18.5]);
    let mut traders_in = vec![
        Stray { uuid: 403, name: "Vex".into(), what: StrayKind::Trader, dimension: "minecraft:overworld".into(), named: false },
        Stray { uuid: 404, name: "Pip".into(), what: StrayKind::Trader, dimension: "minecraft:overworld".into(), named: false },
    ];
    assert_eq!(strays::adopt(&mut traders_in, &mut camps[1..], &mut m, 100), 2);
    assert!(traders_in.is_empty());
    let car = camps[1].trade.caravan.as_ref().expect("lead trader started caravan");
    assert_eq!(car.kind, Tr::Bulk);
    assert_eq!(car.uuid, 403);
    assert_eq!(car.name, "Vex");
    assert_eq!(car.leaves, 100 + traders::STAY);
    assert!(camps[1].trade.guests.iter().any(|g| g.uuid == 404 && g.caravan && g.role == Role::Escort));
}

#[test]
fn exotic_caravan_sells_globe_pattern_and_enchanted_books_with_mending() {
    assert_eq!(traders::buy_price(traders::GLOBE_PATTERN, 1, 1), Some(160));
    assert_eq!(traders::buy_price(traders::ENCHANTED_BOOK, 1, 1), Some(320));
    let mut saw_mending = false;
    for seed in 0..400u64 {
        let offers = traders::make_offers(Tr::Exotic, seed);
        assert!(offers.iter().any(|o| o.item == traders::GLOBE_PATTERN && o.lot == 1));
        let book = offers.iter().find(|o| traders::parse_book_move(&o.item).is_some()).expect("exotic caravan always offers a book");
        let (id, ench, lvl) = traders::parse_book_move(&book.item).expect("book carries an enchantment");
        assert_eq!(id, traders::ENCHANTED_BOOK);
        assert!(lvl >= 1);
        if ench == "minecraft:mending" {
            saw_mending = true;
            assert_eq!(lvl, 1);
        }
    }
    assert!(saw_mending, "mending is in the enchanted book pool");
    // Buying an enchanted book queues the encoded book move for engine/world.rs.
    let mut m = M::default();
    let mut camp = camp_with(1, 1000, &mut m);
    arrived(&mut camp, &mut m, Tr::Exotic);
    let idx = camp.trade.caravan.as_ref().unwrap().offers.iter().position(|o| traders::parse_book_move(&o.item).is_some()).unwrap();
    let expected = camp.trade.caravan.as_ref().unwrap().offers[idx].item.clone();
    assert!(camp.trade_act(&Act::Buy(idx), false, m.time));
    assert!(camp.rt.trade.moves.iter().any(|(item, delta)| item == &expected && *delta == 1));
    assert!(traders::parse_book_move(&expected).is_some());
}

#[test]
fn trade_window_shows_settlers_cured_and_pages_hundreds_without_capping() {
    let mut m = M::default();
    let mut camp = camp_with(1, 0, &mut m);
    for i in 0..250u128 {
        camp.trade.guests.push(Guest {
            uuid: 5000 + i,
            name: format!("Settler{i}"),
            role: if i == 249 { Role::Cured } else { Role::Settler { skill: Work::Farm, level: 2 } },
            ..Guest::default()
        });
    }
    let live = screens::Live::default();
    let (v0, t0) = super::ui::build::view(&camp, screens::Screen::Trade, camp.owner, &live, 0).unwrap();
    let super::ui::view::Body::Trade(p0) = v0.body else { panic!("trade sheet") };
    assert!(p0.rows.len() < super::ui::paper::MAX_PAPER_ROWS);
    let hires0: Vec<_> = t0.clicks().filter(|c| matches!(c, screens::Click::Trade(Act::Hire(_)))).collect();
    assert_eq!(hires0.len(), super::ui::trade::GUESTS_PER_PAGE);
    // Paging does not return true (never counts as a trade) and reaches the last page with the Cured guest.
    let last_page = 250usize.div_ceil(super::ui::trade::GUESTS_PER_PAGE) - 1;
    assert!(!camp.trade_act(&Act::GuestPage(last_page), false, 0));
    let (_, t_last) = super::ui::build::view(&camp, screens::Screen::Trade, camp.owner, &live, 0).unwrap();
    assert!(t_last.clicks().any(|c| matches!(c, screens::Click::Trade(Act::Hire(u)) if *u == 5249)));
}

#[test]
fn trade_price_math_multipliers_and_social_bonus() {
    // Base 60% sell / 140% buy on a normal item (diamond = 120 silver).
    assert_eq!(traders::sell_price("minecraft:diamond", 1, 1), Some(72));
    assert_eq!(traders::buy_price("minecraft:diamond", 1, 1), Some(168));
    // Negotiator social bonus (+3% per level above 1) improves both buy and sell.
    assert!(traders::sell_price("minecraft:diamond", 10, 10).unwrap() > traders::sell_price("minecraft:diamond", 10, 1).unwrap());
    assert!(traders::buy_price("minecraft:diamond", 10, 10).unwrap() < traders::buy_price("minecraft:diamond", 10, 1).unwrap());
    // Sell multipliers: furniture x0.7, sculptures x1.1, weapons x0.2.
    assert!((traders::sell_kind_mult("foundry_settlements:dining_table") - 0.7).abs() < 1e-9);
    assert!((traders::sell_kind_mult("foundry_settlements:sculpture_large") - 1.1).abs() < 1e-9);
    assert!((traders::sell_kind_mult("minecraft:diamond_sword") - 0.2).abs() < 1e-9);
    // 10 dining tables (val 30 each -> 300 units): 300 * 0.6 * 0.7 = 126.
    assert_eq!(traders::sell_price("foundry_settlements:dining_table", 10, 1), Some(126));
    // 1 large sculpture (val 240): 240 * 0.6 * 1.1 = 158.4 -> 158.
    assert_eq!(traders::sell_price("foundry_settlements:sculpture_large", 1, 1), Some(158));
    // 1 diamond sword (val 280): 280 * 0.6 * 0.2 = 33.6 -> 33.
    assert_eq!(traders::sell_price("minecraft:diamond_sword", 1, 1), Some(33));
    // Price tones: weapons/furniture sell poor (Bad), sculptures sell good (Good), lv1 buy expensive (Bad), lv10 buy cheap (Good).
    assert_eq!(super::ui::trade::sell_price_tone("minecraft:diamond_sword", 1), super::ui::paper::Tone::Bad);
    assert_eq!(super::ui::trade::sell_price_tone("foundry_settlements:dining_table", 1), super::ui::paper::Tone::Bad);
    assert_eq!(super::ui::trade::sell_price_tone("foundry_settlements:sculpture_large", 1), super::ui::paper::Tone::Good);
    assert_eq!(super::ui::trade::buy_price_tone(1), super::ui::paper::Tone::Bad);
    assert_eq!(super::ui::trade::buy_price_tone(10), super::ui::paper::Tone::Good);
}

#[test]
fn unaccepted_items_are_refused_and_greyed_out_at_bottom() {
    let mut m = M::default();
    let mut camp = camp_with(3, 500, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:diamond_sword", 2);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:dirt", 10);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:gold_ingot", 4);
    add(m.containers.get_mut(&STOCK).unwrap(), "foundry_settlements:sculpture_small", 1);
    arrived(&mut camp, &mut m, Tr::Bulk);
    run(&mut camp, &mut m, 2, |_, _| false);

    // Bulk trader refuses weapons and dirt, but accepts gold and sculptures (art).
    assert!(!Tr::Bulk.accepts_item("minecraft:diamond_sword"));
    assert!(!Tr::Bulk.accepts_item("minecraft:dirt"));
    assert!(Tr::Bulk.accepts_item("minecraft:gold_ingot"));
    assert!(Tr::Bulk.accepts_item("foundry_settlements:sculpture_small"));

    // Clicking sell on an unaccepted item does not enter the cart and is refused on direct sell.
    assert!(!camp.trade_act(&Act::AdjustItem { item: "minecraft:diamond_sword".into(), delta: -1 }, false, m.time));
    assert_eq!(camp.rt.trade.cart.item_qty("minecraft:diamond_sword"), 0);
    assert!(!camp.trade_act(&Act::Sell("minecraft:diamond_sword".into()), false, m.time));

    // In the paper UI, unaccepted items appear after the "Not accepted by trader" header with accepted=false.
    let (view, _) = super::ui::build::view(&camp, screens::Screen::Trade, camp.owner, &screens::Live::default(), 0).unwrap();
    let super::ui::view::Body::Trade(p) = view.body else { panic!("trade sheet") };
    let mut saw_rejected_header = false;
    let mut saw_sword_greyed = false;
    for r in &p.rows {
        if let super::ui::paper::Row::Header(t) = r {
            if matches!(t, super::ui::view::Txt::Key { key, .. } if key == "ui.foundry_settlements.trade_not_accepted") {
                saw_rejected_header = true;
            }
        }
        if let super::ui::paper::Row::Trade { icon, accepted, enabled, .. } = r {
            if icon == "minecraft:diamond_sword" {
                assert!(saw_rejected_header, "unaccepted item must be at the bottom");
                assert!(!accepted && !enabled);
                saw_sword_greyed = true;
            }
        }
    }
    assert!(saw_sword_greyed, "diamond_sword should appear greyed out at the bottom");
}

#[test]
fn trader_silver_cap_turns_excess_into_gift_and_boosts_goodwill() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:gold_ingot", 20);
    arrived(&mut camp, &mut m, Tr::Bulk);
    run(&mut camp, &mut m, 2, |_, _| false);

    // Cap trader purse to 100 silver; selling 20 gold ingots at level 1 is worth 360 -> 100 paid, 260 gift.
    let faction = camp.trade.caravan.as_ref().unwrap().faction;
    camp.trade.caravan.as_mut().unwrap().purse = 100;
    let gw_before = goodwill(&camp, faction);

    camp.trade_act(&Act::AdjustItem { item: "minecraft:gold_ingot".into(), delta: -20 }, false, m.time);
    let summary = camp.trade_cart_summary();
    assert_eq!(summary.sell_total, 360);
    assert_eq!(summary.trader_pays, 100);
    assert_eq!(summary.gift_excess, 260);

    assert!(camp.trade_act(&Act::Accept, false, m.time));
    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, 0);
    assert_eq!(silver(&m), 100);
    assert_eq!(stock_of(&m, "minecraft:gold_ingot"), 0);
    assert!(goodwill(&camp, faction) > gw_before, "gift excess must raise faction goodwill");
}

#[test]
fn accepting_two_sided_trade_moves_items_both_ways() {
    let mut m = M::default();
    let mut camp = camp_with(3, 1000, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ingot", 20);
    arrived(&mut camp, &mut m, Tr::Bulk);
    run(&mut camp, &mut m, 2, |_, _| false);

    let buy_item = camp.trade.caravan.as_ref().unwrap().offers[0].item.clone();
    let trader_before = camp.trader_item_count(&buy_item);
    let buy_qty = 2u32.min(trader_before);
    let sell_qty = 10u32;

    camp.trade_act(&Act::AdjustItem { item: buy_item.clone(), delta: buy_qty as i32 }, false, m.time);
    camp.trade_act(&Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: -(sell_qty as i32) }, false, m.time);
    let summary = camp.trade_cart_summary();
    assert!(camp.trade_act(&Act::Accept, false, m.time));
    assert!(camp.rt.trade.cart.is_empty());

    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!(stock_of(&m, "minecraft:iron_ingot"), 20 - sell_qty);
    assert_eq!(stock_of(&m, &buy_item), buy_qty);
    assert_eq!(camp.trader_item_count(&buy_item), trader_before - buy_qty);
    let expected_silver = (1_000i64 + i64::from(summary.trader_pays) - i64::from(summary.colony_pays)) as u32;
    assert_eq!(silver(&m), expected_silver);
}

#[test]
fn selling_prisoner_gives_mood_hit_and_selling_animal_removes_from_herd() {
    let mut m = M::default();
    let mut camp = camp_with(2, 0, &mut m);
    // Add a prisoner and a tamed animal.
    let pid = camp.add_prisoner(7001, "Bandit", super::prison::Kind::Raider, [2, 64, 2], m.time);
    arrived(&mut camp, &mut m, Tr::Slaver);
    run(&mut camp, &mut m, 2, |_, _| false);

    let animal_uuid = 88001u128;
    camp.herd.push(super::animals::HerdAnimal {
        uuid: animal_uuid,
        kind: "minecraft:cow".into(),
        name: "Bessie".into(),
        pos: [4, 64, 0],
        ..Default::default()
    });

    camp.trade_act(&Act::TogglePrisoner(pid), false, m.time);
    camp.trade_act(&Act::ToggleAnimal(animal_uuid), false, m.time);
    assert!(camp.rt.trade.cart.sell_prisoners.contains(&pid));
    assert!(camp.rt.trade.cart.sell_animals.contains(&animal_uuid));
    let summary = camp.trade_cart_summary();
    assert!(summary.sell_total > 0);

    assert!(camp.trade_act(&Act::Accept, false, m.time));
    assert!(camp.index(pid).is_none(), "prisoner removed from camp");
    assert!(camp.herd.iter().all(|a| a.uuid != animal_uuid), "animal removed from herd");
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "prisoner_sold"), "mood hit applied");

    run(&mut camp, &mut m, 3, |_, _| false);
    assert!(silver(&m) > 0, "received payment for prisoner and animal");
    assert!(m.removed.contains(&animal_uuid), "sold animal despawned");
}

#[test]
fn a_pack_animal_out_with_a_caravan_cannot_be_sold() {
    use super::caravan::{CaravanDraft, ExpeditionKind, Purpose};

    let mut m = M::default();
    let mut camp = camp_with(2, 0, &mut m);
    arrived(&mut camp, &mut m, Tr::Slaver);
    run(&mut camp, &mut m, 2, |_, _| false);
    let donkey = 88002u128;
    camp.herd.push(super::animals::HerdAnimal {
        uuid: donkey,
        kind: "minecraft:donkey".into(),
        pos: [4, 64, 0],
        baby: Some(false),
        health: Some((20.0, 20.0)),
        ..Default::default()
    });
    let listed = |camp: &Camp| {
        let (_, targets) = super::ui::build::view(camp, screens::Screen::Trade, camp.owner, &screens::Live::default(), 0).unwrap();
        targets.clicks().any(|c| matches!(c, screens::Click::Trade(Act::ToggleAnimal(88002))))
    };
    assert!(listed(&camp), "listed while it is home");
    camp.trade_act(&Act::ToggleAnimal(donkey), false, m.time);
    assert!(camp.rt.trade.cart.sell_animals.contains(&donkey));

    let draft = CaravanDraft {
        purpose: Purpose::Expedition { site: None, kind: ExpeditionKind::Scout },
        destination: [2000, 64, 0],
        members: vec![camp.colonists[0].id],
        animals: vec![donkey],
        ..Default::default()
    };
    let id = camp.form_caravan(None, draft, m.time).unwrap();
    camp.depart_caravan(id, None, m.time).unwrap();
    assert!(!camp.rt.trade.cart.sell_animals.contains(&donkey), "forming takes it out of the cart");
    assert!(!listed(&camp));
    camp.trade_act(&Act::ToggleAnimal(donkey), false, m.time);
    assert!(!camp.rt.trade.cart.sell_animals.contains(&donkey));

    // A cart that still holds it is refused when accepted.
    camp.rt.trade.cart.sell_animals.push(donkey);
    assert!(!camp.trade_act(&Act::Accept, false, m.time));
    assert!(camp.herd.iter().any(|a| a.uuid == donkey));
    assert!(!m.removed.contains(&donkey));
}

#[test]
fn trade_step_click_resolution_validates_all_ops_and_rejects_bad_ids() {
    let mut m = M::default();
    let mut camp = camp_with(2, 800, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:iron_ingot", 25);
    arrived(&mut camp, &mut m, Tr::Bulk);
    run(&mut camp, &mut m, 2, |_, _| false);

    let (_, targets) = super::ui::build::view(&camp, screens::Screen::Trade, camp.owner, &screens::Live::default(), 0).unwrap();
    let row = targets
        .rows
        .iter()
        .position(|c| matches!(c, screens::Click::Trade(Act::AdjustItem { item, .. }) if item == "minecraft:iron_ingot"))
        .unwrap() as u16;

    use super::ui::ids::{Act as UiAct, Id};
    use super::ui::sheet::resolve;
    // ops 0..=5 map to -all, -10, -1, +1, +10, +all
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 0)), Some(screens::Click::Trade(Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: -1_000_000 })));
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 1)), Some(screens::Click::Trade(Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: -10 })));
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 2)), Some(screens::Click::Trade(Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: -1 })));
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 3)), Some(screens::Click::Trade(Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: 1 })));
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 4)), Some(screens::Click::Trade(Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: 10 })));
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 5)), Some(screens::Click::Trade(Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: 1_000_000 })));
    // Invalid op (6, 7) or out-of-range row is refused.
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, row * 8 + 6)), None);
    assert_eq!(resolve(&targets, Id::new(UiAct::TradeStep, 4000)), None);
    // Reset clears pending cart.
    camp.trade_act(&Act::AdjustItem { item: "minecraft:iron_ingot".into(), delta: -10 }, false, m.time);
    assert_eq!(camp.rt.trade.cart.item_qty("minecraft:iron_ingot"), -10);
    camp.trade_act(&Act::Reset, false, m.time);
    assert!(camp.rt.trade.cart.is_empty());
}

// ---------------------------------------------------------------- silver currency (#229)

#[test]
fn emeralds_are_trade_goods_bought_and_sold_for_silver() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    add(m.containers.get_mut(&STOCK).unwrap(), EMERALD, 5);
    arrived(&mut camp, &mut m, Tr::Bulk);
    run(&mut camp, &mut m, 2, |_, _| false);
    assert_eq!(stock_of(&m, EMERALD), 5, "a new camp's emeralds stay emeralds");
    let price = traders::sell_price(EMERALD, 1, camp.social_level()).unwrap();
    assert_eq!(price, 6);
    let purse = camp.trade.caravan.as_ref().unwrap().purse;
    assert!(camp.trade_act(&Act::Sell(EMERALD.into()), false, m.time));
    run(&mut camp, &mut m, 3, |_, _| false);
    assert_eq!((stock_of(&m, EMERALD), silver(&m)), (4, price));
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, purse - price);
}

fn old_emerald_camp(m: &mut M) -> Camp {
    let mut camp = camp_with(1, 0, m);
    add(m.containers.get_mut(&STOCK).unwrap(), EMERALD, 7);
    camp.version = super::silver::SILVER_VERSION - 1;
    camp.migrate_silver();
    camp
}

#[test]
fn the_migrated_treasury_pays_ten_silver_an_emerald_once() {
    let mut m = M::default();
    let mut camp = old_emerald_camp(&mut m);
    let second = [11, 64, 10];
    m.containers.insert(second, Counts::from([(EMERALD.to_owned(), 3)]));
    camp.exchange_treasury(&mut m, &[]);
    assert!(camp.treasury_in_emeralds, "no storage yet: still owed");
    camp.exchange_treasury(&mut m, &[STOCK, second]);
    assert_eq!((silver(&m), stock_of(&m, EMERALD)), (70, 0));
    assert_eq!(m.containers[&second], Counts::from([(EMERALD.to_owned(), 0), (SILVER.to_owned(), 30)]));
    assert!(!camp.treasury_in_emeralds);
    add(m.containers.get_mut(&STOCK).unwrap(), EMERALD, 2);
    camp.exchange_treasury(&mut m, &[STOCK]);
    assert_eq!((silver(&m), stock_of(&m, EMERALD)), (70, 2), "later emeralds are goods");
}

#[test]
fn a_refused_treasury_exchange_is_retried_by_the_next_trade_pass() {
    let mut m = M::default();
    let mut camp = old_emerald_camp(&mut m);
    m.reject_exchange = true;
    camp.exchange_treasury(&mut m, &[STOCK]);
    assert_eq!((silver(&m), stock_of(&m, EMERALD)), (0, 7));
    assert!(camp.treasury_in_emeralds);
    m.reject_exchange = false;
    assert!(run(&mut camp, &mut m, 100, |c, _| !c.treasury_in_emeralds));
    assert_eq!((silver(&m), stock_of(&m, EMERALD)), (70, 0));
}

#[test]
fn an_old_save_converts_the_traders_purse_captives_and_fees_once() {
    let mut m = M::default();
    let mut camp = camp_with(3, 0, &mut m);
    arrived(&mut camp, &mut m, Tr::Slaver);
    let edge = camp.edge_spot(&m, 1).unwrap();
    let hire = events::hireable(&camp, &mut m, 0, edge, false, 9).unwrap();
    camp.trade.guests.push(hire);
    let car = camp.trade.caravan.as_mut().unwrap();
    car.purse = 12;
    car.captives[0].price = 30;
    if let Role::Hireable { fee, .. } = &mut camp.trade.guests.last_mut().unwrap().role {
        *fee = 8;
    }
    camp.version = super::silver::SILVER_VERSION - 1;
    let loaded = decode(&serde_json::to_string(&camp).unwrap()).unwrap();
    let car = loaded.trade.caravan.as_ref().unwrap();
    assert_eq!((car.purse, car.captives[0].price), (120, 300));
    assert_eq!(loaded.trade.guests.last().unwrap().role.hire_fee(), Some(80));
    let again = decode(&serde_json::to_string(&loaded).unwrap()).unwrap();
    assert_eq!(again.trade.caravan, loaded.trade.caravan);
    assert_eq!(again.trade.guests, loaded.trade.guests);
}

#[test]
fn a_farming_camp_does_not_sell_its_seed_reserve() {
    let mut m = M::default();
    let mut camp = camp_with(1, 0, &mut m);
    camp.add_zone(ZoneKind::Farm, [2, 63, 2], [2, 63, 2]).unwrap();
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:potato", 10);
    arrived(&mut camp, &mut m, Tr::Bulk);
    let car = camp.trade.caravan.clone().unwrap();
    camp.trade.limits.insert("minecraft:potato".into(), traders::TradeLimit { buy_to: None, sell_to: Some(0) });
    let mut board = Vec::new();
    camp.plan_colonist_trade(&m, &mut board);
    assert!(matches!(&board[0].detail, super::jobs::Detail::Trade { count: 6, buy: false, .. }), "{board:?}");
    assert!(!camp.colonist_exchange(&mut m, car.uuid, "minecraft:potato", 7, false, 0));
    assert_eq!(stock_of(&m, "minecraft:potato"), 10);
    assert!(camp.colonist_exchange(&mut m, car.uuid, "minecraft:potato", 6, false, 0));
    assert_eq!(stock_of(&m, "minecraft:potato"), 4);
}

#[test]
fn an_inspired_trader_betters_one_player_deal_and_a_captive_or_restocking_uses_none() {
    use super::inspirations::Kind as Inspired;
    let mut m = M::default();
    let mut camp = camp_with(2, 5_000, &mut m);
    arrived(&mut camp, &mut m, Tr::Bulk);
    camp.colonists[1].set_skill(Work::Cook, 10);
    camp.colonists[1].xp.0 = [camp.colonists[1].xp.0[Work::Cook.index()]; WORKS];
    let now = camp.rt.last_tick.unwrap();
    assert!(camp.inspire(1, Inspired::InspiredTrade, now));
    let offer = camp.trade.caravan.as_ref().unwrap().offers[0].clone();
    let level = camp.social_level();
    let cheap = traders::buy_price(&offer.item, offer.lot, traders::Terms { level, inspired: true }).unwrap();

    assert!(!camp.trade_act(&Act::Accept, false, now), "an empty cart is no deal");
    assert!(camp.colonists[1].inspired(Inspired::InspiredTrade, now));

    camp.trade_act(&Act::AdjustItem { item: offer.item.clone(), delta: offer.lot as i32 }, false, now);
    assert_eq!(camp.trade_cart_summary().buy_total, cheap);
    let had = camp.rt.trade.stock[SILVER];
    assert!(camp.trade_act(&Act::Accept, false, now));
    assert_eq!(camp.rt.trade.stock[SILVER], had - cheap, "charged what the window said");
    assert_eq!(camp.colonists[1].inspiration, None, "used up");
    assert!(!camp.trade_terms().inspired);
}
