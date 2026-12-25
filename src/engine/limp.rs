use crate::core::health::CreatureBody;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Gait {
    left_scale: f32,
    right_scale: f32,
    lean: f32,
    dip: f32,
}

/// The leg swing already carries the walking speed, so the stride takes the severity alone; lean and dip are full from a slow walk on.
fn gait(side: u8, severity: f32, walk_pos: f32, walk_speed: f32) -> Gait {
    let neutral = Gait { left_scale: 1.0, right_scale: 1.0, ..Gait::default() };
    if !matches!(side, 1 | 2) || !severity.is_finite() || !walk_pos.is_finite() || !walk_speed.is_finite() || walk_speed <= 0.0 {
        return neutral;
    }
    let amount = severity.clamp(0.0, 1.0);
    let ramp = (walk_speed * 2.5).min(1.0);
    let phase = (rhythm(walk_pos, severity) * 0.6662).cos();
    let support = if side == 1 { (-phase).max(0.0) } else { phase.max(0.0) };
    let lean = if side == 1 { -1.0 } else { 1.0 } * amount * ramp * support * 0.18;
    Gait {
        left_scale: if side == 1 { 1.0 - amount * 0.65 } else { 1.0 },
        right_scale: if side == 2 { 1.0 - amount * 0.65 } else { 1.0 },
        lean,
        dip: amount * ramp * support * 0.045,
    }
}

fn rhythm(pos: f32, severity: f32) -> f32 {
    pos * (1.0 - severity.clamp(0.0, 1.0) * 0.35)
}

/// Apply after walk, pose and action for upright walking; side 0=none, 1=left, 2=right; translate drawing down by the returned world-space dip before scaling.
pub(super) fn apply(root: &mut ModelPart, side: u8, severity: f32, hop: bool, walk_pos: f32, walk_speed: f32) -> f32 {
    let gait = gait(side, severity, walk_pos, walk_speed);
    if !matches!(side, 1 | 2) || !severity.is_finite() || !walk_pos.is_finite() || !walk_speed.is_finite() {
        return 0.0;
    }
    let phase = (rhythm(walk_pos, severity) * 0.6662).cos();
    let speed = walk_speed.clamp(0.0, 1.0);
    if let Some(leg) = root.get_child_mut("left_leg") {
        leg.x_rot = if hop { if side == 2 { -0.3 - phase * 0.25 * speed } else { 0.0 } } else { -phase * 1.4 * speed * gait.left_scale };
    }
    if let Some(leg) = root.get_child_mut("right_leg") {
        leg.x_rot = if hop { if side == 1 { -0.3 - phase * 0.25 * speed } else { 0.0 } } else { phase * 1.4 * speed * gait.right_scale };
    }
    super::action_poses::hinge(root, [0.0, 0.0, gait.lean]);
    if hop { -(1.0 - phase) * 0.035 * speed } else { gait.dip }
}

// ---------------------------------------------------------------------------------------------
// Four-legged animals
// ---------------------------------------------------------------------------------------------

/// Body plan leg and foot, and the model part that walks for them; two bits of a limp code each.
const LEGS: [(&str, &str, &str); 4] = [
    ("front_left_leg", "front_left_foot", "left_front_leg"),
    ("front_right_leg", "front_right_foot", "right_front_leg"),
    ("rear_left_leg", "rear_left_foot", "left_hind_leg"),
    ("rear_right_leg", "rear_right_foot", "right_hind_leg"),
];

/// How hurt each of the four legs is, 0 to 3; 0 for a body without them. A foot counts half.
pub(super) fn quad_code(body: &CreatureBody) -> u8 {
    let lost = |name: &str| {
        body.parts.iter().find(|p| p.name == name).map_or(0.0, |p| {
            if p.missing { 1.0 } else if p.max_hp > 0.0 { (p.damage / p.max_hp).clamp(0.0, 1.0) } else { 0.0 }
        })
    };
    LEGS.iter().enumerate().fold(0, |code, (i, (leg, foot, _))| {
        let amount = lost(leg).max(0.5 * lost(foot));
        code | (((amount * 3.0).ceil() as u8).min(3) << (i * 2))
    })
}

pub(super) fn amount(code: u8, leg: usize) -> f32 {
    f32::from((code >> (leg * 2)) & 3) / 3.0
}

/// A hurt leg takes a shorter stride and is lifted a little; every leg stays on the ground while the body drops by `dip` (texels, up is negative).
pub(super) fn quad_leg(x_rot: f32, y: f32, amount: f32, speed: f32, dip: f32) -> (f32, f32) {
    let speed = speed.clamp(0.0, 1.0);
    (x_rot * (1.0 - amount * 0.65), y - amount * speed * 1.5 - dip)
}

/// Texels the body drops while the worst leg is planted; vanilla swings the diagonal pairs half a cycle apart.
pub(super) fn quad_dip(code: u8, pos: f32, speed: f32) -> f32 {
    let mut worst = 0;
    for leg in 1..4 {
        if amount(code, leg) > amount(code, worst) {
            worst = leg;
        }
    }
    let phase = (pos * 0.6662).cos();
    let support = if worst == 0 || worst == 3 { phase.max(0.0) } else { (-phase).max(0.0) };
    amount(code, worst) * speed.clamp(0.0, 1.0) * support * 0.8
}

/// Client: how the mob limps, 0 when it does not.
pub(super) fn code_of(id: u32) -> u8 {
    SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&id).copied())).unwrap_or(0)
}

#[cfg(test)]
pub(super) fn show(id: u32, code: u8) {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id, code);
}

/// Client: limps a four-legged model the game posed itself.
pub fn posed(event: &mut LivingModelPosedEvent<'_>) {
    let Some(living) = event.entity.living else { return };
    let (pos, speed) = (living.walk_animation_pos, living.walk_animation_speed);
    if !pos.is_finite() || !speed.is_finite() || speed <= 0.0 {
        return;
    }
    let Some(code) = SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&event.entity.id).copied())) else { return };
    let dip = quad_dip(code, pos, speed);
    let mut legs = false;
    for (i, (_, _, name)) in LEGS.iter().enumerate() {
        let Some(part) = event.model.part(name) else { continue };
        let (index, mut pose) = (part.index, part.pose());
        legs = true;
        (pose.x_rot, pose.y) = quad_leg(pose.x_rot, pose.y, amount(code, i), speed, dip);
        let _ = event.model.set_pose(index, pose);
    }
    if legs {
        let root = event.model.root();
        let (index, mut pose) = (root.index, root.pose());
        pose.y += dip;
        let _ = event.model.set_pose(index, pose);
    }
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct MobLimp {
    /// The entity's network id.
    pub id: u32,
    pub legs: u8,
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct MobLimps {
    pub all: Vec<MobLimp>,
}

const NET: &str = "foundry_settlements:mob_limps";
const MAX_MOBS: usize = 128;
const MAX_CANDIDATES: usize = 1024;
const RANGE: f64 = 48.0;
const EVERY: u64 = 10;
const RESEND: u64 = 100;
const MAX_LEVELS: usize = 16;
static TOKEN: OnceLock<ToClient<MobLimps>> = OnceLock::new();
static SEEN: Mutex<Option<HashMap<u32, u8>>> = Mutex::new(None);

fn collect(host: &mut dyn ServerHost, level: LevelRef) -> MobLimps {
    let centres: Vec<[f64; 3]> = host
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(&*host) == Some(level))
        .filter_map(|p| p.body(&*host).and_then(|body| body.entity().position(&*host)))
        .collect();
    let mut ids = HashSet::new();
    let mut near = Vec::new();
    for at in centres {
        let (min, max) = ([at[0] - RANGE, at[1] - RANGE, at[2] - RANGE], [at[0] + RANGE, at[1] + RANGE, at[2] + RANGE]);
        let _ = level.visit_entities_in(&*host, min, max, &mut |e: EntityRef| {
            if near.len() >= MAX_CANDIDATES {
                return std::ops::ControlFlow::Break(());
            }
            if host.living(e).is_some() && ids.insert(e.id().get()) {
                near.push(e);
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    let mut all = Vec::new();
    for entity in near {
        if all.len() >= MAX_MOBS {
            break;
        }
        let Some(data) = super::animals::read(host, entity) else { continue };
        let legs = data.body.as_ref().map_or(0, quad_code);
        if legs != 0 {
            all.push(MobLimp { id: entity.id().get(), legs });
        }
    }
    all.sort_by_key(|l| l.id);
    MobLimps { all }
}

/// Server, every level: sends its players the limps when they changed, and every 5 s for those who came near since.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    static LAST: Mutex<Option<HashMap<LevelRef, (MobLimps, u64)>>> = Mutex::new(None);
    if time % EVERY != 0 {
        return;
    }
    let Some(token) = TOKEN.get() else { return };
    let now = collect(host, level);
    let Ok(mut guard) = LAST.lock() else { return };
    let last = guard.get_or_insert_with(HashMap::new);
    let before = last.get(&level);
    if now.all.is_empty() && before.is_none_or(|(l, _)| l.all.is_empty()) {
        return;
    }
    if before.is_none_or(|(l, at)| *l != now || time >= at + RESEND || time < *at) {
        if let Err(e) = token.send_in_level(host, level, &now) {
            log::warn!("foundry: mob limps not sent: {e:?}");
        }
        if last.len() >= MAX_LEVELS {
            last.clear();
        }
        last.insert(level, (now, time));
    }
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<MobLimps>(PayloadId(NET.into()), |limps, _cx| {
        if let Ok(mut g) = SEEN.lock() {
            *g = Some(limps.all.into_iter().take(MAX_MOBS).map(|l| (l.id, l.legs)).collect());
        }
        Ok(())
    });
    let _ = TOKEN.set(token);
}

pub fn clear() {
    if let Ok(mut g) = SEEN.lock() {
        *g = None;
    }
}

#[cfg(test)]
mod quad_tests {
    use super::*;
    use crate::core::health::HealthData;

    fn cow() -> CreatureBody {
        let (data, problems) = HealthData::load([
            ("foundry_settlements", "body/quadruped", include_str!("../../data/foundry_settlements/foundry_health/body/quadruped.json")),
            ("foundry_settlements", "cow", include_str!("../../data/foundry_settlements/foundry_health/cow.json")),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        CreatureBody::from_creature(&data.creature("minecraft:cow", || None).unwrap(), crate::core::health::Stage::Adult)
    }

    fn hurt(body: &mut CreatureBody, name: &str, frac: f32) {
        let part = body.parts.iter_mut().find(|p| p.name == name).unwrap();
        part.damage = part.max_hp * frac;
    }

    #[test]
    fn only_the_hurt_leg_is_coded_and_a_foot_counts_half() {
        let mut body = cow();
        assert_eq!(quad_code(&body), 0);
        hurt(&mut body, "rear_left_leg", 0.6);
        assert_eq!(quad_code(&body), 2 << 4);
        hurt(&mut body, "front_right_foot", 1.0);
        assert_eq!(quad_code(&body), (2 << 4) | (2 << 2));
    }

    #[test]
    fn a_hurt_leg_strides_less_and_the_body_drops_on_its_step() {
        let (x, y) = quad_leg(1.0, 12.0, 1.0, 1.0, 0.0);
        assert!(x < 0.5 && y < 12.0);
        assert_eq!(quad_leg(1.0, 12.0, 0.0, 1.0, 0.0), (1.0, 12.0));
        // The model drops by the dip; a sound leg moves up in it by as much, so its hoof keeps its height.
        let dip = quad_dip(3, 0.0, 1.0);
        assert!((quad_leg(1.0, 12.0, 0.0, 1.0, dip).1 + dip - 12.0).abs() < 1e-5);
        let left_front = 3;
        assert!(quad_dip(left_front, 0.0, 1.0) > 0.0);
        assert_eq!(quad_dip(left_front << 2, 0.0, 1.0), 0.0);
        assert_eq!(quad_dip(0, 0.0, 1.0), 0.0);
        assert_eq!(quad_dip(left_front, 0.0, 0.0), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{gait, rhythm};

    #[test]
    fn injury_slows_visual_rhythm_with_severity() {
        assert_eq!(rhythm(10.0, 0.0), 10.0);
        assert!(rhythm(10.0, 1.0) < rhythm(10.0, 0.5));
        assert!(rhythm(10.0, 0.5) < 10.0);
    }

    #[test]
    fn healthy_and_rest_are_neutral() {
        let neutral = gait(0, 0.0, 0.0, 1.0);
        assert_eq!(gait(1, 1.0, 0.0, 0.0), neutral);
        assert_eq!(gait(2, 0.0, 0.0, 1.0), neutral);
    }

    #[test]
    fn injury_shortens_only_the_affected_stride_and_scales_with_severity() {
        let left = gait(1, 1.0, 0.0, 1.0);
        let mild = gait(1, 0.25, 0.0, 1.0);
        let right = gait(2, 1.0, 0.0, 1.0);
        assert!(left.left_scale < mild.left_scale && mild.left_scale < 1.0);
        assert_eq!(left.right_scale, 1.0);
        assert_eq!(right.left_scale, 1.0);
        assert_eq!(left.left_scale, right.right_scale);
    }

    #[test]
    fn a_colonists_slow_walk_limps_as_much_as_a_fast_one() {
        let (slow, fast) = (gait(2, 0.6, 0.0, 0.43), gait(2, 0.6, 0.0, 1.0));
        assert_eq!(slow, fast);
        assert!(slow.right_scale < 0.62 && slow.lean > 0.1 && slow.dip > 0.025);
        let start = gait(2, 0.6, 0.0, 0.2);
        assert_eq!(start.right_scale, fast.right_scale);
        assert!((start.lean - fast.lean * 0.5).abs() < 1e-6 && (start.dip - fast.dip * 0.5).abs() < 1e-6);
    }

    #[test]
    fn dip_follows_the_injured_sides_support_phase() {
        let opposite = std::f32::consts::PI / (0.6662 * 0.65);
        let left = gait(1, 1.0, opposite, 1.0);
        let right = gait(2, 1.0, 0.0, 1.0);
        assert!(left.dip > 0.0 && left.lean < 0.0);
        assert_eq!(left.dip, right.dip);
        assert_eq!(left.lean, -right.lean);
        assert_eq!(gait(1, 1.0, 0.0, 1.0).dip, 0.0);
    }

    #[test]
    fn bad_wire_values_never_make_nonfinite_transforms() {
        let neutral = gait(0, 0.0, 0.0, 1.0);
        assert_eq!(gait(3, 1.0, 0.0, 1.0), neutral);
        assert_eq!(gait(1, f32::NAN, 0.0, 1.0), neutral);
        assert_eq!(gait(1, 1.0, f32::INFINITY, 1.0), neutral);
        assert_eq!(gait(1, 1.0, 0.0, f32::NAN), neutral);
        assert_eq!(gait(1, 2.0, 0.0, 2.0), gait(1, 1.0, 0.0, 1.0));
    }
}
