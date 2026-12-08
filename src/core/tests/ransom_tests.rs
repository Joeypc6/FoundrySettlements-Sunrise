//! KIDNAP K6: ransom demands on captive time and queued stockpile payment (`KIDNAP.md` 6.1).

use super::*;
use crate::core::captivity::{self, HOUR_TICKS};
use crate::core::downed_fate::{DAY, Kidnapped, ransom_cost};
use crate::core::factions::FactionKind;
use crate::core::kidnap::{
    self, CaptiveState, DeathCause, FLAG_DEMAND_MADE, KidnappedRecord, News, NewsKind, Reveal, Rumour,
};
use crate::core::ransom::{self, WALK_HOURS};
use crate::core::rules::Rules;
use crate::core::traders::EMERALD;

const OWNER: u128 = 0xCAFE_0001;
const OUTSIDER: u128 = 0xCAFE_0002;

fn setup_camp() -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Ransomville", [0, 64, 0]);
    camp.enlist(0x1001, "Alice Vale", 100);
    camp.enlist(0x1002, "Bram", 100);
    camp.enlist(0x1003, "Cora", 100);
    camp.rt.rules = Rules::default();
    // Suppress random fate rolls so tests isolate ransom timing and payment.
    camp.rt.rules.captive_escape_percent = 0;
    camp.rt.rules.captive_execute_enemy_percent = 0;
    camp.rt.rules.captive_execute_other_percent = 0;
    camp.rt.rules.captive_turn_enemy_percent = 0;
    camp.rt.rules.captive_turn_other_percent = 0;
    camp.rt.rules.captive_death_news_percent = 0;
    let mut m = Mock { online: vec![OWNER], time: 1000, seed: 123_456, ..Mock::default() };
    m.raid.on = true;
    for (i, c) in camp.colonists.iter().enumerate() {
        m.pos.insert(c.id, [i as f64 * 4.0, 64.0, 0.5]);
    }
    (camp, m)
}

fn take(camp: &mut Camp, m: &mut Mock, idx: usize, faction: u8) -> u32 {
    let id = camp.colonists[idx].id;
    let now = m.time;
    let mut c = camp.colonists[idx].clone();
    let look = c.look_id();
    let level = c.level();
    kidnap::slim(&mut c);
    let info = Kidnapped {
        record_id: c.id.0,
        name: c.name.clone(),
        faction,
        by_kind: "barbarian".to_owned(),
        since: now,
        ransom: ransom_cost(level),
        demanded: false,
    };
    camp.kidnapped.push(KidnappedRecord::new(info, c, look, now));
    camp.colonist_taken_at(id, now);
    id.0
}

fn advance_social(camp: &mut Camp, m: &mut Mock, delta_ticks: u64) {
    m.time += delta_ticks;
    let now = m.time;
    captivity::social_pass(camp, m, now);
}

#[test]
fn demand_time_rolled_once() {
    let (mut camp, mut m) = setup_camp();
    let _rid = take(&mut camp, &mut m, 0, FactionKind::Barbarians.slot());
    let h1 = ransom::demand_hour(&camp.kidnapped[0], &camp.rt.rules, m.seed, camp.seed());
    let h2 = ransom::demand_hour(&camp.kidnapped[0], &camp.rt.rules, m.seed, camp.seed());
    assert_eq!(h1, h2, "demand hour is deterministic");
    assert!((12..=48).contains(&h1), "rolled within default 12..=48, got {h1}");

    // `from` above `to` is clamped to `to`.
    let mut clamped = camp.rt.rules.clone();
    clamped.captive_demand_from_hour = 30;
    clamped.captive_demand_to_hour = 20;
    assert_eq!(ransom::demand_hour(&camp.kidnapped[0], &clamped, m.seed, camp.seed()), 20);

    // Not opened before the rolled hour.
    advance_social(&mut camp, &mut m, u64::from(h1 - 1) * HOUR_TICKS);
    assert!(camp.kidnapped[0].demand.is_none());
    assert_eq!(camp.kidnapped[0].flags & FLAG_DEMAND_MADE, 0);

    // Rumour waiting or outpost open blocks a demand from opening.
    camp.kidnapped[0].rumour = Some(Rumour { due: h1 + 10 });
    advance_social(&mut camp, &mut m, HOUR_TICKS);
    assert!(camp.kidnapped[0].demand.is_none(), "blocked while rumour waiting");
    camp.kidnapped[0].rumour = None;
    camp.kidnapped[0].reveal = Some(Reveal {
        pos: [200, 64, 0],
        until: h1 + 200,
        named: true,
        guards: 2,
        built: false,
        sleeper: false,
        spied: false,
        read: false,
    });
    let now = m.time;
    captivity::social_pass(&mut camp, &mut m, now);
    assert!(camp.kidnapped[0].demand.is_none(), "blocked while outpost open");
    camp.kidnapped[0].reveal = None;

    // Once clear and at/past rolled hour, demand opens once and refreshes news to Alive.
    camp.kidnapped[0].news = News { what: NewsKind::Alive, hour: 0 };
    captivity::social_pass(&mut camp, &mut m, now);
    let d = camp.kidnapped[0].demand.expect("demand should open");
    assert_eq!(d.amount, camp.kidnapped[0].info.ransom);
    assert_eq!(d.until, h1 + 24);
    assert_ne!(camp.kidnapped[0].flags & FLAG_DEMAND_MADE, 0);
    assert_eq!(camp.kidnapped[0].news, News { what: NewsKind::Alive, hour: h1 });
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_demand").count(), 1);

    // Expire and advance many more captive hours: never opens a second demand.
    advance_social(&mut camp, &mut m, 24 * HOUR_TICKS);
    assert!(camp.kidnapped[0].demand.is_none());
    advance_social(&mut camp, &mut m, 100 * HOUR_TICKS);
    assert!(camp.kidnapped[0].demand.is_none());
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_demand").count(), 1);
}

#[test]
fn deadline_in_captive_time() {
    let (mut camp, mut m) = setup_camp();
    camp.rt.rules.captive_demand_from_hour = 12;
    camp.rt.rules.captive_demand_to_hour = 12;
    camp.rt.rules.captive_ransom_hours = 24;
    let rid = take(&mut camp, &mut m, 0, FactionKind::Barbarians.slot());

    // Reach hour 12 -> demand opens with until = 36.
    advance_social(&mut camp, &mut m, 12 * HOUR_TICKS);
    assert!(ransom::is_open(&camp.kidnapped[0]));
    assert_eq!(ransom::hours_left(&camp.kidnapped[0]), Some(24));

    // Managers go offline for 5 full game days: captive clock pauses, demand stays open!
    m.online.clear();
    for _ in 0..5 {
        advance_social(&mut camp, &mut m, DAY);
    }
    assert_eq!(camp.kidnapped[0].hours, 12);
    assert!(ransom::is_open(&camp.kidnapped[0]));
    assert_eq!(ransom::hours_left(&camp.kidnapped[0]), Some(24));

    // Owner returns: 23 captive hours later, still 1 hour left.
    m.online.push(OWNER);
    advance_social(&mut camp, &mut m, 23 * HOUR_TICKS);
    assert!(ransom::is_open(&camp.kidnapped[0]));
    assert_eq!(ransom::hours_left(&camp.kidnapped[0]), Some(1));

    // 1 more captive hour -> expires, record kept, stopped-waiting note emitted once, late payment refused.
    advance_social(&mut camp, &mut m, HOUR_TICKS);
    assert!(!ransom::is_open(&camp.kidnapped[0]));
    assert!(camp.kidnapped[0].demand.is_none());
    assert_eq!(camp.kidnapped.len(), 1);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_expired").count(), 1);
    assert!(ransom::queue_pay(&mut camp, rid, OWNER).is_err());

    // Further passes never duplicate the expiry note.
    advance_social(&mut camp, &mut m, 24 * HOUR_TICKS);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_expired").count(), 1);
}

#[test]
fn too_few_emeralds() {
    let (mut camp, mut m) = setup_camp();
    camp.rt.rules.captive_demand_from_hour = 12;
    camp.rt.rules.captive_demand_to_hour = 12;
    let rid = take(&mut camp, &mut m, 0, FactionKind::Barbarians.slot());
    let cost = camp.kidnapped[0].info.ransom;
    advance_social(&mut camp, &mut m, 12 * HOUR_TICKS);

    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    add(m.containers.entry(stock).or_default(), EMERALD, cost - 1);

    assert!(ransom::queue_pay(&mut camp, rid, OWNER).is_ok());
    kidnap::tick(&mut camp, &mut m);

    assert_eq!(m.containers[&stock].get(EMERALD), Some(&(cost - 1)), "nothing taken");
    assert!(ransom::is_open(&camp.kidnapped[0]), "demand stays open");
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Held);
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "error.foundry_settlements.ransom_short"));

    // Adding the missing emerald lets a retry succeed.
    add(m.containers.entry(stock).or_default(), EMERALD, 1);
    assert!(ransom::queue_pay(&mut camp, rid, OWNER).is_ok());
    kidnap::tick(&mut camp, &mut m);
    assert_eq!(m.containers[&stock].get(EMERALD).copied().unwrap_or(0), 0);
    assert!(camp.kidnapped[0].demand.is_none());
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Escaping { arrives: 12 + WALK_HOURS, safe: true });
}

#[test]
fn two_presses_pay_once() {
    let (mut camp, mut m) = setup_camp();
    camp.rt.rules.captive_demand_from_hour = 12;
    camp.rt.rules.captive_demand_to_hour = 12;
    let rid = take(&mut camp, &mut m, 0, FactionKind::Barbarians.slot());
    let cost = camp.kidnapped[0].info.ransom;
    advance_social(&mut camp, &mut m, 12 * HOUR_TICKS);

    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    add(m.containers.entry(stock).or_default(), EMERALD, cost * 3);

    // Two presses before the next camp tick both queue, but only the first charges.
    assert!(ransom::queue_pay(&mut camp, rid, OWNER).is_ok());
    assert!(ransom::queue_pay(&mut camp, rid, OWNER).is_ok());
    assert_eq!(camp.rt.captivity.pay_queue.len(), 2);

    kidnap::tick(&mut camp, &mut m);

    assert!(camp.rt.captivity.pay_queue.is_empty());
    assert_eq!(m.containers[&stock].get(EMERALD), Some(&(cost * 2)), "charged exactly once");
    assert!(camp.kidnapped[0].demand.is_none());
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Escaping { arrives: 12 + WALK_HOURS, safe: true });
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_paid").count(), 1);
}

#[test]
fn dead_captive_costs_nothing() {
    let (mut camp, mut m) = setup_camp();
    camp.rt.rules.captive_demand_from_hour = 12;
    camp.rt.rules.captive_demand_to_hour = 12;
    let rid = take(&mut camp, &mut m, 0, FactionKind::Barbarians.slot());
    let cost = camp.kidnapped[0].info.ransom;
    advance_social(&mut camp, &mut m, 12 * HOUR_TICKS);

    // Captive dies of wounds while demand is open; colony does not know yet.
    camp.kidnapped[0].state = CaptiveState::Dead { cause: DeathCause::Wounds };
    camp.kidnapped[0].state_hour = 12;
    assert_eq!(camp.kidnapped[0].news.what, NewsKind::Alive);

    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    add(m.containers.entry(stock).or_default(), EMERALD, cost * 2);

    assert!(ransom::queue_pay(&mut camp, rid, OWNER).is_ok());
    kidnap::tick(&mut camp, &mut m);

    assert_eq!(m.containers[&stock].get(EMERALD), Some(&(cost * 2)), "zero emeralds taken");
    assert!(camp.kidnapped.is_empty(), "record closed once death is learned");
    assert_eq!(camp.past.len(), 1);
    assert_eq!(camp.past[0].id, rid);
    assert_eq!(camp.past[0].news, NewsKind::Dead);
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.ransom_dead"));
    assert!(!camp.memorials.is_empty(), "memorial recorded on learned death");
}

#[test]
fn paid_returns() {
    let (mut camp, mut m) = setup_camp();
    camp.rt.rules.captive_demand_from_hour = 12;
    camp.rt.rules.captive_demand_to_hour = 12;
    let victim = camp.colonists[0].id;
    let orig_look = camp.colonists[0].look_id();
    camp.colonists[0].set_skill(Work::Farm, 6);
    let _rid = take(&mut camp, &mut m, 0, FactionKind::Barbarians.slot());
    let cost = camp.kidnapped[0].info.ransom;
    advance_social(&mut camp, &mut m, 12 * HOUR_TICKS);

    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    add(m.containers.entry(stock).or_default(), EMERALD, cost + 5);

    // Outsider without ManageHuts is refused.
    assert!(ransom::queue_pay_by_name(&mut camp, "Alice_Vale", OUTSIDER).is_err());

    // Fill camp to cap to prove return ignores population cap.
    while camp.colonists.len() < camp.cap() {
        let k = camp.next_id as u128;
        camp.enlist(50_000 + k, &format!("Extra{k}"), m.time);
    }

    // Queue by underscored name as owner, then process on next camp tick.
    assert!(ransom::queue_pay_by_name(&mut camp, "Alice_Vale", OWNER).is_ok());
    kidnap::tick(&mut camp, &mut m);

    assert_eq!(m.containers[&stock].get(EMERALD), Some(&5));
    assert_eq!(camp.kidnapped.len(), 1);
    assert_eq!(camp.kidnapped[0].state, CaptiveState::Escaping { arrives: 12 + WALK_HOURS, safe: true });
    assert!(camp.index(victim).is_none(), "not home yet during 6h walk");

    // 5 captive hours later: still walking.
    advance_social(&mut camp, &mut m, 5 * HOUR_TICKS);
    assert_eq!(camp.kidnapped.len(), 1);
    assert!(camp.index(victim).is_none());

    // 6th captive hour: arrives safely, restored with same id, look, skills and RESCUED thought.
    advance_social(&mut camp, &mut m, HOUR_TICKS);
    assert!(camp.kidnapped.is_empty());
    let idx = camp.index(victim).expect("restored with same ColonistId");
    assert_eq!(camp.colonists[idx].look_uuid, Some(orig_look));
    assert_eq!(camp.colonists[idx].skill(Work::Farm), 6);
    assert!(camp.colonists[idx].thoughts.list.iter().any(|t| t.key == "rescued" && t.until > m.time));
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.captive_came_home"));
}
