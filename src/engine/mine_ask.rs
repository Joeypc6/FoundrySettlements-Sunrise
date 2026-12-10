//! #511: clickable prompt when a build needs mineable material.

use crate::core::camp::Camp;
use crate::core::mine_ask::Answer;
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

fn buttons() -> Text {
    button(
        tr!("message.foundry_settlements.mine_later", "[Not now]"),
        "/foundry mine later".into(),
        "yellow",
    )
    .append(Text::literal(" "))
    .append(button(
        tr!("message.foundry_settlements.mine_never", "[Never]"),
        "/foundry mine never".into(),
        "red",
    ))
}

pub(super) fn drain(host: &mut dyn ServerHost, camp: &mut Camp) {
    for (material, who) in std::mem::take(&mut camp.rt.mine_asks) {
        let who = if who.is_empty() { "A colonist" } else { &who };
        let material = match material.as_str() {
            "cobblestone" => tr!("message.foundry_settlements.mine_cobblestone", "cobblestone"),
            "stone" => tr!("message.foundry_settlements.mine_stone", "stone"),
            _ => tr!("message.foundry_settlements.mine_ore", "ore"),
        };
        let question = crate::trx!(
            "message.foundry_settlements.mine_ask",
            "%s: We are out of %s. Shall we start a mine?",
            Text::literal(who),
            material
        );
        super::tell(host, camp, || question.clone().append(Text::literal(" ")).append(buttons()));
    }
}

pub(super) fn run(host: &mut dyn ServerHost, camp: &mut Camp, answer: Option<&str>, now: u64) -> Result<(), Text> {
    if let Some(answer) = answer {
        let Some(answer) = Answer::parse(answer) else {
            return Err(tr!("message.foundry_settlements.mine_usage", "Use /foundry mine <ask|later|never>."));
        };
        camp.mining.set(answer, now);
    }
    let line = tr!(
        "message.foundry_settlements.mine_state",
        "Starting a mine: %s",
        camp.mining.answer.key()
    );
    let _ = host.commands().feedback(line, false);
    Ok(())
}
