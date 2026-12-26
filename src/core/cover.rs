//! DEF4 (#887): what stands next to somebody on the side a shot comes from may stop it, for colonists and raiders alike.

use super::{Pos, Vec3, World, short};

/// Sandbags, barricades, low walls, a single block.
pub const LOW: f64 = 0.55;
/// A wall as high as a person: whoever stands beside its corner.
pub const WALL: f64 = 0.75;
/// A shooter this close shoots past any cover.
const POINT_BLANK: f64 = 2.5;

pub const SANDBAGS: &str = "foundry_settlements:sandbag_barricade";
pub const TIMBER: &str = "foundry_settlements:timber_barricade";

/// How much of the cover next to somebody counts, by the degrees between it and the shot.
const ANGLES: [(f64, f64); 5] = [(15.0, 1.0), (27.0, 0.8), (40.0, 0.6), (52.0, 0.4), (65.0, 0.2)];

/// The cover one cell gives: its block, and whether that block and the one above it are full.
pub fn of_block(id: &str, full: bool, full_above: bool) -> f64 {
    let low = matches!(id, SANDBAGS | TIMBER) || short(id).ends_with("_wall") || short(id).ends_with("_fence");
    match (full, full_above) {
        (true, true) => WALL,
        (true, false) => LOW,
        _ if low => LOW,
        _ => 0.0,
    }
}

pub fn of_world(w: &dyn World, p: Pos) -> f64 {
    match w.block(p).id() {
        Some(id) => of_block(id, w.sturdy_top(p), w.block([p[0], p[1] + 1, p[2]]).id().is_some() && w.sturdy_top([p[0], p[1] + 1, p[2]])),
        None => 0.0,
    }
}

/// The chance that the cover beside `victim` stops a shot from `shooter`.
pub fn chance(cover_at: &dyn Fn(Pos) -> f64, victim: Pos, shooter: Vec3) -> f64 {
    let to = [shooter[0] - (f64::from(victim[0]) + 0.5), shooter[2] - (f64::from(victim[2]) + 0.5)];
    let away = to[0].hypot(to[1]);
    if away < POINT_BLANK {
        return 0.0;
    }
    let mut open = 1.0;
    for (dx, dz) in [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)] {
        let (x, z) = (f64::from(dx), f64::from(dz));
        let cos = (x * to[0] + z * to[1]) / (away * x.hypot(z));
        let degrees = cos.clamp(-1.0, 1.0).acos().to_degrees();
        let Some(&(_, share)) = ANGLES.iter().find(|a| degrees < a.0) else { continue };
        open *= 1.0 - share * cover_at([victim[0] + dx, victim[1], victim[2] + dz]);
    }
    1.0 - open
}

/// Whether shot `shot` at `victim` is stopped; the same answer however often the game asks about that pair.
pub fn stops(chance: f64, shot: u32, victim: u32) -> bool {
    let seed = u64::from(shot) << 32 | u64::from(victim);
    ((super::recreation::roll(seed) >> 11) as f64) / ((1u64 << 53) as f64) < chance
}
