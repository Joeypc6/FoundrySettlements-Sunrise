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
use super::rooms::Room;
use super::{Pos, Slot, Vec3, Work, World};
use serde::{Deserialize, Serialize};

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

/// Runtime settings mirrored from [`super::rules::Rules`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub dynamic: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dynamic: true }
    }
}

impl Settings {
    pub fn of(r: &super::rules::Rules) -> Self {
        Self { dynamic: r.lights_dynamic }
    }
}

/// Kind of dynamic light source (LIGHT1 covers carried lights, raider torches, and fire).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LightSourceKind {
    BurningEntity,
    BurningBuilding,
    RaiderTorch,
    CarriedLantern,
    CarriedTorch,
    CarriedSoul,
    CarriedItem,
}

impl LightSourceKind {
    /// Importance rank: lower numbers win under the engine cap (leaves rank 0 for LIGHT2 alarms).
    pub const fn priority(self) -> u8 {
        match self {
            Self::BurningEntity => 1,
            Self::BurningBuilding => 2,
            Self::RaiderTorch => 3,
            Self::CarriedLantern => 4,
            Self::CarriedTorch => 5,
            Self::CarriedSoul => 6,
            Self::CarriedItem => 7,
        }
    }

    /// Default RGB tint (`0xRRGGBB`) for visual lights.
    pub const fn rgb(self) -> u32 {
        match self {
            Self::BurningEntity => 0xFF6B1A,
            Self::BurningBuilding => 0xFF7B24,
            Self::RaiderTorch => 0xFF9433,
            Self::CarriedLantern => 0xFFD27D,
            Self::CarriedTorch => 0xFFA84C,
            Self::CarriedSoul => 0x4CD4FF,
            Self::CarriedItem => 0xFFE6A3,
        }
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
        let clamped = level.clamp(1, 15);
        Self {
            pos,
            kind,
            level: clamped,
            rgb: kind.rgb(),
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
    let held_item = gear
        .get(&Slot::MainHand)
        .filter(|id| item_light_level(id) > 0)
        .or_else(|| gear.get(&Slot::OffHand).filter(|id| item_light_level(id) > 0))
        .map(String::as_str);
    let cargo = w.cargo(c.id);
    let cargo_light = cargo
        .keys()
        .filter(|id| item_light_level(id) > 0)
        .max_by_key(|id| item_light_level(id))
        .map(String::as_str);
    carried_light_for_colonist(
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
    )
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
}
