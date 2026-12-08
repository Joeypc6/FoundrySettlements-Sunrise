//! RAIDS R8: pirate and Norse ship raids (fit test, size table, placement, landing parties, spawners).

use super::blueprint::{rotate, rotate_props};
use super::body::Rng;
use super::construction::{Class, classify};
use super::raiders;
use super::raids::{Active, Culture, Member, Point, Replaced, Role, Spawn};
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const SPAWNER: &str = "minecraft:spawner";
pub const SHIP_NIGHTS_LEFT: i8 = 2;
const WATER_DEPTH: i32 = 3;
const CLEAR_ABOVE: i32 = 5;
const FIT_RATIO: f64 = 0.85;
const LIVE_CAP_EXTRA: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShipSize {
    Small,
    Medium,
    Big,
}

impl ShipSize {
    pub fn for_amount(n: u32) -> ShipSize {
        if n <= 5 {
            ShipSize::Small
        } else if n < 18 {
            ShipSize::Medium
        } else {
            ShipSize::Big
        }
    }

    pub fn spawners(self) -> u32 {
        match self {
            ShipSize::Small => 1,
            ShipSize::Medium => 4,
            ShipSize::Big => 10,
        }
    }

    pub fn landing(self) -> (u32, u32, u32) {
        match self {
            ShipSize::Small => (2, 0, 0),
            ShipSize::Medium => (1, 1, 1),
            ShipSize::Big => (2, 2, 1),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShipPart {
    pub offset: Pos,
    pub block: String,
    pub props: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct ShipBlueprint {
    pub size: [i32; 3],
    pub anchor: Pos,
    pub parts: Vec<ShipPart>,
    pub spawners: Vec<Pos>,
}

#[derive(Deserialize)]
struct RawShip {
    size: [i32; 3],
    anchor: Pos,
    palette: Vec<(String, BTreeMap<String, String>)>,
    parts: String,
    spawners: Vec<Pos>,
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for chunk in s.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

fn parse_ship(text: &str) -> ShipBlueprint {
    let raw: RawShip = serde_json::from_str(text).expect("ship json");
    let bytes = decode_base64(&raw.parts).expect("ship parts");
    let [ax, ay, az] = raw.anchor;
    let mut parts = Vec::with_capacity(bytes.len() / 5);
    for b in bytes.chunks_exact(5) {
        let idx = u16::from_le_bytes([b[3], b[4]]) as usize;
        let (block, props) = &raw.palette[idx];
        let props = props.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        parts.push(ShipPart { offset: [b[0] as i32 - ax, b[1] as i32 - ay, b[2] as i32 - az], block: block.clone(), props });
    }
    let spawners = raw.spawners.into_iter().map(|p| [p[0] - ax, p[1] - ay, p[2] - az]).collect();
    ShipBlueprint { size: raw.size, anchor: raw.anchor, parts, spawners }
}

pub fn blueprint(culture: Culture, size: ShipSize) -> Option<&'static ShipBlueprint> {
    static SMALL_PIRATE: OnceLock<ShipBlueprint> = OnceLock::new();
    static MEDIUM_PIRATE: OnceLock<ShipBlueprint> = OnceLock::new();
    static BIG_PIRATE: OnceLock<ShipBlueprint> = OnceLock::new();
    static SMALL_NORSE: OnceLock<ShipBlueprint> = OnceLock::new();
    static MEDIUM_NORSE: OnceLock<ShipBlueprint> = OnceLock::new();
    static BIG_NORSE: OnceLock<ShipBlueprint> = OnceLock::new();
    Some(match (culture, size) {
        (Culture::Pirate, ShipSize::Small) => SMALL_PIRATE.get_or_init(|| parse_ship(include_str!("../../data/foundry_settlements/raid_ships/small_pirate_ship.json"))),
        (Culture::Pirate, ShipSize::Medium) => MEDIUM_PIRATE.get_or_init(|| parse_ship(include_str!("../../data/foundry_settlements/raid_ships/medium_pirate_ship.json"))),
        (Culture::Pirate, ShipSize::Big) => BIG_PIRATE.get_or_init(|| parse_ship(include_str!("../../data/foundry_settlements/raid_ships/big_pirate_ship.json"))),
        (Culture::Norsemen, ShipSize::Small) => SMALL_NORSE.get_or_init(|| parse_ship(include_str!("../../data/foundry_settlements/raid_ships/small_norsemen_ship.json"))),
        (Culture::Norsemen, ShipSize::Medium) => MEDIUM_NORSE.get_or_init(|| parse_ship(include_str!("../../data/foundry_settlements/raid_ships/medium_norsemen_ship.json"))),
        (Culture::Norsemen, ShipSize::Big) => BIG_NORSE.get_or_init(|| parse_ship(include_str!("../../data/foundry_settlements/raid_ships/big_norsemen_ship.json"))),
        _ => return None,
    })
}

fn cell_state(w: &dyn World, p: Pos) -> Option<(String, bool)> {
    if let Some((id, props)) = w.full_state(p) {
        let wl = props.iter().any(|(k, v)| k == "waterlogged" && v == "true");
        return Some((id, wl));
    }
    match w.block(p) {
        BlockView::Unloaded => None,
        BlockView::Air => Some(("minecraft:air".to_owned(), false)),
        BlockView::Block { id, .. } => {
            let wl = w.property(p, "waterlogged").as_deref() == Some("true");
            Some((id, wl))
        }
    }
}

fn is_air(id: &str) -> bool {
    matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

fn is_liquid(id: &str) -> bool {
    matches!(id, "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column" | "minecraft:kelp" | "minecraft:kelp_plant" | "minecraft:seagrass" | "minecraft:tall_seagrass")
}

fn is_ice(id: &str) -> bool {
    matches!(id, "minecraft:ice" | "minecraft:packed_ice" | "minecraft:blue_ice" | "minecraft:frosted_ice")
}

fn is_solid(id: &str) -> bool {
    !is_air(id) && !is_liquid(id) && matches!(classify(id), Class::Solid | Class::WeakSolid)
}

fn surface_suitable(w: &dyn World, p: Pos) -> bool {
    let Some((id, waterlogged)) = cell_state(w, p) else { return false };
    let ok = is_liquid(&id) || is_ice(&id) || (waterlogged && !is_solid(&id));
    if !ok {
        return false;
    }
    (1..=CLEAR_ABOVE).all(|dy| cell_state(w, [p[0], p[1] + dy, p[2]]).is_some_and(|(above, _)| !is_solid(&above)))
}

fn footprint_bounds(ship: &ShipBlueprint, rot: u8) -> ([i32; 2], [i32; 2]) {
    let [sx, _, sz] = ship.size;
    let [ax, _, az] = ship.anchor;
    let corners = [[-ax, 0, -az], [sx - 1 - ax, 0, -az], [-ax, 0, sz - 1 - az], [sx - 1 - ax, 0, sz - 1 - az]];
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_z = i32::MAX;
    let mut max_z = i32::MIN;
    for c in corners {
        let r = rotate(c, rot);
        min_x = min_x.min(r[0]);
        max_x = max_x.max(r[0]);
        min_z = min_z.min(r[2]);
        max_z = max_z.max(r[2]);
    }
    ([min_x, max_x], [min_z, max_z])
}

fn fits_base(w: &dyn World, base: Pos, ship: &ShipBlueprint, rot: u8) -> bool {
    let ([min_x, max_x], [min_z, max_z]) = footprint_bounds(ship, rot);
    let total = ((max_x - min_x + 1) * (max_z - min_z + 1)) as usize;
    let needed = (FIT_RATIO * total as f64) as usize;
    let max_bad = total.saturating_sub(needed);
    let mut bad = 0usize;
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            let p = [base[0] + x, base[1], base[2] + z];
            if !w.chunk_ticking(p) {
                return false;
            }
            if !surface_suitable(w, p) {
                bad += 1;
                if bad > max_bad {
                    return false;
                }
            }
        }
    }
    (0..WATER_DEPTH).all(|i| cell_state(w, [base[0], base[1] - i, base[2]]).is_some_and(|(id, _)| is_liquid(&id)))
}

pub fn fit_at(w: &dyn World, at: Pos, ship: &ShipBlueprint, rot: u8) -> Option<Pos> {
    let below = [at[0], at[1] - 1, at[2]];
    if fits_base(w, at, ship, rot) {
        Some(at)
    } else if fits_base(w, below, ship, rot) {
        Some(below)
    } else {
        None
    }
}

pub fn fits(w: &dyn World, at: Pos, culture: Culture, raiders: u32) -> bool {
    let Some(ship) = blueprint(culture, ShipSize::for_amount(raiders)) else { return false };
    (0..4).any(|rot| fit_at(w, at, ship, rot).is_some())
}

pub fn water_surface(w: &dyn World, at: Pos, range: i32) -> Option<Pos> {
    for i in 0..=range * 2 {
        let dy = if i % 2 == 1 { (i + 1) / 2 } else { -(i / 2) };
        let p = [at[0], at[1] + dy, at[2]];
        let Some((id, _)) = cell_state(w, p) else { continue };
        if !(is_liquid(&id) || is_ice(&id)) {
            continue;
        }
        let air1 = cell_state(w, [p[0], p[1] + 1, p[2]]).is_some_and(|(b, _)| is_air(&b));
        let air2 = cell_state(w, [p[0], p[1] + 2, p[2]]).is_some_and(|(b, _)| is_air(&b));
        let deep = cell_state(w, [p[0], p[1] - 1, p[2]]).is_some_and(|(b, _)| is_liquid(&b));
        if air1 && air2 && deep {
            return Some(p);
        }
    }
    None
}

pub fn place(w: &mut dyn World, point: &mut Point, culture: Culture, rng: &mut Rng) -> bool {
    let size = ShipSize::for_amount(point.ship_amount.max(1));
    let Some(ship) = blueprint(culture, size) else { return false };
    let start_rot = (rng.next_u64() % 4) as u8;
    for k in 0..4 {
        let rot = (start_rot + k) % 4;
        let Some(base) = fit_at(w, point.spawn, ship, rot) else { continue };
        let mut replaced = Vec::with_capacity(ship.parts.len());
        let mut ok = true;
        for part in &ship.parts {
            let r = rotate(part.offset, rot);
            let pos = [base[0] + r[0], base[1] + r[1], base[2] + r[2]];
            let Some((prev_block, prev_props)) = w.full_state(pos) else {
                ok = false;
                break;
            };
            let props = rotate_props(&part.props, rot);
            if w.restore_block(pos, &part.block, &props) {
                replaced.push(Replaced { pos, block: prev_block, props: prev_props, placed: part.block.clone() });
            } else {
                let same = prev_block == part.block && props.iter().all(|(pk, pv)| prev_props.iter().any(|(ek, ev)| ek == pk && ev == pv));
                if !same {
                    ok = false;
                    break;
                }
            }
        }
        let mut spawners = Vec::with_capacity(ship.spawners.len());
        if ok {
            for &sp in &ship.spawners {
                let r = rotate(sp, rot);
                let pos = [base[0] + r[0], base[1] + r[1], base[2] + r[2]];
                if cell_state(w, pos).is_some_and(|(id, _)| id == SPAWNER) {
                    spawners.push(pos);
                }
            }
            if spawners.len() != ship.spawners.len() {
                ok = false;
            }
        }
        if !ok {
            for r in replaced.into_iter().rev() {
                w.restore_block(r.pos, &r.block, &r.props);
            }
            continue;
        }
        point.spawn = base;
        point.ship_blocks = replaced;
        point.spawners_initial = spawners.len() as u32;
        point.spawners = spawners;
        point.ship_kills = 0;
        return true;
    }
    false
}

pub fn find_deck_pos(w: &dyn World, spawn: Pos, radius: i32) -> Option<Pos> {
    for dy in 1..=8 {
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let p = [spawn[0] + dx, spawn[1] + dy, spawn[2] + dz];
                let below = cell_state(w, [p[0], p[1] - 1, p[2]]).is_some_and(|(id, _)| is_solid(&id));
                let here = cell_state(w, p).is_some_and(|(id, _)| is_air(&id));
                let above = cell_state(w, [p[0], p[1] + 1, p[2]]).is_some_and(|(id, _)| is_air(&id));
                if below && here && above {
                    return Some(p);
                }
            }
        }
    }
    for dy in (0..=radius * 2).step_by(2) {
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let p = [spawn[0] + dx, spawn[1] + dy, spawn[2] + dz];
                let here = cell_state(w, p).is_some_and(|(id, _)| !is_solid(&id));
                let above = cell_state(w, [p[0], p[1] + 1, p[2]]).is_some_and(|(id, _)| !is_solid(&id));
                if here && above {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn landing_pos(w: &dyn World, spawn: Pos, heart: Pos) -> Option<Pos> {
    if cell_state(w, spawn).is_some() {
        return find_deck_pos(w, spawn, 4).or(Some(spawn));
    }
    (1..=10).find_map(|k| {
        let along = |a: i32, b: i32| a + (b - a) * k / 10;
        let q = [along(spawn[0], heart[0]), along(spawn[1], heart[1]), along(spawn[2], heart[2])];
        super::raids::floor_near(w, q, 8, 4)
    })
}

pub fn spawn_landing(w: &mut dyn World, point: &mut Point, culture: Culture, level: u32, diff_mod: f64, tier: u8, heart: Pos, global_room: &mut usize) -> u32 {
    if !point.ship || point.spawners.is_empty() {
        return 0;
    }
    let spawners = point.spawners.len();
    if point.members.len() >= spawners * 2 {
        return 0;
    }
    let point_cap = spawners * 2 + LIVE_CAP_EXTRA;
    let mut room = point_cap.saturating_sub(point.members.len()).min(*global_room);
    if room == 0 {
        return 0;
    }
    let Some(at_pos) = landing_pos(w, point.spawn, heart) else { return 0 };
    let at = [f64::from(at_pos[0]) + 0.5, f64::from(at_pos[1]), f64::from(at_pos[2]) + 0.5];
    let (melee, archer, chief) = ShipSize::for_amount(point.ship_amount.max(1)).landing();
    let mut spawned = 0u32;
    for (role, count) in [(Role::Melee, melee), (Role::Archer, archer), (Role::Chief, chief)] {
        let kind = raiders::kind_of(culture, role);
        for _ in 0..count {
            if room == 0 {
                return spawned;
            }
            let req = Spawn { kind, at, level, diff_mod, tier, elite: false, rider: None };
            if let Some(&uuid) = w.raider_spawn(&req).first() {
                point.members.push(Member { uuid, kind: kind.to_owned(), elite: false, turned_record: None });
                room -= 1;
                *global_room = global_room.saturating_sub(1);
                spawned += 1;
            }
        }
    }
    spawned
}

pub fn prune_spawners(w: &mut dyn World, point: &mut Point) {
    if !point.ship {
        return;
    }
    point.clear_spawners.retain(|&pos| {
        let Some((id, _)) = cell_state(w, pos) else { return true };
        if id != SPAWNER {
            return false;
        }
        !w.restore_block(pos, "minecraft:air", &[])
    });
    point.spawners.retain(|&pos| {
        let Some((id, _)) = cell_state(w, pos) else { return true };
        id == SPAWNER
    });
}

pub fn on_kill(point: &mut Point) -> bool {
    if !point.ship || point.spawners.is_empty() {
        return false;
    }
    point.ship_kills += 1;
    let max_raiders = point.ship_amount.saturating_mul(2);
    let threshold = max_raiders / point.spawners_initial.max(1);
    if point.ship_kills > threshold {
        let removed = point.spawners.remove(0);
        point.clear_spawners.push(removed);
        point.ship_kills = 0;
        return true;
    }
    false
}

pub fn has_ship(raid: &Active) -> bool {
    raid.points.iter().any(|p| p.ship)
}

pub fn spawners_left(raid: &Active) -> u32 {
    raid.points.iter().map(|p| p.spawners.len() as u32).sum()
}

pub fn spawners_initial(raid: &Active) -> u32 {
    raid.points.iter().map(|p| p.spawners_initial).sum()
}

pub fn is_ship_block(point: &Point, p: Pos) -> bool {
    point.ship_blocks.iter().any(|r| r.pos == p)
}

#[cfg(test)]
#[path = "tests/raid_ships_tests.rs"]
mod tests;
