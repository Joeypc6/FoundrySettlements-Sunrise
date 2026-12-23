//! How much one trip moves through the cargo slots (#341).
const SLOTS: usize = 15;
const STACK: u32 = 64;
pub(crate) const FULL: u32 = SLOTS as u32 * STACK;

pub(crate) struct TripLoad {
    slots: usize,
    per_slot: u32,
}

impl TripLoad {
    pub(crate) fn new(free_slots: usize) -> Self {
        Self {
            slots: free_slots.min(SLOTS),
            per_slot: STACK,
        }
    }

    /// A hauler fills each slot only as far as its skill and research let it carry.
    pub(crate) fn hauler(free_slots: usize, per_slot: u32) -> Self {
        Self {
            per_slot: per_slot.clamp(1, STACK),
            ..Self::new(free_slots)
        }
    }

    pub(crate) fn is_full(&self) -> bool {
        self.slots == 0
    }

    /// How many of an item stacking to `stack` still fit.
    pub(crate) fn room(&self, stack: u32) -> u32 {
        self.slots as u32 * self.per_slot.min(stack.max(1))
    }

    pub(crate) fn take(&mut self, wanted: u32, stack: u32) -> u32 {
        let n = wanted.min(self.room(stack));
        self.slots -= n.div_ceil(self.per_slot.min(stack.max(1))) as usize;
        n
    }

    /// Takes a whole ground stack, or nothing when it does not fit.
    pub(crate) fn take_whole(&mut self, count: u32, stack: u32) -> bool {
        let fits = count > 0 && count <= self.room(stack);
        if fits {
            self.take(count, stack);
        }
        fits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trips(mut items: u32) -> u32 {
        let mut trips = 0;
        while items > 0 {
            items -= TripLoad::new(SLOTS).take(items, STACK);
            trips += 1;
        }
        trips
    }

    #[test]
    fn a_full_inventory_needs_one_trip_for_fifteen_stacks() {
        assert_eq!((trips(960), trips(961), trips(64)), (1, 2, 1));
    }

    #[test]
    fn carry_skill_and_research_raise_the_trip() {
        let room = |per_slot| TripLoad::hauler(SLOTS, per_slot).room(STACK);
        assert_eq!((room(16), room(24), room(100)), (240, 360, FULL));
    }

    #[test]
    fn each_kind_uses_whole_slots_and_nothing_is_lost() {
        let mut load = TripLoad::new(2);
        assert_eq!(load.take(1, STACK), 1);
        assert_eq!(load.take(100, STACK), 64);
        assert_eq!((load.room(STACK), load.take(5, STACK)), (0, 0));
    }

    #[test]
    fn small_stacks_and_tools_fill_slots_sooner() {
        let mut load = TripLoad::new(SLOTS);
        assert_eq!((load.room(16), load.room(1)), (240, 15));
        assert_eq!(load.take(40, 16), 40);
        assert_eq!(load.room(64), 12 * 64);
        assert!(!load.take_whole(13, 1));
        assert!(load.take_whole(12, 1) && load.is_full());
    }
}
