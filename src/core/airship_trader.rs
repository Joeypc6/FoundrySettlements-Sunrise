//! #454: an airship passes overhead and trades only by radio, through a powered radio telegraph.

use super::camp::Camp;
use super::recreation::roll;
use super::traders::{ALLY_CARAVANS, Caravan, Kind, make_offers, pick_name};
use crate::line;

pub const RADIO_TELEGRAPH: &str = "foundry_settlements:radio_telegraph";
/// How long a pass lasts when the event gives no duration.
pub const PASS_TICKS: u64 = 12_000;

impl Camp {
    pub fn airship_overhead(&self) -> bool {
        self.trade
            .caravan
            .as_ref()
            .is_some_and(|c| c.kind == Kind::Airship)
    }

    /// False while the caravan is an airship and no powered telegraph can reach it.
    pub fn airship_reachable(&self) -> bool {
        !self.airship_overhead() || !self.rt.powered_telegraphs.is_empty()
    }

    pub fn airship_sender(&self, seed: u64) -> Option<u8> {
        self.factions.pick_friendly(seed, ALLY_CARAVANS)
    }

    /// An airship has no entity (uuid 0): nothing walks in, and it is gone when its time is up.
    pub fn begin_airship(&mut self, now: u64, duration: u64, seed: u64) -> bool {
        if self.trade.caravan.is_some() {
            return false;
        }
        let Some(faction) = self.airship_sender(seed) else {
            return false;
        };
        let r = roll(seed ^ 0xA1_5419);
        let name = pick_name(self, r);
        self.trade.caravan = Some(Caravan {
            kind: Kind::Airship,
            name,
            uuid: 0,
            arrived: now,
            leaves: now.saturating_add(duration),
            purse: Kind::Airship.purse(r >> 8),
            offers: make_offers(Kind::Airship, r),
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
            "The airship of %s has passed.",
            car.name.clone()
        ));
    }
}
