use super::geometry::{self, Cell, Facing};
use crate::core::Pos;

#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedFootprint([Pos; 4]);

impl VerifiedFootprint {
    pub fn cells(&self) -> &[Pos; 4] { &self.0 }

    pub fn contains_all(&self, writes: impl IntoIterator<Item = Pos>) -> bool {
        let writes: Vec<_> = writes.into_iter().collect();
        self.0.iter().all(|pos| writes.contains(pos))
    }
}

pub trait Preflight {
    fn outside_transaction(&mut self) -> bool;
    fn allowed(&mut self, pos: Pos) -> bool;
    fn replaceable(&mut self, pos: Pos) -> bool;
    fn supported(&mut self, pos: Pos) -> bool;
    fn unoccupied(&mut self, pos: Pos) -> bool;
    fn probe(&mut self, pos: Pos) -> bool;
}

pub fn verify(check: &mut impl Preflight, anchor: Pos, facing: Facing) -> Option<VerifiedFootprint> {
    if !check.outside_transaction() { return None; }
    if anchor[0] == i32::MIN || anchor[0] == i32::MAX || anchor[2] == i32::MIN || anchor[2] == i32::MAX { return None; }
    let cells = Cell::ALL.map(|cell| geometry::cell_pos(anchor, facing, cell));
    for pos in cells {
        if !check.allowed(pos) || !check.replaceable(pos) || !check.supported(pos) || !check.unoccupied(pos) || !check.probe(pos) {
            return None;
        }
    }
    Some(VerifiedFootprint(cells))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Checks { fail: Option<(usize, usize)>, calls: Vec<(usize, Pos)> }
    impl Checks {
        fn check(&mut self, kind: usize, pos: Pos) -> bool {
            let index = self.calls.iter().filter(|(k, _)| *k == kind).count();
            self.calls.push((kind, pos));
            self.fail != Some((kind, index))
        }
    }
    impl Preflight for Checks {
        fn outside_transaction(&mut self) -> bool { self.check(0, [0; 3]) }
        fn allowed(&mut self, p: Pos) -> bool { self.check(1, p) }
        fn replaceable(&mut self, p: Pos) -> bool { self.check(2, p) }
        fn supported(&mut self, p: Pos) -> bool { self.check(3, p) }
        fn unoccupied(&mut self, p: Pos) -> bool { self.check(4, p) }
        fn probe(&mut self, p: Pos) -> bool { self.check(5, p) }
    }
    #[test]
    fn all_cells_checked_and_partial_journal_rejected() {
        let mut checks = Checks { fail: None, calls: vec![] };
        let footprint = verify(&mut checks, [2, 64, 3], Facing::North).unwrap();
        for kind in 1..=5 {
            assert_eq!(checks.calls.iter().filter(|(k, _)| *k == kind).map(|(_, p)| *p).collect::<Vec<_>>(), footprint.cells());
        }
        assert!(footprint.contains_all(*footprint.cells()));
        for missing in 0..4 {
            assert!(!footprint.contains_all(footprint.cells().iter().enumerate().filter_map(|(i, p)| (i != missing).then_some(*p))));
        }
    }
    #[test]
    fn every_failed_check_refuses() {
        for kind in 1..=5 {
            for index in 0..4 {
                let mut checks = Checks { fail: Some((kind, index)), calls: vec![] };
                assert!(verify(&mut checks, [2, 64, 3], Facing::East).is_none());
            }
        }
        let mut checks = Checks { fail: Some((0, 0)), calls: vec![] };
        assert!(verify(&mut checks, [2, 64, 3], Facing::East).is_none());
        assert_eq!(checks.calls.len(), 1);
    }
}
