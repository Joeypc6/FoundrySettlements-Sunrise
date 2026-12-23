//! Silver, the colony currency, and the one-time conversion of emerald-era saves (#229).

use super::camp::Camp;
use super::{Pos, World};

pub const SILVER: &str = "foundry_settlements:silver";
pub const EMERALD: &str = "minecraft:emerald";
/// The fixed conversion rate, and an emerald's trade value in silver.
pub const PER_EMERALD: u32 = 10;
/// Silver is a small-volume material: metal items take this many times the usual amount.
pub const SMALL_VOLUME: u32 = 10;
/// The first camp format whose saved prices are in silver.
pub const SILVER_VERSION: u32 = 3;

pub fn from_emeralds(n: u32) -> u32 {
    n.saturating_mul(PER_EMERALD)
}

impl Camp {
    /// Converts every saved emerald amount once and queues the treasury exchange.
    pub(crate) fn migrate_silver(&mut self) {
        if self.version >= SILVER_VERSION {
            return;
        }
        self.version = SILVER_VERSION;
        self.treasury_in_emeralds = true;
        if let Some(car) = self.trade.caravan.as_mut() {
            car.purse = from_emeralds(car.purse);
            car.captives
                .iter_mut()
                .for_each(|c| c.price = from_emeralds(c.price));
        }
        for guest in &mut self.trade.guests {
            if let super::events::Role::Hireable { fee, .. } = &mut guest.role {
                *fee = from_emeralds(*fee);
            }
        }
        if let Some(draft) = self.caravan_draft.as_mut() {
            draft.silver = from_emeralds(draft.silver);
        }
        self.caravans
            .iter_mut()
            .for_each(|c| c.silver = from_emeralds(c.silver));
        for k in &mut self.kidnapped {
            k.info.ransom = from_emeralds(k.info.ransom);
            if let Some(d) = k.demand.as_mut() {
                d.amount = from_emeralds(d.amount);
            }
        }
        self.factions.scale_trade_rest(PER_EMERALD);
    }

    /// Swaps stockpiled emeralds for silver; a full container keeps its emeralds and is retried.
    pub(crate) fn exchange_treasury(&mut self, w: &mut dyn World, containers: &[Pos]) {
        if !self.treasury_in_emeralds || containers.is_empty() {
            return;
        }
        let mut left = false;
        for &pos in containers {
            let n = self.available(w, pos, EMERALD);
            if n > 0
                && !w.stock_exchange(
                    &[(pos, EMERALD.to_owned(), n)],
                    &[(pos, SILVER.to_owned(), from_emeralds(n))],
                )
            {
                left = true;
            }
        }
        self.treasury_in_emeralds = left;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_camps_convert_their_prices_once() {
        let mut camp = Camp::new(1, "a", [0, 64, 0]);
        camp.version = SILVER_VERSION - 1;
        camp.caravan_draft = Some(serde_json::from_str(r#"{"emeralds":7}"#).unwrap());
        camp.migrate_silver();
        assert_eq!(camp.version, SILVER_VERSION);
        assert!(camp.treasury_in_emeralds);
        camp.treasury_in_emeralds = false;
        camp.migrate_silver();
        assert!(!camp.treasury_in_emeralds);
        assert_eq!(camp.caravan_draft.unwrap().silver, 70);
    }

    #[test]
    fn silver_is_never_traded_and_emeralds_are_goods() {
        assert_eq!(super::super::traders::value(SILVER), None);
        assert_eq!(super::super::traders::value(EMERALD), Some(PER_EMERALD));
    }
}
