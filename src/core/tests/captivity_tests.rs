use super::*;
use crate::core::body::{Damage, Kind as PartKind, Side};
use crate::core::captivity::{
    self, AdvanceCtx, HOUR_TICKS, HOURS_PER_DAY, PAST_CAP, Past, StepEvent,
};
use crate::core::downed_fate::{Kidnapped, ransom_cost};
use crate::core::factions::FactionKind;
use crate::core::kidnap::{
    self, CaptiveState, DeathCause, Demand, FLAG_DEMAND_MADE, KidnappedRecord, News, NewsKind, Reveal, Rumour,
};
use crate::core::kinship::{KIN_CAP, Tie, TieKind};
use crate::core::part_spoil::HeldPart;
use crate::core::people::Trait;
use crate::core::permissions::Rank;
use crate::core::rules::Rules;
use crate::core::traders;

const OWNER: u128 = 0xA11CE;
const OFFICER: u128 = 0x0FF1C;

fn sample_camp() -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Haven", [0, 64, 0]);
    camp.enlist(0x1111_2222_3333_4445, "Stranger", 100);
    camp.enlist(0x2222_3333_4444_5556, "Bram", 100);
    camp.enlist(0x3333_4444_5555_6667, "Cora", 100);
    let mut m = Mock { online: vec![OWNER], time: 1000, seed: 42_000, ..Mock::default() };
    m.raid.on = true;
    for (i, c) in camp.colonists.iter().enumerate() {
        m.pos.insert(c.id, [i as f64 * 4.0, 64.0, 0.5]);
    }
    (camp, m)
}

fn make_record(camp: &Camp, idx: usize, faction: u8, since: u64) -> KidnappedRecord {
    let mut c = camp.colonists[idx].clone();
    let look = c.look_id();
    let level = c.level();
    kidnap::slim(&mut c);
    let info = Kidnapped {
        record_id: c.id.0,
        name: c.name.clone(),
        faction,
        by_kind: "barbarian".to_owned(),
        since,
        ransom: ransom_cost(level),
        demanded: false,
    };
    KidnappedRecord::new(info, c, look, since)
}

#[test]
fn advance_is_composable() {
    let (camp, _) = sample_camp();
    let mut rules = Rules::default();
    rules.captive_escape_percent = 0;
    rules.captive_execute_enemy_percent = 0;
    rules.captive_turn_enemy_percent = 0;
    let ctx = AdvanceCtx { world_seed: 777, camp_seed: camp.seed(), has_tied_kin: false };
    let mut base = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    let arm = base.colonist.body.find(PartKind::Arm, Side::Left).unwrap();
    base.colonist.body.hurt(arm, 8.0, Damage::Cut);

    let mut whole = base.clone();
    whole.hours = 200;
    let ev_whole = captivity::advance(&mut whole, &rules, ctx);

    let mut chunked = base.clone();
    let mut ev_chunked = Vec::new();
    for step in [5, 1, 18, 30, 18, 10, 14, 12, 36, 20, 36] {
        chunked.hours += step;
        ev_chunked.extend(captivity::advance(&mut chunked, &rules, ctx));
    }

    assert_eq!(whole.hours, 200);
    assert_eq!(chunked.hours, 200);
    assert_eq!(whole.done, 192);
    assert_eq!(whole, chunked);
    assert_eq!(ev_whole, ev_chunked);

    // Also composable when daily fate rolls are active and fire mid-way.
    let mut active = Rules::default();
    active.captive_escape_percent = 15;
    active.captive_execute_enemy_percent = 20;
    active.captive_turn_enemy_percent = 25;
    for seed in 1..25u64 {
        let c = AdvanceCtx { world_seed: seed, camp_seed: camp.seed(), has_tied_kin: false };
        let mut a = base.clone();
        a.hours = 360;
        let ea = captivity::advance(&mut a, &active, c);

        let mut b = base.clone();
        let mut eb = Vec::new();
        for inc in [12, 40, 20, 30, 50, 88, 120] {
            b.hours += inc;
            eb.extend(captivity::advance(&mut b, &active, c));
        }
        assert_eq!(a, b, "seed {seed}");
        assert_eq!(ea, eb, "seed {seed}");
    }
}

#[test]
fn same_seed_same_fate() {
    let (camp, _) = sample_camp();
    let rules = Rules::default();
    let base = make_record(&camp, 0, FactionKind::Barbarians.slot(), 5000);
    let ctx = AdvanceCtx { world_seed: 999_123, camp_seed: camp.seed(), has_tied_kin: false };

    let mut r1 = base.clone();
    let mut r2 = base.clone();
    r1.hours = 25 * HOURS_PER_DAY;
    r2.hours = 25 * HOURS_PER_DAY;
    let e1 = captivity::advance(&mut r1, &rules, ctx);
    let e2 = captivity::advance(&mut r2, &rules, ctx);
    assert_eq!(r1, r2);
    assert_eq!(e1, e2);

    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..80u64 {
        let mut r = base.clone();
        r.hours = 25 * HOURS_PER_DAY;
        captivity::advance(&mut r, &rules, AdvanceCtx { world_seed: seed, camp_seed: camp.seed(), has_tied_kin: false });
        outcomes.insert((format!("{:?}", r.state), r.state_hour));
    }
    assert!(outcomes.len() >= 4, "different seeds diverge: {outcomes:?}");
}

#[test]
fn untended_stump_kills() {
    let (camp, _) = sample_camp();
    let mut base = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    let arm = base.colonist.body.find(PartKind::Arm, Side::Right).unwrap();
    base.colonist.body.hurt(arm, 60.0, Damage::Cut);
    assert!(base.colonist.body.bleed_rate() > 0.0);

    let ctx = AdvanceCtx { world_seed: 12, camp_seed: camp.seed(), has_tied_kin: false };
    let mut untended = base.clone();
    let mut no_tend = Rules::default();
    no_tend.captive_tend_percent = 0;
    no_tend.captive_tend_kind_bonus = 0;
    untended.hours = 72;
    captivity::advance(&mut untended, &no_tend, ctx);
    assert_eq!(untended.state, CaptiveState::Dead { cause: DeathCause::Wounds });
    assert!(untended.state_hour > 0 && untended.state_hour <= 72);

    // Kind captor (faction 2) with 100% tend at hour 6 saves them before blood hits 0.
    let mut tended = make_record(&camp, 0, FactionKind::RoughUnion.slot(), 1000);
    tended.colonist.body.hurt(arm, 60.0, Damage::Cut);
    let mut kind_rules = Rules::default();
    kind_rules.captive_tend_percent = 80;
    kind_rules.captive_tend_kind_bonus = 20;
    kind_rules.captive_escape_percent = 0;
    kind_rules.captive_execute_other_percent = 0;
    kind_rules.captive_turn_other_percent = 0;
    tended.hours = 72;
    captivity::advance(&mut tended, &kind_rules, ctx);
    assert_eq!(tended.state, CaptiveState::Held);
    assert!(tended.colonist.body.death().is_none());
}

#[test]
fn no_roll_while_demand_or_reveal_open() {
    let (camp, _) = sample_camp();
    let mut rules = Rules::default();
    rules.captive_escape_percent = 100;
    rules.captive_execute_enemy_percent = 100;
    rules.captive_turn_enemy_percent = 100;
    rules.captive_max_days = 5;
    let ctx = AdvanceCtx { world_seed: 7, camp_seed: camp.seed(), has_tied_kin: false };

    let mut with_demand = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    with_demand.demand = Some(Demand { amount: 70, until: 200 });
    with_demand.hours = 10 * HOURS_PER_DAY;
    captivity::advance(&mut with_demand, &rules, ctx);
    assert_eq!(with_demand.state, CaptiveState::Held);

    let mut with_rumour = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    with_rumour.rumour = Some(Rumour { due: 100 });
    with_rumour.hours = 10 * HOURS_PER_DAY;
    captivity::advance(&mut with_rumour, &rules, ctx);
    assert_eq!(with_rumour.state, CaptiveState::Held);

    let mut with_reveal = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    with_reveal.reveal = Some(Reveal { pos: [250, 64, 0], until: 300, named: true, guards: 2, built: false, sleeper: false, spied: false, read: false });
    with_reveal.hours = 10 * HOURS_PER_DAY;
    captivity::advance(&mut with_reveal, &rules, ctx);
    assert_eq!(with_reveal.state, CaptiveState::Held);

    // Wounds still kill even while a demand is open.
    let mut bleeding = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    let arm = bleeding.colonist.body.find(PartKind::Arm, Side::Left).unwrap();
    bleeding.colonist.body.hurt(arm, 60.0, Damage::Cut);
    bleeding.demand = Some(Demand { amount: 70, until: 200 });
    rules.captive_tend_percent = 0;
    bleeding.hours = 72;
    captivity::advance(&mut bleeding, &rules, ctx);
    assert_eq!(bleeding.state, CaptiveState::Dead { cause: DeathCause::Wounds });

    // Clearing the demand lets rolls resume and fire on the next day step.
    with_demand.demand = None;
    with_demand.hours += HOURS_PER_DAY;
    captivity::advance(&mut with_demand, &rules, ctx);
    assert_ne!(with_demand.state, CaptiveState::Held);
}

#[test]
fn offline_time_does_not_count() {
    let (mut camp, mut m) = sample_camp();
    camp.permissions.set_rank(OFFICER, Rank::Officer);
    camp.rt.rules.debug_captive_speed = 2;
    camp.kidnapped.push(make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000));
    captivity::social_pass(&mut camp, &mut m, 1000);

    // Everyone offline: seen_at advances, captive hours and captive_clock stay 0.
    m.online.clear();
    for t in [2000, 10_000, 50_000] {
        m.time = t;
        captivity::social_pass(&mut camp, &mut m, t);
        assert_eq!(camp.kidnapped[0].hours, 0);
        assert_eq!(camp.kidnapped[0].rem, 0);
        assert_eq!(camp.kidnapped[0].seen_at, t);
        assert_eq!(camp.captive_clock, 0);
    }

    // Officer comes online: 1000 game ticks * speed 2 = 2000 captive ticks = 2 captive hours.
    m.online = vec![OFFICER];
    m.time = 51_000;
    captivity::social_pass(&mut camp, &mut m, 51_000);
    assert_eq!(camp.kidnapped[0].hours, 2);
    assert_eq!(camp.kidnapped[0].rem, 0);
    assert_eq!(camp.captive_clock, 2 * HOUR_TICKS);
}

#[test]
fn max_days_resolves() {
    let (mut camp, mut m) = sample_camp();
    let mut rules = Rules::default();
    rules.captive_escape_percent = 0;
    rules.captive_execute_enemy_percent = 0;
    rules.captive_turn_enemy_percent = 0;
    rules.captive_max_days = 10;
    rules.captive_death_news_percent = 0;

    let base = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    let (mut turned, mut executed) = (0, 0);
    for seed in 0..40u64 {
        let mut r = base.clone();
        r.hours = 9 * HOURS_PER_DAY;
        captivity::advance(&mut r, &rules, AdvanceCtx { world_seed: seed, camp_seed: camp.seed(), has_tied_kin: false });
        assert_eq!(r.state, CaptiveState::Held, "unresolved before max_days");
        r.hours = 10 * HOURS_PER_DAY;
        captivity::advance(&mut r, &rules, AdvanceCtx { world_seed: seed, camp_seed: camp.seed(), has_tied_kin: false });
        match r.state {
            CaptiveState::Turned { raids: 0 } => turned += 1,
            CaptiveState::Dead { cause: DeathCause::Executed } => executed += 1,
            other => panic!("unexpected state at max_days: {other:?}"),
        }
    }
    assert!(turned > 5 && executed > 5, "50/50 split: turned={turned}, executed={executed}");

    // Unlearned dead closes into past after max_days with news staying Unknown.
    camp.rt.rules = rules;
    let mut dead = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000);
    dead.state = CaptiveState::Dead { cause: DeathCause::Wounds };
    dead.state_hour = 12;
    dead.hours = 10 * HOURS_PER_DAY;
    dead.seen_at = 1000;
    camp.kidnapped.push(dead);
    m.time = 1000;
    captivity::social_pass(&mut camp, &mut m, 1000);
    assert!(camp.kidnapped.is_empty());
    assert_eq!(camp.past.len(), 1);
    assert_eq!(camp.past[0].news, NewsKind::Unknown);
}

#[test]
fn caps_and_pruning() {
    let (mut camp, mut m) = sample_camp();
    camp.rt.rules.captive_max_records = 2;

    // Lowering the setting deletes nothing; open records stay.
    for i in 0..3u32 {
        let mut r = make_record(&camp, 0, FactionKind::Barbarians.slot(), 1000 + u64::from(i));
        r.info.record_id = 100 + i;
        r.info.name = format!("Cap{i}");
        camp.kidnapped.push(r);
    }
    camp.rt.rules.captive_max_records = 1;
    captivity::prune(&mut camp);
    assert_eq!(camp.kidnapped.len(), 3, "lowering cap deletes nothing");

    // Captive names are skipped by traders::pick_name and pick_recruit_name.
    camp.kidnapped[0].info.name = "Aldric".into();
    for r in 0..24u64 {
        assert_ne!(traders::pick_name(&camp, r), "Aldric");
    }
    camp.kidnapped[1].info.name = "Ada".into();
    let names = ["Ada", "Bram", "Cora", "Dov"];
    assert_eq!(captivity::pick_recruit_name(&camp, &names), "Dov");

    // Past caps at newest 16; kin ties and bonds to evicted ids are removed.
    camp.kidnapped.clear();
    let c0 = camp.colonists[0].id;
    camp.past.clear();
    for k in 0..20u32 {
        let pid = 500 + k;
        camp.past.push(Past { id: pid, name: format!("Old{k}"), faction: 6, news: NewsKind::Unknown, day: k });
        camp.kin.push(Tie { a: c0, b: ColonistId(pid), kind: TieKind::Sibling });
        camp.colonists[0].bonds.colonists.insert(pid, 35);
    }
    captivity::prune(&mut camp);
    assert_eq!(camp.past.len(), PAST_CAP);
    assert_eq!(camp.past[0].id, 504);
    assert_eq!(camp.past[PAST_CAP - 1].id, 519);
    assert!(!camp.kin.iter().any(|t| t.b.0 < 504));
    assert!(camp.kin.iter().any(|t| t.b.0 == 519));
    assert!(!camp.colonists[0].bonds.colonists.contains_key(&500));
    assert!(camp.colonists[0].bonds.colonists.contains_key(&519));

    // Kin list caps at 256.
    let c1 = camp.colonists[1].id;
    camp.kin.clear();
    for _ in 0..300 {
        camp.kin.push(Tie { a: c0, b: c1, kind: TieKind::Sibling });
    }
    captivity::prune(&mut camp);
    assert_eq!(camp.kin.len(), KIN_CAP);
    let _ = &mut m;
}

#[test]
fn old_r6_save_loads() {
    let (camp, _) = sample_camp();
    let mut c = camp.colonists[0].clone();
    let orig_uuid = c.uuid;
    kidnap::slim(&mut c);
    let c_json = serde_json::to_string(&c).unwrap();

    // R6 format without any K1 fields, demanded = false.
    let r6_plain = format!(
        r#"{{"info":{{"record_id":{},"name":"{}","faction":6,"by_kind":"barbarian","since":2400,"ransom":70,"demanded":false}},"colonist":{c_json}}}"#,
        c.id.0, c.name
    );
    let rec: KidnappedRecord = serde_json::from_str(&r6_plain).unwrap();
    assert_eq!(rec.state, CaptiveState::Held);
    assert_eq!(rec.hours, 0);
    assert_eq!(rec.done, 0);
    assert_eq!(rec.news, News { what: NewsKind::Alive, hour: 0 });
    assert_eq!(rec.look, orig_uuid);
    assert_eq!(rec.seen_at, 2400);
    assert!(rec.demand.is_none());

    // R6 format with demanded = true gets a fresh 24h deadline and FLAG_DEMAND_MADE.
    let r6_demanded = format!(
        r#"{{"info":{{"record_id":{},"name":"{}","faction":6,"by_kind":"barbarian","since":2400,"ransom":70,"demanded":true}},"colonist":{c_json}}}"#,
        c.id.0, c.name
    );
    let rec2: KidnappedRecord = serde_json::from_str(&r6_demanded).unwrap();
    assert_eq!(rec2.demand, Some(Demand { amount: 70, until: 24 }));
    assert_ne!(rec2.flags & FLAG_DEMAND_MADE, 0);

    // Once saved in the new format with demand cleared, reloading does not re-open it.
    let mut expired = rec2.clone();
    expired.demand = None;
    let round = serde_json::to_string(&expired).unwrap();
    let back: KidnappedRecord = serde_json::from_str(&round).unwrap();
    assert!(back.demand.is_none());
    assert_eq!(back, expired);
}

#[test]
fn returnee_keeps_id_bonds_and_look() {
    let (mut camp, mut m) = sample_camp();
    let orig_id = camp.colonists[0].id;
    let orig_uuid = camp.colonists[0].uuid;
    let friend = camp.colonists[1].id;
    camp.colonists[0].bonds.colonists.insert(friend.0, 55);
    camp.colonists[1].bonds.colonists.insert(orig_id.0, 60);
    camp.colonists[0].set_skill(Work::Mine, 6);
    let orig_look = crate::engine::citizens::look_traits(&camp.colonists[0].name, camp.colonists[0].look_id());

    assert!(captivity::take_colonist(&mut camp, &mut m, orig_id, FactionKind::Barbarians.slot(), 1000).is_ok());
    assert!(camp.index(orig_id).is_none());

    // Fill the colony to cap so we verify return ignores population cap.
    while camp.colonists.len() < camp.cap() {
        let k = camp.next_id as u128;
        camp.enlist(80_000 + k, &format!("Extra{k}"), 1000);
    }

    camp.rt.rules.captive_walk_death_percent = 0;
    assert!(captivity::set_fate(&mut camp, &mut m, "Stranger", "escape", 1000).is_ok());
    assert!(captivity::age_record(&mut camp, "Stranger", 24, m.seed, 1000).is_ok());

    // Spawn failure retries on the next social pass without losing the captive.
    m.raid.on = false;
    captivity::social_pass(&mut camp, &mut m, 1200);
    assert_eq!(camp.kidnapped.len(), 1);

    m.raid.on = true;
    captivity::social_pass(&mut camp, &mut m, 1400);
    assert!(camp.kidnapped.is_empty());

    let idx = camp.index(orig_id).expect("same ColonistId restored");
    let c = &camp.colonists[idx];
    assert_ne!(c.uuid, orig_uuid, "entity gets a new UUID");
    assert_eq!(c.look_uuid, Some(orig_uuid));
    assert_eq!(crate::engine::citizens::look_traits(&c.name, c.look_id()), orig_look);
    assert_eq!(c.bonds.colonists.get(&friend.0), Some(&55));
    assert_eq!(c.skill(Work::Mine), 6);
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.captive_escaped_home"));
}

#[test]
fn taken_drops_carried_things() {
    let (mut camp, mut m) = sample_camp();
    let victim = camp.colonists[0].id;
    m.pos.insert(victim, [12.4, 64.0, -5.2]);
    m.equipment.entry(victim).or_default().insert(Slot::MainHand, "minecraft:iron_axe".into());
    m.equipment.entry(victim).or_default().insert(Slot::Chest, "minecraft:iron_chestplate".into());
    add(m.cargo.entry(victim).or_default(), "minecraft:bread", 5);
    camp.colonists[0].hand = Some(HeldPart::new("foundry_settlements:heart", 1.0, 0.0, 0));
    camp.colonists[0].bed = Some([1, 64, 1]);
    camp.colonists[0].hired = Some(Work::Cook);

    assert!(captivity::take_colonist(&mut camp, &mut m, victim, FactionKind::Pirates.slot(), 2000).is_ok());
    let drop_at = [12, 64, -6];
    assert!(m.raid.spilled.contains(&(drop_at, "minecraft:iron_axe".into(), 1)));
    assert!(m.raid.spilled.contains(&(drop_at, "minecraft:iron_chestplate".into(), 1)));
    assert!(m.raid.spilled.contains(&(drop_at, "minecraft:bread".into(), 5)));
    assert!(m.raid.spilled.contains(&(drop_at, "foundry_settlements:heart".into(), 1)));
    assert!(m.dismissed.contains(&victim));
    let rec = &camp.kidnapped[0];
    assert!(rec.colonist.bed.is_none() && rec.colonist.hired.is_none() && rec.colonist.hand.is_none());
}

#[test]
fn news_never_leaks_truth() {
    let (mut camp, mut m) = sample_camp();
    let victim = camp.colonists[0].id;
    assert!(captivity::take_colonist(&mut camp, &mut m, victim, FactionKind::Barbarians.slot(), 1000).is_ok());

    // Fresh capture: known alive.
    assert_eq!(captivity::known_status(&camp.kidnapped[0]), NewsKind::Alive);
    let lines = captivity::known_lines(&camp);
    assert!(lines[0].to_english().contains("(alive)"), "{:?}", lines[0]);

    // Secretly executed or turned within 72h: player view still says alive, never leaks dead/turned.
    camp.kidnapped[0].state = CaptiveState::Dead { cause: DeathCause::Executed };
    camp.kidnapped[0].hours = 20;
    assert_eq!(captivity::known_status(&camp.kidnapped[0]), NewsKind::Alive);
    let text = captivity::known_lines(&camp)[0].to_english();
    assert!(!text.to_ascii_lowercase().contains("dead") && !text.to_ascii_lowercase().contains("executed"), "{text}");

    camp.kidnapped[0].state = CaptiveState::Turned { raids: 0 };
    camp.kidnapped[0].hours = 72;
    assert_eq!(captivity::known_status(&camp.kidnapped[0]), NewsKind::Unknown);
    let text72 = captivity::known_lines(&camp)[0].to_english();
    assert!(text72.contains("(unknown)"), "{text72}");
    assert!(!text72.to_ascii_lowercase().contains("fighting") && !text72.to_ascii_lowercase().contains("turned"), "{text72}");

    // Truth view (op 2) shows the real state and body summary.
    let truth = captivity::truth_lines(&camp)[0].to_english();
    assert!(truth.contains("turned") && truth.contains("body:"), "{truth}");

    // Learned death updates the player view.
    camp.kidnapped[0].news = News { what: NewsKind::Dead, hour: 80 };
    assert_eq!(captivity::known_status(&camp.kidnapped[0]), NewsKind::Dead);
    assert!(captivity::known_lines(&camp)[0].to_english().contains("Dead"));
}

#[test]
fn death_news_and_trait_scales() {
    let (mut camp, mut m) = sample_camp();
    let victim = camp.colonists[0].id;
    camp.colonists[0].traits = vec![Trait::IronWilled];
    camp.rt.rules.captive_death_news_percent = 100;
    camp.rt.rules.captive_escape_percent = 0;
    camp.rt.rules.captive_execute_enemy_percent = 0;
    camp.rt.rules.captive_turn_enemy_percent = 0;

    assert!(captivity::take_colonist(&mut camp, &mut m, victim, FactionKind::Barbarians.slot(), 1000).is_ok());
    assert!(captivity::set_fate(&mut camp, &mut m, "Stranger", "execute", 1000).is_ok());
    assert!(captivity::age_record(&mut camp, "Stranger", 24, m.seed, 25_000).is_ok());
    assert!(camp.kidnapped.is_empty(), "learned death closes the record");
    assert_eq!(camp.past.len(), 1);
    assert_eq!(camp.past[0].news, NewsKind::Dead);
    assert!(camp.memorials.iter().any(|mem| mem.name == "Stranger" && mem.cause == "died in captivity"));
}
