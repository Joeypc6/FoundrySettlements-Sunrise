//! KIDNAP K6: ransom demands on captive time and queued stockpile payment (`KIDNAP.md` 6.1).

use super::camp::Camp;
use super::captivity::{self, PURPOSE_DEMAND_HOUR};
use super::downed_fate;
use super::kidnap::{self, CaptiveState, Demand, FLAG_DEMAND_MADE, KidnappedRecord, News, NewsKind};
use super::permissions::Action;
use super::pvp::RansomDue;
use super::rules::Rules;
use super::traders::SILVER;
use super::{Line, World};
use crate::line;

/// Captive hours a ransomed colonist takes to walk home safely (`KIDNAP.md` 6.1).
pub const WALK_HOURS: u32 = 6;
/// Most silver a colony may ask for one of its captives.
pub const MAX_PVP_RANSOM: u32 = 6_400;

/// A colony captor's demand on its captive; false while an earlier one is still open.
pub(crate) fn captor_demand(rec: &mut KidnappedRecord, silver: u32, open_hours: u32) -> bool {
    if is_open(rec) {
        return false;
    }
    rec.demand = Some(Demand { amount: silver, until: rec.hours.saturating_add(open_hours) });
    rec.flags |= FLAG_DEMAND_MADE;
    rec.info.demanded = true;
    true
}

/// Deterministic captive hour at which the single ransom demand opens (`captive_demand_from_hour..=captive_demand_to_hour`).
pub fn demand_hour(record: &KidnappedRecord, rules: &Rules, world_seed: u64, camp_seed: u64) -> u32 {
    let to = rules.captive_demand_to_hour.max(1) as u32;
    let from = (rules.captive_demand_from_hour.max(1) as u32).min(to);
    let span = u64::from(to - from) + 1;
    let mut rng = captivity::roll(world_seed, camp_seed, record.info.record_id, record.info.since, PURPOSE_DEMAND_HOUR, 0);
    from + (rng.next_u64() % span) as u32
}

/// Whether `record` currently has an open ransom demand at its captive hour.
pub fn is_open(record: &KidnappedRecord) -> bool {
    record.demand.is_some_and(|d| record.hours < d.until)
}

/// Whole captive hours left on `record`'s open ransom demand, if any.
pub fn hours_left(record: &KidnappedRecord) -> Option<u32> {
    let d = record.demand?;
    (record.hours < d.until).then(|| d.until - record.hours)
}

fn count_silver(camp: &Camp, w: &dyn World) -> u32 {
    camp.rt
        .stockpiles
        .iter()
        .filter_map(|&p| w.container(p))
        .map(|c| c.get(SILVER).copied().unwrap_or(0))
        .sum()
}

fn take_silver(camp: &Camp, w: &mut dyn World, cost: u32) {
    let mut left = cost;
    for &p in &camp.rt.stockpiles {
        if left == 0 {
            break;
        }
        left -= w.stock_take(p, SILVER, left).min(left);
    }
}

fn set_demand(camp: &mut Camp, idx: usize, open_hours: u32) -> (u32, String, u8) {
    let rec = &mut camp.kidnapped[idx];
    let amount = if rec.info.ransom > 0 {
        rec.info.ransom
    } else {
        let cost = downed_fate::ransom_cost(rec.colonist.level());
        rec.info.ransom = cost;
        cost
    };
    let until = rec.hours.saturating_add(open_hours);
    rec.demand = Some(Demand { amount, until });
    rec.flags |= FLAG_DEMAND_MADE;
    rec.info.demanded = true;
    rec.news = News { what: NewsKind::Alive, hour: rec.hours };
    let name = rec.info.name.clone();
    let faction = rec.info.faction;
    (amount, name, faction)
}

fn open_demand(camp: &mut Camp, idx: usize) -> Line {
    let open_hours = camp.rt.rules.captive_ransom_hours.max(1) as u32;
    let (amount, name, faction) = set_demand(camp, idx, open_hours);
    let who = kidnap::faction_title(camp, faction);
    let cmd_name = name.replace(' ', "_");
    line!(
        "message.foundry_settlements.ransom_demand",
        "%s demand %s silver for %s (%s h left; /foundry ransom pay %s).",
        who,
        amount,
        name,
        open_hours,
        cmd_name
    )
}

pub(crate) fn event_offer_eligible(camp: &Camp, rec: &KidnappedRecord) -> bool {
    rec.state == CaptiveState::Held
        && rec.hours < u32::MAX
        && !rec.info.demanded
        && rec.demand.is_none()
        && (rec.flags & FLAG_DEMAND_MADE) == 0
        && rec.rumour.is_none()
        && rec.reveal.is_none()
        && (camp.factions.get(rec.info.faction).is_some() || super::factions::FactionKind::from_id(rec.info.faction).is_some())
}

/// Opens the one-time event ransom for a deterministically selected held captive.
pub(crate) fn event_offer(camp: &mut Camp, selection: u64) -> Option<Line> {
    let eligible: Vec<usize> = camp
        .kidnapped
        .iter()
        .enumerate()
        .filter(|(_, rec)| event_offer_eligible(camp, rec))
        .map(|(idx, _)| idx)
        .collect();
    if eligible.is_empty() {
        return None;
    }
    let idx = eligible[(selection % eligible.len() as u64) as usize];
    let (amount, name, faction) = set_demand(camp, idx, 24);
    let open_hours = camp.kidnapped[idx].demand.unwrap().until - camp.kidnapped[idx].hours;
    let who = kidnap::faction_title(camp, faction);
    let cmd_name = name.replace(' ', "_");
    Some(line!(
        "message.foundry_settlements.ransom_offer",
        "%s offers %s back for %s silver (%s h left; /foundry ransom pay %s).",
        who,
        name,
        amount,
        open_hours,
        cmd_name
    ))
}

/// Debug helper (`foundry captive demand <name>`): opens a demand immediately for a held captive.
pub fn force_demand(camp: &mut Camp, name: &str) -> Result<Line, Line> {
    let Some(idx) = captivity::find_record(camp, name) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let rec = &camp.kidnapped[idx];
    if rec.state != CaptiveState::Held {
        return Err(line!("error.foundry_settlements.ransom_not_held", "%s is not currently held.", rec.info.name.clone()));
    }
    if is_open(rec) {
        return Err(line!("error.foundry_settlements.ransom_already_open", "A ransom demand is already open for %s.", rec.info.name.clone()));
    }
    let note = open_demand(camp, idx);
    camp.rt.jail.notes.push(note.clone());
    Ok(note)
}

/// Queues a ransom payment for `record_id` by `player`; checked and applied on the next camp tick.
pub fn queue_pay(camp: &mut Camp, record_id: u32, player: u128) -> Result<(), Line> {
    if !camp.can(player, Action::ManageHuts) {
        return Err(line!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
    }
    let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == record_id) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", record_id));
    };
    match rec.demand {
        None if (rec.flags & FLAG_DEMAND_MADE) == 0 => {
            return Err(line!("error.foundry_settlements.ransom_not_yet", "No ransom has been demanded for %s yet.", rec.info.name.clone()));
        }
        None => {
            return Err(line!("error.foundry_settlements.ransom_closed", "The ransom offer for %s has expired.", rec.info.name.clone()));
        }
        Some(d) if rec.hours >= d.until => {
            return Err(line!("error.foundry_settlements.ransom_closed", "The ransom offer for %s has expired.", rec.info.name.clone()));
        }
        Some(_) => {}
    }
    camp.rt.captivity.pay_queue.push((record_id, player));
    Ok(())
}

/// Queues a ransom payment for the captive with this record number or name (spaces or underscores) by `player`.
pub fn queue_pay_by_name(camp: &mut Camp, name: &str, player: u128) -> Result<(), Line> {
    if !camp.can(player, Action::ManageHuts) {
        return Err(line!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
    }
    if let Some(id) = name.parse::<u32>().ok().filter(|n| camp.kidnapped.iter().any(|r| r.info.record_id == *n)) {
        return queue_pay(camp, id, player);
    }
    let spaced = name.replace('_', " ");
    let named: Vec<&KidnappedRecord> = camp.kidnapped.iter().filter(|r| r.info.name.eq_ignore_ascii_case(name) || r.info.name.eq_ignore_ascii_case(&spaced)).collect();
    let open: Vec<u32> = named.iter().filter(|r| is_open(r)).map(|r| r.info.record_id).collect();
    let record_id = match (open.as_slice(), named.first()) {
        ([one], _) => *one,
        ([], Some(first)) => first.info.record_id,
        ([], None) => return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name)),
        _ => {
            let numbers = open.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
            return Err(line!("error.foundry_settlements.ransom_same_name", "Several captives named %s have a demand: use /foundry ransom pay with a number (%s).", spaced, numbers));
        }
    };
    queue_pay(camp, record_id, player)
}

fn process_one_payment(camp: &mut Camp, w: &mut dyn World, record_id: u32, player: u128, now: u64) {
    if !camp.can(player, Action::ManageHuts) {
        return;
    }
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else {
        return;
    };
    let Some(demand) = camp.kidnapped[idx].demand else {
        return;
    };
    if camp.kidnapped[idx].hours >= demand.until {
        return;
    }
    match camp.kidnapped[idx].state {
        CaptiveState::Dead { .. } => {
            let name = camp.kidnapped[idx].info.name.clone();
            let id = camp.kidnapped[idx].info.record_id;
            let hour = camp.kidnapped[idx].hours;
            camp.kidnapped[idx].demand = None;
            camp.kidnapped[idx].news = News { what: NewsKind::Dead, hour };
            super::captive_thoughts::on_learned_death(camp, id, &name, now);
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.ransom_dead",
                "No silver was taken: word came back that %s is already dead.",
                name
            ));
            captivity::close_record(camp, idx, NewsKind::Dead, now);
            return;
        }
        CaptiveState::Held | CaptiveState::Captured { .. } => {}
        _ => {
            camp.kidnapped[idx].demand = None;
            return;
        }
    }
    let cost = demand.amount;
    let captor = match camp.kidnapped[idx].state {
        CaptiveState::Captured { by } => Some(by),
        _ => None,
    };
    let have = count_silver(camp, w);
    if have < cost {
        camp.rt.jail.notes.push(line!("error.foundry_settlements.ransom_short", "Not enough silver in the stockpile: need %s, have %s.", cost, have));
        return;
    }
    take_silver(camp, w, cost);
    if let Some(captor) = captor {
        let name = camp.kidnapped[idx].info.by_kind.clone();
        camp.pvp.ransom_due.push(RansomDue { captor, name, silver: cost });
    }
    let rec = &mut camp.kidnapped[idx];
    let captive_name = rec.info.name.clone();
    rec.demand = None;
    let arrives = rec.hours.saturating_add(WALK_HOURS);
    rec.state = CaptiveState::Escaping { arrives, safe: true };
    rec.state_hour = rec.hours;
    rec.news = News { what: NewsKind::Alive, hour: rec.hours };
    camp.rt.jail.notes.push(line!("message.foundry_settlements.ransom_paid", "%s was ransomed for %s silver and is on the way home.", captive_name, cost));
}

/// Applies all queued ransom payments in one step so duplicate presses only charge once.
pub fn process_queue(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if camp.rt.captivity.pay_queue.is_empty() {
        return;
    }
    let queued = std::mem::take(&mut camp.rt.captivity.pay_queue);
    for (record_id, player) in queued {
        process_one_payment(camp, w, record_id, player, now);
    }
}

/// Social pass over captives: expires overdue demands, opens due demands, and drains queued payments.
pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let world_seed = w.world_seed();
    let camp_seed = camp.seed();
    let rules = camp.rt.rules.clone();
    let mut notes = Vec::new();
    for i in 0..camp.kidnapped.len() {
        if let Some(d) = camp.kidnapped[i].demand {
            if camp.kidnapped[i].hours >= d.until {
                let name = camp.kidnapped[i].info.name.clone();
                camp.kidnapped[i].demand = None;
                notes.push(line!("message.foundry_settlements.ransom_expired", "%s's captors stopped waiting.", name));
            }
            continue;
        }
        let rec = &camp.kidnapped[i];
        if (rec.flags & FLAG_DEMAND_MADE) != 0 || rec.state != CaptiveState::Held || rec.rumour.is_some() || rec.reveal.is_some() {
            continue;
        }
        if rec.hours >= demand_hour(rec, &rules, world_seed, camp_seed) {
            notes.push(open_demand(camp, i));
        }
    }
    camp.rt.jail.notes.extend(notes);
    process_queue(camp, w, now);
}
