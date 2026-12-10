//! #333: the colonists' ask about cutting wild trees (clickable chat) and `/foundry wood`.

use crate::core::camp::Camp;
use crate::core::wood_permission::{Answer, Scope};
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

fn buttons(scope: Scope) -> Text {
    let cmd = |a: Answer| format!("/foundry wood {} {}", scope.key(), a.key());
    button(tr!("message.foundry_settlements.wood_allow", "[Allow]"), cmd(Answer::Allowed), "green")
        .append(Text::literal(" "))
        .append(button(tr!("message.foundry_settlements.wood_later", "[Not now]"), cmd(Answer::NotNow), "yellow"))
        .append(Text::literal(" "))
        .append(button(tr!("message.foundry_settlements.wood_never", "[Never]"), cmd(Answer::Never), "red"))
}

fn question(scope: Scope, who: &str) -> Text {
    let who = if who.is_empty() { "A colonist" } else { who };
    match scope {
        Scope::Inside => tr!("message.foundry_settlements.wood_ask_inside", "%s: We need logs. May we cut wild trees inside the border?", who),
        Scope::Outside => tr!("message.foundry_settlements.wood_ask_outside", "%s: We need logs. May we go out and cut trees beyond the border? It is riskier.", who),
    }
}

/// Sends the queued asks to the colony's managers.
pub(super) fn drain(host: &mut dyn ServerHost, camp: &mut Camp) {
    for (scope, who) in std::mem::take(&mut camp.rt.wood_asks) {
        super::tell(host, camp, || question(scope, &who).append(Text::literal(" ")).append(buttons(scope)));
    }
}

/// `/foundry wood [inside|outside] [allow|later|never|ask]`: shows or changes the saved answers.
pub(super) fn run(host: &mut dyn ServerHost, camp: &mut Camp, scope: Option<&str>, answer: Option<&str>, now: u64) -> Result<(), Text> {
    if let (Some(s), Some(a)) = (scope, answer) {
        let (Some(s), Some(a)) = (Scope::parse(s), Answer::parse(a)) else {
            return Err(tr!("message.foundry_settlements.wood_usage", "Use /foundry wood <inside|outside> <allow|later|never|ask>."));
        };
        camp.wood.set(s, a, now);
    }
    for s in [Scope::Inside, Scope::Outside] {
        let line = tr!("message.foundry_settlements.wood_state", "Wild trees %s: %s", s.key(), camp.wood.answer(s).key());
        let _ = host.commands().feedback(line, false);
    }
    Ok(())
}
