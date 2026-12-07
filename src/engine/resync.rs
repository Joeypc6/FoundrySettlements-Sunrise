//! A refused placement leaves the placer's client one item short: the client takes the block item out of
//! the hand as it predicts the place, and the server, which changed nothing, has nothing to send (it only
//! sends slots that differ from what it sent last). Tagging the held stacks for a moment, and taking the
//! tag off again, makes the server's inventory sync send those slots, with their real counts.
//!
//! The count never changes, so nothing can be lost or duplicated; the tag is a per-stack instance
//! component, which stacking ignores, so one left behind by a stopped server does no harm.

use mod_api::*;
use std::sync::Mutex;

/// The tag's component id.
pub const MARK: &str = "foundry_settlements:resync";
/// `Inventory`'s off hand.
const OFF_HAND: u32 = 40;
/// Ticks the tag stays on: at least one inventory sync runs while it does.
const HOLD: u32 = 2;

/// The inventory the resync works on: the engine's players, or a test's mock.
pub trait Slots {
    fn selected(&mut self, player: u128) -> Option<u32>;
    /// Tags the stack in `slot`; nothing for an empty slot.
    fn mark(&mut self, player: u128, slot: u32);
    /// Takes the tag off every stack the player has.
    fn unmark(&mut self, player: u128);
}

/// One player whose held stacks are to be sent again; `age` counts the ticks since the refusal.
struct Pending {
    player: u128,
    age: u32,
}

#[derive(Default)]
pub struct Queue(Vec<Pending>);

impl Queue {
    /// A placement of `player` was refused.
    pub fn refused(&mut self, player: u128) {
        if let Some(p) = self.0.iter_mut().find(|p| p.player == player) {
            // Already tagged: taking the tag off after this refusal sends the slot again.
            p.age = p.age.min(1);
        } else if self.0.len() < 64 {
            self.0.push(Pending { player, age: 0 });
        }
    }

    /// One tick.
    pub fn step(&mut self, slots: &mut dyn Slots) {
        self.0.retain_mut(|p| {
            if p.age == 0 {
                if let Some(slot) = slots.selected(p.player) {
                    slots.mark(p.player, slot);
                }
                slots.mark(p.player, OFF_HAND);
            }
            p.age += 1;
            if p.age <= HOLD {
                return true;
            }
            slots.unmark(p.player);
            false
        });
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue(Vec::new()));

/// A placement of `player` was refused (safe from any hook: it only notes the player).
pub fn refused(player: u128) {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).refused(player);
}

/// The server tick's step.
pub fn tick(host: &mut dyn ServerHost) {
    // Taken out of the lock: a slot write can run hooks that refuse again.
    let mut queue = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    if queue.0.is_empty() {
        return;
    }
    queue.step(&mut HostSlots(host));
    let mut now = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let late = std::mem::replace(&mut *now, queue);
    for p in late.0 {
        now.refused(p.player);
    }
}

/// The component type the tag uses.
pub fn component_types(event: &mut ComponentTypesEvent<'_>) {
    event.register(ComponentType::new(MARK).per_stack_instance_identity());
}

struct HostSlots<'a>(&'a mut dyn ServerHost);

impl HostSlots<'_> {
    /// The player's non-empty stacks in the slots `wanted` picks.
    fn stacks(&self, player: PlayerRef, wanted: impl Fn(u32) -> bool) -> Vec<(u32, ItemStack)> {
        let h: &dyn Host = &*self.0;
        player.with_inventory(h, |view| view.iter().filter(|(slot, _)| wanted(*slot)).filter_map(|(slot, v)| v.project().map(|s| (slot, s))).collect()).unwrap_or_default()
    }
}

impl Slots for HostSlots<'_> {
    fn selected(&mut self, player: u128) -> Option<u32> {
        let p = self.0.player(player)?;
        p.selected_slot(&*self.0).map(|s| s as u32)
    }

    fn mark(&mut self, player: u128, slot: u32) {
        let (Some(p), Some(id)) = (self.0.player(player), ComponentId::new(MARK)) else { return };
        for (slot, stack) in self.stacks(p, |s| s == slot) {
            let tagged = ItemResource::of(&stack).with_component(&*self.0, &id, Tag::Int(1)).ok().and_then(|r| r.to_stack(stack.count()));
            if let Some(tagged) = tagged {
                let _ = p.set_inventory_slot(self.0, slot, Some(tagged));
            }
        }
    }

    fn unmark(&mut self, player: u128) {
        let (Some(p), Some(id)) = (self.0.player(player), ComponentId::new(MARK)) else { return };
        for (slot, stack) in self.stacks(p, |s| s <= OFF_HAND) {
            let res = ItemResource::of(&stack);
            if res.component(&id).is_none() {
                continue;
            }
            if let Some(plain) = res.without_component(&*self.0, &id).to_stack(stack.count()) {
                let _ = p.set_inventory_slot(self.0, slot, Some(plain));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    type Stack = (&'static str, u32, bool);

    /// A server inventory, what it last sent, and the client's copy.
    #[derive(Default)]
    struct Mock {
        server: BTreeMap<u32, Stack>,
        sent: BTreeMap<u32, Stack>,
        client: BTreeMap<u32, Stack>,
    }

    impl Mock {
        fn holding(item: &'static str, n: u32) -> Self {
            let slots = BTreeMap::from([(0, (item, n, false))]);
            Mock { server: slots.clone(), sent: slots.clone(), client: slots }
        }
        /// `AbstractContainerMenu.broadcastChanges`: only slots that differ from what was last sent.
        fn sync(&mut self) {
            for slot in 0..=OFF_HAND {
                let now = self.server.get(&slot).copied();
                if now != self.sent.get(&slot).copied() {
                    match now {
                        Some(s) => {
                            self.sent.insert(slot, s);
                            self.client.insert(slot, s);
                        }
                        None => {
                            self.sent.remove(&slot);
                            self.client.remove(&slot);
                        }
                    }
                }
            }
        }
        /// The client predicts a place: one item leaves the hand. The server vetoes it.
        fn predict_place(&mut self) {
            if let Some(s) = self.client.get_mut(&0) {
                s.1 -= 1;
                if s.1 == 0 {
                    self.client.remove(&0);
                }
            }
        }
    }

    impl Slots for Mock {
        fn selected(&mut self, _player: u128) -> Option<u32> {
            Some(0)
        }
        fn mark(&mut self, _player: u128, slot: u32) {
            if let Some(s) = self.server.get_mut(&slot) {
                s.2 = true;
            }
        }
        fn unmark(&mut self, _player: u128) {
            self.server.values_mut().for_each(|s| s.2 = false);
        }
    }

    const HUT: &str = "foundry_settlements:hut_farm";

    fn run(queue: &mut Queue, m: &mut Mock, ticks: u32) {
        for _ in 0..ticks {
            queue.step(m);
            m.sync();
        }
    }

    /// PC huts-1423: the refused hut left the client's inventory and never came back.
    #[test]
    fn a_refused_place_sends_the_held_stack_back_to_the_client() {
        for n in [1, 5] {
            let mut m = Mock::holding(HUT, n);
            m.predict_place();
            m.sync();
            assert_eq!(m.client.get(&0).map_or(0, |s| s.1), n - 1, "without a resync the client stays one short");
            let mut q = Queue::default();
            q.refused(1);
            run(&mut q, &mut m, 1);
            assert_eq!(m.client.get(&0).map(|s| s.1), Some(n), "the first sync after the tag carries the real count");
            run(&mut q, &mut m, 4);
            assert_eq!(m.client.get(&0), Some(&(HUT, n, false)), "and the tag is gone again");
            assert_eq!(m.server.get(&0), Some(&(HUT, n, false)), "the server's stack never changed in count");
            assert!(q.0.is_empty());
        }
    }

    #[test]
    fn a_second_refusal_while_tagged_still_resends() {
        let mut m = Mock::holding(HUT, 1);
        let mut q = Queue::default();
        m.predict_place();
        q.refused(1);
        run(&mut q, &mut m, 2);
        m.predict_place();
        assert!(m.client.is_empty());
        q.refused(1);
        run(&mut q, &mut m, 4);
        assert_eq!(m.client.get(&0), Some(&(HUT, 1, false)));
        assert!(q.0.is_empty());
    }
}
