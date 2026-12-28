use super::wound_wire::{VisiblePart, WireKind, WoundWire};
use crate::core::Hit;
use crate::core::body::{Damage, HitKind};
use mod_api::*;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionPose {
    Swing,
    Eat,
    DrawBow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ArmRotations {
    pub right: [f32; 3],
    pub left: Option<[f32; 3]>,
}

pub(super) fn bow_draw_cue(draw: Option<(u64, u16)>, now: u64) -> Option<(u8, u16)> {
    let (started_at, duration_ticks) = draw?;
    let elapsed = now.checked_sub(started_at)?;
    if duration_ticks == 0 { return None; }
    let progress = elapsed.min(u64::from(duration_ticks)) * 100 / u64::from(duration_ticks);
    Some((ActionPose::DrawBow.code(), progress as u16))
}

impl ActionPose {
    pub(super) fn code(self) -> u8 {
        match self { Self::Swing => 1, Self::Eat => 2, Self::DrawBow => 3 }
    }

    pub(super) fn from_code(code: u8) -> Option<Self> {
        match code { 1 => Some(Self::Swing), 2 => Some(Self::Eat), 3 => Some(Self::DrawBow), _ => None }
    }

    pub(super) fn duration(self) -> f32 {
        match self {
            Self::Swing => 6.0,
            Self::Eat => 32.0,
            Self::DrawBow => 20.0,
        }
    }

    pub(super) fn rotations(self, elapsed: f32, head_pitch: f32, head_yaw: f32) -> Option<ArmRotations> {
        if !elapsed.is_finite() || elapsed < 0.0 || (self != Self::DrawBow && elapsed >= self.duration()) {
            return None;
        }
        let progress = elapsed / self.duration();
        match self {
            Self::Swing => {
                let swing = (progress * PI).sin();
                Some(ArmRotations { right: [-PI / 10.0 - 1.5 * swing, 0.0, 0.05], left: None })
            }
            Self::Eat => {
                let bite = (elapsed * PI / 4.0).sin();
                Some(ArmRotations { right: [-1.25 + head_pitch - 0.15 * bite, head_yaw - 0.2, 0.1], left: None })
            }
            Self::DrawBow => {
                let draw = elapsed.min(1.0);
                Some(ArmRotations {
                    right: [-PI / 2.0 + head_pitch, head_yaw - 0.1, 0.0],
                    left: Some([-PI / 2.0 + head_pitch, head_yaw + 0.1 + 0.4 * draw, 0.0]),
                })
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Injury poses
// ---------------------------------------------------------------------------------------------

/// Where a hand goes to hold a wound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Head,
    Belly,
    LeftArm,
    RightArm,
    Neck,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Clutch {
    pub spot: Spot,
    /// 0 to 1.
    pub strength: f32,
}

/// The worst held area of a colonist's open wounds; scars and leg wounds hold nothing.
pub(super) fn clutch(wounds: &[u16]) -> Option<Clutch> {
    let mut pain = [0.0f32; 5];
    for wound in wounds.iter().filter_map(|&raw| WoundWire::decode(raw)) {
        if wound.kind == WireKind::Scar {
            continue;
        }
        use VisiblePart::*;
        let spot = match wound.part {
            Head | LeftEye | RightEye | LeftEar | RightEar | Jaw | Nose => 0,
            Torso => 1,
            LeftArm | LeftHand | LeftFinger => 2,
            RightArm | RightHand | RightFinger => 3,
            Neck => 4,
            LeftLeg | RightLeg | LeftFoot | RightFoot | LeftToe | RightToe => continue,
        };
        pain[spot] += if wound.severe { 2.0 } else { 1.0 } * if wound.tended { 0.5 } else { 1.0 };
    }
    let mut best = 0;
    for i in 1..5 {
        if pain[i] > pain[best] {
            best = i;
        }
    }
    (pain[best] > 0.0).then(|| Clutch { spot: [Spot::Head, Spot::Belly, Spot::LeftArm, Spot::RightArm, Spot::Neck][best], strength: (pain[best] / 4.0).min(1.0) })
}

/// Health lost to what leaves no wound still shows: a hand on the belly from a quarter lost.
pub(super) fn raider_clutch(hurt: u8) -> Option<Clutch> {
    (hurt > 0).then(|| Clutch { spot: Spot::Belly, strength: f32::from(hurt.min(3)) / 3.0 })
}

/// Which arm holds (true: left) and where it ends up.
pub(super) fn clutch_arm(spot: Spot) -> (bool, [f32; 3]) {
    match spot {
        Spot::Head => (true, [-2.4, 0.55, 0.0]),
        Spot::Belly => (true, [-0.85, 0.75, 0.0]),
        Spot::LeftArm => (false, [-1.3, -1.6, 0.0]),
        Spot::RightArm => (true, [-1.3, 1.6, 0.0]),
        Spot::Neck => (true, [-1.9, 1.4, 0.0]),
    }
}

/// How far a shoulder comes in and forward, in texels, for its hand to reach the other arm.
const REACH: [f32; 2] = [1.5, 1.5];
/// How an arm hangs while the other hand holds it.
const HELD: [f32; 3] = [-0.3, 0.0, 0.0];

/// How far a held wound bends the upper body forward, in radians.
fn hunch(strength: f32) -> f32 {
    0.16 * if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 0.0 }
}

/// What a raider holds: its worst wound, or its belly when only its health tells it is hurt.
pub(super) fn raider_hold(wounds: &[u16], hurt: u8) -> Option<Clutch> {
    if wounds.is_empty() { raider_clutch(hurt) } else { clutch(wounds) }
}

/// The hips of a humanoid model, in texels.
const HIPS: [f32; 3] = [0.0, 12.0, 0.0];

fn matrix([x, y, z]: [f32; 3]) -> [[f32; 3]; 3] {
    let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    [[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx], [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx], [-sy, cy * sx, cy * cx]]
}

/// Turns everything above the legs about the hips, so nothing comes off them; the caller puts the places back with [`put_back`].
pub(super) fn hinge(root: &mut ModelPart, turn: [f32; 3]) {
    if turn == [0.0; 3] || turn.iter().any(|v| !v.is_finite()) {
        return;
    }
    let by = matrix(turn);
    for (_, part) in root.children_mut().filter(|(name, _)| !name.ends_with("leg")) {
        let arm = [part.x - HIPS[0], part.y - HIPS[1], part.z - HIPS[2]];
        let [x, y, z]: [f32; 3] = std::array::from_fn(|i| HIPS[i] + (0..3).map(|k| by[i][k] * arm[k]).sum::<f32>());
        (part.x, part.y, part.z) = (x, y, z);
        let own = matrix([part.x_rot, part.y_rot, part.z_rot]);
        let m: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| by[i][k] * own[k][j]).sum()));
        part.x_rot = m[2][1].atan2(m[2][2]);
        part.y_rot = (-m[2][0]).clamp(-1.0, 1.0).asin();
        part.z_rot = m[1][0].atan2(m[0][0]);
    }
}

/// Where the parts of a model shared by many entities are, to undo one's [`hinge`].
pub(super) fn places(root: &ModelPart) -> Vec<[f32; 3]> {
    root.children().map(|(_, p)| [p.x, p.y, p.z]).collect()
}

pub(super) fn put_back(root: &mut ModelPart, places: &[[f32; 3]]) {
    for ((_, part), at) in root.children_mut().zip(places) {
        [part.x, part.y, part.z] = *at;
    }
}

/// How much of the hold an arm takes: at the wound even for a small one, swinging less with more pain.
fn grip(strength: f32) -> f32 {
    0.8 + 0.2 * if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 0.0 }
}

/// The arm between its walking swing and the hold.
pub(super) fn clutch_rotation(current: [f32; 3], target: [f32; 3], strength: f32) -> [f32; 3] {
    let t = grip(strength);
    std::array::from_fn(|i| current[i] + (target[i] - current[i]) * t)
}

/// Holds the wound with one arm; a missing or unusable one holds nothing. [`put_back`] returns the shoulder.
pub(super) fn apply_clutch(root: &mut ModelPart, hold: Option<Clutch>, can_use: impl Fn(bool) -> bool) {
    let Some(hold) = hold else { return };
    let (left, target) = clutch_arm(hold.spot);
    if !can_use(left) {
        return;
    }
    let across = matches!(hold.spot, Spot::LeftArm | Spot::RightArm);
    let (holding, held) = if left { ("left_arm", "right_arm") } else { ("right_arm", "left_arm") };
    if let Some(arm) = root.get_child_mut(holding) {
        [arm.x_rot, arm.y_rot, arm.z_rot] = clutch_rotation([arm.x_rot, arm.y_rot, arm.z_rot], target, hold.strength);
        if across {
            arm.x += if left { -REACH[0] } else { REACH[0] } * grip(hold.strength);
            arm.z -= REACH[1] * grip(hold.strength);
        }
    }
    if let Some(arm) = root.get_child_mut(held).filter(|_| across) {
        [arm.x_rot, arm.y_rot, arm.z_rot] = clutch_rotation([arm.x_rot, arm.y_rot, arm.z_rot], HELD, hold.strength);
    }
    hinge(root, [hunch(hold.strength), 0.0, 0.0]);
}

pub(super) const FLINCH_TICKS: f32 = 7.0;
pub(super) const LUNGE_TICKS: f32 = 8.0;

/// A jerk away from a blow, turned toward who struck; `rel` is the attacker's direction from the
/// body's facing in radians, positive to its right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Flinch {
    pub head_x: f32,
    pub head_y: f32,
    pub body_y: f32,
    pub body_x: f32,
    /// Step back in blocks, in the layer's frame (+z forward, +x left).
    pub step: [f32; 2],
}

pub(super) fn flinch(elapsed: f32, rel: f32) -> Option<Flinch> {
    if !elapsed.is_finite() || !rel.is_finite() || !(0.0..FLINCH_TICKS).contains(&elapsed) {
        return None;
    }
    let k = (elapsed / FLINCH_TICKS * PI).sin();
    Some(Flinch {
        head_x: -0.35 * k,
        head_y: rel.clamp(-1.2, 1.2) * 0.5 * k,
        body_y: rel.sin() * 0.3 * k,
        body_x: -0.15 * k,
        step: [rel.sin() * 0.16 * k, -rel.cos() * 0.16 * k],
    })
}

/// A biter's lunge: how far forward in blocks, and how far the upper body pitches.
pub(super) fn lunge(elapsed: f32) -> Option<(f32, f32)> {
    if !elapsed.is_finite() || !(0.0..LUNGE_TICKS).contains(&elapsed) {
        return None;
    }
    let k = (elapsed / LUNGE_TICKS * PI).sin();
    Some((0.3 * k, 0.35 * k))
}

/// A blow first drawn this long after it landed is never played.
const STALE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy)]
struct Seen {
    at: Instant,
    rel: f32,
    /// The model's age in ticks when it first showed the reaction, so that it runs in game time.
    from: Option<f32>,
}

impl Seen {
    fn ticks(&mut self, age: f32) -> Option<f32> {
        if self.from.is_none() && self.at.elapsed() < STALE {
            self.from = Some(age.floor());
        }
        self.from.map(|from| age - from)
    }
}

/// Client: who flinched and who lunged, and when.
static FLINCHED: Mutex<Option<HashMap<u32, Seen>>> = Mutex::new(None);
static LUNGED: Mutex<Option<HashMap<u32, Seen>>> = Mutex::new(None);
const SEEN_CAP: usize = 256;

fn remember(map: &Mutex<Option<HashMap<u32, Seen>>>, id: u32, rel: f32) {
    let Ok(mut g) = map.lock() else { return };
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() >= SEEN_CAP {
        map.clear();
    }
    map.insert(id, Seen { at: Instant::now(), rel, from: None });
}

/// Ticks since the model began to react, and the attacker's direction.
fn seen(map: &Mutex<Option<HashMap<u32, Seen>>>, id: u32, age: f32) -> Option<(f32, f32)> {
    let mut g = map.lock().ok()?;
    let seen = g.as_mut()?.get_mut(&id)?;
    Some((seen.ticks(age)?, seen.rel))
}

/// Client: what a hit adds to one model this frame; returns the translation in the layer's frame.
pub(super) fn apply_reactions(root: &mut ModelPart, id: u32, age: f32) -> [f32; 3] {
    let mut shift = [0.0; 3];
    if let Some(f) = seen(&FLINCHED, id, age).and_then(|(ticks, rel)| flinch(ticks, rel)) {
        if let Some(head) = root.get_child_mut("head") {
            head.x_rot += f.head_x;
            head.y_rot += f.head_y;
        }
        hinge(root, [f.body_x, f.body_y, 0.0]);
        shift = [f.step[0], 0.0, f.step[1]];
    }
    if let Some((forward, pitch)) = seen(&LUNGED, id, age).and_then(|(ticks, _)| lunge(ticks)) {
        if let Some(head) = root.get_child_mut("head") {
            head.x_rot -= pitch * 0.5;
        }
        hinge(root, [pitch, 0.0, 0.0]);
        shift[2] += forward;
    }
    shift
}

/// Client: how far ahead a biter lunges this frame, in blocks.
pub(super) fn lunging(id: u32, age: f32) -> Option<f32> {
    seen(&LUNGED, id, age).and_then(|(ticks, _)| lunge(ticks)).map(|(forward, _)| forward)
}

#[cfg(test)]
pub(super) fn bite(id: u32) {
    remember(&LUNGED, id, 0.0);
}

/// Client: the lunge of a biter drawn by the game's own model (wolf, zombie...).
pub fn posed(event: &mut LivingModelPosedEvent<'_>) {
    let Some((forward, pitch)) = seen(&LUNGED, event.entity.id, event.entity.age).and_then(|(ticks, _)| lunge(ticks)) else { return };
    let root = event.model.root();
    let (index, mut pose) = (root.index, root.pose());
    // A model's front is -z, in texels.
    pose.z -= forward * 16.0;
    let _ = event.model.set_pose(index, pose);
    if let Some(head) = event.model.part("head") {
        let (index, mut pose) = (head.index, head.pose());
        pose.x_rot += pitch * 0.5;
        let _ = event.model.set_pose(index, pose);
    }
}

// ---------------------------------------------------------------------------------------------
// The one-shot hit message
// ---------------------------------------------------------------------------------------------

/// One bite or stab that landed.
#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct Reaction {
    pub victim: u32,
    pub attacker: u32,
    pub bite: bool,
    /// The attacker's direction from the victim's facing, degrees, positive to its right.
    pub rel: f32,
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct Reactions {
    pub all: Vec<Reaction>,
}

const NET: &str = "foundry_settlements:hit_reactions";
const QUEUE_CAP: usize = 32;
static TOKEN: OnceLock<ToClient<Reactions>> = OnceLock::new();

/// Server: a blow waiting for the tick to name its weapon and attacker.
struct Blow {
    victim: u32,
    attacker: u32,
    source: String,
    weapon: Option<ItemKey>,
    kind: Option<EntityTypeKey>,
    struck_as: Option<String>,
    /// Level ticks that did not find its victim.
    missed: u8,
}

impl Blow {
    /// Whether it bites or stabs; None for a wound that shows no reaction.
    fn bites(&self, weapon: Option<String>, attacker: Option<String>) -> Option<bool> {
        reaction_of(super::damage_types::classify(&Hit {
            raw: 1.0,
            fin: 1.0,
            source: self.source.clone(),
            weapon,
            attacker,
            part: None,
            ray: None,
            height: None,
            aim: None,
            from: None,
            struck_as: self.struck_as.clone(),
        }))
    }
}

/// More levels than tick between a blow and its own level's turn.
const MISSES: u8 = 32;

static BLOWS: Mutex<Vec<Blow>> = Mutex::new(Vec::new());

fn reacts(kind: &str, id: u32) -> bool {
    kind == super::COLONIST || kind == crate::core::turned::ENTITY || super::raid_damage::unit_of(kind, id).is_some()
}

/// Server, `living_damage_post`: queues a blow on a colonist or raider; takes no state lock.
pub fn damage_post(level: &dyn HitHost, event: &LivingDamagePostEvent<'_>) {
    if !reacts(event.kind, event.entity as u32) || event.container.new_damage() <= 0.0 {
        return;
    }
    let (Ok(victim), Ok(attacker)) = (u32::try_from(event.entity), u32::try_from(event.source.causing)) else { return };
    if attacker == 0 || attacker == victim {
        return;
    }
    let causing = level.causing();
    let kind = causing.as_ref().and_then(|c| c.kind());
    let weapon = causing.and_then(|c| c.with_hand_item(Hand::Main, |v| v.project()).flatten()).map(|s| s.item());
    let struck_as = super::weapon_profiles::struck_as(event.entity, event.source);
    if let Ok(mut blows) = BLOWS.lock() {
        if blows.len() < QUEUE_CAP {
            blows.push(Blow { victim, attacker, source: event.source.damage_type.to_owned(), weapon, kind, struck_as, missed: 0 });
        }
    }
}

/// Bites and stabs react; other wounds don't. `Some(true)` is a bite.
pub(super) fn reaction_of(kind: HitKind) -> Option<bool> {
    let damage = match kind {
        HitKind::Wound(damage) => damage,
        HitKind::Profiled(profile) => profile.injury,
        HitKind::Diffuse | HitKind::Instant => return None,
    };
    match damage {
        Damage::Bite => Some(true),
        Damage::Stab => Some(false),
        _ => None,
    }
}

/// The attacker's direction from a body facing `yaw` degrees, in (-180, 180].
pub(super) fn relative_bearing(victim: [f64; 3], yaw: f32, attacker: [f64; 3]) -> f32 {
    let to = (-(attacker[0] - victim[0])).atan2(attacker[2] - victim[2]).to_degrees() as f32;
    let rel = (to - yaw).rem_euclid(360.0);
    if rel > 180.0 { rel - 360.0 } else { rel }
}

fn resolve(host: &dyn ServerHost, blow: Blow) -> Option<Reaction> {
    super::weapon_profiles::note_weapon(host, blow.weapon);
    let weapon = blow.weapon.and_then(|k| k.id(host).map(str::to_owned));
    let attacker = blow.kind.and_then(|k| k.id(host).map(|n| n.as_str().to_owned()));
    let bite = blow.bites(weapon, attacker)?;
    let victim = host.entity(blow.victim)?;
    let other = host.entity(blow.attacker)?;
    let yaw = victim.body_yaw(host).or_else(|| victim.rotation(host).map(|r| r[0]))?;
    let rel = relative_bearing(victim.position(host)?, yaw, other.position(host)?);
    Some(Reaction { victim: blow.victim, attacker: blow.attacker, bite, rel })
}

/// Server, every level's tick: sends its players the blows struck in it that are bites or stabs.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef) {
    let blows = BLOWS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    if blows.is_empty() {
        return;
    }
    let Some(token) = TOKEN.get() else { return };
    let (here, elsewhere): (Vec<Blow>, Vec<Blow>) = blows.into_iter().partition(|b| host.entity(b.victim).and_then(|e| e.level(&*host)) == Some(level));
    if let Ok(mut blows) = BLOWS.lock() {
        blows.extend(elsewhere.into_iter().filter(|b| b.missed < MISSES).map(|b| Blow { missed: b.missed + 1, ..b }));
    }
    let all: Vec<Reaction> = here.into_iter().filter_map(|b| resolve(&*host, b)).collect();
    if all.is_empty() {
        return;
    }
    if let Err(e) = token.send_in_level(host, level, &Reactions { all }) {
        log::warn!("foundry: hit reactions not sent: {e:?}");
    }
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<Reactions>(PayloadId(NET.into()), |reactions, _cx| {
        for hit in reactions.all.into_iter().take(QUEUE_CAP) {
            remember(&FLINCHED, hit.victim, hit.rel.to_radians());
            if hit.bite {
                remember(&LUNGED, hit.attacker, 0.0);
            }
        }
        Ok(())
    });
    let _ = TOKEN.set(token);
}

#[cfg(test)]
mod injury_tests {
    use super::*;

    fn wound(part: VisiblePart, kind: WireKind, severe: bool, tended: bool) -> u16 {
        WoundWire { part, kind, severe, tended, seed: 0 }.encode()
    }

    #[test]
    fn upper_body_wounds_are_held_and_legs_and_scars_are_not() {
        use VisiblePart::*;
        for (part, spot) in [(Head, Spot::Head), (Jaw, Spot::Head), (Torso, Spot::Belly), (LeftHand, Spot::LeftArm), (RightArm, Spot::RightArm), (Neck, Spot::Neck)] {
            assert_eq!(clutch(&[wound(part, WireKind::Cut, false, false)]).map(|c| c.spot), Some(spot));
        }
        assert_eq!(clutch(&[wound(LeftLeg, WireKind::Bleeding, true, false)]), None);
        assert_eq!(clutch(&[wound(Torso, WireKind::Scar, false, false)]), None);
        assert_eq!(clutch(&[]), None);
    }

    #[test]
    fn more_pain_holds_harder_and_picks_the_worse_area() {
        use VisiblePart::*;
        let light = clutch(&[wound(Torso, WireKind::Cut, false, true)]).unwrap();
        let heavy = clutch(&[wound(Torso, WireKind::Bleeding, true, false)]).unwrap();
        assert!(heavy.strength > light.strength);
        let both = clutch(&[wound(Head, WireKind::Cut, false, false), wound(RightArm, WireKind::Cut, true, false)]).unwrap();
        assert_eq!(both.spot, Spot::RightArm);
        assert_eq!(raider_clutch(0), None);
        assert_eq!(raider_hold(&[wound(RightArm, WireKind::Cut, true, false)], 3).map(|c| c.spot), Some(Spot::RightArm));
        assert_eq!(raider_hold(&[wound(LeftLeg, WireKind::Cut, true, false)], 3), None);
        assert_eq!(raider_hold(&[], 2), raider_clutch(2));
        assert!(raider_clutch(3).unwrap().strength > raider_clutch(1).unwrap().strength);
    }

    #[test]
    fn a_mixed_weapon_shows_the_reaction_of_its_captured_type() {
        let shown = |kind: &str| {
            let blow = Blow { victim: 1, attacker: 2, source: "minecraft:player_attack".into(), weapon: None, kind: None, struck_as: Some(kind.into()), missed: 0 };
            blow.bites(Some("foundry_settlements:steel_knife".into()), None)
        };
        assert_eq!(shown("foundry_settlements:stab"), Some(false));
        assert_eq!(shown("foundry_settlements:cut"), None);
        assert_eq!(shown("foundry_settlements:bite"), Some(true));
    }

    #[test]
    fn the_free_hand_reaches_across_the_wounded_arm() {
        assert!(clutch_arm(Spot::RightArm).0 && !clutch_arm(Spot::LeftArm).0);
        let walk = [0.5, 0.0, 0.0];
        let mild = clutch_rotation(walk, clutch_arm(Spot::Belly).1, 0.0);
        let full = clutch_rotation(walk, clutch_arm(Spot::Belly).1, 1.0);
        assert!(full[0] < mild[0] && mild[0] < walk[0]);
        assert!(full.iter().zip(clutch_arm(Spot::Belly).1).all(|(a, b)| (a - b).abs() < 0.001));
    }

    /// A humanoid's parts where they hang, each a box.
    fn humanoid() -> ModelPart {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        for (name, min, size, at) in [
            ("head", [-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], [0.0, 0.0, 0.0]),
            ("body", [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], [0.0, 0.0, 0.0]),
            ("right_arm", [-3.0, -2.0, -2.0], [4.0, 12.0, 4.0], [-5.0, 2.0, 0.0]),
            ("left_arm", [-1.0, -2.0, -2.0], [4.0, 12.0, 4.0], [5.0, 2.0, 0.0]),
            ("right_leg", [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], [-1.9, 12.0, 0.0]),
            ("left_leg", [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], [1.9, 12.0, 0.0]),
        ] {
            mesh.add_or_replace_child(root, name, CubeListBuilder::create().add_box(min, size), PartPose::offset(at[0], at[1], at[2]));
        }
        LayerDefinition::create(mesh, 64, 64).bake_root()
    }

    fn in_model(part: &ModelPart, p: [f32; 3]) -> [f32; 3] {
        let m = matrix([part.x_rot, part.y_rot, part.z_rot]);
        std::array::from_fn(|i| [part.x, part.y, part.z][i] + (0..3).map(|k| m[i][k] * p[k]).sum::<f32>())
    }

    #[test]
    fn a_bent_body_stays_on_its_hips_and_keeps_its_head_and_arms() {
        for turn in [[0.35, 0.0, 0.0], [-0.15, 0.3, 0.0], [0.0, 0.0, 0.18], [0.2, -0.3, 0.1]] {
            let mut root = humanoid();
            root.get_child_mut("left_arm").unwrap().x_rot = -0.85;
            let rest = places(&root);
            let neck = in_model(root.get_child("body").unwrap(), [0.0; 3]);
            hinge(&mut root, turn);
            let body = root.get_child("body").unwrap();
            let near = |a: [f32; 3], b: [f32; 3]| assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-3), "{turn:?} {a:?} {b:?}");
            near(in_model(body, [0.0, 12.0, 0.0]), HIPS);
            near(in_model(body, [0.0; 3]), in_model(root.get_child("head").unwrap(), [0.0; 3]));
            // The shoulder is where the body has it.
            near(in_model(root.get_child("left_arm").unwrap(), [0.0; 3]), in_model(body, [5.0, 2.0, 0.0]));
            assert!(in_model(body, [0.0; 3]) != neck);
            assert_eq!(root.get_child("left_leg").map(|l| [l.x, l.y, l.z]), Some([1.9, 12.0, 0.0]));
            put_back(&mut root, &rest);
            assert_eq!(places(&root), rest);
        }
    }

    #[test]
    fn pain_bends_the_body_forward_and_a_blow_back() {
        let top = |root: &ModelPart| root.get_child("body").map(|b| b.z).unwrap();
        let mut held = humanoid();
        apply_clutch(&mut held, Some(Clutch { spot: Spot::Belly, strength: 1.0 }), |_| true);
        // The front of a model is -z.
        assert!(top(&held) < -1.0);
        let mut struck = humanoid();
        hinge(&mut struck, [flinch(FLINCH_TICKS / 2.0, 0.0).unwrap().body_x, 0.0, 0.0]);
        assert!(top(&struck) > 1.0);
        let mut armless = humanoid();
        apply_clutch(&mut armless, Some(Clutch { spot: Spot::Belly, strength: 1.0 }), |_| false);
        assert_eq!(top(&armless), 0.0);
    }

    #[test]
    fn the_holding_hand_is_at_the_wound() {
        for strength in [0.25, 1.0] {
            let hand = |spot: Spot| {
                let mut root = humanoid();
                apply_clutch(&mut root, Some(Clutch { spot, strength }), |_| true);
                in_model(root.get_child(if clutch_arm(spot).0 { "left_arm" } else { "right_arm" }).unwrap(), [0.0, 10.0, 0.0])
            };
            let head = hand(Spot::Head);
            assert!(head[1] < 1.0 && head[2] < -4.0 && head[0].abs() < 4.0, "{head:?}");
            let belly = hand(Spot::Belly);
            assert!(belly[0].abs() < 3.0 && (4.0..12.0).contains(&belly[1]) && belly[2] < -2.0, "{belly:?}");
            // Flat on the collar, which is at the top of the body: the hand is four texels thick.
            let neck = hand(Spot::Neck);
            assert!(neck[0].abs() < 5.0 && neck[1].abs() < 2.5 && neck[2] < -2.5 && neck[2] > -5.0, "{neck:?}");
        }
    }

    /// The share of the holding hand's box that is inside the other arm's box.
    fn on_the_other_arm(root: &ModelPart, spot: Spot, width: f32) -> f32 {
        let (holding, held) = if clutch_arm(spot).0 { ("left_arm", "right_arm") } else { ("right_arm", "left_arm") };
        let (hand, arm) = (root.get_child(holding).unwrap(), root.get_child(held).unwrap());
        let across = |left: bool, share: f32| if left { -1.0 + share * width } else { 1.0 - share * width };
        let turned = matrix([arm.x_rot, arm.y_rot, arm.z_rot]);
        let mut inside = 0;
        for i in 0..1000 {
            let [a, b, c] = [i % 10, i / 10 % 10, i / 100].map(|n| (n as f32 + 0.5) / 10.0);
            let p = in_model(hand, [across(holding == "left_arm", a), 7.0 + 3.0 * b, -2.0 + 4.0 * c]);
            let off = [p[0] - arm.x, p[1] - arm.y, p[2] - arm.z];
            let local: [f32; 3] = std::array::from_fn(|k| (0..3).map(|j| turned[j][k] * off[j]).sum());
            let x = if held == "left_arm" { local[0] + 1.0 } else { 1.0 - local[0] };
            inside += usize::from((0.0..=width).contains(&x) && (-2.0..=10.0).contains(&local[1]) && local[2].abs() <= 2.0);
        }
        inside as f32 / 1000.0
    }

    #[test]
    fn the_hand_across_touches_the_wounded_arm_through_the_whole_stride() {
        use VisiblePart::*;
        for (part, spot) in [(LeftArm, Spot::LeftArm), (RightArm, Spot::RightArm)] {
            for severe in [false, true] {
                let hold = clutch(&[wound(part, WireKind::Cut, severe, false)]).unwrap();
                assert_eq!((hold.spot, hold.strength), (spot, if severe { 0.5 } else { 0.25 }));
                for step in 0..16 {
                    let swing = (step as f32 / 16.0 * 2.0 * PI).cos() * 0.7;
                    let mut root = humanoid();
                    root.get_child_mut("right_arm").unwrap().x_rot = -swing;
                    root.get_child_mut("left_arm").unwrap().x_rot = swing;
                    let rest = places(&root);
                    apply_clutch(&mut root, Some(hold), |_| true);
                    for width in [3.0, 4.0] {
                        let share = on_the_other_arm(&root, spot, width);
                        assert!((0.02..0.6).contains(&share), "{spot:?} severe {severe} step {step} width {width}: {share}");
                    }
                    put_back(&mut root, &rest);
                    assert_eq!(places(&root), rest);
                }
            }
        }
    }

    #[test]
    fn flinch_turns_to_the_attacker_and_steps_away_then_ends() {
        let right = flinch(3.5, 1.0).unwrap();
        let left = flinch(3.5, -1.0).unwrap();
        assert!(right.head_y > 0.0 && left.head_y < 0.0 && right.head_x < 0.0);
        assert!(right.step[0] > 0.0 && right.step[1] < 0.0 && left.step[0] < 0.0);
        assert!(flinch(3.5, 0.0).unwrap().step[1] < 0.0);
        assert_eq!(flinch(FLINCH_TICKS, 0.0), None);
        assert_eq!(flinch(1.0, f32::NAN), None);
    }

    #[test]
    fn a_reaction_runs_in_model_ticks_and_a_stale_blow_never_plays() {
        let mut seen = Seen { at: Instant::now(), rel: 0.0, from: None };
        assert_eq!(seen.ticks(100.5), Some(0.5));
        assert_eq!(seen.ticks(103.0), Some(3.0));
        let mut late = Seen { at: Instant::now() - STALE, rel: 0.0, from: None };
        assert_eq!(late.ticks(100.0), None);
    }

    #[test]
    fn lunge_goes_forward_and_returns() {
        let mid = lunge(LUNGE_TICKS / 2.0).unwrap();
        assert!(mid.0 > 0.25 && mid.1 > 0.3);
        assert_eq!(lunge(0.0), Some((0.0, 0.0)));
        assert_eq!(lunge(LUNGE_TICKS), None);
    }

    #[test]
    fn only_bites_and_stabs_react() {
        assert_eq!(reaction_of(HitKind::Wound(Damage::Bite)), Some(true));
        assert_eq!(reaction_of(HitKind::Wound(Damage::Stab)), Some(false));
        for damage in [Damage::Cut, Damage::Blunt, Damage::Bullet, Damage::Burn] {
            assert_eq!(reaction_of(HitKind::Wound(damage)), None);
        }
        assert_eq!(reaction_of(HitKind::Diffuse), None);
    }

    #[test]
    fn bearing_is_relative_to_the_body_and_right_is_positive() {
        let me = [0.0, 0.0, 0.0];
        assert!(relative_bearing(me, 0.0, [0.0, 0.0, 2.0]).abs() < 0.01);
        assert!((relative_bearing(me, 0.0, [-2.0, 0.0, 0.0]) - 90.0).abs() < 0.01);
        assert!((relative_bearing(me, 90.0, [-2.0, 0.0, 0.0])).abs() < 0.01);
        assert!((relative_bearing(me, 0.0, [2.0, 0.0, 0.0]) + 90.0).abs() < 0.01);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swing_moves_forward_and_returns_before_expiring() {
        let start = ActionPose::Swing.rotations(0.0, 0.0, 0.0).unwrap();
        let middle = ActionPose::Swing.rotations(3.0, 0.0, 0.0).unwrap();
        let end = ActionPose::Swing.rotations(5.99, 0.0, 0.0).unwrap();
        assert!(middle.right[0] < start.right[0] - 1.0);
        assert!((end.right[0] - start.right[0]).abs() < 0.02);
        assert_eq!(middle.left, None);
        assert_eq!(ActionPose::Swing.rotations(6.0, 0.0, 0.0), None);
    }

    #[test]
    fn eating_bites_with_hand_near_face_and_tracks_head() {
        let a = ActionPose::Eat.rotations(0.0, 0.3, 0.4).unwrap();
        let b = ActionPose::Eat.rotations(2.0, 0.3, 0.4).unwrap();
        assert!(a.right[0] < -0.9 && a.right[0] > -1.0);
        assert!(b.right[0] < a.right[0]);
        assert!((a.right[1] - 0.2).abs() < 0.001);
        assert_eq!(a.left, None);
    }

    #[test]
    fn bow_raises_both_arms_and_draws_toward_aim() {
        let start = ActionPose::DrawBow.rotations(0.0, 0.2, 0.3).unwrap();
        let late = ActionPose::DrawBow.rotations(1.0, 0.2, 0.3).unwrap();
        assert!((start.right[0] - (-PI / 2.0 + 0.2)).abs() < 0.001);
        assert!(late.left.unwrap()[1] > start.left.unwrap()[1]);
        assert_eq!(ActionPose::DrawBow.rotations(20.0, 0.2, 0.3), Some(late));
    }

    #[test]
    fn invalid_or_expired_times_have_no_pose() {
        for action in [ActionPose::Swing, ActionPose::Eat, ActionPose::DrawBow] {
            for time in [-1.0, f32::NAN, f32::INFINITY] {
                assert_eq!(action.rotations(time, 0.0, 0.0), None);
            }
        }
        assert_eq!(ActionPose::Eat.rotations(ActionPose::Eat.duration(), 0.0, 0.0), None);
    }
}

#[cfg(test)]
mod cue_tests {
    use super::*;

    #[test]
    fn codes_round_trip_and_unknown_codes_are_inert() {
        for pose in [ActionPose::Swing, ActionPose::Eat, ActionPose::DrawBow] {
            assert_eq!(ActionPose::from_code(pose.code()), Some(pose));
        }
        assert_eq!(ActionPose::from_code(0), None);
        assert_eq!(ActionPose::from_code(255), None);
    }

    #[test]
    fn bow_cue_tracks_authoritative_draw_and_cancellation() {
        assert_eq!(bow_draw_cue(Some((100, 20)), 99), None);
        assert_eq!(bow_draw_cue(Some((100, 0)), 100), None);
        assert_eq!(bow_draw_cue(Some((100, 20)), 100), Some((ActionPose::DrawBow.code(), 0)));
        assert_eq!(bow_draw_cue(Some((100, 20)), 110), Some((ActionPose::DrawBow.code(), 50)));
        assert_eq!(bow_draw_cue(Some((100, 20)), 140), Some((ActionPose::DrawBow.code(), 100)));
        assert_eq!(bow_draw_cue(None, 140), None);
    }
}
