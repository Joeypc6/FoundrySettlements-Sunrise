//! ENDGAME (#863) adapter: right-clicking a Helm Console or a Victory Plaque, and `/foundry ark`.

use mod_api::*;

use super::commands::{Answer, player_of, with_view};
use super::state::{State, try_with_state};
use super::{camp_of, lang, screens};
use crate::core::Pos;
use crate::core::claims::Claim;
use crate::core::endgame::{self, Ask, PLAQUE, Part};
use crate::core::ui::ark;
use crate::tr;

pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.dimension != LevelDimension::Overworld || event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let pos = event.click.pos;
    let Some(player) = host.player(event.click.player) else { return Flow::Continue };
    let Some(level) = player.level(&*host) else { return Flow::Continue };
    let block = level.block_state(&*host, pos).and_then(|s| s.block().id(&*host));
    let helm = block == Some(Part::Helm.block());
    if !helm && block != Some(PLAQUE) {
        return Flow::Continue;
    }
    let body = player.body(&*host).map(|b| b.entity());
    if event.click.stack.is_some() && body.and_then(|b| b.is_crouching(&*host)).unwrap_or(false) {
        return Flow::Continue;
    }
    let at = body.and_then(|b| b.position(&*host));
    let uuid = player.uuid();
    let pos = [pos[0], pos[1], pos[2]];
    let known = try_with_state(|s| touch(s, uuid, at, pos, helm)).flatten();
    let refusal = match (known, ark::screen()) {
        (None, _) => Some(tr!("message.foundry_settlements.no_camp", "You have no camp.")),
        (Some(true), Some(screen)) => screens::open(host, player, screen).err(),
        (Some(_), _) => Some(tr!("message.foundry_settlements.ark_silent", "It stays silent: your settlement does not know this craft.")),
    };
    if let Some(text) = refusal {
        let _ = player.tell(host, text);
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

/// Whether the settlement knows the block used at `pos`; a helm its people use becomes their ark's.
pub(super) fn touch(s: &mut State, player: u128, at: Option<[f64; 3]>, pos: Pos, helm: bool) -> Option<bool> {
    let i = camp_of(s, player, at)?;
    let camp = &mut s.camps[i];
    if !Claim::of(camp).holds(pos) || !camp.admits(player) {
        return Some(false);
    }
    if helm && camp.is_manager(player) {
        camp.endgame.helm = Some(pos);
        camp.rt.endgame.look_again();
        s.dirty = true;
    }
    Some(endgame::discovered(&s.camps[i]))
}

/// What `/foundry ark` is asked for.
pub(super) enum Order<'a> {
    Status,
    Do(Ask),
    Board(&'a str),
    Chronicle,
}

pub(super) fn run(host: &mut dyn ServerHost, source: &CommandSource, order: Order) -> Answer {
    let who = player_of(source)?.uuid();
    with_view(host, source, |camp, w| {
        if !camp.admits(who) {
            return vec![tr!("message.foundry_settlements.ark_hidden", "You cannot see this settlement's ark.")];
        }
        let now = crate::core::World::time(w);
        match order {
            Order::Do(ask) => {
                let (Ok(answer) | Err(answer)) = endgame::act(camp, w, who, ask, now);
                vec![lang::text(&answer)]
            }
            Order::Board(name) => {
                let Some(id) = camp.by_name(name) else {
                    return vec![tr!("message.foundry_settlements.expedition_no_colonist", "No colonist named %s.", name)];
                };
                match endgame::toggle_passenger(camp, who, id) {
                    Err(why) => vec![lang::text(&why)],
                    Ok(()) if camp.endgame.passengers.contains(&id) => vec![tr!("message.foundry_settlements.ark_will_board", "%s will board the ark.", name)],
                    Ok(()) => vec![tr!("message.foundry_settlements.ark_will_stay", "%s stays.", name)],
                }
            }
            Order::Status => match (camp.endgame.startup, camp.endgame.helm.and_then(|helm| endgame::survey(w, helm))) {
                (Some(s), _) if s.stable(now) => vec![tr!("ui.foundry_settlements.ark_ready", "The reactor is stable: the ark can leave.")],
                (Some(s), _) => vec![lang::text(&crate::line!(
                    "ui.foundry_settlements.ark_running",
                    "Stable in %s hours; waves so far: %s",
                    (s.ready - now).div_ceil(crate::core::timing::MC_HOUR),
                    s.wave
                ))],
                (None, None) => vec![tr!("message.foundry_settlements.ark_no_helm", "Use a Helm Console of the ark first.")],
                (None, Some(found)) => {
                    let problems = endgame::problems(camp, &found);
                    if problems.is_empty() { vec![tr!("ui.foundry_settlements.ark_complete", "The ark is complete.")] } else { problems.iter().map(lang::text).collect() }
                }
            },
            Order::Chronicle if camp.endgame.victories.is_empty() => vec![tr!("message.foundry_settlements.chronicle_empty", "Nobody has left this settlement for the sky yet.")],
            Order::Chronicle => camp.endgame.victories.iter().flat_map(ark::lines).map(|l| lang::text(&l)).collect(),
        }
    })
}
