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

fn camp_token(camp: &Camp) -> String {
    format!("{:032x}{}", camp.owner, camp.name.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>())
}

fn parse_camp_token(token: &str) -> Option<(u128, String)> {
    let (owner, name) = token.split_at_checked(32)?;
    if name.len() % 2 != 0 { return None; }
    let bytes = name.as_bytes().chunks_exact(2).map(|pair| {
        u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()
    }).collect::<Option<Vec<_>>>()?;
    Some((u128::from_str_radix(owner, 16).ok()?, String::from_utf8(bytes).ok()?))
}

fn buttons(camp: &Camp) -> Text {
    button(
        tr!("message.foundry_settlements.mine_spot", "[Pick a spot]"),
        format!("/foundry mine spot {}", camp_token(camp)),
        "green",
    )
    .append(Text::literal(" "))
    .append(button(
        tr!("message.foundry_settlements.mine_later", "[Not now]"),
        "/foundry mine later".into(),
        "yellow",
    ))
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
        super::tell(host, camp, || question.clone().append(Text::literal(" ")).append(buttons(camp)));
    }
}

pub(super) fn pick_spot(host: &mut dyn ServerHost, player: PlayerRef, token: &str) -> Result<(), Text> {
    let key = parse_camp_token(token).ok_or_else(|| tr!("message.foundry_settlements.no_camp_found", "You have no camp. Found one with /foundry found <name>."))?;
    let allowed = super::state::with_state(|state| {
        let Some(camp) = state.camps.iter().find(|camp| camp.owner == key.0 && camp.name == key.1) else { return false };
        camp.admits(player.uuid()) && camp.can(player.uuid(), crate::core::permissions::Action::ManageHuts)
    });
    if !allowed {
        return Err(tr!("message.foundry_settlements.mine_spot_denied", "You cannot manage zones in this colony."));
    }
    super::state::with_state(|state| state.build_selections.clear(player.uuid()));
    super::deconstruct::cancel_for_player(host, player);
    super::zone_tool::start_draw(host, player, key, crate::core::camp::ZoneKind::Mine);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spot_token_identifies_the_originating_camp() {
        let camp = Camp::new(42, "München colony", [0, 0, 0]);
        assert_eq!(parse_camp_token(&camp_token(&camp)), Some((42, "München colony".to_owned())));
        assert_eq!(parse_camp_token("invalid"), None);
        assert_eq!(parse_camp_token(&format!("{:032x}f", 42)), None);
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
