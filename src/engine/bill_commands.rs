//! `/foundry bill`: the production bills (#849) for items and tags the window does not list.

use super::commands::{Answer, player_of, with_view};
use crate::core::bills::{Bench, BillMode, MAX_BILLS, Refusal};
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::tr;
use mod_api::*;

pub(super) enum Order<'a> {
    List,
    Add { bench: &'a str, item: &'a str, count: u32 },
    /// Make until `target` are held; with `resume` rest until the stock is down to it.
    Until { id: u32, target: u32, resume: Option<u32> },
    Ingredient { id: u32, rule: &'a str, what: &'a str },
    Remove { id: u32 },
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let who = player_of(source)?.uuid();
    with_view(host, source, |camp, w| lines(camp, w, who, order))
}

fn lines(camp: &mut Camp, w: &dyn crate::core::World, who: u128, order: Order) -> Vec<Text> {
    if matches!(order, Order::List) {
        if camp.bills.is_empty() {
            return vec![tr!("message.foundry_settlements.bill_none", "There are no production bills.")];
        }
        return camp.bills.list.iter().map(|b| crate::trx!("message.foundry_settlements.bill_row", "#%s %s: %s", Text::literal(b.id.to_string()), Text::literal(b.item.clone()), super::lang::text(&camp.bill_state(b)))).collect();
    }
    if !camp.admits(who) || !camp.can(who, Action::ManageBills) {
        return vec![tr!("message.foundry_settlements.bill_denied", "You cannot change this settlement's bills.")];
    }
    let gone = || vec![tr!("message.foundry_settlements.bill_gone", "There is no such bill.")];
    let changed = |id: u32| vec![tr!("message.foundry_settlements.bill_changed", "Bill #%s was changed.", id)];
    match order {
        Order::List => Vec::new(),
        Order::Add { bench, item, count } => {
            let Some(bench) = Bench::parse(bench) else {
                return vec![tr!("message.foundry_settlements.bill_bench", "The benches are cook, smith, tailor, fabrication and craft.")];
            };
            vec![match camp.order_production(w, bench, item, BillMode::DoXTimes(count)) {
                Ok(id) => tr!("message.foundry_settlements.bill_added", "Bill #%s was added.", id),
                Err(Refusal::NoRecipe) => tr!("message.foundry_settlements.bill_no_recipe", "That bench has no recipe for this item."),
                Err(Refusal::Full) => tr!("message.foundry_settlements.bill_full", "A settlement holds at most %s bills.", MAX_BILLS),
            }]
        }
        Order::Until { id, target, resume } => {
            let Some(bill) = camp.bills.get_mut(id) else { return gone() };
            let target = target.clamp(1, crate::core::bills::MAX_COUNT);
            bill.mode = BillMode::DoUntilCount { target, pause_when_satisfied: resume.is_some(), unpause_at: resume.unwrap_or(target / 2).min(target - 1), is_paused: false };
            camp.bills_changed();
            changed(id)
        }
        Order::Ingredient { id, rule, what } => {
            let Some(bill) = camp.bills.get_mut(id) else { return gone() };
            let filter = &mut bill.allowed_ingredients;
            let (item, tag) = (what.to_owned(), format!("#{what}"));
            match rule {
                "allow" => drop(filter.allow.insert(item)),
                "deny" => drop(filter.deny.insert(item)),
                "allow_tag" => drop(filter.allow.insert(tag)),
                "deny_tag" => drop(filter.deny.insert(tag)),
                "clear" => {
                    for set in [&mut filter.allow, &mut filter.deny] {
                        set.retain(|x| *x != item && *x != tag);
                    }
                }
                _ => return vec![tr!("message.foundry_settlements.bill_rules", "The rules are allow, deny, allow_tag, deny_tag and clear.")],
            }
            camp.bills_changed();
            changed(id)
        }
        Order::Remove { id } => {
            if camp.withdraw_production(id).is_none() {
                return gone();
            }
            vec![tr!("message.foundry_settlements.bill_removed", "Bill #%s was removed.", id)]
        }
    }
}
