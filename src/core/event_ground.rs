//! Where and when a colony stands, for the `seasons`, `biomes` and `requires.blocks` filters of events.

use super::blueprint::acts_as;
use super::camp::Camp;
use super::event_registry::{EventDef, EventRegistry};
use super::seasons::Season;
use super::{Pos, World};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default)]
pub struct EventGround {
    /// The loaded events' biome selectors that match the colony centre.
    pub biomes: BTreeSet<String>,
    /// The loaded events' required blocks the last camp scan saw.
    pub blocks: BTreeSet<String>,
}

pub fn wanted_blocks(reg: &EventRegistry) -> BTreeSet<String> {
    reg.all()
        .flat_map(|d| d.requires.blocks.iter().cloned())
        .collect()
}

/// Counts a block under its own id and as the vanilla block it acts as.
pub(crate) fn see(wanted: &BTreeSet<String>, seen: &mut BTreeSet<String>, id: &str) {
    for name in [id, acts_as(id)] {
        if wanted.contains(name) {
            seen.insert(name.to_owned());
        }
    }
}

impl Camp {
    pub fn event_ground_ok(&self, def: &EventDef, now: u64) -> bool {
        let ground = &self.rt.event_ground;
        (def.seasons.is_empty() || def.seasons.iter().any(|s| s == Season::of(now).key()))
            && (def.biomes.is_empty() || def.biomes.iter().any(|b| ground.biomes.contains(b)))
            && def
                .requires
                .blocks
                .iter()
                .all(|b| ground.blocks.contains(b))
    }

    /// Asks about the colony centre; an answer the world cannot give keeps the last one.
    pub(crate) fn refresh_event_biomes(&mut self, w: &dyn World) {
        let reg = self.event_registry();
        let centre = self.hall.unwrap_or(self.center);
        for selector in reg.all().flat_map(|d| &d.biomes) {
            match w.biome_is(centre, selector) {
                Some(true) => {
                    self.rt.event_ground.biomes.insert(selector.clone());
                }
                Some(false) => {
                    self.rt.event_ground.biomes.remove(selector);
                }
                None => {}
            }
        }
    }

    /// `seen` (the scanned volume) plus machines, stations, stockpiles and finished buildings.
    pub(crate) fn tracked_event_blocks(
        &self,
        w: &dyn World,
        wanted: &BTreeSet<String>,
        mut seen: BTreeSet<String>,
    ) -> BTreeSet<String> {
        if wanted.is_empty() {
            return seen;
        }
        let mut take = |p: Pos| {
            if let Some(id) = w.block_id(p) {
                see(wanted, &mut seen, &id);
            }
        };
        for m in &self.machines {
            take(m.at);
        }
        for wp in &self.workplaces {
            take(wp.station);
        }
        for &p in &self.rt.stockpiles {
            take(p);
        }
        for o in self.orders.iter().filter(|o| o.done) {
            for (k, part) in o.blueprint.parts.iter().enumerate() {
                if wanted.contains(acts_as(&part.block)) || wanted.contains(&part.block) {
                    take(o.part_pos(k));
                }
            }
        }
        seen
    }
}
