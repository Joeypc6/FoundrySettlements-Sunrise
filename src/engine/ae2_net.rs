//! The only calls into AE2 (optional): each infrastructure cable is a backbone node of its network, and colonists
//! read and move the network's plain items.

use super::state::Cargo;
use crate::core::net_cable::CABLE_BLOCK;
use crate::core::power::PowerGrid;
use crate::core::Pos;
use mod_api::{CreativeTabOutput, CreativeTabVisibility, Host, HostSide, ItemResource, LevelRef, ServerHost};

/// Takes the cable out of the creative tabs, and so out of item lists, while AE2 is absent.
pub fn creative_tabs(host: HostSide<'_>, output: &mut dyn CreativeTabOutput) {
    let host: &dyn Host = match &host {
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

/// Whether the node at `at` is on a powered network.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn ready(host: &dyn Host, at: Pos) -> bool {
    #[allow(unused_mut)]
    let mut ready = false;
    mod_api::if_installed!(host, ae2, {
        ready = ae2::api::storage::grid_status(host, at).is_some_and(|s| s.online);
    });
    ready
}

/// The network's stacks without component changes, one resource each with its amount.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn items(host: &mut dyn ServerHost, at: Pos) -> Vec<(ItemResource, u32)> {
    #[allow(unused_mut)]
    let mut found = Vec::new();
    mod_api::if_installed!(host, ae2, {
        for (key, n) in ae2::api::storage::list(host, at) {
            if !key.components().is_empty() || n <= 0 {
                continue;
            }
            if let Some(one) = ae2::api::storage::stack_of_key(&*host, &key, 1) {
                found.push((ItemResource::of(&one), u32::try_from(n).unwrap_or(u32::MAX)));
            }
        }
    });
    found
}

/// Moves up to `n` of plain `item` from the network into `cargo`; the count moved.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn take(host: &mut dyn ServerHost, cargo: &mut Cargo, at: Pos, item: &str, n: u32) -> u32 {
    #[allow(unused_mut)]
    let mut moved = 0;
    mod_api::if_installed!(host, ae2, {
        use ae2::api::{storage, Actionable};
        for (key, _) in storage::list(host, at) {
            if moved >= n {
                break;
            }
            if !key.components().is_empty() {
                continue;
            }
            let Some(one) = storage::stack_of_key(&*host, &key, 1) else { continue };
            let res = ItemResource::of(&one);
            if super::state::logical_item_id(&*host, &res).as_deref() != Some(item) {
                continue;
            }
            while moved < n {
                let want = (n - moved).min(cargo.inv_free(&*host, &res)).min(Cargo::stack_limit(&*host, &res));
                if want == 0 {
                    break;
                }
                let got = storage::extract(host, at, &key, i64::from(want), Actionable::Modulate);
                let got = u32::try_from(got).unwrap_or(0).min(want);
                if got == 0 {
                    break;
                }
                let added = res.to_stack(got).map_or(0, |stack| cargo.inv_add(&*host, &stack));
                moved += added;
                if added < got {
                    // What the colonist can't hold goes straight back.
                    storage::insert(host, at, &key, i64::from(got - added), Actionable::Modulate);
                    break;
                }
            }
        }
    });
    moved
}

/// Moves up to `n` of plain `item` from `cargo` into the network; the count it accepted.
#[cfg_attr(not(feature = "ae2"), allow(unused_variables))]
pub(super) fn put(host: &mut dyn ServerHost, cargo: &mut Cargo, at: Pos, item: &str, n: u32) -> u32 {
    #[allow(unused_mut)]
    let mut moved = 0;
    mod_api::if_installed!(host, ae2, {
        use ae2::api::{storage, Actionable};
        let mut i = 0;
        while i < cargo.stacks.len() && moved < n {
            let stack = &cargo.stacks[i];
            if !super::loom::is_plain(stack) || super::state::logical_item_id(&*host, &ItemResource::of(stack)).as_deref() != Some(item) {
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
        use ae2::api::{storage, Actionable};
        for (key, _) in storage::list(host, at) {
            if taken >= n {
                break;
            }
            if !key.components().is_empty() {
                continue;
            }
            let Some(one) = storage::stack_of_key(&*host, &key, 1) else { continue };
            if super::state::logical_item_id(&*host, &ItemResource::of(&one)).as_deref() != Some(item) {
                continue;
            }
            let got = storage::extract(host, at, &key, i64::from(n - taken), Actionable::Modulate);
            taken += u32::try_from(got).unwrap_or(0).min(n - taken);
        }
    });
    taken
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
                ae2::api::remove_external_node(host, pos);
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
                    |n, side| ae2::api::accepts_cable(&*host, level, n, side),
                );
                ae2::api::report_backbone_node(
                    host,
                    pos,
                    ae2::api::ExternalNode::cable(true, sides),
                );
            }
        });
    }
}

#[cfg(not(feature = "ae2"))]
pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, power: &mut PowerGrid, _time: u64) {
    power.take_dropped_cables();
}
