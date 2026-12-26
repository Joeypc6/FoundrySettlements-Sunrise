//! SCALE2 (#865) adapter: `/foundry perf` and `/foundry cap`.

use super::lang::text;
use super::state::{State, with_state};
use crate::core::camp::Camp;
use crate::core::scheduler::{Cap, Cost, Part, Perf, Spent};
use crate::{line, tr};
use mod_api::*;
use std::sync::Mutex;

static PERF: Mutex<Option<Perf>> = Mutex::new(None);
/// Settlements and parts one report lists.
const LISTED: usize = 8;

fn with_perf<R>(f: impl FnOnce(&mut Perf) -> R) -> R {
    f(PERF.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Perf::default))
}

pub fn settlement(id: u32, spent: &Spent) {
    with_perf(|p| p.settlement(id, spent));
}

pub fn end_tick(spent: &Spent) {
    with_perf(|p| p.end_tick(spent));
}

pub fn reset() {
    *PERF.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn ms(ns: u64) -> String {
    format!("{:.2}", ns as f64 / 1e6)
}

fn dearest<T>(costs: impl IntoIterator<Item = (T, Cost)>) -> Vec<(T, Cost)> {
    let mut costs: Vec<_> = costs.into_iter().filter(|(_, c)| c.total > 0).collect();
    costs.sort_by_key(|(_, c)| std::cmp::Reverse(c.total));
    costs.truncate(LISTED);
    costs
}

/// `/foundry perf`: what the mod's last ticks cost, by subsystem and by settlement.
pub fn perf_lines() -> Vec<Text> {
    let report = with_perf(|p| p.report().clone());
    if report.ticks == 0 {
        return vec![tr!("message.foundry_settlements.perf_none", "No ticks were measured yet.")];
    }
    let row = |name: Text, cost: Cost| crate::trx!("message.foundry_settlements.perf_row", "%s: %s ms per tick, %s ms at most", name, super::lang::lit(ms(report.average(cost))), super::lang::lit(ms(cost.worst)));
    let mut out = vec![
        tr!("message.foundry_settlements.perf_head", "Last %s ticks: %s ms per tick, %s ms at most, %s ticks over 50 ms.", report.ticks, ms(report.average(report.tick)), ms(report.tick.worst), report.over_budget),
        tr!("message.foundry_settlements.perf_parts", "By subsystem:"),
    ];
    out.extend(dearest(Part::ALL.into_iter().map(|p| (p, report.parts[p as usize]))).into_iter().map(|(p, c)| row(super::lang::lit(p.key()), c)));
    out.push(tr!("message.foundry_settlements.perf_settlements", "By settlement:"));
    let (names, still) = with_state(|s| {
        let names: std::collections::HashMap<u32, String> = s.camps.iter().map(|c| (c.colony_id, c.name.clone())).collect();
        (names, s.camps.iter().filter(|c| c.clock.paused()).count())
    });
    for (id, cost) in dearest(report.settlements.iter().map(|(id, c)| (*id, *c))) {
        out.push(row(super::lang::lit(names.get(&id).cloned().unwrap_or_else(|| format!("#{id}"))), cost));
    }
    if still > 0 {
        out.push(tr!("message.foundry_settlements.perf_paused", "%s settlements stand still: none of their people are online.", still));
    }
    out
}

fn cap_lines(camp: &Camp) -> Vec<Text> {
    Cap::ALL
        .into_iter()
        .map(|cap| {
            let n = camp.cap_of(cap);
            if camp.caps.contains_key(&cap) {
                text(&line!("message.foundry_settlements.cap_own", "%s: %s (set for this settlement)", cap.key(), n))
            } else {
                text(&line!("message.foundry_settlements.cap_rule", "%s: %s (server rule)", cap.key(), n))
            }
        })
        .collect()
}

/// `/foundry cap <settlement> [<cap> <number|default>]`. A name's spaces are written as `_`.
pub fn cap_command(settlement: &str, change: Option<(&str, &str)>) -> Result<Vec<Text>, Text> {
    let wanted = settlement.replace('_', " ");
    let change = match change {
        None => None,
        Some((cap, value)) => {
            let usage = || tr!("message.foundry_settlements.cap_usage", "Caps are turrets, raiders, sieges (0 or 1), threats, quests; the last word is a number or default.");
            let cap = Cap::parse(cap).ok_or_else(usage)?;
            let n = if value.eq_ignore_ascii_case("default") { None } else { Some(value.parse::<u32>().map_err(|_| usage())?) };
            Some((cap, n))
        }
    };
    with_state(|s| {
        let State { camps, rules, dirty, .. } = s;
        let camp = camps
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case(settlement) || c.name.replace('_', " ").eq_ignore_ascii_case(&wanted))
            .ok_or_else(|| tr!("message.foundry_settlements.cap_no_settlement", "There is no settlement %s.", settlement.to_owned()))?;
        camp.rt.rules = rules.clone();
        if let Some((cap, n)) = change {
            camp.set_cap(cap, n);
            *dirty = true;
        }
        Ok(cap_lines(camp))
    })
}
