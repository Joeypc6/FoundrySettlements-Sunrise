//! FACTIONS-EVO S4: pure planning, ring layout, terrain validation, and queue logic for building
//! founded and resettled faction colonies and raider camps in the world.

use super::claims::{Claim, claimed_by};
use super::expansion::{self, EDGE_MARGIN};
use super::factions::FactionKind;
use super::fishing::mix;
use super::prison_camp::is_replaceable_natural;
use super::sites::{COLONY_STYLES, REGION_BLOCKS, Site, SiteKey, SiteState};
use super::{BlockView, Pos, World};
use std::collections::{BTreeMap, BTreeSet};

/// Minimum distance in blocks from any player before a piece may be placed (spec 5.5).
pub const MIN_PLAYER_DIST: i32 = 48;
/// Maximum allowed surface height difference across a piece footprint (spec 5.5).
pub const MAX_SLOPE: i32 = 6;
/// Maximum allowed water column percentage for land sites (spec 5.5).
pub const MAX_WATER_PERCENT: usize = 20;
/// Minimum required water column percentage for ship sites.
pub const MIN_SHIP_WATER_PERCENT: usize = 50;
/// Maximum pieces a founded or resettled colony grows to (spec 5.5).
pub const MAX_COLONY_PIECES: u16 = 10;
/// Maximum pieces a raider camp or ship places.
pub const MAX_CAMP_PIECES: u16 = 1;
/// Maximum deterministic spot re-rolls when initial terrain is refused.
pub const REPICK_TRIES: u32 = 64;

/// One slot in the fixed ring layout around a colony's centre (spec 5.5 [F]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingSlot {
    pub dx: i32,
    pub dz: i32,
    /// Quarter turns clockwise (0 = None, 1 = 90, 2 = 180, 3 = 270).
    pub rot: u8,
    /// Normalized piece name under `faction_pieces/<style>/<piece>.nbt`.
    pub piece: &'static str,
    /// Half-width in blocks used for surface sampling and corner offset.
    pub sample_radius: i32,
}

/// Fixed 10-piece ring layout: town hall at centre, then houses, farm, guard towers,
/// warehouse, tavern and builder within the 96-block site radius.
pub const RING_SLOTS: [RingSlot; MAX_COLONY_PIECES as usize] = [
    RingSlot { dx: 0, dz: 0, rot: 0, piece: "townhall", sample_radius: 12 },
    RingSlot { dx: 36, dz: 0, rot: 1, piece: "house1", sample_radius: 8 },
    RingSlot { dx: 0, dz: 36, rot: 2, piece: "farm", sample_radius: 8 },
    RingSlot { dx: -36, dz: 0, rot: 3, piece: "guardtower1", sample_radius: 8 },
    RingSlot { dx: 0, dz: -36, rot: 0, piece: "house2", sample_radius: 8 },
    RingSlot { dx: 36, dz: 36, rot: 2, piece: "warehouse", sample_radius: 8 },
    RingSlot { dx: -36, dz: 36, rot: 3, piece: "house1", sample_radius: 8 },
    RingSlot { dx: -36, dz: -36, rot: 0, piece: "guardtower2", sample_radius: 8 },
    RingSlot { dx: 36, dz: -36, rot: 1, piece: "tavern", sample_radius: 8 },
    RingSlot { dx: 64, dz: 0, rot: 1, piece: "builder", sample_radius: 8 },
];

/// Population required to add the next piece once `built` pieces stand (spec 5.5). The third piece must
/// stay clearly under a tier 0 colony's cap of 12, which its population only approaches.
pub fn growth_threshold(built: u16) -> f32 {
    4.0 + 3.0 * f32::from(built)
}

/// Whether `site` currently needs a piece placed (initial build, resettle rebuild, or colony growth).
///
/// Normal worldgen seed sites stay `Inhabited` with `built == 0` and are never overwritten;
/// newly founded and resettled sites enter `Planned` with `built == 0`, place piece 0 to become
/// `Inhabited` with `built == 1`, and colonies then grow up to `MAX_COLONY_PIECES`.
pub fn needs_build(site: &Site) -> bool {
    if site.is_outpost() {
        return false;
    }
    match site.state {
        SiteState::Planned => site.built == 0,
        SiteState::Inhabited => {
            next_piece(site) < site.built
                || (site.is_colony()
                    && site.built > 0
                    && site.built < MAX_COLONY_PIECES
                    && site.population >= growth_threshold(site.built))
        }
        SiteState::Abandoned | SiteState::Ruined | SiteState::Claimed => false,
    }
}

/// Whether `site` is a water-borne ship camp (Pirates or Norsemen).
pub fn is_ship_site(site: &Site) -> bool {
    !site.is_colony()
        && (site.style == "ship"
            || matches!(FactionKind::from_id(site.faction), Some(FactionKind::Pirates | FactionKind::Norsemen)))
}

/// Normalized colony style name guaranteed to exist in `faction_pieces/`.
pub fn normalized_colony_style(style: &str) -> &'static str {
    COLONY_STYLES.iter().copied().find(|&s| s == style).unwrap_or("medieval_oak")
}

/// Normalized jigsaw-free structure template id for `site`'s `piece_index`-th piece.
pub fn template_id(site: &Site, piece_index: u16) -> Option<String> {
    if site.is_colony() {
        let slot = RING_SLOTS.get(usize::from(piece_index))?;
        let style = normalized_colony_style(&site.style);
        Some(format!("foundry_settlements:faction_pieces/{style}/{}", slot.piece))
    } else {
        if piece_index >= MAX_CAMP_PIECES {
            return None;
        }
        let camp = match FactionKind::from_id(site.faction) {
            Some(FactionKind::FierceTribe) => "amazon_camp",
            Some(FactionKind::DesertRaiders) => "desert_camp",
            Some(FactionKind::Pirates) => "pirate_ship",
            Some(FactionKind::Norsemen) => "norse_ship",
            _ => {
                if site.tier >= 2 {
                    "barbarian_camp_large"
                } else {
                    "barbarian_camp"
                }
            }
        };
        Some(format!("foundry_settlements:faction_pieces/camps/{camp}"))
    }
}

/// World-space `[x, z]` centre, quarter-turn rotation, and sample radius for `piece_index`.
pub fn piece_placement(site: &Site, piece_index: u16) -> Option<([i32; 2], u8, i32)> {
    if site.is_colony() {
        let slot = RING_SLOTS.get(usize::from(piece_index))?;
        Some(([site.pos[0] + slot.dx, site.pos[1] + slot.dz], slot.rot, slot.sample_radius))
    } else if piece_index == 0 {
        let radius = if is_ship_site(site) { 6 } else { 12 };
        Some((site.pos, 0, radius))
    } else {
        None
    }
}

/// A 5x5 grid of `(x, z)` columns spanning `[center - radius ..= center + radius]` for height sampling.
pub fn sample_columns(center: [i32; 2], radius: i32) -> Vec<(i32, i32)> {
    let r = radius.max(2);
    let step = (r / 2).max(1);
    let mut out = Vec::with_capacity(25);
    for iz in -2..=2 {
        for ix in -2..=2 {
            out.push((center[0] + ix * step, center[1] + iz * step));
        }
    }
    out
}

/// Outcome of validating sampled surface and ocean-floor heights for a piece footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainVerdict {
    /// At least one sampled column is in an unloaded chunk.
    Unloaded,
    /// Slope exceeds `MAX_SLOPE` or water share violates the site's land/water rule.
    Refused,
    /// Terrain is acceptable; place the template at `base_y`.
    Ok { base_y: i32 },
}

/// Evaluates `MotionBlockingNoLeaves` (`surface`) and `OceanFloor` (`ocean_floor`) column heights.
pub fn evaluate_terrain(surface: &[Option<i32>], ocean_floor: &[Option<i32>], is_ship: bool) -> TerrainVerdict {
    if surface.is_empty() || surface.len() != ocean_floor.len() {
        return TerrainVerdict::Unloaded;
    }
    let total = surface.len();
    let mut water_cols = 0usize;
    let mut all_surface = Vec::with_capacity(total);
    let mut dry_surface = Vec::with_capacity(total);
    let mut water_surface = Vec::with_capacity(total);

    for (&s_opt, &o_opt) in surface.iter().zip(ocean_floor.iter()) {
        let (Some(s), Some(o)) = (s_opt, o_opt) else {
            return TerrainVerdict::Unloaded;
        };
        all_surface.push(s);
        if s > o {
            water_cols += 1;
            water_surface.push(s);
        } else {
            dry_surface.push(s);
        }
    }

    if is_ship {
        if water_cols * 100 < total * MIN_SHIP_WATER_PERCENT || water_surface.is_empty() {
            return TerrainVerdict::Refused;
        }
        water_surface.sort_unstable();
        let min_y = water_surface[0];
        let max_y = *water_surface.last().unwrap();
        if max_y - min_y > 2 {
            return TerrainVerdict::Refused;
        }
        let median = water_surface[water_surface.len() / 2];
        return TerrainVerdict::Ok { base_y: median - 2 };
    }

    if water_cols * 100 > total * MAX_WATER_PERCENT || dry_surface.is_empty() {
        return TerrainVerdict::Refused;
    }
    let min_y = *all_surface.iter().min().unwrap();
    let max_y = *all_surface.iter().max().unwrap();
    if max_y - min_y > MAX_SLOPE {
        return TerrainVerdict::Refused;
    }
    dry_surface.sort_unstable();
    let median = dry_surface[dry_surface.len() / 2];
    TerrainVerdict::Ok { base_y: median }
}

/// One queued template placement job for the server-wide 1-per-tick builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildJob {
    pub region: [i32; 2],
    pub key: SiteKey,
    pub site_pos: [i32; 2],
    pub piece_pos: [i32; 2],
    pub piece_index: u16,
    pub template_id: String,
    pub rot: u8,
    pub sample_radius: i32,
    pub is_ship: bool,
    pub is_initial: bool,
    /// An older save's slot tried once more, where the piece may already stand.
    pub retry: bool,
    pub dist2_nearest_player: i64,
}

fn dist2_2d(a: [i32; 2], b: [i32; 2]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[1]) - i64::from(b[1]);
    dx * dx + dz * dz
}

/// Builds the nearest-first queue of eligible placement jobs from `sites`, excluding any site or
/// piece with a player within `MIN_PLAYER_DIST` (48 blocks).
pub fn plan_queue(sites: &[([i32; 2], Site)], players: &[Pos]) -> Vec<BuildJob> {
    if players.is_empty() {
        return Vec::new();
    }
    let min_p2 = i64::from(MIN_PLAYER_DIST) * i64::from(MIN_PLAYER_DIST);
    let mut jobs = Vec::new();

    for (region, site) in sites {
        if !needs_build(site) {
            continue;
        }
        let piece_index = next_piece(site);
        let Some((piece_pos, rot, sample_radius)) = piece_placement(site, piece_index) else {
            continue;
        };
        let Some(tpl) = template_id(site, piece_index) else {
            continue;
        };
        let mut nearest = i64::MAX;
        let mut too_close = false;
        for p in players {
            let p2 = [p[0], p[2]];
            let ds = dist2_2d(site.pos, p2);
            let dp = dist2_2d(piece_pos, p2);
            let d = ds.min(dp);
            if d < min_p2 {
                too_close = true;
                break;
            }
            if d < nearest {
                nearest = d;
            }
        }
        if too_close {
            continue;
        }
        jobs.push(BuildJob {
            region: *region,
            key: site.key,
            site_pos: site.pos,
            piece_pos,
            piece_index,
            template_id: tpl,
            rot,
            sample_radius,
            is_ship: is_ship_site(site),
            is_initial: site.state == SiteState::Planned && piece_index == 0,
            retry: piece_index < site.built,
            dist2_nearest_player: nearest,
        });
    }

    jobs.sort_by_key(|j| (j.dist2_nearest_player, j.region, j.key));
    jobs
}

fn key_hash(key: SiteKey) -> u64 {
    match key {
        SiteKey::Seed { set, cx, cz } => mix(mix(u64::from(set) ^ (cx as u64)) ^ (cz as u64)),
        SiteKey::Founded { epoch, n } => mix((u64::from(epoch) << 8) ^ u64::from(n) ^ 0x5A5A_A5A5_5A5A_A5A5),
        SiteKey::Outpost { cx, cz } => mix(mix(cx as u64) ^ (cz as u64)),
    }
}

/// What the cells a piece would write hold now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footprint {
    Clear,
    Taken,
    Unloaded,
}

/// How far under a piece's lowest cell its ground is looked for: the slope a site allows, and a little.
const GROUND_DEPTH: i32 = MAX_SLOPE + 2;

/// Clear when no cell is claimed, every cell holds only wild land, and so does the ground under each column: nothing anyone
/// built is written over, nor roofed by a piece put on top of it.
pub fn footprint(w: &dyn World, claims: &[Claim], cells: &[Pos]) -> Footprint {
    if cells.iter().any(|&c| claimed_by(claims, c).is_some()) {
        return Footprint::Taken;
    }
    let mut floor: BTreeMap<[i32; 2], i32> = BTreeMap::new();
    for &p in cells {
        match w.block(p) {
            BlockView::Unloaded => return Footprint::Unloaded,
            BlockView::Block { id, .. } if !wild(w, p, &id) => return Footprint::Taken,
            _ => {}
        }
        let low = floor.entry([p[0], p[2]]).or_insert(p[1]);
        *low = (*low).min(p[1]);
    }
    for ([x, z], low) in floor {
        for y in (low - GROUND_DEPTH..low).rev() {
            match w.block([x, y, z]) {
                BlockView::Unloaded => return Footprint::Unloaded,
                BlockView::Air => {}
                BlockView::Block { id, .. } if !wild(w, [x, y, z], &id) => return Footprint::Taken,
                BlockView::Block { id, .. } if id.ends_with("_leaves") || id.ends_with("_log") => {}
                BlockView::Block { .. } => break,
            }
        }
    }
    Footprint::Clear
}

/// Ground that lies anywhere the world makes it.
const GROUND: [&str; 19] = [
    "stone", "granite", "diorite", "andesite", "tuff", "deepslate", "dirt", "coarse_dirt", "rooted_dirt", "grass_block",
    "podzol", "gravel", "sand", "clay", "mud", "calcite", "dripstone_block", "pointed_dripstone", "moss_block",
];
/// Plants of the water, which reads as air around them.
const WATER_PLANTS: [&str; 4] = ["seagrass", "tall_seagrass", "kelp", "kelp_plant"];
const BADLANDS: &[&str] = &["badlands", "eroded_badlands", "wooded_badlands"];
const SANDY: &[&str] = &["desert", "beach", "snowy_beach", "badlands", "eroded_badlands", "wooded_badlands"];
const COLD: &[&str] = &[
    "snowy_plains", "ice_spikes", "snowy_taiga", "snowy_beach", "frozen_river", "frozen_ocean", "deep_frozen_ocean", "grove",
    "snowy_slopes", "frozen_peaks", "jagged_peaks",
];
const MUSHROOMY: &[&str] = &["mushroom_fields", "dark_forest"];
const MANGROVE: &[&str] = &["mangrove_swamp"];
const SWAMPS: &[&str] = &["swamp", "mangrove_swamp"];
const TAIGA: &[&str] = &["taiga", "snowy_taiga", "old_growth_pine_taiga", "old_growth_spruce_taiga"];
const PALE: &[&str] = &["pale_garden"];

/// The biomes a block is natural in; None for one that is not natural anywhere but where `wild` says.
fn home_biomes(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "terracotta" | "white_terracotta" | "orange_terracotta" | "yellow_terracotta" | "brown_terracotta" | "red_terracotta"
        | "light_gray_terracotta" | "red_sand" | "red_sandstone" => BADLANDS,
        "sandstone" => SANDY,
        "ice" | "snow_block" | "powder_snow" => COLD,
        "mycelium" | "mushroom_stem" | "brown_mushroom_block" | "red_mushroom_block" => MUSHROOMY,
        "mangrove_roots" | "muddy_mangrove_roots" => MANGROVE,
        "lily_pad" => SWAMPS,
        "sweet_berry_bush" => TAIGA,
        "pale_moss_block" => PALE,
        _ => return None,
    })
}

/// Whether the block at `p` is one the world itself puts on that ground. What is not listed, or listed for
/// another biome, counts as someone's: a spot passed over is better than a build written over.
fn wild(w: &dyn World, p: Pos, id: &str) -> bool {
    if super::ores::is_ore_block(id) || (id.starts_with("minecraft:") && id.ends_with("_ore")) {
        return true;
    }
    let Some(name) = id.strip_prefix("minecraft:") else { return false };
    if let Some(biomes) = home_biomes(name) {
        return biomes.iter().any(|b| w.biome_is(p, &format!("minecraft:{b}")) == Some(true));
    }
    GROUND.contains(&name)
        || WATER_PLANTS.contains(&name)
        || (is_replaceable_natural(id) && name != "sugar_cane")
        || (name.ends_with("_leaves") && grown(w, p))
        || (is_trunk(id) && tree(w, p))
}

/// Leaves a tree grew: ones a player places stay (`persistent`).
fn grown(w: &dyn World, p: Pos) -> bool {
    w.full_state(p).is_some_and(|(_, props)| !props.iter().any(|(k, v)| k == "persistent" && v == "true"))
}

fn is_trunk(id: &str) -> bool {
    id.starts_with("minecraft:") && id.ends_with("_log") && !id.contains("stripped_")
}

/// A log of a standing tree: the logs joined to it, sideways or upwards, reach leaves.
fn tree(w: &dyn World, p: Pos) -> bool {
    let mut open = vec![p];
    let mut seen = BTreeSet::from([p]);
    while let Some([x, y, z]) = open.pop() {
        for dx in -1..=1 {
            for dy in 0..=1 {
                for dz in -1..=1 {
                    let q = [x + dx, y + dy, z + dz];
                    let BlockView::Block { id, .. } = w.block(q) else { continue };
                    if id.ends_with("_leaves") && grown(w, q) {
                        return true;
                    }
                    if is_trunk(&id) && seen.len() < 48 && seen.insert(q) {
                        open.push(q);
                    }
                }
            }
        }
    }
    false
}

/// The `x`/`z` shift that puts the middle of `cells` on `centre`: a turned template grows away from its anchor.
pub fn centring(cells: &[Pos], centre: [i32; 2]) -> [i32; 2] {
    let mid = |axis: usize| {
        let values = cells.iter().map(|c| c[axis]);
        (values.clone().min().unwrap_or(0) + values.max().unwrap_or(0)).div_euclid(2)
    };
    [centre[0] - mid(0), centre[1] - mid(2)]
}

/// The piece `site` places next: a growth slot an older save passed over is tried once more before any new one.
pub fn next_piece(site: &Site) -> u16 {
    let again = site.is_colony() && site.state == SiteState::Inhabited && site.built > 1 && site.rechecked < site.built;
    if again { site.rechecked.max(1) } else { site.built }
}

/// Deterministically picks a new valid spot inside `region` when a `Planned` site's terrain is refused.
#[allow(clippy::too_many_arguments)]
pub fn repick_spot(
    seed: u64,
    region: [i32; 2],
    key: SiteKey,
    attempt: u32,
    seed_positions: &[[i32; 2]],
    sites: &[Site],
    claims: &[Claim],
    world_spawn: [i32; 2],
) -> Option<[i32; 2]> {
    let span = u64::try_from(REGION_BLOCKS - 2 * EDGE_MARGIN + 1).unwrap_or(1);
    let base_x = region[0] * REGION_BLOCKS + EDGE_MARGIN;
    let base_z = region[1] * REGION_BLOCKS + EDGE_MARGIN;
    let others: Vec<Site> = sites.iter().filter(|s| s.key != key).cloned().collect();
    let h0 = mix(mix(mix(seed ^ (region[0] as u64)) ^ (region[1] as u64)) ^ key_hash(key));

    for t in 0..REPICK_TRIES {
        let salt = u64::from(attempt).wrapping_mul(100).wrapping_add(u64::from(t) * 2).wrapping_add(700);
        let rx = mix(h0 ^ salt);
        let rz = mix(h0 ^ (salt + 1));
        let pos = [base_x + (rx % span) as i32, base_z + (rz % span) as i32];
        if expansion::spot_valid(pos, region, seed_positions, &others, claims, world_spawn) {
            return Some(pos);
        }
    }
    None
}

/// Updates `site` after piece `piece_index` was placed at `base_y`.
pub fn apply_placed(site: &mut Site, piece_index: u16, base_y: i32) {
    site.built = site.built.max(piece_index.saturating_add(1));
    site.rechecked = site.rechecked.max(piece_index.saturating_add(1));
    if site.state == SiteState::Planned {
        site.state = SiteState::Inhabited;
        site.y = Some(base_y);
    }
}

/// Advances `site.built` past a growth slot whose terrain was refused, so later slots can still build.
pub fn skip_growth_slot(site: &mut Site, piece_index: u16) {
    if site.state == SiteState::Inhabited && piece_index > 0 {
        site.built = site.built.max(piece_index.saturating_add(1));
        site.rechecked = site.rechecked.max(piece_index.saturating_add(1));
    }
}

#[cfg(test)]
#[path = "tests/colony_build_tests.rs"]
mod colony_build_tests;
