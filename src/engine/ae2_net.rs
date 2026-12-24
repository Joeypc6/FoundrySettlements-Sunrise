//! The only calls into AE2 for the infrastructure cable (optional): each cable is a backbone node of its network.

use crate::core::net_cable::CABLE_BLOCK;
use crate::core::power::PowerGrid;
use mod_api::{CreativeTabOutput, CreativeTabVisibility, Host, HostSide, LevelRef, ServerHost};

/// Takes the cable out of the creative tabs, and so out of item lists, while AE2 is absent.
pub fn creative_tabs(host: &HostSide<'_>, output: &mut dyn CreativeTabOutput) {
    let host: &dyn Host = match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    };
    if !installed(host) {
        // A refused edit is logged by the game.
        let _ = output.remove_if(CreativeTabVisibility::Both, &mut |stack| {
            stack.item().id(host) == Some(CABLE_BLOCK)
        });
    }
}

/// Whether AE2 is installed.
pub fn installed(host: &dyn Host) -> bool {
    #[allow(unused_mut)]
    let mut on = false;
    mod_api::if_installed!(host, ae2, {
        on = true;
    });
    on
}

#[cfg(feature = "ae2")]
pub use on::level_tick;

#[cfg(feature = "ae2")]
mod on {
    use super::{CABLE_BLOCK, PowerGrid};
    use crate::core::net_cable;
    use mod_api::*;

    /// Takes broken cables off the network at once and reports this tick's share of the standing ones.
    pub fn level_tick(
        host: &mut dyn ServerHost,
        level: LevelRef,
        power: &mut PowerGrid,
        time: u64,
    ) {
        let dropped = power.take_dropped_cables();
        mod_api::if_installed!(host, ae2, {
            for pos in dropped {
                ::ae2::api::remove_external_node(host, pos);
            }
            for pos in power.network_cables_due(time) {
                // An unreported cable leaves AE2's grid by itself, so an unloaded one is just skipped.
                if !level.is_loaded(&*host, pos)
                    || level
                        .block_state(&*host, pos)
                        .and_then(|s| s.block().id(&*host))
                        != Some(CABLE_BLOCK)
                {
                    continue;
                }
                let sides = net_cable::sides_mask(
                    pos,
                    |n| power.is_network_cable(n),
                    |n, side| ::ae2::api::accepts_cable(&*host, level, n, side),
                );
                ::ae2::api::report_backbone_node(
                    host,
                    pos,
                    ::ae2::api::ExternalNode::cable(true, sides),
                );
            }
        });
    }
}

#[cfg(not(feature = "ae2"))]
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, power: &mut PowerGrid, _time: u64) {
    power.take_dropped_cables();
}
