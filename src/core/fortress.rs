//! EV26 (#459): a dormant enemy field fortress drops in and stays until every part is taken out.

use super::camp::Camp;
use super::events::EventMarker;
use super::factions::FactionKind;
use super::recreation::roll;
use super::{BlockView, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub const STYLES: [FactionKind; 5] = [
    FactionKind::Pirates,
    FactionKind::Barbarians,
    FactionKind::DesertRaiders,
    FactionKind::Norsemen,
    FactionKind::Illagers,
];
/// Turrets, power core and dormant spawner housings.
pub const PARTS: [&str; 3] = [
    "minecraft:dispenser",
    "minecraft:lodestone",
    "minecraft:crying_obsidian",
];
pub const MIN_DISTANCE: u32 = 20;
pub const MAX_DISTANCE: u32 = 56;
pub const MARKER_ID: &str = "event-field_fortress";

pub fn template(style: FactionKind) -> String {
    format!("foundry_settlements:fortress/{}", style.key())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fortress {
    pub faction: FactionKind,
    /// Parts not yet seen broken.
    pub parts: Vec<Pos>,
}

impl Camp {
    pub(super) fn open_field_fortress(
        &mut self,
        w: &mut dyn World,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if self.trade.events.fortress.is_some() {
            return false;
        }
        let faction = STYLES[(roll(seed ^ 0xF047) % STYLES.len() as u64) as usize];
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let Some((spot, size)) = self.place_event_structure(
            w,
            center,
            &template(faction),
            MIN_DISTANCE,
            MAX_DISTANCE,
            seed,
        ) else {
            return false;
        };
        let mut parts = Vec::new();
        for x in spot[0]..spot[0] + size[0] {
            for y in spot[1]..spot[1] + size[1] {
                for z in spot[2]..spot[2] + size[2] {
                    if w.block_id([x, y, z])
                        .is_some_and(|id| PARTS.contains(&id.as_str()))
                    {
                        parts.push([x, y, z]);
                    }
                }
            }
        }
        if parts.is_empty() {
            return false;
        }
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos: [spot[0] + size[0] / 2, spot[1], spot[2] + size[2] / 2],
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.field_fortress".to_owned(),
            label_fallback: "Field fortress".to_owned(),
            colour: 0x7D3C98,
            expires_at: u64::MAX,
        });
        self.trade.events.fortress = Some(Fortress { faction, parts });
        true
    }

    pub(super) fn field_fortress_step(&mut self, w: &mut dyn World) {
        let Some(fortress) = self.trade.events.fortress.as_mut() else {
            return;
        };
        fortress.parts.retain(|&p| {
            w.block(p) == BlockView::Unloaded
                || w.block_id(p).is_some_and(|id| PARTS.contains(&id.as_str()))
        });
        if !fortress.parts.is_empty() {
            return;
        }
        self.trade.events.fortress = None;
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.field_fortress_destroyed",
            "The field fortress has been taken apart."
        ));
    }
}
