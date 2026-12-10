//! The butcher table block: using it opens the butcher table window.

use super::state::try_with_state;
use super::screens;
use crate::core::screens::Screen;
use mod_api::*;

/// Whether the player has a camp to open the table for; `None` when the state is held.
pub(crate) fn butcher_core(uuid: u128, pos: [i32; 3]) -> Option<Option<screens::CampKey>> {
    try_with_state(|s| {
        s.camps.iter().find(|c| c.admits(uuid) && crate::core::claims::Claim::of(c).holds(pos)).map(|c| (c.owner, c.name.clone()))
    })
}

pub struct ButcherPart;

#[mod_api::sunrise_part]
impl BlockPart for ButcherPart {
    /// Used: the butcher table window.
    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                if event.click.player == super::FAKE_UUID {
                    return Some(InteractionResult::Pass);
                }
                let Some(p) = host.player(event.click.player) else { return Some(InteractionResult::Pass) };
                // Held (a click made inside a host call under the lock): nothing opens now.
                let Some(camp) = butcher_core(event.click.player, event.click.pos) else { return Some(InteractionResult::Pass) };
                if camp.is_none() {
                    let _ = p.tell(host, crate::tr!("message.foundry_settlements.no_camp", "You have no camp."));
                } else if let Err(e) = screens::open_in(host, p, camp.unwrap(), Screen::Butcher(event.click.pos)) {
                    let _ = p.tell(host, e);
                }
                Some(InteractionResult::SuccessServer)
            }
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

/// Registers the butcher table block's part.
pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(crate::core::animals::BUTCHER_TABLE);
    r.block_part(key, ButcherPart);
}
