//! LIGHT1: dynamic and carried lights (issue #153).
//!
//! Tracks what light each colonist carries (torches/lanterns at night or in dark places, held light
//! items, and burning state), combines those with raider torch carriers and active building fires,
//! and exposes:
//! - Gameplay carried light (`effective_light_level`, `effective_light_at`, `room_light_quality`,
//!   `work_speed_factor`) read by room light quality, work speed, the darkness mood thought, and
//!   surgery success. Always computed in simulation regardless of client graphics options.
//! - Ranked visual light sources (`DynamicLight`, `rank_visual_lights`) synced on change to the
//!   client for Sunrise's `Hooks::visuals` (`ColoredLight`), alongside offhand/fire sync for
//!   Sunrise Extras' built-in dynamic lights.

use super::camp::{Camp, Colonist, TaskKind, block_of};
use super::events::FestivalKind;
use super::power::{PowerGrid, PowerNode};
use super::raids::Culture;
use super::rooms::{Role, Room};
use super::temperature::Source;
use super::{Line, Pos, Slot, Vec3, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Light level below which a space counts as dark (triggers darkness mood thought and work penalty).
pub const DARKNESS_THRESHOLD: u8 = 4;
/// Light level below which a space counts as dim (mild work speed penalty); at or above is well-lit.
pub const DIM_THRESHOLD: u8 = 7;
/// Work speed multiplier in dark spaces (light < [`DARKNESS_THRESHOLD`]).
pub const DARK_WORK_FACTOR: f32 = 0.80;
/// Work speed multiplier in dim spaces ([`DARKNESS_THRESHOLD`] <= light < [`DIM_THRESHOLD`]).
pub const DIM_WORK_FACTOR: f32 = 0.90;
/// How long the darkness mood thought lasts between social passes (two 200-tick passes).
pub const DARKNESS_SPAN: u64 = 400;

/// Tend quality lost when the patient lies in a dim or a dark spot.
pub const DIM_TEND_PENALTY: f32 = 0.05;
pub const DARK_TEND_PENALTY: f32 = 0.15;

/// Sunrise's `dynamic_light::MAX` shader cap.
pub const DYNAMIC_LIGHT_CAP: usize = 16;
/// Sunrise's `native_frame_visuals` `lights.truncate(8)` cap for `ColoredLight`.
pub const VISUAL_LIGHT_CAP: usize = 8;
/// Sunrise's `native_frame_visuals` distance filter (32 blocks from the player).
pub const VISUAL_MAX_DIST: f64 = 32.0;

/// Standard light levels (0..=15) matching Sunrise's `Luminance` table.
pub const LANTERN_LEVEL: u8 = 15;
pub const TORCH_LEVEL: u8 = 14;
pub const SOUL_LEVEL: u8 = 10;
pub const REDSTONE_TORCH_LEVEL: u8 = 7;
pub const BURNING_LEVEL: u8 = 15;

pub const TORCH_ITEM: &str = "minecraft:torch";
pub const LANTERN_ITEM: &str = "minecraft:lantern";

/// LIGHT2 block and item identifiers.
pub const COLORED_LAMP_BLOCK: &str = "foundry_settlements:colored_lamp";
pub const RAID_ALARM_BLOCK: &str = "foundry_settlements:raid_alarm_light";
pub const LIGHTING_TOOL_ITEM: &str = "foundry_settlements:lighting_tool";
pub const ELECTRIC_LANTERN_ITEM: &str = "foundry_settlements:electric_lantern";

pub const LAMP_LEVEL: u8 = 15;
pub const ALARM_LEVEL: u8 = 12;
pub const MEDICAL_BAY_LEVEL: u8 = 12;
pub const CAMPFIRE_LEVEL: u8 = 14;
pub const FESTIVAL_LEVEL: u8 = 13;

/// Runtime settings mirrored from [`super::rules::Rules`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub dynamic: bool,
    pub colored: bool,
    pub alarm: bool,
    pub flicker: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dynamic: true, colored: true, alarm: true, flicker: true }
    }
}

impl Settings {
    pub fn of(r: &super::rules::Rules) -> Self {
        Self {
            dynamic: r.lights_dynamic,
            colored: r.lights_colored,
            alarm: r.lights_alarm,
            flicker: r.lights_flicker,
        }
    }
}

/// 16 dye colours supported by `foundry_settlements:colored_lamp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LampColor {
    #[default]
    White,
    Orange,
    Magenta,
    LightBlue,
    Yellow,
    Lime,
    Pink,
    Gray,
    LightGray,
    Cyan,
    Purple,
    Blue,
    Brown,
    Green,
    Red,
    Black,
}

impl LampColor {
    pub const ALL: [LampColor; 16] = [
        Self::White,
        Self::Orange,
        Self::Magenta,
        Self::LightBlue,
        Self::Yellow,
        Self::Lime,
        Self::Pink,
        Self::Gray,
        Self::LightGray,
        Self::Cyan,
        Self::Purple,
        Self::Blue,
        Self::Brown,
        Self::Green,
        Self::Red,
        Self::Black,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Orange => "orange",
            Self::Magenta => "magenta",
            Self::LightBlue => "light_blue",
            Self::Yellow => "yellow",
            Self::Lime => "lime",
            Self::Pink => "pink",
            Self::Gray => "gray",
            Self::LightGray => "light_gray",
            Self::Cyan => "cyan",
            Self::Purple => "purple",
            Self::Blue => "blue",
            Self::Brown => "brown",
            Self::Green => "green",
            Self::Red => "red",
            Self::Black => "black",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "white" => Some(Self::White),
            "orange" => Some(Self::Orange),
            "magenta" => Some(Self::Magenta),
            "light_blue" => Some(Self::LightBlue),
            "yellow" => Some(Self::Yellow),
            "lime" => Some(Self::Lime),
            "pink" => Some(Self::Pink),
            "gray" => Some(Self::Gray),
            "light_gray" => Some(Self::LightGray),
            "cyan" => Some(Self::Cyan),
            "purple" => Some(Self::Purple),
            "blue" => Some(Self::Blue),
            "brown" => Some(Self::Brown),
            "green" => Some(Self::Green),
            "red" => Some(Self::Red),
            "black" => Some(Self::Black),
            _ => None,
        }
    }

    pub fn from_dye_item(item: &str) -> Option<Self> {
        let bare = item.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
        Self::from_str(bare)
    }

    pub const fn next(self) -> Self {
        match self {
            Self::White => Self::Orange,
            Self::Orange => Self::Magenta,
            Self::Magenta => Self::LightBlue,
            Self::LightBlue => Self::Yellow,
            Self::Yellow => Self::Lime,
            Self::Lime => Self::Pink,
            Self::Pink => Self::Gray,
            Self::Gray => Self::LightGray,
            Self::LightGray => Self::Cyan,
            Self::Cyan => Self::Purple,
            Self::Purple => Self::Blue,
            Self::Blue => Self::Brown,
            Self::Brown => Self::Green,
            Self::Green => Self::Red,
            Self::Red => Self::Black,
            Self::Black => Self::White,
        }
    }

    /// Visual RGB tint (`0xRRGGBB`) emitted by a coloured lamp of this colour.
    pub const fn rgb(self) -> u32 {
        match self {
            Self::White => 0xFFF8E7,
            Self::Orange => 0xFF8C24,
            Self::Magenta => 0xD946EF,
            Self::LightBlue => 0x5CC8FF,
            Self::Yellow => 0xFFE84A,
            Self::Lime => 0x7CFF4A,
            Self::Pink => 0xFF85C0,
            Self::Gray => 0x8A94A6,
            Self::LightGray => 0xC8D0DC,
            Self::Cyan => 0x22D3EE,
            Self::Purple => 0xA855F7,
            Self::Blue => 0x3B82F6,
            Self::Brown => 0xB46B3A,
            Self::Green => 0x34D358,
            Self::Red => 0xFF3333,
            Self::Black => 0x4A4E69,
        }
    }

    pub const fn lang_key(self) -> &'static str {
        match self {
            Self::White => "color.foundry_settlements.white",
            Self::Orange => "color.foundry_settlements.orange",
            Self::Magenta => "color.foundry_settlements.magenta",
            Self::LightBlue => "color.foundry_settlements.light_blue",
            Self::Yellow => "color.foundry_settlements.yellow",
            Self::Lime => "color.foundry_settlements.lime",
            Self::Pink => "color.foundry_settlements.pink",
            Self::Gray => "color.foundry_settlements.gray",
            Self::LightGray => "color.foundry_settlements.light_gray",
            Self::Cyan => "color.foundry_settlements.cyan",
            Self::Purple => "color.foundry_settlements.purple",
            Self::Blue => "color.foundry_settlements.blue",
            Self::Brown => "color.foundry_settlements.brown",
            Self::Green => "color.foundry_settlements.green",
            Self::Red => "color.foundry_settlements.red",
            Self::Black => "color.foundry_settlements.black",
        }
    }
}

/// Kind of dynamic or coloured light source (LIGHT1 + LIGHT2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LightSourceKind {
    RaidAlarm,
    BurningEntity,
    BurningBuilding,
    RaiderTorch,
    CarriedLantern,
    CarriedTorch,
    CarriedSoul,
    CarriedItem,
    ColoredLamp,
    MedicalBay,
    SoulFire,
    Campfire,
    Festival,
    ElectricLantern,
}

impl LightSourceKind {
    /// Importance rank: lower numbers win under the engine cap (alarms first, then fire/carried, then decorative).
    pub const fn priority(self) -> u8 {
        match self {
            Self::RaidAlarm => 0,
            Self::BurningEntity => 1,
            Self::BurningBuilding => 2,
            Self::RaiderTorch => 3,
            Self::CarriedLantern => 4,
            Self::CarriedTorch => 5,
            Self::CarriedSoul => 6,
            Self::CarriedItem => 7,
            Self::ColoredLamp => 8,
            Self::MedicalBay => 9,
            Self::SoulFire => 10,
            Self::Campfire => 11,
            Self::Festival => 12,
            Self::ElectricLantern => 4,
        }
    }

    /// Default RGB tint (`0xRRGGBB`) for visual lights.
    pub const fn rgb(self) -> u32 {
        match self {
            Self::RaidAlarm => 0xFF1A1A,
            Self::BurningEntity => 0xFF6B1A,
            Self::BurningBuilding => 0xFF7B24,
            Self::RaiderTorch => 0xFF9433,
            Self::CarriedLantern => 0xFFD27D,
            Self::CarriedTorch => 0xFFA84C,
            Self::CarriedSoul => 0x4CD4FF,
            Self::CarriedItem => 0xFFE6A3,
            Self::ColoredLamp => LampColor::White.rgb(),
            Self::MedicalBay => 0xD6F0FF,
            Self::SoulFire => 0x38C6FF,
            Self::Campfire => 0xFF8C2B,
            Self::Festival => 0xFF55AA,
            Self::ElectricLantern => 0xFFE8B5,
        }
    }

    pub const fn flickers(self) -> bool {
        matches!(
            self,
            Self::BurningEntity
                | Self::BurningBuilding
                | Self::RaiderTorch
                | Self::CarriedTorch
                | Self::Campfire
        )
    }
}

/// What light a colonist is currently carrying (or emitting while burning).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarriedLight {
    pub kind: LightSourceKind,
    pub level: u8,
    /// Vanilla item id synced to the mob's offhand when empty, for Sunrise Extras dynamic lights.
    pub offhand_item: Option<&'static str>,
}

/// A world-space dynamic light source synced to the client for visual rendering.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DynamicLight {
    pub pos: [f64; 3],
    pub kind: LightSourceKind,
    pub level: u8,
    pub rgb: u32,
    pub radius: f32,
    pub intensity: f32,
    pub priority: u8,
}

impl DynamicLight {
    /// Builds a validated visual light from world position, kind, and light level (1..=15).
    pub fn new(pos: [f64; 3], kind: LightSourceKind, level: u8) -> Self {
        Self::colored(pos, kind, level, kind.rgb())
    }

    /// Builds a validated visual light with an explicit RGB tint (`0xRRGGBB`).
    pub fn colored(pos: [f64; 3], kind: LightSourceKind, level: u8, rgb: u32) -> Self {
        let clamped = level.clamp(1, 15);
        Self {
            pos,
            kind,
            level: clamped,
            rgb: rgb & 0x00FF_FFFF,
            radius: (f32::from(clamped)).clamp(0.25, 16.0),
            intensity: ((f32::from(clamped) / 15.0) * 0.85).clamp(0.0, 1.0),
            priority: kind.priority(),
        }
    }

    /// Quantized key for change detection (0.25-block grid) so stationary lights do not resend packets.
    pub fn quantized_key(&self) -> ([i32; 3], LightSourceKind, u8, u32) {
        let q = [
            (self.pos[0] * 4.0).round() as i32,
            (self.pos[1] * 4.0).round() as i32,
            (self.pos[2] * 4.0).round() as i32,
        ];
        (q, self.kind, self.level, self.rgb)
    }
}

/// Light level (0..=15) emitted by an item id when held or carried.
pub fn item_light_level(item: &str) -> u8 {
    match item {
        "minecraft:lantern"
        | "minecraft:glowstone"
        | "minecraft:shroomlight"
        | "minecraft:sea_lantern"
        | "minecraft:jack_o_lantern"
        | "minecraft:lava_bucket"
        | "minecraft:ochre_froglight"
        | "minecraft:verdant_froglight"
        | "minecraft:pearlescent_froglight"
        | "minecraft:beacon" => LANTERN_LEVEL,
        "minecraft:torch" | "minecraft:campfire" => TORCH_LEVEL,
        "minecraft:soul_lantern" | "minecraft:soul_torch" | "minecraft:soul_campfire" => SOUL_LEVEL,
        "minecraft:redstone_torch" => REDSTONE_TORCH_LEVEL,
        "minecraft:blaze_rod" | "minecraft:magma_block" => 6,
        _ => 0,
    }
}

/// Maps a glowing item id to its [`CarriedLight`] descriptor, if it emits light.
pub fn carried_light_from_item(item: &str) -> Option<CarriedLight> {
    let level = item_light_level(item);
    if level == 0 {
        return None;
    }
    let (kind, offhand_item) = match item {
        "minecraft:lantern" => (LightSourceKind::CarriedLantern, Some(LANTERN_ITEM)),
        "minecraft:torch" => (LightSourceKind::CarriedTorch, Some(TORCH_ITEM)),
        "minecraft:soul_lantern" => (LightSourceKind::CarriedSoul, Some("minecraft:soul_lantern")),
        "minecraft:soul_torch" => (LightSourceKind::CarriedSoul, Some("minecraft:soul_torch")),
        _ => (LightSourceKind::CarriedItem, None),
    };
    Some(CarriedLight { kind, level, offhand_item })
}

/// Determines the carried light for a colonist from its state, job, time of day, ambient light,
/// and held/carried items.
#[allow(clippy::too_many_arguments)]
pub fn carried_light_for_colonist(
    burning: bool,
    asleep: bool,
    downed: bool,
    prisoner: bool,
    night: bool,
    ambient_light: Option<u8>,
    job: Option<Work>,
    is_guard: bool,
    held_item: Option<&str>,
    cargo_light_item: Option<&str>,
    enabled: bool,
) -> Option<CarriedLight> {
    if burning {
        return Some(CarriedLight {
            kind: LightSourceKind::BurningEntity,
            level: BURNING_LEVEL,
            offhand_item: None,
        });
    }
    if !enabled || asleep || downed || prisoner {
        return None;
    }
    if let Some(cl) = held_item.and_then(carried_light_from_item) {
        return Some(cl);
    }
    if let Some(cl) = cargo_light_item.and_then(carried_light_from_item) {
        return Some(cl);
    }
    let in_dark = ambient_light.is_some_and(|l| l < DARKNESS_THRESHOLD);
    if !night && !in_dark {
        return None;
    }
    match job {
        Some(Work::Doctor) => Some(CarriedLight {
            kind: LightSourceKind::CarriedLantern,
            level: LANTERN_LEVEL,
            offhand_item: Some(LANTERN_ITEM),
        }),
        Some(_) => Some(CarriedLight {
            kind: LightSourceKind::CarriedTorch,
            level: TORCH_LEVEL,
            offhand_item: Some(TORCH_ITEM),
        }),
        None if is_guard => Some(CarriedLight {
            kind: LightSourceKind::CarriedTorch,
            level: TORCH_LEVEL,
            offhand_item: Some(TORCH_ITEM),
        }),
        None => None,
    }
}

/// Active work type of a colonist's current task, if any.
pub fn active_work(c: &Colonist) -> Option<Work> {
    match c.task.as_ref().map(|t| &t.kind) {
        Some(TaskKind::Job(k)) => Some(k.work()),
        Some(TaskKind::Post) => Some(Work::Guard),
        _ => None,
    }
}

/// Computes the carried light for colonist `c` in `camp` and world `w`.
pub fn colonist_carried_light(camp: &Camp, c: &Colonist, w: &dyn World) -> Option<CarriedLight> {
    let burning = c.burning.is_some();
    let downed = camp.rt.downed.contains(&c.id);
    let prisoner = c.prisoner.is_some();
    let night = w.is_night();
    let ambient = w.colonist_pos(c.id).and_then(|p| w.light_level(block_of(p)));
    let gear = w.equipment(c.id);
    // The off hand's light is the one this pass put there (hand_use.rs): counted, it kept the torch lit all day.
    let held_item = gear
        .get(&Slot::MainHand)
        .filter(|id| item_light_level(id) > 0)
        .map(String::as_str);
    let cargo = w.cargo(c.id);
    let cargo_light = cargo
        .keys()
        .filter(|id| item_light_level(id) > 0)
        .max_by_key(|id| item_light_level(id))
        .map(String::as_str);
    let mut light = carried_light_for_colonist(
        burning,
        c.asleep,
        downed,
        prisoner,
        night,
        ambient,
        active_work(c),
        c.guards(),
        held_item,
        cargo_light,
        camp.rt.lights.dynamic,
    )?;
    // Without a second working hand the light still shines, but there is nothing to show it in.
    if super::hand_use::working_hands(&c.body, super::hand_use::threshold(&camp.rt.rules)).off_hand().is_none() {
        light.offhand_item = None;
    }
    Some(light)
}

/// Distance-attenuated light contribution from a single source at `src` with level `level`
/// measured at block center `at`, matching Sunrise's `level - distance` linear falloff.
pub fn source_level_at(at: Pos, src: Vec3, level: u8) -> f32 {
    if level == 0 {
        return 0.0;
    }
    let dx = (f64::from(at[0]) + 0.5) - src[0];
    let dy = (f64::from(at[1]) + 0.5) - src[1];
    let dz = (f64::from(at[2]) + 0.5) - src[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt() as f32;
    (f32::from(level.min(15)) - dist).max(0.0)
}

/// Effective gameplay light level (0..=15) at block `at`, combining world `ambient` light with
/// carried and burning light sources.
pub fn effective_light_level(ambient: u8, at: Pos, sources: &[(Vec3, u8)]) -> u8 {
    let mut best = f32::from(ambient.min(15));
    for &(src, level) in sources {
        best = best.max(source_level_at(at, src, level));
    }
    best.clamp(0.0, 15.0).round() as u8
}

/// Effective normalized gameplay light (0.0..=1.0) at block `at`.
pub fn effective_light_fraction(ambient: f32, at: Pos, sources: &[(Vec3, u8)]) -> f32 {
    let mut best = ambient.clamp(0.0, 1.0) * 15.0;
    for &(src, level) in sources {
        best = best.max(source_level_at(at, src, level));
    }
    (best / 15.0).clamp(0.0, 1.0)
}

impl Camp {
    /// One line per colonist for `/foundry debug light`: what it carries and the gameplay light where it stands.
    pub fn light_report(&self, w: &dyn World) -> Vec<Line> {
        self.colonists
            .iter()
            .map(|c| {
                let here = w
                    .colonist_pos(c.id)
                    .and_then(|p| self.effective_light_level(w, block_of(p)))
                    .map_or_else(|| "?".to_owned(), |l| l.to_string());
                let carried = c.carried_light_kind.map_or_else(|| "-".to_owned(), |k| format!("{k:?}"));
                line!(
                    "message.foundry_settlements.light_report",
                    "%s: carries %s (%s), light here %s",
                    c.name.clone(),
                    carried,
                    c.carried_light,
                    here
                )
            })
            .collect()
    }

    /// The light where colonist `p` is tended, as a term of the tend quality (0 where unknown).
    pub(crate) fn tend_light(&self, w: &dyn World, p: usize) -> f32 {
        let at = w.colonist_pos(self.colonists[p].id).map(block_of);
        match at.and_then(|at| self.effective_light_level(w, at)) {
            Some(level) if level < DARKNESS_THRESHOLD => -DARK_TEND_PENALTY,
            Some(level) if level < DIM_THRESHOLD => -DIM_TEND_PENALTY,
            _ => 0.0,
        }
    }
}

/// Work speed multiplier from effective light level (0..=15).
pub fn work_speed_factor(light_level: u8) -> f32 {
    if light_level >= DIM_THRESHOLD {
        1.0
    } else if light_level >= DARKNESS_THRESHOLD {
        DIM_WORK_FACTOR
    } else {
        DARK_WORK_FACTOR
    }
}

/// Average effective light quality (0.0..=1.0) across a room's cells, incorporating carried lights.
/// Returns `None` if no cells have a known world light level.
pub fn room_light_quality(
    cells: &[Pos],
    world_light: &dyn Fn(Pos) -> Option<u8>,
    sources: &[(Vec3, u8)],
) -> Option<f32> {
    let mut sum = 0.0f32;
    let mut count = 0u32;
    for &cell in cells {
        if let Some(ambient) = world_light(cell) {
            sum += f32::from(effective_light_level(ambient, cell, sources)) / 15.0;
            count += 1;
        }
    }
    (count > 0).then(|| (sum / count as f32).clamp(0.0, 1.0))
}

/// Convenience wrapper computing light quality over a [`Room`]'s open cells.
pub fn room_light_quality_for(room: &Room, w: &dyn World, sources: &[(Vec3, u8)]) -> Option<f32> {
    let cells: Vec<Pos> = room.cells.iter().copied().collect();
    room_light_quality(&cells, &|p| w.light_level(p), sources)
}

/// Collects all active gameplay light sources `(world_pos, level)` in `camp`.
pub fn camp_light_sources(camp: &Camp, w: &dyn World) -> Vec<(Vec3, u8)> {
    let mut out = Vec::new();
    for c in &camp.colonists {
        if c.carried_light > 0 {
            if let Some(p) = w.colonist_pos(c.id) {
                out.push(([p[0], p[1] + 1.1, p[2]], c.carried_light));
            }
        }
    }
    if camp.rt.lights.dynamic {
        for carrier in &camp.raid_ai.fire.torches {
            if carrier.shown {
                if let Some(p) = w.raider_pos(carrier.uuid) {
                    out.push(([p[0], p[1] + 1.1, p[2]], TORCH_LEVEL));
                }
            }
        }
    }
    for fire in &camp.fires.fires {
        out.push((
            [f64::from(fire.at[0]) + 0.5, f64::from(fire.at[1]) + 0.5, f64::from(fire.at[2]) + 0.5],
            BURNING_LEVEL,
        ));
    }
    for &p in &camp.rt.powered_lights {
        out.push(([f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5], super::power_machines::ELECTRIC_LIGHT_LEVEL));
    }
    out
}

/// Collects all visual [`DynamicLight`] sources in `camp` for client rendering.
pub fn camp_visual_lights(camp: &Camp, w: &dyn World) -> Vec<DynamicLight> {
    let mut out = Vec::new();
    for c in &camp.colonists {
        if c.carried_light > 0 {
            if let Some(p) = w.colonist_pos(c.id) {
                let kind = c.carried_light_kind.unwrap_or(LightSourceKind::CarriedTorch);
                out.push(DynamicLight::new([p[0], p[1] + 1.1, p[2]], kind, c.carried_light));
            }
        }
    }
    if camp.rt.lights.dynamic {
        for carrier in &camp.raid_ai.fire.torches {
            if carrier.shown {
                if let Some(p) = w.raider_pos(carrier.uuid) {
                    out.push(DynamicLight::new([p[0], p[1] + 1.1, p[2]], LightSourceKind::RaiderTorch, TORCH_LEVEL));
                }
            }
        }
    }
    for fire in &camp.fires.fires {
        out.push(DynamicLight::new(
            [f64::from(fire.at[0]) + 0.5, f64::from(fire.at[1]) + 0.5, f64::from(fire.at[2]) + 0.5],
            LightSourceKind::BurningBuilding,
            BURNING_LEVEL,
        ));
    }
    out
}

/// Ranks visual lights by importance (`priority` ascending) and then distance to `viewer`,
/// filtering out non-finite or out-of-range sources and capping to `cap`.
pub fn rank_visual_lights(
    sources: &[DynamicLight],
    viewer: [f64; 3],
    max_dist: f64,
    cap: usize,
) -> Vec<DynamicLight> {
    if cap == 0 || !viewer.iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    let max_sq = max_dist * max_dist;
    let mut ranked: Vec<(u8, f64, DynamicLight)> = sources
        .iter()
        .filter(|l| l.level > 0 && l.pos.iter().all(|v| v.is_finite()))
        .filter_map(|&l| {
            let dx = l.pos[0] - viewer[0];
            let dy = l.pos[1] - viewer[1];
            let dz = l.pos[2] - viewer[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            (d2.is_finite() && d2 <= max_sq).then_some((l.priority, d2, l))
        })
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    ranked.truncate(cap);
    ranked.into_iter().map(|(_, _, l)| l).collect()
}

/// Pulsing intensity for raid alarm lights (0.35x..=1.0x base when flicker is enabled).
pub fn alarm_pulse_intensity(base: f32, time_secs: f32, flicker: bool) -> f32 {
    let b = base.clamp(0.0, 1.0);
    if !flicker {
        return b;
    }
    let wave = 0.5 + 0.5 * (time_secs * std::f32::consts::TAU * 1.25).sin();
    (b * (0.35 + 0.65 * wave)).clamp(0.0, 1.0)
}

/// Subtle warm flicker for fire/torch/campfire lights (0.85x..=1.0x base when flicker is enabled).
pub fn fire_flicker_intensity(base: f32, pos: [f64; 3], time_secs: f32, flicker: bool) -> f32 {
    let b = base.clamp(0.0, 1.0);
    if !flicker {
        return b;
    }
    let seed = (pos[0] * 1.7 + pos[1] * 2.3 + pos[2] * 3.1) as f32;
    let wave = 0.5 + 0.5 * (time_secs * 9.0 + seed).sin() * (time_secs * 5.3 + seed * 0.7).cos();
    (b * (0.85 + 0.15 * wave)).clamp(0.0, 1.0)
}

/// Smooth hue cycle (`0xRRGGBB`) for party, wedding, and festival lights.
pub fn festival_rgb(time_secs: f32) -> u32 {
    let hue = (time_secs * 0.18).rem_euclid(1.0) * 6.0;
    let sector = hue.floor() as u32 % 6;
    let frac = hue - hue.floor();
    let (r, g, b) = match sector {
        0 => (1.0, frac, 0.2),
        1 => (1.0 - frac * 0.8, 1.0, 0.2),
        2 => (0.2, 1.0, 0.2 + frac * 0.8),
        3 => (0.2, 1.0 - frac * 0.8, 1.0),
        4 => (0.2 + frac * 0.8, 0.2, 1.0),
        _ => (1.0, 0.2, 1.0 - frac * 0.8),
    };
    let ri = (r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let gi = (g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let bi = (b.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ri << 16) | (gi << 8) | bi
}

/// Applies client-side pulse, flicker, or colour-cycle animation to a visual light.
pub fn animate_visual_light(mut light: DynamicLight, time_secs: f32, flicker: bool) -> DynamicLight {
    match light.kind {
        LightSourceKind::RaidAlarm => {
            light.intensity = alarm_pulse_intensity(light.intensity, time_secs, flicker);
        }
        LightSourceKind::Festival => {
            if flicker {
                light.rgb = festival_rgb(time_secs);
            }
        }
        k if k.flickers() => {
            light.intensity = fire_flicker_intensity(light.intensity, light.pos, time_secs, flicker);
        }
        _ => {}
    }
    light
}

/// Saved state of a placed `foundry_settlements:colored_lamp` block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LampEntry {
    pub color: LampColor,
    #[serde(default = "default_true")]
    pub lit: bool,
}

fn default_true() -> bool {
    true
}

impl Default for LampEntry {
    fn default() -> Self {
        Self { color: LampColor::White, lit: true }
    }
}

/// Saved state of a placed `foundry_settlements:raid_alarm_light` block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlarmEntry {
    #[serde(default)]
    pub active: bool,
}

mod pos_map {
    use super::Pos;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<V: Serialize, S: Serializer>(map: &BTreeMap<Pos, V>, s: S) -> Result<S::Ok, S::Error> {
        let string_map: BTreeMap<String, &V> = map.iter().map(|(p, v)| (format!("{},{},{}", p[0], p[1], p[2]), v)).collect();
        string_map.serialize(s)
    }

    pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<Pos, V>, D::Error> {
        let string_map = BTreeMap::<String, V>::deserialize(d)?;
        let mut out = BTreeMap::new();
        for (k, v) in string_map {
            let mut it = k.split(',');
            let (Some(x), Some(y), Some(z), None) = (it.next(), it.next(), it.next(), it.next()) else { continue };
            if let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse()) {
                out.insert([x, y, z], v);
            }
        }
        Ok(out)
    }
}

/// World-wide store of placed coloured lamps and raid alarm lights, persisted in `world.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightStore {
    #[serde(with = "pos_map", default)]
    pub lamps: BTreeMap<Pos, LampEntry>,
    #[serde(with = "pos_map", default)]
    pub alarms: BTreeMap<Pos, AlarmEntry>,
}

impl LightStore {
    pub fn is_empty(&self) -> bool {
        self.lamps.is_empty() && self.alarms.is_empty()
    }

    pub fn lamp(&self, pos: Pos) -> Option<LampEntry> {
        self.lamps.get(&pos).copied()
    }

    pub fn alarm(&self, pos: Pos) -> Option<AlarmEntry> {
        self.alarms.get(&pos).copied()
    }

    pub fn set_lamp(&mut self, pos: Pos, color: LampColor, lit: bool) {
        self.alarms.remove(&pos);
        self.lamps.insert(pos, LampEntry { color, lit });
    }

    pub fn set_alarm(&mut self, pos: Pos, active: bool) {
        self.lamps.remove(&pos);
        self.alarms.insert(pos, AlarmEntry { active });
    }

    pub fn remove(&mut self, pos: Pos) -> bool {
        self.lamps.remove(&pos).is_some() || self.alarms.remove(&pos).is_some()
    }

    pub fn set_lamp_color(&mut self, pos: Pos, color: LampColor) -> Option<LampEntry> {
        let entry = self.lamps.get_mut(&pos)?;
        entry.color = color;
        Some(*entry)
    }

    pub fn cycle_lamp_color(&mut self, pos: Pos) -> Option<LampEntry> {
        let entry = self.lamps.get_mut(&pos)?;
        entry.color = entry.color.next();
        Some(*entry)
    }

    pub fn toggle_lamp(&mut self, pos: Pos) -> Option<LampEntry> {
        let entry = self.lamps.get_mut(&pos)?;
        entry.lit = !entry.lit;
        Some(*entry)
    }
}

/// Whether `pos` lies inside `camp`'s claimed chunk radius.
pub fn camp_contains_pos(camp: &Camp, pos: Pos) -> bool {
    let heart = camp.hall.unwrap_or(camp.center);
    let dx = (pos[0].div_euclid(16) - heart[0].div_euclid(16)).abs();
    let dz = (pos[2].div_euclid(16) - heart[2].div_euclid(16)).abs();
    dx <= camp.claim_radius && dz <= camp.claim_radius
}

/// Checks whether a raid alarm at `pos` has power: intact adjacent power node when wired, or standalone when unwired.
pub fn alarm_has_power(grid: &PowerGrid, pos: Pos, power_enabled: bool) -> bool {
    if !power_enabled {
        return true;
    }
    let neighbors = [
        [pos[0] + 1, pos[1], pos[2]],
        [pos[0] - 1, pos[1], pos[2]],
        [pos[0], pos[1] + 1, pos[2]],
        [pos[0], pos[1] - 1, pos[2]],
        [pos[0], pos[1], pos[2] + 1],
        [pos[0], pos[1], pos[2] - 1],
    ];
    let mut saw_node = false;
    for n in neighbors {
        if let Some(node) = grid.node(n).filter(|n| !matches!(n, PowerNode::NetworkCable)) {
            saw_node = true;
            if !matches!(node, PowerNode::BurntCable) {
                return true;
            }
        }
    }
    !saw_node
}

/// Updates every placed raid alarm light from active colony raids and returns `(pos, active)` transitions.
pub fn update_alarm_states(
    camps: &[Camp],
    grid: &PowerGrid,
    store: &mut LightStore,
    alarm_enabled: bool,
    power_enabled: bool,
) -> Vec<(Pos, bool)> {
    let mut changes = Vec::new();
    for (&pos, entry) in &mut store.alarms {
        let want = alarm_enabled
            && alarm_has_power(grid, pos, power_enabled)
            && camps.iter().any(|c| c.under_attack() && camp_contains_pos(c, pos));
        if entry.active != want {
            entry.active = want;
            changes.push((pos, want));
        }
    }
    changes
}

/// Collects visual lights for placed coloured lamps and active raid alarm lights.
pub fn store_visual_lights(store: &LightStore, settings: Settings) -> Vec<DynamicLight> {
    let mut out = Vec::new();
    if settings.alarm {
        for (&pos, entry) in &store.alarms {
            if entry.active {
                out.push(DynamicLight::new(
                    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5],
                    LightSourceKind::RaidAlarm,
                    ALARM_LEVEL,
                ));
            }
        }
    }
    if settings.colored {
        for (&pos, entry) in &store.lamps {
            if entry.lit {
                out.push(DynamicLight::colored(
                    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5],
                    LightSourceKind::ColoredLamp,
                    LAMP_LEVEL,
                    entry.color.rgb(),
                ));
            }
        }
    }
    out
}

/// The colour-cycling lights of running festive events: over the town hall or the feast, or spread over the colony.
pub fn festival_lights(camp: &Camp, settings: Settings, now: u64) -> Vec<DynamicLight> {
    let mut out = Vec::new();
    if !settings.colored {
        return out;
    }
    let heart = camp.hall.unwrap_or(camp.center);
    let mut push = |at: Pos, dy: f64| {
        let pos = [f64::from(at[0]) + 0.5, f64::from(at[1]) + dy, f64::from(at[2]) + 0.5];
        out.push(DynamicLight::new(pos, LightSourceKind::Festival, FESTIVAL_LEVEL));
    };
    for festival in camp.trade.events.festivals.iter().filter(|f| f.until > now) {
        match festival.kind {
            FestivalKind::Lights => push(heart, 2.5),
            FestivalKind::Feast { at } => push(at, 2.5),
            FestivalKind::Sky => {
                for [dx, dz] in SKY_SPREAD {
                    push([heart[0] + dx, heart[1], heart[2] + dz], 8.5);
                }
            }
        }
    }
    out
}

const SKY_SPREAD: [[i32; 2]; 4] = [[-10, -10], [10, -10], [-10, 10], [10, 10]];

/// Blocks within which powered machines count as one building for the raid alarm.
const ALARM_SPREAD: i32 = 8;

/// A red alarm over every powered spot of the colony, one per building.
fn building_alarm_lights(camp: &Camp) -> Vec<DynamicLight> {
    let rt = &camp.rt;
    let mut spots: Vec<Pos> = Vec::new();
    for &p in [&rt.powered_lights, &rt.powered_workshops, &rt.powered_freezers, &rt.powered_furnaces, &rt.powered_telegraphs, &rt.powered_beacons].into_iter().flatten() {
        if camp_contains_pos(camp, p) && !spots.iter().any(|s| (0..3).all(|k| (s[k] - p[k]).abs() < ALARM_SPREAD)) {
            spots.push(p);
        }
    }
    spots
        .into_iter()
        .map(|p| {
            let at = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 1.5, f64::from(p[2]) + 0.5];
            DynamicLight::new(at, LightSourceKind::RaidAlarm, ALARM_LEVEL)
        })
        .collect()
}

/// Light at every campfire and fireplace of the colony's rooms; `burning` names the lit block, if any.
pub fn hearth_lights(camp: &Camp, settings: Settings, burning: &dyn Fn(Pos) -> Option<String>) -> Vec<DynamicLight> {
    let mut out: Vec<DynamicLight> = Vec::new();
    if !settings.colored {
        return out;
    }
    let mut seen = std::collections::BTreeSet::new();
    for &(p, source) in camp.rt.rooms.rooms.iter().flat_map(|r| &r.thermal.sources) {
        if !matches!(source, Source::Campfire | Source::Fireplace) || !seen.insert(p) {
            continue;
        }
        let Some(block) = burning(p) else { continue };
        let (kind, level) = if block.ends_with("soul_campfire") {
            (LightSourceKind::SoulFire, SOUL_LEVEL)
        } else {
            (LightSourceKind::Campfire, CAMPFIRE_LEVEL)
        };
        out.push(DynamicLight::new([f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.8, f64::from(p[2]) + 0.5], kind, level));
    }
    out
}

/// Collects camp-derived coloured lights (raid alarms, medical bay cool white, pharaoh raid soul blue).
pub fn camp_colored_lights(camp: &Camp, settings: Settings) -> Vec<DynamicLight> {
    let mut out = Vec::new();
    if settings.alarm && camp.under_attack() {
        out.extend(building_alarm_lights(camp));
    }
    if !settings.colored {
        return out;
    }
    for room in &camp.rt.rooms.rooms {
        let sterile = super::beauty::cleanliness_label(room.stats.cleanliness) == "Sterile";
        if (room.role == Role::Hospital || sterile) && !room.cells.is_empty() {
            let n = room.cells.len() as f64;
            let (mut sx, mut sy, mut sz) = (0.0, 0.0, 0.0);
            for c in room.cells.iter() {
                sx += f64::from(c[0]) + 0.5;
                sy += f64::from(c[1]) + 1.5;
                sz += f64::from(c[2]) + 0.5;
            }
            out.push(DynamicLight::new([sx / n, sy / n, sz / n], LightSourceKind::MedicalBay, MEDICAL_BAY_LEVEL));
        }
    }
    if let Some(active) = &camp.raids.active {
        let is_soul = active.culture == Culture::Egyptian;
        let kind = if is_soul { LightSourceKind::SoulFire } else { LightSourceKind::Campfire };
        let level = if is_soul { SOUL_LEVEL } else { CAMPFIRE_LEVEL };
        for pt in &active.points {
            if pt.campfires.is_empty() && is_soul {
                out.push(DynamicLight::new(
                    [f64::from(pt.spawn[0]) + 0.5, f64::from(pt.spawn[1]) + 1.0, f64::from(pt.spawn[2]) + 0.5],
                    kind,
                    level,
                ));
            } else {
                for &cf in &pt.campfires {
                    out.push(DynamicLight::new(
                        [f64::from(cf[0]) + 0.5, f64::from(cf[1]) + 0.8, f64::from(cf[2]) + 0.5],
                        kind,
                        level,
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;
    use crate::core::body::Medicine;
    use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Slot, Vec3, Work, World};
    use std::collections::{BTreeMap, HashMap};

    struct LightWorld {
        night: bool,
        ambient: u8,
        positions: HashMap<ColonistId, Vec3>,
        raider_positions: HashMap<u128, Vec3>,
        gear: HashMap<ColonistId, BTreeMap<Slot, String>>,
        cargo: HashMap<ColonistId, BTreeMap<String, u32>>,
        time: u64,
    }

    impl LightWorld {
        fn new(night: bool, ambient: u8) -> Self {
            Self {
                night,
                ambient,
                positions: HashMap::new(),
                raider_positions: HashMap::new(),
                gear: HashMap::new(),
                cargo: HashMap::new(),
                time: 1000,
            }
        }
    }

    impl World for LightWorld {
        fn block(&self, _p: Pos) -> BlockView {
            BlockView::Air
        }
        fn time(&self) -> u64 {
            self.time
        }
        fn is_night(&self) -> bool {
            self.night
        }
        fn light_level(&self, _p: Pos) -> Option<u8> {
            Some(self.ambient)
        }
        fn light_at(&self, _p: Pos) -> Option<f32> {
            Some(f32::from(self.ambient) / 15.0)
        }
        fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
            self.positions.get(&c).copied()
        }
        fn raider_pos(&self, uuid: u128) -> Option<Vec3> {
            self.raider_positions.get(&uuid).copied()
        }
        fn equipment(&self, c: ColonistId) -> BTreeMap<Slot, String> {
            self.gear.get(&c).cloned().unwrap_or_default()
        }
        fn cargo(&self, c: ColonistId) -> Counts {
            self.cargo.get(&c).cloned().unwrap_or_default()
        }
        fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
        fn stop(&mut self, _c: ColonistId) {}
        fn container(&self, _p: Pos) -> Option<Counts> {
            None
        }
        fn take(&mut self, _c: ColonistId, _from: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
            Ok(0)
        }
        fn put(&mut self, _c: ColonistId, _to: Pos, _f: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
            Ok(0)
        }
        fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
            Ok(())
        }
        fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
            Ok(())
        }
        fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
            Ok(())
        }
        fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
            Ok(0)
        }
        fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
            Ok(())
        }
    }

    #[test]
    fn the_light_report_names_what_each_colonist_carries_and_the_light_there() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.recruit(1, "Ada", 0).unwrap();
        camp.colonists[0].carried_light = TORCH_LEVEL;
        camp.colonists[0].carried_light_kind = Some(LightSourceKind::CarriedTorch);
        let mut w = LightWorld::new(true, 0);
        w.positions.insert(camp.colonists[0].id, [0.5, 64.0, 0.5]);
        let lines: Vec<String> = camp.light_report(&w).iter().map(Line::to_english).collect();
        assert_eq!(lines, ["Ada: carries CarriedTorch (14), light here 13"]);
    }

    #[test]
    fn carried_light_level_by_job_and_time_of_day() {
        // Daytime in bright light: no automatic job light.
        assert_eq!(
            carried_light_for_colonist(false, false, false, false, false, Some(15), Some(Work::Guard), true, None, None, true),
            None
        );
        assert_eq!(
            carried_light_for_colonist(false, false, false, false, false, Some(15), Some(Work::Doctor), false, None, None, true),
            None
        );
        // Nighttime: doctor carries lantern (15), guard/hauler carry torch (14), idle non-guard carries none.
        let doc = carried_light_for_colonist(false, false, false, false, true, Some(0), Some(Work::Doctor), false, None, None, true).unwrap();
        assert_eq!((doc.kind, doc.level, doc.offhand_item), (LightSourceKind::CarriedLantern, LANTERN_LEVEL, Some(LANTERN_ITEM)));

        let guard = carried_light_for_colonist(false, false, false, false, true, Some(0), None, true, None, None, true).unwrap();
        assert_eq!((guard.kind, guard.level, guard.offhand_item), (LightSourceKind::CarriedTorch, TORCH_LEVEL, Some(TORCH_ITEM)));

        let hauler = carried_light_for_colonist(false, false, false, false, true, Some(0), Some(Work::Haul), false, None, None, true).unwrap();
        assert_eq!((hauler.kind, hauler.level, hauler.offhand_item), (LightSourceKind::CarriedTorch, TORCH_LEVEL, Some(TORCH_ITEM)));

        assert_eq!(
            carried_light_for_colonist(false, false, false, false, true, Some(0), None, false, None, None, true),
            None
        );
        // Asleep or downed colonist carries no torch, unless burning.
        assert_eq!(
            carried_light_for_colonist(false, true, false, false, true, Some(0), Some(Work::Guard), true, None, None, true),
            None
        );
        let burning_downed = carried_light_for_colonist(true, false, true, false, false, Some(15), None, false, None, None, false).unwrap();
        assert_eq!((burning_downed.kind, burning_downed.level), (LightSourceKind::BurningEntity, BURNING_LEVEL));

        // Explicit held torch or lantern lights up even during the day.
        let held_soul = carried_light_for_colonist(false, false, false, false, false, Some(15), None, false, Some("minecraft:soul_lantern"), None, true).unwrap();
        assert_eq!((held_soul.kind, held_soul.level), (LightSourceKind::CarriedSoul, SOUL_LEVEL));

        // Config switch off disables carried lights (burning still emits fire light).
        assert_eq!(
            carried_light_for_colonist(false, false, false, false, true, Some(0), Some(Work::Doctor), false, None, None, false),
            None
        );
    }

    #[test]
    fn room_light_quality_improves_with_carried_lights() {
        let cells = vec![[0, 64, 0], [1, 64, 0], [2, 64, 0], [3, 64, 0]];
        let dark_room = room_light_quality(&cells, &|_| Some(0), &[]).unwrap();
        assert_eq!(dark_room, 0.0);

        let lit_by_torch = room_light_quality(&cells, &|_| Some(0), &[([1.5, 65.0, 0.5], TORCH_LEVEL)]).unwrap();
        assert!(lit_by_torch > 0.75, "expected carried torch to light dark room, got {lit_by_torch}");

        // Unknown world light returns None.
        assert_eq!(room_light_quality(&cells, &|_| None, &[([1.5, 65.0, 0.5], TORCH_LEVEL)]), None);
    }

    #[test]
    fn darkness_mood_thought_and_work_speed_respond_to_carried_light() {
        assert_eq!(work_speed_factor(0), DARK_WORK_FACTOR);
        assert_eq!(work_speed_factor(3), DARK_WORK_FACTOR);
        assert_eq!(work_speed_factor(5), DIM_WORK_FACTOR);
        assert_eq!(work_speed_factor(7), 1.0);
        assert_eq!(work_speed_factor(14), 1.0);

        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let idle = camp.recruit(1, "Idle", 0).unwrap();
        let guard = camp.recruit(2, "Guard", 0).unwrap();
        let gi = camp.index(guard).unwrap();
        camp.colonists[gi].hired = Some(Work::Guard);

        let mut w = LightWorld::new(true, 0);
        w.positions.insert(idle, [0.5, 64.0, 0.5]);
        w.positions.insert(guard, [40.5, 64.0, 0.5]);

        camp.social(&w, w.time);

        let idle_c = &camp.colonists[camp.index(idle).unwrap()];
        let guard_c = &camp.colonists[camp.index(guard).unwrap()];
        assert_eq!(idle_c.carried_light, 0);
        assert_eq!(guard_c.carried_light, TORCH_LEVEL);
        assert!(idle_c.thoughts.list.iter().any(|t| t.key == "in_darkness"), "idle colonist in dark should get in_darkness thought");
        assert!(!guard_c.thoughts.list.iter().any(|t| t.key == "in_darkness"), "guard with night torch should not get in_darkness thought");
    }

    #[test]
    fn the_torch_the_pass_put_in_the_off_hand_goes_out_by_day() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let guard = camp.recruit(1, "Guard", 0).unwrap();
        camp.colonists[0].hired = Some(Work::Guard);
        let mut w = LightWorld::new(false, 15);
        w.positions.insert(guard, [0.5, 64.0, 0.5]);
        w.gear.entry(guard).or_default().insert(Slot::OffHand, TORCH_ITEM.into());
        camp.refresh_carried_lights(&w);
        assert_eq!((camp.colonists[0].carried_light, camp.colonists[0].carried_light_item), (0, None));
    }

    #[test]
    fn surgery_reads_carried_light_in_dark_room() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let doc = camp.recruit(1, "Doc", 0).unwrap();
        let pat = camp.recruit(2, "Pat", 0).unwrap();
        let di = camp.index(doc).unwrap();
        let pi = camp.index(pat).unwrap();
        camp.colonists[pi].bed = Some([2, 64, 2]);
        camp.colonists[pi].asleep = true;

        let mut w = LightWorld::new(true, 0);
        w.positions.insert(doc, [2.5, 64.0, 3.5]);
        w.positions.insert(pat, [2.5, 64.0, 2.5]);

        // Without carried light, dark room gives light = 0.0.
        camp.rt.lights.dynamic = false;
        camp.refresh_carried_lights(&w);
        let dark_set = camp.operation_setting(di, pi, Medicine::Medicine, &w);
        assert_eq!(dark_set.light, 0.0);

        // With carried lantern on the doctor (held or night doctor duty), light rises near 1.0.
        camp.rt.lights.dynamic = true;
        w.gear.entry(doc).or_default().insert(Slot::MainHand, LANTERN_ITEM.into());
        camp.refresh_carried_lights(&w);
        let lit_set = camp.operation_setting(di, pi, Medicine::Medicine, &w);
        assert!(lit_set.light > 0.85, "doctor's carried lantern should light the operating table, got {}", lit_set.light);
    }

    #[test]
    fn source_ranking_respects_priority_distance_and_cap() {
        let viewer = [0.0, 64.0, 0.0];
        let mut sources = Vec::new();
        // 20 carried torches at distances 1..=20
        for i in 1..=20 {
            sources.push(DynamicLight::new([f64::from(i), 65.0, 0.0], LightSourceKind::CarriedTorch, TORCH_LEVEL));
        }
        // A raider torch at distance 25 (higher priority than carried torch)
        sources.push(DynamicLight::new([25.0, 65.0, 0.0], LightSourceKind::RaiderTorch, TORCH_LEVEL));
        // A burning entity at distance 30 (highest priority in LIGHT1)
        sources.push(DynamicLight::new([30.0, 65.0, 0.0], LightSourceKind::BurningEntity, BURNING_LEVEL));
        // Out of range (40 blocks > 32)
        sources.push(DynamicLight::new([40.0, 65.0, 0.0], LightSourceKind::BurningEntity, BURNING_LEVEL));

        let top8 = rank_visual_lights(&sources, viewer, VISUAL_MAX_DIST, VISUAL_LIGHT_CAP);
        assert_eq!(top8.len(), VISUAL_LIGHT_CAP);
        assert_eq!(top8[0].kind, LightSourceKind::BurningEntity);
        assert_eq!(top8[0].pos[0], 30.0);
        assert_eq!(top8[1].kind, LightSourceKind::RaiderTorch);
        assert_eq!(top8[2].kind, LightSourceKind::CarriedTorch);
        assert_eq!(top8[2].pos[0], 1.0);
        assert_eq!(top8[7].pos[0], 6.0);

        let top16 = rank_visual_lights(&sources, viewer, VISUAL_MAX_DIST, DYNAMIC_LIGHT_CAP);
        assert_eq!(top16.len(), DYNAMIC_LIGHT_CAP);
        assert_eq!(top16[0].kind, LightSourceKind::BurningEntity);
        assert_eq!(top16[1].kind, LightSourceKind::RaiderTorch);
        assert_eq!(top16[15].pos[0], 14.0);
    }

    #[test]
    fn raider_torch_carriers_and_burning_buildings_emit_visual_lights() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.raid_ai.fire.torches.push(crate::core::raid_fire_units::TorchCarrier {
            uuid: 99,
            cooldown_until: 0,
            working: None,
            shown: true,
        });
        camp.fires.fires.push(crate::core::fire::Fire {
            at: [5, 64, 5],
            block: "minecraft:oak_planks".into(),
            size: 1.0,
            hp: 100.0,
            flam: 1.0,
            next: 200,
            cause: crate::core::fire::Cause::Raider,
            visual: Some([5, 65, 5]),
            incident: 1,
        });

        let mut w = LightWorld::new(true, 0);
        w.raider_positions.insert(99, [12.0, 64.0, 3.0]);

        let visuals = camp_visual_lights(&camp, &w);
        assert!(visuals.iter().any(|l| l.kind == LightSourceKind::RaiderTorch && l.level == TORCH_LEVEL));
        assert!(visuals.iter().any(|l| l.kind == LightSourceKind::BurningBuilding && l.level == BURNING_LEVEL));
    }

    #[test]
    fn lamp_color_round_trip_dye_mapping_and_distinct_rgb() {
        let mut seen = std::collections::HashSet::new();
        for c in LampColor::ALL {
            assert_eq!(LampColor::from_str(c.as_str()), Some(c));
            let dye = format!("minecraft:{}_dye", c.as_str());
            assert_eq!(LampColor::from_dye_item(&dye), Some(c));
            assert!(c.rgb() <= 0xFF_FFFF);
            assert!(seen.insert(c.rgb()), "duplicate lamp RGB for {:?}", c);
        }
        assert_eq!(LampColor::from_dye_item("minecraft:stick"), None);
        // Cycling 16 times returns to White.
        let mut cur = LampColor::White;
        for _ in 0..16 {
            cur = cur.next();
        }
        assert_eq!(cur, LampColor::White);
    }

    #[test]
    fn colour_per_source_type_and_animations() {
        assert_eq!(LightSourceKind::RaidAlarm.rgb(), 0xFF1A1A);
        assert_eq!(LightSourceKind::MedicalBay.rgb(), 0xD6F0FF);
        assert_eq!(LightSourceKind::SoulFire.rgb(), 0x38C6FF);
        assert_eq!(LightSourceKind::Campfire.rgb(), 0xFF8C2B);

        // Alarm pulses when flicker is enabled, steady when disabled.
        let steady = alarm_pulse_intensity(0.8, 0.25, false);
        assert_eq!(steady, 0.8);
        let hi = alarm_pulse_intensity(0.8, 0.2, true);
        let lo = alarm_pulse_intensity(0.8, 0.6, true);
        assert!(hi > lo && lo >= 0.8 * 0.35 - 1e-4 && hi <= 0.8 + 1e-4);

        // Fire flicker stays bounded and responds to flicker setting.
        let f_off = fire_flicker_intensity(0.8, [1.0, 64.0, 2.0], 1.0, false);
        assert_eq!(f_off, 0.8);
        let f_on = fire_flicker_intensity(0.8, [1.0, 64.0, 2.0], 1.0, true);
        assert!(f_on >= 0.8 * 0.85 - 1e-4 && f_on <= 0.8 + 1e-4);

        // Festival cycles RGB over time.
        assert_ne!(festival_rgb(0.0), festival_rgb(2.0));
        let fest = DynamicLight::new([0.0, 65.0, 0.0], LightSourceKind::Festival, FESTIVAL_LEVEL);
        let anim = animate_visual_light(fest, 2.0, true);
        assert_eq!(anim.rgb, festival_rgb(2.0));
    }

    fn lit_room(sources: Vec<(Pos, Source)>, cleanliness: f32) -> Room {
        Room {
            building: 1,
            role: Role::Room,
            cells: std::collections::HashSet::from([[2, 64, 2]]).into(),
            floor: 1,
            doors: vec![],
            beds: vec![],
            cots: vec![],
            tables: vec![],
            chairs: vec![],
            rec: vec![],
            cooking: vec![],
            work: vec![],
            shelves: vec![],
            filth: 0,
            stats: crate::core::rooms::Stats { cleanliness, ..Default::default() },
            hint: Default::default(),
            min: [2, 64, 2],
            max: [2, 64, 2],
            t_c: None,
            thermal: crate::core::temperature::Thermal { sources, ..Default::default() },
        }
    }

    #[test]
    fn sterile_rooms_are_cool_white_and_lit_hearths_tint_orange_or_blue() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.rt.rooms.rooms = vec![lit_room(vec![([3, 64, 3], Source::Campfire), ([5, 64, 3], Source::Fireplace), ([7, 64, 3], Source::Furnace)], 0.0)];
        assert!(camp_colored_lights(&camp, Settings::default()).is_empty());
        camp.rt.rooms.rooms[0].stats.cleanliness = 0.5;
        let lights = camp_colored_lights(&camp, Settings::default());
        assert_eq!(lights.iter().map(|l| (l.kind, l.rgb)).collect::<Vec<_>>(), [(LightSourceKind::MedicalBay, 0xD6F0FF)]);

        let burning = |p: Pos| match p {
            [3, _, _] => Some("minecraft:soul_campfire".to_owned()),
            _ => Some("foundry_settlements:fireplace".to_owned()),
        };
        let kinds: Vec<_> = hearth_lights(&camp, Settings::default(), &burning).iter().map(|l| l.kind).collect();
        assert_eq!(kinds, [LightSourceKind::SoulFire, LightSourceKind::Campfire]);
        assert!(hearth_lights(&camp, Settings::default(), &|_| None).is_empty(), "a cold hearth has no tint");
        assert!(hearth_lights(&camp, Settings { colored: false, ..Settings::default() }, &burning).is_empty());
    }

    #[test]
    fn every_powered_building_shows_a_red_alarm_only_during_a_raid() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.rt.powered_lights = vec![[2, 65, 2], [3, 65, 2], [20, 65, 2]];
        camp.rt.powered_furnaces = vec![[2, 65, 3]];
        camp.rt.powered_workshops = vec![[4000, 65, 2]];
        let alarms = |camp: &Camp, settings: Settings| {
            camp_colored_lights(camp, settings).iter().filter(|l| l.kind == LightSourceKind::RaidAlarm).count()
        };
        assert_eq!(alarms(&camp, Settings::default()), 0);
        camp.raids.active = Some(crate::core::raids::Active {
            culture: Culture::Egyptian,
            phase: crate::core::raids::Phase::Raiding,
            ..Default::default()
        });
        assert_eq!(alarms(&camp, Settings::default()), 2, "one per building, none outside the claim");
        assert_eq!(alarms(&camp, Settings { alarm: false, ..Settings::default() }), 0);
        camp.raids.active = None;
        assert_eq!(alarms(&camp, Settings::default()), 0);
    }

    #[test]
    fn raid_alarm_turns_on_during_raid_and_off_when_raid_ends() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let grid = PowerGrid::default();
        let mut store = LightStore::default();
        let in_camp = [4, 66, 4];
        let outside = [400, 66, 400];
        store.set_alarm(in_camp, false);
        store.set_alarm(outside, false);

        // No active raid: both alarms stay off.
        assert!(update_alarm_states(&[camp.clone()], &grid, &mut store, true, true).is_empty());
        assert!(!store.alarm(in_camp).unwrap().active);
        assert!(!store.alarm(outside).unwrap().active);

        // Start a raid on the camp: in-camp alarm turns on, far alarm stays off.
        camp.raids.active = Some(crate::core::raids::Active {
            culture: Culture::Egyptian,
            phase: crate::core::raids::Phase::Raiding,
            points: vec![crate::core::raids::Point {
                spawn: [20, 64, 0],
                campfires: vec![[20, 64, 0]],
                ..Default::default()
            }],
            ..Default::default()
        });
        let on = update_alarm_states(&[camp.clone()], &grid, &mut store, true, true);
        assert_eq!(on, vec![(in_camp, true)]);
        assert!(store.alarm(in_camp).unwrap().active);
        assert!(!store.alarm(outside).unwrap().active);

        // Egyptian raid camp emits blue SoulFire light.
        let camp_lights = camp_colored_lights(&camp, Settings::default());
        assert!(camp_lights.iter().any(|l| l.kind == LightSourceKind::SoulFire && l.rgb == LightSourceKind::SoulFire.rgb()));

        // Config switch off turns alarm off.
        let disabled = update_alarm_states(&[camp.clone()], &grid, &mut store, false, true);
        assert_eq!(disabled, vec![(in_camp, false)]);
        assert!(!store.alarm(in_camp).unwrap().active);

        // Re-enable, then end raid: alarm turns back off.
        assert_eq!(update_alarm_states(&[camp.clone()], &grid, &mut store, true, true), vec![(in_camp, true)]);
        camp.raids.active = None;
        let off = update_alarm_states(&[camp], &grid, &mut store, true, true);
        assert_eq!(off, vec![(in_camp, false)]);
        assert!(!store.alarm(in_camp).unwrap().active);
    }

    #[test]
    fn alarm_with_only_burnt_adjacent_cable_loses_power() {
        let mut grid = PowerGrid::default();
        let alarm_pos = [10, 64, 10];
        // Standalone (no adjacent power nodes): powered.
        assert!(alarm_has_power(&grid, alarm_pos, true));
        // Adjacent burnt cable only: unpowered when power_enabled is true.
        grid.set_node([11, 64, 10], PowerNode::BurntCable);
        assert!(!alarm_has_power(&grid, alarm_pos, true));
        assert!(alarm_has_power(&grid, alarm_pos, false));
        // Adding an intact cable restores power.
        grid.set_node(
            [9, 64, 10],
            PowerNode::cable(crate::core::power::CableSpec {
                material: crate::core::power::CableMaterial::Copper,
                thickness: crate::core::power::CableThickness::X1,
                insulated: true,
            }),
        );
        assert!(alarm_has_power(&grid, alarm_pos, true));
    }

    #[test]
    fn source_ranking_places_alarms_first_and_lamps_after_carried_under_cap() {
        let viewer = [0.0, 64.0, 0.0];
        let mut sources = Vec::new();
        // 16 coloured lamps right next to the viewer
        for i in 1..=16 {
            sources.push(DynamicLight::colored(
                [f64::from(i), 65.0, 0.0],
                LightSourceKind::ColoredLamp,
                LAMP_LEVEL,
                LampColor::Cyan.rgb(),
            ));
        }
        // 2 carried torches further away
        sources.push(DynamicLight::new([20.0, 65.0, 0.0], LightSourceKind::CarriedTorch, TORCH_LEVEL));
        sources.push(DynamicLight::new([22.0, 65.0, 0.0], LightSourceKind::CarriedLantern, LANTERN_LEVEL));
        // 2 raid alarms even further away (within 32 blocks)
        sources.push(DynamicLight::new([28.0, 65.0, 0.0], LightSourceKind::RaidAlarm, ALARM_LEVEL));
        sources.push(DynamicLight::new([30.0, 65.0, 0.0], LightSourceKind::RaidAlarm, ALARM_LEVEL));

        let top16 = rank_visual_lights(&sources, viewer, VISUAL_MAX_DIST, DYNAMIC_LIGHT_CAP);
        assert_eq!(top16.len(), DYNAMIC_LIGHT_CAP);
        assert_eq!(top16[0].kind, LightSourceKind::RaidAlarm);
        assert_eq!(top16[0].pos[0], 28.0);
        assert_eq!(top16[1].kind, LightSourceKind::RaidAlarm);
        assert_eq!(top16[1].pos[0], 30.0);
        assert_eq!(top16[2].kind, LightSourceKind::CarriedLantern);
        assert_eq!(top16[3].kind, LightSourceKind::CarriedTorch);
        assert_eq!(top16[4].kind, LightSourceKind::ColoredLamp);
        assert_eq!(top16[4].rgb, LampColor::Cyan.rgb());
    }

    #[test]
    fn light_store_saves_and_reloads_lamp_colours_and_alarms() {
        let mut store = LightStore::default();
        store.set_lamp([1, 64, 2], LampColor::Magenta, true);
        store.set_lamp([-5, 70, 9], LampColor::LightBlue, false);
        store.set_alarm([3, 68, -4], true);

        let json = serde_json::to_string(&store).unwrap();
        let loaded: LightStore = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, store);
        assert_eq!(loaded.lamp([1, 64, 2]), Some(LampEntry { color: LampColor::Magenta, lit: true }));
        assert_eq!(loaded.lamp([-5, 70, 9]), Some(LampEntry { color: LampColor::LightBlue, lit: false }));
        assert_eq!(loaded.alarm([3, 68, -4]), Some(AlarmEntry { active: true }));

        // Also round-trips through WorldFile and old WorldFile JSON without `lights` loads empty.
        let wf = crate::core::world_file::WorldFile {
            version: crate::core::world_file::VERSION,
            lights: store.clone(),
            ..Default::default()
        };
        let wf_loaded: crate::core::world_file::WorldFile = serde_json::from_str(&wf.encode()).unwrap();
        assert_eq!(wf_loaded.lights, store);
        let old_wf: crate::core::world_file::WorldFile = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert!(old_wf.lights.is_empty());
    }
}
