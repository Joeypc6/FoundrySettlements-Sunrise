//! Per-part humanoid hitboxes and hit-scan ray/segment resolution for colonists (issue #93).
//!
//! Pure Rust, no engine types. Transforms world-space melee aim rays or projectile impact segments
//! into a target's local frame (origin at feet center, `+Y` up, `+Z` forward along body yaw,
//! `+X` target's left, `-X` target's right) and resolves the exact outer [`Kind`] + [`Side`] struck.

use super::body::{Body, Kind, Side};
use super::health::{BIRD, FISH, GOLEM, HUMANOID, INSECT, QUADRUPED, SLIME, UNDEAD_HUMANOID};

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
    /// Down on its back: the standing body laid down as it is drawn (`citizens::lay_on_ground`), head forward.
    Supine,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxHit {
    pub t_enter: f32,
    pub t_exit: f32,
    pub normal: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitRay {
    pub part: HitPart,
    pub pose: Pose,
    pub local_entry: [f32; 3],
    pub local_dir: [f32; 3],
    pub cos_angle: f32,
    pub direct: bool,
    /// The projectile was on fire: it burns the struck part too.
    pub burning: bool,
    /// Share (0..=1) of the weapon's penetration this blow has: below 1 for an arrow from a half-drawn bow.
    pub force: f32,
}

/// Blocks per tick at which an arrow pierces with its bow's full penetration: what skeletons and pillagers shoot.
const FULL_ARROW_SPEED: f64 = 1.6;

/// The share of its penetration an arrow has at `speed` blocks per tick; an unknown speed counts as full.
pub fn arrow_force(speed: Option<f64>) -> f32 {
    speed.filter(|s| s.is_finite() && *s > 0.0).map_or(1.0, |s| (s / FULL_ARROW_SPEED).min(1.0) as f32)
}

impl HitRay {
    pub const fn surface(part: HitPart, pose: Pose) -> Self {
        Self {
            part,
            pose,
            local_entry: [0.0; 3],
            local_dir: [0.0, 0.0, -1.0],
            cos_angle: 0.0,
            direct: false,
            burning: false,
            force: 1.0,
        }
    }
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

/// Standing humanoid hitboxes (11 boxes; total height ~1.90 m, matching the 0.6 x 1.95 colonist hull).
///
/// Local space: `+X` = left, `-X` = right, `+Y` = up from feet, `+Z` = front.
const STANDING_BOXES: [PartBox; 11] = [
    PartBox { kind: Kind::Head, side: Side::Center, min: [-0.20, 1.50, -0.20], max: [0.20, 1.90, 0.20] },
    PartBox { kind: Kind::Neck, side: Side::Center, min: [-0.10, 1.38, -0.10], max: [0.10, 1.50, 0.10] },
    PartBox { kind: Kind::Torso, side: Side::Center, min: [-0.22, 0.72, -0.14], max: [0.22, 1.38, 0.14] },
    PartBox { kind: Kind::Arm, side: Side::Left, min: [0.22, 0.92, -0.12], max: [0.40, 1.44, 0.12] },
    PartBox { kind: Kind::Hand, side: Side::Left, min: [0.22, 0.70, -0.11], max: [0.40, 0.92, 0.11] },
    PartBox { kind: Kind::Arm, side: Side::Right, min: [-0.40, 0.92, -0.12], max: [-0.22, 1.44, 0.12] },
    PartBox { kind: Kind::Hand, side: Side::Right, min: [-0.40, 0.70, -0.11], max: [-0.22, 0.92, 0.11] },
    PartBox { kind: Kind::Leg, side: Side::Left, min: [0.00, 0.22, -0.14], max: [0.22, 0.72, 0.14] },
    PartBox { kind: Kind::Foot, side: Side::Left, min: [0.00, 0.00, -0.14], max: [0.22, 0.22, 0.18] },
    PartBox { kind: Kind::Leg, side: Side::Right, min: [-0.22, 0.22, -0.14], max: [0.00, 0.72, 0.14] },
    PartBox { kind: Kind::Foot, side: Side::Right, min: [-0.22, 0.00, -0.14], max: [0.00, 0.22, 0.18] },
];

/// Crouching humanoid hitboxes (11 boxes; total height ~1.52 m).
const CROUCHING_BOXES: [PartBox; 11] = [
    PartBox { kind: Kind::Head, side: Side::Center, min: [-0.20, 1.18, -0.12], max: [0.20, 1.52, 0.28] },
    PartBox { kind: Kind::Neck, side: Side::Center, min: [-0.10, 1.08, -0.08], max: [0.10, 1.18, 0.12] },
    PartBox { kind: Kind::Torso, side: Side::Center, min: [-0.22, 0.56, -0.16], max: [0.22, 1.08, 0.18] },
    PartBox { kind: Kind::Arm, side: Side::Left, min: [0.22, 0.74, -0.10], max: [0.40, 1.12, 0.16] },
    PartBox { kind: Kind::Hand, side: Side::Left, min: [0.22, 0.54, -0.08], max: [0.40, 0.74, 0.18] },
    PartBox { kind: Kind::Arm, side: Side::Right, min: [-0.40, 0.74, -0.10], max: [-0.22, 1.12, 0.16] },
    PartBox { kind: Kind::Hand, side: Side::Right, min: [-0.40, 0.54, -0.08], max: [-0.22, 0.74, 0.18] },
    PartBox { kind: Kind::Leg, side: Side::Left, min: [0.00, 0.18, -0.18], max: [0.22, 0.56, 0.12] },
    PartBox { kind: Kind::Foot, side: Side::Left, min: [0.00, 0.00, -0.16], max: [0.22, 0.18, 0.16] },
    PartBox { kind: Kind::Leg, side: Side::Right, min: [-0.22, 0.18, -0.18], max: [0.00, 0.56, 0.12] },
    PartBox { kind: Kind::Foot, side: Side::Right, min: [-0.22, 0.00, -0.16], max: [0.00, 0.18, 0.16] },
];

/// Prone / crawling humanoid hitboxes (11 boxes; height <= 0.56 m, lying along `+Z` forward).
const PRONE_BOXES: [PartBox; 11] = [
    PartBox { kind: Kind::Head, side: Side::Center, min: [-0.20, 0.10, 0.52], max: [0.20, 0.52, 0.88] },
    PartBox { kind: Kind::Neck, side: Side::Center, min: [-0.10, 0.12, 0.40], max: [0.10, 0.42, 0.52] },
    PartBox { kind: Kind::Torso, side: Side::Center, min: [-0.22, 0.08, -0.20], max: [0.22, 0.48, 0.40] },
    PartBox { kind: Kind::Arm, side: Side::Left, min: [0.22, 0.08, 0.00], max: [0.40, 0.40, 0.45] },
    PartBox { kind: Kind::Hand, side: Side::Left, min: [0.22, 0.04, 0.45], max: [0.40, 0.32, 0.68] },
    PartBox { kind: Kind::Arm, side: Side::Right, min: [-0.40, 0.08, 0.00], max: [-0.22, 0.40, 0.45] },
    PartBox { kind: Kind::Hand, side: Side::Right, min: [-0.40, 0.04, 0.45], max: [-0.22, 0.32, 0.68] },
    PartBox { kind: Kind::Leg, side: Side::Left, min: [0.00, 0.06, -0.68], max: [0.22, 0.38, -0.20] },
    PartBox { kind: Kind::Foot, side: Side::Left, min: [0.00, 0.00, -0.90], max: [0.22, 0.30, -0.68] },
    PartBox { kind: Kind::Leg, side: Side::Right, min: [-0.22, 0.06, -0.68], max: [0.00, 0.38, -0.20] },
    PartBox { kind: Kind::Foot, side: Side::Right, min: [-0.22, 0.00, -0.90], max: [0.00, 0.30, -0.68] },
];

/// How far a body on its back is drawn behind where it stands (so that it is centred there) and above the ground.
pub const SUPINE_BACK: f32 = 0.85;
pub const SUPINE_LIFT: f32 = 0.15;

/// A box of the standing body as it lies on its back: left stays the body's left (now `-X`), its front is up and its
/// head forward.
const fn supine(b: PartBox) -> PartBox {
    PartBox {
        kind: b.kind,
        side: b.side,
        min: [-b.max[0], b.min[2] + SUPINE_LIFT, b.min[1] - SUPINE_BACK],
        max: [-b.min[0], b.max[2] + SUPINE_LIFT, b.max[1] - SUPINE_BACK],
    }
}

/// A point of a body on its back, in the standing body's frame.
fn upright([x, y, z]: [f32; 3]) -> [f32; 3] {
    [-x, z + SUPINE_BACK, y - SUPINE_LIFT]
}

/// Hitboxes of a humanoid on its back.
const SUPINE_BOXES: [PartBox; 11] = {
    let mut boxes = STANDING_BOXES;
    let mut i = 0;
    while i < boxes.len() {
        boxes[i] = supine(boxes[i]);
        i += 1;
    }
    boxes
};

struct OrganLayout {
    kind: Kind,
    side: Side,
    lr: [f32; 2],
    bt: [f32; 2],
    bf: [f32; 2],
}

const HEAD_ORGANS: [OrganLayout; 1] = [
    OrganLayout { kind: Kind::Brain, side: Side::Center, lr: [0.18, 0.82], bt: [0.35, 0.86], bf: [0.16, 0.84] },
];

const TORSO_ORGANS: [OrganLayout; 8] = [
    OrganLayout { kind: Kind::Heart, side: Side::Center, lr: [0.44, 0.68], bt: [0.56, 0.78], bf: [0.44, 0.78] },
    OrganLayout { kind: Kind::Lung, side: Side::Left, lr: [0.62, 0.86], bt: [0.54, 0.88], bf: [0.26, 0.78] },
    OrganLayout { kind: Kind::Lung, side: Side::Right, lr: [0.14, 0.38], bt: [0.54, 0.88], bf: [0.26, 0.78] },
    OrganLayout { kind: Kind::Liver, side: Side::Center, lr: [0.16, 0.50], bt: [0.30, 0.54], bf: [0.38, 0.80] },
    OrganLayout { kind: Kind::Stomach, side: Side::Center, lr: [0.50, 0.84], bt: [0.26, 0.52], bf: [0.38, 0.80] },
    OrganLayout { kind: Kind::Kidney, side: Side::Left, lr: [0.60, 0.84], bt: [0.18, 0.42], bf: [0.16, 0.40] },
    OrganLayout { kind: Kind::Kidney, side: Side::Right, lr: [0.16, 0.40], bt: [0.18, 0.42], bf: [0.16, 0.40] },
    OrganLayout { kind: Kind::Spine, side: Side::Center, lr: [0.40, 0.60], bt: [0.10, 0.90], bf: [0.14, 0.34] },
];

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn organ_box(parent: PartBox, pose: Pose, layout: &OrganLayout) -> PartBox {
    let x_min = lerp(parent.min[0], parent.max[0], layout.lr[0]);
    let x_max = lerp(parent.min[0], parent.max[0], layout.lr[1]);
    let (y_min, y_max, z_min, z_max) = match pose {
        // A body on its back takes its standing organs, laid down (`inner_organ_boxes`).
        Pose::Standing | Pose::Crouching | Pose::Supine => (
            lerp(parent.min[1], parent.max[1], layout.bt[0]),
            lerp(parent.min[1], parent.max[1], layout.bt[1]),
            lerp(parent.min[2], parent.max[2], layout.bf[0]),
            lerp(parent.min[2], parent.max[2], layout.bf[1]),
        ),
        Pose::Prone => (
            lerp(parent.max[1], parent.min[1], layout.bf[1]),
            lerp(parent.max[1], parent.min[1], layout.bf[0]),
            lerp(parent.min[2], parent.max[2], layout.bt[0]),
            lerp(parent.min[2], parent.max[2], layout.bt[1]),
        ),
    };
    PartBox { kind: layout.kind, side: layout.side, min: [x_min, y_min, z_min], max: [x_max, y_max, z_max] }
}

pub fn inner_organ_boxes(pose: Pose, outer: HitPart) -> Vec<PartBox> {
    if pose == Pose::Supine {
        return inner_organ_boxes(Pose::Standing, outer).into_iter().map(supine).collect();
    }
    let layouts: &[OrganLayout] = match outer.kind {
        Kind::Head => &HEAD_ORGANS,
        Kind::Torso => &TORSO_ORGANS,
        _ => return Vec::new(),
    };
    let Some(&parent) = humanoid_boxes(pose).iter().find(|b| b.kind == outer.kind && b.side == outer.side) else {
        return Vec::new();
    };
    layouts.iter().map(|l| organ_box(parent, pose, l)).collect()
}

/// Face parts on the front of an upright head: left-to-right and bottom-to-top shares of the head box.
const FACE_PARTS: [(Kind, Side, [f32; 2], [f32; 2]); 4] = [
    (Kind::Eye, Side::Left, [0.60, 0.84], [0.58, 0.74]),
    (Kind::Eye, Side::Right, [0.16, 0.40], [0.58, 0.74]),
    (Kind::Nose, Side::Center, [0.40, 0.60], [0.34, 0.48]),
    (Kind::Jaw, Side::Center, [0.20, 0.80], [0.00, 0.28]),
];

/// The ear or face part a direct head hit touched on the head's surface.
pub fn surface_part(ray: &HitRay) -> Option<HitPart> {
    if !ray.direct || ray.part.kind != Kind::Head {
        return None;
    }
    // A face that looks up is found as on the standing head.
    let (pose, entry) = if ray.pose == Pose::Supine { (Pose::Standing, upright(ray.local_entry)) } else { (ray.pose, ray.local_entry) };
    let head = humanoid_boxes(pose).iter().find(|b| b.kind == Kind::Head)?;
    let share = |axis: usize| (entry[axis] - head.min[axis]) / (head.max[axis] - head.min[axis]);
    let within = |v: f32, [lo, hi]: [f32; 2]| v >= lo && v <= hi;
    let on = |axis: usize, face: f32| (entry[axis] - face).abs() < 1e-3;
    let (lr, bt, bf) = (share(0), share(1), share(2));
    for (side, face) in [(Side::Left, head.max[0]), (Side::Right, head.min[0])] {
        if on(0, face) && within(bt, [0.35, 0.65]) && within(bf, [0.30, 0.70]) {
            return Some(HitPart::new(Kind::Ear, side));
        }
    }
    if pose == Pose::Prone || !on(2, head.max[2]) {
        return None;
    }
    FACE_PARTS.iter().find(|f| within(lr, f.2) && within(bt, f.3)).map(|f| HitPart::new(f.0, f.1))
}

pub fn organs_along_ray(ray: &HitRay, max_depth: f32) -> Vec<(HitPart, f32)> {
    if !ray.direct || !max_depth.is_finite() || max_depth <= 0.0 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for b in inner_organ_boxes(ray.pose, ray.part) {
        if let Some(t) = ray_aabb(ray.local_entry, ray.local_dir, b.min, b.max, max_depth) {
            hits.push((HitPart::new(b.kind, b.side), t));
        }
    }
    hits.sort_by(|a, b| a.1.total_cmp(&b.1));
    hits
}

/// The boxes `body` no longer has: lost parts with no fitted one in their place.
pub fn lost_parts(body: &Body) -> Vec<(Kind, Side)> {
    humanoid_boxes(Pose::Standing)
        .iter()
        .filter(|b| body.find(b.kind, b.side).is_some_and(|i| body.is_missing(i) && !body.is_covered(i)))
        .map(|b| (b.kind, b.side))
        .collect()
}

/// Returns the per-part hitbox table for a humanoid colonist in `pose`.
pub fn humanoid_boxes(pose: Pose) -> &'static [PartBox] {
    match pose {
        Pose::Standing => &STANDING_BOXES,
        Pose::Crouching => &CROUCHING_BOXES,
        Pose::Prone => &PRONE_BOXES,
        Pose::Supine => &SUPINE_BOXES,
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
    ray_aabb_hit(origin, dir, min, max, max_t).map(|h| h.t_enter)
}

pub fn ray_aabb_hit(origin: [f32; 3], dir: [f32; 3], min: [f32; 3], max: [f32; 3], max_t: f32) -> Option<BoxHit> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;
    let mut normal = [0.0_f32; 3];
    let mut hit_axis = false;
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
            let mut n = [0.0_f32; 3];
            if t1 <= t2 {
                n[i] = -1.0;
            } else {
                std::mem::swap(&mut t1, &mut t2);
                n[i] = 1.0;
            }
            if t1 > tmin {
                tmin = t1;
                normal = n;
                hit_axis = true;
            }
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if !hit_axis {
        // Ray starts inside the box; treat entry as perpendicular to the ray.
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len > 1e-6 {
            normal = [-dir[0] / len, -dir[1] / len, -dir[2] / len];
        }
    }
    Some(BoxHit { t_enter: tmin, t_exit: tmax, normal })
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

fn build_hit_ray(boxes: &[PartBox], pose: Pose, l_origin: [f32; 3], l_dir: [f32; 3], max_t: f32) -> Option<HitRay> {
    let mut best: Option<(BoxHit, PartBox)> = None;
    for &b in boxes {
        if let Some(h) = ray_aabb_hit(l_origin, l_dir, b.min, b.max, max_t) {
            if best.is_none_or(|(bh, _)| h.t_enter < bh.t_enter) {
                best = Some((h, b));
            }
        }
    }
    let (h, b) = best?;
    let local_entry = [
        l_origin[0] + l_dir[0] * h.t_enter,
        l_origin[1] + l_dir[1] * h.t_enter,
        l_origin[2] + l_dir[2] * h.t_enter,
    ];
    let cos_angle = (-(l_dir[0] * h.normal[0] + l_dir[1] * h.normal[1] + l_dir[2] * h.normal[2])).clamp(0.0, 1.0);
    Some(HitRay {
        part: HitPart::new(b.kind, b.side),
        pose,
        local_entry,
        local_dir: l_dir,
        cos_angle,
        direct: true,
        burning: false,
        force: 1.0,
    })
}

/// Whether a melee ray from `eye` along `dir` can have hit `target` with attack range `reach`.
pub fn melee_ray_possible(eye: [f64; 3], dir: [f64; 3], reach: f64, target: TargetTransform) -> bool {
    let boxes = humanoid_boxes(target.pose).iter().map(|b| (b.min, b.max));
    melee_ray_reaches(eye, dir, reach, target, boxes)
}

/// [`melee_ray_possible`] against the boxes of an animal body plan.
pub fn melee_animal_ray_possible(
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
    target: TargetTransform,
    shape: AnimalShape,
    size: Option<[f32; 2]>,
) -> bool {
    let boxes = scaled_animal_boxes(shape, target.pose, size).into_iter().map(|b| (b.min, b.max));
    melee_ray_reaches(eye, dir, reach, target, boxes)
}

fn melee_ray_reaches(
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
    target: TargetTransform,
    mut boxes: impl Iterator<Item = ([f32; 3], [f32; 3])>,
) -> bool {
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
    boxes.any(|(min, max)| {
        if point_aabb_dist_sq(origin, min, max) > max_t * max_t {
            return false;
        }
        if ray_aabb(origin, dir, min, max, f32::MAX).is_some() {
            return true;
        }
        let center = std::array::from_fn(|i| 0.5 * (min[i] + max[i]));
        let along = closest_point_on_segment(origin, dir, max_t, center);
        let to: [f32; 3] = std::array::from_fn(|i| along[i].clamp(min[i], max[i]) - origin[i]);
        let dist = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
        dist < 1e-6 || (dir[0] * to[0] + dir[1] * to[1] + dir[2] * to[2]) / dist >= min_cos
    })
}

/// Like [`resolve_ray`], keeping the local entry point, direction and impact angle.
pub fn resolve_ray_hit(origin: [f64; 3], dir: [f64; 3], max_dist: f32, target: TargetTransform) -> HitRay {
    let boxes = humanoid_boxes(target.pose);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !len.is_finite() || len < 1e-6 {
        return HitRay::surface(HitPart::new(Kind::Torso, Side::Center), target.pose);
    }
    let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
    let l_origin = world_to_local(origin, target);
    let l_dir = world_dir_to_local(unit, target.yaw_deg);
    let max_t = max_dist.max(0.0);
    build_hit_ray(boxes, target.pose, l_origin, l_dir, max_t)
        .unwrap_or_else(|| HitRay::surface(nearest_box_to_ray(boxes, l_origin, l_dir, max_t), target.pose))
}

/// Resolves which body part a world-space aim ray `(origin, dir)` up to `max_dist` strikes on `target`.
///
/// Picks the closest directly intersected part box; if the ray grazes the outer entity hull without
/// piercing a limb box, snaps to the nearest part box along the ray so valid hits never vanish.
pub fn resolve_ray(origin: [f64; 3], dir: [f64; 3], max_dist: f32, target: TargetTransform) -> HitPart {
    resolve_ray_hit(origin, dir, max_dist, target).part
}

pub fn resolve_segment_hit(start: [f64; 3], end: [f64; 3], target: TargetTransform) -> HitRay {
    let boxes = humanoid_boxes(target.pose);
    let delta = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let seg_len = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    if !seg_len.is_finite() || seg_len < 1e-5 {
        return resolve_point_hit(end, target);
    }
    let unit = [delta[0] / seg_len, delta[1] / seg_len, delta[2] / seg_len];
    let l_start = world_to_local(start, target);
    let l_dir = world_dir_to_local(unit, target.yaw_deg);
    let max_t = seg_len as f32 + 0.35;
    build_hit_ray(boxes, target.pose, l_start, l_dir, max_t)
        .unwrap_or_else(|| resolve_point_hit(end, target))
}

/// Resolves which body part a swept projectile segment `(start -> end)` strikes on `target`.
///
/// Extends the segment slightly past `end` (0.35 m) so an impact reported on the outer entity AABB
/// still pierces the aligned body-part box; falls back to the nearest box to `end`.
pub fn resolve_segment(start: [f64; 3], end: [f64; 3], target: TargetTransform) -> HitPart {
    resolve_segment_hit(start, end, target).part
}

pub fn resolve_point_hit(point: [f64; 3], target: TargetTransform) -> HitRay {
    HitRay::surface(resolve_point(point, target), target.pose)
}

/// Resolves which body part a world-space contact `point` maps to on `target`.
pub fn resolve_point(point: [f64; 3], target: TargetTransform) -> HitPart {
    let boxes = humanoid_boxes(target.pose);
    let local = world_to_local(point, target);
    nearest_box_to_point(boxes, local)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyBox {
    pub part: &'static str,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnimalShape {
    Quadruped,
    Bird,
    Tall,
    TallHumanoid,
    Insect,
    Fish,
    Slime,
}

impl AnimalShape {
    pub fn for_plan(plan_id: &str, width: f32, height: f32) -> Self {
        let valid = width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0;
        match plan_id {
            QUADRUPED => {
                if valid && (height >= width * 1.8 || (height >= 2.0 && height >= width * 1.35)) {
                    AnimalShape::Tall
                } else {
                    AnimalShape::Quadruped
                }
            }
            BIRD => AnimalShape::Bird,
            HUMANOID | UNDEAD_HUMANOID | GOLEM => AnimalShape::TallHumanoid,
            INSECT => AnimalShape::Insect,
            FISH => AnimalShape::Fish,
            SLIME => AnimalShape::Slime,
            _ => {
                if valid && height >= width * 1.8 {
                    AnimalShape::Tall
                } else if valid && width <= 0.55 && height > width {
                    AnimalShape::Bird
                } else {
                    AnimalShape::Quadruped
                }
            }
        }
    }

    pub fn reference_size(self) -> [f32; 2] {
        match self {
            AnimalShape::Quadruped => [0.9, 1.4],
            AnimalShape::Bird => [0.4, 0.7],
            AnimalShape::Tall => [0.9, 1.9],
            AnimalShape::TallHumanoid => [0.6, 1.95],
            AnimalShape::Insect => [1.4, 0.9],
            AnimalShape::Fish => [0.7, 0.4],
            AnimalShape::Slime => [1.0, 1.0],
        }
    }
}

const QUADRUPED_STANDING: [BodyBox; 11] = [
    BodyBox { part: "head", min: [-0.22, 0.90, 0.45], max: [0.22, 1.38, 0.85] },
    BodyBox { part: "neck", min: [-0.18, 0.80, 0.25], max: [0.18, 1.18, 0.48] },
    BodyBox { part: "torso", min: [-0.36, 0.50, -0.55], max: [0.36, 1.18, 0.30] },
    BodyBox { part: "front_left_leg", min: [0.10, 0.14, 0.08], max: [0.34, 0.52, 0.32] },
    BodyBox { part: "front_left_foot", min: [0.10, 0.00, 0.08], max: [0.34, 0.14, 0.34] },
    BodyBox { part: "front_right_leg", min: [-0.34, 0.14, 0.08], max: [-0.10, 0.52, 0.32] },
    BodyBox { part: "front_right_foot", min: [-0.34, 0.00, 0.08], max: [-0.10, 0.14, 0.34] },
    BodyBox { part: "rear_left_leg", min: [0.10, 0.14, -0.52], max: [0.34, 0.52, -0.28] },
    BodyBox { part: "rear_left_foot", min: [0.10, 0.00, -0.52], max: [0.34, 0.14, -0.26] },
    BodyBox { part: "rear_right_leg", min: [-0.34, 0.14, -0.52], max: [-0.10, 0.52, -0.28] },
    BodyBox { part: "rear_right_foot", min: [-0.34, 0.00, -0.52], max: [-0.10, 0.14, -0.26] },
];

const QUADRUPED_PRONE: [BodyBox; 11] = [
    BodyBox { part: "head", min: [-0.20, 0.08, 0.45], max: [0.20, 0.44, 0.82] },
    BodyBox { part: "neck", min: [-0.16, 0.08, 0.24], max: [0.16, 0.40, 0.45] },
    BodyBox { part: "torso", min: [-0.36, 0.06, -0.52], max: [0.36, 0.48, 0.24] },
    BodyBox { part: "front_left_leg", min: [0.36, 0.04, 0.04], max: [0.60, 0.28, 0.28] },
    BodyBox { part: "front_left_foot", min: [0.60, 0.00, 0.04], max: [0.74, 0.20, 0.28] },
    BodyBox { part: "front_right_leg", min: [-0.60, 0.04, 0.04], max: [-0.36, 0.28, 0.28] },
    BodyBox { part: "front_right_foot", min: [-0.74, 0.00, 0.04], max: [-0.60, 0.20, 0.28] },
    BodyBox { part: "rear_left_leg", min: [0.36, 0.04, -0.48], max: [0.60, 0.28, -0.24] },
    BodyBox { part: "rear_left_foot", min: [0.60, 0.00, -0.48], max: [0.74, 0.20, -0.24] },
    BodyBox { part: "rear_right_leg", min: [-0.60, 0.04, -0.48], max: [-0.36, 0.28, -0.24] },
    BodyBox { part: "rear_right_foot", min: [-0.74, 0.00, -0.48], max: [-0.60, 0.20, -0.24] },
];

const BIRD_STANDING: [BodyBox; 9] = [
    BodyBox { part: "beak", min: [-0.06, 0.48, 0.22], max: [0.06, 0.58, 0.34] },
    BodyBox { part: "head", min: [-0.11, 0.46, 0.04], max: [0.11, 0.70, 0.22] },
    BodyBox { part: "neck", min: [-0.09, 0.36, 0.02], max: [0.09, 0.48, 0.16] },
    BodyBox { part: "torso", min: [-0.18, 0.20, -0.22], max: [0.18, 0.48, 0.12] },
    BodyBox { part: "tail", min: [-0.12, 0.26, -0.34], max: [0.12, 0.44, -0.22] },
    BodyBox { part: "left_leg", min: [0.03, 0.06, -0.06], max: [0.13, 0.20, 0.06] },
    BodyBox { part: "left_foot", min: [0.02, 0.00, -0.06], max: [0.14, 0.06, 0.10] },
    BodyBox { part: "right_leg", min: [-0.13, 0.06, -0.06], max: [-0.03, 0.20, 0.06] },
    BodyBox { part: "right_foot", min: [-0.14, 0.00, -0.06], max: [-0.02, 0.06, 0.10] },
];

const BIRD_PRONE: [BodyBox; 9] = [
    BodyBox { part: "beak", min: [-0.06, 0.10, 0.24], max: [0.06, 0.20, 0.36] },
    BodyBox { part: "head", min: [-0.11, 0.08, 0.08], max: [0.11, 0.30, 0.24] },
    BodyBox { part: "neck", min: [-0.09, 0.08, 0.00], max: [0.09, 0.24, 0.10] },
    BodyBox { part: "torso", min: [-0.18, 0.04, -0.24], max: [0.18, 0.32, 0.04] },
    BodyBox { part: "tail", min: [-0.12, 0.06, -0.36], max: [0.12, 0.24, -0.24] },
    BodyBox { part: "left_leg", min: [0.18, 0.02, -0.10], max: [0.28, 0.14, 0.04] },
    BodyBox { part: "left_foot", min: [0.28, 0.00, -0.10], max: [0.36, 0.10, 0.06] },
    BodyBox { part: "right_leg", min: [-0.28, 0.02, -0.10], max: [-0.18, 0.14, 0.04] },
    BodyBox { part: "right_foot", min: [-0.36, 0.00, -0.10], max: [-0.28, 0.10, 0.06] },
];

const TALL_STANDING: [BodyBox; 11] = [
    BodyBox { part: "head", min: [-0.20, 1.48, 0.22], max: [0.20, 1.90, 0.62] },
    BodyBox { part: "neck", min: [-0.16, 1.05, 0.16], max: [0.16, 1.50, 0.44] },
    BodyBox { part: "torso", min: [-0.36, 0.68, -0.52], max: [0.36, 1.24, 0.30] },
    BodyBox { part: "front_left_leg", min: [0.10, 0.16, 0.06], max: [0.32, 0.70, 0.28] },
    BodyBox { part: "front_left_foot", min: [0.10, 0.00, 0.06], max: [0.32, 0.16, 0.30] },
    BodyBox { part: "front_right_leg", min: [-0.32, 0.16, 0.06], max: [-0.10, 0.70, 0.28] },
    BodyBox { part: "front_right_foot", min: [-0.32, 0.00, 0.06], max: [-0.10, 0.16, 0.30] },
    BodyBox { part: "rear_left_leg", min: [0.10, 0.16, -0.48], max: [0.32, 0.70, -0.26] },
    BodyBox { part: "rear_left_foot", min: [0.10, 0.00, -0.48], max: [0.32, 0.16, -0.24] },
    BodyBox { part: "rear_right_leg", min: [-0.32, 0.16, -0.48], max: [-0.10, 0.70, -0.26] },
    BodyBox { part: "rear_right_foot", min: [-0.32, 0.00, -0.48], max: [-0.10, 0.16, -0.24] },
];

const TALL_PRONE: [BodyBox; 11] = [
    BodyBox { part: "head", min: [-0.20, 0.08, 0.54], max: [0.20, 0.46, 0.92] },
    BodyBox { part: "neck", min: [-0.16, 0.08, 0.24], max: [0.16, 0.40, 0.54] },
    BodyBox { part: "torso", min: [-0.36, 0.06, -0.52], max: [0.36, 0.48, 0.24] },
    BodyBox { part: "front_left_leg", min: [0.36, 0.04, 0.04], max: [0.64, 0.28, 0.26] },
    BodyBox { part: "front_left_foot", min: [0.64, 0.00, 0.04], max: [0.80, 0.20, 0.26] },
    BodyBox { part: "front_right_leg", min: [-0.64, 0.04, 0.04], max: [-0.36, 0.28, 0.26] },
    BodyBox { part: "front_right_foot", min: [-0.80, 0.00, 0.04], max: [-0.64, 0.20, 0.26] },
    BodyBox { part: "rear_left_leg", min: [0.36, 0.04, -0.48], max: [0.64, 0.28, -0.26] },
    BodyBox { part: "rear_left_foot", min: [0.64, 0.00, -0.48], max: [0.80, 0.20, -0.26] },
    BodyBox { part: "rear_right_leg", min: [-0.64, 0.04, -0.48], max: [-0.36, 0.28, -0.26] },
    BodyBox { part: "rear_right_foot", min: [-0.80, 0.00, -0.48], max: [-0.64, 0.20, -0.26] },
];

const TALL_HUMANOID_STANDING: [BodyBox; 10] = [
    BodyBox { part: "head", min: [-0.20, 1.45, -0.20], max: [0.20, 1.90, 0.20] },
    BodyBox { part: "torso", min: [-0.22, 0.72, -0.14], max: [0.22, 1.45, 0.14] },
    BodyBox { part: "left_arm", min: [0.22, 0.92, -0.12], max: [0.40, 1.44, 0.12] },
    BodyBox { part: "left_hand", min: [0.22, 0.70, -0.11], max: [0.40, 0.92, 0.11] },
    BodyBox { part: "right_arm", min: [-0.40, 0.92, -0.12], max: [-0.22, 1.44, 0.12] },
    BodyBox { part: "right_hand", min: [-0.40, 0.70, -0.11], max: [-0.22, 0.92, 0.11] },
    BodyBox { part: "left_leg", min: [0.00, 0.22, -0.14], max: [0.22, 0.72, 0.14] },
    BodyBox { part: "left_foot", min: [0.00, 0.00, -0.14], max: [0.22, 0.22, 0.18] },
    BodyBox { part: "right_leg", min: [-0.22, 0.22, -0.14], max: [0.00, 0.72, 0.14] },
    BodyBox { part: "right_foot", min: [-0.22, 0.00, -0.14], max: [0.00, 0.22, 0.18] },
];

const TALL_HUMANOID_CROUCHING: [BodyBox; 10] = [
    BodyBox { part: "head", min: [-0.20, 1.12, -0.12], max: [0.20, 1.52, 0.28] },
    BodyBox { part: "torso", min: [-0.22, 0.56, -0.16], max: [0.22, 1.12, 0.18] },
    BodyBox { part: "left_arm", min: [0.22, 0.74, -0.10], max: [0.40, 1.12, 0.16] },
    BodyBox { part: "left_hand", min: [0.22, 0.54, -0.08], max: [0.40, 0.74, 0.18] },
    BodyBox { part: "right_arm", min: [-0.40, 0.74, -0.10], max: [-0.22, 1.12, 0.16] },
    BodyBox { part: "right_hand", min: [-0.40, 0.54, -0.08], max: [-0.22, 0.74, 0.18] },
    BodyBox { part: "left_leg", min: [0.00, 0.18, -0.18], max: [0.22, 0.56, 0.12] },
    BodyBox { part: "left_foot", min: [0.00, 0.00, -0.16], max: [0.22, 0.18, 0.16] },
    BodyBox { part: "right_leg", min: [-0.22, 0.18, -0.18], max: [0.00, 0.56, 0.12] },
    BodyBox { part: "right_foot", min: [-0.22, 0.00, -0.16], max: [0.00, 0.18, 0.16] },
];

const TALL_HUMANOID_PRONE: [BodyBox; 10] = [
    BodyBox { part: "head", min: [-0.20, 0.08, 0.45], max: [0.20, 0.48, 0.88] },
    BodyBox { part: "torso", min: [-0.22, 0.06, -0.20], max: [0.22, 0.46, 0.45] },
    BodyBox { part: "left_arm", min: [0.22, 0.06, 0.00], max: [0.40, 0.38, 0.45] },
    BodyBox { part: "left_hand", min: [0.22, 0.02, 0.45], max: [0.40, 0.30, 0.68] },
    BodyBox { part: "right_arm", min: [-0.40, 0.06, 0.00], max: [-0.22, 0.38, 0.45] },
    BodyBox { part: "right_hand", min: [-0.40, 0.02, 0.45], max: [-0.22, 0.30, 0.68] },
    BodyBox { part: "left_leg", min: [0.00, 0.04, -0.68], max: [0.22, 0.36, -0.20] },
    BodyBox { part: "left_foot", min: [0.00, 0.00, -0.90], max: [0.22, 0.28, -0.68] },
    BodyBox { part: "right_leg", min: [-0.22, 0.04, -0.68], max: [0.00, 0.36, -0.20] },
    BodyBox { part: "right_foot", min: [-0.22, 0.00, -0.90], max: [0.00, 0.28, -0.68] },
];

const INSECT_STANDING: [BodyBox; 9] = [
    BodyBox { part: "head", min: [-0.26, 0.24, 0.34], max: [0.26, 0.72, 0.72] },
    BodyBox { part: "thorax", min: [-0.28, 0.24, 0.00], max: [0.28, 0.72, 0.34] },
    BodyBox { part: "torso", min: [-0.36, 0.22, -0.72], max: [0.36, 0.86, 0.00] },
    BodyBox { part: "leg_1", min: [0.28, 0.00, 0.14], max: [0.70, 0.42, 0.42] },
    BodyBox { part: "leg_2", min: [-0.70, 0.00, 0.14], max: [-0.28, 0.42, 0.42] },
    BodyBox { part: "leg_3", min: [0.30, 0.00, -0.18], max: [0.72, 0.42, 0.14] },
    BodyBox { part: "leg_4", min: [-0.72, 0.00, -0.18], max: [-0.30, 0.42, 0.14] },
    BodyBox { part: "leg_5", min: [0.30, 0.00, -0.52], max: [0.70, 0.42, -0.18] },
    BodyBox { part: "leg_6", min: [-0.70, 0.00, -0.52], max: [-0.30, 0.42, -0.18] },
];

const INSECT_PRONE: [BodyBox; 9] = [
    BodyBox { part: "head", min: [-0.26, 0.06, 0.34], max: [0.26, 0.44, 0.72] },
    BodyBox { part: "thorax", min: [-0.28, 0.06, 0.00], max: [0.28, 0.44, 0.34] },
    BodyBox { part: "torso", min: [-0.36, 0.04, -0.72], max: [0.36, 0.48, 0.00] },
    BodyBox { part: "leg_1", min: [0.28, 0.00, 0.14], max: [0.70, 0.26, 0.42] },
    BodyBox { part: "leg_2", min: [-0.70, 0.00, 0.14], max: [-0.28, 0.26, 0.42] },
    BodyBox { part: "leg_3", min: [0.30, 0.00, -0.18], max: [0.72, 0.26, 0.14] },
    BodyBox { part: "leg_4", min: [-0.72, 0.00, -0.18], max: [-0.30, 0.26, 0.14] },
    BodyBox { part: "leg_5", min: [0.30, 0.00, -0.52], max: [0.70, 0.26, -0.18] },
    BodyBox { part: "leg_6", min: [-0.70, 0.00, -0.52], max: [-0.30, 0.26, -0.18] },
];

const FISH_BOXES: [BodyBox; 5] = [
    BodyBox { part: "head", min: [-0.14, 0.06, 0.14], max: [0.14, 0.34, 0.38] },
    BodyBox { part: "torso", min: [-0.16, 0.04, -0.22], max: [0.16, 0.38, 0.14] },
    BodyBox { part: "left_fin", min: [0.16, 0.08, -0.12], max: [0.34, 0.28, 0.08] },
    BodyBox { part: "right_fin", min: [-0.34, 0.08, -0.12], max: [-0.16, 0.28, 0.08] },
    BodyBox { part: "tail", min: [-0.10, 0.06, -0.44], max: [0.10, 0.36, -0.22] },
];

const SLIME_BOXES: [BodyBox; 1] = [
    BodyBox { part: "torso", min: [-0.50, 0.00, -0.50], max: [0.50, 1.00, 0.50] },
];

pub fn animal_boxes(shape: AnimalShape, pose: Pose) -> &'static [BodyBox] {
    match (shape, pose) {
        (AnimalShape::Quadruped, Pose::Prone | Pose::Supine) => &QUADRUPED_PRONE,
        (AnimalShape::Quadruped, _) => &QUADRUPED_STANDING,
        (AnimalShape::Bird, Pose::Prone | Pose::Supine) => &BIRD_PRONE,
        (AnimalShape::Bird, _) => &BIRD_STANDING,
        (AnimalShape::Tall, Pose::Prone | Pose::Supine) => &TALL_PRONE,
        (AnimalShape::Tall, _) => &TALL_STANDING,
        (AnimalShape::TallHumanoid, Pose::Standing) => &TALL_HUMANOID_STANDING,
        (AnimalShape::TallHumanoid, Pose::Crouching) => &TALL_HUMANOID_CROUCHING,
        (AnimalShape::TallHumanoid, Pose::Prone | Pose::Supine) => &TALL_HUMANOID_PRONE,
        (AnimalShape::Insect, Pose::Prone | Pose::Supine) => &INSECT_PRONE,
        (AnimalShape::Insect, _) => &INSECT_STANDING,
        (AnimalShape::Fish, _) => &FISH_BOXES,
        (AnimalShape::Slime, _) => &SLIME_BOXES,
    }
}

pub fn animal_scale(shape: AnimalShape, pose: Pose, size: Option<[f32; 2]>) -> [f32; 2] {
    let Some([w, h]) = size else { return [1.0, 1.0] };
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return [1.0, 1.0];
    }
    let [ref_w, ref_h] = shape.reference_size();
    let sxz = (w / ref_w).clamp(0.2, 6.0);
    let sy = match pose {
        Pose::Prone | Pose::Supine => (h / 0.5).clamp(0.2, 1.0),
        Pose::Standing | Pose::Crouching => (h / ref_h).clamp(0.2, 6.0),
    };
    [sxz, sy]
}

fn scale_body_box(b: BodyBox, [sxz, sy]: [f32; 2]) -> BodyBox {
    BodyBox {
        part: b.part,
        min: [b.min[0] * sxz, b.min[1] * sy, b.min[2] * sxz],
        max: [b.max[0] * sxz, b.max[1] * sy, b.max[2] * sxz],
    }
}

pub fn scaled_animal_boxes(shape: AnimalShape, pose: Pose, size: Option<[f32; 2]>) -> Vec<BodyBox> {
    let scale = animal_scale(shape, pose, size);
    animal_boxes(shape, pose).iter().map(|&b| scale_body_box(b, scale)).collect()
}

fn nearest_animal_box_to_point(boxes: &[BodyBox], scale: [f32; 2], p: [f32; 3]) -> &'static str {
    let mut best = boxes[0].part;
    let mut best_d2 = f32::INFINITY;
    for &raw in boxes {
        let b = scale_body_box(raw, scale);
        let d2 = point_aabb_dist_sq(p, b.min, b.max);
        if d2 < best_d2 {
            best_d2 = d2;
            best = b.part;
        }
    }
    best
}

fn nearest_animal_box_to_ray(boxes: &[BodyBox], scale: [f32; 2], origin: [f32; 3], dir: [f32; 3], max_t: f32) -> &'static str {
    let mut best = boxes[0].part;
    let mut best_d2 = f32::INFINITY;
    for &raw in boxes {
        let b = scale_body_box(raw, scale);
        let center = [
            0.5 * (b.min[0] + b.max[0]),
            0.5 * (b.min[1] + b.max[1]),
            0.5 * (b.min[2] + b.max[2]),
        ];
        let closest = closest_point_on_segment(origin, dir, max_t, center);
        let d2 = point_aabb_dist_sq(closest, b.min, b.max);
        if d2 < best_d2 {
            best_d2 = d2;
            best = b.part;
        }
    }
    best
}

pub fn resolve_animal_ray(
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f32,
    target: TargetTransform,
    shape: AnimalShape,
    size: Option<[f32; 2]>,
) -> &'static str {
    let boxes = animal_boxes(shape, target.pose);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !len.is_finite() || len < 1e-6 {
        return "torso";
    }
    let scale = animal_scale(shape, target.pose, size);
    let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
    let l_origin = world_to_local(origin, target);
    let l_dir = world_dir_to_local(unit, target.yaw_deg);
    let max_t = max_dist.max(0.0);

    let mut hit: Option<(f32, &'static str)> = None;
    for &raw in boxes {
        let b = scale_body_box(raw, scale);
        if let Some(t) = ray_aabb(l_origin, l_dir, b.min, b.max, max_t) {
            if hit.is_none_or(|(best_t, _)| t < best_t) {
                hit = Some((t, b.part));
            }
        }
    }
    match hit {
        Some((_, part)) => part,
        None => nearest_animal_box_to_ray(boxes, scale, l_origin, l_dir, max_t),
    }
}

pub fn resolve_animal_segment(
    start: [f64; 3],
    end: [f64; 3],
    target: TargetTransform,
    shape: AnimalShape,
    size: Option<[f32; 2]>,
) -> &'static str {
    let boxes = animal_boxes(shape, target.pose);
    let delta = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let seg_len = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    if !seg_len.is_finite() || seg_len < 1e-5 {
        return resolve_animal_point(end, target, shape, size);
    }
    let scale = animal_scale(shape, target.pose, size);
    let unit = [delta[0] / seg_len, delta[1] / seg_len, delta[2] / seg_len];
    let l_start = world_to_local(start, target);
    let l_dir = world_dir_to_local(unit, target.yaw_deg);
    let max_t = seg_len as f32 + 0.35;

    let mut hit: Option<(f32, &'static str)> = None;
    for &raw in boxes {
        let b = scale_body_box(raw, scale);
        if let Some(t) = ray_aabb(l_start, l_dir, b.min, b.max, max_t) {
            if hit.is_none_or(|(best_t, _)| t < best_t) {
                hit = Some((t, b.part));
            }
        }
    }
    match hit {
        Some((_, part)) => part,
        None => resolve_animal_point(end, target, shape, size),
    }
}

pub fn resolve_animal_point(
    point: [f64; 3],
    target: TargetTransform,
    shape: AnimalShape,
    size: Option<[f32; 2]>,
) -> &'static str {
    let boxes = animal_boxes(shape, target.pose);
    let scale = animal_scale(shape, target.pose, size);
    let local = world_to_local(point, target);
    nearest_animal_box_to_point(boxes, scale, local)
}

#[cfg(test)]
#[path = "tests/hitscan_tests.rs"]
mod tests;
