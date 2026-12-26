//! EV19 (#452): a bandit camp appears nearby; breaking its spawners in time earns goodwill and loot.

use super::camp::Camp;
use super::event_structures::Then;
use super::events::EventMarker;
use super::factions::Why;
use super::recreation::roll;
use super::traders::DAY;
use super::{BlockView, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub const TEMPLATE: &str = "foundry_settlements:faction_pieces/camps/barbarian_camp";
pub const SPAWNER: &str = "minecraft:spawner";
pub const MIN_DISTANCE: u32 = 16;
pub const MAX_DISTANCE: u32 = 48;
pub const TIME_LIMIT: u64 = 5 * DAY;
pub const GOODWILL: f32 = 15.0;
pub const LOOT_TABLE: &str = "minecraft:chests/pillager_outpost";
pub const MARKER_ID: &str = "event-bandit_camp";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanditCamp {
    pub until: u64,
    /// Spawners not yet seen broken.
    pub spawners: Vec<Pos>,
    /// The built camp's low corner and size; zero in saves from before they were kept.
    #[serde(default)]
    pub origin: Pos,
    #[serde(default)]
    pub size: Pos,
}

impl Camp {
    pub(super) fn open_bandit_camp(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.bandit.is_some()
            || self.trade.events.structures.iter().any(|p| matches!(p.then, Then::BanditCamp))
        {
            return false;
        }
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        self.place_event_structure(w, now, center, TEMPLATE, MIN_DISTANCE, MAX_DISTANCE, seed, Then::BanditCamp)
    }

    /// Sets the quest up in the camp that stands at `spot`.
    pub(super) fn raise_bandit_camp(&mut self, w: &mut dyn World, now: u64, spot: Pos, size: Pos) -> bool {
        let mut spawners = Vec::new();
        for x in spot[0]..spot[0] + size[0] {
            for y in spot[1]..spot[1] + size[1] {
                for z in spot[2]..spot[2] + size[2] {
                    if w.block_id([x, y, z]).as_deref() == Some(SPAWNER) {
                        spawners.push([x, y, z]);
                    }
                }
            }
        }
        if spawners.is_empty() {
            return false;
        }
        let until = now.saturating_add(TIME_LIMIT);
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos: [spot[0] + size[0] / 2, spot[1], spot[2] + size[2] / 2],
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.bandit_camp".to_owned(),
            label_fallback: "Bandit camp".to_owned(),
            colour: 0xC0392B,
            expires_at: until,
        });
        self.trade.events.bandit = Some(BanditCamp { until, spawners, origin: spot, size });
        true
    }

    pub(super) fn bandit_camp_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(quest) = self.trade.events.bandit.as_mut() else {
            return;
        };
        quest.spawners.retain(|&p| {
            w.block(p) == BlockView::Unloaded || w.block_id(p).as_deref() == Some(SPAWNER)
        });
        let (cleared, expired) = (quest.spawners.is_empty(), now >= quest.until);
        if !cleared && !expired {
            return;
        }
        self.trade.events.bandit = None;
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        if !cleared {
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.bandit_camp_expired",
                "The bandits dug in: the chance to drive them out for a reward has passed."
            ));
            return;
        }
        if let Some(faction) = self.factions.pick_friendly(roll(self.seed() ^ now), 1) {
            self.factions
                .change_goodwill(faction, GOODWILL, Why::Event, now);
        }
        w.spawn_event_items(
            self.hall.unwrap_or(self.center),
            Some(LOOT_TABLE),
            None,
            1,
            false,
        );
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.bandit_camp_destroyed",
            "The bandit camp is destroyed! The loot was brought to the colony."
        ));
    }
}
