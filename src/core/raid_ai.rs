//! B-downed, pure part: raider morale and flight, and the kidnapper's rules. The groups are saved in
//! the camp; handles are runtime, so on load the wiring lane re-resolves members and calls
//! [`RaidAi::prune`].

use super::body::Rng;
use super::Vec3;
use serde::{Deserialize, Serialize};

/// Raiders flee once this share of their group is downed or dead (rolled per group).
pub const FLEE_AT_MIN: f32 = 0.40;
pub const FLEE_AT_MAX: f32 = 0.70;
/// Raiders flee after attacking this long (10 to 15 Foundry hours), rolled per group.
pub const FLEE_AFTER_MIN: u64 = 10_000;
pub const FLEE_AFTER_MAX: u64 = 15_000;
/// A fleeing raider picks up a downed ally within this many blocks.
pub const PICKUP_RADIUS: f64 = 12.0;
/// A fleeing raider within this many blocks of a stockpile takes up to `LOOT_STACKS` stacks.
pub const LOOT_RADIUS: f64 = 20.0;
pub const LOOT_STACKS: usize = 2;
/// A fleeing raider despawns within `EDGE_REACH` blocks of its exit or `DESPAWN_DIST` from the camp.
pub const EDGE_REACH: f64 = 3.0;
pub const DESPAWN_DIST: f64 = 160.0;
/// A kidnapper looks for a downed colonist within this range; no defender may be within
/// `KIDNAP_DEFENDER_RADIUS` of the target; it picks up at `KIDNAP_PICKUP` blocks.
pub const KIDNAP_SEEK: f64 = 40.0;
pub const KIDNAP_DEFENDER_RADIUS: f64 = 6.0;
pub const KIDNAP_PICKUP: f64 = 2.0;

/// One raiding party (or a refugee's pursuers).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RaidGroup {
    pub id: u32,
    pub faction: u8,
    /// Runtime entity handles of the live members.
    #[serde(default)]
    pub members: Vec<u64>,
    pub start_len: usize,
    /// 0.40..=0.70.
    pub flee_at: f32,
    /// 10_000..=15_000 ticks.
    pub flee_after: u64,
    pub started: u64,
    #[serde(default)]
    pub fleeing: bool,
    /// Members that are kidnappers.
    #[serde(default)]
    pub kidnappers: Vec<u64>,
    #[serde(default)]
    pub loot: Vec<(String, u32)>,
}

/// Whether the group breaks off: `lost / start_len >= flee_at`, or `flee_after` ticks have passed.
pub fn flee_now(group: &RaidGroup, downed: usize, dead: usize, now: u64) -> bool {
    if group.fleeing {
        return true;
    }
    let lost_share = if group.start_len == 0 { 1.0 } else { (downed + dead) as f32 / group.start_len as f32 };
    lost_share >= group.flee_at || now.saturating_sub(group.started) >= group.flee_after
}

/// The nearest downed ally within [`PICKUP_RADIUS`] of `me` (handle).
pub fn downed_ally_to_carry(me: Vec3, downed: &[(u64, Vec3)]) -> Option<u64> {
    downed
        .iter()
        .map(|(h, p)| (*h, dist(me, *p)))
        .filter(|(_, d)| *d <= PICKUP_RADIUS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// How many stacks a fleeing raider takes from a stockpile `d` blocks away (0 when out of reach).
pub fn loot_stacks(d: f64, available: usize) -> usize {
    if d <= LOOT_RADIUS {
        available.min(LOOT_STACKS)
    } else {
        0
    }
}

/// Whether a fleeing raider is gone: at the edge spot, or far from the camp.
pub fn leaves_map(dist_to_edge: f64, dist_to_camp: f64) -> bool {
    dist_to_edge <= EDGE_REACH || dist_to_camp >= DESPAWN_DIST
}

/// Whether a kidnapper may pick the target up: no non-downed colonist or guard (distances given)
/// within [`KIDNAP_DEFENDER_RADIUS`] of it.
pub fn kidnap_clear(defender_dists: &[f64]) -> bool {
    defender_dists.iter().all(|d| *d > KIDNAP_DEFENDER_RADIUS)
}

/// Whether a kidnapper at `d` blocks from a clear target picks it up now.
pub fn kidnap_reached(d: f64) -> bool {
    d <= KIDNAP_PICKUP
}

/// The groups of the camp (saved).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RaidAi {
    #[serde(default)]
    pub groups: Vec<RaidGroup>,
    /// RAIDS R4: the downed, the looters and the death rolls.
    #[serde(default)]
    pub fates: super::raid_fate::Fates,
    // RAIDS-R4B: torch carriers and fire archers.
    #[serde(default)]
    pub fire: super::raid_fire_units::RaidFire,
    /// GEAR: raiders turned on their own, and those with a launcher.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frenzied: Vec<super::utility_gear::Frenzy>,
    #[serde(default)]
    pub rockets: super::utility_gear::Rocketeers,
}

impl RaidAi {
    /// Registers a spawned party: rolls its flee threshold, its timer and its kidnappers from `seed`.
    pub fn register(&mut self, id: u32, faction: u8, handles: Vec<u64>, now: u64, seed: u64) -> &RaidGroup {
        let mut rng = Rng::new(seed ^ ((id as u64) << 32 | faction as u64));
        let flee_at = FLEE_AT_MIN + rng.f32() * (FLEE_AT_MAX - FLEE_AT_MIN);
        let flee_after = FLEE_AFTER_MIN + rng.next_u64() % (FLEE_AFTER_MAX - FLEE_AFTER_MIN + 1);
        let kidnappers = if faction_kidnaps(faction) { handles.iter().copied().filter(|_| rng.chance(super::downed_fate::KIDNAP_CHANCE)).collect() } else { Vec::new() };
        self.groups.push(RaidGroup {
            id,
            faction,
            start_len: handles.len(),
            members: handles,
            flee_at: flee_at.clamp(FLEE_AT_MIN, FLEE_AT_MAX),
            flee_after,
            started: now,
            fleeing: false,
            kidnappers,
            loot: Vec::new(),
        });
        self.groups.last().expect("just pushed")
    }

    /// Drops members `alive` does not know and groups left with none.
    pub fn prune(&mut self, alive: impl Fn(u64) -> bool) {
        for g in &mut self.groups {
            g.members.retain(|h| alive(*h));
            g.kidnappers.retain(|h| alive(*h));
        }
        self.groups.retain(|g| !g.members.is_empty());
    }

    /// Updates every group's `fleeing` from its losses: `status(handle)` says whether a member is
    /// downed. Members not alive count as dead (`start_len - live members`).
    pub fn update(&mut self, now: u64, downed: impl Fn(u64) -> bool) {
        for g in &mut self.groups {
            let dead = g.start_len.saturating_sub(g.members.len());
            let down = g.members.iter().filter(|h| downed(**h)).count();
            if flee_now(g, down, dead, now) {
                g.fleeing = true;
            }
        }
    }
}

/// Every faction's raiders can kidnap (the hook exists for factions that must not).
fn faction_kidnaps(_faction: u8) -> bool {
    true
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

