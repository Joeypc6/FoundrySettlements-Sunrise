//! The only calls into AE2 (optional): each cable is a backbone node of its network, each terminal a device, and
//! colonists read and move the network's plain items.

use super::state::Cargo;
use crate::core::Pos;
use crate::core::camp::Camp;
use crate::core::net_cable::CABLE_BLOCK;
use crate::core::net_hub::{HUB_BLOCK, TERMINAL_BLOCK};
use crate::core::power::PowerGrid;
use mod_api::{
    CreativeTabOutput, CreativeTabVisibility, Host, HostSide, ItemResource, ItemStack, LevelRef, ServerHost,
};

/// Takes the network blocks out of the creative tabs, and so out of item lists, while AE2 is absent.
pub fn creative_tabs(host: &HostSide<'_>, output: &mut dyn CreativeTabOutput) {
    let host: &dyn Host = match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    };
    if !installed(host) {
        // A refused edit is logged by the game.
        let _ = output.remove_if(CreativeTabVisibility::Both, &mut |stack| {
            stack
                .item()
                .id(host)
                .is_some_and(|id| [CABLE_BLOCK, HUB_BLOCK, TERMINAL_BLOCK].contains(&id))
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

/// Whether the node at `at` is on a powered network.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn ready(host: &dyn Host, at: Pos) -> bool {
    #[allow(unused_mut)]
    let mut ready = false;
    mod_api::if_installed!(host, ae2, {
        ready = ::ae2::api::storage::grid_status(host, at).is_some_and(|s| s.online);
    });
    ready
}

/// The network's stacks without component changes, one resource each with its amount.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn items(host: &mut dyn ServerHost, at: Pos) -> Vec<(ItemResource, u32)> {
    #[allow(unused_mut)]
    let mut found = Vec::new();
    mod_api::if_installed!(host, ae2, {
        for (key, n) in ::ae2::api::storage::list(host, at) {
            if !key.components().is_empty() || n <= 0 {
                continue;
            }
            if let Some(one) = ::ae2::api::storage::stack_of_key(&*host, &key, 1) {
                found.push((ItemResource::of(&one), u32::try_from(n).unwrap_or(u32::MAX)));
            }
        }
    });
    found
}

/// Moves up to `n` of plain `item` from the network into `cargo`; the count moved.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn take(
    host: &mut dyn ServerHost,
    cargo: &mut Cargo,
    at: Pos,
    item: &str,
    n: u32,
) -> u32 {
    #[allow(unused_mut)]
    let mut moved = 0;
    mod_api::if_installed!(host, ae2, {
        use ::ae2::api::{Actionable, storage};
        for (key, _) in storage::list(host, at) {
            if moved >= n {
                break;
            }
            if !key.components().is_empty() {
                continue;
            }
            let Some(one) = storage::stack_of_key(&*host, &key, 1) else {
                continue;
            };
            let res = ItemResource::of(&one);
            if super::state::logical_item_id(&*host, &res).as_deref() != Some(item) {
                continue;
            }
            while moved < n {
                let want = (n - moved)
                    .min(cargo.inv_free(&*host, &res))
                    .min(Cargo::stack_limit(&*host, &res));
                if want == 0 {
                    break;
                }
                let got = storage::extract(host, at, &key, i64::from(want), Actionable::Modulate);
                let got = u32::try_from(got).unwrap_or(0).min(want);
                if got == 0 {
                    break;
                }
                let added = res
                    .to_stack(got)
                    .map_or(0, |stack| cargo.inv_add(&*host, &stack));
                moved += added;
                if added < got {
                    // What the colonist can't hold goes straight back.
                    storage::put_back(host, at, &key, i64::from(got - added));
                    break;
                }
            }
        }
    });
    moved
}

/// Moves up to `n` of plain `item` from `cargo` into the network; the count it accepted.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn put(
    host: &mut dyn ServerHost,
    cargo: &mut Cargo,
    at: Pos,
    item: &str,
    n: u32,
) -> u32 {
    #[allow(unused_mut)]
    let mut moved = 0;
    mod_api::if_installed!(host, ae2, {
        use ::ae2::api::{Actionable, storage};
        let mut i = 0;
        while i < cargo.stacks.len() && moved < n {
            let stack = &cargo.stacks[i];
            if !super::loom::is_plain(stack)
                || super::state::logical_item_id(&*host, &ItemResource::of(stack)).as_deref()
                    != Some(item)
            {
                i += 1;
                continue;
            }
            let key = storage::key_of_stack(&*host, stack);
            let held = stack.count();
            let want = (n - moved).min(held);
            let got = storage::insert(host, at, &key, i64::from(want), Actionable::Modulate);
            let got = u32::try_from(got).unwrap_or(0).min(want);
            moved += got;
            if got >= held {
                cargo.stacks.remove(i);
                continue;
            }
            if got > 0 {
                let _ = cargo.stacks[i].set_count(held - got);
            }
            i += 1;
        }
    });
    moved
}

/// Takes up to `n` of plain `item` out of the network for good (spent); the count taken.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn remove(host: &mut dyn ServerHost, at: Pos, item: &str, n: u32) -> u32 {
    #[allow(unused_mut)]
    let mut taken = 0;
    mod_api::if_installed!(host, ae2, {
        use ::ae2::api::{Actionable, storage};
        for (key, _) in storage::list(host, at) {
            if taken >= n {
                break;
            }
            if !key.components().is_empty() {
                continue;
            }
            let Some(one) = storage::stack_of_key(&*host, &key, 1) else {
                continue;
            };
            if super::state::logical_item_id(&*host, &ItemResource::of(&one)).as_deref()
                != Some(item)
            {
                continue;
            }
            let got = storage::extract(host, at, &key, i64::from(n - taken), Actionable::Modulate);
            taken += u32::try_from(got).unwrap_or(0).min(n - taken);
        }
    });
    taken
}

/// Puts up to `n` of what `one` is into the network; the count it accepted.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn add(host: &mut dyn ServerHost, at: Pos, one: &ItemStack, n: u32) -> u32 {
    #[allow(unused_mut)]
    let mut moved = 0;
    mod_api::if_installed!(host, ae2, {
        use ::ae2::api::{Actionable, storage};
        let key = storage::key_of_stack(&*host, one);
        let got = storage::insert(host, at, &key, i64::from(n), Actionable::Modulate);
        moved = u32::try_from(got).unwrap_or(0).min(n);
    });
    moved
}

#[cfg(feature = "ae2")]
pub use on::{level_tick, open_terminal, terminal_tick};

#[cfg(feature = "ae2")]
mod on {
    use super::{CABLE_BLOCK, Camp, PowerGrid, TERMINAL_BLOCK};
    use crate::core::{net_cable, research_tree};
    use mod_api::*;

    fn is_terminal(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
        level
            .block_state(host, pos)
            .and_then(|s| s.block().id(host))
            == Some(TERMINAL_BLOCK)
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
                    let node = ::ae2::api::device::DeviceNode::new(0b11_1111, 0.5)
                        .without_channel()
                        .owned_by(camp.owner);
                    ::ae2::api::device::report_device_node(host, pos, node);
                }
                online = camp.hub_terminal().is_some_and(|p| {
                    ::ae2::api::storage::grid_status(&*host, p).is_some_and(|s| s.active)
                });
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
                    |n, side| {
                        ::ae2::api::accepts_cable(&*host, level, n, side)
                            || is_terminal(&*host, level, n)
                    },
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
