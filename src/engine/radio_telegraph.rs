//! #454 adapter: right-clicking a powered radio telegraph opens the trade window of a passing airship.

use mod_api::*;

use super::state::try_with_state;
use super::{camp_of, screens};
use crate::core::airship_trader::RADIO_TELEGRAPH;
use crate::core::permissions::Action;
use crate::core::screens::Screen;
use crate::tr;

pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.dimension != LevelDimension::Overworld || event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let pos = event.click.pos;
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    if level
        .block_state(&*host, pos)
        .and_then(|s| s.block().id(&*host))
        != Some(RADIO_TELEGRAPH)
    {
        return Flow::Continue;
    }
    let crouching = player
        .body(&*host)
        .and_then(|b| b.entity().is_crouching(&*host))
        .unwrap_or(false);
    if event.click.stack.is_some() && crouching {
        return Flow::Continue;
    }
    let at = player
        .body(&*host)
        .and_then(|b| b.entity().position(&*host));
    let uuid = player.uuid();
    let found = try_with_state(|s| {
        let camp = &s.camps[camp_of(s, uuid, at)?];
        Some((
            camp.can(uuid, Action::UseComms),
            camp.rt
                .powered_telegraphs
                .contains(&[pos[0], pos[1], pos[2]]),
            camp.airship_overhead(),
        ))
    })
    .flatten();
    let refusal = match found {
        None => Some(tr!(
            "message.foundry_settlements.no_camp",
            "You have no camp."
        )),
        Some((false, ..)) => Some(tr!(
            "message.foundry_settlements.no_use_comms",
            "Your rank may not use the radio."
        )),
        Some((_, false, _)) => Some(tr!(
            "message.foundry_settlements.telegraph_unpowered",
            "The radio telegraph has no power."
        )),
        Some((true, true, false)) => Some(tr!(
            "message.foundry_settlements.telegraph_static",
            "Only static: no airship is overhead."
        )),
        Some((true, true, true)) => screens::open(host, player, Screen::Trade).err(),
    };
    if let Some(text) = refusal {
        let _ = player.tell(host, text);
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}
