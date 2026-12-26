//! What a block reads as to the settlements. It follows from the block's state alone, and a settlement's
//! survey reads some ten thousand blocks each time, so every state is worked out once and kept
//! (states are values of this run of the game: nothing of this is saved).

use crate::core::BlockView;
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// One block state, as the settlements see it.
pub struct Seen {
    pub view: BlockView,
    /// The block's own id; `None` for air.
    pub id: Option<String>,
}

thread_local! {
    static SEEN: RefCell<HashMap<BlockState, Seen>> = RefCell::default();
}

impl Seen {
    /// `read` of what `state` reads as; `None` where the host doesn't know the block.
    pub fn with<T>(host: &dyn Host, state: BlockState, read: impl FnOnce(&Seen) -> T) -> Option<T> {
        SEEN.with_borrow_mut(|known| {
            if let Some(seen) = known.get(&state) {
                return Some(read(seen));
            }
            let seen = Self::of(host, state)?;
            let out = read(&seen);
            // A host without block tables can't tell yet: asked again next time.
            if host.block_states().is_air(state).is_some() && host.block_states().metadata().is_some() {
                known.insert(state, seen);
            }
            Some(out)
        })
    }

    fn of(host: &dyn Host, state: BlockState) -> Option<Self> {
        let states = host.block_states();
        let raw = state.block().id(host)?;
        let air = states.is_air(state) == Some(true);
        Some(Self { view: Self::view(host, state, raw, air), id: (!air).then(|| raw.to_owned()) })
    }

    fn view(host: &dyn Host, state: BlockState, raw: &str, air: bool) -> BlockView {
        let states = host.block_states();
        // FILTH-FL1: the filth block reads as its kind's pseudo id, before the air test (it is replaceable).
        // Old decals keep their own ids, so the scan can convert them.
        let id = match (raw == crate::core::filth::BLOCK).then(|| super::filth::read(host, state, raw)).flatten() {
            Some((kind, _)) => kind.id().to_owned(),
            None => raw.to_owned(),
        };
        if crate::core::reads_as_air(&id, air, states.replaceable(state) == Some(true)) {
            return BlockView::Air;
        }
        // TS4: a rotten placed part reads as its own pseudo block in room scans (beauty, cleanliness).
        if let Some(rotten) = super::part_block::scan_id(host, state, &id) {
            return BlockView::Block { id: rotten, mature: false };
        }
        let mature = match states.metadata() {
            Some(meta) => match state.property(&*meta, "age") {
                Ok(Some(age)) => {
                    let max = if id == "minecraft:beetroots" { "3" } else { "7" };
                    age == max
                }
                _ => false,
            },
            None => false,
        };
        BlockView::Block { id, mature }
    }
}
