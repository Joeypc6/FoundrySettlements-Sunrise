use super::Line;
use super::power::{Face, VoltageTier};
use super::rules::Rules;
use crate::line;
use serde::{Deserialize, Serialize};

pub const RF_CONVERTER_BLOCK: &str = "foundry_settlements:rf_converter";
pub const MIN_EFFICIENCY_PERCENT: i32 = 10;
pub const MAX_EFFICIENCY_PERCENT: i32 = 90;
pub const DEFAULT_EFFICIENCY_PERCENT: i32 = 75;
pub const BASE_RF_PER_EU: u32 = 4;
pub const SCALED_DENOM: u32 = BASE_RF_PER_EU * 100;
pub const OUTPUT_TIER: VoltageTier = VoltageTier::Lv;
pub const OUTPUT_AMPS: u32 = 1;
pub const BUFFER_CAPACITY_EU: u32 = OUTPUT_TIER.voltage() * 2;
/// Ticks the feed is averaged over: its 32 EU packets leave in bursts, the RF comes in as it likes.
const RATE_WINDOW: u32 = 20;
/// A buffer full this long may give whole packets again, in case its source grew.
const FULL_TICKS: u32 = 200;
const TRY_TICKS: u32 = 2 * RATE_WINDOW;
pub const MAX_WEAR_TICKS: u32 = 7 * 24_000;
pub const MAX_PUSH_BUFFER_RF: u32 = (OUTPUT_TIER.voltage() * SCALED_DENOM) / MIN_EFFICIENCY_PERCENT as u32;

pub const fn clamp_efficiency(percent: i32) -> u32 {
    if percent < MIN_EFFICIENCY_PERCENT {
        MIN_EFFICIENCY_PERCENT as u32
    } else if percent > MAX_EFFICIENCY_PERCENT {
        MAX_EFFICIENCY_PERCENT as u32
    } else {
        percent as u32
    }
}

pub const fn max_rf_per_tick(eff_percent: i32) -> u32 {
    let eff = clamp_efficiency(eff_percent);
    (OUTPUT_TIER.voltage() * SCALED_DENOM).div_ceil(eff)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RfConverterState {
    pub out_face: Face,
    pub stored_eu: u32,
    pub scaled_eu_rem: u32,
    pub wear: u32,
    #[serde(skip)]
    pub last_rf_in: u32,
    #[serde(skip)]
    pub last_eu_out: u32,
    #[serde(skip)]
    feed: Feed,
}

/// What a converter's source gives, seen over whole windows. Not saved: it is measured again in a second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Feed {
    /// EU (times [`SCALED_DENOM`]) converted in this tick, in this window, and per tick in the last window.
    tick: u64,
    sum: u64,
    rate: u64,
    ticks: u32,
    measured: bool,
    /// The buffer had no room for all of this tick's RF, so the tick says nothing about the source.
    limited: bool,
    full: u32,
    trying: u32,
}

impl Default for RfConverterState {
    fn default() -> Self {
        Self::new(Face::North)
    }
}

impl RfConverterState {
    pub const fn new(out_face: Face) -> Self {
        Self { out_face, stored_eu: 0, scaled_eu_rem: 0, wear: 0, last_rf_in: 0, last_eu_out: 0, feed: Feed { tick: 0, sum: 0, rate: 0, ticks: 0, measured: false, limited: false, full: 0, trying: 0 } }
    }

    pub const fn capacity_eu(&self) -> u32 {
        BUFFER_CAPACITY_EU
    }

    pub const fn is_worn_out(&self) -> bool {
        self.wear >= MAX_WEAR_TICKS
    }

    pub const fn wear_percent(&self) -> u32 {
        ((self.wear as u64 * 100) / MAX_WEAR_TICKS as u64) as u32
    }

    /// The one readout the multimeter and Jade both show.
    pub fn readout_line(&self, rules: &Rules) -> Line {
        if !rules.power_enabled || !rules.power_rf_converter {
            return line!("message.foundry_settlements.power_meter_rf_converter_disabled", "RF->LV Converter: disabled by power_rf_converter rule.");
        }
        if rules.power_rf_wear && self.is_worn_out() {
            return line!("message.foundry_settlements.power_meter_rf_converter_worn", "RF->LV Converter: worn out (100%% wear) and needs repair.");
        }
        let eff = clamp_efficiency(rules.power_rf_efficiency_percent);
        line!(
            "message.foundry_settlements.power_meter_rf_converter",
            "RF->LV Converter (%s%% eff, %s%% loss): %s RF/t in -> %s EU/t out, buffer %s/%s EU, wear %s%%.",
            eff,
            100 - eff,
            self.last_rf_in,
            self.last_eu_out,
            self.stored_eu,
            self.capacity_eu(),
            self.wear_percent()
        )
    }

    pub fn repair(&mut self) {
        self.wear = 0;
    }

    pub fn reset_tick_telemetry(&mut self) {
        self.last_rf_in = 0;
        self.last_eu_out = 0;
        let full = self.stored_eu >= BUFFER_CAPACITY_EU;
        let f = &mut self.feed;
        f.sum += if f.limited { f.tick.max(f.rate) } else { f.tick };
        f.ticks += 1;
        if f.ticks >= RATE_WINDOW {
            f.rate = f.sum / u64::from(f.ticks);
            (f.sum, f.ticks, f.measured) = (0, 0, true);
        }
        if full {
            f.full = f.full.saturating_add(1);
            f.trying = 0;
        } else {
            f.trying = if f.full >= FULL_TICKS { TRY_TICKS } else { f.trying.saturating_sub(1) };
            f.full = 0;
        }
        (f.tick, f.limited) = (0, full);
    }

    pub fn is_active(&self, rules: &Rules) -> bool {
        rules.power_enabled && rules.power_rf_converter && !(rules.power_rf_wear && self.is_worn_out())
    }

    /// EU/t this converter's source keeps up. Its 32 EU packets leave less than one a tick, so a single tick
    /// shows too much or nothing, and converters taking turns would hide a brownout.
    pub fn sustained_eu(&self, rules: &Rules) -> u32 {
        if !self.is_active(rules) {
            return 0;
        }
        if self.feed.measured {
            return (self.feed.rate / u64::from(SCALED_DENOM)).min(u64::from(OUTPUT_TIER.voltage())) as u32;
        }
        self.first_supply_eu(rules)
    }

    /// EU/t the brownout rule may count on: the sustained feed, or for a while a whole packet from a buffer that
    /// had long been full.
    pub fn supply_eu(&self, rules: &Rules) -> u32 {
        if self.is_active(rules) && self.feed.measured && (self.feed.full >= FULL_TICKS || self.feed.trying > 0) {
            return OUTPUT_TIER.voltage();
        }
        self.sustained_eu(rules)
    }

    /// Before the first window is over.
    fn first_supply_eu(&self, rules: &Rules) -> u32 {
        if !self.is_active(rules) {
            return 0;
        }
        let packet = OUTPUT_TIER.voltage();
        let rate = u64::from(self.last_rf_in) * clamp_efficiency(rules.power_rf_efficiency_percent) as u64 / u64::from(SCALED_DENOM);
        let ready = if self.stored_eu >= packet { packet } else { 0 };
        self.last_eu_out.max(ready).max(rate.min(u64::from(packet)) as u32)
    }

    pub fn want_rf(&self, rules: &Rules) -> u32 {
        if !self.is_active(rules) || self.stored_eu >= BUFFER_CAPACITY_EU {
            return 0;
        }
        let eff = clamp_efficiency(rules.power_rf_efficiency_percent) as u64;
        let room_eu = (BUFFER_CAPACITY_EU - self.stored_eu) as u64;
        let max_scaled = room_eu * SCALED_DENOM as u64 + (SCALED_DENOM as u64 - 1);
        let rf_for_room = (max_scaled.saturating_sub(self.scaled_eu_rem as u64) / eff) as u32;
        rf_for_room.min(max_rf_per_tick(rules.power_rf_efficiency_percent))
    }

    pub fn accept_rf(&mut self, rf: u32, eff_percent: i32) -> u32 {
        if rf == 0 || self.stored_eu >= BUFFER_CAPACITY_EU {
            return 0;
        }
        let eff = clamp_efficiency(eff_percent) as u64;
        let total_scaled = self.scaled_eu_rem as u64 + rf as u64 * eff;
        let produced_eu = (total_scaled / SCALED_DENOM as u64) as u32;
        let rem = (total_scaled % SCALED_DENOM as u64) as u32;
        let room = BUFFER_CAPACITY_EU.saturating_sub(self.stored_eu);
        let added_eu = produced_eu.min(room);
        self.stored_eu += added_eu;
        self.scaled_eu_rem = if self.stored_eu >= BUFFER_CAPACITY_EU { 0 } else { rem };
        self.last_rf_in = self.last_rf_in.saturating_add(rf);
        self.feed.tick += u64::from(rf) * eff;
        self.feed.limited |= self.stored_eu >= BUFFER_CAPACITY_EU;
        added_eu
    }

    pub fn record_wear(&mut self, rules: &Rules) {
        if rules.power_rf_wear {
            self.wear = self.wear.saturating_add(1).min(MAX_WEAR_TICKS);
        }
    }
}
