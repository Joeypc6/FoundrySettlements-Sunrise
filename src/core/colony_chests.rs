use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::claims::{chunk, Claim};
use super::Pos;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ColonyChests {
    #[serde(skip)]
    pub known: BTreeSet<Pos>,
    #[serde(default)]
    pub kept_out: BTreeSet<Pos>,
}

impl ColonyChests {
    pub fn may_use(&self, pos: Pos, kind_is_storage: bool, own_claim: &Claim, foreign_claim: bool) -> bool {
        kind_is_storage && own_claim.holds(pos) && !foreign_claim && !self.kept_out.contains(&pos)
    }

    pub fn replace_chunk(&mut self, target: [i32; 2], positions: impl IntoIterator<Item = Pos>) {
        self.known.retain(|p| chunk(*p) != target);
        self.known.extend(positions.into_iter().filter(|p| chunk(*p) == target));
    }

    pub fn toggle_keep_out(&mut self, pos: Pos) -> bool {
        if self.kept_out.remove(&pos) {
            false
        } else {
            self.kept_out.insert(pos);
            true
        }
    }
}
