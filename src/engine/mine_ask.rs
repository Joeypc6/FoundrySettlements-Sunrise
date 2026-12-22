//! #511: `/foundry mine`, the saved answer about starting a mine (the question is a colonist request).

use crate::core::camp::Camp;
use crate::core::mine_ask::Answer;
use crate::tr;
use mod_api::*;

fn parse_camp_token(token: &str) -> Option<(u128, String)> {
    let (owner, name) = token.split_at_checked(32)?;
    if name.len() % 2 != 0 { return None; }
    let bytes = name.as_bytes().chunks_exact(2).map(|pair| {
        u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()
    }).collect::<Option<Vec<_>>>()?;
    Some((u128::from_str_radix(owner, 16).ok()?, String::from_utf8(bytes).ok()?))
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
    super::zone_tool::cancel_for(host, player);
    super::screens::open_in(host, player, key, crate::core::screens::Screen::Build(crate::core::ui::build_window::MINING_SLOT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spot_token_identifies_the_originating_camp() {
        let token = format!("{:032x}{}", 42, "München colony".bytes().map(|b| format!("{b:02x}")).collect::<String>());
        assert_eq!(parse_camp_token(&token), Some((42, "München colony".to_owned())));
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
