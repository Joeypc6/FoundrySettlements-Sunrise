//! Wound marks on mobs: the server syncs each tracked body, a layer draws the marks.

use super::mob_face::{self, On, Region};
use super::wound_face::{sheet, Grid, Strip};
use super::wound_layers::{self, Size, Surface, WoundKind, WoundVisual};
use super::wound_render::pick;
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
/// How far marks lie off the part, and how far those beside each other are kept apart.
const OFFSET: f32 = 0.03;
const STEP: f32 = 0.01;
/// How far a bandage stands out.
const BANDAGE: f32 = 0.2;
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
    /// The foot or hand: the last quarter of a limb.
    Foot,
    /// The very end of a limb, in the middle.
    Tip,
    /// On the face looking forward: across from the animal's right (0) to its left (1), and down from the top.
    Front(f32, f32),
    /// Where the kind has an eye or an ear, on the animal's left or right; a person's until [`spot_of`] knows the kind.
    Face(Feature, bool),
    /// Anywhere on the ear that is a box of its own, on the animal's left or right.
    EarBox(bool),
    /// These texels of the head, on the animal's left or right.
    Texels(Region, bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Feature { Eye, Ear }

/// Body plan part and where on its model part. The wire names a part by its index here.
const PARTS: &[(&str, Spot)] = &[
    ("torso", Spot::Any),
    ("neck", Spot::Any),
    ("head", Spot::Any),
    ("left_eye", Spot::Face(Feature::Eye, true)),
    ("right_eye", Spot::Face(Feature::Eye, false)),
    ("left_ear", Spot::Face(Feature::Ear, true)),
    ("right_ear", Spot::Face(Feature::Ear, false)),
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
    ("left_sensor", Spot::Face(Feature::Eye, true)),
    ("right_sensor", Spot::Face(Feature::Eye, false)),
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
        ("nose" | "jaw", Shape::Beast) => &["head:muzzle", "nose", "head"],
        ("left_eye" | "right_eye" | "left_sensor" | "right_sensor", _) => &["head:face", "head"],
        ("left_ear", _) => &["head:left_ear", "head:side", "head"],
        ("right_ear", _) => &["head:right_ear", "head:side", "head"],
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

/// Where a mark of this kind of mob sits on the model part `on`, one of [`model_parts`].
fn spot_of(kind: &str, code: usize, on: &str) -> Spot {
    let face = mob_face::of(crate::core::short(kind));
    match PARTS[code].1 {
        Spot::Face(Feature::Ear, left) if on.ends_with("_ear") => Spot::EarBox(left),
        Spot::Face(Feature::Ear, left) => Spot::Texels(face.ear(), left),
        Spot::Face(Feature::Eye, left) => Spot::Texels(face.eye(), left),
        spot => spot,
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
            let raw = mark(WireKind::Scar, wound, wound == WireKind::Burn);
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

/// Whether wounds are drawn on this kind of mob.
pub(super) fn draws(kind: &str) -> bool {
    KINDS.iter().any(|k| k.0 == kind)
}

/// The marks a body is drawn with, in words, for `/foundry debug wound show`.
pub(super) fn described(body: &CreatureBody) -> Vec<String> {
    let word = |m: Mark| format!("{} {:?}{}{}", PARTS[m.part].0, m.kind, if m.severe { " severe" } else { "" }, if m.tended { " tended" } else { "" });
    encode_body(body, 0).into_iter().filter_map(Mark::decode).map(word).collect()
}

pub(super) fn bleeding(body: &CreatureBody) -> u8 {
    bleed_byte(body.drip_rate())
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
            if draws(&kind) && ids.insert(e.id().get()) {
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
        let bleed = bleeding(body);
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
    let own = boxes(part).max_by(|a, b| volume(a).total_cmp(&volume(b)));
    let thin = |b: &Bounds| (0..3).any(|i| b.1[i] - b.0[i] < 2.0);
    if let Some((mut min, mut max)) = own.filter(|b| !thin(b)) {
        for over in OVERLAYS.iter().filter_map(|n| part.get_child(n)).flat_map(boxes) {
            for i in [0, 2] {
                min[i] = min[i].min(over.0[i]);
                max[i] = max[i].max(over.1[i]);
            }
        }
        return Some(Cube { part: name.to_owned(), min, max, rest });
    }
    let size = |c: &Cube| volume(&(c.min, c.max));
    let below = part
        .children()
        .filter_map(|(child, p)| {
            let mut chain = vec![rotation(p)];
            chain.extend_from_slice(&rest);
            main_cube(child, p, chain)
        })
        .max_by(|a, b| size(a).total_cmp(&size(b)));
    match (own, below) {
        // A goat's head part holds only its horns; the skull hangs below it.
        (Some(own), Some(below)) if size(&below) > volume(&own) => Some(below),
        (Some((min, max)), _) => Some(Cube { part: name.to_owned(), min, max, rest }),
        (None, below) => below,
    }
}

/// The box that stands out in front of the head box, on the same model part.
fn muzzle(root: &ModelPart, head: &str) -> Option<Cube> {
    let skull = cube_of(root, head)?;
    let (part, _) = find(root, &skull.part)?;
    let (min, max) = boxes(part)
        .filter(|(min, max)| min[2] < skull.min[2] - 0.5 && max[0] - min[0] >= 2.9 && max[1] - min[1] >= 1.9 && max[2] - min[2] >= 0.9)
        .min_by(|a, b| a.0[2].total_cmp(&b.0[2]))?;
    Some(Cube { min, max, ..skull })
}

/// The box the face is painted on: the highest one large enough for a skull.
fn skull(root: &ModelPart, head: &str) -> Option<Cube> {
    let main = cube_of(root, head)?;
    let (part, _) = find(root, &main.part)?;
    let of = |b: &Bounds| (b.0[1], -volume(b));
    let (min, max) = boxes(part)
        .filter(|(min, max)| (0..3).all(|i| max[i] - min[i] > 2.99))
        .min_by(|a, b| of(a).0.total_cmp(&of(b).0).then(of(a).1.total_cmp(&of(b).1)))
        .unwrap_or((main.min, main.max));
    Some(Cube { min, max, ..main })
}

/// An ear that is a part or a small box of its own beside the skull.
fn ear_box(root: &ModelPart, head: &str, left: bool) -> Option<Cube> {
    let name = if left { "left_ear" } else { "right_ear" };
    if let Some((part, rest)) = find(root, name) {
        return main_cube(name, part, rest);
    }
    let skull = skull(root, head)?;
    let middle = |b: &Bounds| (b.0[0] + b.1[0]) / 2.0;
    let centre = middle(&(skull.min, skull.max));
    [skull.part.as_str(), head].into_iter().find_map(|name| {
        let (part, rest) = find(root, name)?;
        let beside = |b: &Bounds| if left { middle(b) - centre } else { centre - middle(b) };
        let (min, max) = boxes(part).filter(|b| beside(b) >= 1.0).max_by(|a, b| volume(a).total_cmp(&volume(b)))?;
        Some(Cube { part: name.to_owned(), min, max, rest })
    })
}

/// The box of a [`model_parts`] name; `arms:left` and `arms:right` are one side of the crossed arms, `head:muzzle` the snout.
fn cube_of(root: &ModelPart, name: &str) -> Option<Cube> {
    let Some((group, side)) = name.split_once(':') else {
        let (part, rest) = find(root, name)?;
        return main_cube(name, part, rest);
    };
    match side {
        "muzzle" => return muzzle(root, group),
        "face" | "side" => return skull(root, group),
        "left_ear" | "right_ear" => return ear_box(root, group, side == "left_ear"),
        _ => {}
    }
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
            if mob_face::of(crate::core::short(kind)).ears_are_painted() {
                // What stands beside such a skull are horns.
                found.parts.retain(|name, _| !name.ends_with("_ear"));
            }
            if kind == SHEEP {
                all.insert((kind, baby, true), found.clone());
                if let Some(wool) = bake(&format!("{name}#wool")) {
                    let wool = geometry(&wool, shape);
                    for part in ["head", "head:side", "body"] {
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

/// The texels a wound takes: its canvas starts at `at` on the face, within the texels `area` of its body part.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    grid: Grid,
    at: [f32; 2],
    size: Size,
    area: [f32; 4],
}

impl Placement {
    /// The middle of the canvas.
    fn middle(&self, lift: f32) -> [f32; 3] {
        let [w, h] = self.size.canvas();
        self.grid.point([self.at[0] + w / 2.0, self.at[1] + h / 2.0], lift)
    }

    /// Where a bleeding `mark` drips from: under the lowest texel of its run that shows.
    fn drip(&self, mark: Mark, over: Option<f32>) -> Option<[f32; 3]> {
        let run = sprites(mark, true, self.size, over.is_some()).into_iter().find(|l| l.shape == wound_layers::Shape::Run)?;
        Some(self.grid.point(wound_layers::drip(&run.sprite, self.at, self.grid.size)?, over.unwrap_or(0.0) + OFFSET))
    }
}

/// The rows of a face of `height` texels that belong to the body part: a leg ends where its foot begins.
fn rows(spot: Spot, limb: bool, woolly: bool, height: f32) -> [f32; 2] {
    let foot = (height - (height * 0.25).round().max(2.0)).floor().max(0.0);
    match spot {
        Spot::Foot => [foot, height],
        Spot::Tip => [(height - 2.0).floor().max(0.0), height],
        Spot::Any if limb && height >= 4.0 => [if woolly { (height * 0.55).ceil().min(foot - 2.0) } else { 0.0 }, foot],
        _ => [0.0, height],
    }
}

/// The texels of an eye or ear, on the side of the box it is painted on.
fn feature(cube: &Cube, spot: Spot) -> Option<(Grid, [f32; 4])> {
    let side = |on: On, left: bool| match on {
        On::Front => Grid::new(cube.min, cube.max, 2, -1.0, (1, 1.0)),
        On::Side => Grid::new(cube.min, cube.max, 0, if left { 1.0 } else { -1.0 }, (1, 1.0)),
        On::Top => Grid::new(cube.min, cube.max, 1, -1.0, (2, -1.0)),
    };
    match spot {
        Spot::Texels(region, left) => {
            let grid = side(region.on, left);
            Some((grid, region.on_side(grid.size, left)))
        }
        Spot::EarBox(left) => {
            // The side of the ear that shows most.
            let area = |g: &Grid| if g.size[0] < 0.99 || g.size[1] < 0.99 { 0.0 } else { g.size[0] * g.size[1] };
            let grid = [On::Top, On::Side, On::Front].map(|on| side(on, left)).into_iter().max_by(|a, b| area(a).total_cmp(&area(b)))?;
            Some((grid, [0.0, 0.0, grid.size[0], grid.size[1]]))
        }
        _ => None,
    }
}

/// The axis of the box that stands most upright at rest, and its sign that points down.
fn downward(cube: &Cube, among: &[usize]) -> (usize, f32) {
    let along: Vec<(usize, [f32; 3])> = among.iter().map(|&k| (k, to_model(axis(k, 1.0), &cube.rest))).collect();
    // On a level face the rows run back along the animal instead.
    let way = if along.iter().any(|(_, v)| v[1].abs() > 0.5) { 1 } else { 2 };
    let (k, v) = along.into_iter().max_by(|a, b| a.1[way].abs().total_cmp(&b.1[way].abs())).unwrap_or((1, [0.0, 1.0, 0.0]));
    (k, if v[way] < 0.0 { -1.0 } else { 1.0 })
}

/// The faces at least a texel wide, each with its normal at rest; a grid's rows run down.
fn faces(cube: &Cube) -> Vec<([f32; 3], Grid)> {
    let mut all = Vec::with_capacity(6);
    for k in 0..3 {
        let down = downward(cube, &[(k + 1) % 3, (k + 2) % 3]);
        for sign in [-1.0, 1.0] {
            let grid = Grid::new(cube.min, cube.max, k, sign, down);
            if grid.size[0] >= 1.0 && grid.size[1] >= 1.0 {
                all.push((to_model(axis(k, sign), &cube.rest), grid));
            }
        }
    }
    all
}

/// Model space has y down: the sides of an upright limb, or every face but the belly.
fn shows(normal: [f32; 3], limb: bool) -> bool {
    if limb { normal[1].abs() < 0.7 } else { normal[1] < 0.7 }
}

/// Where on the box a mark sits: stable for its seed whatever the pose, on a face that shows at rest.
fn place(cube: &Cube, code: usize, spot: Spot, limb: bool, woolly: bool, seed: u8) -> Option<Placement> {
    if let Some((grid, area)) = feature(cube, spot) {
        let canvas = Size::Tiny.canvas();
        let places: [usize; 2] = std::array::from_fn(|i| (area[i + 2] - canvas[i] + 1.001).floor().max(1.0) as usize);
        let index = pick(places[0] * places[1], seed, code as u8);
        let step = [index % places[0], index / places[0]];
        let at = std::array::from_fn(|i| (area[i] + step[i] as f32).min((grid.size[i] - canvas[i]).floor()).max(0.0));
        return Some(Placement { grid, at, size: Size::Tiny, area });
    }
    let faces = faces(cube);
    if let Spot::Front(across, down) = spot {
        // The animal looks along -z.
        let (_, grid) = faces.into_iter().min_by(|a, b| a.0[2].total_cmp(&b.0[2]))?;
        let [w, h] = Size::Tiny.canvas();
        let at = |share: f32, span: f32| (share * span.max(0.0) + 1e-3).floor();
        let [x, y] = [at(across, grid.size[0] - w), at(down, grid.size[1] - h)];
        return Some(Placement { grid, at: [x, y], size: Size::Tiny, area: [x, y, w.min(grid.size[0] - x), h.min(grid.size[1] - y)] });
    }
    let largest = match (spot, PARTS[code].0) {
        (Spot::Any, "torso" | "thorax") => Size::Large,
        (Spot::Any, _) => Size::Small,
        _ => Size::Tiny,
    };
    let rooms: Vec<(Grid, Size, [f32; 2], [usize; 2])> = faces
        .into_iter()
        .filter(|(normal, _)| shows(*normal, limb))
        .map(|(_, grid)| {
            let [top, bottom] = rows(spot, limb, woolly, grid.size[1]);
            let size = largest.fitting([grid.size[0], bottom - top]);
            let (w, h) = ((grid.size[0] - size.canvas()[0]).max(0.0), (bottom - size.canvas()[1]).max(0.0));
            let top = top.min(h).floor();
            let places = |span: f32| (span + 1.001).floor() as usize;
            if spot == Spot::Tip { (grid, size, [(w / 2.0).floor(), top], [1, 1]) } else { (grid, size, [0.0, top], [places(w), places(h - top)]) }
        })
        .collect();
    let total: usize = rooms.iter().map(|r| r.3[0] * r.3[1]).sum();
    if total == 0 {
        return None;
    }
    let mut index = pick(total, seed, code as u8);
    for (grid, size, [x, y], [across, down]) in rooms {
        if index < across * down {
            let [top, bottom] = rows(spot, limb, woolly, grid.size[1]);
            let at = [x + (index % across) as f32, y + (index / across) as f32];
            return Some(Placement { grid, at, size, area: [0.0, top, grid.size[0], bottom - top] });
        }
        index -= across * down;
    }
    None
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
fn sprites(mark: Mark, gore: bool, size: Size, covered: bool) -> Vec<wound_layers::Layer> {
    let kind = match mark.kind {
        WireKind::Bleeding => WoundKind::Bleeding,
        WireKind::Cut => WoundKind::Cut,
        WireKind::Burn => WoundKind::Burn,
        WireKind::Infection => WoundKind::Infection,
        WireKind::Frostbite => WoundKind::Frostbite,
        WireKind::Scar if mark.severe => WoundKind::BurnScar,
        WireKind::Scar => WoundKind::Scar,
    };
    let visual = WoundVisual { kind, severe: mark.severe, tended: mark.tended, seed: mark.seed, size };
    let hidden = if covered { Surface::Skin } else { Surface::Clothing };
    wound_layers::layers(visual, gore).into_iter().filter(|layer| layer.surface != hidden).collect()
}

/// A mark on its box: what [`draw_marks`] needs to know of the part.
#[derive(Clone, Copy, Debug)]
struct Site<'a> {
    cube: &'a Cube,
    code: usize,
    spot: Spot,
    limb: bool,
    at: Placement,
    /// How far out what covers the part sits; `None` on bare skin.
    over: Option<f32>,
}

/// Strips round the box: rows `y` to `y + h` along its `long` axis.
fn ring(cube: &Cube, long: usize, [y, h]: [f32; 2], ends: [f32; 2], edge: [f32; 2], lift: f32, out: &mut Vec<ModelPolygon>) {
    let (a, b) = ((long + 1) % 3, (long + 2) % 3);
    let mut from = 0.0;
    for (k, sign) in [(a, -1.0), (b, 1.0), (a, 1.0), (b, -1.0)] {
        let grid = Grid::new(cube.min, cube.max, k, sign, (long, 1.0));
        grid.strip(Strip { x: 0.0, w: grid.size[0], y, h, ends, edge, from }, lift, out);
        from += grid.size[0];
    }
}

/// Everything on the front of a head: a band round it would cover the eyes.
fn on_head(part: &str) -> bool {
    ["head", "eye", "ear", "nose", "jaw", "beak", "antenna", "sensor"].iter().any(|p| part.ends_with(p))
}

/// A dressing over the wound and a texel beside it, on the face it is on.
fn pad(at: &Placement, lift: f32, out: &mut Vec<ModelPolygon>) {
    let ([x, y], [w, h]) = (at.at, at.size.canvas());
    let (left, right) = ((x - 1.0).max(0.0), (x + w + 1.0).min(at.grid.size[0]));
    let h = h.min(at.grid.size[1] - y);
    at.grid.strip(Strip { x: left, w: right - left, y, h, ends: [0.0, 1.0], edge: [0.0, 1.0], from: 0.0 }, lift + STEP / 2.0, out);
}

fn bandage(site: &Site<'_>, lift: f32, out: &mut Vec<ModelPolygon>) {
    let cube = site.cube;
    let extent: [f32; 3] = std::array::from_fn(|i| cube.max[i] - cube.min[i]);
    if on_head(PARTS[site.code].0) {
        let (up, sign) = downward(cube, &[0, 1, 2]);
        if extent[up] >= 6.0 {
            let y = if sign > 0.0 { 1.0 } else { extent[up] - 3.0 };
            ring(cube, up, [y, 2.0], [0.0, 1.0], [0.0, 1.0], lift, out);
        }
        pad(&site.at, lift, out);
        return;
    }
    let long = (0..3).max_by(|&a, &b| extent[a].total_cmp(&extent[b])).unwrap_or(1);
    let height = match (site.spot, site.at.size) {
        (Spot::Any, Size::Large) => 6.0_f32,
        (Spot::Any, _) => 4.0,
        (Spot::Tip, _) => 2.0,
        _ => 3.0,
    };
    // Along the box, the rows of this body part alone.
    let end = |row: f32| site.at.grid.point([0.0, row], 0.0)[long] - cube.min[long];
    let (a, b) = (end(site.at.area[1]), end(site.at.area[1] + site.at.area[3]));
    let [from, to] = if site.limb { [a.min(b), a.max(b)] } else { [0.0, extent[long]] };
    let height = height.min(to - from);
    let start = (site.at.middle(0.0)[long] - cube.min[long] - height / 2.0).round();
    ring(cube, long, [start.min(to - height).max(from), height], [0.0, 1.0], [0.0, 1.0], lift, out);
    // The ring passes by the end of a long box.
    if site.at.grid.axis == long {
        pad(&site.at, lift, out);
    }
}

/// Frostbite over the whole of its part: a leg below the knee, a hoof, a muzzle, the back.
fn frost(site: &Site<'_>, lift: f32, out: &mut Vec<ModelPolygon>) {
    const EDGE: [f32; 2] = [2.0, 2.0];
    let mut lay = |grid: &Grid, [x, y, w, h]: [f32; 4], ends: [f32; 2]| {
        grid.strip(Strip { x, w, y, h, ends, edge: EDGE, from: f32::from(site.code as u8 & 15) }, lift, out);
    };
    if matches!(site.spot, Spot::Front(..) | Spot::Texels(..) | Spot::EarBox(_)) {
        lay(&site.at.grid, site.at.area, [0.0; 2]);
        return;
    }
    let head = on_head(PARTS[site.code].0);
    for (normal, grid) in faces(site.cube) {
        let [w, h] = grid.size;
        let (sole, top) = (normal[1] > 0.7, normal[1] < -0.7);
        let (from, to, ends) = match site.spot {
            Spot::Foot | Spot::Tip if sole => (0.0, h, [0.0; 2]),
            Spot::Foot if !top => (rows(site.spot, site.limb, false, h)[0], h, [1.0, 0.0]),
            Spot::Tip if !top => (h - 1.0, h, [0.0; 2]),
            Spot::Any if site.limb && !sole && !top => ((h * 0.25).round().max(site.at.area[1]), site.at.area[1] + site.at.area[3], [1.0; 2]),
            Spot::Any if !site.limb && head && !sole && !top => ((h * 0.6).round(), h, [1.0, 0.0]),
            Spot::Any if !site.limb && !head && top => (0.0, h, [0.0; 2]),
            Spot::Any if !site.limb && !head && !sole => (0.0, (h * 0.5).round(), [0.0, 2.0]),
            _ => continue,
        };
        let from = f32::max(from, 0.0);
        let rows = to - from;
        if rows >= 1.0 {
            lay(&grid, [0.0, from, w, rows], if ends[0] + ends[1] <= rows { ends } else { [0.0; 2] });
        }
    }
}

/// The sprites of a mark laid on its box; `order` keeps the marks of a mob from sharing a plane.
fn laid(site: &Site<'_>, mark: Mark, gore: bool, order: usize) -> Vec<(String, Vec<ModelPolygon>)> {
    use wound_layers::Shape::*;
    let base = site.over.unwrap_or(0.0) + OFFSET + STEP * order as f32;
    let [x, y] = site.at.at;
    sprites(mark, gore, site.at.size, site.over.is_some())
        .into_iter()
        .map(|layer| {
            let (from, size) = layer.shape.frame(site.at.size);
            let mut quads = Vec::new();
            match layer.shape {
                Wrap => bandage(site, base + BANDAGE, &mut quads),
                Frost => frost(site, base, &mut quads),
                Stain => quads.extend(site.at.grid.decal([x, y], size, base + BANDAGE + STEP * 0.75)),
                Decal | Run | Halo => quads.extend(site.at.grid.decal([x + from[0], y + from[1]], size, base)),
            }
            (layer.sprite, quads)
        })
        .filter(|(_, quads)| !quads.is_empty())
        .collect()
}

/// Draws marks on the part posed by `poses`.
fn draw_marks(draw: &mut dyn BlockEntityDrawContext, scale: f32, poses: &[PartPose], marks: Vec<(String, Vec<ModelPolygon>)>, tint: u32) {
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
    for (sprite, quads) in marks {
        draw.model_part(&sheet(quads), &wound_layers::texture_id(&sprite), tint);
    }
    draw.pop();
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
        for (order, mark) in seen.marks.iter().filter_map(|&raw| Mark::decode(raw)).enumerate() {
            let shown = model_parts(self.shape, PARTS[mark.part].0).iter().find_map(|&name| {
                let cube = geometry.parts.get(name)?;
                Some((name, cube, chain(model, &cube.part)?))
            });
            let Some((name, cube, poses)) = shown else { continue };
            let part = PARTS[mark.part].0;
            let over = match cover(self.kind, part, worn) {
                Cover::Hidden => continue,
                Cover::Bare => None,
                Cover::Over(lift) => Some(lift),
            };
            let (spot, limb) = (spot_of(self.kind, mark.part, name), is_limb(name, cube));
            let Some(at) = place(cube, mark.part, spot, limb, geometry.woolly, mark.seed) else { continue };
            if drip && mark.kind == WireKind::Bleeding && !mark.tended && armour_over(part, worn).is_none() {
                if let Some(from) = at.drip(mark, over) {
                    drip = false;
                    super::wound_render::note_mob_drip(entity.id, world_point(entity.position, living.body_rot, living.scale, &poses, from), seen.bleed);
                }
            }
            if mark.tended || (mark.kind == WireKind::Bleeding && !gore) {
                if wrapped.contains(&part) {
                    continue;
                }
                wrapped.push(part);
            }
            draw_marks(draw, living.scale, &poses, laid(&Site { cube, code: mark.part, spot, limb, at, over }, mark, gore, order), tint);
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
        let names = |mark, gore| sprites(mark, gore, Size::Small, false).into_iter().map(|l| l.sprite).collect::<Vec<_>>();
        assert_eq!(names(mark, true), ["bleed_skin_small_0"]);
        assert_eq!(names(mark, false), ["bandage"]);
        mark.tended = true;
        assert_eq!(names(mark, true), ["bandage", "stain_small_0"]);
        mark.tended = false;
        for kind in [WireKind::Cut, WireKind::Burn, WireKind::Infection, WireKind::Frostbite, WireKind::Scar] {
            mark.kind = kind;
            for gore in [false, true] {
                let shown = names(mark, gore);
                assert!(shown.len() == 1 && shown[0] != "bandage", "{kind:?}");
            }
        }
        assert_eq!(names(Mark { severe: true, ..mark }, true), ["scar_burn_small_0"]);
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
        assert_eq!(sprites(cut, true, Size::Small, true)[0].sprite, "cut_cloth_small_0");
        assert_eq!(sprites(cut, true, Size::Small, false)[0].sprite, "cut_skin_small_0");
        assert!(sprites(Mark { kind: WireKind::Scar, ..cut }, true, Size::Small, true).is_empty());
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

    /// The box a set of quads takes up.
    fn span(quads: &[ModelPolygon]) -> Bounds {
        let points: Vec<[f32; 3]> = quads.iter().flat_map(|q| q.vertices.map(|v| v.pos)).collect();
        points.iter().fold((points[0], points[0]), |(a, b), p| (std::array::from_fn(|i| a[i].min(p[i])), std::array::from_fn(|i| b[i].max(p[i]))))
    }

    fn site<'a>(cube: &'a Cube, name: &str, limb: bool, seed: u8) -> Site<'a> {
        let code = part_code(name).unwrap();
        let spot = spot_of("minecraft:cow", code, "");
        Site { cube, code, spot, limb, at: place(cube, code, spot, limb, false, seed).unwrap(), over: None }
    }

    #[test]
    fn a_bandage_goes_round_the_part_over_the_wound() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        let body = cow_body();
        for (cube, part, limb, long, height) in [(&leg, "rear_left_leg", true, 1, 4.0), (&leg, "rear_left_foot", true, 1, 3.0), (&body, "torso", false, 1, 6.0)] {
            for seed in 0..16 {
                let site = site(cube, part, limb, seed);
                let mut quads = Vec::new();
                bandage(&site, BANDAGE, &mut quads);
                let ([w, h], [x, y]) = (site.at.size.canvas(), site.at.at);
                let hit: Vec<_> = quads.iter().filter(|q| q.normal == axis(site.at.grid.axis, site.at.grid.sign)).cloned().collect();
                let (min, max) = span(&hit);
                for corner in [[x, y], [x + w, y + h]] {
                    let p = site.at.grid.point(corner, 0.0);
                    assert!((0..3).filter(|&i| i != site.at.grid.axis).all(|i| p[i] >= min[i] - 1e-3 && p[i] <= max[i] + 1e-3), "{part} {seed}: the wound is covered");
                }
                quads.retain(|q| q.normal[long] == 0.0);
                let normals: HashSet<[i32; 3]> = quads.iter().map(|q| q.normal.map(|n| n as i32)).collect();
                assert_eq!(normals.len(), 4);
                let (min, max) = span(&quads);
                assert!((max[long] - min[long] - height).abs() < 1e-4 && min[long] >= cube.min[long] - 1e-4 && max[long] <= cube.max[long] + 1e-4, "{part} {seed}");
                if limb {
                    let own = rows(site.spot, true, false, 12.0);
                    assert!(min[1] >= own[0] - 1e-4 && max[1] <= own[1] + 1e-4, "{part} {seed}");
                }
            }
        }
    }

    #[test]
    fn a_head_bandage_keeps_above_the_eyes_and_covers_the_wound() {
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        for part in ["head", "left_eye", "nose", "jaw"] {
            for seed in 0..16 {
                let site = site(&head, part, false, seed);
                let mut quads = Vec::new();
                bandage(&site, BANDAGE, &mut quads);
                let (band, pad) = quads.split_at(quads.len() - 2);
                assert_eq!((span(band).0[1], span(band).1[1]), (-3.0, -1.0));
                let ([w, h], [x, y]) = (site.at.size.canvas(), site.at.at);
                let (min, max) = span(pad);
                for corner in [[x, y], [x + w, y + h]] {
                    let p = site.at.grid.point(corner, 0.0);
                    assert!((0..3).all(|i| p[i] >= min[i] - 0.3 && p[i] <= max[i] + 0.3), "{part} {seed}");
                }
            }
        }
    }

    #[test]
    fn frostbite_covers_its_part_only() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        let rows = |cube: &Cube, part: &str, limb: bool| {
            let mut quads = Vec::new();
            frost(&site(cube, part, limb, 0), 0.0, &mut quads);
            let (min, max) = span(&quads);
            (min[1], max[1], quads.iter().map(|q| q.normal.map(|n| n as i32)).collect::<HashSet<_>>().len())
        };
        assert_eq!(rows(&leg, "rear_left_leg", true), (3.0, 9.0, 4));
        assert_eq!(rows(&leg, "rear_left_foot", true), (9.0, 12.0, 5));
        assert_eq!(rows(&leg, "left_finger_1", true), (11.0, 12.0, 5));
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        assert_eq!(rows(&head, "head", false), (1.0, 4.0, 4));
        assert_eq!(rows(&head, "left_ear", false), (-3.0, 0.0, 1));
        assert_eq!(rows(&head, "right_eye", false), (-1.0, 0.0, 1));
        // A cow's back is its box's +z face, the belly -z.
        let body = cow_body();
        let mut quads = Vec::new();
        frost(&site(&body, "torso", false, 0), 0.0, &mut quads);
        assert!(quads.iter().any(|q| q.normal == [0.0, 0.0, 1.0]) && quads.iter().all(|q| q.normal != [0.0, 0.0, -1.0]));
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
    fn nose_and_jaw_wounds_sit_on_the_snout_and_a_goats_on_its_skull() {
        let cow = baked(|mesh, root| {
            let head = CubeListBuilder::create().add_box([-4.0, -4.0, -6.0], [8.0, 8.0, 6.0]).add_box([-3.0, 1.0, -7.0], [6.0, 3.0, 1.0]).add_box([-5.0, -5.0, -5.0], [1.0, 3.0, 1.0]);
            mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
        });
        let found = geometry(&cow, Shape::Beast).parts;
        assert_eq!((size(&found["head"]), size(&found["head:muzzle"])), ([8.0, 8.0, 6.0], [6.0, 3.0, 1.0]));
        assert_eq!(found["head:muzzle"].part, "head");
        for name in ["nose", "jaw"] {
            let code = part_code(name).unwrap();
            let snout = &found[model_parts(Shape::Beast, name)[0]];
            let at = place(snout, code, spot_of("minecraft:cow", code, ""), false, false, 0).unwrap();
            assert_eq!(at.middle(0.0)[2], -7.0);
        }
        let goat = baked(|mesh, root| {
            let head = mesh.add_or_replace_child(root, "head", CubeListBuilder::create().add_box([-6.0, -11.0, -10.0], [3.0, 2.0, 1.0]), PartPose::ZERO);
            add(mesh, head, "nose", [5.0, 7.0, 10.0]);
        });
        let found = geometry(&goat, Shape::Beast).parts;
        assert_eq!((found["head"].part.as_str(), size(&found["head"])), ("nose", [5.0, 7.0, 10.0]));
        assert!(!found.contains_key("head:muzzle") && found.contains_key("nose"));
        // A sheep has no snout of its own.
        let sheep = baked(|mesh, root| {
            add(mesh, root, "head", [6.0, 6.0, 8.0]);
        });
        assert!(!geometry(&sheep, Shape::Beast).parts.contains_key("head:muzzle"));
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

    /// Turned a quarter about x: its -z face is the belly, its +z face the back.
    fn cow_body() -> Cube {
        cube([-6.0, -10.0, -7.0], [6.0, 8.0, 3.0], [std::f32::consts::FRAC_PI_2, 0.0, 0.0])
    }

    #[test]
    fn marks_sit_on_seen_faces_inside_the_part() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        assert!(is_limb("left_front_leg", &leg));
        assert!(!is_limb("body", &leg));
        assert!(!is_limb("left_front_leg", &cube([-6.0, 0.0, -2.0], [7.0, 1.0, 3.0], [0.0; 3])), "a flipper");
        let code = |name: &str| part_code(name).unwrap();
        for seed in 0..16 {
            let put = |spot| place(&leg, code("rear_left_leg"), spot, true, false, seed).unwrap();
            let at = put(Spot::Any);
            assert_ne!(at.grid.axis, 1);
            assert_eq!(at.size, Size::Small);
            assert!(at.at.iter().all(|v| v.fract() == 0.0 && *v >= 0.0));
            // The last three rows are the foot's, as with frostbite.
            assert!(at.at[0] + 3.0 <= 4.0 && at.at[1] + 4.0 <= 9.0);
            assert_eq!(at, put(Spot::Any));
            assert!(put(Spot::Foot).at[1] >= 9.0);
            assert_eq!(put(Spot::Tip).at, [1.0, 10.0]);
            let woolly = place(&leg, code("rear_left_leg"), Spot::Any, true, true, seed).unwrap();
            assert!((7.0..=9.0).contains(&woolly.at[1]) && woolly.at[1] + woolly.size.canvas()[1] <= 9.0);
        }
        let body = cow_body();
        let places: Vec<_> = (0..16).map(|seed| place(&body, code("torso"), Spot::Any, false, false, seed).unwrap()).collect();
        assert!(places.iter().enumerate().all(|(i, a)| a.size == Size::Large && !places[..i].contains(a)));
        assert!(places.iter().all(|at| to_model(axis(at.grid.axis, at.grid.sign), &body.rest)[1] < 0.7), "never on the belly");
        assert!(places.iter().map(|at| (at.grid.axis, at.grid.sign < 0.0)).collect::<HashSet<_>>().len() >= 4);
    }

    #[test]
    fn blood_runs_down_whichever_way_the_box_lies() {
        for cube in [cow_body(), cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]), cube([-4.0, -8.0, -4.0], [4.0, 0.0, 4.0], [0.4, 0.0, 0.0])] {
            for (normal, grid) in faces(&cube).into_iter().filter(|(n, _)| n[1].abs() < 0.5) {
                let [a, b] = [[0.0, 0.0], [0.0, 1.0]].map(|p| to_model(grid.point(p, 0.0), &cube.rest));
                assert!(b[1] - a[1] > 0.8, "{normal:?}");
            }
        }
    }

    #[test]
    fn head_spots_face_forward_with_left_and_right_apart() {
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        let spot = |name: &str| {
            let code = part_code(name).unwrap();
            place(&head, code, spot_of("minecraft:cow", code, ""), false, false, 1).unwrap()
        };
        let (left, right, jaw) = (spot("left_eye"), spot("right_eye"), spot("jaw"));
        assert_eq!((left.grid.axis, left.grid.sign, left.size), (2, -1.0, Size::Tiny));
        assert!(left.middle(0.0)[0] > 0.0 && right.middle(0.0)[0] < 0.0);
        assert!(jaw.at[1] > left.at[1]);
    }

    #[test]
    fn a_cows_eyes_and_ears_are_hit_where_its_skin_shows_them() {
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        // The texels each takes: its normal, then the box of them in the head's own space.
        let ear = |x: f32| ([x, -3.0, -4.0], [x, 0.0, -1.0]);
        for (part, normal, (min, max)) in [
            ("left_eye", [0.0, 0.0, -1.0], ([2.0, -1.0, -6.0], [4.0, 1.0, -6.0])),
            ("right_eye", [0.0, 0.0, -1.0], ([-4.0, -1.0, -6.0], [-2.0, 1.0, -6.0])),
            ("left_ear", [1.0, 0.0, 0.0], ear(4.0)),
            ("right_ear", [-1.0, 0.0, 0.0], ear(-4.0)),
        ] {
            for seed in 0..16 {
                let at = site(&head, part, false, seed).at;
                assert_eq!(axis(at.grid.axis, at.grid.sign), normal, "{part}");
                let [w, h] = at.size.canvas();
                for corner in [at.at, [at.at[0] + w, at.at[1] + h]] {
                    let p = at.grid.point(corner, 0.0);
                    assert!((0..3).all(|i| p[i] >= min[i] && p[i] <= max[i]), "{part} {seed} {p:?}");
                }
            }
        }
    }

    #[test]
    fn ears_that_stand_out_are_marked_and_horns_are_not() {
        let head = |ear: f32| {
            baked(move |mesh, root| {
                let head = CubeListBuilder::create().add_box([-3.0, -3.0, -4.0], [6.0, 6.0, 4.0]).add_box([1.0, -3.0 - ear, -2.0], [2.0, ear, 1.0]).add_box([-3.0, -3.0 - ear, -2.0], [2.0, ear, 1.0]);
                mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
            })
        };
        let all = bake_all(|layer| matches!(layer, "minecraft:wolf#main" | "minecraft:cow#main").then(|| head(3.0)));
        for (part, side) in [("left_ear", 1.0), ("right_ear", -1.0)] {
            let code = part_code(part).unwrap();
            let on = |kind: &'static str| {
                let parts = &all[&(kind, false, false)].parts;
                model_parts(Shape::Beast, part).iter().find_map(|name| Some((*name, parts.get(name)?))).unwrap()
            };
            let (name, ear) = on("minecraft:wolf");
            assert_eq!((size(ear), ear.min[0]), ([2.0, 3.0, 1.0], if side > 0.0 { 1.0 } else { -3.0 }));
            assert_eq!(spot_of("minecraft:wolf", code, name), Spot::EarBox(side > 0.0));
            for seed in 0..16 {
                let at = place(ear, code, spot_of("minecraft:wolf", code, name), false, false, seed).unwrap();
                assert!((at.grid.axis, at.grid.sign) == (2, -1.0) && at.at[1] + 2.0 <= 3.0);
            }
            let (name, skull) = on("minecraft:cow");
            assert_eq!((name, size(skull)), ("head:side", [6.0, 6.0, 4.0]));
            let at = place(skull, code, spot_of("minecraft:cow", code, name), false, false, 0).unwrap();
            assert_eq!((at.grid.axis, at.grid.sign), (0, side));
        }
    }

    #[test]
    fn a_mobs_drop_leaves_the_run_that_shows() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        for (cube, part, limb) in [(&leg, "rear_left_leg", true), (&leg, "rear_left_foot", true), (&cow_body(), "torso", false)] {
            for seed in 0..16 {
                for over in [None, Some(0.5)] {
                    let site = Site { over, ..site(cube, part, limb, seed) };
                    let mark = Mark { part: site.code, kind: WireKind::Bleeding, severe: true, tended: false, seed };
                    let from = site.at.drip(mark, over).unwrap();
                    let (min, max) = span(&laid(&site, mark, true, 0)[0].1);
                    assert!((0..3).all(|i| from[i] >= min[i] - 1e-3 && from[i] <= max[i] + 1e-3), "{part} {seed} {from:?}");
                }
            }
        }
    }

    #[test]
    fn a_drip_starts_where_the_mark_is_drawn() {
        let ahead = |yaw: f32| world_point([10.0, 20.0, 30.0], yaw, 1.0, &[], [0.0, 0.0, -16.0]);
        let south = ahead(0.0);
        assert!((south[0] - 10.0).abs() < 1e-5 && (south[1] - 21.501).abs() < 1e-5 && (south[2] - 31.0).abs() < 1e-5);
        let west = ahead(90.0);
        assert!((west[0] - 9.0).abs() < 1e-5 && (west[2] - 30.0).abs() < 1e-5);
    }
}
