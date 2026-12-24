//! Wound marks on mobs: the server syncs each tracked body, a layer draws the marks.

use super::wound_layers::{self, BodyArea, Surface, WoundKind, WoundVisual};
use super::wound_wire::WireKind;
use crate::core::health::{CreatureBody, MARK_BURN, MARK_CUT, MARK_DEEP_BURN, MARK_DEEP_CUT, MARK_FROST, MARK_SCAR, MARK_SCAR_BURN, MAX_PART_CUTS};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_MOBS: usize = 128;
const MAX_CANDIDATES: usize = 1024;
const MAX_MARKS: usize = 8;
const MAX_LEVELS: usize = 16;
const RANGE: f64 = 48.0;
const RANGE_Y: f64 = 32.0;
const EVERY: u64 = 10;
const RESEND: u64 = 100;
const OFFSET: f32 = 0.03;
const BLEED_SEVERE: f32 = 0.35;
const NET: &str = "foundry_settlements:mob_wounds";
const SHEEP: &str = "minecraft:sheep";
/// The boxes a model draws around a part; a mark sits on the outer one.
const OVERLAYS: [&str; 5] = ["jacket", "left_sleeve", "right_sleeve", "left_pants", "right_pants"];

/// How a kind's model is built, which says where each body plan part is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Beast,
    Horse,
    Biped,
    /// Villagers and illagers, whose arms can be one crossed part.
    Folk,
    Spider,
    Bird,
}

/// The kinds whose size is in the baked vanilla layer, so their renderer adds no scale of its own.
const KINDS: &[(&str, Shape)] = &[
    ("minecraft:cow", Shape::Beast),
    ("minecraft:mooshroom", Shape::Beast),
    ("minecraft:pig", Shape::Beast),
    (SHEEP, Shape::Beast),
    ("minecraft:goat", Shape::Beast),
    ("minecraft:wolf", Shape::Beast),
    ("minecraft:cat", Shape::Beast),
    ("minecraft:ocelot", Shape::Beast),
    ("minecraft:fox", Shape::Beast),
    ("minecraft:polar_bear", Shape::Beast),
    ("minecraft:panda", Shape::Beast),
    ("minecraft:camel", Shape::Beast),
    ("minecraft:hoglin", Shape::Beast),
    ("minecraft:zoglin", Shape::Beast),
    ("minecraft:creeper", Shape::Beast),
    ("minecraft:turtle", Shape::Beast),
    ("minecraft:rabbit", Shape::Beast),
    ("minecraft:ravager", Shape::Beast),
    ("minecraft:sniffer", Shape::Beast),
    ("minecraft:armadillo", Shape::Beast),
    ("minecraft:horse", Shape::Horse),
    ("minecraft:donkey", Shape::Horse),
    ("minecraft:mule", Shape::Horse),
    ("minecraft:zombie_horse", Shape::Horse),
    ("minecraft:skeleton_horse", Shape::Horse),
    ("minecraft:llama", Shape::Beast),
    ("minecraft:trader_llama", Shape::Beast),
    ("minecraft:zombie", Shape::Biped),
    ("minecraft:husk", Shape::Biped),
    ("minecraft:drowned", Shape::Biped),
    ("minecraft:skeleton", Shape::Biped),
    ("minecraft:stray", Shape::Biped),
    ("minecraft:bogged", Shape::Biped),
    ("minecraft:parched", Shape::Biped),
    ("minecraft:wither_skeleton", Shape::Biped),
    ("minecraft:giant", Shape::Biped),
    ("minecraft:zombie_villager", Shape::Biped),
    ("minecraft:zombified_piglin", Shape::Biped),
    ("minecraft:piglin", Shape::Biped),
    ("minecraft:piglin_brute", Shape::Biped),
    ("minecraft:enderman", Shape::Biped),
    ("minecraft:iron_golem", Shape::Biped),
    ("minecraft:villager", Shape::Folk),
    ("minecraft:wandering_trader", Shape::Folk),
    ("minecraft:witch", Shape::Folk),
    ("minecraft:pillager", Shape::Folk),
    ("minecraft:vindicator", Shape::Folk),
    ("minecraft:evoker", Shape::Folk),
    ("minecraft:illusioner", Shape::Folk),
    ("minecraft:spider", Shape::Spider),
    ("minecraft:cave_spider", Shape::Spider),
    ("minecraft:chicken", Shape::Bird),
    ("minecraft:parrot", Shape::Bird),
    ("minecraft:strider", Shape::Bird),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Any,
    /// The last third of a limb.
    Foot,
    /// The very end of a limb, in the middle.
    Tip,
    /// On the face looking forward: across from the animal's right (0) to its left (1), and down from the top.
    Front(f32, f32),
}

/// Body plan part and where on its model part. The wire names a part by its index here.
const PARTS: &[(&str, Spot)] = &[
    ("torso", Spot::Any),
    ("neck", Spot::Any),
    ("head", Spot::Any),
    ("left_eye", Spot::Front(0.8, 0.3)),
    ("right_eye", Spot::Front(0.2, 0.3)),
    ("left_ear", Spot::Front(1.0, 0.0)),
    ("right_ear", Spot::Front(0.0, 0.0)),
    ("nose", Spot::Front(0.5, 0.65)),
    ("jaw", Spot::Front(0.5, 1.0)),
    ("beak", Spot::Front(0.5, 0.5)),
    ("front_left_leg", Spot::Any),
    ("front_left_foot", Spot::Foot),
    ("front_right_leg", Spot::Any),
    ("front_right_foot", Spot::Foot),
    ("rear_left_leg", Spot::Any),
    ("rear_left_foot", Spot::Foot),
    ("rear_right_leg", Spot::Any),
    ("rear_right_foot", Spot::Foot),
    ("left_leg", Spot::Any),
    ("left_foot", Spot::Foot),
    ("right_leg", Spot::Any),
    ("right_foot", Spot::Foot),
    ("tail", Spot::Any),
    ("thorax", Spot::Any),
    ("left_antenna", Spot::Front(0.8, 0.0)),
    ("right_antenna", Spot::Front(0.2, 0.0)),
    ("leg_1", Spot::Any),
    ("leg_2", Spot::Any),
    ("leg_3", Spot::Any),
    ("leg_4", Spot::Any),
    ("leg_5", Spot::Any),
    ("leg_6", Spot::Any),
    ("left_arm", Spot::Any),
    ("right_arm", Spot::Any),
    ("left_hand", Spot::Foot),
    ("right_hand", Spot::Foot),
    ("left_finger", Spot::Tip),
    ("right_finger", Spot::Tip),
    ("left_toe", Spot::Foot),
    ("right_toe", Spot::Foot),
    ("left_sensor", Spot::Front(0.8, 0.3)),
    ("right_sensor", Spot::Front(0.2, 0.3)),
];

/// The wire index of a body plan part; the fingers (and toes) of one side share one.
fn part_code(name: &str) -> Option<usize> {
    let name = if name.contains("finger_") || name.contains("toe_") { name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_') } else { name };
    PARTS.iter().position(|p| p.0 == name)
}

/// The model parts a body plan part may be drawn on; the first one the model shows is used.
fn model_parts(shape: Shape, part: &str) -> &'static [&'static str] {
    match (part, shape) {
        ("torso", Shape::Spider) => &["body1"],
        ("torso", _) => &["body"],
        ("thorax", _) => &["body0"],
        ("neck", Shape::Horse) => &["head_parts"],
        ("neck", Shape::Beast) => &["neck", "head"],
        ("nose" | "jaw", Shape::Horse) => &["upper_mouth", "head"],
        ("tail", _) => &["tail"],
        ("front_left_leg" | "front_left_foot", _) => &["left_front_leg"],
        ("front_right_leg" | "front_right_foot", _) => &["right_front_leg"],
        ("rear_left_leg" | "rear_left_foot", _) => &["left_hind_leg"],
        ("rear_right_leg" | "rear_right_foot", _) => &["right_hind_leg"],
        ("left_leg" | "left_foot" | "left_toe", _) => &["left_leg"],
        ("right_leg" | "right_foot" | "right_toe", _) => &["right_leg"],
        ("left_arm" | "left_hand" | "left_finger", Shape::Folk) => &["left_arm", "arms:left"],
        ("right_arm" | "right_hand" | "right_finger", Shape::Folk) => &["right_arm", "arms:right"],
        ("left_arm" | "left_hand" | "left_finger", _) => &["left_arm"],
        ("right_arm" | "right_hand" | "right_finger", _) => &["right_arm"],
        ("leg_1", _) => &["left_front_leg"],
        ("leg_2", _) => &["right_front_leg"],
        ("leg_3", _) => &["left_middle_front_leg"],
        ("leg_4", _) => &["right_middle_front_leg"],
        ("leg_5", _) => &["left_hind_leg"],
        ("leg_6", _) => &["right_hind_leg"],
        _ => &["head"],
    }
}

fn spot_of(shape: Shape, code: usize) -> Spot {
    let (name, spot) = PARTS[code];
    match (shape, name) {
        (Shape::Biped | Shape::Folk, "left_ear") => Spot::Front(1.0, 0.5),
        (Shape::Biped | Shape::Folk, "right_ear") => Spot::Front(0.0, 0.5),
        _ => spot,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    part: usize,
    kind: WireKind,
    severe: bool,
    tended: bool,
    seed: u8,
}

impl Mark {
    fn encode(self) -> u16 {
        self.part as u16 | ((self.kind as u16) << 6) | ((self.severe as u16) << 9) | (u16::from(self.seed & 15) << 10) | ((self.tended as u16) << 14)
    }

    fn decode(raw: u16) -> Option<Mark> {
        let part = usize::from(raw & 63);
        if raw & 0x8000 != 0 || part >= PARTS.len() {
            return None;
        }
        let kind = match (raw >> 6) & 7 {
            0 => WireKind::Cut,
            1 => WireKind::Burn,
            2 => WireKind::Infection,
            3 => WireKind::Bleeding,
            4 => WireKind::Frostbite,
            5 => WireKind::Scar,
            _ => return None,
        };
        Some(Mark { part, kind, severe: raw & 512 != 0, tended: raw & 0x4000 != 0, seed: ((raw >> 10) & 15) as u8 })
    }
}

fn mix(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}

/// The marks of a mob's body: each part's open wounds first, its further cuts next, scars last, at most [`MAX_MARKS`].
fn encode_body(body: &CreatureBody, base: u64) -> Vec<u16> {
    let mut open = Vec::new();
    let mut more = Vec::new();
    let mut scars = Vec::new();
    for part in &body.parts {
        if part.inside || part.missing {
            continue;
        }
        let Some(code) = part_code(&part.name) else { continue };
        // The seed follows the wound that made the mark, so bleeding, clotted and scarred it stays put.
        let cut = |kind: WireKind, wound: WireKind, severe: bool, nth: u8| {
            let tended = part.dressed && matches!(kind, WireKind::Bleeding | WireKind::Cut | WireKind::Burn);
            // A step of 5 keeps the seeds of a part's cuts apart and the first one where it was.
            let seed = ((mix(base ^ ((code as u64) << 8) ^ wound as u64) & 15) as u8 + 5 * nth) & 15;
            Mark { part: code, kind, severe, tended, seed }.encode()
        };
        let mark = |kind: WireKind, wound: WireKind, severe: bool| cut(kind, wound, severe, 0);
        let mut add = |raw: u16| {
            if !open.contains(&raw) {
                open.push(raw);
            }
        };
        if body.bleeds && part.bleed > 0.0 {
            add(mark(WireKind::Bleeding, WireKind::Cut, part.bleed >= BLEED_SEVERE || part.marks & MARK_DEEP_CUT != 0));
        } else if part.marks & MARK_CUT != 0 {
            add(mark(WireKind::Cut, WireKind::Cut, part.marks & MARK_DEEP_CUT != 0));
        }
        if part.marks & MARK_CUT != 0 {
            for nth in 1..part.cuts.min(MAX_PART_CUTS) {
                more.push(cut(WireKind::Cut, WireKind::Cut, part.marks & MARK_DEEP_CUT != 0, nth));
            }
        }
        if part.marks & MARK_BURN != 0 {
            add(mark(WireKind::Burn, WireKind::Burn, part.marks & MARK_DEEP_BURN != 0));
        }
        if part.marks & MARK_FROST != 0 {
            add(mark(WireKind::Frostbite, WireKind::Frostbite, part.marks & (MARK_FROST << 3) != 0));
        }
        if part.marks & MARK_SCAR != 0 {
            let wound = if part.marks & MARK_SCAR_BURN != 0 { WireKind::Burn } else { WireKind::Cut };
            let raw = mark(WireKind::Scar, wound, false);
            if !scars.contains(&raw) {
                scars.push(raw);
            }
        }
    }
    open.extend(more);
    open.extend(scars);
    open.truncate(MAX_MARKS);
    open
}

/// The drip cadence of a body's bleeding, on the colonists' scale; `rate` is the share of the blood lost a day.
fn bleed_byte(rate: f32) -> u8 {
    if !rate.is_finite() || rate <= 0.0 {
        return 0;
    }
    ((rate * 2.0).clamp(0.1, 1.0) * 255.0).round() as u8
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct MobWound {
    /// The entity's network id.
    pub id: u32,
    pub marks: Vec<u16>,
    /// A sheep without its wool.
    pub shorn: bool,
    /// It wears something in its animal body slot: barding, wolf armour, a carpet.
    pub barded: bool,
    /// Current bleeding, 0 (none) to 255 (fastest drip cadence).
    pub bleed: u8,
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct MobWounds {
    pub all: Vec<MobWound>,
}

static TOKEN: OnceLock<ToClient<MobWounds>> = OnceLock::new();
static SEEN: Mutex<Option<HashMap<u32, MobWound>>> = Mutex::new(None);
static GEOMETRY: Mutex<Option<HashMap<(&'static str, bool, bool), Geometry>>> = Mutex::new(None);
static PLANE: Mutex<Option<ModelPart>> = Mutex::new(None);
static GORE_ON: AtomicBool = AtomicBool::new(true);

// ---------------------------------------------------------------------------------------------
// Server
// ---------------------------------------------------------------------------------------------

/// The drawn kinds near the level's players, each with whether it is a sheep.
fn mobs_near_players(host: &dyn ServerHost, level: LevelRef) -> Vec<(EntityRef, bool)> {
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
            if found.len() >= MAX_CANDIDATES {
                return std::ops::ControlFlow::Break(());
            }
            let kind = super::kind_of(host, e);
            if KINDS.iter().any(|k| k.0 == kind) && ids.insert(e.id().get()) {
                found.push((e, kind == SHEEP));
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    found
}

fn collect(host: &mut dyn ServerHost, level: LevelRef) -> MobWounds {
    let invisibility = host.effect_key("minecraft:invisibility");
    let mut all = Vec::new();
    for (entity, sheep) in mobs_near_players(&*host, level) {
        if all.len() >= MAX_MOBS {
            break;
        }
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
        let bleed = bleed_byte(body.drip_rate());
        if closed {
            super::animals::write(host, entity, &data);
        }
        if !marks.is_empty() {
            let shorn = sheep && entity.nbt(host).is_some_and(|nbt| super::animals::gather::is_shorn(&nbt));
            let barded = host.living(entity).is_some_and(|l| l.with_equipment(&*host, EquipmentSlot::Body, |s| s.project()).flatten().is_some());
            all.push(MobWound { id: entity.id().get(), marks, shorn, barded, bleed });
        }
    }
    all.sort_by_key(|w| w.id);
    MobWounds { all }
}

/// Server, every level: sends its players the marks when they changed, and every 5 s for those who came near since.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    static LAST: Mutex<Option<HashMap<LevelRef, (MobWounds, u64)>>> = Mutex::new(None);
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
            log::warn!("foundry: mob wounds not sent: {e:?}");
        }
        if last.len() >= MAX_LEVELS {
            last.clear();
        }
        last.insert(level, (now, time));
    }
}

fn received(wounds: MobWounds) -> HashMap<u32, MobWound> {
    wounds
        .all
        .into_iter()
        .take(MAX_MOBS)
        .map(|mut w| {
            w.marks.truncate(MAX_MARKS);
            (w.id, w)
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

type Bounds = ([f32; 3], [f32; 3]);

/// One box of a model part, the model part that holds it, and its rotations at rest, its own first.
#[derive(Clone, Debug, PartialEq)]
struct Cube {
    part: String,
    min: [f32; 3],
    max: [f32; 3],
    rest: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Default)]
struct Geometry {
    parts: HashMap<&'static str, Cube>,
    /// The upper legs are under wool.
    woolly: bool,
}

fn volume((min, max): &Bounds) -> f32 {
    (0..3).map(|i| max[i] - min[i]).product()
}

fn rotation(part: &ModelPart) -> [f32; 3] {
    [part.x_rot, part.y_rot, part.z_rot]
}

/// The part's own boxes, six faces each.
fn boxes(part: &ModelPart) -> impl Iterator<Item = Bounds> + '_ {
    part.polygons.chunks(6).filter_map(|faces| {
        let mut points = faces.iter().flat_map(|f| f.vertices.iter().map(|v| v.pos));
        let first = points.next()?;
        Some(points.fold((first, first), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])], [b[0].max(p[0]), b[1].max(p[1]), b[2].max(p[2])])))
    })
}

/// The named part anywhere below `part`, with the rest rotations from it up to `part`.
fn find<'a>(part: &'a ModelPart, name: &str) -> Option<(&'a ModelPart, Vec<[f32; 3]>)> {
    if let Some(child) = part.get_child(name) {
        return Some((child, vec![rotation(child), rotation(part)]));
    }
    part.children().find_map(|(_, c)| find(c, name)).map(|(found, mut rest)| {
        rest.push(rotation(part));
        (found, rest)
    })
}

/// The part's own largest box (widened to the clothing boxes drawn around it), else the largest one below it.
fn main_cube(name: &str, part: &ModelPart, rest: Vec<[f32; 3]>) -> Option<Cube> {
    if let Some((mut min, mut max)) = boxes(part).max_by(|a, b| volume(a).total_cmp(&volume(b))) {
        for over in OVERLAYS.iter().filter_map(|n| part.get_child(n)).flat_map(boxes) {
            for i in [0, 2] {
                min[i] = min[i].min(over.0[i]);
                max[i] = max[i].max(over.1[i]);
            }
        }
        return Some(Cube { part: name.to_owned(), min, max, rest });
    }
    part.children()
        .filter_map(|(child, p)| {
            let mut chain = vec![rotation(p)];
            chain.extend_from_slice(&rest);
            main_cube(child, p, chain)
        })
        .max_by(|a, b| volume(&(a.min, a.max)).total_cmp(&volume(&(b.min, b.max))))
}

/// The box of a [`model_parts`] name; `arms:left` and `arms:right` are one side of the crossed arms.
fn cube_of(root: &ModelPart, name: &str) -> Option<Cube> {
    let Some((group, side)) = name.split_once(':') else {
        let (part, rest) = find(root, name)?;
        return main_cube(name, part, rest);
    };
    let (part, rest) = find(root, group)?;
    let across = |b: &Bounds| b.0[0] + b.1[0];
    let by_side = |a: &Bounds, b: &Bounds| across(a).total_cmp(&across(b));
    let (min, max) = if side == "left" { boxes(part).max_by(by_side) } else { boxes(part).min_by(by_side) }?;
    Some(Cube { part: group.to_owned(), min, max, rest })
}

fn geometry(root: &ModelPart, shape: Shape) -> Geometry {
    let mut parts = HashMap::new();
    for &name in PARTS.iter().flat_map(|p| model_parts(shape, p.0)) {
        if !parts.contains_key(name) {
            if let Some(cube) = cube_of(root, name) {
                parts.insert(name, cube);
            }
        }
    }
    Geometry { parts, woolly: false }
}

/// Every kind's boxes by (kind, baby, shorn); only a sheep has a shorn set.
fn bake_all(bake: impl Fn(&str) -> Option<ModelPart>) -> HashMap<(&'static str, bool, bool), Geometry> {
    let mut all = HashMap::new();
    for &(kind, shape) in KINDS {
        for baby in [false, true] {
            let name = if baby { format!("{kind}_baby") } else { kind.to_owned() };
            let Some(root) = bake(&format!("{name}#main")) else { continue };
            let mut found = geometry(&root, shape);
            if kind == SHEEP {
                all.insert((kind, baby, true), found.clone());
                if let Some(wool) = bake(&format!("{name}#wool")) {
                    let wool = geometry(&wool, shape);
                    for part in ["head", "body"] {
                        if let Some(cube) = wool.parts.get(part) {
                            found.parts.insert(part, cube.clone());
                        }
                    }
                    found.woolly = !baby;
                }
            }
            all.insert((kind, baby, false), found);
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

/// A leg or arm that stands upright at rest.
fn is_limb(name: &str, cube: &Cube) -> bool {
    let mut extent = [0.0_f32; 3];
    for k in 0..3 {
        let direction = to_model(axis(k, 1.0), &cube.rest);
        for i in 0..3 {
            extent[i] += direction[i].abs() * (cube.max[k] - cube.min[k]);
        }
    }
    (name.ends_with("leg") || name.contains("arm")) && extent[1] > extent[0].max(extent[2])
}

#[derive(Clone, Copy, Debug)]
struct Placement {
    center: [f32; 3],
    axis: usize,
    sign: f32,
    size: f32,
}

/// Where on the box a mark sits: stable for its seed whatever the pose, on a face that shows at rest.
fn place(cube: &Cube, spot: Spot, limb: bool, woolly: bool, seed: u64) -> Option<Placement> {
    let chain = cube.rest.as_slice();
    let faces: Vec<(usize, f32, [f32; 3])> = (0..3).flat_map(|k| [-1.0, 1.0].map(|s| (k, s, to_model(axis(k, s), chain)))).collect();
    let hash = mix(seed.wrapping_add(0x9e37_79b9_7f4a_7c15));
    // Model space has y down and the animal looks along -z.
    let (k, sign) = if matches!(spot, Spot::Front(..)) {
        faces.iter().min_by(|a, b| a.2[2].total_cmp(&b.2[2])).map(|f| (f.0, f.1))?
    } else {
        let seen: Vec<_> = faces.iter().filter(|f| if limb { f.2[1].abs() < 0.7 } else { f.2[1] < 0.7 }).collect();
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
        Spot::Tip => (0.5, 1.0),
        Spot::Any if limb && woolly => (random(8), 0.55 + 0.45 * random(16)),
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

/// Where a point of a part's own space is in the world, through the same steps the mark is drawn with.
fn world_point(position: [f64; 3], body_rot: f32, scale: f32, poses: &[PartPose], point: [f32; 3]) -> [f64; 3] {
    let mut p = point.map(|v| v / 16.0);
    for pose in poses.iter().rev() {
        p = turn([p[0] * pose.x_scale, p[1] * pose.y_scale, p[2] * pose.z_scale], [pose.x_rot, pose.y_rot, pose.z_rot]);
        p = [p[0] + pose.x / 16.0, p[1] + pose.y / 16.0, p[2] + pose.z / 16.0];
    }
    let [x, y, z] = [p[0], -(p[1] - 1.501), -p[2]].map(|v| f64::from(v * scale));
    let (s, c) = (-f64::from(body_rot).to_radians()).sin_cos();
    [position[0] + x * c + z * s, position[1] + y, position[2] - x * s + z * c]
}

// ---------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------

/// What a mob wears, as far as a mark on it cares.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Worn {
    head: bool,
    chest: bool,
    legs: bool,
    feet: bool,
    body: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cover {
    Bare,
    /// Cloth or armour lies over the part: the slash goes on it, this many pixels out.
    Over(f32),
    /// A helmet: its face opening leaves nothing sound to draw on.
    Hidden,
}

/// How far out armour over a body plan part sits.
fn armour_over(part: &str, worn: Worn) -> Option<f32> {
    match part {
        "torso" | "thorax" => worn.chest.then_some(1.0).or(worn.body.then_some(0.5)),
        "neck" => worn.body.then_some(0.5),
        "left_arm" | "right_arm" | "left_hand" | "right_hand" => worn.chest.then_some(1.0),
        "left_leg" | "right_leg" => worn.legs.then_some(0.5),
        "left_foot" | "right_foot" => worn.feet.then_some(1.0).or(worn.legs.then_some(0.5)),
        p if p.contains("finger") => worn.chest.then_some(1.0),
        p if p.contains("toe") => worn.feet.then_some(1.0),
        _ => None,
    }
}

/// How far out the clothes a kind's own model draws over a part sit.
fn clothing_over(kind: &str, part: &str) -> Option<f32> {
    let torso = matches!(part, "torso" | "thorax");
    let arm = matches!(part, "left_arm" | "right_arm");
    let leg = matches!(part, "left_leg" | "right_leg" | "left_foot" | "right_foot");
    let (covered, lift) = match crate::core::short(kind) {
        "villager" | "wandering_trader" | "witch" | "pillager" | "vindicator" | "evoker" | "illusioner" | "zombie_villager" => (torso || arm || leg, 0.0),
        "zombie" | "husk" | "giant" | "piglin" | "piglin_brute" | "zombified_piglin" => (torso || leg, 0.0),
        // These wear a second model layer over the body.
        "drowned" => (torso || leg, 0.3),
        "stray" | "bogged" | "parched" => (torso || arm || leg, 0.3),
        _ => (false, 0.0),
    };
    covered.then_some(lift)
}

fn cover(kind: &str, part: &str, worn: Worn) -> Cover {
    if part == "head" && worn.head {
        return Cover::Hidden;
    }
    armour_over(part, worn).or_else(|| clothing_over(kind, part)).map_or(Cover::Bare, Cover::Over)
}

/// The overlay sprites of a mark: on the skin or slashed through what covers it, or the bandage.
fn sprites(mark: Mark, gore: bool, limb: bool, covered: bool) -> Vec<wound_layers::Layer> {
    let kind = match mark.kind {
        WireKind::Bleeding => WoundKind::Bleeding,
        WireKind::Cut => WoundKind::Cut,
        WireKind::Burn => WoundKind::Burn,
        WireKind::Infection => WoundKind::Infection,
        WireKind::Frostbite => WoundKind::Frostbite,
        WireKind::Scar => WoundKind::Scar,
    };
    let area = if limb { BodyArea::Limb } else { BodyArea::HeadOrTorso };
    let visual = WoundVisual { kind, severe: mark.severe, tended: mark.tended, seed: mark.seed, area };
    let hidden = if covered { Surface::Skin } else { Surface::Clothing };
    wound_layers::layers(visual, gore).into_iter().filter(|layer| layer.surface != hidden).collect()
}

/// One quad on a box: where, on which face, how large, and whether its height runs along its own x.
#[derive(Clone, Copy, Debug)]
struct Face {
    center: [f32; 3],
    axis: usize,
    sign: f32,
    size: [f32; 2],
    turn: bool,
}

/// The four faces of a band round the box's longest axis, at the height of `at`.
fn wrap(cube: &Cube, at: [f32; 3], limb: bool) -> Vec<Face> {
    let extent: [f32; 3] = std::array::from_fn(|i| cube.max[i] - cube.min[i]);
    let long = (0..3).max_by(|&a, &b| extent[a].total_cmp(&extent[b])).unwrap_or(1);
    let band = extent[long].min(if limb { 3.0 } else { 6.0 });
    let middle = at[long].max(cube.min[long] + band / 2.0).min(cube.max[long] - band / 2.0);
    let mut faces = Vec::with_capacity(4);
    for k in (0..3).filter(|&k| k != long) {
        let other = 3 - k - long;
        for sign in [-1.0, 1.0] {
            let mut center = [0.0; 3];
            center[k] = if sign < 0.0 { cube.min[k] - 2.0 * OFFSET } else { cube.max[k] + 2.0 * OFFSET };
            center[long] = middle;
            center[other] = (cube.min[other] + cube.max[other]) / 2.0;
            // A quad turned onto an x or z face stands along y, onto a y face along z.
            let up = if k == 1 { 2 } else { 1 };
            faces.push(Face { center, axis: k, sign, size: [extent[other], band], turn: up != long });
        }
    }
    faces
}

/// Draws `quad` on a face of the part posed by `poses`.
fn draw_face(draw: &mut dyn BlockEntityDrawContext, scale: f32, poses: &[PartPose], face: Face, quad: &ModelPart, sprite: &str, tint: u32) {
    draw.push();
    draw.scale([scale; 3]);
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -1.501, 0.0]);
    for p in poses {
        draw.translate([p.x / 16.0, p.y / 16.0, p.z / 16.0]);
        draw.rotate_about([0.0, 0.0, 1.0], p.z_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], p.y_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], p.x_rot.to_degrees(), [0.0; 3]);
        draw.scale([p.x_scale, p.y_scale, p.z_scale]);
    }
    draw.translate(face.center.map(|v| v / 16.0));
    let (around, degrees) = face_turn(face.axis, face.sign);
    draw.rotate_about(around, degrees, [0.0; 3]);
    if face.turn {
        draw.rotate_about([0.0, 0.0, 1.0], 90.0, [0.0; 3]);
    }
    draw.scale([face.size[0] / 8.0, face.size[1] / 8.0, 1.0]);
    draw.model_part(quad, sprite, tint);
    draw.pop();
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
    shape: Shape,
}

impl EntityRenderLayer for MobWoundLayer {
    fn submit(&self, entity: &EntityRenderState, model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext, _stock: &mut dyn StockLayerDraw) -> Result<(), String> {
        let (Some(living), Some(model)) = (entity.living.as_ref(), model) else { return Ok(()) };
        if living.death_time > 0.0 {
            return Ok(());
        }
        let Some(seen) = SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&entity.id).cloned())) else { return Ok(()) };
        let Ok(geometry) = GEOMETRY.lock() else { return Ok(()) };
        let Some(geometry) = geometry.as_ref().and_then(|g| g.get(&(self.kind, living.is_baby, seen.shorn))) else { return Ok(()) };
        let Ok(mut guard) = PLANE.lock() else { return Ok(()) };
        let quad = guard.get_or_insert_with(plane);
        let gore = GORE_ON.load(Ordering::Relaxed);
        let tint = if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF };
        // A lying mob is turned by the renderer in a way a drip's world point does not follow.
        let mut drip = gore && !matches!(living.pose, Pose::Sleeping);
        // One bandage a part, however many wounds are under it.
        let mut wrapped: Vec<&str> = Vec::new();
        let worn = Worn {
            head: entity.head_equipment().is_some(),
            chest: entity.chest_equipment().is_some(),
            legs: entity.legs_equipment().is_some(),
            feet: entity.feet_equipment().is_some(),
            body: seen.barded,
        };
        for mark in seen.marks.iter().filter_map(|&raw| Mark::decode(raw)) {
            let shown = model_parts(self.shape, PARTS[mark.part].0).iter().find_map(|&name| {
                let cube = geometry.parts.get(name)?;
                Some((name, cube, chain(model, &cube.part)?))
            });
            let Some((name, cube, poses)) = shown else { continue };
            let part = PARTS[mark.part].0;
            let over = cover(self.kind, part, worn);
            let lift = match over {
                Cover::Hidden => continue,
                Cover::Bare => 0.0,
                Cover::Over(lift) => lift,
            };
            let limb = is_limb(name, cube);
            let seed = u64::from(mark.seed) | ((mark.part as u64) << 8);
            let Some(mut at) = place(cube, spot_of(self.shape, mark.part), limb, geometry.woolly, seed) else { continue };
            at.center[at.axis] += at.sign * lift;
            if drip && mark.kind == WireKind::Bleeding && !mark.tended && armour_over(part, worn).is_none() {
                drip = false;
                super::wound_render::note_mob_drip(entity.id, world_point(entity.position, living.body_rot, living.scale, &poses, at.center), seen.bleed);
            }
            for layer in sprites(mark, gore, limb, over != Cover::Bare) {
                let sprite = wound_layers::texture_id(layer);
                if !layer.wraps_all_faces() {
                    let face = Face { center: at.center, axis: at.axis, sign: at.sign, size: [at.size; 2], turn: false };
                    draw_face(draw, living.scale, &poses, face, quad, &sprite, tint);
                } else if !wrapped.contains(&name) {
                    wrapped.push(name);
                    for mut face in wrap(cube, at.center, limb) {
                        face.center[face.axis] += face.sign * lift;
                        face.size[0] += 2.0 * lift;
                        draw_face(draw, living.scale, &poses, face, quad, &sprite, tint);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Client: the mark layer on each supported mob. Asked on every resource load, so the baked boxes are dropped.
pub fn register_layers(layers: &mut dyn EntityLayers) {
    if let Ok(mut g) = GEOMETRY.lock() {
        *g = None;
    }
    for &(kind, shape) in KINDS {
        if let Err(e) = layers.add(LayerTarget::Entity(kind.to_owned()), Arc::new(MobWoundLayer { kind, shape })) {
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
    use crate::core::health::{HealthData, Plan, HUMANOID};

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
    fn every_outer_part_of_the_drawn_plans_has_a_wire_code() {
        let humanoid = CreatureBody::from_plan("test", HealthData::builtin().plan(HUMANOID).unwrap(), 1.0);
        for body in [body("quadruped"), body("bird"), body("insect"), body("golem"), humanoid] {
            for p in body.parts.iter().filter(|p| !p.inside) {
                assert!(part_code(&p.name).is_some(), "{}", p.name);
            }
        }
        assert_eq!(part_code("left_finger_1"), part_code("left_finger_5"));
        assert_ne!(part_code("leg_1"), part_code("leg_2"));
        assert!(PARTS.len() <= 64);
    }

    #[test]
    fn wire_round_trips_and_refuses_bad_codes() {
        let mark = Mark { part: PARTS.len() - 1, kind: WireKind::Infection, severe: true, tended: true, seed: 13 };
        assert_eq!(Mark::decode(mark.encode()), Some(mark));
        for raw in [PARTS.len() as u16, 63, 6 << 6, 7 << 6, 0x8000, 0xc000] {
            assert_eq!(Mark::decode(raw), None, "{raw}");
        }
        let wounds = MobWounds { all: (0..MAX_MOBS as u32 + 5).map(|id| MobWound { id, marks: vec![0; 40], shorn: false, barded: false, bleed: 0 }).collect() };
        let seen = received(wounds);
        assert_eq!(seen.len(), MAX_MOBS);
        assert!(seen.values().all(|w| w.marks.len() == MAX_MARKS));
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
    fn a_wound_keeps_its_place_from_bleeding_to_scar() {
        let mut cow = body("quadruped");
        let torso = part(&cow, "torso");
        for base in 0..32 {
            let only = |cow: &CreatureBody| {
                let marks: Vec<Mark> = encode_body(cow, base).into_iter().map(|raw| Mark::decode(raw).unwrap()).collect();
                assert_eq!(marks.len(), 1);
                (marks[0].part, marks[0].seed)
            };
            cow.parts[torso].marks = MARK_CUT;
            cow.parts[torso].bleed = 0.4;
            let bleeding = only(&cow);
            cow.parts[torso].bleed = 0.0;
            assert_eq!(only(&cow), bleeding);
            cow.parts[torso].marks = MARK_SCAR;
            assert_eq!(only(&cow), bleeding);
            cow.parts[torso].marks = MARK_BURN;
            let burn = only(&cow);
            cow.parts[torso].marks = MARK_SCAR | MARK_SCAR_BURN;
            assert_eq!(only(&cow), burn);
        }
    }

    #[test]
    fn mobs_get_a_bandage_when_dressed_or_bleeding_without_gore() {
        let mut mark = Mark { part: 0, kind: WireKind::Bleeding, severe: false, tended: false, seed: 0 };
        assert!(sprites(mark, true, false, false)[0].sprite.starts_with("bleed_skin"));
        assert_eq!(sprites(mark, false, false, false)[0].sprite, "bandage_diagonal");
        assert_eq!(sprites(mark, false, true, false)[0].sprite, "bandage_limb");
        mark.tended = true;
        assert_eq!(sprites(mark, true, true, false)[0].sprite, "bandage_limb_blood");
        mark.tended = false;
        for kind in [WireKind::Cut, WireKind::Burn, WireKind::Infection, WireKind::Frostbite, WireKind::Scar] {
            mark.kind = kind;
            for gore in [false, true] {
                let layers = sprites(mark, gore, true, false);
                assert!(layers.len() == 1 && !layers[0].wraps_all_faces(), "{kind:?}");
            }
        }
    }

    #[test]
    fn each_cut_on_a_part_is_drawn_apart_and_the_first_stays_put() {
        let mut cow = body("quadruped");
        let torso = part(&cow, "torso");
        cow.parts[torso].marks = MARK_CUT;
        let one = decoded(&cow);
        assert_eq!(one.len(), 1);
        cow.parts[torso].cuts = 3;
        let three = decoded(&cow);
        assert_eq!(three.len(), 3);
        assert_eq!(three[0], one[0]);
        assert!(three.iter().all(|m| m.part == one[0].part && m.kind == WireKind::Cut));
        assert!(three[0].seed != three[1].seed && three[1].seed != three[2].seed && three[0].seed != three[2].seed);
        let leg = part(&cow, "rear_left_leg");
        cow.parts[leg].marks = MARK_CUT;
        let both = decoded(&cow);
        assert_ne!(both[0].part, both[1].part, "another part's wound comes before a second cut");
    }

    #[test]
    fn clothing_and_armour_take_the_slash_instead_of_the_skin() {
        let bare = Worn::default();
        let armed = Worn { head: true, chest: true, legs: true, feet: false, body: false };
        assert_eq!(cover("minecraft:cow", "torso", bare), Cover::Bare);
        assert_eq!(cover("minecraft:villager", "torso", bare), Cover::Over(0.0));
        assert_eq!(cover("minecraft:villager", "head", bare), Cover::Bare);
        assert_eq!(cover("minecraft:stray", "left_arm", bare), Cover::Over(0.3));
        assert_eq!(cover("minecraft:skeleton", "torso", bare), Cover::Bare);
        assert_eq!(cover("minecraft:skeleton", "torso", armed), Cover::Over(1.0));
        assert_eq!(cover("minecraft:zombie", "left_leg", armed), Cover::Over(0.5));
        assert_eq!(cover("minecraft:zombie", "head", armed), Cover::Hidden);
        assert_eq!(cover("minecraft:zombie", "left_eye", armed), Cover::Bare);
        assert_eq!(cover("minecraft:horse", "torso", Worn { body: true, ..bare }), Cover::Over(0.5));
        let cut = Mark { part: 0, kind: WireKind::Cut, severe: false, tended: false, seed: 0 };
        assert_eq!(sprites(cut, true, false, true)[0].sprite, "cut_cloth_0");
        assert_eq!(sprites(cut, true, false, false)[0].sprite, "cut_skin_0");
        assert!(sprites(Mark { kind: WireKind::Scar, ..cut }, true, false, true).is_empty());
    }

    #[test]
    fn a_dressed_wound_is_sent_as_tended() {
        let mut cow = body("quadruped");
        let torso = part(&cow, "torso");
        cow.parts[torso].marks = MARK_CUT | MARK_FROST;
        assert!(decoded(&cow).iter().all(|m| !m.tended));
        cow.parts[torso].dressed = true;
        let tended: Vec<_> = decoded(&cow).iter().map(|m| (m.kind, m.tended)).collect();
        assert_eq!(tended, [(WireKind::Cut, true), (WireKind::Frostbite, false)]);
    }

    #[test]
    fn a_bandage_goes_round_the_long_axis_and_stays_on_the_part() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        for at in [0.0, 6.0, 12.0] {
            let faces = wrap(&leg, [2.0, at, 0.0], true);
            assert_eq!(faces.len(), 4);
            for f in faces {
                assert!(f.axis != 1 && !f.turn);
                assert_eq!(f.size, [4.0, 3.0]);
                assert!(f.center[1] >= 1.5 && f.center[1] <= 10.5);
            }
        }
        // Long along z: faces on x and y, each quad's height turned onto z.
        let body = cube([-4.0, -4.0, -9.0], [4.0, 4.0, 9.0], [0.0; 3]);
        for f in wrap(&body, [0.0; 3], false) {
            assert!(f.axis != 2 && f.size == [8.0, 6.0]);
            assert_eq!(f.turn, f.axis == 0);
        }
    }

    #[test]
    fn drip_cadence_follows_the_bleeding() {
        assert_eq!(bleed_byte(0.0), 0);
        assert_eq!(bleed_byte(f32::NAN), 0);
        assert!(bleed_byte(0.1) > 0);
        assert!(bleed_byte(0.1) < bleed_byte(0.3));
        assert_eq!(bleed_byte(2.0), 255);
    }

    /// Adds `name` under `parent` with one box of `size` standing on the part's origin.
    fn add(mesh: &mut MeshDefinition, parent: PartId, name: &str, size: [f32; 3]) -> PartId {
        let cubes = if size == [0.0; 3] { CubeListBuilder::create() } else { CubeListBuilder::create().add_box([-size[0] / 2.0, 0.0, -size[2] / 2.0], size) };
        mesh.add_or_replace_child(parent, name, cubes, PartPose::ZERO)
    }

    fn baked(build: impl FnOnce(&mut MeshDefinition, PartId)) -> ModelPart {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        build(&mut mesh, root);
        LayerDefinition::create(mesh, 64, 64).bake_root()
    }

    fn size(cube: &Cube) -> [f32; 3] {
        std::array::from_fn(|i| cube.max[i] - cube.min[i])
    }

    #[test]
    fn nested_parts_are_found_and_a_parts_own_box_beats_a_bigger_child() {
        // Vanilla's rabbit: head and front legs under the body, hind legs that hold only a haunch.
        let rabbit = baked(|mesh, root| {
            let body = add(mesh, root, "body", [8.0, 6.0, 10.0]);
            add(mesh, body, "head", [5.0, 5.0, 5.0]);
            let front = add(mesh, body, "frontlegs", [0.0; 3]);
            add(mesh, front, "left_front_leg", [2.0, 4.0, 2.0]);
            let back = add(mesh, root, "backlegs", [0.0; 3]);
            let hind = add(mesh, back, "left_hind_leg", [0.0; 3]);
            add(mesh, hind, "left_haunch", [2.0, 1.0, 6.0]);
        });
        let found = geometry(&rabbit, Shape::Beast).parts;
        assert_eq!(size(&found["head"]), [5.0, 5.0, 5.0]);
        assert_eq!(size(&found["left_front_leg"]), [2.0, 4.0, 2.0]);
        assert_eq!(found["left_hind_leg"].part, "left_haunch");
        assert!(!found.contains_key("right_hind_leg"));
        // A zombie's hat is bigger than its head.
        let zombie = baked(|mesh, root| {
            let head = add(mesh, root, "head", [8.0, 8.0, 8.0]);
            add(mesh, head, "hat", [9.0, 9.0, 9.0]);
        });
        assert_eq!(size(&geometry(&zombie, Shape::Biped).parts["head"]), [8.0, 8.0, 8.0]);
        assert!(bake_all(|_| None).is_empty());
    }

    #[test]
    fn folk_get_each_side_of_the_crossed_arms_and_marks_on_the_jacket() {
        let villager = baked(|mesh, root| {
            let arms = CubeListBuilder::create().add_box([-8.0, -2.0, -2.0], [4.0, 8.0, 4.0]).add_box([4.0, -2.0, -2.0], [4.0, 8.0, 4.0]).add_box([-4.0, 2.0, -2.0], [8.0, 4.0, 4.0]);
            mesh.add_or_replace_child(root, "arms", arms, PartPose::ZERO);
            let body = add(mesh, root, "body", [8.0, 12.0, 6.0]);
            add(mesh, body, "jacket", [9.0, 21.0, 7.0]);
        });
        let found = geometry(&villager, Shape::Folk).parts;
        assert_eq!((found["arms:left"].min[0], found["arms:right"].min[0]), (4.0, -8.0));
        assert_eq!(found["arms:left"].part, "arms");
        // As wide and deep as the jacket, as tall as the body.
        assert_eq!(size(&found["body"]), [9.0, 12.0, 7.0]);
        assert_eq!(model_parts(Shape::Folk, "left_hand"), ["left_arm", "arms:left"]);
    }

    #[test]
    fn a_shorn_sheep_is_marked_on_its_skin_not_on_the_missing_wool() {
        let sheep = |head: f32, body: [f32; 3]| {
            baked(|mesh, root| {
                add(mesh, root, "head", [head, head, head]);
                add(mesh, root, "body", body);
            })
        };
        let all = bake_all(|layer| match layer {
            "minecraft:sheep#main" => Some(sheep(6.0, [8.0, 16.0, 6.0])),
            "minecraft:sheep#wool" => Some(sheep(7.0, [11.5, 19.5, 9.5])),
            _ => None,
        });
        let wool = &all[&(SHEEP, false, false)];
        let shorn = &all[&(SHEEP, false, true)];
        assert_eq!((size(&wool.parts["body"]), wool.woolly), ([11.5, 19.5, 9.5], true));
        assert_eq!((size(&shorn.parts["body"]), shorn.woolly), ([8.0, 16.0, 6.0], false));
        assert_eq!(size(&shorn.parts["head"]), [6.0, 6.0, 6.0]);
    }

    fn cube(min: [f32; 3], max: [f32; 3], rest: [f32; 3]) -> Cube {
        Cube { part: "c".into(), min, max, rest: vec![rest] }
    }

    #[test]
    fn marks_sit_on_seen_faces_inside_the_part() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        assert!(is_limb("left_front_leg", &leg));
        assert!(!is_limb("body", &leg));
        assert!(!is_limb("left_front_leg", &cube([-6.0, 0.0, -2.0], [7.0, 1.0, 3.0], [0.0; 3])), "a flipper");
        for seed in 0..64 {
            let at = place(&leg, Spot::Any, true, false, seed).unwrap();
            assert_ne!(at.axis, 1);
            assert!((at.center[at.axis].abs() - 2.03).abs() < 1e-4);
            assert!(at.center[1] - at.size / 2.0 >= -1e-4 && at.center[1] + at.size / 2.0 <= 12.0 + 1e-4);
            assert_eq!(at.center, place(&leg, Spot::Any, true, false, seed).unwrap().center);
            assert!(place(&leg, Spot::Foot, true, false, seed).unwrap().center[1] > 7.0);
            assert!(place(&leg, Spot::Tip, true, false, seed).unwrap().center[1] > 10.0);
        }
        // A cow's body is turned a quarter about x: its -z face is the belly and never chosen.
        let turned = [std::f32::consts::FRAC_PI_2, 0.0, 0.0];
        let body = cube([-6.0, -10.0, -7.0], [6.0, 8.0, 3.0], turned);
        let mut faces = HashSet::new();
        for seed in 0..256 {
            let at = place(&body, Spot::Any, false, false, seed).unwrap();
            assert!(to_model(axis(at.axis, at.sign), &[turned])[1] < 0.7);
            faces.insert((at.axis, at.sign < 0.0));
        }
        assert_eq!(faces.len(), 5);
    }

    #[test]
    fn head_spots_face_forward_with_left_and_right_apart() {
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        let spot = |name: &str| place(&head, spot_of(Shape::Beast, part_code(name).unwrap()), false, false, 1).unwrap();
        let (left, right, jaw) = (spot("left_eye"), spot("right_eye"), spot("jaw"));
        assert_eq!((left.axis, left.sign), (2, -1.0));
        assert!(left.center[0] > 0.0 && right.center[0] < 0.0);
        assert!(jaw.center[1] > left.center[1]);
    }

    #[test]
    fn a_drip_starts_where_the_mark_is_drawn() {
        let ahead = |yaw: f32| world_point([10.0, 20.0, 30.0], yaw, 1.0, &[], [0.0, 0.0, -16.0]);
        let south = ahead(0.0);
        assert!((south[0] - 10.0).abs() < 1e-5 && (south[1] - 21.501).abs() < 1e-5 && (south[2] - 31.0).abs() < 1e-5);
        let west = ahead(90.0);
        assert!((west[0] - 9.0).abs() < 1e-5 && (west[2] - 30.0).abs() < 1e-5);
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
