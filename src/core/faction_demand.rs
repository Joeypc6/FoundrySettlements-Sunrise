//! #449: a hostile faction demands goods or a colonist; refusing (or not answering) brings its raid.

use super::camp::Camp;
use super::kidnap;
use super::line::{Arg, Line};
use super::raids::{self, Start};
use super::recreation::roll;
use super::traders::{DAY, SILVER};
use super::{ColonistId, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Ticks of manager-online time the colony has to answer.
pub const ANSWER_TICKS: u64 = DAY;
/// Most time one pass counts, so an unloaded stretch never eats the deadline.
const MAX_STEP: u64 = 1200;
const RAID_RETRY: u64 = 200;
const MIN_FOR_COLONIST: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Want {
    Goods { item: String, count: u32 },
    Colonist { id: ColonistId, name: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Demand {
    /// Buttons carry it, so a stale window cannot answer a later demand.
    pub serial: u32,
    pub faction: u8,
    pub want: Want,
    pub left: u64,
    pub seen: u64,
    /// The click waiting for the next tick: `Some(true)` gives.
    pub answer: Option<bool>,
    /// Refused, and the raid is still looking for its chance.
    pub refused: bool,
}

fn hostile(camp: &Camp) -> Vec<u8> {
    camp.factions
        .hostile_ids()
        .into_iter()
        // Machines ask for nothing.
        .filter(|&id| raids::culture_of_faction(id).is_some_and(|c| c != raids::Culture::Construct))
        .collect()
}

fn hand_over_pool(camp: &Camp) -> Vec<(ColonistId, String)> {
    camp.colonists
        .iter()
        .enumerate()
        .filter(|&(i, _)| !camp.colonist_away_on_caravan(i))
        .map(|(_, c)| c)
        .filter(|c| {
            c.prisoner.is_none()
                && c.child_until.is_none()
                && c.leaving.is_none()
                && !c.body.is_dead()
                && !kidnap::is_captive(camp, c.id)
        })
        .map(|c| (c.id, c.name.clone()))
        .collect()
}

pub fn eligible(camp: &Camp) -> bool {
    camp.trade.events.demand.is_none()
        && camp.rt.raid_settings.enabled
        && camp.raids.enabled
        && camp.raids.active.is_none()
        && !hostile(camp).is_empty()
}

/// The demand's one sentence, for the chat note and the window.
pub fn describe(camp: &Camp, d: &Demand) -> Line {
    let who = kidnap::faction_title(camp, d.faction);
    match &d.want {
        Want::Goods { item, count } => line!(
            "message.foundry_settlements.faction_demand_goods",
            "%s demand %s x %s.",
            who,
            *count,
            Arg::item(item.clone())
        ),
        Want::Colonist { name, .. } => line!(
            "message.foundry_settlements.faction_demand_colonist",
            "%s demand that you hand over %s.",
            who,
            name
        ),
    }
}

pub(crate) fn open(camp: &mut Camp, now: u64, seed: u64) -> bool {
    if !eligible(camp) {
        return false;
    }
    let factions = hostile(camp);
    let faction = factions[(roll(seed) % factions.len() as u64) as usize];
    let pool = hand_over_pool(camp);
    let n = pool.len() as u32;
    let pick = roll(seed ^ 0xDE4A);
    let want = if pool.len() >= MIN_FOR_COLONIST && pick % 4 == 0 {
        let (id, name) = pool[(roll(pick) % pool.len() as u64) as usize].clone();
        Want::Colonist { id, name }
    } else {
        let (item, count) = match pick % 3 {
            0 => (SILVER, 50 + 10 * n),
            1 => ("minecraft:iron_ingot", 8 + 2 * n),
            _ => ("minecraft:bread", 16 + 4 * n),
        };
        Want::Goods {
            item: item.to_owned(),
            count,
        }
    };
    let demand = Demand {
        serial: (now / 20) as u32,
        faction,
        want,
        left: ANSWER_TICKS,
        seen: now,
        answer: None,
        refused: false,
    };
    let note = describe(camp, &demand);
    camp.rt.jail.notes.push(note);
    camp.trade.events.demand = Some(demand);
    true
}

/// Records a click; the tick applies it, since giving needs the world.
pub fn answer(camp: &mut Camp, serial: u32, give: bool) {
    if let Some(d) = camp
        .trade
        .events
        .demand
        .as_mut()
        .filter(|d| d.serial == serial && !d.refused)
    {
        d.answer = Some(give);
    }
}

pub(crate) fn step(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let Some(mut d) = camp.trade.events.demand.take() else {
        return;
    };
    if d.refused {
        if now >= d.seen.saturating_add(RAID_RETRY) {
            d.seen = now;
            if raid(camp, w, &d) {
                return;
            }
        }
        camp.trade.events.demand = Some(d);
        return;
    }
    let passed = now.saturating_sub(d.seen).min(MAX_STEP);
    d.seen = now;
    if w.any_online(&camp.permissions.managers(camp.owner)) {
        d.left = d.left.saturating_sub(passed);
    }
    match d.answer.take() {
        Some(true) if give(camp, w, &d.want, now) => return,
        Some(false) => d.left = 0,
        _ => {}
    }
    if d.left == 0 {
        d.refused = true;
        let who = kidnap::faction_title(camp, d.faction);
        camp.rt.jail.notes.push(line!(
            "message.foundry_settlements.faction_demand_refused",
            "You refused %s. They are coming.",
            who
        ));
        if raid(camp, w, &d) {
            return;
        }
    }
    camp.trade.events.demand = Some(d);
}

/// Whether the refused demand is finished with: its raid is out, or raids can no longer happen.
fn raid(camp: &mut Camp, w: &mut dyn World, d: &Demand) -> bool {
    if w.peaceful() || !camp.rt.raid_settings.enabled || !camp.raids.enabled {
        return true;
    }
    // A colony with nobody free is left alone until someone is.
    if !camp.has_free_colonist() || !raids::server_has_room(camp) {
        return false;
    }
    // The demand itself was the major threat; its raid is not another.
    if raids::send(camp, w, true, raids::culture_of_faction(d.faction), None, None) != Start::Started {
        return false;
    }
    if let Some(active) = camp.raids.active.as_mut() {
        active.faction = Some(d.faction);
    }
    true
}

/// Whether the demand is settled; false keeps it open.
fn give(camp: &mut Camp, w: &mut dyn World, want: &Want, now: u64) -> bool {
    match want {
        Want::Goods { item, count } => {
            let have: u32 = camp
                .rt
                .stockpiles
                .iter()
                .filter_map(|&p| w.container(p))
                .map(|c| c.get(item.as_str()).copied().unwrap_or(0))
                .sum();
            if have < *count {
                camp.rt.jail.notes.push(line!(
                    "message.foundry_settlements.faction_demand_short",
                    "The stockpile holds only %s of %s.",
                    have,
                    *count
                ));
                return false;
            }
            let mut left = *count;
            for &p in &camp.rt.stockpiles {
                if left == 0 {
                    break;
                }
                left -= w.stock_take(p, item, left).min(left);
            }
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.faction_demand_paid",
                "The goods are handed over. They leave you alone."
            ));
            true
        }
        Want::Colonist { id, name } => {
            let id = *id;
            // The demand stays open until they are back.
            if camp.held_by_caravan(id) {
                return false;
            }
            if !hand_over_pool(camp).iter().any(|(c, _)| *c == id) {
                camp.rt.jail.notes.push(line!(
                    "message.foundry_settlements.faction_demand_gone",
                    "%s is no longer here to hand over. The demand is dropped.",
                    name
                ));
                return true;
            }
            w.dismiss(id);
            camp.remove(id);
            camp.rt.last_pos.remove(&id);
            camp.on_colonist_banished(now);
            for o in camp.colonists.iter_mut() {
                o.bonds.colonists.remove(&id.0);
            }
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.faction_demand_given",
                "%s was handed over.",
                name
            ));
            true
        }
    }
}
