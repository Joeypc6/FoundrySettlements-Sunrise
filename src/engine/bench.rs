//! The fabrication bench block (BN1): using it opens the camp's fabrication orders.

use super::state::try_with_state;
use super::{camp_of, screens};
use crate::core::screens::Screen;
use mod_api::*;

/// Whether the player has a camp to open the bench for; `None` when the state is held.
pub(crate) fn bench_core(uuid: u128, pos: [i32; 3]) -> Option<bool> {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5];
    try_with_state(|s| camp_of(s, uuid, Some(at)).is_some())
}

pub struct BenchPart;

#[mod_api::sunrise_part]
impl BlockPart for BenchPart {
    /// Used: the fabrication window.
    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                if event.click.player == super::FAKE_UUID {
                    return Some(InteractionResult::Pass);
                }
                let Some(p) = host.player(event.click.player) else { return Some(InteractionResult::Pass) };
                // Held (a click made inside a host call under the lock): nothing opens now.
                let Some(camp) = bench_core(event.click.player, event.click.pos) else { return Some(InteractionResult::Pass) };
                if !camp {
                    let _ = p.tell(host, crate::tr!("message.foundry_settlements.no_camp", "You have no camp."));
                } else if let Err(e) = screens::open(host, p, Screen::Bench) {
                    let _ = p.tell(host, e);
                }
                Some(InteractionResult::SuccessServer)
            }
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

/// Registers the bench block's part.
pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(crate::core::bionics::BENCH);
    r.block_part(key, BenchPart);
}
