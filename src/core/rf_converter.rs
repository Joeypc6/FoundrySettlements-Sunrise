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
}

impl Default for RfConverterState {
    fn default() -> Self {
        Self::new(Face::North)
    }
}

impl RfConverterState {
    pub const fn new(out_face: Face) -> Self {
        Self { out_face, stored_eu: 0, scaled_eu_rem: 0, wear: 0, last_rf_in: 0, last_eu_out: 0 }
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
    }

    pub fn is_active(&self, rules: &Rules) -> bool {
        rules.power_enabled && rules.power_rf_converter && !(rules.power_rf_wear && self.is_worn_out())
    }

    /// EU/t this converter feeds a grid. Its 32 EU packets leave less than one a tick, so between them this is
    /// what the tick's RF converts to, or the brownout rule sheds the whole grid.
    pub fn supply_eu(&self, rules: &Rules) -> u32 {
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
        added_eu
    }

    pub fn record_wear(&mut self, rules: &Rules) {
        if rules.power_rf_wear {
            self.wear = self.wear.saturating_add(1).min(MAX_WEAR_TICKS);
        }
    }
}
