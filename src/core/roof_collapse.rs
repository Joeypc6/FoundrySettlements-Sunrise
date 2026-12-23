//! EV15: a wide roof with no wall or pillar near enough sags, then falls.

use super::camp::{Camp, block_of};
use super::damage::{Cause, Seen};
use super::mobs::enderman::TERRAIN_KEY;
use super::recreation::roll;
use super::{Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Farthest a roof cell may be from a wall or pillar, in blocks.
pub const SPAN: i32 = 6;
pub const WARNING_TICKS: u64 = 6_000;
pub const DAMAGE: f32 = 14.0;
/// How far below the roof someone can stand and be hit.
const DROP: i32 = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sagging {
    pub at: u64,
    pub roof: Vec<Pos>,
}

/// The roof cells over a room that no column outside it (wall or pillar) reaches.
pub fn unsupported_roof(cells: &HashSet<Pos>) -> Vec<Pos> {
    let mut tops: BTreeMap<(i32, i32), i32> = BTreeMap::new();
    for p in cells {
        let top = tops.entry((p[0], p[2])).or_insert(p[1]);
        *top = (*top).max(p[1]);
    }
    let supported = |x: i32, z: i32| {
        (-SPAN..=SPAN).any(|dx| {
            (-SPAN..=SPAN)
                .any(|dz| dx * dx + dz * dz <= SPAN * SPAN && !tops.contains_key(&(x + dx, z + dz)))
        })
    };
    tops.iter()
        .filter(|((x, z), _)| !supported(*x, *z))
        .map(|(&(x, z), &y)| [x, y + 1, z])
        .collect()
}

impl Camp {
    fn weak_roofs(&self) -> Vec<Vec<Pos>> {
        self.rt
            .rooms
            .rooms
            .iter()
            .map(|r| unsupported_roof(&r.cells))
            .filter(|roof| !roof.is_empty())
            .collect()
    }

    pub(crate) fn roof_can_sag(&self) -> bool {
        self.trade.events.sagging_roof.is_none() && !self.weak_roofs().is_empty()
    }

    /// Picks a weak roof and warns; it falls after [`WARNING_TICKS`] unless supported by then.
    pub(crate) fn begin_roof_collapse(&mut self, now: u64, seed: u64) -> bool {
        if self.trade.events.sagging_roof.is_some() {
            return false;
        }
        let mut roofs = self.weak_roofs();
        if roofs.is_empty() {
            return false;
        }
        let roof = roofs.swap_remove((roll(seed) % roofs.len() as u64) as usize);
        let at = roof[roof.len() / 2];
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.roof_sags",
            "The roof at %s, %s, %s is sagging. Put a wall or pillar under it.",
            at[0],
            at[1],
            at[2]
        ));
        self.trade.events.sagging_roof = Some(Sagging {
            at: now.saturating_add(WARNING_TICKS),
            roof,
        });
        true
    }

    fn record_fallen(&mut self, w: &dyn World, pos: Pos) {
        let Some((block, props)) = w.full_state(pos) else { return };
        if super::damage::ghostable(&block, &props) {
            self.record_removed(TERRAIN_KEY, vec![Seen { pos, block, props, turned: false }], w.time());
        }
    }

    pub(crate) fn roof_collapse_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(sag) = &self.trade.events.sagging_roof else {
            return;
        };
        // Rooms are not saved: wait for the rescan, and for the roof's chunks.
        if now < sag.at
            || !self.rt.rooms.settled()
            || sag
                .roof
                .iter()
                .any(|p| w.block(*p) == super::BlockView::Unloaded)
        {
            return;
        }
        let weak: HashSet<Pos> = self.weak_roofs().into_iter().flatten().collect();
        let Some(sag) = self.trade.events.sagging_roof.take() else {
            return;
        };
        let mut fallen: Vec<Pos> = Vec::new();
        for pos in sag.roof.into_iter().filter(|p| weak.contains(p)) {
            let Some(id) = w.block(pos).id().map(str::to_owned) else {
                continue;
            };
            if self.hall == Some(pos) || w.container(pos).is_some() {
                continue;
            }
            // Recorded before it goes, so the repair system can read the block.
            if !self.damage(&*w, pos, Cause::Other) && self.footprint(pos).is_none() {
                // A roof no blueprint covers is repaired block by block, as colony land.
                self.record_fallen(&*w, pos);
            }
            if w.clear_block(pos, &id).is_ok() {
                fallen.push(pos);
            }
        }
        if fallen.is_empty() {
            return;
        }
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.roof_fell",
            "A roof without enough support has fallen in."
        ));
        let under = |p: Pos| {
            fallen.iter().any(|f| {
                f[0] == p[0] && f[2] == p[2] && p[1] < f[1] && self.rt.rooms.room_at(p).is_some()
            })
        };
        self.crush_others(w, &fallen, &under);
        let hit: Vec<_> = self
            .colonists
            .iter()
            .filter(|c| w.colonist_pos(c.id).is_some_and(|p| under(block_of(p))))
            .map(|c| c.id)
            .collect();
        for id in hit {
            let Some(i) = self.index(id) else { continue };
            let c = &mut self.colonists[i];
            c.body
                .damage(&mut c.body_rng, DAMAGE, super::body::Damage::Blunt);
            self.sync_body(i, w, now);
        }
    }
}

impl Camp {
    /// Everyone but the colonists (guests, raiders, players, animals) under what fell.
    fn crush_others(&self, w: &mut dyn World, fallen: &[Pos], under: &dyn Fn(Pos) -> bool) {
        let span = |i: usize| {
            let at = fallen.iter().map(|p| p[i]);
            (at.clone().min().unwrap_or_default(), at.max().unwrap_or_default())
        };
        let [x, y, z] = [span(0), span(1), span(2)];
        for (uuid, pos) in w.living_in([x.0, y.0 - DROP, z.0], [x.1, y.1, z.1]) {
            if under(block_of(pos)) && !self.colonists.iter().any(|c| c.uuid == uuid) {
                w.raider_hurt(uuid, DAMAGE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(w: i32, pillars: &[[i32; 2]]) -> HashSet<Pos> {
        let mut cells = HashSet::new();
        for x in 0..w {
            for z in 0..w {
                if !pillars.contains(&[x, z]) {
                    cells.extend([[x, 64, z], [x, 65, z]]);
                }
            }
        }
        cells
    }

    #[test]
    fn a_narrow_room_holds_its_roof() {
        assert!(unsupported_roof(&room(11, &[])).is_empty());
    }

    #[test]
    fn the_middle_of_a_wide_roof_is_unsupported_and_a_pillar_holds_it() {
        assert_eq!(unsupported_roof(&room(13, &[])), vec![[6, 66, 6]]);
        assert!(unsupported_roof(&room(13, &[[6, 6]])).is_empty());
    }

    #[test]
    fn old_saves_have_no_sagging_roof() {
        let old = serde_json::json!({ "next_at": 0, "count": 0, "last": {} });
        let state: super::super::events::EventState = serde_json::from_value(old).unwrap();
        assert!(state.sagging_roof.is_none());
    }
}
