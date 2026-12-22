//! How much one trip moves through the cargo slots (#341).
const SLOTS: usize = 15;
const STACK: u32 = 64;
pub(crate) const FULL: u32 = SLOTS as u32 * STACK;

pub(crate) struct TripLoad {
    slots: usize,
}

impl TripLoad {
    pub(crate) fn new(free_slots: usize) -> Self {
        Self {
            slots: free_slots.min(SLOTS),
        }
    }

    pub(crate) fn room(&self) -> u32 {
        self.slots as u32 * STACK
    }

    pub(crate) fn take(&mut self, wanted: u32) -> u32 {
        let n = wanted.min(self.room());
        self.slots -= n.div_ceil(STACK) as usize;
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
    fn each_kind_uses_whole_slots_and_nothing_is_lost() {
        let mut load = TripLoad::new(2);
        assert_eq!(load.take(1), 1);
        assert_eq!(load.take(100), 64);
        assert_eq!((load.room(), load.take(5)), (0, 0));
    }
}
