//! #454, #910: a sky-merchant passes overhead and trades only through a powered Signal Console and a Trade Beacon.

use super::camp::Camp;
use super::recreation::roll;
use super::orbital_trade::ship_kind;
use super::traders::{ALLY_CARAVANS, Caravan, Kind, make_offers, pick_name};
use crate::line;

pub const RADIO_TELEGRAPH: &str = "foundry_settlements:radio_telegraph";

impl Camp {
    pub fn airship_overhead(&self) -> bool {
        self.trade
            .caravan
            .as_ref()
            .is_some_and(Caravan::airborne)
    }

    /// False while a sky-merchant is overhead and no powered console and beacon can reach it.
    pub fn airship_reachable(&self) -> bool {
        self.sky_refusal().is_none()
    }

    pub fn airship_sender(&self, seed: u64) -> Option<u8> {
        self.factions.pick_friendly(seed, ALLY_CARAVANS)
    }

    /// A ship has no entity (uuid 0): nothing walks in, and it is gone when its time is up.
    pub fn begin_airship(&mut self, now: u64, duration: u64, seed: u64) -> bool {
        if self.trade.caravan.is_some() {
            return false;
        }
        let r = roll(seed ^ 0xA1_5419);
        let kind = ship_kind(r >> 16);
        let sender = if kind == Kind::Slaver { Some(self.factions.sender_of(kind)) } else { self.airship_sender(seed) };
        let Some(faction) = sender else {
            return false;
        };
        let name = pick_name(self, r);
        self.trade.caravan = Some(Caravan {
            kind,
            sky: true,
            name,
            uuid: 0,
            arrived: now,
            leaves: now.saturating_add(duration),
            purse: kind.purse(r >> 8),
            offers: make_offers(kind, r),
            captives: Vec::new(),
            spot: self.center,
            edge: self.center,
            departing: false,
            met: true,
            missing: 0,
            faction,
            pack_animals: Vec::new(),
        });
        true
    }

    pub(super) fn airship_step(&mut self, car: Caravan, now: u64) {
        if now < car.leaves {
            self.trade.caravan = Some(car);
            return;
        }
        self.rt.trade.cart.clear();
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.airship_gone",
            "The ship of %s has passed.",
            car.name.clone()
        ));
    }
}
