//! Moving stacks between a colonist's cargo and an item handler, and out of a mod machine's own slots.

use std::collections::HashSet;

use super::state::{Cargo, logical_item_id};
use mod_api::*;

/// The slots to add up. A compacting drawer (`shared`) shows one stock as several items, highest tier
/// first, so only one of them counts: the second (the raw material), or a smaller one once it is empty.
pub(super) fn counted_slots(
    host: &mut dyn ServerHost,
    slots: &dyn ResourceHandler<ItemResource>,
    shared: bool,
) -> Vec<usize> {
    let size = slots.size(host);
    if !shared {
        return (0..size).collect();
    }
    (1..size)
        .chain(0..size.min(1))
        .find(|&i| slots.amount(host, i) > 0)
        .into_iter()
        .collect()
}

/// Only the `listed` slots of a handler, in that order: a machine row's.
pub(super) struct Listed<'a> {
    pub inner: &'a dyn ResourceHandler<ItemResource>,
    pub listed: &'a [u32],
}

impl<'a> Listed<'a> {
    /// `None` when the handler lacks a listed slot: such a row is never used.
    pub(super) fn whole(
        host: &mut dyn ServerHost,
        inner: &'a dyn ResourceHandler<ItemResource>,
        listed: &'a [u32],
    ) -> Option<Self> {
        let size = inner.size(host);
        listed.iter().all(|&slot| (slot as usize) < size).then_some(Self { inner, listed })
    }

    fn slot(&self, host: &mut dyn ServerHost, index: usize) -> Option<usize> {
        let slot = *self.listed.get(index)? as usize;
        (slot < self.inner.size(host)).then_some(slot)
    }
}

impl ResourceHandler<ItemResource> for Listed<'_> {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.listed.len()
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let slot = self.slot(host, index)?;
        self.inner.resource(host, slot)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(host, index).map_or(0, |slot| self.inner.amount(host, slot))
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        self.slot(host, index).map_or(0, |slot| self.inner.capacity(host, slot, resource))
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        match self.slot(host, index) {
            Some(slot) => self.inner.insert_at(host, tx, slot, resource, amount),
            None => Ok(0),
        }
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        match self.slot(host, index) {
            Some(slot) => self.inner.extract_at(host, tx, slot, resource, amount),
            None => Ok(0),
        }
    }
}

/// Moves up to `n` of `item` from `slots` into `cargo`; the count moved.
#[allow(clippy::too_many_arguments)]
pub(super) fn take_from(
    host: &mut dyn ServerHost,
    slots: &dyn ResourceHandler<ItemResource>,
    cargo: &mut Cargo,
    item: &str,
    n: u32,
    plain: bool,
    worn: bool,
    sturdy: bool,
) -> u32 {
    let (mut left, mut moved) = (n, 0);
    let mut order: Vec<_> = (0..slots.size(host)).collect();
    if sturdy {
        order.sort_by_cached_key(|&i| {
            std::cmp::Reverse(
                slots
                    .resource(host, i)
                    .and_then(|res| super::world::uses_left(host, &res)),
            )
        });
    }
    // Clean pieces first, tainted armour only when no other is left.
    for (tainted, i) in [false, true]
        .into_iter()
        .flat_map(|t| order.iter().map(move |&i| (t, i)))
    {
        if left == 0 {
            break;
        }
        let Some(res) = slots.resource(host, i) else {
            continue;
        };
        if plain && !res.to_stack(1).is_some_and(|s| super::loom::is_plain(&s)) {
            continue;
        }
        if worn && !res.to_stack(1).is_some_and(|s| s.is_damaged()) {
            continue;
        }
        if logical_item_id(host, &res).as_deref() != Some(item)
            || super::stack_quality::resource_tainted(&res) != tainted
        {
            continue;
        }
        let want = left.min(cargo.inv_free(&*host, &res));
        if want == 0 {
            continue;
        }
        let taken = host.transaction(|h, tx| {
            let got = slots.extract_at(h, tx, i, &res, want).map_err(|_| ())?;
            if got == 0 {
                return Ok(None);
            }
            res.to_stack(got).map(Some).ok_or(())
        });
        if let Ok(Some(stack)) = taken {
            let got = cargo.inv_add(&*host, &stack);
            moved += got;
            left -= got;
        }
    }
    moved
}

/// Moves up to `n` of `item` from `cargo` into `slots`; `apart`: one to each empty slot.
pub(super) fn put_into(
    host: &mut dyn ServerHost,
    slots: &dyn ResourceHandler<ItemResource>,
    cargo: &mut Cargo,
    item: &str,
    n: u32,
    apart: bool,
) -> u32 {
    let mut moved = 0;
    let mut emptied = Vec::new();
    // A bow put aside for a blade goes last, so another of its kind is stored first.
    let mut order: Vec<usize> = (0..cargo.stacks.len()).collect();
    if let Some(bow) = &cargo.stowed_ranged {
        order.sort_by_key(|&i| bow.matches(&cargo.stacks[i]));
    }
    for i in order {
        if moved >= n {
            break;
        }
        let stack = &mut cargo.stacks[i];
        let res = ItemResource::of(stack);
        if logical_item_id(host, &res).as_deref() != Some(item) {
            continue;
        }
        let want = (n - moved).min(stack.count());
        let got = host
            .transaction(|h, tx| {
                if !apart {
                    return slots.insert(h, tx, &res, want).map_err(|_| ());
                }
                let mut got = 0;
                for slot in 0..slots.size(h) {
                    if got < want && slots.amount(h, slot) == 0 {
                        got += slots.insert_at(h, tx, slot, &res, 1).map_err(|_| ())?;
                    }
                }
                Ok::<u32, ()>(got)
            })
            .unwrap_or(0);
        if got > 0 {
            moved += got;
            // `set_count(0)` is refused (a stack is never empty): drop the stack instead.
            if got >= stack.count() {
                emptied.push(i);
            } else {
                let _ = stack.set_count(stack.count() - got);
            }
        }
    }
    emptied.sort_unstable();
    for i in emptied.into_iter().rev() {
        cargo.stacks.remove(i);
    }
    moved
}

/// The listed slots a `block` with `size` slots lacks, each answered only once.
pub(super) fn new_bad_slots(told: &mut HashSet<(String, u32)>, block: &str, listed: &[u32], size: usize) -> Vec<u32> {
    listed.iter().copied().filter(|&slot| slot as usize >= size && told.insert((block.to_owned(), slot))).collect()
}

/// Takes `item` out of `slots` of a mod machine, past its automation rules, as a player's hand does.
pub(super) fn take_by_hand(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    cargo: &mut Cargo,
    slots: &[u32],
    item: &str,
    n: u32,
) -> u32 {
    let Some(entity) = host.block_entity(level, pos) else {
        return 0;
    };
    let mut moved = 0;
    for &slot in slots {
        if moved >= n {
            break;
        }
        // Past the last slot, or not a mod's holder.
        let Ok(held) = entity.item_slot(&*host, slot) else {
            continue;
        };
        let Some(held) = held else { continue };
        let res = ItemResource::of(&held);
        if logical_item_id(&*host, &res).as_deref() != Some(item) {
            continue;
        }
        let want = (n - moved)
            .min(held.count())
            .min(cargo.inv_free(&*host, &res));
        if want == 0 {
            continue;
        }
        let Some(taken) = res.to_stack(want) else {
            continue;
        };
        let left = (held.count() > want)
            .then(|| res.to_stack(held.count() - want))
            .flatten();
        let done =
            host.transaction(|h, tx| entity.set_item_slot(h, tx, slot, left).map_err(|_| ()));
        if matches!(done, Ok(true)) {
            moved += cargo.inv_add(&*host, &taken);
        }
    }
    if moved > 0 {
        let _ = entity.set_changed(host);
    }
    moved
}

#[cfg(test)]
#[path = "item_slots_tests.rs"]
mod tests;
