//! #678: the colonists' ask about crafting a missing item (clickable chat) and `/foundry craft`.

use crate::core::camp::Camp;
use crate::core::craft_orders::CraftAsk;
use crate::core::craft_permission::{title, Answer, Station};
use crate::core::permissions::Action;
use crate::tr;
use mod_api::text::{TextClick, TextHover, TextStyle};
use mod_api::*;

fn button(label: Text, command: String, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    style.underlined = Some(true);
    style.click = Some(TextClick::RunCommand(command.clone()));
    style.hover = Some(TextHover::Text(Box::new(Text::literal(command))));
    label.with_style(style)
}

fn question(ask: &CraftAsk) -> Text {
    let who = if ask.who.is_empty() { "A colonist" } else { ask.who.as_str() };
    let from = ask.from.iter().map(|(i, n)| format!("{n} {}", title(i))).collect::<Vec<_>>().join(", ");
    let name = title(&ask.item);
    match ask.lacks {
        None => tr!("message.foundry_settlements.craft_ask", "%s: We are short of %s %s. May we craft it from %s?", who, ask.count, name, from),
        Some(Station::Furnace) => tr!("message.foundry_settlements.craft_ask_furnace", "%s: We are short of %s %s. May we craft it from %s? It needs a furnace, which the colony lacks.", who, ask.count, name, from),
        Some(_) => tr!("message.foundry_settlements.craft_ask_table", "%s: We are short of %s %s. May we craft it from %s? It needs a crafting table, which the colony lacks.", who, ask.count, name, from),
    }
}

fn buttons(item: &str) -> Text {
    button(tr!("message.foundry_settlements.craft_allow", "[Allow]"), format!("/foundry craft allow {item}"), "green")
        .append(Text::literal(" "))
        .append(button(tr!("message.foundry_settlements.craft_deny", "[Don't allow]"), format!("/foundry craft deny {item}"), "red"))
}

/// Sends the queued asks to the colony's managers.
pub(super) fn drain(host: &mut dyn ServerHost, camp: &mut Camp) {
    for ask in std::mem::take(&mut camp.rt.craft_asks) {
        super::tell(host, camp, || question(&ask).append(Text::literal(" ")).append(buttons(&ask.item)));
    }
}

fn parse(what: &str) -> Option<Option<Answer>> {
    match what {
        "allow" => Some(Some(Answer::Allowed)),
        "deny" => Some(Some(Answer::Refused)),
        "revoke" => Some(None),
        _ => None,
    }
}

/// `/foundry craft [allow|deny|revoke <item>] | keep <item> <count>`: shows or changes the saved answers.
pub(super) fn run(host: &mut dyn ServerHost, camp: &mut Camp, who: u128, what: Option<&str>, item: Option<&str>, keep: Option<u32>) -> Result<(), Text> {
    if let Some(what) = what {
        if !camp.admits(who) || !camp.can(who, Action::ManageHuts) {
            return Err(tr!("message.foundry_settlements.craft_denied", "You cannot change what the colony may craft."));
        }
        let usage = || tr!("message.foundry_settlements.craft_usage", "Use /foundry craft <allow|deny|revoke> <item>, or /foundry craft keep <item> <count>.");
        let item = item.filter(|i| i.contains(':')).ok_or_else(usage)?;
        if what == "keep" {
            camp.crafting.set_keep(item, keep.ok_or_else(usage)?);
        } else {
            camp.answer_craft(item, parse(what).ok_or_else(usage)?);
        }
    }
    for (item, answer) in &camp.crafting.answers {
        let state = match answer {
            Answer::Allowed => tr!("message.foundry_settlements.craft_state_allowed", "allowed"),
            Answer::Refused => tr!("message.foundry_settlements.craft_state_refused", "not allowed"),
        };
        let line = crate::trx!("message.foundry_settlements.craft_state", "Crafting %s: %s", Text::literal(title(item)), state);
        let _ = host.commands().feedback(line, false);
    }
    Ok(())
}
