//! Per-part humanoid hitboxes and hit-scan ray/segment resolution for colonists (issue #93).
//!
//! Pure Rust, no engine types. Transforms world-space melee aim rays or projectile impact segments
//! into a target's local frame (origin at feet center, `+Y` up, `+Z` forward along body yaw,
//! `+X` target's left, `-X` target's right) and resolves the exact outer [`Kind`] + [`Side`] struck.

use super::body::{Kind, Side};

/// Default maximum reach (blocks) for resolving a player melee aim ray (includes lag slack).
pub const MELEE_MAX_REACH: f32 = 6.0;

/// Extra blocks past the attack range that a lagging melee ray may still cover.
pub const MELEE_REACH_SLACK: f64 = 0.75;

/// Widest angle (degrees) between the look direction and the target for a melee ray.
pub const MELEE_MAX_ANGLE_DEG: f32 = 25.0;

/// Target body posture governing per-part hitbox layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    Standing,
    Crouching,
    /// Downed, crawling, swimming, or sleeping low body box (matches the 0.6 m low hitbox).
    Prone,
}

impl Pose {
    /// Maps an engine pose name and stance flags to a hitbox [`Pose`].
    pub fn from_name(name: Option<&str>, crouching: bool, swimming: bool) -> Self {
        if swimming || matches!(name, Some("swimming" | "sleeping" | "fall_flying")) {
            Pose::Prone
        } else if crouching || matches!(name, Some("crouching")) {
            Pose::Crouching
        } else {
            Pose::Standing
        }
    }
}

/// One local-space axis-aligned hitbox belonging to an outer body part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartBox {
    pub kind: Kind,
    pub side: Side,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// The body part resolved by hit-scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HitPart {
    pub kind: Kind,
    pub side: Side,
}

impl HitPart {
    pub const fn new(kind: Kind, side: Side) -> Self {
        Self { kind, side }
    }

    /// Short debug/display label matching `body_debug::parse_part` conventions (e.g. `head`, `left_arm`).
    pub fn label(self) -> String {
        let k = format!("{:?}", self.kind).to_lowercase();
        match self.side {
            Side::Center => k,
            Side::Left => format!("left_{k}"),
            Side::Right => format!("right_{k}"),
        }
    }
}

/// The one hit a staged body part belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck {
    /// Direct melee by this attacker entity.
    Melee(u32),
    /// Impact of this projectile entity.
    Arrow(u32),
}

impl Struck {
    /// Whether a damage source with these entity ids and type is the staged hit.
    pub fn matches(self, causing: i32, direct: i32, damage_type: &str) -> bool {
        match self {
            Struck::Melee(by) => i64::from(causing) == i64::from(by) && causing == direct && damage_type != "minecraft:thorns",
            Struck::Arrow(arrow) => i64::from(direct) == i64::from(arrow),
        }
    }
}

/// World-space transform of the hit target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetTransform {
    /// Target's feet-center position in world coordinates.
    pub pos: [f64; 3],
    /// Target's body yaw in degrees (`0` = `+Z` south, `90` = `-X` west, `180` = `-Z` north, `-90` = `+X` east).
    pub yaw_deg: f32,
    pub pose: Pose,
}

/// Standing humanoid hitboxes (10 boxes; total height ~1.90 m, matching the 0.6 x 1.95 colonist hull).
///
/// Local space: `+X` = left, `-X` = right, `+Y` = up from feet, `+Z` = front.
const STANDING_BOXES: [PartBox; 10] = [
    PartBox { kind: Kind::Head, side: Side::Center, min: [-0.20, 1.45, -0.20], max: [0.20, 1.90, 0.20] },
    PartBox { kind: Kind::Torso, side: Side::Center, min: [-0.22, 0.72, -0.14], max: [0.22, 1.45, 0.14] },
    PartBox { kind: Kind::Arm, side: Side::Left, min: [0.22, 0.92, -0.12], max: [0.40, 1.44, 0.12] },
    PartBox { kind: Kind::Hand, side: Side::Left, min: [0.22, 0.70, -0.11], max: [0.40, 0.92, 0.11] },
    PartBox { kind: Kind::Arm, side: Side::Right, min: [-0.40, 0.92, -0.12], max: [-0.22, 1.44, 0.12] },
    PartBox { kind: Kind::Hand, side: Side::Right, min: [-0.40, 0.70, -0.11], max: [-0.22, 0.92, 0.11] },
    PartBox { kind: Kind::Leg, side: Side::Left, min: [0.00, 0.22, -0.14], max: [0.22, 0.72, 0.14] },
    PartBox { kind: Kind::Foot, side: Side::Left, min: [0.00, 0.00, -0.14], max: [0.22, 0.22, 0.18] },
    PartBox { kind: Kind::Leg, side: Side::Right, min: [-0.22, 0.22, -0.14], max: [0.00, 0.72, 0.14] },
    PartBox { kind: Kind::Foot, side: Side::Right, min: [-0.22, 0.00, -0.14], max: [0.00, 0.22, 0.18] },
];

/// Crouching humanoid hitboxes (10 boxes; total height ~1.52 m).
const CROUCHING_BOXES: [PartBox; 10] = [
    PartBox { kind: Kind::Head, side: Side::Center, min: [-0.20, 1.12, -0.12], max: [0.20, 1.52, 0.28] },
    PartBox { kind: Kind::Torso, side: Side::Center, min: [-0.22, 0.56, -0.16], max: [0.22, 1.12, 0.18] },
    PartBox { kind: Kind::Arm, side: Side::Left, min: [0.22, 0.74, -0.10], max: [0.40, 1.12, 0.16] },
    PartBox { kind: Kind::Hand, side: Side::Left, min: [0.22, 0.54, -0.08], max: [0.40, 0.74, 0.18] },
    PartBox { kind: Kind::Arm, side: Side::Right, min: [-0.40, 0.74, -0.10], max: [-0.22, 1.12, 0.16] },
    PartBox { kind: Kind::Hand, side: Side::Right, min: [-0.40, 0.54, -0.08], max: [-0.22, 0.74, 0.18] },
    PartBox { kind: Kind::Leg, side: Side::Left, min: [0.00, 0.18, -0.18], max: [0.22, 0.56, 0.12] },
    PartBox { kind: Kind::Foot, side: Side::Left, min: [0.00, 0.00, -0.16], max: [0.22, 0.18, 0.16] },
    PartBox { kind: Kind::Leg, side: Side::Right, min: [-0.22, 0.18, -0.18], max: [0.00, 0.56, 0.12] },
    PartBox { kind: Kind::Foot, side: Side::Right, min: [-0.22, 0.00, -0.16], max: [0.00, 0.18, 0.16] },
];

/// Prone / crawling humanoid hitboxes (10 boxes; height <= 0.56 m, lying along `+Z` forward).
const PRONE_BOXES: [PartBox; 10] = [
    PartBox { kind: Kind::Head, side: Side::Center, min: [-0.20, 0.10, 0.45], max: [0.20, 0.52, 0.88] },
    PartBox { kind: Kind::Torso, side: Side::Center, min: [-0.22, 0.08, -0.20], max: [0.22, 0.48, 0.45] },
    PartBox { kind: Kind::Arm, side: Side::Left, min: [0.22, 0.08, 0.00], max: [0.40, 0.40, 0.45] },
    PartBox { kind: Kind::Hand, side: Side::Left, min: [0.22, 0.04, 0.45], max: [0.40, 0.32, 0.68] },
    PartBox { kind: Kind::Arm, side: Side::Right, min: [-0.40, 0.08, 0.00], max: [-0.22, 0.40, 0.45] },
    PartBox { kind: Kind::Hand, side: Side::Right, min: [-0.40, 0.04, 0.45], max: [-0.22, 0.32, 0.68] },
    PartBox { kind: Kind::Leg, side: Side::Left, min: [0.00, 0.06, -0.68], max: [0.22, 0.38, -0.20] },
    PartBox { kind: Kind::Foot, side: Side::Left, min: [0.00, 0.00, -0.90], max: [0.22, 0.30, -0.68] },
    PartBox { kind: Kind::Leg, side: Side::Right, min: [-0.22, 0.06, -0.68], max: [0.00, 0.38, -0.20] },
    PartBox { kind: Kind::Foot, side: Side::Right, min: [-0.22, 0.00, -0.90], max: [0.00, 0.30, -0.68] },
];

/// Returns the per-part hitbox table for a humanoid colonist in `pose`.
pub fn humanoid_boxes(pose: Pose) -> &'static [PartBox] {
    match pose {
        Pose::Standing => &STANDING_BOXES,
        Pose::Crouching => &CROUCHING_BOXES,
        Pose::Prone => &PRONE_BOXES,
    }
}

/// Unit look direction from yaw and pitch in degrees (Minecraft view-vector convention).
pub fn look_dir(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let yaw = f64::from(yaw_deg).to_radians();
    let pitch = f64::from(pitch_deg).to_radians();
    let cos_p = pitch.cos();
    [-yaw.sin() * cos_p, -pitch.sin(), yaw.cos() * cos_p]
}

/// Transforms a world-space point into the target's local frame.
pub fn world_to_local(point: [f64; 3], target: TargetTransform) -> [f32; 3] {
    let dx = point[0] - target.pos[0];
    let dy = point[1] - target.pos[1];
    let dz = point[2] - target.pos[2];
    world_dir_to_local([dx, dy, dz], target.yaw_deg)
}

/// Transforms a local hitbox point into world coordinates.
pub fn local_to_world(point: [f32; 3], target: TargetTransform) -> [f64; 3] {
    let yaw = f64::from(target.yaw_deg).to_radians();
    let (s, c) = yaw.sin_cos();
    let [x, y, z] = point.map(f64::from);
    [target.pos[0] + x * c - z * s, target.pos[1] + y, target.pos[2] + x * s + z * c]
}

/// Rotates a world-space vector into the target's local frame (by `-yaw_deg` around `+Y`).
///
/// With yaw `0` facing `+Z`, forward is `(-sin(y), 0, cos(y))` and left (`+X`) is `(cos(y), 0, sin(y))`.
pub fn world_dir_to_local(v: [f64; 3], yaw_deg: f32) -> [f32; 3] {
    let yaw = f64::from(yaw_deg).to_radians();
    let s = yaw.sin();
    let c = yaw.cos();
    let lx = v[0] * c + v[2] * s;
    let lz = -v[0] * s + v[2] * c;
    [lx as f32, v[1] as f32, lz as f32]
}

/// Slab-method ray-AABB intersection on `[0.0, max_t]`. Returns entry distance `t` if hit.
pub fn ray_aabb(origin: [f32; 3], dir: [f32; 3], min: [f32; 3], max: [f32; 3], max_t: f32) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;
    for i in 0..3 {
        let d = dir[i];
        if d.abs() < 1e-6 {
            if origin[i] < min[i] || origin[i] > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (min[i] - origin[i]) * inv;
            let mut t2 = (max[i] - origin[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

/// Squared distance from point `p` to an AABB `[min, max]`.
fn point_aabb_dist_sq(p: [f32; 3], min: [f32; 3], max: [f32; 3]) -> f32 {
    let mut d2 = 0.0_f32;
    for i in 0..3 {
        let v = p[i];
        if v < min[i] {
            let diff = min[i] - v;
            d2 += diff * diff;
        } else if v > max[i] {
            let diff = v - max[i];
            d2 += diff * diff;
        }
    }
    d2
}

/// Closest point on the ray segment `origin + t * dir` (`t in [0, max_t]`) to point `q`.
fn closest_point_on_segment(origin: [f32; 3], dir: [f32; 3], max_t: f32, q: [f32; 3]) -> [f32; 3] {
    let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
    if len_sq < 1e-12 {
        return origin;
    }
    let rel = [q[0] - origin[0], q[1] - origin[1], q[2] - origin[2]];
    let t = ((rel[0] * dir[0] + rel[1] * dir[1] + rel[2] * dir[2]) / len_sq).clamp(0.0, max_t);
    [origin[0] + dir[0] * t, origin[1] + dir[1] * t, origin[2] + dir[2] * t]
}

fn nearest_box_to_point(boxes: &[PartBox], p: [f32; 3]) -> HitPart {
    let mut best = boxes[0];
    let mut best_d2 = f32::INFINITY;
    for &b in boxes {
        let d2 = point_aabb_dist_sq(p, b.min, b.max);
        if d2 < best_d2 {
            best_d2 = d2;
            best = b;
        }
    }
    HitPart::new(best.kind, best.side)
}

fn nearest_box_to_ray(boxes: &[PartBox], origin: [f32; 3], dir: [f32; 3], max_t: f32) -> HitPart {
    let mut best = boxes[0];
    let mut best_d2 = f32::INFINITY;
    for &b in boxes {
        let center = [
            0.5 * (b.min[0] + b.max[0]),
            0.5 * (b.min[1] + b.max[1]),
            0.5 * (b.min[2] + b.max[2]),
        ];
        let closest = closest_point_on_segment(origin, dir, max_t, center);
        let d2 = point_aabb_dist_sq(closest, b.min, b.max);
        if d2 < best_d2 {
            best_d2 = d2;
            best = b;
        }
    }
    HitPart::new(best.kind, best.side)
}

/// Whether a melee ray from `eye` along `dir` can have hit `target` with attack range `reach`.
pub fn melee_ray_possible(eye: [f64; 3], dir: [f64; 3], reach: f64, target: TargetTransform) -> bool {
    let finite = eye.iter().chain(&dir).chain(&target.pos).all(|v| v.is_finite());
    if !finite || !target.yaw_deg.is_finite() || !reach.is_finite() || reach <= 0.0 {
        return false;
    }
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !len.is_finite() || len < 1e-6 {
        return false;
    }
    let origin = world_to_local(eye, target);
    let dir = world_dir_to_local([dir[0] / len, dir[1] / len, dir[2] / len], target.yaw_deg);
    let max_t = (reach + MELEE_REACH_SLACK) as f32;
    let min_cos = MELEE_MAX_ANGLE_DEG.to_radians().cos();
    humanoid_boxes(target.pose).iter().any(|b| {
        if point_aabb_dist_sq(origin, b.min, b.max) > max_t * max_t {
            return false;
        }
        if ray_aabb(origin, dir, b.min, b.max, f32::MAX).is_some() {
            return true;
        }
        let center = std::array::from_fn(|i| 0.5 * (b.min[i] + b.max[i]));
        let along = closest_point_on_segment(origin, dir, max_t, center);
        let to: [f32; 3] = std::array::from_fn(|i| along[i].clamp(b.min[i], b.max[i]) - origin[i]);
        let dist = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
        dist < 1e-6 || (dir[0] * to[0] + dir[1] * to[1] + dir[2] * to[2]) / dist >= min_cos
    })
}

/// Resolves which body part a world-space aim ray `(origin, dir)` up to `max_dist` strikes on `target`.
///
/// Picks the closest directly intersected part box; if the ray grazes the outer entity hull without
/// piercing a limb box, snaps to the nearest part box along the ray so valid hits never vanish.
pub fn resolve_ray(origin: [f64; 3], dir: [f64; 3], max_dist: f32, target: TargetTransform) -> HitPart {
    let boxes = humanoid_boxes(target.pose);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !len.is_finite() || len < 1e-6 {
        return HitPart::new(Kind::Torso, Side::Center);
    }
    let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
    let l_origin = world_to_local(origin, target);
    let l_dir = world_dir_to_local(unit, target.yaw_deg);
    let max_t = max_dist.max(0.0);

    let mut hit: Option<(f32, PartBox)> = None;
    for &b in boxes {
        if let Some(t) = ray_aabb(l_origin, l_dir, b.min, b.max, max_t) {
            if hit.is_none_or(|(best_t, _)| t < best_t) {
                hit = Some((t, b));
            }
        }
    }
    match hit {
        Some((_, b)) => HitPart::new(b.kind, b.side),
        None => nearest_box_to_ray(boxes, l_origin, l_dir, max_t),
    }
}

/// Resolves which body part a swept projectile segment `(start -> end)` strikes on `target`.
///
/// Extends the segment slightly past `end` (0.35 m) so an impact reported on the outer entity AABB
/// still pierces the aligned body-part box; falls back to the nearest box to `end`.
pub fn resolve_segment(start: [f64; 3], end: [f64; 3], target: TargetTransform) -> HitPart {
    let boxes = humanoid_boxes(target.pose);
    let delta = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let seg_len = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    if !seg_len.is_finite() || seg_len < 1e-5 {
        return resolve_point(end, target);
    }
    let unit = [delta[0] / seg_len, delta[1] / seg_len, delta[2] / seg_len];
    let l_start = world_to_local(start, target);
    let l_dir = world_dir_to_local(unit, target.yaw_deg);
    let max_t = seg_len as f32 + 0.35;

    let mut hit: Option<(f32, PartBox)> = None;
    for &b in boxes {
        if let Some(t) = ray_aabb(l_start, l_dir, b.min, b.max, max_t) {
            if hit.is_none_or(|(best_t, _)| t < best_t) {
                hit = Some((t, b));
            }
        }
    }
    match hit {
        Some((_, b)) => HitPart::new(b.kind, b.side),
        None => resolve_point(end, target),
    }
}

/// Resolves which body part a world-space contact `point` maps to on `target`.
pub fn resolve_point(point: [f64; 3], target: TargetTransform) -> HitPart {
    let boxes = humanoid_boxes(target.pose);
    let local = world_to_local(point, target);
    nearest_box_to_point(boxes, local)
}

#[cfg(test)]
#[path = "tests/hitscan_tests.rs"]
mod tests;
