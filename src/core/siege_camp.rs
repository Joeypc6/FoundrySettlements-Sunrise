//! EV24 (#457): a hostile faction pitches a fortified camp; breaking its supply barrels ends it.

use super::camp::Camp;
use super::events::EventMarker;
use super::presence::culture_of;
use super::raiders::kind_of;
use super::raids::Role;
use super::recreation::roll;
use super::traders::DAY;
use super::{BlockView, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub const TEMPLATE: &str = "foundry_settlements:faction_pieces/camps/siege_camp";
pub const SUPPLY: &str = "minecraft:barrel";
pub const MIN_DISTANCE: u32 = 40;
pub const MAX_DISTANCE: u32 = 64;
pub const MARKER_ID: &str = "event-siege_camp";

/// Offsets into the template (`tools/make_siege_camp.py`): the four turret decks, then the yard.
pub const CREW: [(Role, Pos); 8] = [
    (Role::Archer, [1, 4, 1]),
    (Role::Archer, [11, 4, 1]),
    (Role::Archer, [1, 4, 11]),
    (Role::Archer, [11, 4, 11]),
    (Role::Chief, [6, 0, 6]),
    (Role::Melee, [3, 0, 6]),
    (Role::Melee, [9, 0, 6]),
    (Role::Melee, [6, 0, 10]),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiegeCamp {
    pub faction: u8,
    pub origin: Pos,
    pub size: Pos,
    /// Supply barrels not yet seen broken.
    pub supplies: Vec<Pos>,
}

impl SiegeCamp {
    pub fn centre(&self) -> Pos {
        [
            self.origin[0] + self.size[0] / 2,
            self.origin[1],
            self.origin[2] + self.size[2] / 2,
        ]
    }
}

/// The hostile factions that fight with a raider culture.
fn besiegers(camp: &Camp) -> Vec<u8> {
    camp.factions
        .hostile_ids()
        .into_iter()
        .filter(|&id| {
            camp.factions
                .get(id)
                .is_some_and(|f| f.kind.culture().is_some())
        })
        .collect()
}

pub(super) fn eligible(camp: &Camp) -> bool {
    camp.trade.events.siege.is_none() && !besiegers(camp).is_empty()
}

impl Camp {
    pub(super) fn open_siege_camp(
        &mut self,
        w: &mut dyn World,
        now: u64,
        at: Option<Pos>,
        seed: u64,
    ) -> bool {
        if !eligible(self) {
            return false;
        }
        let pool = besiegers(self);
        let faction = pool[(roll(seed) % pool.len() as u64) as usize];
        let Some(culture) = self.factions.get(faction).map(|f| culture_of(f.kind)) else {
            return false;
        };
        let center = at.unwrap_or_else(|| self.hall.unwrap_or(self.center));
        let Some((spot, size)) =
            self.place_event_structure(w, center, TEMPLATE, MIN_DISTANCE, MAX_DISTANCE, seed)
        else {
            return false;
        };
        let mut supplies = Vec::new();
        for x in spot[0]..spot[0] + size[0] {
            for y in spot[1]..spot[1] + size[1] {
                for z in spot[2]..spot[2] + size[2] {
                    if w.block_id([x, y, z]).as_deref() == Some(SUPPLY) {
                        supplies.push([x, y, z]);
                    }
                }
            }
        }
        if supplies.is_empty() {
            return false;
        }
        for (role, off) in CREW {
            w.siege_crew(
                kind_of(culture, role),
                [spot[0] + off[0], spot[1] + off[1], spot[2] + off[2]],
            );
        }
        let siege = SiegeCamp {
            faction,
            origin: spot,
            size,
            supplies,
        };
        self.mark_siege(&siege, now);
        self.trade.events.siege = Some(siege);
        true
    }

    fn mark_siege(&mut self, siege: &SiegeCamp, now: u64) {
        self.trade.events.markers.retain(|m| m.id != MARKER_ID);
        self.trade.events.markers.push(EventMarker {
            id: MARKER_ID.to_owned(),
            pos: siege.centre(),
            dimension: "minecraft:overworld".to_owned(),
            label_key: "marker.foundry_settlements.siege_camp".to_owned(),
            label_fallback: "Siege camp".to_owned(),
            colour: 0x8E1B1B,
            expires_at: now.saturating_add(DAY),
        });
    }

    pub(super) fn siege_camp_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(mut siege) = self.trade.events.siege.take() else {
            return;
        };
        siege.supplies.retain(|&p| {
            w.block(p) == BlockView::Unloaded || w.block_id(p).as_deref() == Some(SUPPLY)
        });
        if siege.supplies.is_empty() {
            self.trade.events.markers.retain(|m| m.id != MARKER_ID);
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.siege_camp_destroyed",
                "The siege camp's supplies are destroyed. The siege is over!"
            ));
            return;
        }
        self.mark_siege(&siege, now);
        self.trade.events.siege = Some(siege);
    }
}
