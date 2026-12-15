//! BAT1/BAT2: GregTech-style batteries (ULV-HV) and 1/4/9/16-slot battery buffers.
//! Pure Rust simulation with no engine types; capacities match GT5u Sunrise / issue #149.

use super::line::Line;
use super::power::{Face, OvervoltageError, VoltageTier};
use super::rules::Rules;
use serde::{Deserialize, Serialize};

pub const BATTERY_COMPONENT: &str = "foundry_settlements:battery";

pub const BATTERY_ULV: &str = "foundry_settlements:battery_ulv";
pub const BATTERY_LV: &str = "foundry_settlements:battery_lv";
pub const BATTERY_MV: &str = "foundry_settlements:battery_mv";
pub const BATTERY_HV: &str = "foundry_settlements:battery_hv";

pub const ALL_BATTERY_IDS: [&str; 4] = [BATTERY_ULV, BATTERY_LV, BATTERY_MV, BATTERY_HV];

pub const ALL_BUFFER_IDS: [&str; 16] = [
    "foundry_settlements:battery_buffer_ulv_1",
    "foundry_settlements:battery_buffer_ulv_4",
    "foundry_settlements:battery_buffer_ulv_9",
    "foundry_settlements:battery_buffer_ulv_16",
    "foundry_settlements:battery_buffer_lv_1",
    "foundry_settlements:battery_buffer_lv_4",
    "foundry_settlements:battery_buffer_lv_9",
    "foundry_settlements:battery_buffer_lv_16",
    "foundry_settlements:battery_buffer_mv_1",
    "foundry_settlements:battery_buffer_mv_4",
    "foundry_settlements:battery_buffer_mv_9",
    "foundry_settlements:battery_buffer_mv_16",
    "foundry_settlements:battery_buffer_hv_1",
    "foundry_settlements:battery_buffer_hv_4",
    "foundry_settlements:battery_buffer_hv_9",
    "foundry_settlements:battery_buffer_hv_16",
];

pub const SELF_DISCHARGE_TICKS_PER_DAY: u64 = 24_000;
/// Percentage of effective capacity lost per Minecraft day when stored outside a buffer.
pub const SELF_DISCHARGE_PERCENT_PER_DAY: u64 = 2;
/// Durability scale used to render the charge bar on battery items.
pub const ITEM_BAR_MAX_DAMAGE: i32 = 1000;

/// Static specification of a battery item tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BatterySpec {
    pub tier: VoltageTier,
    pub base_capacity_eu: u64,
    pub rechargeable: bool,
}

impl BatterySpec {
    pub const fn for_tier(tier: VoltageTier) -> Self {
        match tier {
            VoltageTier::Ulv => Self { tier, base_capacity_eu: 1_000, rechargeable: false },
            VoltageTier::Lv => Self { tier, base_capacity_eu: 100_000, rechargeable: true },
            VoltageTier::Mv => Self { tier, base_capacity_eu: 400_000, rechargeable: true },
            VoltageTier::Hv => Self { tier, base_capacity_eu: 1_600_000, rechargeable: true },
        }
    }

    pub const fn item_id(self) -> &'static str {
        match self.tier {
            VoltageTier::Ulv => BATTERY_ULV,
            VoltageTier::Lv => BATTERY_LV,
            VoltageTier::Mv => BATTERY_MV,
            VoltageTier::Hv => BATTERY_HV,
        }
    }

    pub fn from_item_id(id: &str) -> Option<Self> {
        let tier = match id {
            BATTERY_ULV => VoltageTier::Ulv,
            BATTERY_LV => VoltageTier::Lv,
            BATTERY_MV => VoltageTier::Mv,
            BATTERY_HV => VoltageTier::Hv,
            _ => return None,
        };
        Some(Self::for_tier(tier))
    }

    pub fn effective_capacity_eu(self, capacity_percent: i32) -> u64 {
        let pct = capacity_percent.clamp(25, 300) as u64;
        ((self.base_capacity_eu.saturating_mul(pct)) / 100).max(1)
    }
}

/// Persistent state of a single battery item (inside a buffer or serialized on an item stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryItem {
    pub tier: VoltageTier,
    pub stored_eu: u64,
    #[serde(default)]
    pub last_tick: u64,
}

impl BatteryItem {
    pub const fn new_empty(tier: VoltageTier) -> Self {
        Self { tier, stored_eu: 0, last_tick: 0 }
    }

    pub fn new_full(tier: VoltageTier, rules: &Rules) -> Self {
        let cap = BatterySpec::for_tier(tier).effective_capacity_eu(rules.battery_capacity_percent);
        Self { tier, stored_eu: cap, last_tick: 0 }
    }

    pub fn with_charge(tier: VoltageTier, eu: u64, rules: &Rules) -> Self {
        let cap = BatterySpec::for_tier(tier).effective_capacity_eu(rules.battery_capacity_percent);
        Self { tier, stored_eu: eu.min(cap), last_tick: 0 }
    }

    pub const fn spec(self) -> BatterySpec {
        BatterySpec::for_tier(self.tier)
    }

    pub const fn voltage(self) -> u32 {
        self.tier.voltage()
    }

    pub const fn is_rechargeable(self) -> bool {
        self.spec().rechargeable
    }

    pub fn capacity_eu(self, rules: &Rules) -> u64 {
        self.spec().effective_capacity_eu(rules.battery_capacity_percent)
    }

    /// Charges the battery at its own voltage tier; single-use batteries refuse recharge.
    pub fn charge(&mut self, voltage: u32, max_eu: u64, rules: &Rules) -> Result<u64, OvervoltageError> {
        let max_v = self.voltage();
        if voltage > max_v {
            return Err(OvervoltageError { received_v: voltage, max_v });
        }
        if !self.is_rechargeable() || VoltageTier::for_voltage(voltage) != Some(self.tier) {
            return Ok(0);
        }
        let cap = self.capacity_eu(rules);
        let space = cap.saturating_sub(self.stored_eu);
        let taken = max_eu.min(space);
        self.stored_eu += taken;
        Ok(taken)
    }

    /// Discharges the battery at its own voltage tier.
    pub fn discharge(&mut self, voltage: u32, max_eu: u64) -> Result<u64, OvervoltageError> {
        let max_v = self.voltage();
        if voltage > max_v {
            return Err(OvervoltageError { received_v: voltage, max_v });
        }
        if VoltageTier::for_voltage(voltage) != Some(self.tier) {
            return Ok(0);
        }
        let given = max_eu.min(self.stored_eu);
        self.stored_eu -= given;
        Ok(given)
    }

    /// Applies slow self-discharge for batteries stored outside a buffer.
    pub fn apply_self_discharge(&mut self, now_tick: u64, rules: &Rules) -> u64 {
        if !rules.battery_self_discharge {
            self.last_tick = now_tick;
            return 0;
        }
        if self.last_tick == 0 || now_tick <= self.last_tick || self.stored_eu == 0 {
            self.last_tick = now_tick;
            return 0;
        }
        let dt = now_tick - self.last_tick;
        let cap = self.capacity_eu(rules);
        let denom = 100u128 * SELF_DISCHARGE_TICKS_PER_DAY as u128;
        let loss = ((cap as u128 * SELF_DISCHARGE_PERCENT_PER_DAY as u128 * dt as u128) / denom) as u64;
        if loss == 0 {
            return 0;
        }
        let drained = loss.min(self.stored_eu);
        self.stored_eu -= drained;
        self.last_tick = now_tick;
        drained
    }

    /// Maps stored EU to vanilla item damage (0 = full, ITEM_BAR_MAX_DAMAGE = empty).
    pub fn damage_value(self, rules: &Rules) -> i32 {
        let cap = self.capacity_eu(rules);
        if self.stored_eu >= cap {
            return 0;
        }
        if self.stored_eu == 0 {
            return ITEM_BAR_MAX_DAMAGE;
        }
        let filled = ((self.stored_eu as u128 * ITEM_BAR_MAX_DAMAGE as u128) / cap as u128) as i32;
        (ITEM_BAR_MAX_DAMAGE - filled).clamp(1, ITEM_BAR_MAX_DAMAGE - 1)
    }

    /// Localized tooltip lines for the battery item.
    pub fn tooltip_lines(self, rules: &Rules) -> Vec<(Line, &'static str)> {
        let cap = self.capacity_eu(rules);
        let charge_line = crate::line!(
            "tooltip.foundry_settlements.battery_charge",
            "Charge: %s/%s EU (%s)",
            self.stored_eu,
            cap,
            self.tier.name()
        );
        let mode_line = if self.is_rechargeable() {
            crate::line!("tooltip.foundry_settlements.battery_rechargeable", "Rechargeable")
        } else {
            crate::line!("tooltip.foundry_settlements.battery_single_use", "Single-use")
        };
        let colour = if self.stored_eu == 0 { "#aaaaaa" } else { "#55ff55" };
        vec![(charge_line, colour), (mode_line, "#aaaaaa")]
    }
}

/// Slot count of a battery buffer block (GT5u: 1, 4, 9, or 16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BufferSize {
    S1,
    S4,
    S9,
    S16,
}

impl BufferSize {
    pub const fn slots(self) -> usize {
        match self {
            BufferSize::S1 => 1,
            BufferSize::S4 => 4,
            BufferSize::S9 => 9,
            BufferSize::S16 => 16,
        }
    }
}

/// Specification of a battery buffer block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BatteryBufferSpec {
    pub tier: VoltageTier,
    pub size: BufferSize,
}

impl BatteryBufferSpec {
    pub const fn new(tier: VoltageTier, size: BufferSize) -> Self {
        Self { tier, size }
    }

    pub const fn block_id(self) -> &'static str {
        use BufferSize::*;
        use VoltageTier::*;
        match (self.tier, self.size) {
            (Ulv, S1) => "foundry_settlements:battery_buffer_ulv_1",
            (Ulv, S4) => "foundry_settlements:battery_buffer_ulv_4",
            (Ulv, S9) => "foundry_settlements:battery_buffer_ulv_9",
            (Ulv, S16) => "foundry_settlements:battery_buffer_ulv_16",
            (Lv, S1) => "foundry_settlements:battery_buffer_lv_1",
            (Lv, S4) => "foundry_settlements:battery_buffer_lv_4",
            (Lv, S9) => "foundry_settlements:battery_buffer_lv_9",
            (Lv, S16) => "foundry_settlements:battery_buffer_lv_16",
            (Mv, S1) => "foundry_settlements:battery_buffer_mv_1",
            (Mv, S4) => "foundry_settlements:battery_buffer_mv_4",
            (Mv, S9) => "foundry_settlements:battery_buffer_mv_9",
            (Mv, S16) => "foundry_settlements:battery_buffer_mv_16",
            (Hv, S1) => "foundry_settlements:battery_buffer_hv_1",
            (Hv, S4) => "foundry_settlements:battery_buffer_hv_4",
            (Hv, S9) => "foundry_settlements:battery_buffer_hv_9",
            (Hv, S16) => "foundry_settlements:battery_buffer_hv_16",
        }
    }

    pub fn from_block_id(id: &str) -> Option<Self> {
        use BufferSize::*;
        use VoltageTier::*;
        Some(match id {
            "foundry_settlements:battery_buffer_ulv_1" => Self::new(Ulv, S1),
            "foundry_settlements:battery_buffer_ulv_4" => Self::new(Ulv, S4),
            "foundry_settlements:battery_buffer_ulv_9" => Self::new(Ulv, S9),
            "foundry_settlements:battery_buffer_ulv_16" => Self::new(Ulv, S16),
            "foundry_settlements:battery_buffer_lv_1" => Self::new(Lv, S1),
            "foundry_settlements:battery_buffer_lv_4" => Self::new(Lv, S4),
            "foundry_settlements:battery_buffer_lv_9" => Self::new(Lv, S9),
            "foundry_settlements:battery_buffer_lv_16" => Self::new(Lv, S16),
            "foundry_settlements:battery_buffer_mv_1" => Self::new(Mv, S1),
            "foundry_settlements:battery_buffer_mv_4" => Self::new(Mv, S4),
            "foundry_settlements:battery_buffer_mv_9" => Self::new(Mv, S9),
            "foundry_settlements:battery_buffer_mv_16" => Self::new(Mv, S16),
            "foundry_settlements:battery_buffer_hv_1" => Self::new(Hv, S1),
            "foundry_settlements:battery_buffer_hv_4" => Self::new(Hv, S4),
            "foundry_settlements:battery_buffer_hv_9" => Self::new(Hv, S9),
            "foundry_settlements:battery_buffer_hv_16" => Self::new(Hv, S16),
            _ => return None,
        })
    }
}

/// Outcome of inserting a battery into a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertResult {
    Inserted { slot: usize },
    Full,
    WrongTier { battery_tier: VoltageTier, buffer_tier: VoltageTier },
}

/// Saved state of a battery buffer block in the power grid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryBufferState {
    pub tier: VoltageTier,
    /// The single output face (block `facing`); the other 5 faces accept charging input.
    pub out_face: Face,
    pub slots: Vec<Option<BatteryItem>>,
    #[serde(skip)]
    pub last_voltage: u32,
    #[serde(skip)]
    pub last_amps: u32,
    #[serde(skip)]
    charged_slots: Vec<bool>,
    #[serde(skip)]
    discharged_slots: Vec<bool>,
}

impl BatteryBufferState {
    pub fn new(tier: VoltageTier, size: BufferSize, out_face: Face) -> Self {
        Self { tier, out_face, slots: vec![None; size.slots()], last_voltage: 0, last_amps: 0, charged_slots: Vec::new(), discharged_slots: Vec::new() }
    }

    pub fn reset_tick(&mut self) {
        self.last_voltage = 0;
        self.last_amps = 0;
        self.charged_slots.clear();
        self.discharged_slots.clear();
    }

    pub fn from_block(id: &str, facing: Option<&str>) -> Option<Self> {
        let spec = BatteryBufferSpec::from_block_id(id)?;
        let out_face = facing.map(Face::from_name).unwrap_or(Face::North);
        Some(Self::new(spec.tier, spec.size, out_face))
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub const fn max_voltage(&self) -> u32 {
        self.tier.voltage()
    }

    pub fn accepts_on_face(&self, face: Face) -> bool {
        face != self.out_face
    }

    pub fn emits_on_face(&self, face: Face) -> bool {
        face == self.out_face
    }

    pub fn battery_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    /// Number of rechargeable batteries with room to accept charge (1 A per slot limit).
    pub fn max_amps_in(&self, rules: &Rules) -> u32 {
        self.slots
            .iter().enumerate()
            .filter(|(i, _)| !self.charged_slots.get(*i).copied().unwrap_or(false))
            .filter_map(|(_, s)| s.as_ref())
            .filter(|b| b.tier == self.tier && b.is_rechargeable() && b.stored_eu < b.capacity_eu(rules))
            .count() as u32
    }

    /// Number of batteries able to emit a full tier-voltage packet this tick (1 A per battery).
    pub fn max_amps_out(&self) -> u32 {
        let v = self.tier.voltage() as u64;
        self.slots.iter().enumerate().filter(|(i, _)| !self.discharged_slots.get(*i).copied().unwrap_or(false)).filter_map(|(_, s)| s.as_ref()).filter(|b| b.tier == self.tier && b.stored_eu >= v).count() as u32
    }

    pub fn output_amps_this_tick(&self) -> u32 {
        self.discharged_slots.iter().filter(|used| **used).count() as u32
    }

    /// EU that can leave the buffer as whole packets.
    pub fn dispatchable_eu(&self) -> u64 {
        let voltage = u64::from(self.tier.voltage());
        self.slots.iter().flatten().filter(|bat| bat.tier == self.tier).map(|bat| bat.stored_eu / voltage * voltage).sum()
    }

    pub fn total_stored_eu(&self) -> u64 {
        self.slots.iter().filter_map(|s| s.as_ref()).map(|b| b.stored_eu).sum()
    }

    pub fn total_capacity_eu(&self, rules: &Rules) -> u64 {
        self.slots.iter().filter_map(|s| s.as_ref()).map(|b| b.capacity_eu(rules)).sum()
    }

    /// Redstone comparator signal (0..=15) based on fill ratio across installed batteries.
    pub fn comparator_signal(&self, rules: &Rules) -> u8 {
        let cap = self.total_capacity_eu(rules);
        let stored = self.total_stored_eu();
        if cap == 0 || stored == 0 {
            return 0;
        }
        (((stored as u128 * 14) / cap as u128) as u8 + 1).min(15)
    }

    /// Estimated ticks remaining at `drain_eu_per_tick`, for the town hall Power tab.
    pub fn time_left_ticks(&self, drain_eu_per_tick: u32) -> Option<u64> {
        if drain_eu_per_tick == 0 {
            return None;
        }
        Some(self.total_stored_eu() / drain_eu_per_tick as u64)
    }

    /// Inserts a matching-tier battery into the first free slot (no self-discharge while inside).
    pub fn insert_battery(&mut self, mut bat: BatteryItem, rules: &Rules) -> InsertResult {
        if bat.tier != self.tier {
            return InsertResult::WrongTier { battery_tier: bat.tier, buffer_tier: self.tier };
        }
        let Some(idx) = self.slots.iter().position(|s| s.is_none()) else {
            return InsertResult::Full;
        };
        bat.stored_eu = bat.stored_eu.min(bat.capacity_eu(rules));
        bat.last_tick = 0;
        self.slots[idx] = Some(bat);
        InsertResult::Inserted { slot: idx }
    }

    /// Removes the last installed battery, stamping `now_tick` for external self-discharge.
    pub fn extract_last_battery(&mut self, now_tick: u64) -> Option<BatteryItem> {
        let idx = self.slots.iter().rposition(|s| s.is_some())?;
        let mut bat = self.slots[idx].take()?;
        bat.last_tick = now_tick;
        Some(bat)
    }

    /// Accepts one charging packet from the grid into the least-charged rechargeable battery.
    pub fn accept_packet(&mut self, voltage: u32, rules: &Rules) -> Result<u32, OvervoltageError> {
        let max_v = self.max_voltage();
        if voltage > max_v {
            return Err(OvervoltageError { received_v: voltage, max_v });
        }
        let target = self
            .slots
            .iter().enumerate()
            .filter(|(i, _)| !self.charged_slots.get(*i).copied().unwrap_or(false))
            .filter_map(|(i, s)| s.as_ref().map(|b| (i, b)))
            .filter(|(_, b)| b.tier == self.tier && b.is_rechargeable() && b.stored_eu < b.capacity_eu(rules))
            .min_by_key(|(_, b)| b.stored_eu).map(|(i, _)| i);
        let Some(idx) = target else {
            return Ok(0);
        };
        let bat = self.slots[idx].as_mut().unwrap();
        let cap = bat.capacity_eu(rules);
        let space = cap.saturating_sub(bat.stored_eu);
        let taken = (voltage as u64).min(space);
        if taken == 0 {
            return Ok(0);
        }
        bat.stored_eu += taken;
        self.charged_slots.resize(self.slots.len(), false);
        self.charged_slots[idx] = true;
        self.last_voltage = self.last_voltage.max(voltage);
        self.last_amps = self.last_amps.saturating_add(1);
        Ok(taken as u32)
    }

    /// Draws one tier-voltage packet from the most-charged battery when emitting to the grid.
    pub fn drain_one_packet(&mut self) -> Option<u32> {
        let v = self.tier.voltage();
        let idx = self
            .slots
            .iter().enumerate()
            .filter(|(i, _)| !self.discharged_slots.get(*i).copied().unwrap_or(false))
            .filter_map(|(i, s)| s.as_ref().map(|b| (i, b)))
            .filter(|(_, b)| b.tier == self.tier && b.stored_eu >= v as u64)
            .max_by_key(|(_, b)| b.stored_eu).map(|(i, _)| i)?;
        let bat = self.slots[idx].as_mut().unwrap();
        bat.stored_eu -= v as u64;
        self.discharged_slots.resize(self.slots.len(), false);
        self.discharged_slots[idx] = true;
        self.last_voltage = self.last_voltage.max(v);
        self.last_amps = self.last_amps.saturating_add(1);
        Some(v)
    }

    /// Removes all batteries on normal break, keeping their stored charge.
    pub fn drop_on_break(&mut self, now_tick: u64) -> Vec<BatteryItem> {
        let mut out = Vec::new();
        for slot in &mut self.slots {
            if let Some(mut bat) = slot.take() {
                bat.last_tick = now_tick;
                out.push(bat);
            }
        }
        out
    }

    /// Removes all batteries on overvoltage explosion, losing all stored charge.
    pub fn scatter_on_overvolt(&mut self) -> Vec<BatteryItem> {
        let mut out = Vec::new();
        for slot in &mut self.slots {
            if let Some(mut bat) = slot.take() {
                bat.stored_eu = 0;
                bat.last_tick = 0;
                out.push(bat);
            }
        }
        out
    }
}

/// Draws up to `amount_eu` from matching-tier batteries in a player or colonist inventory.
pub fn draw_from_batteries(batteries: &mut [BatteryItem], tier: VoltageTier, amount_eu: u64) -> u64 {
    let mut remaining = amount_eu;
    for bat in batteries.iter_mut() {
        if remaining == 0 {
            break;
        }
        if bat.tier != tier {
            continue;
        }
        let taken = remaining.min(bat.stored_eu);
        bat.stored_eu -= taken;
        remaining -= taken;
    }
    amount_eu - remaining
}
