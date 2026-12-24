//! NET10 (#488): the building terminal block; a player's use opens AE2's terminal on the colony's network.

use super::state::try_with_state;
use super::{DIMENSION, FAKE_UUID, ae2_net, lang};
use crate::core::net_hub::{self, TERMINAL_BLOCK};
use crate::core::{Line, claims};
use crate::tr;
use mod_api::*;

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(TERMINAL_BLOCK);
    r.block_part(key, TerminalPart);
}

/// The state half of a player setting a terminal down; skipped while the state is held.
pub(super) fn placed_core(pos: [i32; 3]) {
    let _ = try_with_state(|s| {
        let list: Vec<claims::Claim> = s.camps.iter().map(claims::Claim::of).collect();
        if let Some(i) = claims::claimed_by(&list, pos) {
            s.camps[i].track_terminal(pos);
            s.dirty = true;
        }
    });
}

/// Whether `player` may use the terminal at `pos`; `None` while the state is held.
pub(super) fn use_core(player: u128, pos: [i32; 3]) -> Option<Result<(), Line>> {
    try_with_state(|s| {
        let allowed = net_hub::use_terminal(&mut s.camps, player, pos);
        s.dirty |= allowed.is_ok();
        allowed
    })
}

pub struct TerminalPart;

fn tell(host: &mut dyn ServerHost, player: u128, line: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, line);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for TerminalPart {
    /// Set down by a player: the colony reports it to its network (a use does it if the state is held now).
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(uuid) = event.placer.and_then(|p| p.uuid(host)) else {
            return;
        };
        if uuid == FAKE_UUID || host.level(DIMENSION) != Some(event.level) {
            return;
        }
        placed_core(event.pos);
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let host = match host {
            HostSide::Server(host) => host,
            HostSide::Client(_) => return Some(InteractionResult::Success),
        };
        let (player, pos) = (event.click.player, event.click.pos);
        if player == FAKE_UUID || !matches!(event.click.dimension, LevelDimension::Overworld) {
            return Some(InteractionResult::Pass);
        }
        if !ae2_net::installed(&*host) {
            tell(
                host,
                player,
                tr!(
                    "message.foundry_settlements.net_needs_ae2",
                    "This terminal needs AE2."
                ),
            );
            return Some(InteractionResult::SuccessServer);
        }
        let Some(allowed) = use_core(player, pos) else {
            return Some(InteractionResult::Pass);
        };
        match allowed {
            Err(why) => tell(host, player, lang::text(&why)),
            Ok(()) => {
                if !ae2_net::open_terminal(host, player, pos) {
                    tell(
                        host,
                        player,
                        tr!(
                            "message.foundry_settlements.net_offline",
                            "The colony network is offline: power the Network Hub and connect the cables."
                        ),
                    );
                }
            }
        }
        Some(InteractionResult::SuccessServer)
    }
}
