use super::power::{Face, OvervoltageError, VoltageTier};
use serde::{Deserialize, Serialize};

pub const STEAM_TURBINE_LV: &str = "foundry_settlements:steam_turbine_lv";
pub const COMBUSTION_GEN_LV: &str = "foundry_settlements:combustion_generator_lv";
pub const COMBUSTION_GEN_MV: &str = "foundry_settlements:combustion_generator_mv";
pub const SOLAR_PANEL_ULV: &str = "foundry_settlements:solar_panel_ulv";

pub const ELECTRIC_LIGHT: &str = "foundry_settlements:electric_light";
pub const ELECTRIC_FREEZER: &str = "foundry_settlements:electric_freezer";
pub const ELECTRIC_FURNACE: &str = "foundry_settlements:electric_furnace";
pub const ELECTRIC_WORKSHOP: &str = "foundry_settlements:electric_workshop";
pub const HYDROPONIC_BASIN: &str = "foundry_settlements:hydroponic_basin";
pub const SUN_LAMP: &str = "foundry_settlements:sun_lamp";
use super::airship_trader::RADIO_TELEGRAPH;
use super::orbital_trade::TRADE_BEACON;
use super::turrets::{AUTOCANNON, LONGSHOT, SENTRY};

pub const ALL_GENERATOR_IDS: [&str; 4] = [STEAM_TURBINE_LV, COMBUSTION_GEN_LV, COMBUSTION_GEN_MV, SOLAR_PANEL_ULV];
pub const ALL_CONSUMER_IDS: [&str; 11] =
    [ELECTRIC_LIGHT, ELECTRIC_FREEZER, ELECTRIC_FURNACE, ELECTRIC_WORKSHOP, RADIO_TELEGRAPH, HYDROPONIC_BASIN, SUN_LAMP, SENTRY, AUTOCANNON, LONGSHOT, TRADE_BEACON];

/// What a sun lamp's glow takes at night: enough light that the crops around it stay rooted.
pub const SUN_LAMP_NIGHT_EU: u32 = 2;

pub const STEAM_TANK_CAPACITY_MB: u32 = 24_000;
pub const STEAM_EU_PER_OP: u32 = 3;
pub const STEAM_MB_PER_OP_LV: u32 = 7;

pub const COMBUSTION_LV_EFFICIENCY: u32 = 95;
pub const COMBUSTION_MV_EFFICIENCY: u32 = 90;
pub const COMBUSTION_MAX_FUEL_EU: u64 = 1_000_000;
pub const LAVA_EU_PER_MB: u64 = 30;

pub const SOLAR_CLEAR_EU_PER_TICK: u32 = 8;
pub const SOLAR_RAIN_EU_PER_TICK: u32 = 2;

pub const ELECTRIC_LIGHT_LEVEL: u8 = 15;
pub const ELECTRIC_FREEZER_TEMP_C: f32 = -10.0;
pub const ELECTRIC_FURNACE_SMELT_TICKS: u32 = 100;
pub const ELECTRIC_WORKSHOP_RADIUS: i32 = 8;
pub const ELECTRIC_WORKSHOP_SPEED_MULT: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeneratorKind {
    SteamTurbineLv,
    CombustionLv,
    CombustionMv,
    SolarPanelUlv,
}

impl GeneratorKind {
    pub const fn tier(self) -> VoltageTier {
        match self {
            GeneratorKind::SteamTurbineLv | GeneratorKind::CombustionLv => VoltageTier::Lv,
            GeneratorKind::CombustionMv => VoltageTier::Mv,
            GeneratorKind::SolarPanelUlv => VoltageTier::Ulv,
        }
    }

    pub const fn voltage(self) -> u32 {
        self.tier().voltage()
    }

    pub const fn max_amps(self) -> u32 {
        1
    }

    pub const fn efficiency_percent(self) -> u32 {
        match self {
            GeneratorKind::SteamTurbineLv => 85,
            GeneratorKind::CombustionLv => COMBUSTION_LV_EFFICIENCY,
            GeneratorKind::CombustionMv => COMBUSTION_MV_EFFICIENCY,
            GeneratorKind::SolarPanelUlv => 100,
        }
    }

    pub const fn capacity_eu(self) -> u32 {
        self.voltage() * 8
    }

    pub const fn block_id(self) -> &'static str {
        match self {
            GeneratorKind::SteamTurbineLv => STEAM_TURBINE_LV,
            GeneratorKind::CombustionLv => COMBUSTION_GEN_LV,
            GeneratorKind::CombustionMv => COMBUSTION_GEN_MV,
            GeneratorKind::SolarPanelUlv => SOLAR_PANEL_ULV,
        }
    }

    pub fn from_block_id(id: &str) -> Option<Self> {
        Some(match id {
            STEAM_TURBINE_LV => GeneratorKind::SteamTurbineLv,
            COMBUSTION_GEN_LV => GeneratorKind::CombustionLv,
            COMBUSTION_GEN_MV => GeneratorKind::CombustionMv,
            SOLAR_PANEL_ULV => GeneratorKind::SolarPanelUlv,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneratorState {
    pub kind: GeneratorKind,
    pub out_face: Face,
    pub stored_eu: u32,
    pub fuel_eu: u64,
    pub steam_mb: u32,
    pub steam_rem: u32,
    #[serde(skip)]
    pub last_eu_out: u32,
    #[serde(skip)]
    pub last_supply_eu: u32,
    #[serde(skip)]
    pub last_voltage: u32,
    #[serde(skip)]
    pub last_amps: u32,
    #[serde(skip)]
    pub active: bool,
}

impl Default for GeneratorState {
    fn default() -> Self {
        Self::new(GeneratorKind::SteamTurbineLv, Face::North)
    }
}

impl GeneratorState {
    pub const fn new(kind: GeneratorKind, out_face: Face) -> Self {
        Self { kind, out_face, stored_eu: 0, fuel_eu: 0, steam_mb: 0, steam_rem: 0, last_eu_out: 0, last_supply_eu: 0, last_voltage: 0, last_amps: 0, active: false }
    }

    pub fn from_block(id: &str, facing: Option<&str>) -> Option<Self> {
        let kind = GeneratorKind::from_block_id(id)?;
        let out_face = match kind {
            GeneratorKind::SolarPanelUlv => Face::Down,
            _ => facing.map(Face::from_name).unwrap_or(Face::North),
        };
        Some(Self::new(kind, out_face))
    }

    pub const fn capacity_eu(&self) -> u32 {
        self.kind.capacity_eu()
    }

    pub const fn max_voltage(&self) -> u32 {
        self.kind.voltage()
    }

    pub fn emits_on_face(&self, face: Face) -> bool {
        match self.kind {
            GeneratorKind::SolarPanelUlv => face != Face::Up,
            _ => face == self.out_face,
        }
    }

    pub fn reset_tick_telemetry(&mut self) {
        self.last_eu_out = 0;
        self.last_supply_eu = 0;
        self.last_voltage = 0;
        self.last_amps = 0;
    }

    pub fn supply_capacity(&self, sky_lit: bool, raining: bool) -> u32 {
        match self.kind {
            GeneratorKind::SteamTurbineLv => {
                let max_eu = self.kind.voltage();
                let ops_needed = max_eu.div_ceil(STEAM_EU_PER_OP);
                let ops_avail = self.steam_mb.saturating_add(self.steam_rem) / STEAM_MB_PER_OP_LV;
                (ops_needed.min(ops_avail) * STEAM_EU_PER_OP).min(max_eu)
            }
            GeneratorKind::CombustionLv | GeneratorKind::CombustionMv => self.fuel_eu.min(self.kind.voltage() as u64) as u32,
            GeneratorKind::SolarPanelUlv => {
                if !sky_lit {
                    0
                } else if raining {
                    SOLAR_RAIN_EU_PER_TICK
                } else {
                    SOLAR_CLEAR_EU_PER_TICK
                }
            }
        }
    }

    pub fn want_steam_mb(&self) -> u32 {
        if self.kind != GeneratorKind::SteamTurbineLv {
            return 0;
        }
        STEAM_TANK_CAPACITY_MB.saturating_sub(self.steam_mb)
    }

    pub fn add_steam(&mut self, mb: u32) -> u32 {
        let take = mb.min(self.want_steam_mb());
        self.steam_mb += take;
        take
    }

    pub fn want_lava_mb(&self) -> u32 {
        if !matches!(self.kind, GeneratorKind::CombustionLv | GeneratorKind::CombustionMv) {
            return 0;
        }
        let room_eu = COMBUSTION_MAX_FUEL_EU.saturating_sub(self.fuel_eu);
        (room_eu / LAVA_EU_PER_MB).min(1000) as u32
    }

    pub fn add_lava_mb(&mut self, mb: u32) -> u32 {
        let take = mb.min(self.want_lava_mb());
        self.fuel_eu = self.fuel_eu.saturating_add(take as u64 * LAVA_EU_PER_MB);
        take
    }

    pub fn add_fuel_item(&mut self, item_id: &str) -> Option<(u64, Option<&'static str>)> {
        if !matches!(self.kind, GeneratorKind::CombustionLv | GeneratorKind::CombustionMv) {
            return None;
        }
        let (raw_eu, return_item) = solid_fuel_eu(item_id)?;
        if self.fuel_eu.saturating_add(raw_eu) > COMBUSTION_MAX_FUEL_EU && self.fuel_eu > 0 {
            return None;
        }
        let eff_eu = (raw_eu * self.kind.efficiency_percent() as u64) / 100;
        self.fuel_eu = self.fuel_eu.saturating_add(eff_eu).min(COMBUSTION_MAX_FUEL_EU);
        Some((eff_eu, return_item))
    }

    pub fn produce_tick(&mut self, sky_lit: bool, raining: bool) -> u32 {
        self.last_supply_eu = self.supply_capacity(sky_lit, raining);
        let cap = self.capacity_eu();
        let room = cap.saturating_sub(self.stored_eu);
        if room == 0 {
            self.active = false;
            return 0;
        }
        let produced = match self.kind {
            GeneratorKind::SteamTurbineLv => {
                let max_eu = self.kind.voltage().min(room);
                let ops_needed = max_eu.div_ceil(STEAM_EU_PER_OP);
                let avail_mb = self.steam_mb.saturating_add(self.steam_rem);
                let ops_avail = avail_mb / STEAM_MB_PER_OP_LV;
                let ops = ops_needed.min(ops_avail);
                if ops == 0 {
                    0
                } else {
                    let mb_used = ops * STEAM_MB_PER_OP_LV;
                    let from_rem = mb_used.min(self.steam_rem);
                    self.steam_rem -= from_rem;
                    self.steam_mb -= mb_used - from_rem;
                    let eu = (ops * STEAM_EU_PER_OP).min(room);
                    self.stored_eu += eu;
                    eu
                }
            }
            GeneratorKind::CombustionLv | GeneratorKind::CombustionMv => {
                let max_eu = self.kind.voltage().min(room) as u64;
                let take = self.fuel_eu.min(max_eu) as u32;
                self.fuel_eu -= take as u64;
                self.stored_eu += take;
                take
            }
            GeneratorKind::SolarPanelUlv => {
                if !sky_lit {
                    0
                } else {
                    let rate = if raining { SOLAR_RAIN_EU_PER_TICK } else { SOLAR_CLEAR_EU_PER_TICK };
                    let add = rate.min(room);
                    self.stored_eu += add;
                    add
                }
            }
        };
        self.active = produced > 0;
        produced
    }
}

pub fn solid_fuel_eu(item_id: &str) -> Option<(u64, Option<&'static str>)> {
    match item_id {
        "minecraft:coal" | "minecraft:charcoal" => Some((16_000, None)),
        "minecraft:coal_block" => Some((160_000, None)),
        "minecraft:blaze_rod" => Some((24_000, None)),
        "minecraft:lava_bucket" => Some((30_000, Some("minecraft:bucket"))),
        "minecraft:dried_kelp_block" => Some((40_000, None)),
        "minecraft:stick" => Some((1_000, None)),
        id if id.ends_with("_planks") || id.ends_with("_log") || id.ends_with("_wood") || id.ends_with("_stem") => Some((3_000, None)),
        _ => None,
    }
}

pub fn is_steam_fluid(fluid_id: &str) -> bool {
    fluid_id == "gregtech:steam" || fluid_id.ends_with(":steam")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConsumerKind {
    ElectricLight,
    ElectricFreezer,
    ElectricFurnace,
    ElectricWorkshop,
    RadioTelegraph,
    HydroponicBasin,
    SunLamp,
    SentryTurret,
    HeavyAutocannon,
    LongshotTurret,
    TradeBeacon,
}

impl ConsumerKind {
    pub const fn max_tier(self) -> VoltageTier {
        match self {
            ConsumerKind::HeavyAutocannon => VoltageTier::Mv,
            ConsumerKind::LongshotTurret => VoltageTier::Hv,
            _ => VoltageTier::Lv,
        }
    }

    pub const fn max_voltage(self) -> u32 {
        self.max_tier().voltage()
    }

    pub const fn max_amps(self) -> u32 {
        1
    }

    pub const fn draw_eu_per_tick(self) -> u32 {
        match self {
            ConsumerKind::ElectricLight => 2,
            ConsumerKind::ElectricFreezer => 8,
            ConsumerKind::ElectricWorkshop => 12,
            ConsumerKind::RadioTelegraph | ConsumerKind::HydroponicBasin | ConsumerKind::TradeBeacon => 4,
            ConsumerKind::SunLamp => 24,
            ConsumerKind::ElectricFurnace => 16,
            ConsumerKind::SentryTurret => 8,
            ConsumerKind::HeavyAutocannon => 32,
            ConsumerKind::LongshotTurret => 128,
        }
    }

    /// Whether its block has a `lit` state that follows its power.
    pub const fn is_lamp(self) -> bool {
        matches!(self, ConsumerKind::ElectricLight | ConsumerKind::SunLamp)
    }

    pub const HIGHEST_PRIORITY: u8 = 4;

    /// 1 to [`Self::HIGHEST_PRIORITY`]: the lowest is shed first.
    pub const fn keep_priority(self) -> u8 {
        match self {
            ConsumerKind::ElectricLight => 1,
            ConsumerKind::ElectricWorkshop | ConsumerKind::SunLamp => 2,
            ConsumerKind::RadioTelegraph | ConsumerKind::TradeBeacon => 3,
            ConsumerKind::ElectricFurnace => 3,
            ConsumerKind::ElectricFreezer | ConsumerKind::HydroponicBasin => 4,
            ConsumerKind::SentryTurret | ConsumerKind::HeavyAutocannon | ConsumerKind::LongshotTurret => 4,
        }
    }

    pub const fn capacity_eu(self) -> u32 {
        match self {
            ConsumerKind::ElectricLight | ConsumerKind::HydroponicBasin => 128,
            ConsumerKind::ElectricFreezer => 640,
            ConsumerKind::ElectricWorkshop | ConsumerKind::SunLamp => 1024,
            ConsumerKind::RadioTelegraph | ConsumerKind::TradeBeacon => 256,
            ConsumerKind::SentryTurret => 512,
            ConsumerKind::HeavyAutocannon => 2048,
            ConsumerKind::LongshotTurret => 8192,
            ConsumerKind::ElectricFurnace => 1024,
        }
    }

    pub const fn block_id(self) -> &'static str {
        match self {
            ConsumerKind::ElectricLight => ELECTRIC_LIGHT,
            ConsumerKind::ElectricFreezer => ELECTRIC_FREEZER,
            ConsumerKind::ElectricFurnace => ELECTRIC_FURNACE,
            ConsumerKind::ElectricWorkshop => ELECTRIC_WORKSHOP,
            ConsumerKind::RadioTelegraph => RADIO_TELEGRAPH,
            ConsumerKind::HydroponicBasin => HYDROPONIC_BASIN,
            ConsumerKind::SunLamp => SUN_LAMP,
            ConsumerKind::SentryTurret => SENTRY,
            ConsumerKind::HeavyAutocannon => AUTOCANNON,
            ConsumerKind::LongshotTurret => LONGSHOT,
            ConsumerKind::TradeBeacon => TRADE_BEACON,
        }
    }

    pub fn from_block_id(id: &str) -> Option<Self> {
        Some(match id {
            ELECTRIC_LIGHT => ConsumerKind::ElectricLight,
            ELECTRIC_FREEZER => ConsumerKind::ElectricFreezer,
            ELECTRIC_FURNACE => ConsumerKind::ElectricFurnace,
            ELECTRIC_WORKSHOP => ConsumerKind::ElectricWorkshop,
            RADIO_TELEGRAPH => ConsumerKind::RadioTelegraph,
            HYDROPONIC_BASIN => ConsumerKind::HydroponicBasin,
            SUN_LAMP => ConsumerKind::SunLamp,
            SENTRY => ConsumerKind::SentryTurret,
            AUTOCANNON => ConsumerKind::HeavyAutocannon,
            LONGSHOT => ConsumerKind::LongshotTurret,
            TRADE_BEACON => ConsumerKind::TradeBeacon,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConsumerState {
    pub kind: ConsumerKind,
    pub stored_eu: u32,
    pub powered: bool,
    pub smelt_ticks: u32,
    /// How long a basin has been without power; it counts only while its machines run on, so no pause can wilt a crop.
    pub dry_ticks: u32,
    /// A sun lamp at night: it only glows.
    #[serde(skip)]
    pub asleep: bool,
    #[serde(skip)]
    pub last_voltage: u32,
    #[serde(skip)]
    pub last_amps: u32,
    #[serde(skip)]
    pub working: bool,
    #[serde(skip)]
    pub shed: bool,
}

impl Default for ConsumerState {
    fn default() -> Self {
        Self::new(ConsumerKind::ElectricLight)
    }
}

impl ConsumerState {
    pub const fn new(kind: ConsumerKind) -> Self {
        Self { kind, stored_eu: 0, powered: false, smelt_ticks: 0, dry_ticks: 0, asleep: false, last_voltage: 0, last_amps: 0, working: false, shed: false }
    }

    pub fn from_block(id: &str) -> Option<Self> {
        Some(Self::new(ConsumerKind::from_block_id(id)?))
    }

    pub const fn max_voltage(&self) -> u32 {
        self.kind.max_voltage()
    }

    pub const fn max_amps(&self) -> u32 {
        self.kind.max_amps()
    }

    pub const fn capacity_eu(&self) -> u32 {
        self.kind.capacity_eu()
    }

    pub fn reset_tick_telemetry(&mut self) {
        self.last_voltage = 0;
        self.last_amps = 0;
    }

    pub fn accept_packet(&mut self, voltage: u32) -> Result<u32, OvervoltageError> {
        let max_v = self.max_voltage();
        if voltage > max_v {
            return Err(OvervoltageError { received_v: voltage, max_v });
        }
        let space = self.capacity_eu().saturating_sub(self.stored_eu);
        if space < voltage {
            return Ok(0);
        }
        self.stored_eu += voltage;
        self.last_voltage = self.last_voltage.max(voltage);
        self.last_amps = self.last_amps.saturating_add(1);
        Ok(voltage)
    }

    pub const fn draw_eu(&self) -> u32 {
        if self.asleep { SUN_LAMP_NIGHT_EU } else { self.kind.draw_eu_per_tick() }
    }

    /// Counts a basin's time without power; with power it recovers faster than it dried.
    pub fn track_dryness(&mut self) {
        if self.kind == ConsumerKind::HydroponicBasin {
            self.dry_ticks = if self.powered { self.dry_ticks.saturating_sub(4) } else { self.dry_ticks.saturating_add(1) };
        }
    }

    pub fn tick_consume(&mut self, active_load: bool) -> bool {
        let draw = self.draw_eu();
        if !active_load {
            self.powered = self.stored_eu >= draw;
            self.working = false;
            return self.powered;
        }
        if self.stored_eu >= draw {
            self.stored_eu -= draw;
            self.powered = true;
            self.working = true;
        } else {
            self.powered = false;
            self.working = false;
        }
        self.powered
    }

    /// `time_percent` of the base smelting time is needed (200: twice as long).
    pub fn advance_smelt(&mut self, has_input: bool, time_percent: u32) -> bool {
        if self.kind != ConsumerKind::ElectricFurnace || !has_input {
            self.smelt_ticks = 0;
            self.tick_consume(false);
            return false;
        }
        if self.shed || !self.tick_consume(true) {
            return false;
        }
        self.smelt_ticks += 1;
        if self.smelt_ticks >= ELECTRIC_FURNACE_SMELT_TICKS * time_percent / 100 {
            self.smelt_ticks = 0;
            return true;
        }
        false
    }
}

pub fn smelt_recipe(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:raw_iron" | "minecraft:iron_ore" | "minecraft:deepslate_iron_ore" => Some("minecraft:iron_ingot"),
        "minecraft:raw_gold" | "minecraft:gold_ore" | "minecraft:deepslate_gold_ore" => Some("minecraft:gold_ingot"),
        "minecraft:raw_copper" | "minecraft:copper_ore" | "minecraft:deepslate_copper_ore" => Some("minecraft:copper_ingot"),
        "minecraft:cobblestone" => Some("minecraft:stone"),
        "minecraft:sand" => Some("minecraft:glass"),
        "minecraft:clay_ball" => Some("minecraft:brick"),
        "minecraft:netherrack" => Some("minecraft:nether_brick"),
        "minecraft:beef" => Some("minecraft:cooked_beef"),
        "minecraft:porkchop" => Some("minecraft:cooked_porkchop"),
        "minecraft:chicken" => Some("minecraft:cooked_chicken"),
        "minecraft:mutton" => Some("minecraft:cooked_mutton"),
        "minecraft:cod" => Some("minecraft:cooked_cod"),
        "minecraft:salmon" => Some("minecraft:cooked_salmon"),
        "minecraft:potato" => Some("minecraft:baked_potato"),
        _ => None,
    }
}
