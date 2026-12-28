//! KIDNAP K7a: guarded prison outpost placement, captive holding, rescue, expiry, and block restore (`specs/KIDNAP.md` §6.2).

use super::camp::Camp;
use super::captivity::{self, HOURS_PER_DAY, PURPOSE_OUTPOST_BEARING};
use super::claims::Claim;
use super::kidnap::{
    self, CaptiveState, DeathCause, FLAG_OUTPOST_RESCUE, FLAG_RUMOUR_USED, FLAG_SLEEPER, FLAG_SPIED,
    KidnappedRecord, News, NewsKind, Reveal,
};
use super::markers;
use super::permissions::Action;
use super::raid_run;
use super::raids::{self, Culture, Role, Spawn};
use super::rules::Rules;
use super::sites::{self, SiteKey};
use super::{BlockView, Line, Pos, Vec3, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

pub const RUINS_CAP: usize = 12;
pub const RUINS_BLOCKS_CAP: usize = 256;

/// Outpost distance band from the town hall (`KIDNAP.md` §6.2).
pub const OUTPOST_MIN_DIST: i32 = 200;
pub const OUTPOST_MAX_DIST: i32 = 400;
/// Search radius for an S1 seed candidate owned by the captor faction.
pub const SEED_REACH: i32 = 2048;
/// Distance within which a player triggers outpost construction (and holds off expiry).
pub const BUILD_RADIUS: f64 = 128.0;
/// Maximum allowed vertical slope across the outpost footprint.
pub const MAX_SLOPE: i32 = 4;
/// Number of 30-degree bearing steps tried when avoiding claims, water, or steep ground.
pub const BEARING_TRIES: usize = 12;
/// Maximum outpost guard count (`KIDNAP.md` §6.2).
pub const MAX_GUARDS: u8 = 16;
/// Distance beyond which an escorted captive falls behind and travels unseen.
pub const ESCORT_LAG_RADIUS: f64 = 48.0;
/// Blocks per captive hour when an escorted captive travels home unseen.
pub const TRAVEL_BLOCKS_PER_HOUR: f64 = 50.0;
/// Walking speed of an escorted captive following their rescuer.
const ESCORT_FOLLOW_SPEED: f64 = 1.15;
/// Half-width of the 9x9 outpost footprint.
const HALF: i32 = 4;
/// Offset of the cage interior relative to the outpost origin.
const CAGE_INTERIOR: Pos = [-2, 0, 2];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedBlock {
    pub pos: Pos,
    pub block: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub placed: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruins {
    pub origin: Pos,
    pub blocks: Vec<SavedBlock>,
}

/// Persisted state of a built outpost (or active escorted captive) so reloads never duplicate
/// or revive guards and blocks restore cleanly when the outpost ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutpostSite {
    pub record_id: u32,
    pub origin: Pos,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<SavedBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captive_entity: Option<u128>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guard_entities: Vec<u128>,
}

/// Deferred hook events for outpost entities (applied on the next tick when `STATE` is free).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Joined { entity: u32 },
    GuardDied { uuid: u128 },
    CaptiveDied { uuid: u128 },
}

/// Guard count for a captive of `level`: `captive_outpost_guards + level/4`, clamped to `1..=16`.
pub fn guard_count(rules: &Rules, level: u32) -> u8 {
    let base = rules.captive_outpost_guards.max(1) as u32;
    base.saturating_add(level / 4).min(u32::from(MAX_GUARDS)) as u8
}

/// Bearing from `origin` toward the nearest S1 seed candidate owned by `faction` within 2048 blocks,
/// or a deterministic fallback roll if none is found. Candidates are never probed.
pub fn outpost_bearing(
    origin: Pos,
    faction: u8,
    world_seed: u64,
    camp_seed: u64,
    record_id: u32,
    since: u64,
    inhabited_percent: i32,
) -> f64 {
    for key in sites::near(world_seed as i64, origin, SEED_REACH) {
        let SiteKey::Seed { set, cx, cz } = key else { continue };
        let Some(owner) = sites::owner(world_seed, set, cx, cz, "", inhabited_percent) else {
            continue;
        };
        if owner.slot() == faction {
            let [tx, tz] = sites::centre([cx, cz]);
            let dx = f64::from(tx - origin[0]);
            let dz = f64::from(tz - origin[2]);
            if dx.abs() > 0.5 || dz.abs() > 0.5 {
                return dz.atan2(dx);
            }
        }
    }
    let mut rng = captivity::roll(world_seed, camp_seed, record_id, since, PURPOSE_OUTPOST_BEARING, 0);
    let frac = (rng.next_u64() % 3600) as f64 / 3600.0;
    frac * TAU
}

/// Deterministic distance in `OUTPOST_MIN_DIST..=OUTPOST_MAX_DIST`.
pub fn outpost_distance(world_seed: u64, camp_seed: u64, record_id: u32, since: u64) -> i32 {
    let mut rng = captivity::roll(world_seed, camp_seed, record_id, since, PURPOSE_OUTPOST_BEARING, 1);
    let span = (OUTPOST_MAX_DIST - OUTPOST_MIN_DIST + 1) as u64;
    OUTPOST_MIN_DIST + (rng.next_u64() % span) as i32
}

fn spot_along(origin: Pos, angle: f64, dist: i32) -> Pos {
    let x = origin[0] + (f64::from(dist) * angle.cos()).round() as i32;
    let z = origin[2] + (f64::from(dist) * angle.sin()).round() as i32;
    [x, origin[1], z]
}

/// Picks a deterministic outpost spot 200..=400 blocks from the town hall, outside every claim
/// (checked via `in_any_claim`).
pub(crate) fn pick_spot_for(
    camp: &Camp,
    faction: u8,
    id: u32,
    since: u64,
    world_seed: u64,
    in_any_claim: impl Fn(Pos) -> bool,
) -> Option<Pos> {
    let origin = camp.hall.unwrap_or(camp.center);
    let base_angle = outpost_bearing(
        origin,
        faction,
        world_seed,
        camp.seed(),
        id,
        since,
        camp.rt.rules.faction_inhabited_percent,
    );
    let base_dist = outpost_distance(world_seed, camp.seed(), id, since);
    for step in 0..BEARING_TRIES {
        let angle = base_angle + (step as f64) * (PI / 6.0);
        let p = spot_along(origin, angle, base_dist);
        if !in_any_claim(p) {
            return Some(p);
        }
    }
    // Fallback: try stepping outward up to OUTPOST_MAX_DIST if all bearings at base_dist hit claims.
    for d in (OUTPOST_MIN_DIST..=OUTPOST_MAX_DIST).step_by(32) {
        for step in 0..BEARING_TRIES {
            let angle = base_angle + (step as f64) * (PI / 6.0);
            let p = spot_along(origin, angle, d);
            if !in_any_claim(p) {
                return Some(p);
            }
        }
    }
    None
}

/// Picks a deterministic outpost spot 200..=400 blocks from the town hall, outside every claim
/// (checked via `in_any_claim`).
pub fn pick_spot(
    camp: &Camp,
    record: &KidnappedRecord,
    world_seed: u64,
    in_any_claim: impl Fn(Pos) -> bool,
) -> Option<Pos> {
    pick_spot_for(camp, record.info.faction, record.info.record_id, record.info.since, world_seed, in_any_claim)
}

fn apply_reveal(camp: &mut Camp, idx: usize, pos: Pos) -> Pos {
    let rules = camp.rt.rules.clone();
    let rec = &mut camp.kidnapped[idx];
    let guards = guard_count(&rules, rec.colonist.level());
    let days = rules.captive_rumour_days.max(1) as u32;
    let until = rec.hours.saturating_add(days.saturating_mul(HOURS_PER_DAY));
    rec.demand = None;
    rec.rumour = None;
    rec.flags |= FLAG_RUMOUR_USED;
    rec.news = News { what: NewsKind::Alive, hour: rec.hours };
    rec.reveal = Some(Reveal {
        pos,
        until,
        named: true,
        guards,
        built: false,
        sleeper: false,
        spied: false,
        read: false,
    });
    let name = rec.info.name.clone();
    let faction = rec.info.faction;
    let origin = camp.hall.unwrap_or(camp.center);
    let dist = markers::distance_blocks(origin, pos);
    let dir = raid_run::direction(origin, pos);
    let who = kidnap::faction_title(camp, faction);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.captive_outpost_revealed",
        "%s hold %s at an outpost at %s %s (%s blocks %s, about %s guards, %s days left).",
        who,
        name,
        pos[0],
        pos[2],
        dist,
        dir,
        guards,
        days
    ));
    pos
}

/// Reveals an outpost immediately for `record_id` (pure variant without foreign-claim lookup;
/// checks the camp's own claim). Closes any open ransom demand.
pub fn reveal_now(camp: &mut Camp, record_id: u32, world_seed: u64) -> Result<Pos, Line> {
    let claim = Claim::of(camp);
    reveal_with_claim_check(camp, record_id, world_seed, |p| claim.holds(p))
}

/// Reveals an outpost immediately for `record_id`, checking both own and foreign claims via `w`.
pub fn reveal_record(camp: &mut Camp, w: &dyn World, record_id: u32) -> Result<Pos, Line> {
    let claim = Claim::of(camp);
    let center = camp.center;
    reveal_with_claim_check(camp, record_id, w.world_seed(), |p| claim.holds(p) || w.foreign_claim(p, center))
}

/// Debug command helper (`/foundry captive reveal <name>`): reveals an outpost by captive name.
pub fn reveal_by_name(camp: &mut Camp, w: &dyn World, name: &str) -> Result<(Pos, Line), Line> {
    let Some(idx) = captivity::find_record(camp, name) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", name));
    };
    let record_id = camp.kidnapped[idx].info.record_id;
    let cname = camp.kidnapped[idx].info.name.clone();
    let pos = reveal_record(camp, w, record_id)?;
    let guards = camp.kidnapped[idx].reveal.as_ref().map_or(0, |r| r.guards);
    let msg = line!(
        "message.foundry_settlements.captive_reveal_debug",
        "Outpost for %s revealed at %s %s (%s guards).",
        cname,
        pos[0],
        pos[2],
        guards
    );
    Ok((pos, msg))
}

pub(crate) fn reveal_with_claim_check(
    camp: &mut Camp,
    record_id: u32,
    world_seed: u64,
    in_any_claim: impl Fn(Pos) -> bool,
) -> Result<Pos, Line> {
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else {
        return Err(line!("error.foundry_settlements.ransom_unknown", "No captive named %s.", record_id));
    };
    let rec = &camp.kidnapped[idx];
    if rec.state != CaptiveState::Held {
        return Err(line!("error.foundry_settlements.ransom_not_held", "%s is not currently held.", rec.info.name.clone()));
    }
    if rec.reveal.is_some() {
        return Err(line!(
            "error.foundry_settlements.captive_already_revealed",
            "An outpost is already open for %s.",
            rec.info.name.clone()
        ));
    }
    let Some(pos) = pick_spot(camp, rec, world_seed, in_any_claim) else {
        return Err(line!(
            "error.foundry_settlements.captive_no_spot",
            "Could not find an unclaimed spot for the outpost."
        ));
    };
    Ok(apply_reveal(camp, idx, pos))
}

/// Natural blocks that an outpost may replace (`KIDNAP.md` §6.2: only air and replaceable natural blocks).
pub fn is_replaceable_natural(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:snow"
            | "minecraft:vine"
            | "minecraft:pale_hanging_moss"
            | "minecraft:pale_moss_carpet"
            | "minecraft:moss_carpet"
            | "minecraft:bush"
            | "minecraft:leaf_litter"
            | "minecraft:wildflowers"
            | "minecraft:pink_petals"
            | "minecraft:dandelion"
            | "minecraft:poppy"
            | "minecraft:blue_orchid"
            | "minecraft:allium"
            | "minecraft:azure_bluet"
            | "minecraft:red_tulip"
            | "minecraft:orange_tulip"
            | "minecraft:white_tulip"
            | "minecraft:pink_tulip"
            | "minecraft:oxeye_daisy"
            | "minecraft:cornflower"
            | "minecraft:lily_of_the_valley"
            | "minecraft:sunflower"
            | "minecraft:lilac"
            | "minecraft:rose_bush"
            | "minecraft:peony"
            | "minecraft:brown_mushroom"
            | "minecraft:red_mushroom"
            | "minecraft:sugar_cane"
    )
}

pub(crate) fn is_foliage(block_id: &str) -> bool {
    block_id.ends_with("_leaves")
}

/// Solid natural terrain that a camp digs out to level its site.
pub(crate) fn is_natural_ground(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:snow_block"
            | "minecraft:powder_snow"
            | "minecraft:moss_block"
            | "minecraft:pale_moss_block"
            | "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:rooted_dirt"
            | "minecraft:podzol"
            | "minecraft:mycelium"
            | "minecraft:mud"
            | "minecraft:sand"
            | "minecraft:red_sand"
            | "minecraft:gravel"
            | "minecraft:clay"
            | "minecraft:stone"
    )
}

/// Finds the ground surface `y` at `(x, z)` around `hint_y`. Returns `None` if unloaded or water.
fn surface_y(w: &dyn World, x: i32, z: i32, hint_y: i32) -> Option<i32> {
    if w.block([x, hint_y, z]) == BlockView::Unloaded {
        return None;
    }
    let top = (hint_y + 48).min(318);
    let bot = (hint_y - 48).max(-60);
    for y in (bot..=top).rev() {
        let ground = [x, y - 1, z];
        let at = [x, y, z];
        let above = [x, y + 1, z];
        if w.block(ground) == BlockView::Unloaded {
            return None;
        }
        if w.is_water(ground) || w.is_water(at) {
            return None;
        }
        let ground_solid = matches!(w.block(ground), BlockView::Block { ref id, .. } if !is_replaceable_natural(id) && !is_foliage(id));
        let at_free = w.block(at) == BlockView::Air
            || w.block_id(at).as_deref().is_some_and(is_replaceable_natural);
        let above_free = w.block(above) == BlockView::Air
            || w.block_id(above).as_deref().is_some_and(is_replaceable_natural);
        if ground_solid && at_free && above_free {
            return Some(y);
        }
    }
    None
}

/// Checks whether `(x, z)` is dry, loaded, and has slope <= `MAX_SLOPE` across the 9x9 footprint.
pub(crate) fn valid_surface(w: &dyn World, pos: Pos) -> Option<Pos> {
    let cy = surface_y(w, pos[0], pos[2], pos[1])?;
    let mut min_y = cy;
    let mut max_y = cy;
    for (dx, dz) in [(-HALF, -HALF), (HALF, -HALF), (-HALF, HALF), (HALF, HALF)] {
        let y = surface_y(w, pos[0] + dx, pos[2] + dz, cy)?;
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        if max_y - min_y > MAX_SLOPE {
            return None;
        }
    }
    Some([pos[0], cy, pos[2]])
}

/// Outpost block plan relative to `origin`: campfire, fence palisade with one opening,
/// watch post, iron-bars cage with fence gate, and two tents (~95 blocks, well under 256).
pub fn outpost_layout() -> Vec<(Pos, &'static str, Vec<(String, String)>)> {
    let mut out: Vec<(Pos, &'static str, Vec<(String, String)>)> = Vec::with_capacity(110);
    let plain = |dx, dy, dz, block: &'static str| ([dx, dy, dz], block, Vec::new());

    // 1. Central campfire.
    out.push(plain(0, 0, 0, "minecraft:campfire"));

    // 2. Fence palisade (9x9 perimeter) with one opening on the north side (dx == 0, dz == -4).
    for d in -HALF..=HALF {
        if d != 0 {
            out.push(plain(d, 0, -HALF, "minecraft:oak_fence"));
        }
        out.push(plain(d, 0, HALF, "minecraft:oak_fence"));
    }
    for d in (-HALF + 1)..HALF {
        out.push(plain(-HALF, 0, d, "minecraft:oak_fence"));
        out.push(plain(HALF, 0, d, "minecraft:oak_fence"));
    }
    // Corner posts with torches.
    for (cx, cz) in [(-HALF, -HALF), (HALF, -HALF), (-HALF, HALF), (HALF, HALF)] {
        out.push(plain(cx, 1, cz, "minecraft:oak_fence"));
        out.push(plain(cx, 2, cz, "minecraft:torch"));
    }

    // 3. Watch post at southeast corner (dx in 2..=3, dz in 2..=3).
    for (wx, wz) in [(2, 2), (3, 2), (2, 3), (3, 3)] {
        out.push(plain(wx, 0, wz, "minecraft:oak_fence"));
        out.push(plain(wx, 1, wz, "minecraft:oak_fence"));
        out.push(plain(wx, 2, wz, "minecraft:oak_planks"));
    }
    out.push(([2, 0, 1], "minecraft:ladder", vec![("facing".into(), "north".into())]));
    out.push(([2, 1, 1], "minecraft:ladder", vec![("facing".into(), "north".into())]));

    // 4. Iron-bars cage at southwest (dx in -3..=-1, dz in 1..=3; interior at [-2, 0..=1, 2])
    //    with a fence gate on the east face ([-1, 0, 2]).
    for dx in -3..=-1 {
        for dz in 1..=3 {
            let is_interior = dx == -2 && dz == 2;
            if !is_interior {
                if dx == -1 && dz == 2 {
                    out.push((
                        [dx, 0, dz],
                        "minecraft:oak_fence_gate",
                        vec![("facing".into(), "east".into())],
                    ));
                    out.push(plain(dx, 1, dz, "minecraft:iron_bars"));
                } else {
                    out.push(plain(dx, 0, dz, "minecraft:iron_bars"));
                    out.push(plain(dx, 1, dz, "minecraft:iron_bars"));
                }
            }
            out.push(plain(dx, 2, dz, "minecraft:iron_bars"));
        }
    }

    // 5. Two tents on the north half: northeast (dx in 2..=3, dz in -3..=-2) and northwest (dx in -3..=-2, dz in -3..=-2).
    for &(tx0, tx1) in &[(2, 3), (-3, -2)] {
        for tz in -3..=-2 {
            out.push(plain(tx0, 0, tz, "minecraft:white_wool"));
            out.push(plain(tx1, 0, tz, "minecraft:white_wool"));
            out.push(plain(tx0, 1, tz, "minecraft:red_wool"));
            out.push(plain(tx1, 1, tz, "minecraft:red_wool"));
        }
    }

    out
}

fn guard_kind(culture: Culture, index: u8, total: u8) -> &'static str {
    let role = if index == 0 && total >= 4 {
        Role::Chief
    } else if index % 2 == 1 {
        Role::Archer
    } else {
        Role::Melee
    };
    crate::core::raiders::kind_of(culture, role)
}

/// Beside the middle, preferring open 2-tall cells with solid ground below across all offsets.
fn guard_spawn_pos(w: &dyn World, origin: Pos, idx: u8) -> Vec3 {
    const OFFSETS: [[i32; 2]; 8] = [
        [0, -2],
        [2, 0],
        [-2, 0],
        [0, 2],
        [1, -2],
        [-1, -2],
        [1, 1],
        [-1, -1],
    ];
    let start = (idx as usize) % OFFSETS.len();
    let open = |p: Pos| w.block(p) == BlockView::Air || w.block(p).id().is_some_and(is_replaceable_natural);
    let cell = |off: [i32; 2], k: i32| [origin[0] + k * off[0], origin[1], origin[2] + k * off[1]];
    let candidates = (0..OFFSETS.len())
        .map(|j| OFFSETS[(start + j) % OFFSETS.len()])
        .flat_map(|off| [cell(off, 1), cell(off, 2)]);
    let at = candidates
        .clone()
        .find(|&p| open(p) && open([p[0], p[1] + 1, p[2]]) && !open([p[0], p[1] - 1, p[2]]))
        .or_else(|| candidates.clone().find(|&p| open(p) && open([p[0], p[1] + 1, p[2]])))
        .unwrap_or_else(|| cell(OFFSETS[start], 1));
    [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5]
}

pub(crate) fn move_blocks_to_ruins(camp: &mut Camp, origin: Pos, mut blocks: Vec<SavedBlock>) {
    if blocks.is_empty() {
        return;
    }
    blocks.truncate(RUINS_BLOCKS_CAP);
    camp.ruins.push(Ruins { origin, blocks });
    if camp.ruins.len() > RUINS_CAP {
        let excess = camp.ruins.len() - RUINS_CAP;
        camp.ruins.drain(0..excess);
    }
}

pub(crate) fn detach_site_to_ruins(camp: &mut Camp, record_id: u32) -> Option<OutpostSite> {
    let pos = camp.outpost_sites.iter().position(|s| s.record_id == record_id)?;
    let mut site = camp.outpost_sites.remove(pos);
    let blocks = std::mem::take(&mut site.blocks);
    move_blocks_to_ruins(camp, site.origin, blocks);
    Some(site)
}

/// Places `layout` at `origin` on air and natural ground only, never over a block entity; `level_fence` digs out
/// the rest of the fence line. Returns what stood there.
pub(crate) fn place_layout(
    w: &mut dyn World,
    origin: Pos,
    layout: Vec<(Pos, &'static str, Vec<(String, String)>)>,
    level_fence: bool,
) -> Vec<SavedBlock> {
    let mut saved: Vec<SavedBlock> = Vec::new();
    let mut plan = layout.clone();
    // The rest of the fence line (the opening, and ground rising above the fence) is dug out.
    for dx in -HALF..=HALF {
        for dz in -HALF..=HALF {
            if !level_fence || dx.abs().max(dz.abs()) != HALF {
                continue;
            }
            for dy in 0..=MAX_SLOPE {
                let off = [dx, dy, dz];
                if !layout.iter().any(|(o, ..)| *o == off) {
                    plan.push((off, "minecraft:air", Vec::new()));
                }
            }
        }
    }
    for (off, block, props) in plan {
        let p = [origin[0] + off[0], origin[1] + off[1], origin[2] + off[2]];
        if w.has_block_entity(p) {
            continue;
        }
        let Some((prev_block, prev_props)) = w.full_state(p) else {
            continue;
        };
        // Leaves and ground too: a camp under trees or in a slope otherwise has holes in its fence.
        let soft = block != "minecraft:air" && (is_replaceable_natural(&prev_block) || is_foliage(&prev_block));
        if !soft && !is_natural_ground(&prev_block) {
            continue;
        }
        if w.restore_block(p, block, &props) && saved.len() < RUINS_BLOCKS_CAP {
            saved.push(SavedBlock {
                pos: p,
                block: prev_block,
                props: prev_props,
                placed: block.to_owned(),
            });
        }
    }
    // Only once everything stands: a fence or bar joins the neighbours placed after it too.
    for sb in saved.iter().filter(|sb| super::joins_neighbours(&sb.placed)) {
        w.join_block(sb.pos);
    }
    saved
}

/// Spawns `want` guards of `faction`'s culture around `origin`; none on peaceful.
pub(crate) fn spawn_guards(camp: &Camp, w: &mut dyn World, site_id: u32, faction: u8, level: u32, want: u8, origin: Pos) -> Vec<u128> {
    let want_guards = if w.peaceful() { 0 } else { want };
    // Spawn guards of the captor's culture with `raid_mods` gear.
    let culture = raids::culture_of_faction(faction).unwrap_or(Culture::Barbarian);
    let mut guard_entities = Vec::with_capacity(usize::from(want_guards));
    for g in 0..want_guards {
        let spawn = Spawn {
            kind: guard_kind(culture, g, want_guards),
            at: guard_spawn_pos(&*w, origin, g),
            level,
            diff_mod: 1.0,
            tier: 0,
            elite: false,
            rider: None,
        };
        if let Some(uuid) = w.outpost_spawn_guard(camp.center, site_id, &spawn) {
            guard_entities.push(uuid);
        }
    }
    guard_entities
}

/// Places outpost blocks, guards, and captive entity at `origin`, returning the created `OutpostSite`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_site_blocks_and_guards(
    camp: &mut Camp,
    w: &mut dyn World,
    site_id: u32,
    faction: u8,
    level: u32,
    want_guards: u8,
    display_name: &str,
    downed: bool,
    origin: Pos,
) -> OutpostSite {
    let saved = place_layout(w, origin, outpost_layout(), true);
    let guard_entities = spawn_guards(camp, w, site_id, faction, level, want_guards, origin);

    // Spawn captive entity inside the cage.
    let cage_at = [
        f64::from(origin[0] + CAGE_INTERIOR[0]) + 0.5,
        f64::from(origin[1] + CAGE_INTERIOR[1]),
        f64::from(origin[2] + CAGE_INTERIOR[2]) + 0.5,
    ];
    let captive_entity = w.outpost_spawn_captive(camp.center, site_id, display_name, cage_at, downed);

    OutpostSite {
        record_id: site_id,
        origin,
        blocks: saved,
        captive_entity,
        guard_entities,
    }
}

/// Resolves a buildable dry, low-slope surface near `pos` (rotating bearing by 30 deg if needed).
/// Returns `Ok(surface)` when ready to build, `Err(Some(shifted))` if rotated to an unloaded chunk,
/// or `Err(None)` if unloaded / unsuitable.
pub(crate) fn find_build_surface(camp: &Camp, w: &dyn World, pos: Pos) -> Result<Pos, Option<Pos>> {
    if w.block(pos) == BlockView::Unloaded {
        return Err(None);
    }
    if let Some(surface) = valid_surface(w, pos) {
        return Ok(surface);
    }
    let origin = camp.hall.unwrap_or(camp.center);
    let dx = f64::from(pos[0] - origin[0]);
    let dz = f64::from(pos[2] - origin[2]);
    let dist = dx.hypot(dz).round().clamp(f64::from(OUTPOST_MIN_DIST), f64::from(OUTPOST_MAX_DIST)) as i32;
    let base_angle = dz.atan2(dx);
    let claim = Claim::of(camp);
    let mut dry_fallback: Option<Pos> = surface_y(w, pos[0], pos[2], pos[1]).map(|cy| [pos[0], cy, pos[2]]);
    for step in 1..BEARING_TRIES {
        let angle = base_angle + (step as f64) * (PI / 6.0);
        let cand = spot_along(origin, angle, dist);
        if claim.holds(cand) || w.foreign_claim(cand, camp.center) {
            continue;
        }
        if w.block(cand) == BlockView::Unloaded {
            return Err(Some(cand));
        }
        if let Some(surface) = valid_surface(w, cand) {
            return Ok(surface);
        }
        if dry_fallback.is_none() {
            if let Some(cy) = surface_y(w, cand[0], cand[2], cand[1]) {
                dry_fallback = Some([cand[0], cy, cand[2]]);
            }
        }
    }
    if dry_fallback.is_none() {
        // Every bearing at `dist` is ocean: widen the ring instead of retrying the same water forever.
        let mut radii: Vec<i32> = Vec::with_capacity(4);
        for alt in [dist - 32, dist + 32, dist - 64, dist + 64] {
            let alt = alt.clamp(OUTPOST_MIN_DIST, OUTPOST_MAX_DIST);
            if alt != dist && !radii.contains(&alt) {
                radii.push(alt);
            }
        }
        for alt_d in radii {
            for step in 0..BEARING_TRIES {
                let angle = base_angle + (step as f64) * (PI / 6.0);
                let cand = spot_along(origin, angle, alt_d);
                if claim.holds(cand) || w.foreign_claim(cand, camp.center) {
                    continue;
                }
                if w.block(cand) == BlockView::Unloaded {
                    return Err(Some(cand));
                }
                if let Some(surface) = valid_surface(w, cand) {
                    return Ok(surface);
                }
                if dry_fallback.is_none() {
                    if let Some(cy) = surface_y(w, cand[0], cand[2], cand[1]) {
                        dry_fallback = Some([cand[0], cy, cand[2]]);
                    }
                }
            }
        }
    }
    dry_fallback.ok_or(None)
}

fn build_outpost_at(camp: &mut Camp, w: &mut dyn World, idx: usize, origin: Pos) {
    let record_id = camp.kidnapped[idx].info.record_id;
    let faction = camp.kidnapped[idx].info.faction;
    let name = camp.kidnapped[idx].info.name.clone();
    let level = camp.kidnapped[idx].colonist.level();
    let downed = camp.kidnapped[idx].colonist.body.capacities().is_downed();
    let want_guards = camp.kidnapped[idx].reveal.as_ref().map_or(0, |r| r.guards);
    let site = build_site_blocks_and_guards(camp, w, record_id, faction, level, want_guards, &name, downed, origin);
    if let Some(rev) = camp.kidnapped[idx].reveal.as_mut() {
        rev.pos = origin;
        rev.built = true;
        rev.guards = if w.peaceful() { 0 } else { site.guard_entities.len() as u8 };
    }
    camp.outpost_sites.retain(|s| s.record_id != record_id);
    camp.outpost_sites.push(site);
}

fn try_build_revealed(camp: &mut Camp, w: &mut dyn World, idx: usize, now: u64) -> bool {
    let Some(rev) = camp.kidnapped[idx].reveal.clone() else { return false };
    if rev.built {
        return false;
    }
    if !w.player_within(rev.pos, BUILD_RADIUS) {
        return false;
    }
    // If the captive died of wounds before anyone reached the outpost, learn on arrival.
    if matches!(camp.kidnapped[idx].state, CaptiveState::Dead { .. }) {
        learn_dead_at_outpost(camp, w, idx, now);
        return true;
    }
    match find_build_surface(camp, w, rev.pos) {
        Ok(surface) => build_outpost_at(camp, w, idx, surface),
        Err(Some(shifted)) => {
            if let Some(r) = camp.kidnapped[idx].reveal.as_mut() {
                r.pos = shifted;
            }
        }
        Err(None) => {}
    }
    false
}

fn learn_dead_at_outpost(camp: &mut Camp, w: &mut dyn World, idx: usize, now: u64) {
    let record_id = camp.kidnapped[idx].info.record_id;
    let name = camp.kidnapped[idx].info.name.clone();
    let hour = camp.kidnapped[idx].hours;
    if let Some(site) = detach_site_to_ruins(camp, record_id) {
        for g in site.guard_entities {
            w.raider_remove(g);
        }
        if let Some(c) = site.captive_entity {
            w.guest_remove(c);
        }
    }
    camp.kidnapped[idx].reveal = None;
    camp.kidnapped[idx].news = News { what: NewsKind::Dead, hour };
    super::captive_thoughts::on_learned_death(camp, record_id, &name, now);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.captive_found_dead",
        "%s was found dead at the outpost.",
        name
    ));
    captivity::close_record(camp, idx, NewsKind::Dead, now);
}

/// Clears all living outpost guards when the world is on peaceful difficulty (`KIDNAP.md` §6.2).
pub fn clear_guards_if_peaceful(camp: &mut Camp, w: &mut dyn World) {
    if !w.peaceful() {
        return;
    }
    for site in &mut camp.outpost_sites {
        for g in site.guard_entities.drain(..) {
            w.raider_remove(g);
        }
    }
    for rec in &mut camp.kidnapped {
        if let Some(rev) = rec.reveal.as_mut() {
            if rev.built && rev.guards > 0 {
                rev.guards = 0;
            }
        }
    }
    for q in &mut camp.quests {
        if let Some(rev) = q.reveal.as_mut() {
            if rev.built && rev.guards > 0 {
                rev.guards = 0;
            }
        }
    }
}

/// Restores saved outpost blocks in `Camp.ruins` when their chunk is loaded, only where the
/// placed block is still present.
pub fn restore_ruins(camp: &mut Camp, w: &mut dyn World) {
    for ruin in &mut camp.ruins {
        ruin.blocks.retain(|sb| {
            let Some((current_id, _)) = w.full_state(sb.pos) else {
                // Chunk not loaded yet: keep waiting.
                return true;
            };
            if sb.placed.is_empty() || current_id == sb.placed {
                w.restore_block(sb.pos, &sb.block, &sb.props);
            }
            // Done whether restored or modified by player/world.
            false
        });
    }
    camp.ruins.retain(|r| !r.blocks.is_empty());
}

/// Player right-clicked an outpost captive entity (`KIDNAP.md` §6.2).
/// Requires `AccessHuts`, not spectator, and `guards == 0`.
pub fn try_free_captive(
    camp: &mut Camp,
    player: u128,
    is_spectator: bool,
    captive_uuid: u128,
) -> Result<(u32, Line), Line> {
    let Some(site_idx) = camp.outpost_sites.iter().position(|s| s.captive_entity == Some(captive_uuid)) else {
        return Err(line!("error.foundry_settlements.captive_not_found", "No captive is held here."));
    };
    let record_id = camp.outpost_sites[site_idx].record_id;
    let rec_idx = camp
        .kidnapped
        .iter()
        .position(|r| r.info.record_id == record_id && (r.reveal.is_some() || matches!(r.state, CaptiveState::Escorted { .. })));
    let Some(rec_idx) = rec_idx else {
        return super::captive_quests::try_free_quest_captive(camp, player, is_spectator, captive_uuid);
    };
    if is_spectator {
        return Err(line!("error.foundry_settlements.captive_spectator", "Spectators cannot free captives."));
    }
    if !camp.can(player, Action::AccessHuts) {
        return Err(line!(
            "error.foundry_settlements.captive_members_only",
            "Only colony members may free %s.",
            camp.kidnapped[rec_idx].info.name.clone()
        ));
    }
    let rec = &mut camp.kidnapped[rec_idx];
    if rec.state != CaptiveState::Held {
        return Err(line!(
            "error.foundry_settlements.captive_already_freed",
            "%s is already being escorted.",
            rec.info.name.clone()
        ));
    }
    let guards = rec.reveal.as_ref().map_or(0, |r| r.guards);
    if guards > 0 {
        return Err(line!(
            "error.foundry_settlements.captive_guarded",
            "Defeat the %s remaining guards before freeing %s.",
            guards,
            rec.info.name.clone()
        ));
    }
    if let Some(rev) = rec.reveal.take() {
        if rev.sleeper {
            rec.flags |= FLAG_SLEEPER;
        }
        if rev.spied {
            rec.flags |= FLAG_SPIED;
        }
    }
    rec.state = CaptiveState::Escorted { player };
    rec.state_hour = rec.hours;
    rec.flags |= FLAG_OUTPOST_RESCUE;
    let name = rec.info.name.clone();
    // Move outpost blocks into `Camp.ruins` for cleanup, keeping `captive_entity` in `outpost_sites`
    // while escorted so it is never treated as stale and its look stays synced.
    let origin = camp.outpost_sites[site_idx].origin;
    let blocks = std::mem::take(&mut camp.outpost_sites[site_idx].blocks);
    camp.outpost_sites[site_idx].guard_entities.clear();
    move_blocks_to_ruins(camp, origin, blocks);
    let msg = line!(
        "message.foundry_settlements.captive_freed_escort",
        "%s has been freed and is following you home.",
        name
    );
    camp.rt.jail.notes.push(msg.clone());
    Ok((record_id, msg))
}

fn finish_escort_arrival(camp: &mut Camp, w: &mut dyn World, idx: usize, captive_uuid: Option<u128>, now: u64) -> bool {
    if idx >= camp.kidnapped.len() {
        return false;
    }
    let record_id = camp.kidnapped[idx].info.record_id;
    let name = camp.kidnapped[idx].info.name.clone();
    let from_outpost = (camp.kidnapped[idx].flags & FLAG_OUTPOST_RESCUE) != 0;
    // Reuse the loaded escorted entity directly if present; otherwise fall back to `restore_home`.
    let Some(uuid) = captive_uuid.filter(|&u| w.guest_pos(u).is_some()) else {
        camp.outpost_sites.retain(|s| s.record_id != record_id);
        return captivity::restore_home(camp, w, idx, now);
    };
    camp.outpost_sites.retain(|s| s.record_id != record_id);
    w.outpost_clear_tags(uuid);
    w.outpost_set_captive_free(uuid, true);
    let rec = camp.kidnapped.remove(idx);
    let faction = rec.info.faction;
    let flags = rec.flags;
    let mut restored = rec.colonist;
    restored.uuid = uuid;
    restored.look_uuid = Some(rec.look);
    let jailed = super::rumour::apply_arrival(camp, w, &mut restored, faction, flags, now);
    let cid = restored.id;
    camp.next_id = camp.next_id.max(cid.0 + 1);
    camp.colonists.push(restored);
    camp.rt.downed_seen = false;
    super::captive_thoughts::on_home(camp, cid, now, from_outpost);
    let note = if jailed {
        line!("message.foundry_settlements.captive_arrived_jailed", "%s was brought home and placed in a cell.", name)
    } else {
        line!("message.foundry_settlements.captive_came_home", "%s came home.", name)
    };
    camp.rt.jail.notes.push(note);
    true
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn dist3(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Runs every 20 ticks (`kidnap::tick`): handles peaceful guard cleanup and escorted captive
/// follow, claim arrival, and lag/unload/logout fallback to unseen travel.
pub fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    clear_guards_if_peaceful(camp, w);
    let claim = Claim::of(camp);
    let home = camp.hall.unwrap_or(camp.center);
    let mut i = 0;
    while i < camp.kidnapped.len() {
        let CaptiveState::Escorted { player } = camp.kidnapped[i].state else {
            i += 1;
            continue;
        };
        let record_id = camp.kidnapped[i].info.record_id;
        let site_info = camp
            .outpost_sites
            .iter()
            .find(|s| s.record_id == record_id)
            .map(|s| (s.origin, s.captive_entity));
        let captive_uuid = site_info.and_then(|(_, u)| u);
        let cpos = captive_uuid.and_then(|u| w.guest_pos(u));
        // Entering the claim restores the captive once.
        if let Some(cp) = cpos {
            if claim.holds(block_of(cp)) {
                if finish_escort_arrival(camp, w, i, captive_uuid, now) {
                    continue;
                }
            }
        }
        let downed = camp.kidnapped[i].colonist.body.capacities().is_downed();
        let ppos = w.player_pos(player);
        let close = match (cpos, ppos) {
            (Some(cp), Some(pp)) if !downed => dist3(cp, pp) <= ESCORT_LAG_RADIUS,
            _ => false,
        };
        if close {
            if let (Some(u), Some(pp)) = (captive_uuid, ppos) {
                w.guest_walk(u, block_of(pp), ESCORT_FOLLOW_SPEED);
            }
            i += 1;
        } else {
            // Fell >48 blocks behind, unloaded, downed, or player left/logged out: travel unseen.
            let from = cpos.map(block_of).or_else(|| site_info.map(|(o, _)| o)).unwrap_or(home);
            let dist_blocks = f64::from(markers::distance_blocks(from, home));
            let travel_hours = ((dist_blocks / TRAVEL_BLOCKS_PER_HOUR).ceil() as u32).max(1);
            let arrives = camp.kidnapped[i].hours.saturating_add(travel_hours);
            let hours_now = camp.kidnapped[i].hours;
            camp.kidnapped[i].state = CaptiveState::Escaping { arrives, safe: true };
            camp.kidnapped[i].state_hour = hours_now;
            if let Some(u) = captive_uuid {
                w.guest_remove(u);
            }
            camp.outpost_sites.retain(|s| s.record_id != record_id);
            let name = camp.kidnapped[i].info.name.clone();
            camp.rt.jail.notes.push(line!(
                "message.foundry_settlements.captive_travel_unseen",
                "%s fell behind and is making their own way home.",
                name
            ));
            i += 1;
        }
    }
}

/// Runs on the 200-tick social pass (`captivity::social_pass`): builds revealed outposts when a
/// player approaches within 128 blocks, expires past-deadline outposts (unless a player is within
/// 128 of a built one), clears guards on peaceful, and restores `Camp.ruins` blocks.
pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64) {
    clear_guards_if_peaceful(camp, w);
    let mut i = 0;
    while i < camp.kidnapped.len() {
        let Some(rev) = camp.kidnapped[i].reveal.clone() else {
            i += 1;
            continue;
        };
        // Check expiry first: a reached outpost does not expire while a player is within 128.
        if camp.kidnapped[i].hours >= rev.until {
            if !(rev.built && w.player_within(rev.pos, BUILD_RADIUS)) {
                let record_id = camp.kidnapped[i].info.record_id;
                let name = camp.kidnapped[i].info.name.clone();
                let hour = camp.kidnapped[i].hours;
                if let Some(site) = detach_site_to_ruins(camp, record_id) {
                    for g in site.guard_entities {
                        w.raider_remove(g);
                    }
                    if let Some(c) = site.captive_entity {
                        w.guest_remove(c);
                    }
                }
                camp.kidnapped[i].reveal = None;
                camp.kidnapped[i].news = News { what: NewsKind::Unknown, hour };
                camp.rt.jail.notes.push(line!(
                    "message.foundry_settlements.captive_outpost_moved",
                    "The captors moved %s.",
                    name
                ));
                i += 1;
                continue;
            }
        }
        // Built outpost whose captive died of wounds: learn on arrival.
        if rev.built && matches!(camp.kidnapped[i].state, CaptiveState::Dead { .. }) && w.player_within(rev.pos, BUILD_RADIUS) {
            learn_dead_at_outpost(camp, w, i, now);
            continue;
        }
        // Build when a player approaches within 128 blocks.
        if !rev.built && try_build_revealed(camp, w, i, now) {
            continue;
        }
        i += 1;
    }
    restore_ruins(camp, w);
}

/// Handles a guard entity's death: removes its UUID and updates `Reveal.guards`.
/// Returns `true` if `camp` owned this guard.
pub fn on_guard_died(camp: &mut Camp, guard_uuid: u128) -> bool {
    for site in &mut camp.outpost_sites {
        let before = site.guard_entities.len();
        site.guard_entities.retain(|&u| u != guard_uuid);
        if site.guard_entities.len() != before {
            let rid = site.record_id;
            let remaining = site.guard_entities.len() as u8;
            if let Some(rec) = camp.kidnapped.iter_mut().find(|r| r.info.record_id == rid) {
                if let Some(rev) = rec.reveal.as_mut() {
                    rev.guards = remaining;
                }
            }
            super::captive_quests::on_guard_died(camp, rid, remaining);
            return true;
        }
    }
    false
}

/// Handles an outpost or escorted captive entity's death: sets `Dead { Outpost }`, learned,
/// cleans up the outpost into `Camp.ruins`, and closes the record.
/// Returns `true` if `camp` owned this captive entity.
pub fn on_captive_died(camp: &mut Camp, captive_uuid: u128, now: u64) -> bool {
    let Some(site_pos) = camp.outpost_sites.iter().position(|s| s.captive_entity == Some(captive_uuid)) else {
        return false;
    };
    let record_id = camp.outpost_sites[site_pos].record_id;
    if super::captive_quests::on_captive_died(camp, record_id, now) {
        return true;
    }
    let _ = detach_site_to_ruins(camp, record_id);
    let Some(rec_idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else {
        return true;
    };
    let name = camp.kidnapped[rec_idx].info.name.clone();
    let hour = camp.kidnapped[rec_idx].hours;
    camp.kidnapped[rec_idx].state = CaptiveState::Dead { cause: DeathCause::Outpost };
    camp.kidnapped[rec_idx].state_hour = hour;
    camp.kidnapped[rec_idx].reveal = None;
    camp.kidnapped[rec_idx].news = News { what: NewsKind::Dead, hour };
    super::captive_thoughts::on_learned_death(camp, record_id, &name, now);
    camp.rt.jail.notes.push(line!(
        "message.foundry_settlements.captive_died_outpost",
        "%s died at the outpost.",
        name
    ));
    captivity::close_record(camp, rec_idx, NewsKind::Dead, now);
    true
}

/// Whether `uuid` matches a live outpost guard or captive entity belonging to any camp's record
/// with an open outpost or `Escorted` state. Anything else tagged `foundry_outpost` is stale.
pub fn is_known_entity(camps: &[Camp], uuid: u128) -> bool {
    for camp in camps {
        for site in &camp.outpost_sites {
            let matches_captive = site.captive_entity == Some(uuid);
            let matches_guard = site.guard_entities.contains(&uuid);
            if !matches_captive && !matches_guard {
                continue;
            }
            if matches_guard && camp.quest_board.owns_site(site.record_id) {
                return true;
            }
            if super::captive_quests::is_known_entity(camp, site, matches_captive, matches_guard) {
                return true;
            }
            let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == site.record_id) else {
                continue;
            };
            if matches_guard && rec.reveal.is_some() {
                return true;
            }
            if matches_captive && (rec.reveal.is_some() || matches!(rec.state, CaptiveState::Escorted { .. })) {
                return true;
            }
        }
    }
    false
}
