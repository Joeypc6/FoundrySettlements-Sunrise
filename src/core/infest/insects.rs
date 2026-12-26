//! I3: hive-born insect stats, defence radius, heatstroke and tame lock (specs/INFESTATION.md 4).

use crate::core::animals::mobrules::Behaviour;
use crate::core::camp::Camp;
use crate::core::{Pos, Vec3};

pub const DEFENCE_RADIUS: f64 = 10.0;
pub const HEATSTROKE_TEMP_C: f32 = 100.0;
pub const HEATSTROKE_DAMAGE: f32 = 2.0;
pub const HEATSTROKE_FIRE_TICKS: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub max_health: f32,
    pub armour: f32,
    pub attack: f32,
}

pub fn stats(kind: &str) -> Option<Stats> {
    match kind {
        "minecraft:spider" => Some(Stats { max_health: 40.0, armour: 4.0, attack: 5.0 }),
        "minecraft:cave_spider" => Some(Stats { max_health: 24.0, armour: 3.0, attack: 3.0 }),
        "minecraft:silverfish" => Some(Stats { max_health: 10.0, armour: 12.0, attack: 2.0 }),
        _ => None,
    }
}

/// Guard kinds in turn; an off or oversized kind gives its turn to another.
pub fn pick_kind(wide_2x2: bool, index: usize, allowed: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    let [spider, cave_spider, silverfish] = super::INSECTS;
    let turn = [silverfish, cave_spider, spider][index % 3];
    [turn, cave_spider, silverfish, spider].into_iter().find(|&k| allowed(k) && (k != spider || wide_2x2))
}

pub fn within_defence(pos: Vec3, hives: &[Pos]) -> bool {
    let limit = DEFENCE_RADIUS * DEFENCE_RADIUS;
    hives.iter().any(|&h| {
        let dx = pos[0] - (f64::from(h[0]) + 0.5);
        let dy = pos[1] - (f64::from(h[1]) + 0.5);
        let dz = pos[2] - (f64::from(h[2]) + 0.5);
        dx * dx + dy * dy + dz * dz <= limit
    })
}

pub fn hive_blocks_tame(camp: &Camp, outbreak: Option<u32>) -> bool {
    !outbreak_hives(std::slice::from_ref(camp), outbreak).is_empty()
}

/// Whether a hive-born insect carries the tame lock; `home_hive` is `None` while its chunk is unloaded, which keeps the tag as it is.
pub fn lock_wanted(camps: &[Camp], tags: &[String], home_hive: Option<bool>) -> Option<bool> {
    let outbreak = outbreak_of_tags(tags);
    if camps.iter().any(|c| hive_blocks_tame(c, outbreak)) {
        return Some(true);
    }
    if home_of_tags(tags).is_none() { Some(false) } else { home_hive }
}

/// The tags a tamed insect sheds so it no longer counts towards its hive or outbreak.
pub fn is_hive_link_tag(tag: &str) -> bool {
    tag.starts_with("foundry.hive_of.") || tag.starts_with("foundry.hive_at.")
}

pub fn takes_heat_damage(temp_c: f32) -> bool {
    temp_c.is_finite() && temp_c > HEATSTROKE_TEMP_C
}

pub fn outbreak_of_tags(tags: &[String]) -> Option<u32> {
    tags.iter().find_map(|t| t.strip_prefix("foundry.hive_of.")?.parse().ok())
}

pub fn home_of_tags(tags: &[String]) -> Option<Pos> {
    tags.iter().find_map(|t| {
        let mut parts = t.strip_prefix("foundry.hive_at.")?.split('.');
        let x = parts.next()?.parse().ok()?;
        let y = parts.next()?.parse().ok()?;
        let z = parts.next()?.parse().ok()?;
        parts.next().is_none().then_some([x, y, z])
    })
}

pub fn outbreak_hives(camps: &[Camp], outbreak: Option<u32>) -> Vec<Pos> {
    let Some(outbreak) = outbreak else { return Vec::new() };
    camps
        .iter()
        .flat_map(|c| &c.infest_sites)
        .filter(|s| s.kind == super::SiteKind::Hive && s.outbreak == Some(outbreak))
        .map(|s| s.pos)
        .collect()
}

pub fn may_target(
    behaviour: Behaviour,
    target_in_defence: bool,
    retaliating: bool,
    target_is_hive: bool,
    target_downed_or_corpse: bool,
    has_hives: bool,
) -> bool {
    if target_is_hive || target_downed_or_corpse {
        return false;
    }
    match behaviour {
        Behaviour::Harmless => false,
        Behaviour::Neutral => retaliating,
        Behaviour::Vanilla => retaliating || !has_hives || target_in_defence,
    }
}

pub fn blocks_block_change(kind: &str, hive: bool, tamed: bool) -> bool {
    hive || (tamed && kind == super::INSECTS[2])
}

/// The answer to one creature's mob griefing question: no for a hive's insect (a silverfish would hide
/// in stone), and for every other creature what was already decided. The world's rule is not touched.
pub fn may_grief(hive: bool, can_grief: bool) -> bool {
    can_grief && !hive
}

pub fn needs_initial_stats(current_max_health: f32, target: Stats) -> bool {
    (current_max_health - target.max_health).abs() > 0.01
}

pub fn should_release_persistence(has_outbreak_or_home: bool, has_standing_hives: bool) -> bool {
    has_outbreak_or_home && !has_standing_hives
}
