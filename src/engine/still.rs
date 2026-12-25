//! What containers hold, remembered while a settlement plans or hands out work. Those passes only read
//! the world, and they ask for the same few stores hundreds of times.

use crate::core::{Counts, Pos};
use std::cell::RefCell;
use std::collections::HashMap;

/// What was read since the pass began.
#[derive(Default)]
struct Still {
    /// By position, and whether only plain or only worn stacks count.
    contents: HashMap<(Pos, bool, bool), Option<Counts>>,
    members: HashMap<Pos, Vec<Pos>>,
    storage: HashMap<Pos, bool>,
}

thread_local! {
    /// Set only for the length of a pass on the server thread.
    static STILL: RefCell<Option<Still>> = const { RefCell::new(None) };
}

/// Begins (`true`) or ends a pass that changes nothing in the world. Nothing read before is kept.
pub fn set(on: bool) {
    STILL.set(on.then(Still::default));
}

fn remembered<K: std::hash::Hash + Eq, V: Clone>(of: impl Fn(&mut Still) -> &mut HashMap<K, V>, key: K, read: impl FnOnce() -> V) -> V {
    if let Some(known) = STILL.with_borrow_mut(|s| s.as_mut().and_then(|s| of(s).get(&key).cloned())) {
        return known;
    }
    let value = read();
    STILL.with_borrow_mut(|s| {
        if let Some(s) = s {
            of(s).insert(key, value.clone());
        }
    });
    value
}

pub fn contents(key: (Pos, bool, bool), read: impl FnOnce() -> Option<Counts>) -> Option<Counts> {
    remembered(|s| &mut s.contents, key, read)
}

pub fn members(p: Pos, read: impl FnOnce() -> Vec<Pos>) -> Vec<Pos> {
    remembered(|s| &mut s.members, p, read)
}

pub fn storage(p: Pos, read: impl FnOnce() -> bool) -> bool {
    remembered(|s| &mut s.storage, p, read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_are_read_once_a_pass_and_afresh_after_it() {
        let reads = std::cell::Cell::new(0);
        let read = || {
            storage([1, 2, 3], || {
                reads.set(reads.get() + 1);
                true
            })
        };
        assert!(read() && read());
        assert_eq!(reads.get(), 2, "outside a pass every look is a new one");
        set(true);
        assert!(read() && read());
        assert_eq!(reads.get(), 3);
        assert_eq!(members([1, 2, 3], || vec![[1, 2, 3]]), [[1, 2, 3]]);
        set(false);
        assert!(read());
        assert_eq!(reads.get(), 4);
        set(true);
        assert!(members([1, 2, 3], Vec::new).is_empty(), "a new pass knows nothing of the last");
        set(false);
    }
}
