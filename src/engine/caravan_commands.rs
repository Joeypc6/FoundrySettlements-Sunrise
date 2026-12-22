//! `/foundry expedition ...`: CAR4 trading caravans; orders go into the caravan window's draft.

use super::commands::{Answer, id, int, player_of, with_camp, word};
use super::state::with_state;
use super::{DIMENSION, camp_of};
use crate::core::Line;
use crate::core::camp::Camp;
use crate::core::caravan::{CaravanDraft, Purpose};
use crate::core::caravan_trade::{self, MAX_ORDERS};
use crate::core::permissions::Action;
use crate::core::traders::SILVER;
use crate::core::ui::caravan::default_draft;
use crate::line;
use crate::tr;
use mod_api::*;

fn say(host: &mut dyn ServerHost, line: &Line) {
    let _ = host.commands().feedback(super::lang::text(line), false);
}

/// Runs a draft change for a player whose rank may manage the colony.
fn change(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    f: impl FnOnce(&mut Camp, &mut CaravanDraft) -> Result<Line, Line>,
) -> Answer {
    let uuid = player_of(source)?.uuid();
    with_camp(host, source, |host, camp| {
        if !camp.can(uuid, Action::ManageHuts) {
            return Err(Box::new(tr!(
                "message.foundry_settlements.no_manage_huts",
                "Your rank may not manage huts."
            )));
        }
        let mut draft = camp
            .caravan_draft
            .clone()
            .unwrap_or_else(|| default_draft(camp));
        let done = f(camp, &mut draft);
        match done {
            Ok(line) => {
                say(host, &line);
                Ok(1)
            }
            Err(line) => Err(Box::new(super::lang::text(&line))),
        }
    })
}

fn keep(camp: &mut Camp, draft: &CaravanDraft) {
    camp.caravan_draft = Some(draft.clone());
}

fn view(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    f: impl FnOnce(&Camp, u64) -> Vec<Line>,
) -> Answer {
    let player = player_of(source)?;
    let at = player
        .body(&*host)
        .and_then(|b| b.entity().position(&*host));
    let now = host
        .level(DIMENSION)
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0)
        .max(0) as u64;
    let lines = with_state(|s| camp_of(s, player.uuid(), at).map(|i| f(&s.camps[i], now)));
    let Some(lines) = lines else {
        return Err(Box::new(tr!(
            "message.foundry_settlements.no_camp_found",
            "You have no camp. Found one with /foundry found <name>."
        )));
    };
    for line in &lines {
        say(host, line);
    }
    Ok(1)
}

fn markets(camp: &Camp, _now: u64) -> Vec<Line> {
    let list = caravan_trade::markets(camp);
    if list.is_empty() {
        return vec![line!(
            "message.foundry_settlements.expedition_no_markets",
            "You know no settlement that will trade."
        )];
    }
    list.iter()
        .enumerate()
        .map(|(n, k)| {
            line!(
                "message.foundry_settlements.expedition_market",
                "%s: %s at %s, %s",
                n + 1,
                k.name.clone(),
                k.pos[0],
                k.pos[1]
            )
        })
        .collect()
}

fn offers(camp: &Camp, n: usize, now: u64) -> Vec<Line> {
    let Some(known) = caravan_trade::markets(camp).get(n.wrapping_sub(1)).copied() else {
        return vec![line!(
            "message.foundry_settlements.expedition_bad_market",
            "No such settlement. See /foundry expedition markets."
        )];
    };
    let Some((kind, purse, offers)) = caravan_trade::wares(camp, known, now) else {
        return Vec::new();
    };
    let level = camp.social_level();
    let mut out = vec![line!(
        "message.foundry_settlements.expedition_wares",
        "%s today (%s), %s silver to pay with:",
        known.name.clone(),
        kind.title(),
        purse
    )];
    out.extend(offers.iter().filter_map(|o| {
        let price = caravan_trade::price_to_buy(camp, known.faction, &o.item, o.lot, level)?;
        Some(line!(
            "message.foundry_settlements.expedition_ware",
            "  %s x%s: %s silver, %s lots",
            o.item.clone(),
            o.lot,
            price,
            o.left
        ))
    }));
    out
}

fn order(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    buy: bool,
) -> Answer {
    let item = id(cmd, "item").unwrap_or_default().to_owned();
    let count = int(cmd, "count").unwrap_or(0).max(0) as u32;
    change(host, source, |camp, draft| {
        if !caravan_trade::set_order(draft, &item, count, buy) {
            return Err(line!(
                "message.foundry_settlements.expedition_order_refused",
                "Orders are full (%s) or that item cannot be ordered.",
                MAX_ORDERS
            ));
        }
        keep(camp, draft);
        Ok(line!(
            "message.foundry_settlements.expedition_order_set",
            "Order set: %s x%s.",
            item.clone(),
            count
        ))
    })
}

pub fn all() -> Vec<CommandRegistration> {
    vec![
        Command::new("foundry expedition markets")
            .executes(|host, source, _| view(host, source, markets)),
        Command::new("foundry expedition offers <market:integer(1,64)>").executes(
            |host, source, cmd| {
                let n = int(cmd, "market").unwrap_or(0).max(0) as usize;
                view(host, source, |camp, now| offers(camp, n, now))
            },
        ),
        Command::new("foundry expedition market <market:integer(1,64)>").executes(
            |host, source, cmd| {
                let n = int(cmd, "market").unwrap_or(0).max(0) as usize;
                change(host, source, |camp, draft| {
                    let Some(k) = caravan_trade::markets(camp)
                        .get(n.wrapping_sub(1))
                        .map(|k| (*k).clone())
                    else {
                        return Err(line!(
                            "message.foundry_settlements.expedition_bad_market",
                            "No such settlement. See /foundry expedition markets."
                        ));
                    };
                    draft.purpose = Purpose::Trade {
                        site: Some(k.key),
                        faction: k.faction,
                    };
                    draft.destination = [k.pos[0], camp.center[1], k.pos[1]];
                    keep(camp, draft);
                    Ok(line!(
                        "message.foundry_settlements.expedition_destination",
                        "The next caravan trades with %s.",
                        k.name
                    ))
                })
            },
        ),
        Command::new("foundry expedition buy <item:id> <count:integer(0,4096)>")
            .executes(|host, source, cmd| order(host, source, cmd, true)),
        Command::new("foundry expedition sell <item:id> <count:integer(0,4096)>")
            .executes(|host, source, cmd| order(host, source, cmd, false)),
        Command::new("foundry expedition silver <count:integer(0,100000)>").executes(
            |host, source, cmd| {
                let count = int(cmd, "count").unwrap_or(0).max(0) as u32;
                change(host, source, |camp, draft| {
                    draft.manifest.remove(SILVER);
                    if count > 0 {
                        draft.manifest.insert(SILVER.to_owned(), count);
                    }
                    keep(camp, draft);
                    Ok(line!(
                        "message.foundry_settlements.expedition_silver",
                        "The next caravan takes %s silver.",
                        count
                    ))
                })
            },
        ),
        Command::new("foundry expedition join <who:word>").executes(|host, source, cmd| {
            let who = word(cmd, "who").unwrap_or_default().to_owned();
            change(host, source, |camp, draft| {
                let Some(found) = camp.by_name(&who) else {
                    return Err(line!(
                        "message.foundry_settlements.expedition_no_colonist",
                        "No colonist named %s.",
                        who.clone()
                    ));
                };
                let joined = match draft.members.iter().position(|&m| m == found) {
                    Some(at) => {
                        draft.members.remove(at);
                        line!(
                            "message.foundry_settlements.expedition_left",
                            "%s stays home.",
                            who.clone()
                        )
                    }
                    None => {
                        draft.members.push(found);
                        line!(
                            "message.foundry_settlements.expedition_joined",
                            "%s joins the caravan.",
                            who.clone()
                        )
                    }
                };
                keep(camp, draft);
                Ok(joined)
            })
        }),
        Command::new("foundry expedition send").executes(|host, source, _| {
            let now = host
                .level(DIMENSION)
                .and_then(|l| l.game_time(&*host))
                .unwrap_or(0)
                .max(0) as u64;
            change(host, source, |camp, draft| {
                let number = camp
                    .form_caravan(None, draft.clone(), now)
                    .map_err(|e| e.line())?;
                camp.caravan_draft = None;
                Ok(line!(
                    "message.foundry_settlements.expedition_formed",
                    "Caravan #%s is packing.",
                    number
                ))
            })
        }),
    ]
}
