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
/// Fewer ticks than this with room in the buffer say too little about the source.
const MIN_FREE_TICKS: u32 = 5;
/// After this many windows in a row with RF turned away, the converter counts as a whole packet a tick until its
/// buffer has run down: only then does it show what its source can do. Each failed try doubles the wait.
const FIRST_WAIT: u32 = 3;
const LONGEST_WAIT: u32 = 48;
const PACKET_SCALED: u64 = OUTPUT_TIER.voltage() as u64 * SCALED_DENOM as u64;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Feed {
    /// EU per tick (times [`SCALED_DENOM`]) the source keeps up. While some of it is turned away this stays at the most
    /// it has shown, so a source that comes in pulses does not start a brownout.
    rate: u64,
    /// The same by the latest measurement, for the power summary.
    shown: u64,
    measured: bool,
    /// EU (times [`SCALED_DENOM`]) converted in this tick.
    tick: u64,
    ticks: u32,
    /// Ticks with room for all of the RF, and the EU converted in them. Kept until there are enough of them.
    free: u32,
    sum: u64,
    /// Seen in this window: EU converted, RF turned away.
    fed: bool,
    surplus: bool,
    /// The buffer had no room for all of this tick's RF, so the tick says nothing about the source.
    limited: bool,
    /// Windows in a row with a surplus, and how many it takes for `ample`.
    surpluses: u32,
    wait: u32,
    ample: bool,
}

impl Default for RfConverterState {
    fn default() -> Self {
        Self::new(Face::North)
    }
}

impl Default for Feed {
    fn default() -> Self {
        Self::NEW
    }
}

impl Feed {
    const NEW: Self = Self { rate: 0, shown: 0, measured: false, tick: 0, ticks: 0, free: 0, sum: 0, fed: false, surplus: false, limited: false, surpluses: 0, wait: FIRST_WAIT, ample: false };

    fn end_window(&mut self) {
        let average = self.sum.div_ceil(u64::from(self.free.max(1)));
        if !self.surplus {
            // Nothing was turned away: this is all the source gives.
            (self.rate, self.shown) = (average, average);
            self.wait = match (self.fed, self.ample) {
                (false, _) => FIRST_WAIT,
                (true, true) => (self.wait * 2).min(LONGEST_WAIT),
                (true, false) => self.wait,
            };
            (self.surpluses, self.ample) = (0, false);
        } else {
            if !self.fed {
                (self.rate, self.shown) = (0, 0);
            } else if self.free >= MIN_FREE_TICKS {
                (self.rate, self.shown) = (self.rate.max(average), average);
            }
            if self.ample {
                self.wait = (self.wait - 1).max(FIRST_WAIT);
            }
            self.surpluses = self.surpluses.saturating_add(1);
            self.ample |= self.surpluses >= self.wait;
        }
        if !self.surplus || !self.fed || self.free >= MIN_FREE_TICKS {
            (self.free, self.sum) = (0, 0);
        }
        (self.ticks, self.fed, self.surplus, self.measured) = (0, false, false, true);
    }
}

impl RfConverterState {
    pub const fn new(out_face: Face) -> Self {
        Self { out_face, stored_eu: 0, scaled_eu_rem: 0, wear: 0, last_rf_in: 0, last_eu_out: 0, feed: Feed::NEW }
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
        f.fed |= f.tick > 0;
        // A whole packet in one tick is the most a converter ever takes, however full it is afterwards.
        if f.limited && f.tick < PACKET_SCALED {
            f.surplus = true;
        } else {
            f.sum += f.tick;
            f.free += 1;
        }
        f.ticks += 1;
        if f.ticks >= RATE_WINDOW {
            f.end_window();
        }
        (f.tick, f.limited) = (0, full);
    }

    pub fn is_active(&self, rules: &Rules) -> bool {
        rules.power_enabled && rules.power_rf_converter && !(rules.power_rf_wear && self.is_worn_out())
    }

    /// EU/t (times [`SCALED_DENOM`]) this converter's source gives, for the power summary. Its 32 EU packets leave less
    /// than one a tick, so a single tick shows too much or nothing.
    /// Add up all converters before dividing, or each one loses up to 1 EU/t.
    pub fn sustained_scaled(&self, rules: &Rules) -> u64 {
        self.per_tick(self.feed.shown, rules)
    }

    fn per_tick(&self, measured: u64, rules: &Rules) -> u64 {
        if !self.is_active(rules) {
            0
        } else if self.feed.measured {
            measured.min(PACKET_SCALED)
        } else {
            u64::from(self.first_supply_eu(rules)) * u64::from(SCALED_DENOM)
        }
    }

    /// EU/t (times [`SCALED_DENOM`]) the brownout rule may count on: the sustained feed, or a whole packet while
    /// the source gives more than the grid takes.
    pub fn supply_scaled(&self, rules: &Rules) -> u64 {
        if self.is_active(rules) && self.feed.ample {
            return PACKET_SCALED;
        }
        self.per_tick(self.feed.rate, rules)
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
