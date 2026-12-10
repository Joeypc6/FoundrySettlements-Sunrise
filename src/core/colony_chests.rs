use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::claims::{chunk, Claim};
use super::Pos;

#[derive(Clone, Debug, Default)]
pub struct Scan {
    claim: Option<(Pos, i32)>,
    next: usize,
    last: Option<u64>,
}

impl Scan {
    pub fn refresh(&mut self, chests: &mut ColonyChests, claim: &Claim, w: &dyn super::World, now: u64) {
        let signature = (claim.heart(), claim.radius);
        if self.claim != Some(signature) {
            self.claim = Some(signature);
            self.next = 0;
            self.last = None;
            chests.known.clear();
        }
        if self.last.is_some_and(|last| now >= last && now - last < 20) {
            return;
        }
        self.last = Some(now);
        let r = claim.radius.max(0);
        let width = (r as usize).saturating_mul(2).saturating_add(1);
        let total = width.saturating_mul(width);
        let heart = chunk(claim.heart());
        for _ in 0..4.min(total) {
            let index = self.next % total;
            self.next = (index + 1) % total;
            let c = [heart[0] - r + (index % width) as i32, heart[1] - r + (index / width) as i32];
            if let Some(positions) = w.storage_in_chunk(c) {
                chests.replace_chunk(c, positions.into_iter().filter(|p| claim.holds(*p) && !w.foreign_claim(*p, claim.heart())));
            }
        }
    }
}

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
