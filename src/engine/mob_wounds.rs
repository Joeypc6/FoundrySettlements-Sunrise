//! Wound marks on four-legged animals and birds: the server syncs each tracked body, a layer draws the marks.

use super::DIMENSION;
use super::wound_layers::{self, BodyArea, Surface, WoundKind, WoundVisual};
use super::wound_wire::WireKind;
use crate::core::health::{CreatureBody, MARK_BURN, MARK_CUT, MARK_DEEP_BURN, MARK_DEEP_CUT, MARK_FROST, MARK_SCAR};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_MOBS: usize = 128;
const MAX_MARKS: usize = 8;
const RANGE: f64 = 48.0;
const RANGE_Y: f64 = 32.0;
const EVERY: u64 = 10;
const RESEND: u64 = 100;
const OFFSET: f32 = 0.03;
const BLEED_SEVERE: f32 = 0.35;
const NET: &str = "foundry_settlements:mob_wounds";
/// The kinds whose renderer draws the baked vanilla layer without a scale of its own.
const KINDS: [&str; 7] = ["minecraft:cow", "minecraft:mooshroom", "minecraft:pig", "minecraft:sheep", "minecraft:goat", "minecraft:wolf", "minecraft:chicken"];
const MODEL_PARTS: [&str; 8] = ["head", "body", "right_front_leg", "left_front_leg", "right_hind_leg", "left_hind_leg", "right_leg", "left_leg"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Any,
    Foot,
    /// On the face looking forward: across from the animal's right (0) to its left (1), and down from the top.
    Front(f32, f32),
}

/// Body plan part, model part, where on it. The wire names a part by its index here.
const PARTS: [(&str, &str, Spot); 22] = [
    ("torso", "body", Spot::Any),
    ("neck", "head", Spot::Any),
    ("head", "head", Spot::Any),
    ("left_eye", "head", Spot::Front(0.8, 0.3)),
    ("right_eye", "head", Spot::Front(0.2, 0.3)),
    ("left_ear", "head", Spot::Front(1.0, 0.0)),
    ("right_ear", "head", Spot::Front(0.0, 0.0)),
    ("nose", "head", Spot::Front(0.5, 0.65)),
    ("jaw", "head", Spot::Front(0.5, 1.0)),
    ("beak", "head", Spot::Front(0.5, 0.5)),
    ("front_left_leg", "left_front_leg", Spot::Any),
    ("front_left_foot", "left_front_leg", Spot::Foot),
    ("front_right_leg", "right_front_leg", Spot::Any),
    ("front_right_foot", "right_front_leg", Spot::Foot),
    ("rear_left_leg", "left_hind_leg", Spot::Any),
    ("rear_left_foot", "left_hind_leg", Spot::Foot),
    ("rear_right_leg", "right_hind_leg", Spot::Any),
    ("rear_right_foot", "right_hind_leg", Spot::Foot),
    ("left_leg", "left_leg", Spot::Any),
    ("left_foot", "left_leg", Spot::Foot),
    ("right_leg", "right_leg", Spot::Any),
    ("right_foot", "right_leg", Spot::Foot),
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    part: usize,
    kind: WireKind,
    severe: bool,
    seed: u8,
}

impl Mark {
    fn encode(self) -> u16 {
        self.part as u16 | ((self.kind as u16) << 5) | ((self.severe as u16) << 8) | (u16::from(self.seed & 15) << 9)
    }

    fn decode(raw: u16) -> Option<Mark> {
        let part = usize::from(raw & 31);
        if raw & 0xe000 != 0 || part >= PARTS.len() {
            return None;
        }
        let kind = match (raw >> 5) & 7 {
            0 => WireKind::Cut,
            1 => WireKind::Burn,
            2 => WireKind::Infection,
            3 => WireKind::Bleeding,
            4 => WireKind::Frostbite,
            5 => WireKind::Scar,
            _ => return None,
        };
        Some(Mark { part, kind, severe: raw & 256 != 0, seed: ((raw >> 9) & 15) as u8 })
    }
}

fn mix(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}

/// The marks of a mob's body: open wounds first, scars last, at most [`MAX_MARKS`].
fn encode_body(body: &CreatureBody, base: u64) -> Vec<u16> {
    let mut open = Vec::new();
    let mut scars = Vec::new();
    for part in &body.parts {
        if part.inside || part.missing {
            continue;
        }
        let Some(code) = PARTS.iter().position(|p| p.0 == part.name) else { continue };
        let mark = |kind: WireKind, severe: bool| {
            Mark { part: code, kind, severe, seed: (mix(base ^ ((code as u64) << 8) ^ kind as u64) & 15) as u8 }.encode()
        };
        if body.bleeds && part.bleed > 0.0 {
            open.push(mark(WireKind::Bleeding, part.bleed >= BLEED_SEVERE || part.marks & MARK_DEEP_CUT != 0));
        } else if part.marks & MARK_CUT != 0 {
            open.push(mark(WireKind::Cut, part.marks & MARK_DEEP_CUT != 0));
        }
        if part.marks & MARK_BURN != 0 {
            open.push(mark(WireKind::Burn, part.marks & MARK_DEEP_BURN != 0));
        }
        if part.marks & MARK_FROST != 0 {
            open.push(mark(WireKind::Frostbite, part.marks & (MARK_FROST << 3) != 0));
        }
        if part.marks & MARK_SCAR != 0 {
            scars.push(mark(WireKind::Scar, false));
        }
    }
    open.extend(scars);
    open.truncate(MAX_MARKS);
    open
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct MobWound {
    /// The entity's network id.
    pub id: u32,
    pub marks: Vec<u16>,
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct MobWounds {
    pub all: Vec<MobWound>,
}

static TOKEN: OnceLock<ToClient<MobWounds>> = OnceLock::new();
static SEEN: Mutex<Option<HashMap<u32, Vec<u16>>>> = Mutex::new(None);
static GEOMETRY: Mutex<Option<HashMap<(&'static str, bool), Geometry>>> = Mutex::new(None);
static PLANE: Mutex<Option<ModelPart>> = Mutex::new(None);
static GORE_ON: AtomicBool = AtomicBool::new(true);

// ---------------------------------------------------------------------------------------------
// Server
// ---------------------------------------------------------------------------------------------

fn mobs_near_players(host: &dyn ServerHost, level: LevelRef) -> Vec<EntityRef> {
    let mut centres = Vec::new();
    for p in host.players().server_players() {
        if p.level(host) != Some(level) {
            continue;
        }
        if let Some(at) = p.body(host).and_then(|body| body.entity().position(host)) {
            centres.push(at);
        }
    }
    let mut ids = HashSet::new();
    let mut found = Vec::new();
    for at in centres {
        let (min, max) = ([at[0] - RANGE, at[1] - RANGE_Y, at[2] - RANGE], [at[0] + RANGE, at[1] + RANGE_Y, at[2] + RANGE]);
        let _ = level.visit_entities_in(host, min, max, &mut |e: EntityRef| {
            if found.len() >= MAX_MOBS {
                return std::ops::ControlFlow::Break(());
            }
            if KINDS.contains(&super::kind_of(host, e).as_str()) && ids.insert(e.id().get()) {
                found.push(e);
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    found
}

fn collect(host: &mut dyn ServerHost, level: LevelRef) -> MobWounds {
    let invisibility = host.effect_key("minecraft:invisibility");
    let mut all = Vec::new();
    for entity in mobs_near_players(&*host, level) {
        let Some(living) = host.living(entity) else { continue };
        if living.alive(&*host) != Some(true) || invisibility.and_then(|k| living.effect(&*host, k)).is_some() {
            continue;
        }
        let full = matches!((living.health(&*host), living.max_health(&*host)), (Some(h), Some(max)) if h >= max);
        let Some(mut data) = super::animals::read(host, entity) else { continue };
        let Some(body) = data.body.as_mut() else { continue };
        let base = entity.uuid(host).map_or(u64::from(entity.id().get()), |u| (u as u64) ^ ((u >> 64) as u64));
        let closed = body.close_wounds(full, base);
        let marks = encode_body(body, base);
        if closed {
            super::animals::write(host, entity, &data);
        }
        if !marks.is_empty() {
            all.push(MobWound { id: entity.id().get(), marks });
        }
    }
    all.sort_by_key(|w| w.id);
    MobWounds { all }
}

/// Server: sends the marks when they changed, and every 5 s for players who came near since.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    static LAST: Mutex<Option<(MobWounds, u64)>> = Mutex::new(None);
    if time % EVERY != 0 || level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    let Some(token) = TOKEN.get() else { return };
    let now = collect(host, level);
    let Ok(mut last) = LAST.lock() else { return };
    if now.all.is_empty() && last.as_ref().is_none_or(|(l, _)| l.all.is_empty()) {
        return;
    }
    if last.as_ref().is_none_or(|(l, at)| *l != now || time >= at + RESEND || time < *at) {
        if let Err(e) = token.send_to_all(host, &now) {
            log::warn!("foundry: mob wounds not sent: {e:?}");
        }
        *last = Some((now, time));
    }
}

fn received(wounds: MobWounds) -> HashMap<u32, Vec<u16>> {
    wounds
        .all
        .into_iter()
        .take(MAX_MOBS)
        .map(|mut w| {
            w.marks.truncate(MAX_MARKS);
            (w.id, w.marks)
        })
        .collect()
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<MobWounds>(PayloadId(NET.into()), |wounds, cx| {
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        if let Ok(mut g) = GEOMETRY.lock() {
            g.get_or_insert_with(|| bake_all(|layer| host.bake_layer(layer)));
        }
        if let Ok(mut g) = SEEN.lock() {
            *g = Some(received(wounds));
        }
        Ok(())
    });
    let _ = TOKEN.set(token);
}

// ---------------------------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------------------------

/// The largest box of a model part, and the model part that holds it.
#[derive(Clone, Debug, PartialEq)]
struct Cube {
    part: String,
    min: [f32; 3],
    max: [f32; 3],
}

impl Cube {
    fn volume(&self) -> f32 {
        (0..3).map(|i| self.max[i] - self.min[i]).product()
    }
}

#[derive(Clone, Debug, Default)]
struct Geometry {
    parts: HashMap<&'static str, Cube>,
    /// The upper legs are under wool.
    woolly: bool,
}

fn largest_cube(name: &str, part: &ModelPart) -> Option<Cube> {
    let own = part.polygons.chunks(6).filter_map(|faces| {
        let mut points = faces.iter().flat_map(|f| f.vertices.iter().map(|v| v.pos));
        let first = points.next()?;
        let (min, max) = points.fold((first, first), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])], [b[0].max(p[0]), b[1].max(p[1]), b[2].max(p[2])]));
        Some(Cube { part: name.to_owned(), min, max })
    });
    let below = part.children().filter_map(|(child, p)| largest_cube(child, p));
    own.chain(below).max_by(|a, b| a.volume().total_cmp(&b.volume()))
}

fn geometry(root: &ModelPart) -> Geometry {
    let parts = MODEL_PARTS.iter().filter_map(|&name| Some((name, largest_cube(name, root.get_child(name)?)?))).collect();
    Geometry { parts, woolly: false }
}

fn bake_all(bake: impl Fn(&str) -> Option<ModelPart>) -> HashMap<(&'static str, bool), Geometry> {
    let mut all = HashMap::new();
    for kind in KINDS {
        for baby in [false, true] {
            let name = if baby { format!("{kind}_baby") } else { kind.to_owned() };
            let Some(root) = bake(&format!("{name}#main")) else { continue };
            let mut found = geometry(&root);
            if kind == "minecraft:sheep" {
                if let Some(wool) = bake(&format!("{name}#wool")) {
                    let wool = geometry(&wool);
                    for part in ["head", "body"] {
                        if let Some(cube) = wool.parts.get(part) {
                            found.parts.insert(part, cube.clone());
                        }
                    }
                    found.woolly = !baby;
                }
            }
            all.insert((kind, baby), found);
        }
    }
    all
}

fn turn(v: [f32; 3], [x, y, z]: [f32; 3]) -> [f32; 3] {
    let (s, c) = x.sin_cos();
    let v = [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c];
    let (s, c) = y.sin_cos();
    let v = [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c];
    let (s, c) = z.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

/// A direction of a part's own space in the model's, from the rotations of the part and its parents, leaf first.
fn to_model(mut v: [f32; 3], chain: &[[f32; 3]]) -> [f32; 3] {
    for &rotation in chain {
        v = turn(v, rotation);
    }
    v
}

fn axis(index: usize, sign: f32) -> [f32; 3] {
    let mut v = [0.0; 3];
    v[index] = sign;
    v
}

#[derive(Clone, Copy, Debug)]
struct Placement {
    center: [f32; 3],
    axis: usize,
    sign: f32,
    size: f32,
}

/// Where on the box a mark sits: stable for its seed, on a face that can be seen.
fn place(cube: &Cube, chain: &[[f32; 3]], spot: Spot, leg: bool, woolly: bool, seed: u64) -> Option<Placement> {
    let faces: Vec<(usize, f32, [f32; 3])> = (0..3).flat_map(|k| [-1.0, 1.0].map(|s| (k, s, to_model(axis(k, s), chain)))).collect();
    let hash = mix(seed.wrapping_add(0x9e37_79b9_7f4a_7c15));
    // Model space has y down and the animal looks along -z.
    let (k, sign) = if matches!(spot, Spot::Front(..)) {
        faces.iter().min_by(|a, b| a.2[2].total_cmp(&b.2[2])).map(|f| (f.0, f.1))?
    } else {
        let seen: Vec<_> = faces.iter().filter(|f| if leg { f.2[1].abs() < 0.7 } else { f.2[1] < 0.7 }).collect();
        let face = seen.get((hash % seen.len().max(1) as u64) as usize)?;
        (face.0, face.1)
    };
    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
    let (u, v) = if to_model(axis(a, 1.0), chain)[1].abs() > to_model(axis(b, 1.0), chain)[1].abs() { (b, a) } else { (a, b) };
    let (du, dv) = (cube.max[u] - cube.min[u], cube.max[v] - cube.min[v]);
    let short = du.min(dv);
    if !(short > 0.0) {
        return None;
    }
    let share = if matches!(spot, Spot::Front(..)) { 0.4 } else { 0.75 };
    let size = (short * share).clamp(1.0, 5.0).min(short);
    let random = |shift: u32| ((hash >> shift) & 255) as f32 / 255.0;
    let (mut across, mut down) = match spot {
        Spot::Front(h, d) => (h, d),
        Spot::Foot => (random(8), 0.65 + 0.35 * random(16)),
        Spot::Any if leg && woolly => (random(8), 0.55 + 0.45 * random(16)),
        Spot::Any => (random(8), random(16)),
    };
    if spot == Spot::Foot && woolly {
        down = down.max(0.8);
    }
    let u_dir = to_model(axis(u, 1.0), chain);
    let mirrored = if u_dir[0].abs() > 0.5 { u_dir[0] < 0.0 } else { u_dir[2] < 0.0 };
    if mirrored {
        across = 1.0 - across;
    }
    if to_model(axis(v, 1.0), chain)[1] < 0.0 {
        down = 1.0 - down;
    }
    let mut center = [0.0; 3];
    center[u] = cube.min[u] + size / 2.0 + across * (du - size);
    center[v] = cube.min[v] + size / 2.0 + down * (dv - size);
    center[k] = if sign < 0.0 { cube.min[k] - OFFSET } else { cube.max[k] + OFFSET };
    Some(Placement { center, axis: k, sign, size })
}

/// The turn that points the plane's outward side (-z) along the face's normal: axis and degrees.
fn face_turn(axis: usize, sign: f32) -> ([f32; 3], f32) {
    match (axis, sign < 0.0) {
        (0, true) => ([0.0, 1.0, 0.0], 90.0),
        (0, false) => ([0.0, 1.0, 0.0], -90.0),
        (1, true) => ([1.0, 0.0, 0.0], -90.0),
        (1, false) => ([1.0, 0.0, 0.0], 90.0),
        (_, true) => ([0.0, 1.0, 0.0], 0.0),
        (_, false) => ([0.0, 1.0, 0.0], 180.0),
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------

/// The overlay sprites of a mark: skin only, and no bandage as nobody dresses a mob's wound.
fn sprites(mark: Mark, gore: bool, leg: bool) -> Vec<wound_layers::Layer> {
    let kind = match mark.kind {
        WireKind::Bleeding if !gore => WoundKind::Cut,
        WireKind::Bleeding => WoundKind::Bleeding,
        WireKind::Cut => WoundKind::Cut,
        WireKind::Burn => WoundKind::Burn,
        WireKind::Infection => WoundKind::Infection,
        WireKind::Frostbite => WoundKind::Frostbite,
        WireKind::Scar => WoundKind::Scar,
    };
    let area = if leg { BodyArea::Limb } else { BodyArea::HeadOrTorso };
    let visual = WoundVisual { kind, severe: mark.severe, tended: false, seed: mark.seed, area };
    wound_layers::layers(visual, gore).into_iter().filter(|layer| layer.surface == Surface::Skin).collect()
}

fn plane() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(root, "mark", CubeListBuilder::create().tex_offs(0, 0).add_box_faces([-4.0, -4.0, 0.0], [8.0, 8.0, 0.0], &[Direction::North]), PartPose::ZERO);
    LayerDefinition::create(mesh, 8, 8).bake_root()
}

/// The posed parts from the model's root down to `name`; `None` when the part is absent or hidden.
fn chain(model: &dyn FrameModel, name: &str) -> Option<Vec<PartPose>> {
    let part = model.part(name)?;
    if !part.visible {
        return None;
    }
    let mut poses = vec![part.pose()];
    let mut parent = part.parent;
    while let Some(index) = parent {
        let up = model.part_at(index)?;
        poses.push(up.pose());
        parent = up.parent;
        if poses.len() > 16 {
            return None;
        }
    }
    poses.reverse();
    Some(poses)
}

struct MobWoundLayer {
    kind: &'static str,
}

impl EntityRenderLayer for MobWoundLayer {
    fn submit(&self, entity: &EntityRenderState, model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext, _stock: &mut dyn StockLayerDraw) -> Result<(), String> {
        let (Some(living), Some(model)) = (entity.living.as_ref(), model) else { return Ok(()) };
        if living.death_time > 0.0 {
            return Ok(());
        }
        let Some(marks) = SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&entity.id).cloned())) else { return Ok(()) };
        let Ok(geometry) = GEOMETRY.lock() else { return Ok(()) };
        let Some(geometry) = geometry.as_ref().and_then(|g| g.get(&(self.kind, living.is_baby))) else { return Ok(()) };
        let Ok(mut guard) = PLANE.lock() else { return Ok(()) };
        let quad = guard.get_or_insert_with(plane);
        let gore = GORE_ON.load(Ordering::Relaxed);
        let tint = if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF };
        for mark in marks.iter().filter_map(|&raw| Mark::decode(raw)) {
            let (_, name, spot) = PARTS[mark.part];
            let Some(cube) = geometry.parts.get(name) else { continue };
            let Some(poses) = chain(model, &cube.part) else { continue };
            let rotations: Vec<[f32; 3]> = poses.iter().rev().map(|p| [p.x_rot, p.y_rot, p.z_rot]).collect();
            let leg = name.ends_with("leg");
            let seed = u64::from(mark.seed) | ((mark.part as u64) << 8);
            let Some(at) = place(cube, &rotations, spot, leg, geometry.woolly, seed) else { continue };
            for layer in sprites(mark, gore, leg) {
                draw.push();
                draw.scale([living.scale; 3]);
                draw.scale([1.0, -1.0, -1.0]);
                draw.translate([0.0, -1.501, 0.0]);
                for p in &poses {
                    draw.translate([p.x / 16.0, p.y / 16.0, p.z / 16.0]);
                    draw.rotate_about([0.0, 0.0, 1.0], p.z_rot.to_degrees(), [0.0; 3]);
                    draw.rotate_about([0.0, 1.0, 0.0], p.y_rot.to_degrees(), [0.0; 3]);
                    draw.rotate_about([1.0, 0.0, 0.0], p.x_rot.to_degrees(), [0.0; 3]);
                    draw.scale([p.x_scale, p.y_scale, p.z_scale]);
                }
                draw.translate(at.center.map(|v| v / 16.0));
                let (around, degrees) = face_turn(at.axis, at.sign);
                draw.rotate_about(around, degrees, [0.0; 3]);
                draw.scale([at.size / 8.0, at.size / 8.0, 1.0]);
                draw.model_part(quad, &wound_layers::texture_id(layer), tint);
                draw.pop();
            }
        }
        Ok(())
    }
}

/// Client: the mark layer on each supported animal. Asked on every resource load, so the baked boxes are dropped.
pub fn register_layers(layers: &mut dyn EntityLayers) {
    if let Ok(mut g) = GEOMETRY.lock() {
        *g = None;
    }
    for kind in KINDS {
        if let Err(e) = layers.add(LayerTarget::Entity(kind.to_owned()), Arc::new(MobWoundLayer { kind })) {
            log::warn!("foundry: the {kind} wound layer was refused: {e}");
        }
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    GORE_ON.store(super::gore_client::mode(&*host).is_on(), Ordering::Relaxed);
}

pub fn clear() {
    if let Ok(mut g) = SEEN.lock() {
        *g = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::health::Plan;

    fn body(plan: &str) -> CreatureBody {
        let path = format!("data/foundry_settlements/foundry_health/body/{plan}.json");
        let plan: Plan = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        CreatureBody::from_plan("test", &plan, 1.0)
    }

    fn decoded(body: &CreatureBody) -> Vec<Mark> {
        encode_body(body, 7).into_iter().map(|raw| Mark::decode(raw).unwrap()).collect()
    }

    fn part(body: &CreatureBody, name: &str) -> usize {
        body.parts.iter().position(|p| p.name == name).unwrap()
    }

    #[test]
    fn every_outer_part_of_both_plans_has_a_model_part() {
        for plan in ["quadruped", "bird"] {
            for p in body(plan).parts.iter().filter(|p| !p.inside && p.name != "tail") {
                let row = PARTS.iter().find(|row| row.0 == p.name).unwrap_or_else(|| panic!("{plan}: {}", p.name));
                assert!(MODEL_PARTS.contains(&row.1), "{}", row.1);
            }
        }
        assert!(PARTS.len() <= 32);
    }

    #[test]
    fn wire_round_trips_and_refuses_bad_codes() {
        let mark = Mark { part: 21, kind: WireKind::Infection, severe: true, seed: 13 };
        assert_eq!(Mark::decode(mark.encode()), Some(mark));
        for raw in [22, 31, 6 << 5, 7 << 5, 0x2000, 0x8000] {
            assert_eq!(Mark::decode(raw), None, "{raw}");
        }
        let wounds = MobWounds { all: (0..MAX_MOBS as u32 + 5).map(|id| MobWound { id, marks: vec![0; 40] }).collect() };
        let seen = received(wounds);
        assert_eq!(seen.len(), MAX_MOBS);
        assert!(seen.values().all(|m| m.len() == MAX_MARKS));
    }

    #[test]
    fn body_marks_encode_by_kind_and_stay_stable() {
        let mut cow = body("quadruped");
        assert!(decoded(&cow).is_empty());
        let leg = part(&cow, "rear_left_leg");
        cow.parts[leg].marks = MARK_CUT | MARK_BURN | MARK_DEEP_BURN | MARK_FROST | MARK_SCAR;
        let kinds: Vec<_> = decoded(&cow).iter().map(|m| (m.kind, m.severe)).collect();
        assert_eq!(kinds, [(WireKind::Cut, false), (WireKind::Burn, true), (WireKind::Frostbite, false), (WireKind::Scar, false)]);
        assert_eq!(encode_body(&cow, 7), encode_body(&cow, 7));
        cow.parts[leg].bleed = 0.5;
        assert_eq!((decoded(&cow)[0].kind, decoded(&cow)[0].severe), (WireKind::Bleeding, true));
        cow.parts[leg].missing = true;
        assert!(decoded(&cow).is_empty());
        for p in &mut cow.parts {
            p.marks = MARK_CUT | MARK_BURN;
        }
        assert_eq!(decoded(&cow).len(), MAX_MARKS);
    }

    #[test]
    fn mobs_get_skin_sprites_and_no_blood_or_bandage_without_gore() {
        let mut mark = Mark { part: 0, kind: WireKind::Bleeding, severe: false, seed: 0 };
        assert!(sprites(mark, true, false)[0].sprite.starts_with("bleed_skin"));
        assert_eq!(sprites(mark, false, false)[0].sprite, "faint_mark");
        for kind in [WireKind::Cut, WireKind::Burn, WireKind::Infection, WireKind::Frostbite, WireKind::Scar] {
            mark.kind = kind;
            for gore in [false, true] {
                assert_eq!(sprites(mark, gore, true).len(), 1, "{kind:?}");
            }
        }
    }

    #[test]
    fn the_largest_box_is_found_through_child_parts() {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        let head = mesh.add_or_replace_child(root, "head", CubeListBuilder::create(), PartPose::ZERO);
        mesh.add_or_replace_child(head, "real_head", CubeListBuilder::create().add_box([-2.0, -3.0, -2.0], [6.0, 6.0, 4.0]).add_box([0.0, 0.0, -5.0], [1.0, 1.0, 1.0]), PartPose::ZERO);
        let found = geometry(&LayerDefinition::create(mesh, 64, 32).bake_root());
        assert_eq!(found.parts["head"], Cube { part: "real_head".into(), min: [-2.0, -3.0, -2.0], max: [4.0, 3.0, 2.0] });
        assert!(!found.parts.contains_key("body"));
        assert!(bake_all(|_| None).is_empty());
    }

    #[test]
    fn marks_sit_on_seen_faces_inside_the_part() {
        let leg = Cube { part: "l".into(), min: [-2.0, 0.0, -2.0], max: [2.0, 12.0, 2.0] };
        for seed in 0..64 {
            let at = place(&leg, &[[0.0; 3]], Spot::Any, true, false, seed).unwrap();
            assert_ne!(at.axis, 1);
            assert!((at.center[at.axis].abs() - 2.03).abs() < 1e-4);
            assert!(at.center[1] - at.size / 2.0 >= -1e-4 && at.center[1] + at.size / 2.0 <= 12.0 + 1e-4);
            assert_eq!(at.center, place(&leg, &[[0.0; 3]], Spot::Any, true, false, seed).unwrap().center);
            assert!(place(&leg, &[[0.0; 3]], Spot::Foot, true, false, seed).unwrap().center[1] > 7.0);
        }
        // A cow's body is turned a quarter about x: its -z face is the belly and never chosen.
        let body = Cube { part: "b".into(), min: [-6.0, -10.0, -7.0], max: [6.0, 8.0, 3.0] };
        let turned = [[std::f32::consts::FRAC_PI_2, 0.0, 0.0]];
        let mut faces = HashSet::new();
        for seed in 0..256 {
            let at = place(&body, &turned, Spot::Any, false, false, seed).unwrap();
            assert!(to_model(axis(at.axis, at.sign), &turned)[1] < 0.7);
            faces.insert((at.axis, at.sign < 0.0));
        }
        assert_eq!(faces.len(), 5);
    }

    #[test]
    fn head_spots_face_forward_with_left_and_right_apart() {
        let head = Cube { part: "h".into(), min: [-4.0, -4.0, -6.0], max: [4.0, 4.0, 0.0] };
        let spot = |name: &str| place(&head, &[[0.0; 3]], PARTS.iter().find(|p| p.0 == name).unwrap().2, false, false, 1).unwrap();
        let (left, right, jaw) = (spot("left_eye"), spot("right_eye"), spot("jaw"));
        assert_eq!((left.axis, left.sign), (2, -1.0));
        assert!(left.center[0] > 0.0 && right.center[0] < 0.0);
        assert!(jaw.center[1] > left.center[1]);
    }

    #[test]
    fn face_turns_point_the_plane_outward() {
        for k in 0..3 {
            for sign in [-1.0, 1.0] {
                let (around, degrees) = face_turn(k, sign);
                let normal = turn([0.0, 0.0, -1.0], around.map(|v| v * degrees.to_radians()));
                assert!(normal.iter().zip(axis(k, sign)).all(|(a, b)| (a - b).abs() < 1e-5), "{k} {sign}: {normal:?}");
            }
        }
    }
}
