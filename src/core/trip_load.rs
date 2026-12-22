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

    pub(crate) fn room(&self) -> u32 {
        self.slots as u32 * self.per_slot
    }

    pub(crate) fn take(&mut self, wanted: u32) -> u32 {
        let n = wanted.min(self.room());
        self.slots -= n.div_ceil(self.per_slot) as usize;
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trips(mut items: u32) -> u32 {
        let mut trips = 0;
        while items > 0 {
            items -= TripLoad::new(SLOTS).take(items);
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
        let room = |per_slot| TripLoad::hauler(SLOTS, per_slot).room();
        assert_eq!((room(16), room(24), room(100)), (240, 360, FULL));
    }

    #[test]
    fn each_kind_uses_whole_slots_and_nothing_is_lost() {
        let mut load = TripLoad::new(2);
        assert_eq!(load.take(1), 1);
        assert_eq!(load.take(100), 64);
        assert_eq!((load.room(), load.take(5)), (0, 0));
    }
}
