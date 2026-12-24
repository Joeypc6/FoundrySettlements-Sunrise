//! The only calls into AE2 (optional): each cable is a backbone node of its network, each terminal a device.

use crate::core::camp::Camp;
use crate::core::net_cable::CABLE_BLOCK;
use crate::core::net_hub::{HUB_BLOCK, TERMINAL_BLOCK};
use crate::core::power::PowerGrid;
use mod_api::{CreativeTabOutput, CreativeTabVisibility, Host, HostSide, LevelRef, ServerHost};

/// Takes the network blocks out of the creative tabs, and so out of item lists, while AE2 is absent.
pub fn creative_tabs(host: &HostSide<'_>, output: &mut dyn CreativeTabOutput) {
    let host: &dyn Host = match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    };
    if !installed(host) {
        // A refused edit is logged by the game.
        let _ = output.remove_if(CreativeTabVisibility::Both, &mut |stack| {
            stack.item().id(host).is_some_and(|id| [CABLE_BLOCK, HUB_BLOCK, TERMINAL_BLOCK].contains(&id))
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
pub use on::{level_tick, open_terminal, terminal_tick};

#[cfg(feature = "ae2")]
mod on {
    use super::{CABLE_BLOCK, Camp, PowerGrid, TERMINAL_BLOCK};
    use crate::core::{net_cable, research_tree};
    use mod_api::*;

    fn is_terminal(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
        level.block_state(host, pos).and_then(|s| s.block().id(host)) == Some(TERMINAL_BLOCK)
    }

    /// Reports the colony's terminals as AE2 devices and notes whether the hub's network works.
    pub fn terminal_tick(host: &mut dyn ServerHost, level: LevelRef, camp: &mut Camp) {
        let mut online = false;
        mod_api::if_installed!(host, ae2, {
            if research_tree::networked_unlocked(camp) {
                for pos in camp.terminals().collect::<Vec<_>>() {
                    if !level.is_loaded(&*host, pos) || !is_terminal(&*host, level, pos) {
                        ::ae2::api::device::remove_device_node(host, pos);
                        continue;
                    }
                    // No channel: the pack plays with channels off, and a server that turns them on loses none here.
                    let node = ::ae2::api::device::DeviceNode::new(0b11_1111, 0.5).without_channel().owned_by(camp.owner);
                    ::ae2::api::device::report_device_node(host, pos, node);
                }
                online = camp.hub_terminal().is_some_and(|p| ::ae2::api::storage::grid_status(&*host, p).is_some_and(|s| s.active));
            }
        });
        camp.rt.net_online = online;
    }

    /// AE2's terminal on the building terminal at `pos`; false where its network is off.
    pub fn open_terminal(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) -> bool {
        let mut opened = false;
        mod_api::if_installed!(host, ae2, {
            opened = ::ae2::api::storage::grid_status(&*host, pos).is_some_and(|s| s.active)
                && ::ae2::api::menu::open_terminal_at(host, player, pos, false);
        });
        opened
    }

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
                    |n, side| ::ae2::api::accepts_cable(&*host, level, n, side) || is_terminal(&*host, level, n),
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

#[cfg(not(feature = "ae2"))]
pub fn terminal_tick(_host: &mut dyn ServerHost, _level: LevelRef, camp: &mut Camp) {
    camp.rt.net_online = false;
}

#[cfg(not(feature = "ae2"))]
pub fn open_terminal(_host: &mut dyn ServerHost, _player: u128, _pos: [i32; 3]) -> bool {
    false
}
