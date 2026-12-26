//! RAIDS R9: world-generated raider camps (`CampWalkAI.java`, GPL-3.0; see NOTICE).
//!
//! Camp raiders spawn from world-gen spawners with base stats and tier-0 gear, have no ties to any
//! colony raid, and stroll inside a ±10 x ±5 box around their spawn point every 30 s when idle.
//! Pure: no engine type.

use super::body::Rng;
use super::raids::{RAIDERS, Spawn, raider_id};
use super::{Pos, Vec3};

/// Ticks between camp strolls (30 s, `CampWalkAI`).
pub const STROLL_INTERVAL: u64 = 600;
/// Horizontal half-extent of the camp stroll box (`CampWalkAI`).
pub const BOX_XZ: i32 = 10;
/// Vertical half-extent of the camp stroll box (`CampWalkAI`).
pub const BOX_Y: i32 = 5;
/// Walk speed for camp strolls (`CampWalkAI`).
pub const STROLL_SPEED: f64 = 0.6;
/// Safety cap (ticks) for a single camp stroll leg before stopping navigation.
pub const WALK_TIMEOUT: u64 = 200;
/// Distance at which a camp raider is considered to have reached its stroll target.
pub const ARRIVE_DIST: f64 = 1.5;

/// Base stats and gear inputs for world-gen camp raiders (20 base health, base tier 0 gear, no raid ties).
pub const CAMP_LEVEL: u32 = 400;
pub const CAMP_DIFF_MOD: f64 = 1.0;
pub const CAMP_TIER: u8 = 0;

/// Per-entity camp stroll anchor and cooldown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampHome {
    pub origin: Pos,
    pub next_tick: u64,
}

impl CampHome {
    pub fn new(origin: Pos) -> CampHome {
        CampHome { origin, next_tick: 0 }
    }

    /// Advances the 30-second cooldown and picks the next stroll target inside the ±10 x ±5 box.
    pub fn step(&mut self, now: u64, rng: &mut Rng) -> Option<Pos> {
        if now < self.next_tick {
            return None;
        }
        self.next_tick = now.saturating_add(STROLL_INTERVAL);
        Some(pick_target(self.origin, rng))
    }
}

/// The inclusive `(min, max)` corners of a camp raider's stroll box around `origin`.
pub fn box_bounds(origin: Pos) -> (Pos, Pos) {
    (
        [origin[0] - BOX_XZ, origin[1] - BOX_Y, origin[2] - BOX_XZ],
        [origin[0] + BOX_XZ, origin[1] + BOX_Y, origin[2] + BOX_XZ],
    )
}

/// Whether `p` lies inside the inclusive ±10 x ±5 box around `origin`.
pub fn in_box(origin: Pos, p: Pos) -> bool {
    (p[0] - origin[0]).abs() <= BOX_XZ
        && (p[1] - origin[1]).abs() <= BOX_Y
        && (p[2] - origin[2]).abs() <= BOX_XZ
}

/// Picks a uniformly distributed block position inside `origin ± [10, 5, 10]`.
pub fn pick_target(origin: Pos, rng: &mut Rng) -> Pos {
    let span_xz = (2 * BOX_XZ + 1) as u64;
    let span_y = (2 * BOX_Y + 1) as u64;
    let dx = (rng.next_u64() % span_xz) as i32 - BOX_XZ;
    let dy = (rng.next_u64() % span_y) as i32 - BOX_Y;
    let dz = (rng.next_u64() % span_xz) as i32 - BOX_XZ;
    [origin[0] + dx, origin[1] + dy, origin[2] + dz]
}

/// Whether a raider should begin a camp stroll now.
///
/// Only world-gen camp raiders with no active raid order, no combat target, and no recent hit
/// stroll, and only once their 30-second cooldown has elapsed.
pub fn should_stroll(
    has_raid_order: bool,
    is_camp_raider: bool,
    has_target: bool,
    hurt: bool,
    now: u64,
    next_tick: u64,
) -> bool {
    is_camp_raider && !has_raid_order && !has_target && !hurt && now >= next_tick
}

/// Whether an in-progress camp stroll should keep walking toward `target`.
pub fn keep_strolling(
    has_raid_order: bool,
    has_target: bool,
    hurt: bool,
    at: Vec3,
    target: Pos,
    elapsed: u64,
) -> bool {
    if has_raid_order || has_target || hurt || elapsed >= WALK_TIMEOUT {
        return false;
    }
    let dx = at[0] - (f64::from(target[0]) + 0.5);
    let dy = at[1] - f64::from(target[1]);
    let dz = at[2] - (f64::from(target[2]) + 0.5);
    (dx * dx + dy * dy + dz * dz).sqrt() > ARRIVE_DIST
}

/// The spawn parameters for a spawner-born world-gen camp raider (no raid ties, tier 0).
pub fn camp_spawn(kind: &'static str, at: Vec3) -> Spawn {
    Spawn {
        kind,
        at,
        level: CAMP_LEVEL,
        diff_mod: CAMP_DIFF_MOD,
        tier: CAMP_TIER,
        elite: false,
        rider: None,
    }
}

/// Maps a MineColonies camp spawner mob id (`minecolonies:camp<id>`) to its Foundry raider type.
pub fn spawner_raider(minecolonies_id: &str) -> Option<&'static str> {
    let path = minecolonies_id.strip_prefix("minecolonies:")?;
    let name = path.strip_prefix("camp").unwrap_or(path);
    let full = format!("foundry_settlements:{name}");
    raider_id(&full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::raiders;

    #[test]
    fn box_bounds_are_plus_minus_10_xz_and_5_y() {
        let origin = [100, 64, -50];
        let (min, max) = box_bounds(origin);
        assert_eq!(min, [90, 59, -60]);
        assert_eq!(max, [110, 69, -40]);
        assert!(in_box(origin, min));
        assert!(in_box(origin, max));
        assert!(in_box(origin, origin));
        assert!(!in_box(origin, [111, 64, -50]));
        assert!(!in_box(origin, [100, 70, -50]));
        assert!(!in_box(origin, [100, 64, -61]));
    }

    #[test]
    fn stroll_picks_inside_box_every_30_seconds() {
        let origin = [12, 70, -8];
        let mut home = CampHome::new(origin);
        let mut rng = Rng::new(0xC499_A1);

        let first = home.step(100, &mut rng).expect("first stroll fires immediately");
        assert!(in_box(origin, first));
        assert_eq!(home.next_tick, 700);
        assert_eq!(home.step(699, &mut rng), None, "waits full 600 ticks (30 s)");

        let second = home.step(700, &mut rng).expect("fires at +600 ticks");
        assert!(in_box(origin, second));
        assert_eq!(home.next_tick, 1300);

        for i in 0..200 {
            let p = pick_target(origin, &mut rng);
            assert!(in_box(origin, p), "sample {i} out of box: {p:?}");
        }
    }

    #[test]
    fn stroll_yields_to_raid_orders_combat_targets_and_hits() {
        assert!(should_stroll(false, true, false, false, 600, 600));
        assert!(!should_stroll(false, false, false, false, 600, 600), "non-camp raiders never use CampWalkAI");
        assert!(!should_stroll(true, true, false, false, 600, 600), "raid order preempts camp stroll");
        assert!(!should_stroll(false, true, true, false, 600, 600), "combat target preempts camp stroll");
        assert!(!should_stroll(false, true, false, true, 600, 600), "being hurt preempts camp stroll");
        assert!(!should_stroll(false, true, false, false, 599, 600), "respects 30 s cooldown");
    }

    #[test]
    fn keep_strolling_stops_on_arrival_timeout_combat_or_raid_order() {
        let target = [10, 64, 10];
        let far = [2.5, 64.0, 2.5];
        let arrived = [10.5, 64.0, 10.5];
        assert!(keep_strolling(false, false, false, far, target, 10));
        assert!(!keep_strolling(false, false, false, arrived, target, 10), "stops on arrival");
        assert!(!keep_strolling(false, false, false, far, target, WALK_TIMEOUT), "stops on timeout");
        assert!(!keep_strolling(true, false, false, far, target, 10), "stops on raid order");
        assert!(!keep_strolling(false, true, false, far, target, 10), "stops on combat target");
        assert!(!keep_strolling(false, false, true, far, target, 10), "stops when hurt");
    }

    #[test]
    fn camp_spawn_uses_base_tier_and_standard_stats() {
        let s = camp_spawn("foundry_settlements:barbarian", [1.5, 64.0, 2.5]);
        assert_eq!(s.tier, 0);
        assert!(!s.elite);
        assert!(s.rider.is_none());
        let st = raiders::stats(s.kind, s.level, s.diff_mod, s.elite).expect("raider stats");
        assert_eq!(st.health, 20.0);
        assert_eq!(st.armour, 1.0);
        assert_eq!(st.damage, 3.0);
        let loadout = raiders::loadout(s.kind, s.tier, false);
        assert_eq!(loadout.hand.map(|h| h.item), Some("minecraft:stone_axe"));
        assert!(loadout.armour.iter().all(Option::is_none));
    }

    #[test]
    fn spawner_map_covers_all_fifteen_raiders_with_en_and_de_lang() {
        let root = env!("CARGO_MANIFEST_DIR");
        let en: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{root}/assets/foundry_settlements/lang/en_us.json")).unwrap(),
        )
        .unwrap();
        let de: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{root}/assets/foundry_settlements/lang/de_de.json")).unwrap(),
        )
        .unwrap();

        for (kind, ..) in RAIDERS.into_iter().filter(|r| !crate::core::mobs::constructs::is_construct(r.0)) {
            let short = kind.strip_prefix("foundry_settlements:").unwrap();
            let mc = format!("minecolonies:camp{short}");
            assert_eq!(spawner_raider(&mc), Some(kind), "{mc}");
            let key = format!("entity.foundry_settlements.{short}");
            assert!(en.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "missing en_us {key}");
            assert!(de.get(&key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "missing de_de {key}");
        }
        assert_eq!(spawner_raider("minecraft:zombie"), None);
        assert_eq!(spawner_raider("minecolonies:campdrownedpirate"), None);
    }

    #[test]
    fn import_worldgen_raiders_map_holds_all_fifteen_foundry_raiders() {
        let script = std::fs::read_to_string(format!("{}/tools/import_worldgen.py", env!("CARGO_MANIFEST_DIR"))).unwrap();
        for (kind, ..) in RAIDERS.into_iter().filter(|r| !crate::core::mobs::constructs::is_construct(r.0)) {
            let short = kind.strip_prefix("foundry_settlements:").unwrap();
            let needle = format!("\"{short}\": f\"{{NS}}:{short}\"");
            assert!(script.contains(&needle), "tools/import_worldgen.py missing {needle}");
        }
    }
}
