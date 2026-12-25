//! Wound marks on mobs: the server syncs each tracked body, a layer draws the marks.

use super::mob_face::{self, Face, On, Open, Skin};
use super::wound_face::{sheet, Grid, Strip};
use super::wound_layers::{self, Size, Surface, WoundKind, WoundVisual};
use super::wound_render::{pick, stride};
use super::wound_wire::WireKind;
use crate::core::health::{CreatureBody, MARK_BURN, MARK_CUT, MARK_DEEP_BURN, MARK_DEEP_CUT, MARK_FROST, MARK_SCAR, MARK_SCAR_BURN, MAX_PART_CUTS};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod drawn;
pub use drawn::watch_renderers;
pub(super) use drawn::draws_itself;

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
const CAT: &str = "minecraft:cat";
/// The share of a tiny wound a player must see, and of one that could be smaller.
const ENOUGH: f32 = 0.74;
const LARGER: f32 = 0.9;

/// How a kind's model is built, which says where each body plan part is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Beast,
    Camel,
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
    (CAT, Shape::Beast),
    ("minecraft:ocelot", Shape::Beast),
    ("minecraft:fox", Shape::Beast),
    ("minecraft:polar_bear", Shape::Beast),
    ("minecraft:panda", Shape::Beast),
    ("minecraft:camel", Shape::Camel),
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
    ("minecraft:zombie_villager", Shape::Folk),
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
    /// Where the kind has an eye or an ear, on the animal's left or right; [`spot_of`] looks it up.
    Face(Feature, bool),
    /// Anywhere on the ear that is a box of its own, on the animal's left or right.
    EarBox(bool),
    /// These texels (x, y, width, height) of a side of the head's box of this number, on the animal's left or right.
    Texels(u8, On, [u8; 4], bool),
    /// Only on these texels of the front of a head: the nose or the jaw between the eyes.
    Flat([u8; 4]),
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
    ("left_fin", Spot::Any),
    ("right_fin", Spot::Any),
    ("left_gill", Spot::Any),
    ("right_gill", Spot::Any),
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
        ("torso" | "left_fin" | "right_fin" | "left_gill" | "right_gill", _) => &["body"],
        ("thorax", _) => &["body0"],
        // A foal's neck hangs below its head part.
        ("neck", Shape::Horse) => &["neck_r1", "head_parts"],
        ("neck", Shape::Beast | Shape::Camel) => &["neck", "head"],
        // The largest box of a camel's head part is its neck; the skull stands on it.
        ("head", Shape::Camel) => &["head:face"],
        ("nose" | "jaw", Shape::Horse) => &["upper_mouth", "head:face"],
        // The nose hangs over the mouth; the jaw is marked beside it.
        ("nose", Shape::Folk) => &["nose", "head:muzzle", "head:face"],
        ("jaw", Shape::Folk) => &["head:face"],
        ("nose" | "jaw", _) => &["head:muzzle", "nose", "head:face"],
        ("beak", Shape::Bird) => &["beak", "beak2", "beak1", "body:muzzle", "head", "body"],
        // A strider and a chick have their face on the body.
        ("neck" | "head", Shape::Bird) => &["head", "body"],
        ("left_eye" | "right_eye", Shape::Bird) => &["head:face", "body"],
        ("left_eye" | "right_eye" | "left_sensor" | "right_sensor", _) => &["head:face", "head"],
        ("left_ear", _) => &["head:left_ear", "head:side", "head"],
        ("right_ear", _) => &["head:right_ear", "head:side", "head"],
        ("tail", _) => &["tail"],
        ("front_left_leg" | "front_left_foot", _) => &["left_front_leg"],
        ("front_right_leg" | "front_right_foot", _) => &["right_front_leg"],
        ("rear_left_leg" | "rear_left_foot", _) => &["left_hind_leg"],
        ("rear_right_leg" | "rear_right_foot", _) => &["right_hind_leg"],
        // A robe hides the upper legs: their wounds show on it.
        ("left_leg", Shape::Folk) => &["robe:left", "left_leg"],
        ("right_leg", Shape::Folk) => &["robe:right", "right_leg"],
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

/// Where a mark sits on the box `cube` of the name `on`, one of [`model_parts`].
fn spot_of(shape: Shape, code: usize, on: &str, cube: &Cube) -> Spot {
    let ((eye, eyes), (ear, ears)) = (cube.skin.eyes, cube.skin.ears);
    let flat = match PARTS[code].0 {
        "nose" => cube.skin.nose,
        "jaw" => cube.skin.jaw,
        _ => None,
    };
    if let Some(at) = flat.filter(|_| on == "head:face") {
        return Spot::Flat(at);
    }
    match PARTS[code].1 {
        Spot::Face(Feature::Ear, left) if on.ends_with("_ear") => Spot::EarBox(left),
        Spot::Face(Feature::Ear, left) => Spot::Texels(cube.skin.ear_box, ear, ears[usize::from(left)], left),
        Spot::Face(Feature::Eye, left) => Spot::Texels(mob_face::EYED[usize::from(left)], eye, eyes[usize::from(left)], left),
        Spot::Front(_, down) if shape == Shape::Folk && on == "head:face" => Spot::Front(0.2, down),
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

/// Whether wounds are drawn on this kind of mob; of another mod's kinds on every living one.
pub(super) fn draws(kind: &str) -> bool {
    KINDS.iter().any(|k| k.0 == kind) || modded(kind)
}

/// A kind of another mod: our own colonists and raiders draw their wounds themselves.
pub(super) fn modded(kind: &str) -> bool {
    kind.split_once(':').is_some_and(|(space, _)| !matches!(space, "minecraft" | "foundry_settlements"))
}

/// Whether the server looks for wounds on an entity; another mod's kinds are of any sort, so those must be `living`.
fn followed(kind: &str, living: impl FnOnce() -> bool) -> bool {
    draws(kind) && (!modded(kind) || living())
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
    /// A sheep without its wool, or a Persian cat, whose skin leaves the muzzle out.
    pub bare: bool,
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

/// What a kind's saved state says of [`MobWound::bare`].
type Bare = fn(&Compound) -> bool;

fn bare_of(kind: &str) -> Option<Bare> {
    match kind {
        SHEEP => Some(super::animals::gather::is_shorn),
        CAT => Some(is_persian),
        _ => None,
    }
}

/// Whether a cat's saved state names the flat-faced breed (`variant`, as a cat saves it).
fn is_persian(nbt: &Compound) -> bool {
    matches!(nbt.get(&JavaString::from("variant")), Some(Tag::String(v)) if *v == JavaString::from("minecraft:persian"))
}

/// The drawn kinds near the level's players.
fn mobs_near_players(host: &dyn ServerHost, level: LevelRef) -> Vec<(EntityRef, Option<Bare>)> {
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
            if followed(&kind, || host.living(e).is_some()) && ids.insert(e.id().get()) {
                found.push((e, bare_of(&kind)));
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    found
}

fn collect(host: &mut dyn ServerHost, level: LevelRef) -> MobWounds {
    let invisibility = host.effect_key("minecraft:invisibility");
    let mut all = Vec::new();
    for (entity, look) in mobs_near_players(&*host, level) {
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
            let bare = match look { Some(look) => entity.nbt(host).is_some_and(|nbt| look(&nbt)), None => false };
            let barded = host.living(entity).is_some_and(|l| l.with_equipment(&*host, EquipmentSlot::Body, |s| s.project()).flatten().is_some());
            all.push(MobWound { id: entity.id().get(), marks, bare, barded, bleed });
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
    /// Its place among the part's boxes, and what is painted on them.
    nth: u8,
    skin: &'static Skin,
    min: [f32; 3],
    max: [f32; 3],
    rest: Vec<[f32; 3]>,
    /// The cloth and the skin its marks lie on, when that is more than one box; it is the box round them then.
    planes: Vec<Cube>,
}

impl Cube {
    fn size(&self) -> [f32; 3] {
        std::array::from_fn(|i| self.max[i] - self.min[i])
    }

    /// The boxes marks lie on.
    fn boxes(&self) -> &[Cube] {
        if self.planes.is_empty() { std::slice::from_ref(self) } else { &self.planes }
    }

    /// Whether `part` has only some of this box: a neck the base of the skull, a strider's head one end of its body.
    fn zoned(&self, part: &str) -> bool {
        self.skin.zones.iter().any(|z| z.of == part)
    }

    /// The rectangle of a face that is of such a part.
    fn zone(&self, part: &str, nth: u8, grid: &Grid) -> Option<[f32; 4]> {
        let zone = self.skin.zones.iter().find(|z| z.of == part && z.nth == nth && usize::from(z.axis) == grid.axis && (z.sign < 0) == (grid.sign < 0.0))?;
        let [x, y, w, h] = zone.at.map(f32::from);
        Some([x, y, w.min(grid.size[0] - x), h.min(grid.size[1] - y)])
    }

    /// All of it: the box, the face and its normal at rest, and the rectangle.
    fn zones(&self, part: &str) -> Vec<(u8, [f32; 3], Grid, [f32; 4])> {
        if !self.zoned(part) {
            return Vec::new();
        }
        let sides = self.boxes().iter().flat_map(|holder| faces(holder, None).into_iter().map(move |(normal, grid)| (holder.nth, normal, grid)));
        sides.filter_map(|(nth, normal, grid)| Some((nth, normal, grid, self.zone(part, nth, &grid)?))).collect()
    }

    /// Gives it the planes the table has for its part; `whole` makes it the box round them.
    fn dress(&mut self, whole: bool) {
        let planes = self.skin.planes.iter().filter(|p| p.part == self.part);
        self.planes = planes.map(|p| Cube { part: self.part.clone(), nth: p.nth, skin: self.skin, min: p.min, max: p.max, rest: self.rest.clone(), planes: Vec::new() }).collect();
        if whole && !self.planes.is_empty() {
            self.nth = mob_face::WHOLE;
            for plane in &self.planes {
                self.min = std::array::from_fn(|i| self.min[i].min(plane.min[i]));
                self.max = std::array::from_fn(|i| self.max[i].max(plane.max[i]));
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Geometry {
    parts: HashMap<&'static str, Cube>,
    /// The upper legs are under wool.
    woolly: bool,
    /// Where each mark drawn so far sits, by part, box and seed.
    places: HashMap<(usize, &'static str, u8), Option<Placement>>,
}

/// A flat box counts as a hundredth of a texel thick.
fn volume((min, max): &Bounds) -> f32 {
    (0..3).map(|i| (max[i] - min[i]).max(0.01)).product()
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

/// The part's own boxes that its skin paints, each with its place among all of them.
fn painted<'a>(name: &'a str, part: &'a ModelPart, skin: &'static Skin) -> impl Iterator<Item = (u8, Bounds)> + 'a {
    boxes(part).enumerate().map(|(nth, b)| (nth as u8, b)).filter(move |(nth, _)| !skin.is_blank(name, *nth))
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

/// The part's own largest box, else the largest one below it.
fn main_cube(name: &str, part: &ModelPart, rest: Vec<[f32; 3]>, skin: &'static Skin) -> Option<Cube> {
    let own = painted(name, part, skin).max_by(|a, b| volume(&a.1).total_cmp(&volume(&b.1)));
    let thin = |b: &Bounds| (0..3).any(|i| b.1[i] - b.0[i] < 2.0);
    let make = |(nth, (min, max)): (u8, Bounds), rest| Cube { part: name.to_owned(), nth, skin, min, max, rest, planes: Vec::new() };
    if let Some(own) = own.filter(|b| !thin(&b.1)) {
        return Some(make(own, rest));
    }
    let size = |c: &Cube| volume(&(c.min, c.max));
    let below = part
        .children()
        // A young rabbit's head hangs below its body and is none of it.
        .filter(|(child, _)| *child != "head" || name == "head")
        .filter_map(|(child, p)| {
            let mut chain = vec![rotation(p)];
            chain.extend_from_slice(&rest);
            main_cube(child, p, chain, skin)
        })
        .max_by(|a, b| size(a).total_cmp(&size(b)));
    match (own, below) {
        // A goat's head part holds only its horns; the skull hangs below it.
        (Some((_, own)), Some(below)) if size(&below) > volume(&own) => Some(below),
        (Some(own), _) => Some(make(own, rest)),
        (None, below) => below,
    }
}

/// The box that stands out in front of the head box, on the same model part.
fn muzzle(root: &ModelPart, head: &str, skin: &'static Skin) -> Option<Cube> {
    let skull = skull(root, head, skin)?;
    let (part, _) = find(root, &skull.part)?;
    let centre = skull.min[0] + skull.max[0];
    let (nth, (min, max)) = painted(&skull.part, part, skin)
        .filter(|(_, (min, max))| min[2] < skull.min[2] - 0.5 && (0..3).all(|i| max[i] - min[i] >= [1.9, 0.9, 0.9][i]) && (min[0] + max[0] - centre).abs() < 1.2)
        .min_by(|a, b| a.1.0[2].total_cmp(&b.1.0[2]))?;
    Some(Cube { nth, min, max, ..skull })
}

/// The box the face is painted on: the highest one large enough for a skull.
fn skull(root: &ModelPart, head: &str, skin: &'static Skin) -> Option<Cube> {
    let main = cube_of(root, head, skin)?;
    let (part, _) = find(root, &main.part)?;
    let of = |b: &Bounds| (b.0[1], -volume(b));
    let top = painted(&main.part, part, skin)
        .filter(|(_, (min, max))| (0..3).all(|i| max[i] - min[i] > 2.99))
        .min_by(|a, b| of(&a.1).0.total_cmp(&of(&b.1).0).then(of(&a.1).1.total_cmp(&of(&b.1).1)));
    let Some((nth, (min, max))) = top else { return Some(main) };
    Some(Cube { nth, min, max, ..main })
}

/// An ear that is a part or a small box of its own beside the skull.
fn ear_box(root: &ModelPart, head: &str, left: bool, skin: &'static Skin) -> Option<Cube> {
    if skin.horned {
        return None;
    }
    let name = if left { "left_ear" } else { "right_ear" };
    if let Some((part, rest)) = find(root, name) {
        return main_cube(name, part, rest, skin);
    }
    let skull = skull(root, head, skin)?;
    let middle = |b: &Bounds| (b.0[0] + b.1[0]) / 2.0;
    let centre = middle(&(skull.min, skull.max));
    [skull.part.as_str(), head].into_iter().find_map(|name| {
        let (part, rest) = find(root, name)?;
        let beside = |b: &Bounds| if left { middle(b) - centre } else { centre - middle(b) };
        let (nth, (min, max)) = painted(name, part, skin).filter(|b| beside(&b.1) >= 1.0).max_by(|a, b| volume(&a.1).total_cmp(&volume(&b.1)))?;
        Some(Cube { part: name.to_owned(), nth, skin, min, max, rest, planes: Vec::new() })
    })
}

/// Half of the robe over the legs, from the waist down.
fn robe(root: &ModelPart, left: bool, skin: &'static Skin) -> Option<Cube> {
    let robe = skin.robe.as_ref()?;
    let (part, rest) = find(root, robe.part)?;
    let (mut min, mut max) = boxes(part).nth(usize::from(robe.nth))?;
    let middle = (min[0] + max[0]) / 2.0;
    if left { min[0] = middle } else { max[0] = middle }
    min[1] = robe.top;
    Some(Cube { part: robe.part.to_owned(), nth: mob_face::ROBE[usize::from(left)], skin, min, max, rest, planes: Vec::new() })
}

/// The box of a [`model_parts`] name; `arms:left` and `arms:right` are one side of the crossed arms, `head:muzzle` the snout.
fn cube_of(root: &ModelPart, name: &str, skin: &'static Skin) -> Option<Cube> {
    let Some((group, side)) = name.split_once(':') else {
        let (part, rest) = find(root, name)?;
        return main_cube(name, part, rest, skin);
    };
    if group == "robe" {
        return robe(root, side == "left", skin);
    }
    match side {
        "muzzle" => return muzzle(root, group, skin),
        "face" | "side" => return skull(root, group, skin),
        "left_ear" | "right_ear" => return ear_box(root, group, side == "left_ear", skin),
        _ => {}
    }
    let (mut group, (mut part, mut rest)) = (group, find(root, group)?);
    if part.polygons.is_empty() {
        // The young ones hold both arms in one part below.
        let (child, below) = part.children().find(|(_, p)| boxes(p).count() > 1)?;
        rest.insert(0, rotation(below));
        (group, part) = (child, below);
    }
    // The crossed left sleeve of an illager is a part of its own.
    if let Some(sleeve) = part.get_child("left_shoulder").filter(|_| side == "left") {
        rest.insert(0, rotation(sleeve));
        return main_cube("left_shoulder", sleeve, rest, skin);
    }
    let across = |b: &(u8, Bounds)| b.1.0[0] + b.1.1[0];
    let by_side = |a: &(u8, Bounds), b: &(u8, Bounds)| across(a).total_cmp(&across(b));
    let own = painted(group, part, skin);
    let (nth, (min, max)) = if side == "left" { own.max_by(by_side) } else { own.min_by(by_side) }?;
    Some(Cube { part: group.to_owned(), nth, skin, min, max, rest, planes: Vec::new() })
}

fn geometry(root: &ModelPart, shape: Shape, skin: &'static Skin) -> Geometry {
    let mut parts = HashMap::new();
    for &name in PARTS.iter().flat_map(|p| model_parts(shape, p.0)) {
        if !parts.contains_key(name) {
            if let Some(cube) = cube_of(root, name, skin) {
                parts.insert(name, cube);
            }
        }
    }
    // A young armadillo's front legs are named the wrong way round.
    for (left, right) in [("left_front_leg", "right_front_leg"), ("left_hind_leg", "right_hind_leg"), ("left_leg", "right_leg")] {
        let crossed = matches!((root.get_child(left), root.get_child(right)), (Some(l), Some(r)) if l.x < r.x);
        if crossed {
            let (l, r) = (parts.remove(left), parts.remove(right));
            parts.extend(r.map(|cube| (left, cube)));
            parts.extend(l.map(|cube| (right, cube)));
        }
    }
    dress_all(&mut parts);
    Geometry { parts, ..Geometry::default() }
}

/// Lays out the cloth and the skin of trunks, heads, arms and legs; an ear lies on those of its head.
fn dress_all(parts: &mut HashMap<&'static str, Cube>) {
    let head = parts.get("head").map(|cube| cube.part.clone());
    for (name, cube) in parts {
        if !name.contains(':') || name.starts_with("arms:") {
            cube.dress(true);
        } else if *name == "head:side" && head.as_ref() == Some(&cube.part) {
            cube.dress(false);
        }
    }
}

/// Every kind's boxes by (kind, baby, bare); only a sheep and a cat have a bare set.
fn bake_all(bake: impl Fn(&str) -> Option<ModelPart>) -> HashMap<(&'static str, bool, bool), Geometry> {
    let mut all = HashMap::new();
    for &(kind, shape) in KINDS {
        for baby in [false, true] {
            let name = if baby { format!("{kind}_baby") } else { kind.to_owned() };
            let set = |set: &str, skin: &str| Some(geometry(&bake(&format!("{name}#{set}"))?, shape, mob_face::of(&format!("{name}#{skin}"))));
            let Some(mut found) = set("main", "main") else { continue };
            if kind == CAT {
                all.extend(set("main", "persian").map(|flat| ((kind, baby, true), flat)));
            }
            if kind == SHEEP {
                all.insert((kind, baby, true), found.clone());
                if let Some(wool) = set("wool", "wool") {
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

/// Which way a leg or arm runs to its foot or hand.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Limb {
    axis: usize,
    sign: f32,
    /// It lies on the ground at rest, as a turtle's flippers and a rabbit's haunches do.
    lying: bool,
}

/// The limb a body plan part is on; an insect's legs are marked all over.
fn limb_of(part: &str, cube: &Cube) -> Option<Limb> {
    if !["leg", "foot", "toe", "arm", "hand", "finger"].iter().any(|p| part.ends_with(p)) {
        return None;
    }
    let size = cube.size();
    let (up, sign) = downward(cube, &[0, 1, 2]);
    let long = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b])).unwrap_or(up);
    if size[up] * 1.6 >= size[long] {
        return Some(Limb { axis: up, sign, lying: false });
    }
    let slope = to_model(axis(long, 1.0), &cube.rest)[1];
    let out = if slope.abs() > 0.3 { slope } else { cube.min[long] + cube.max[long] };
    Some(Limb { axis: long, sign: if out < 0.0 { -1.0 } else { 1.0 }, lying: true })
}

/// The painted texels of one face of a box.
#[derive(Clone, Copy, Debug)]
struct Paint {
    grid: Grid,
    /// `None` when it is painted all over.
    face: Option<&'static Face>,
}

impl Paint {
    /// A face of the box `nth` of a cube's part.
    fn of(cube: &Cube, nth: u8, grid: Grid) -> Paint {
        Paint { grid, face: cube.skin.face(&cube.part, nth, grid.axis, grid.sign) }
    }

    /// Whether the texel `[column, row]` of `of` is painted, counted as the grid runs.
    fn at(&self, face: &Face, of: [usize; 2], texel: [usize; 2]) -> bool {
        let (right, down) = (self.grid.right, self.grid.down);
        let low = |i: usize, sign: f32| if sign > 0.0 { texel[i] } else { of[i] - 1 - texel[i] };
        let (x, y) = (low(0, right.1), low(1, down.1));
        let (x, y) = if right.0 < down.0 { (x, y) } else { (y, x) };
        (face.rows[y] >> x) & 1 == 1
    }

    /// The painted parts of a rectangle: x, y, width and height; equal runs of rows below each other are one.
    fn within(&self, [x, y, w, h]: [f32; 4]) -> Vec<[f32; 4]> {
        let Some(face) = self.face else { return vec![[x, y, w, h]] };
        let of = [usize::from(face.across), face.rows.len()];
        let of = if self.grid.right.0 < self.grid.down.0 { of } else { [of[1], of[0]] };
        let texel: [f32; 2] = std::array::from_fn(|i| self.grid.size[i] / of[i] as f32);
        let mut found: Vec<[f32; 4]> = Vec::new();
        for row in 0..of[1] {
            let (top, bottom) = ((row as f32 * texel[1]).max(y), ((row + 1) as f32 * texel[1]).min(y + h));
            let mut column = 0;
            while bottom - top > 1e-3 && column < of[0] {
                let first = column;
                while column < of[0] && self.at(face, of, [column, row]) {
                    column += 1;
                }
                let (left, right) = ((first as f32 * texel[0]).max(x), (column as f32 * texel[0]).min(x + w));
                if right - left > 1e-3 {
                    match found.iter_mut().find(|r| r[0] == left && r[2] == right - left && (r[1] + r[3] - top).abs() < 1e-4) {
                        Some(above) => above[3] = bottom - above[1],
                        None => found.push([left, top, right - left, bottom - top]),
                    }
                }
                column += 1;
            }
        }
        found
    }

    /// How many texels of a rectangle are painted.
    fn share(&self, rect: [f32; 4]) -> f32 {
        self.within(rect).iter().map(|r| r[2] * r[3]).sum()
    }
}

/// What a player sees of the painted texels of a face.
struct Seen {
    paint: Paint,
    /// `None` when all of them are seen.
    open: Option<&'static Open>,
}

impl Seen {
    fn of(cube: &Cube, nth: u8, grid: Grid) -> Seen {
        Seen { paint: Paint::of(cube, nth, grid), open: cube.skin.open(&cube.part, nth, (grid.axis, grid.sign), grid.down) }
    }

    /// How many texels of a rectangle are seen, and a little for the other painted ones.
    fn fit(&self, [x, y, w, h]: [f32; 4]) -> f32 {
        let paint = self.paint.share([x, y, w, h]);
        let Some(open) = self.open else { return paint * 1.01 };
        let within = |at: usize, from: f32, long: f32| ((from + long).min(at as f32 + 1.0) - from.max(at as f32)).max(0.0);
        let row = |bits: u64| (0..64).filter(|column| (bits >> column) & 1 == 1).map(|column| within(column, x, w)).sum::<f32>();
        open.rows.iter().enumerate().map(|(at, bits)| within(at, y, h) * row(*bits)).sum::<f32>() + paint * 0.01
    }
}

/// The texels a wound takes: its canvas starts at `at` on the face, within the texels `area` of its body part.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    /// The box of the part it lies on.
    nth: u8,
    grid: Grid,
    at: [f32; 2],
    size: Size,
    area: [f32; 4],
    /// The sprite is turned over: the first column of a tiny wound has no hole, the second has one.
    mirror: bool,
    /// Nothing of the mark leaves `area`.
    only: bool,
}

impl Placement {
    /// The middle of the canvas.
    fn middle(&self, lift: f32) -> [f32; 3] {
        let [w, h] = self.size.canvas();
        self.grid.point([self.at[0] + w / 2.0, self.at[1] + h / 2.0], lift)
    }

    /// The rectangle a mark is cut to: the whole face, of a leg its own rows, of a zone or a flat nose just that.
    fn reach(&self, limb: bool) -> [f32; 4] {
        let [w, h] = self.grid.size;
        if self.only {
            return self.area;
        }
        if limb { [0.0, self.area[1], w, self.area[3]] } else { [0.0, 0.0, w, h] }
    }

    /// The canvas as far as it lies in the reach.
    fn canvas(&self, limb: bool) -> [f32; 4] {
        let ([x, y], [w, h], [left, top, wide, high]) = (self.at, self.size.canvas(), self.reach(limb));
        let (from, to) = ([x.max(left), y.max(top)], [(x + w).min(left + wide), (y + h).min(top + high)]);
        [from[0], from[1], to[0] - from[0], to[1] - from[1]]
    }

    /// The rectangles a run of blood is cut to: its wound to the body part's own rows, its trail to the face or the zone.
    fn run(&self, limb: bool) -> [[f32; 4]; 2] {
        let ([left, top, w, high], core) = (self.reach(limb), self.at[1] + self.size.canvas()[1]);
        let end = if self.only { top + high } else { self.grid.size[1] };
        [[left, top, w, high.min(core - top)], [left, core, w, end - core]]
    }
}

/// The rows of a face of `height` texels that belong to the body part: a leg ends where its foot begins, and starts below
/// the `hidden` ones.
fn rows(spot: Spot, limb: bool, woolly: bool, height: f32, hidden: f32) -> [f32; 2] {
    // The last quarter, two rows of it at least; on a leg of three rows or two the last one.
    let foot = (height - (height * 0.25).round().max(if height < 4.0 { 1.0 } else { 2.0 })).floor().max(0.0);
    // Of what shows of a leg two rows are its own, or all but the last.
    let foot = if limb && height >= 2.0 { foot.max((hidden + 2.0).min(height.floor() - 1.0)) } else { foot };
    match spot {
        Spot::Foot => [foot, height],
        Spot::Tip => [(height - 2.0).floor().max(foot), height],
        Spot::Any if limb && height >= 2.0 => {
            let wool = if woolly { (height * 0.55).ceil().min(foot - 2.0) } else { 0.0 };
            [wool.max(hidden.min(foot - 1.0)), foot]
        }
        _ => [0.0, height],
    }
}

/// The texels of an eye, an ear or a flat nose on a side of a box, and the number of that box.
fn feature(cube: &Cube, spot: Spot) -> Option<(u8, Grid, [f32; 4])> {
    let side = |cube: &Cube, on: On, left: bool| match on {
        On::Front => Grid::new(cube.min, cube.max, 2, -1.0, (1, 1.0)),
        On::Side => Grid::new(cube.min, cube.max, 0, if left { 1.0 } else { -1.0 }, (1, 1.0)),
        On::Top => Grid::new(cube.min, cube.max, 1, -1.0, (2, -1.0)),
    };
    match spot {
        Spot::Texels(nth, on, at, left) => {
            // Both views of an eye are of the head box itself.
            let holder = cube.boxes().iter().find(|b| b.nth == nth).unwrap_or(cube);
            Some((nth, side(holder, on, left), at.map(f32::from)))
        }
        Spot::Flat(at) => Some((cube.nth, side(cube, On::Front, false), at.map(f32::from))),
        Spot::EarBox(left) => {
            // The side of the ear that shows most.
            let area = |g: &Grid| if g.size[0] < 0.99 || g.size[1] < 0.99 { 0.0 } else { Paint::of(cube, cube.nth, *g).share([0.0, 0.0, g.size[0], g.size[1]]) };
            let grid = [On::Top, On::Side, On::Front].map(|on| side(cube, on, left)).into_iter().max_by(|a, b| area(a).total_cmp(&area(b)))?;
            Some((cube.nth, grid, [0.0, 0.0, grid.size[0], grid.size[1]]))
        }
        _ => None,
    }
}

/// The axis of the box that stands most upright at rest, and its sign that points down.
fn downward(cube: &Cube, among: &[usize]) -> (usize, f32) {
    let along: Vec<(usize, [f32; 3])> = among.iter().map(|&k| (k, to_model(axis(k, 1.0), &cube.rest))).collect();
    // On a level face the rows run back along the animal instead; a turn by thirty degrees rounds to either side of a half.
    let way = if along.iter().any(|(_, v)| v[1].abs() > 0.49) { 1 } else { 2 };
    // Of two as steep the last one, such as on a spider's leg turned by twice 45 degrees.
    let (k, v) = along.into_iter().reduce(|a, b| if b.1[way].abs() > a.1[way].abs() - 1e-3 { b } else { a }).unwrap_or((1, [0.0, 1.0, 0.0]));
    (k, if v[way] < 0.0 { -1.0 } else { 1.0 })
}

/// The faces at least a texel wide, each with its normal at rest; a grid's rows run down, or along the limb.
fn faces(cube: &Cube, limb: Option<Limb>) -> Vec<([f32; 3], Grid)> {
    let mut all = Vec::with_capacity(6);
    for k in 0..3 {
        let along = limb.filter(|l| l.axis != k).map(|l| (l.axis, l.sign));
        let down = along.unwrap_or_else(|| downward(cube, &[(k + 1) % 3, (k + 2) % 3]));
        for sign in [-1.0, 1.0] {
            let grid = Grid::new(cube.min, cube.max, k, sign, down);
            if grid.size[0] >= 0.99 && grid.size[1] >= 0.99 {
                all.push((to_model(axis(k, sign), &cube.rest), grid));
            }
        }
    }
    all
}

/// Model space has y down: the sides of an upright limb, the back of a lying one, or every face but the belly.
fn shows(normal: [f32; 3], grid: &Grid, limb: Option<Limb>) -> bool {
    match limb {
        Some(l) if l.lying => grid.axis != l.axis && normal[1] < -0.49,
        Some(_) => normal[1].abs() < 0.7,
        None => normal[1] < 0.7,
    }
}

/// How many rows of a limb its body hides all round: more than half of the next one is seen on some side.
fn hidden_rows(cube: &Cube, limb: Option<Limb>) -> f32 {
    if limb.is_none() {
        return 0.0;
    }
    let mut sides = Vec::new();
    for holder in cube.boxes() {
        let shown = faces(holder, limb).into_iter().filter(|(normal, grid)| shows(*normal, grid, limb));
        sides.extend(shown.map(|(_, grid)| (grid.size, Seen::of(cube, holder.nth, grid))));
    }
    let height = sides.iter().map(|(size, _)| size[1].floor() as usize).min().unwrap_or(0);
    let seen = |row: &usize| sides.iter().any(|([w, _], face)| face.fit([0.0, *row as f32, *w, 1.0]) > 0.5 * w);
    (0..height).find(seen).unwrap_or(0) as f32
}

/// The share of the canvas of a mark a player sees, and whether that is enough.
fn enough(cube: &Cube, limb: bool, at: &Placement) -> (f32, bool) {
    let canvas = at.canvas(limb);
    let part = Seen::of(cube, at.nth, at.grid).fit(canvas) / (canvas[2] * canvas[3]);
    (part, part > if at.size == Size::Tiny { ENOUGH } else { LARGER })
}

/// The first of `total` places in the order of the seed that is seen well enough, else the one seen most.
fn settle(cube: &Cube, limb: bool, total: usize, seed: u8, code: usize, place: impl Fn(usize) -> Placement) -> Placement {
    let (first, step) = (pick(total, seed, code as u8), stride(total));
    // Sixteen seeds at a time, so no two of them meet while there are other places.
    let lap = total >> total.trailing_zeros().min(4);
    let mut best = (0.0, place(first));
    for n in 0..total {
        let at = place((first + (16 * n + n / lap) * step) % total);
        let (part, good) = enough(cube, limb, &at);
        if good {
            return at;
        }
        if part > best.0 + 1e-3 {
            best = (part, at);
        }
    }
    best.1
}

/// The place nearest to `aim` where a player sees at least half of a small mark.
fn nearest(face: &Seen, room: [f32; 2], aim: [f32; 2]) -> [f32; 2] {
    let [across, down] = room.map(|span| span as usize + 1);
    let [w, h] = Size::Tiny.canvas();
    let far = |at: &[f32; 2]| (at[0] - aim[0]).abs() + (at[1] - aim[1]).abs();
    let places = (0..across * down).map(|index| [(index % across) as f32, (index / across) as f32]);
    places.filter(|at| face.fit([at[0], at[1], w, h]) > 0.5 * w * h - 0.01).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(aim)
}

/// The places of a mark of one size in the rectangle `area` of a face, row by row.
struct Room {
    nth: u8,
    grid: Grid,
    size: Size,
    area: [f32; 4],
    from: [f32; 2],
    across: usize,
    total: usize,
    only: bool,
}

impl Room {
    /// A mark in the `middle` has one place, and one that is `only` here does not leave the area.
    fn new(nth: u8, grid: Grid, size: Size, area: [f32; 4], middle: bool, only: bool) -> Room {
        let (canvas, [left, top, wide, high]) = (size.canvas(), area);
        let (w, h) = ((wide - canvas[0]).max(0.0), (top + high - canvas[1]).max(top));
        let places = |span: f32| if middle { 1 } else { (span + 1.001).floor() as usize };
        let from = [left + if middle { (w / 2.0).floor() } else { 0.0 }, top.floor()];
        Room { nth, grid, size, area, from, across: places(w), total: places(w) * places(h - from[1]), only }
    }

    fn at(&self, index: usize) -> Placement {
        let at = [self.from[0] + (index % self.across) as f32, self.from[1] + (index / self.across) as f32];
        Placement { nth: self.nth, grid: self.grid, at, size: self.size, area: self.area, mirror: false, only: self.only }
    }
}

/// The places on one face, for the largest mark up to `largest` that a player sees whole somewhere on it.
fn room(cube: &Cube, (nth, grid): (u8, Grid), largest: Size, area: [f32; 4], limb: bool, middle: bool, only: bool) -> Room {
    let face = [area[2], area[3]];
    let smaller = if largest == Size::Large { Size::Small } else { largest };
    let found = [largest, smaller].map(|size| Room::new(nth, grid, size.fitting(face), area, middle, only));
    found.into_iter().find(|room| (0..room.total).any(|index| enough(cube, limb, &room.at(index)).1)).unwrap_or_else(|| Room::new(nth, grid, Size::Tiny, area, middle, only))
}

/// Where on the box a mark sits: stable for its seed whatever the pose, on a face that shows at rest.
fn place(cube: &Cube, code: usize, spot: Spot, limb: Option<Limb>, woolly: bool, seed: u8) -> Option<Placement> {
    if let Some((nth, grid, area)) = feature(cube, spot) {
        let canvas = Size::Tiny.canvas();
        let places: [usize; 2] = std::array::from_fn(|i| (area[i + 2] - canvas[i] + 1.001).floor().max(1.0) as usize);
        // A narrow one on the left is the mirror image of the one on the right.
        let left = matches!(spot, Spot::Texels(_, _, _, true)) && area[2] < canvas[0];
        let from = [if left { area[0] + area[2] - canvas[0] } else { area[0] }, area[1]];
        return Some(settle(cube, false, places[0] * places[1], seed, code, |index| {
            let step = [index % places[0], index / places[0]];
            let at: [f32; 2] = std::array::from_fn(|i| (from[i] + step[i] as f32).min((grid.size[i] - canvas[i]).floor()).max(0.0));
            Placement { nth, grid, at, size: Size::Tiny, area, mirror: area[2] < canvas[0] && at[0] < area[0], only: matches!(spot, Spot::Flat(_)) }
        }));
    }
    if let Spot::Front(across, down) = spot {
        // The animal looks along -z.
        let (_, grid) = faces(cube, limb).into_iter().min_by(|a, b| a.0[2].total_cmp(&b.0[2]))?;
        let [w, h] = Size::Tiny.canvas();
        let room = [(grid.size[0] - w).max(0.0), (grid.size[1] - h).max(0.0)];
        let aim = [(across * room[0] + 1e-3).floor(), (down * room[1] + 1e-3).floor()];
        let [x, y] = nearest(&Seen::of(cube, cube.nth, grid), room, aim);
        // The middle of an odd face, a cat's nose, lies under the second column.
        let mirror = across == 0.5 && x == aim[0] && room[0] % 2.0 > 0.9;
        let area = [x, y, w.min(grid.size[0] - x), h.min(grid.size[1] - y)];
        return Some(Placement { nth: cube.nth, grid, at: [x, y], size: Size::Tiny, area, mirror, only: false });
    }
    let largest = match (spot, PARTS[code].0) {
        (Spot::Any, "torso" | "thorax") => Size::Large,
        (Spot::Any, _) => Size::Small,
        _ => Size::Tiny,
    };
    let (hidden, zoned) = (hidden_rows(cube, limb), cube.zoned(PARTS[code].0));
    let mut rooms = Vec::new();
    for holder in cube.boxes() {
        for (_, grid) in faces(holder, limb).into_iter().filter(|(normal, grid)| shows(*normal, grid, limb)) {
            let [top, bottom] = rows(spot, limb.is_some(), woolly, grid.size[1], hidden);
            let area = if zoned { cube.zone(PARTS[code].0, holder.nth, &grid) } else { Some([0.0, top, grid.size[0], bottom - top]) };
            rooms.extend(area.map(|area| room(cube, (holder.nth, grid), largest, area, limb.is_some(), spot == Spot::Tip, zoned)));
        }
    }
    let total: usize = rooms.iter().map(|r| r.total).sum();
    if total == 0 {
        return None;
    }
    Some(settle(cube, limb.is_some(), total, seed, code, |mut index| {
        let mut room = 0;
        while index >= rooms[room].total {
            index -= rooms[room].total;
            room += 1;
        }
        rooms[room].at(index)
    }))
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

/// How far out the second model layer of the drowned and some skeletons sits, their face with it.
const OUTER: f32 = 0.3;

/// How far out a mark must lie on the kinds that wear a second model layer all over.
fn skin_over(kind: &str) -> f32 {
    if matches!(crate::core::short(kind), "drowned" | "stray" | "bogged") { OUTER } else { 0.0 }
}

/// How far out the clothes a kind draws over a part sit; those of its own model are [`Cube::planes`] of the part.
fn clothing_over(kind: &str, part: &str) -> Option<f32> {
    let torso = matches!(part, "torso" | "thorax");
    let arm = matches!(part, "left_arm" | "right_arm");
    let leg = matches!(part, "left_leg" | "right_leg" | "left_foot" | "right_foot");
    let (covered, lift) = match crate::core::short(kind) {
        "villager" | "wandering_trader" | "witch" | "pillager" | "vindicator" | "evoker" | "illusioner" | "zombie_villager" | "parched" => (torso || arm || leg, 0.0),
        "zombie" | "husk" | "giant" | "piglin" | "piglin_brute" | "zombified_piglin" => (torso || leg, 0.0),
        // These wear a second model layer over the body.
        "drowned" => (torso || leg, OUTER),
        "stray" | "bogged" => (torso || arm || leg, OUTER),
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
    limb: Option<Limb>,
    at: Placement,
    /// How far out what covers the part sits; `None` on bare skin.
    over: Option<f32>,
    /// How far out the skin itself is drawn.
    skin: f32,
}

impl Site<'_> {
    /// Lays the painted part of a strip on a face of the box `nth`.
    fn strip(&self, nth: u8, grid: &Grid, strip: Strip, lift: f32, out: &mut Vec<ModelPolygon>) {
        for rect in Paint::of(self.cube, nth, *grid).within([strip.x, strip.y, strip.w, strip.h]) {
            grid.strip_in(strip, lift, rect, out);
        }
    }

    /// The painted part of a sprite in the rectangle `reach`.
    fn decal(&self, at: [f32; 2], size: [f32; 2], reach: [f32; 4], lift: f32) -> Vec<ModelPolygon> {
        let grid = &self.at.grid;
        let quads: Vec<ModelPolygon> = Paint::of(self.cube, self.at.nth, *grid).within(reach).into_iter().filter_map(|rect| grid.decal_in(at, size, lift, rect)).collect();
        if self.at.mirror { mirrored(quads) } else { quads }
    }

    /// How far out a mark lies; its `order` keeps the marks of a mob from sharing a plane.
    fn lift(&self, order: usize) -> f32 {
        self.over.unwrap_or(self.skin) + OFFSET + STEP * order as f32
    }

    /// Where a bleeding `mark` drips from: under the lowest texel of its run that shows.
    fn drip(&self, mark: Mark, order: usize) -> Option<[f32; 3]> {
        let at = &self.at;
        let run = sprites(mark, true, at.size, self.over.is_some()).into_iter().find(|l| l.shape == wound_layers::Shape::Run)?;
        let (face, cuts) = (Seen::of(self.cube, at.nth, at.grid), at.run(self.limb.is_some()));
        let cut = |[x, y]: [f32; 2]| cuts.iter().any(|&[a, b, w, h]| x > a - 1e-3 && y > b - 1e-3 && x + 1.0 < a + w + 1e-3 && y + 1.0 < b + h + 1e-3);
        let painted = |[x, y]: [f32; 2]| cut([x, y]) && face.paint.share([x, y, 1.0, 1.0]) > 0.5;
        // What lies under something else does not drip, unless all of it does.
        let seen = |at: [f32; 2]| painted(at) && face.fit([at[0], at[1], 1.0, 1.0]) > 0.5;
        let under = |shows: &dyn Fn([f32; 2]) -> bool| wound_layers::drip(&run.sprite, at.at, at.grid.size, at.mirror, shows);
        Some(at.grid.point(under(&seen).or_else(|| under(&painted))?, self.lift(order)))
    }
}

/// A piece of a dressing: the rectangle `rect` of a face of the box `nth`, its tile starting at the column `from`.
#[derive(Clone, Copy, Debug)]
struct Cloth {
    nth: u8,
    grid: Grid,
    rect: [f32; 4],
    from: f32,
    lift: f32,
}

impl Cloth {
    /// What of it lies on the zones of its part.
    fn within(self, zones: &[(u8, [f32; 3], Grid, [f32; 4])]) -> impl Iterator<Item = Cloth> + '_ {
        let [x, y, w, h] = self.rect;
        zones.iter().filter(move |(_, _, side, _)| (side.axis, side.sign) == (self.grid.axis, self.grid.sign)).filter_map(move |(_, _, side, rect)| {
            let [a, b, c, d] = self.grid.across(side, *rect);
            let ([left, top], [right, low]) = ([x.max(a), y.max(b)], [(x + w).min(a + c), (y + h).min(b + d)]);
            (right - left > 1e-3 && low - top > 1e-3).then(|| Cloth { rect: [left, top, right - left, low - top], from: self.from + left - x, ..self })
        })
    }
}

/// The bandage round the box: rows `y` to `y + h` along its `long` axis.
fn ring(cube: &Cube, long: usize, [y, h]: [f32; 2], lift: f32) -> [Cloth; 4] {
    let (a, b) = ((long + 1) % 3, (long + 2) % 3);
    let mut from = 0.0;
    [(a, -1.0), (b, 1.0), (a, 1.0), (b, -1.0)].map(|(k, sign)| {
        let grid = Grid::new(cube.min, cube.max, k, sign, (long, 1.0));
        let cloth = Cloth { nth: cube.nth, grid, rect: [0.0, y, grid.size[0], h], from, lift };
        from += grid.size[0];
        cloth
    })
}

/// Everything on the front of a head: a band round it would cover the eyes.
fn on_head(part: &str) -> bool {
    ["head", "eye", "ear", "nose", "jaw", "beak", "antenna", "sensor"].iter().any(|p| part.ends_with(p))
}

/// A pad over the wound and a texel beside it, on the face it is on.
fn pad(site: &Site<'_>, lift: f32) -> Cloth {
    let at = &site.at;
    let ([x, y], [w, h]) = (at.at, at.size.canvas());
    let [near, top, wide, high] = if site.cube.zoned(PARTS[site.code].0) { at.area } else { [0.0, 0.0, at.grid.size[0], at.grid.size[1]] };
    let (left, right) = ((x - 1.0).max(near), (x + w + 1.0).min(near + wide));
    Cloth { nth: at.nth, grid: at.grid, rect: [left, y, right - left, h.min(top + high - y)], from: 0.0, lift: lift + STEP / 2.0 }
}

/// What a bandage is made of; a pad comes last.
fn dressing(site: &Site<'_>, lift: f32) -> Vec<Cloth> {
    let (cube, part) = (site.cube, PARTS[site.code].0);
    let (extent, zones) = (cube.size(), cube.zones(part));
    if on_head(part) {
        let (up, sign) = downward(cube, &[0, 1, 2]);
        let mut out = Vec::new();
        if extent[up] >= 6.0 {
            let band = ring(cube, up, [if sign > 0.0 { 1.0 } else { extent[up] - 3.0 }, 2.0], lift);
            if cube.zoned(part) { out.extend(band.into_iter().flat_map(|cloth| cloth.within(&zones))) } else { out.extend(band) }
        }
        out.push(pad(site, lift));
        return out;
    }
    if part == "neck" && !zones.is_empty() && !zones.iter().any(|(_, normal, ..)| normal[2] < -0.5) {
        // A collar that leaves the face free.
        let collar = zones.iter().map(|&(nth, _, grid, rect)| Cloth { nth, grid, rect, from: 0.0, lift });
        return collar.chain([pad(site, lift)]).collect();
    }
    let longest = || (0..3).max_by(|&a, &b| extent[a].total_cmp(&extent[b])).unwrap_or(1);
    let long = site.limb.map_or_else(longest, |l| l.axis);
    let height = match (site.spot, site.at.size) {
        (Spot::Any, Size::Large) => 6.0_f32,
        (Spot::Any, _) => 4.0,
        (Spot::Tip, _) => 2.0,
        _ => 3.0,
    };
    // Along the box, what is of this body part alone.
    let own = site.limb.map(|_| (site.at.grid, site.at.area));
    let spans = zones.iter().map(|&(_, _, grid, rect)| (grid, rect)).chain(own).filter(|(grid, _)| grid.axis != long);
    let ends = spans.flat_map(|(grid, [x, y, w, h])| [[x, y], [x + w, y + h]].map(|p| grid.point(p, 0.0)[long] - cube.min[long]));
    let [from, to] = ends.map(|end| [end; 2]).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]).unwrap_or([0.0, extent[long]]);
    let height = height.min(to - from);
    let start = (site.at.middle(0.0)[long] - cube.min[long] - height / 2.0).round();
    let mut out = ring(cube, long, [start.min(to - height).max(from), height], lift).to_vec();
    // The ring passes by the end of a long box.
    if site.at.grid.axis == long {
        out.push(pad(site, lift));
    }
    out
}

fn bandage(site: &Site<'_>, lift: f32, out: &mut Vec<ModelPolygon>) {
    for Cloth { nth, grid, rect: [x, y, w, h], from, lift } in dressing(site, lift) {
        site.strip(nth, &grid, Strip { x, w, y, h, ends: [0.0, 1.0], edge: [0.0, 1.0], from }, lift, out);
    }
}

/// What seeps through a bandage: a sprite of `size` texels on the cloth over the wound, as far out as that is.
fn stain(site: &Site<'_>, size: [f32; 2], lift: f32) -> Vec<ModelPolygon> {
    let (grid, at) = (&site.at.grid, site.at.at);
    let mut over: Vec<(f32, Cloth)> = dressing(site, lift).into_iter().filter(|c| (c.grid.axis, c.grid.sign) == (grid.axis, grid.sign)).map(|c| (c.grid.above(grid), c)).collect();
    let outmost = over.iter().map(|(above, _)| *above).fold(f32::MIN, f32::max);
    // A pad covers all of its wound, and a band only what lies on it.
    if let Some(&(above, last)) = over.last().filter(|(above, last)| last.lift > lift && *above > outmost - 1e-3) {
        over = vec![(above, last)];
    }
    let mut quads = Vec::new();
    for (above, cloth) in over {
        let painted = Paint::of(site.cube, cloth.nth, cloth.grid).within(cloth.rect);
        quads.extend(painted.into_iter().filter_map(|rect| grid.decal_in(at, size, lift + STEP * 0.75 + above, grid.across(&cloth.grid, rect))));
    }
    if site.at.mirror { mirrored(quads) } else { quads }
}

/// The quads of a sprite that is turned over.
fn mirrored(mut quads: Vec<ModelPolygon>) -> Vec<ModelPolygon> {
    for v in quads.iter_mut().flat_map(|q| &mut q.vertices) {
        v.u = 1.0 - v.u;
    }
    quads
}

/// Frostbite over the whole of its part: a leg below the knee, a hoof, a muzzle, the back.
fn frost(site: &Site<'_>, lift: f32, out: &mut Vec<ModelPolygon>) {
    const EDGE: [f32; 2] = [2.0, 2.0];
    let mut lay = |nth: u8, grid: &Grid, [x, y, w, h]: [f32; 4], ends: [f32; 2]| {
        site.strip(nth, grid, Strip { x, w, y, h, ends, edge: EDGE, from: f32::from(site.code as u8 & 15) }, lift, out);
    };
    if matches!(site.spot, Spot::Front(..) | Spot::Texels(..) | Spot::EarBox(_) | Spot::Flat(_)) {
        lay(site.at.nth, &site.at.grid, site.at.area, [0.0; 2]);
        return;
    }
    let part = PARTS[site.code].0;
    let (head, zoned) = (on_head(part), site.cube.zoned(part));
    let [_, first, _, own] = site.at.area;
    let sides = site.cube.boxes().iter().flat_map(|holder| faces(holder, site.limb).into_iter().map(move |(normal, grid)| (holder.nth, normal, grid)));
    for (nth, normal, grid) in sides {
        let zone = if zoned { site.cube.zone(part, nth, &grid) } else { Some([0.0, 0.0, grid.size[0], grid.size[1]]) };
        let Some([left, above, w, h]) = zone else { continue };
        let (under, top) = (normal[1] > 0.7, normal[1] < -0.7);
        let (from, to, ends) = match (site.limb, site.spot) {
            // The sole; the upper end of a limb is inside the body.
            (Some(l), _) if grid.axis == l.axis => {
                if site.spot == Spot::Any || grid.sign != l.sign {
                    continue;
                }
                (0.0, h, [0.0; 2])
            }
            (Some(_), Spot::Tip) => (h - 1.0, h, [0.0; 2]),
            (Some(_), Spot::Foot) => (first, h, [1.0, 0.0]),
            // From the knee down, or all there is of a short one.
            (Some(_), _) => (if own > 2.0 { (h * 0.25).round().max(first) } else { first }, first + own, [1.0; 2]),
            _ if zoned && part == "neck" => (0.0, h, [0.0; 2]),
            _ if head && !under && !top => ((h * 0.6).round(), h, [1.0, 0.0]),
            _ if !head && top => (0.0, h, [0.0; 2]),
            _ if !head && !under => (0.0, (h * 0.5).round(), [0.0, 2.0]),
            _ => continue,
        };
        let rows = to - from;
        if rows >= 1.0 {
            lay(nth, &grid, [left, above + from, w, rows], if ends[0] + ends[1] <= rows { ends } else { [0.0; 2] });
        }
    }
}

/// The sprites of a mark laid on its box.
fn laid(site: &Site<'_>, mark: Mark, gore: bool, order: usize) -> Vec<(String, Vec<ModelPolygon>)> {
    use wound_layers::Shape::*;
    let base = site.lift(order);
    let [x, y] = site.at.at;
    let own = site.at.reach(site.limb.is_some());
    let face = site.at.reach(false);
    sprites(mark, gore, site.at.size, site.over.is_some())
        .into_iter()
        .map(|layer| {
            let (from, size) = layer.shape.frame(site.at.size);
            let mut quads = Vec::new();
            match layer.shape {
                Wrap => bandage(site, base + BANDAGE, &mut quads),
                Frost => frost(site, base, &mut quads),
                Stain => quads.extend(stain(site, size, base + BANDAGE)),
                Decal => quads.extend(site.decal([x, y], size, own, base)),
                Run => quads.extend(site.at.run(site.limb.is_some()).into_iter().flat_map(|cut| site.decal([x, y], size, cut, base))),
                Halo => quads.extend(site.decal([x + from[0], y + from[1]], size, face, base)),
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

/// A mark and the box it is drawn on.
struct Shown<'a> {
    site: Site<'a>,
    poses: Vec<PartPose>,
    /// No armour lies over the wound, so it may drip.
    open: bool,
}

/// The mob whose marks are drawn, and how many blocks sixteen of its texels are.
struct Marked<'a> {
    entity: &'a EntityRenderState,
    living: &'a LivingRenderState,
    seen: &'a MobWound,
    scale: f32,
}

/// Draws the marks of a mob where `find` says each one is.
fn draw_seen<'a>(draw: &mut dyn BlockEntityDrawContext, mob: &Marked<'_>, mut find: impl FnMut(Mark) -> Option<Shown<'a>>) {
    let Marked { entity, living, seen, scale } = *mob;
    let gore = GORE_ON.load(Ordering::Relaxed);
    let tint = if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF };
    // A lying mob is turned by the renderer in a way a drip's world point does not follow.
    let mut drip = gore && !matches!(living.pose, Pose::Sleeping);
    // One bandage a part, however many wounds are under it.
    let mut wrapped: Vec<&str> = Vec::new();
    for (order, mark) in seen.marks.iter().filter_map(|&raw| Mark::decode(raw)).enumerate() {
        let part = PARTS[mark.part].0;
        let Some(Shown { site, poses, open }) = find(mark) else { continue };
        if drip && mark.kind == WireKind::Bleeding && !mark.tended && open {
            if let Some(from) = site.drip(mark, order) {
                drip = false;
                super::wound_render::note_mob_drip(entity.id, world_point(entity.position, living.body_rot, scale, &poses, from), seen.bleed);
            }
        }
        if mark.tended || (mark.kind == WireKind::Bleeding && !gore) {
            if wrapped.contains(&part) {
                continue;
            }
            wrapped.push(part);
        }
        draw_marks(draw, scale, &poses, laid(&site, mark, gore, order), tint);
    }
}

fn wounds_of(id: u32) -> Option<MobWound> {
    SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&id).cloned()))
}

/// Draws a mob's marks on one of the game's own models.
fn draw_on_model(kind: &'static str, shape: Shape, baby: bool, mob: &Marked<'_>, model: &dyn FrameModel, draw: &mut dyn BlockEntityDrawContext) {
    let Ok(mut geometry) = GEOMETRY.lock() else { return };
    let Some(Geometry { parts, woolly, places }) = geometry.as_mut().and_then(|g| g.get_mut(&(kind, baby, mob.seen.bare))) else { return };
    let (parts, woolly, entity) = (&*parts, *woolly, mob.entity);
    let worn = Worn {
        head: entity.head_equipment().is_some(),
        chest: entity.chest_equipment().is_some(),
        legs: entity.legs_equipment().is_some(),
        feet: entity.feet_equipment().is_some(),
        body: mob.seen.barded,
    };
    draw_seen(draw, mob, |mark| {
        let part = PARTS[mark.part].0;
        let (name, cube, poses) = model_parts(shape, part).iter().find_map(|&name| {
            let cube = parts.get(name)?;
            Some((name, cube, chain(model, &cube.part)?))
        })?;
        let over = match cover(kind, part, worn) {
            Cover::Hidden => return None,
            Cover::Bare => None,
            Cover::Over(lift) => Some(lift),
        };
        let (spot, limb) = (spot_of(shape, mark.part, name, cube), limb_of(part, cube));
        // Each place is looked for once.
        let at = (*places.entry((mark.part, name, mark.seed)).or_insert_with(|| place(cube, mark.part, spot, limb, woolly, mark.seed)))?;
        let site = Site { cube, code: mark.part, spot, limb, at, over, skin: skin_over(kind) };
        Some(Shown { site, poses, open: armour_over(part, worn).is_none() })
    });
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
        let Some(seen) = wounds_of(entity.id) else { return Ok(()) };
        draw_on_model(self.kind, self.shape, living.is_baby, &Marked { entity, living, seen: &seen, scale: living.scale }, model, draw);
        Ok(())
    }
}

/// Client: the mark layer on each supported mob. Asked on every resource load, so the baked boxes are dropped.
pub fn register_layers(layers: &mut dyn EntityLayers) {
    if let Ok(mut g) = GEOMETRY.lock() {
        *g = None;
    }
    drawn::register_layers(layers);
    for &(kind, shape) in KINDS {
        if let Err(e) = layers.add(LayerTarget::Entity(kind.to_owned()), Arc::new(MobWoundLayer { kind, shape })) {
            log::warn!("foundry: the {kind} wound layer was refused: {e}");
        }
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    GORE_ON.store(super::gore_client::mode(&*host).is_on(), Ordering::Relaxed);
    drawn::client_tick(host);
}

/// `living_model_posed`: which of the game's models another mod's hurt mob is drawn with.
pub fn posed(event: &LivingModelPosedEvent<'_>) {
    drawn::note_model(event.entity.id, event.layer);
}

pub fn clear() {
    if let Ok(mut g) = SEEN.lock() {
        *g = None;
    }
    drawn::clear();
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
        for body in [body("quadruped"), body("bird"), body("insect"), body("golem"), body("fish"), body("slime"), humanoid] {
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
        let wounds = MobWounds { all: (0..MAX_MOBS as u32 + 5).map(|id| MobWound { id, marks: vec![0; 40], bare: false, barded: false, bleed: 0 }).collect() };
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
        // The marks of these lie on the boxes of the clothes themselves.
        for kind in ["minecraft:villager", "minecraft:zombie_villager", "minecraft:parched"] {
            assert_eq!(["torso", "left_leg"].map(|part| cover(kind, part, bare)), [Cover::Over(0.0); 2]);
        }
        assert_eq!(cover("minecraft:villager", "head", bare), Cover::Bare);
        assert_eq!(cover("minecraft:stray", "left_arm", bare), Cover::Over(0.3));
        assert_eq!(cover("minecraft:skeleton", "torso", bare), Cover::Bare);
        // The sleeves and hands of a drowned are no clothes, but under its second layer too.
        assert_eq!((cover("minecraft:drowned", "left_arm", bare), cover("minecraft:drowned", "right_hand", bare)), (Cover::Bare, Cover::Bare));
        assert_eq!(["minecraft:drowned", "stray", "bogged", "illusioner", "cow"].map(skin_over), [OUTER, OUTER, OUTER, 0.0, 0.0]);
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

    fn site<'a>(cube: &'a Cube, name: &str, seed: u8) -> Site<'a> {
        let code = part_code(name).unwrap();
        let (spot, limb) = (spot_of(Shape::Beast, code, "", cube), limb_of(PARTS[code].0, cube));
        Site { cube, code, spot, limb, at: place(cube, code, spot, limb, false, seed).unwrap(), over: None, skin: 0.0 }
    }

    #[test]
    fn a_bandage_goes_round_the_part_over_the_wound() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        let body = cow_body();
        for (cube, part, long, height) in [(&leg, "rear_left_leg", 1, 4.0), (&leg, "rear_left_foot", 1, 3.0), (&body, "torso", 1, 6.0)] {
            for seed in 0..16 {
                let site = site(cube, part, seed);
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
                if site.limb.is_some() {
                    let own = rows(site.spot, true, false, 12.0, 0.0);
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
                let site = site(&head, part, seed);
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
        let rows = |cube: &Cube, part: &str| {
            let mut quads = Vec::new();
            frost(&site(cube, part, 0), 0.0, &mut quads);
            let (min, max) = span(&quads);
            (min[1], max[1], quads.iter().map(|q| q.normal.map(|n| n as i32)).collect::<HashSet<_>>().len())
        };
        assert_eq!(rows(&leg, "rear_left_leg"), (3.0, 9.0, 4));
        assert_eq!(rows(&leg, "rear_left_foot"), (9.0, 12.0, 5));
        assert_eq!(rows(&leg, "left_finger_1"), (11.0, 12.0, 5));
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        assert_eq!(rows(&head, "head"), (1.0, 4.0, 4));
        assert_eq!(rows(&head, "left_ear"), (-3.0, 0.0, 1));
        assert_eq!(rows(&head, "right_eye"), (-1.0, 0.0, 1));
        // A cow's back is its box's +z face, the belly -z.
        let body = cow_body();
        let mut quads = Vec::new();
        frost(&site(&body, "torso", 0), 0.0, &mut quads);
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
        cube.size()
    }

    /// The boxes of a model painted all over.
    fn plain(root: &ModelPart, shape: Shape) -> HashMap<&'static str, Cube> {
        geometry(root, shape, &mob_face::PERSON).parts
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
        let found = plain(&rabbit, Shape::Beast);
        assert_eq!(size(&found["head"]), [5.0, 5.0, 5.0]);
        assert_eq!(size(&found["left_front_leg"]), [2.0, 4.0, 2.0]);
        assert_eq!(found["left_hind_leg"].part, "left_haunch");
        assert!(!found.contains_key("right_hind_leg"));
        // A zombie's hat is bigger than its head.
        let zombie = baked(|mesh, root| {
            let head = add(mesh, root, "head", [8.0, 8.0, 8.0]);
            add(mesh, head, "hat", [9.0, 9.0, 9.0]);
        });
        assert_eq!(size(&plain(&zombie, Shape::Biped)["head"]), [8.0, 8.0, 8.0]);
        assert!(bake_all(|_| None).is_empty());
    }

    #[test]
    fn nose_and_jaw_wounds_sit_on_the_snout_and_a_goats_on_its_skull() {
        let cow = baked(|mesh, root| {
            let head = CubeListBuilder::create().add_box([-4.0, -4.0, -6.0], [8.0, 8.0, 6.0]).add_box([-3.0, 1.0, -7.0], [6.0, 3.0, 1.0]).add_box([-5.0, -5.0, -5.0], [1.0, 3.0, 1.0]);
            mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
        });
        let found = plain(&cow, Shape::Beast);
        assert_eq!((size(&found["head"]), size(&found["head:muzzle"])), ([8.0, 8.0, 6.0], [6.0, 3.0, 1.0]));
        assert_eq!(found["head:muzzle"].part, "head");
        for name in ["nose", "jaw"] {
            let code = part_code(name).unwrap();
            let snout = &found[model_parts(Shape::Beast, name)[0]];
            let at = place(snout, code, spot_of(Shape::Beast, code, "", snout), None, false, 0).unwrap();
            assert_eq!(at.middle(0.0)[2], -7.0);
        }
        let goat = baked(|mesh, root| {
            let head = mesh.add_or_replace_child(root, "head", CubeListBuilder::create().add_box([-6.0, -11.0, -10.0], [3.0, 2.0, 1.0]), PartPose::ZERO);
            add(mesh, head, "nose", [5.0, 7.0, 10.0]);
        });
        let found = plain(&goat, Shape::Beast);
        assert_eq!((found["head"].part.as_str(), size(&found["head"])), ("nose", [5.0, 7.0, 10.0]));
        assert!(!found.contains_key("head:muzzle") && found.contains_key("nose"));
        // A sheep has no snout of its own.
        let sheep = baked(|mesh, root| {
            add(mesh, root, "head", [6.0, 6.0, 8.0]);
        });
        assert!(!plain(&sheep, Shape::Beast).contains_key("head:muzzle"));
    }

    #[test]
    fn folk_get_each_side_of_the_crossed_arms() {
        let villager = baked(|mesh, root| {
            let arms = CubeListBuilder::create().add_box([-8.0, -2.0, -2.0], [4.0, 8.0, 4.0]).add_box([4.0, -2.0, -2.0], [4.0, 8.0, 4.0]).add_box([-4.0, 2.0, -2.0], [8.0, 4.0, 4.0]);
            mesh.add_or_replace_child(root, "arms", arms, PartPose::ZERO);
        });
        let found = plain(&villager, Shape::Folk);
        assert_eq!((found["arms:left"].min[0], found["arms:right"].min[0]), (4.0, -8.0));
        assert_eq!(found["arms:left"].part, "arms");
        assert_eq!(model_parts(Shape::Folk, "left_hand"), ["left_arm", "arms:left"]);
        // The left sleeve of an illager is a part below the right one and the hands, turned with them.
        let mut pose = PartPose::ZERO;
        pose.x_rot = -0.75;
        let illager = baked(|mesh, root| {
            let arms = CubeListBuilder::create().add_box([-8.0, -2.0, -2.0], [4.0, 8.0, 4.0]).add_box([-4.0, 2.0, -2.0], [8.0, 4.0, 4.0]);
            let arms = mesh.add_or_replace_child(root, "arms", arms, pose);
            mesh.add_or_replace_child(arms, "left_shoulder", CubeListBuilder::create().add_box([4.0, -2.0, -2.0], [4.0, 8.0, 4.0]), PartPose::ZERO);
        });
        let found = plain(&illager, Shape::Folk);
        let (left, right) = (&found["arms:left"], &found["arms:right"]);
        assert_eq!((left.part.as_str(), left.min, left.max), ("left_shoulder", [4.0, -2.0, -2.0], [8.0, 6.0, 2.0]));
        assert_eq!((right.part.as_str(), right.min, right.max), ("arms", [-8.0, -2.0, -2.0], [-4.0, 6.0, 2.0]));
        assert_eq!(left.rest, [[0.0; 3], [-0.75, 0.0, 0.0], [0.0; 3]]);
        for seed in 0..16 {
            let [a, b] = [("left_arm", left), ("right_arm", right)].map(|(part, cube)| {
                let code = part_code(part).unwrap();
                place(cube, code, Spot::Any, limb_of(part, cube), false, seed).unwrap().middle(0.0)[0]
            });
            assert!(a >= 4.0 && b <= -4.0, "{seed}: {a} {b}");
        }
        for kind in ["evoker", "vindicator", "illusioner"] {
            assert_eq!(samples()[kind].cube("arms:left").unwrap().part, "left_shoulder", "{kind}");
        }
        assert_eq!(samples()["villager"].cube("arms:left").unwrap().part, "arms");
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
        Cube { part: "c".into(), nth: 0, skin: mob_face::of("cow#main"), min, max, rest: vec![rest], planes: Vec::new() }
    }

    /// Turned a quarter about x: its -z face is the belly, its +z face the back.
    fn cow_body() -> Cube {
        cube([-6.0, -10.0, -7.0], [6.0, 8.0, 3.0], [std::f32::consts::FRAC_PI_2, 0.0, 0.0])
    }

    #[test]
    fn marks_sit_on_seen_faces_inside_the_part() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        let down = Some(Limb { axis: 1, sign: 1.0, lying: false });
        assert_eq!(limb_of("rear_left_leg", &leg), down);
        assert_eq!((limb_of("torso", &leg), limb_of("leg_1", &leg)), (None, None));
        let code = |name: &str| part_code(name).unwrap();
        for seed in 0..16 {
            let put = |spot| place(&leg, code("rear_left_leg"), spot, down, false, seed).unwrap();
            let at = put(Spot::Any);
            assert_ne!(at.grid.axis, 1);
            assert_eq!(at.size, Size::Small);
            assert!(at.at.iter().all(|v| v.fract() == 0.0 && *v >= 0.0));
            // The last three rows are the foot's, as with frostbite.
            assert!(at.at[0] + 3.0 <= 4.0 && at.at[1] + 4.0 <= 9.0);
            assert_eq!(at, put(Spot::Any));
            assert!(put(Spot::Foot).at[1] >= 9.0);
            assert_eq!(put(Spot::Tip).at, [1.0, 10.0]);
            let woolly = place(&leg, code("rear_left_leg"), Spot::Any, down, true, seed).unwrap();
            assert!((7.0..=9.0).contains(&woolly.at[1]) && woolly.at[1] + woolly.size.canvas()[1] <= 9.0);
        }
        let body = cow_body();
        let places: Vec<_> = (0..16).map(|seed| place(&body, code("torso"), Spot::Any, None, false, seed).unwrap()).collect();
        assert!(places.iter().enumerate().all(|(i, a)| a.size == Size::Large && !places[..i].contains(a)));
        assert!(places.iter().all(|at| to_model(axis(at.grid.axis, at.grid.sign), &body.rest)[1] < 0.7), "never on the belly");
        assert!(places.iter().map(|at| (at.grid.axis, at.grid.sign < 0.0)).collect::<HashSet<_>>().len() >= 4);
    }

    #[test]
    fn blood_runs_down_whichever_way_the_box_lies() {
        for cube in [cow_body(), cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]), cube([-4.0, -8.0, -4.0], [4.0, 0.0, 4.0], [0.4, 0.0, 0.0])] {
            for (normal, grid) in faces(&cube, None).into_iter().filter(|(n, _)| n[1].abs() < 0.5) {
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
            place(&head, code, spot_of(Shape::Beast, code, "", &head), None, false, 1).unwrap()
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
                let at = site(&head, part, seed).at;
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
            assert_eq!(spot_of(Shape::Beast, code, name, ear), Spot::EarBox(side > 0.0));
            for seed in 0..16 {
                let at = place(ear, code, spot_of(Shape::Beast, code, name, ear), None, false, seed).unwrap();
                assert!((at.grid.axis, at.grid.sign) == (2, -1.0) && at.at[1] + 2.0 <= 3.0);
            }
            let (name, skull) = on("minecraft:cow");
            assert_eq!((name, size(skull)), ("head:side", [6.0, 6.0, 4.0]));
            let at = place(skull, code, spot_of(Shape::Beast, code, name, skull), None, false, 0).unwrap();
            assert_eq!((at.grid.axis, at.grid.sign), (0, side));
        }
    }

    /// The boxes of every kind, adult and young, with the texels its skin paints the eyes on (`tools/make_mob_faces.py`).
    #[derive(serde::Deserialize)]
    struct Sample {
        kind: String,
        woolly: bool,
        /// Column and row on the side the eye is on, of the right one and the left one.
        eyes: [Vec<[usize; 2]>; 2],
        names: HashMap<String, usize>,
        boxes: Vec<(String, String, u8, [f32; 3], [f32; 3], Vec<[f32; 3]>)>,
        /// The [`digest`] of the places the checked sheets have, by body plan part.
        placed: HashMap<String, u32>,
    }

    impl Sample {
        fn shape(&self) -> Shape {
            KINDS.iter().find(|k| crate::core::short(k.0) == self.kind).unwrap().1
        }

        fn cube(&self, name: &str) -> Option<Cube> {
            let (layer, part, nth, min, max, rest) = self.boxes[*self.names.get(name)?].clone();
            let skin = mob_face::of(&layer);
            assert_eq!(skin.layer, layer);
            let mut cube = Cube { part, nth, skin, min, max, rest, planes: Vec::new() };
            let ears = name == "head:side" && self.names.get("head").is_some_and(|&head| self.boxes[head].1 == cube.part);
            if ears || !name.contains(':') || name.starts_with("arms:") {
                cube.dress(!ears);
            }
            // The boxes are listed as the planes make them.
            assert_eq!((cube.nth, cube.min, cube.max), (nth, min, max), "{layer} {name}");
            Some(cube)
        }

        /// The name and box a body plan part is drawn on.
        fn on(&self, part: usize) -> Option<(&'static str, Cube)> {
            model_parts(self.shape(), PARTS[part].0).iter().find_map(|name| Some((*name, self.cube(name)?)))
        }
    }

    fn samples() -> std::collections::BTreeMap<String, Sample> {
        serde_json::from_str(include_str!("../../tests/fixtures/mob_boxes.json")).unwrap()
    }

    /// One number for the places of a part's sixteen seeds, as `digest` in `tools/make_mob_faces.py` works it out.
    fn digest(places: impl Iterator<Item = Placement>) -> u32 {
        places.fold(0x811c_9dc5, |sum, at| {
            let Grid { axis, sign, down, .. } = at.grid;
            let [x, y] = at.at.map(|v| v as u32);
            let words = [u32::from(at.nth), axis as u32, u32::from(sign > 0.0), down.0 as u32, u32::from(down.1 > 0.0), x, y, at.size as u32, u32::from(at.mirror), u32::from(at.only)];
            words.into_iter().fold(sum, |sum: u32, word| (sum ^ word).wrapping_mul(0x0100_0193))
        })
    }

    /// The body plan parts of one of the game's kinds.
    fn planned(kind: &str) -> HashSet<String> {
        let read = |path: &str| std::fs::read_to_string(format!("data/foundry_settlements/foundry_health/{path}.json")).unwrap();
        let paths = ["body/quadruped", "body/bird", "body/insect", "body/golem", "body/fish", "body/slime", kind].map(|p| (p, read(p)));
        let (data, problems) = HealthData::load(paths.iter().map(|(path, text)| ("foundry_settlements", *path, text.as_str())));
        assert!(problems.is_empty(), "{problems:?}");
        let creature = data.creature(&format!("minecraft:{kind}"), || None).unwrap();
        creature.plan.parts.iter().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn marks_lie_where_the_checked_sheets_show_them() {
        let mut other = Vec::new();
        for (name, sample) in &samples() {
            for (code, &(part, _)) in PARTS.iter().enumerate() {
                let Some((on, cube)) = sample.on(code) else { continue };
                let Some(checked) = sample.placed.get(part) else {
                    // Fish alone have these, and none of the drawn kinds is one.
                    assert!(["left_fin", "right_fin", "left_gill", "right_gill"].contains(&part), "{name} {part} is on no sheet");
                    assert!(!planned(&sample.kind).contains(part), "{name} has a {part} no sheet shows");
                    continue;
                };
                let (spot, limb) = (spot_of(sample.shape(), code, on, &cube), limb_of(part, &cube));
                let places: Vec<Placement> = (0..16).map(|seed| place(&cube, code, spot, limb, sample.woolly, seed).unwrap()).collect();
                let put: Vec<_> = places.iter().map(|at| (at.nth, at.grid.axis, at.grid.sign, at.at, at.size)).collect();
                if digest(places.into_iter()) != *checked {
                    other.push(format!("{name} {part}: {put:?}"));
                }
            }
        }
        assert!(other.is_empty(), "{} parts are marked elsewhere:\n{}", other.len(), other.join("\n"));
    }

    /// Whether finished quads lie on the zones of a part; the wrap of a trunk goes on under the belly.
    fn on_zones(cube: &Cube, part: &str, quads: &[ModelPolygon]) -> bool {
        let zones = cube.zones(part);
        quads.iter().all(|q| {
            let (min, max) = span(std::slice::from_ref(q));
            let on = |(_, _, grid, [x, y, w, h]): &(u8, [f32; 3], Grid, [f32; 4])| {
                let [a, b] = [[*x, *y], [x + w, y + h]].map(|p| grid.point(p, 0.0));
                q.normal == axis(grid.axis, grid.sign) && (0..3).all(|i| i == grid.axis || (min[i] >= a[i].min(b[i]) - 0.3 && max[i] <= a[i].max(b[i]) + 0.3))
            };
            zones.iter().any(on) || (part == "torso" && to_model(q.normal, &cube.rest)[1] > 0.7)
        })
    }

    #[test]
    fn a_part_without_a_box_of_its_own_is_marked_on_its_share_alone() {
        const LOOKS: [(WireKind, bool, bool); 8] = [
            (WireKind::Cut, true, false),
            (WireKind::Burn, true, false),
            (WireKind::Bleeding, true, false),
            (WireKind::Infection, true, false),
            (WireKind::Frostbite, true, false),
            (WireKind::Scar, true, false),
            (WireKind::Bleeding, true, true),
            (WireKind::Cut, true, true),
        ];
        let samples = samples();
        let (mut found, mut wrong) = (HashMap::new(), Vec::new());
        for (name, sample) in &samples {
            for part in ["head", "neck", "torso"] {
                let code = part_code(part).unwrap();
                let Some((on, cube)) = sample.on(code) else { continue };
                let shared = part == "neck" && (on.starts_with("head:") || (on == "head" && !name.starts_with("camel")) || on.starts_with("body"));
                assert!(!shared || cube.zoned(part), "{name}: the neck is all of the {on}");
                if !cube.zoned(part) {
                    continue;
                }
                *found.entry(part).or_insert(0) += 1;
                let zones = cube.zones(part);
                assert!(!zones.is_empty(), "{name} {part}");
                // Only a long neck has a front, below the rows of the head.
                for (nth, _, grid, at) in zones.iter().filter(|(_, normal, ..)| part == "neck" && normal[2] < -0.5) {
                    let [_, top, _, high] = cube.zone("head", *nth, grid).unwrap();
                    assert!(at[1] >= top + high, "{name}: the neck is on the face");
                }
                for seed in 0..16 {
                    let site = Site { cube: &cube, code, spot: Spot::Any, limb: None, at: place(&cube, code, Spot::Any, None, sample.woolly, seed).unwrap(), over: None, skin: 0.0 };
                    for (kind, severe, tended) in LOOKS {
                        let mark = Mark { part: code, kind, severe, tended, seed };
                        for (sprite, quads) in laid(&site, mark, true, 0) {
                            if !on_zones(&cube, part, &quads) {
                                wrong.push(format!("{name} {part} {seed} {sprite}"));
                            }
                        }
                        if let Some(drop) = site.drip(mark, 0).filter(|_| kind == WireKind::Bleeding && !tended) {
                            let [_, y, _, h] = site.at.area;
                            let row = (drop[site.at.grid.down.0] - site.at.grid.point([0.0; 2], 0.0)[site.at.grid.down.0]) * site.at.grid.down.1;
                            assert!(row >= y - 1e-3 && row <= y + h + 1e-3, "{name} {part} {seed}: it drips at {row}");
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} marks leave their part:\n{}", wrong.len(), wrong.join("\n"));
        assert_eq!((found["head"], found["neck"], found["torso"]), (9, 81, 3));
        // Where a judge found them: a ravager's forehead between its horns and a cow's face.
        let code = part_code("neck").unwrap();
        for (name, seed, at) in [("ravager", 4, [6.0, 0.0]), ("cow", 6, [2.0, 0.0])] {
            let (_, cube) = samples[name].on(code).unwrap();
            let (_, grid) = faces(&cube, None).into_iter().find(|(normal, _)| normal[2] < -0.5).unwrap();
            let at = Placement { nth: cube.nth, grid, at, size: Size::Small, area: [0.0, 0.0, grid.size[0], grid.size[1]], mirror: false, only: false };
            let site = Site { cube: &cube, code, spot: Spot::Any, limb: None, at, over: None, skin: 0.0 };
            for kind in [WireKind::Cut, WireKind::Burn, WireKind::Bleeding] {
                let laid = laid(&site, Mark { part: code, kind, severe: true, tended: false, seed }, true, 0);
                assert!(!laid.is_empty() && laid.iter().all(|(_, quads)| !on_zones(&cube, "neck", quads)), "{name} {kind:?}");
            }
            // What is there in its stead is seen.
            for seed in 0..16 {
                let at = place(&cube, code, Spot::Any, None, false, seed).unwrap();
                assert!(enough(&cube, false, &at).1, "{name} {seed}: {at:?}");
            }
        }
    }

    /// How far the last of the `blood` lies over the outermost `cloth` at each point of it, if any of it is not just above.
    fn buried(blood: &[ModelPolygon], cloth: &[ModelPolygon]) -> Option<f32> {
        let over = |quads: &[ModelPolygon], normal: [f32; 3], p: [f32; 3]| {
            let k = (0..3).find(|&i| normal[i] != 0.0).unwrap();
            let covers = quads.iter().filter(|q| q.normal == normal).map(|q| span(std::slice::from_ref(q)));
            covers.filter(|(min, max)| (0..3).all(|i| i == k || (min[i] <= p[i] && p[i] <= max[i]))).map(|(min, _)| min[k] * normal[k]).reduce(f32::max)
        };
        blood.iter().flat_map(|q| {
            let middle: [f32; 3] = std::array::from_fn(|i| q.vertices.iter().map(|v| v.pos[i]).sum::<f32>() / 4.0);
            let corners = q.vertices.iter().map(move |v| std::array::from_fn(|i| middle[i] + (v.pos[i] - middle[i]) * 0.9));
            corners.chain([middle]).map(move |p| (q.normal, p))
        })
        .map(|(normal, p)| over(blood, normal, p).unwrap() - over(cloth, normal, p).unwrap_or(f32::MAX))
        .find(|out| !(0.0..STEP).contains(out))
    }

    #[test]
    fn blood_seeps_through_to_the_outside_of_every_dressing() {
        let samples = samples();
        let mut wrong = Vec::new();
        for (name, sample) in &samples {
            for (code, &(part, _)) in PARTS.iter().enumerate() {
                let Some((on, cube)) = sample.on(code) else { continue };
                let (spot, limb) = (spot_of(sample.shape(), code, on, &cube), limb_of(part, &cube));
                for seed in 0..16 {
                    let at = place(&cube, code, spot, limb, sample.woolly, seed).unwrap();
                    let site = Site { cube: &cube, code, spot, limb, at, over: None, skin: 0.0 };
                    let tended = Mark { part: code, kind: WireKind::Bleeding, severe: true, tended: true, seed };
                    for mark in [tended, Mark { kind: WireKind::Cut, ..tended }] {
                        let all = laid(&site, mark, true, 0);
                        let of = |sprite: &str| all.iter().find(|(name, _)| name.starts_with(sprite)).map(|(_, quads)| quads.as_slice()).unwrap_or_default();
                        let out = buried(of("stain"), of("bandage"));
                        if of("stain").is_empty() || out.is_some() {
                            wrong.push(format!("{name} {part} {seed}: {out:?}"));
                        }
                        let clean = laid(&site, mark, false, 0);
                        assert!(clean.iter().all(|(sprite, _)| !sprite.starts_with("stain")), "{name} {part} {seed}: a clean band without gore");
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} stains are not on their dressing:\n{}", wrong.len(), wrong.join("\n"));
        // Where a judge found it half a texel behind the band: on the shirt in an open coat, before and behind.
        let code = part_code("torso").unwrap();
        for (name, seed) in [("pillager", 1), ("pillager", 15), ("wandering_trader", 1), ("wandering_trader", 3)] {
            let (_, cube) = samples[name].on(code).unwrap();
            let at = place(&cube, code, Spot::Any, None, false, seed).unwrap();
            let site = Site { cube: &cube, code, spot: Spot::Any, limb: None, at, over: Some(0.0), skin: 0.0 };
            let mut band = Vec::new();
            bandage(&site, OFFSET + BANDAGE, &mut band);
            let size = at.size.canvas();
            let before = site.decal(at.at, size, at.reach(false), OFFSET + BANDAGE + STEP * 0.75);
            assert!(buried(&before, &band).is_some_and(|out| out < -0.4), "{name} {seed}: {:?}", buried(&before, &band));
            assert_eq!(buried(&stain(&site, size, OFFSET + BANDAGE), &band), None, "{name} {seed}");
        }
    }

    #[test]
    fn a_player_sees_the_wounds_of_every_trunk_and_limb() {
        let samples = samples();
        for (name, sample) in &samples {
            for (code, &(part, spot)) in PARTS.iter().enumerate() {
                // Under some of the hoods of a young villager nothing below its skull is seen.
                let hooded = part == "neck" && ["villager_baby", "zombie_villager_baby"].contains(&name.as_str());
                let Some((_, cube)) = sample.on(code).filter(|_| spot == Spot::Any && !hooded) else { continue };
                let limb = limb_of(part, &cube);
                for seed in 0..16 {
                    let at = place(&cube, code, spot, limb, sample.woolly, seed).unwrap();
                    assert!(enough(&cube, limb.is_some(), &at).0 > 0.5, "{name} {part} {seed}: {at:?}");
                }
            }
        }
        // Where a judge found wounds inside the mob: an arm folded into the chest, a creeper's shoulders, a skull's back, a spider's waist.
        for (name, part, on, side, at, size) in [
            ("villager", "right_arm", "arms:right", (0, 1.0), [1.0, 0.0], Size::Small),
            ("creeper", "torso", "body", (1, -1.0), [3.0, 0.0], Size::Large),
            ("cow", "neck", "head", (2, 1.0), [1.0, 2.0], Size::Small),
            ("spider", "thorax", "body0", (2, -1.0), [0.0, 0.0], Size::Large),
        ] {
            let cube = samples[name].cube(on).unwrap();
            let limb = limb_of(part, &cube);
            let (_, grid) = faces(&cube, limb).into_iter().find(|(_, g)| (g.axis, g.sign) == side).unwrap();
            let at = Placement { nth: cube.nth, grid, at, size, area: [0.0, 0.0, grid.size[0], grid.size[1]], mirror: false, only: false };
            let (share, good) = enough(&cube, limb.is_some(), &at);
            assert!(!good && share < 0.1, "{name} {part}: {share}");
        }
        // The neck of a ravager is inside its body and its head.
        assert_eq!(samples["ravager"].on(part_code("neck").unwrap()).unwrap().0, "head");
    }

    #[test]
    fn a_wound_of_a_nose_or_a_jaw_never_covers_an_eye() {
        let samples = samples();
        for name in ["cat persian", "cat_baby persian", "rabbit", "rabbit_baby"] {
            let sample = &samples[name];
            for part in ["nose", "jaw"] {
                let code = part_code(part).unwrap();
                let (on, cube) = sample.on(code).unwrap();
                assert_eq!(on, "head:face");
                let front = Grid::new(cube.min, cube.max, 2, -1.0, (1, 1.0));
                let spot = spot_of(Shape::Beast, code, on, &cube);
                for seed in 0..16 {
                    let site = Site { cube: &cube, code, spot, limb: None, at: place(&cube, code, spot, None, false, seed).unwrap(), over: None, skin: 0.0 };
                    for kind in [WireKind::Cut, WireKind::Burn, WireKind::Bleeding, WireKind::Infection, WireKind::Frostbite, WireKind::Scar] {
                        for severe in [false, true] {
                            let laid = laid(&site, Mark { part: code, kind, severe, tended: false, seed }, true, 0);
                            assert!(!laid.is_empty(), "{name} {part} {kind:?}");
                            for q in laid.iter().flat_map(|(_, quads)| quads) {
                                let (min, max) = span(std::slice::from_ref(q));
                                for &[x, y] in sample.eyes.iter().flatten() {
                                    let eye = front.point([x as f32 + 0.5, y as f32 + 0.5], 0.0);
                                    assert!((0..2).any(|i| eye[i] < min[i] || eye[i] > max[i]), "{name} {part} {kind:?} {seed}: the eye at {x} {y}");
                                }
                            }
                        }
                    }
                }
            }
        }
        // The middle of the face, where they were before, is half an eye.
        for (name, texel) in [("cat persian", [1, 1]), ("rabbit", [1, 1])] {
            assert!(samples[name].eyes[0].contains(&texel), "{name}");
        }
    }

    #[test]
    fn a_torso_mark_and_its_drop_lie_on_the_cloth_or_on_the_skin() {
        let samples = samples();
        let code = part_code("torso").unwrap();
        for name in ["pillager", "wandering_trader", "villager", "vindicator", "evoker", "witch", "illusioner"] {
            let (_, cube) = samples[name].on(code).unwrap();
            assert!(cube.nth == mob_face::WHOLE && !cube.planes.is_empty(), "{name}");
            for seed in 0..16 {
                let site = Site { cube: &cube, code, spot: Spot::Any, limb: None, at: place(&cube, code, Spot::Any, None, false, seed).unwrap(), over: Some(0.0), skin: 0.0 };
                let (k, sign) = (site.at.grid.axis, site.at.grid.sign);
                let holder = cube.planes.iter().find(|b| b.nth == site.at.nth).unwrap();
                let level = (if sign < 0.0 { holder.min[k] } else { holder.max[k] }) + sign * OFFSET;
                let bleeding = Mark { part: code, kind: WireKind::Bleeding, severe: true, tended: false, seed };
                for mark in [bleeding, Mark { kind: WireKind::Cut, ..bleeding }, Mark { kind: WireKind::Burn, ..bleeding }] {
                    for v in laid(&site, mark, true, 0).iter().flat_map(|(_, quads)| quads).flat_map(|q| &q.vertices) {
                        assert!((v.pos[k] - level).abs() < 1e-4, "{name} {seed}: two planes");
                    }
                }
                assert!((site.drip(bleeding, 0).unwrap()[k] - level).abs() < 1e-4, "{name} {seed}: the drop leaves the plane of the mark");
            }
        }
        // On the chest where the coat of a pillager gapes, on its coat elsewhere.
        let (_, cube) = samples["pillager"].on(code).unwrap();
        let on: HashSet<u8> = (0..16).map(|seed| place(&cube, code, Spot::Any, None, false, seed).unwrap().nth).collect();
        assert_eq!(on.len(), 2);
    }

    /// Whether the texel under a point of a face is painted, read straight from the table.
    fn shown_at(cube: &Cube, (k, sign): (usize, f32), p: [f32; 3]) -> bool {
        let Some(face) = cube.skin.face(&cube.part, cube.nth, k, sign) else { return true };
        let texel = |axis: usize, of: usize| (((p[axis] - cube.min[axis]) / cube.size()[axis] * of as f32) as usize).min(of - 1);
        let (a, b) = [(1, 2), (0, 2), (0, 1)][k];
        (face.rows[texel(b, face.rows.len())] >> texel(a, usize::from(face.across))) & 1 == 1
    }

    /// Whether frost on `area` and a wound at `at` lie on the eye painted on `texels`.
    fn on_the_eye(texels: &[[usize; 2]], area: [f32; 4], at: [f32; 2]) -> bool {
        let of = |[x, y, w, h]: [f32; 4]| texels.iter().filter(|t| (x..x + w).contains(&(t[0] as f32)) && (y..y + h).contains(&(t[1] as f32))).count();
        let side = |i: usize| texels.iter().map(|t| t[i]).collect::<HashSet<_>>().len().min(2);
        of(area) == texels.len() && of([at[0], at[1], 2.0, 2.0]) >= (side(0) * side(1)).min(texels.len())
    }

    #[test]
    fn every_kind_and_its_young_are_marked_on_painted_skin_and_on_the_eye() {
        let samples = samples();
        assert!(KINDS.iter().all(|k| samples.contains_key(crate::core::short(k.0))));
        for (name, sample) in &samples {
            for (code, &(part, hint)) in PARTS.iter().enumerate() {
                let Some((on, cube)) = sample.on(code) else { continue };
                assert!(!cube.skin.is_blank(&cube.part, cube.nth), "{name} {part}");
                let (spot, limb) = (spot_of(sample.shape(), code, on, &cube), limb_of(part, &cube));
                for seed in 0..16 {
                    let at = place(&cube, code, spot, limb, sample.woolly, seed).unwrap_or_else(|| panic!("{name} {part}"));
                    let canvas = at.canvas(limb.is_some());
                    assert!(Paint::of(&cube, at.nth, at.grid).share(canvas) >= canvas[2] * canvas[3] / 2.0 - 0.01, "{name} {part} {seed}: {canvas:?}");
                    if let Spot::Face(Feature::Eye, left) = hint {
                        assert!(on_the_eye(&sample.eyes[usize::from(left)], at.area, at.at), "{name} {part} {seed}: {:?}", at.at);
                    }
                    let site = Site { cube: &cube, code, spot, limb, at, over: None, skin: 0.0 };
                    // The box a mark is told to lie on, the one a wrap goes round and the cloth and skin below that.
                    let own = cube.boxes().iter().find(|b| b.nth == at.nth).unwrap_or(&cube);
                    let mut holders = vec![Cube { nth: at.nth, ..own.clone() }, cube.clone()];
                    holders.extend_from_slice(&cube.planes);
                    for (kind, severe, tended) in [(WireKind::Cut, true, false), (WireKind::Cut, true, true), (WireKind::Bleeding, true, false), (WireKind::Frostbite, false, false)] {
                        let mark = Mark { part: code, kind, severe, tended, seed };
                        for q in laid(&site, mark, true, 0).iter().flat_map(|(_, quads)| quads) {
                            let k = (0..3).find(|&i| q.normal[i] != 0.0).unwrap();
                            let middle = |i: usize| q.vertices.iter().map(|v| v.pos[i]).sum::<f32>() / 4.0;
                            // Near each corner and in the middle.
                            for (v, near) in q.vertices.iter().map(|v| (v, 0.9)).chain([(&q.vertices[0], 0.0)]) {
                                let p: [f32; 3] = std::array::from_fn(|i| middle(i) + (v.pos[i] - middle(i)) * near);
                                let on = |b: &Cube| {
                                    let out = if q.normal[k] < 0.0 { b.min[k] - p[k] } else { p[k] - b.max[k] };
                                    let inside = (0..3).all(|i| i == k || (p[i] > b.min[i] && p[i] < b.max[i]));
                                    (0.0..0.3).contains(&out) && (!inside || shown_at(b, (k, q.normal[k]), p))
                                };
                                assert!(holders.iter().any(on), "{name} {part} {kind:?} {seed}: {p:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_leg_wound_keeps_off_the_foot_on_every_kind() {
        for (name, sample) in &samples() {
            for (leg, foot) in [("front_left_leg", "front_left_foot"), ("rear_right_leg", "rear_right_foot"), ("left_leg", "left_foot"), ("right_arm", "right_hand")] {
                let [leg, foot] = [leg, foot].map(|p| part_code(p).unwrap());
                // The upper legs of a witch are marked on its robe.
                let Some((_, cube)) = sample.on(leg).filter(|(_, cube)| sample.on(foot).is_some_and(|(_, other)| other == *cube)) else { continue };
                let limb = limb_of(PARTS[leg].0, &cube).unwrap();
                let long = cube.size()[limb.axis];
                assert!(long >= 2.0, "{name}");
                for seed in 0..16 {
                    let spot = |code: usize| PARTS[code].1;
                    let [a, b] = [leg, foot].map(|code| place(&cube, code, spot(code), Some(limb), sample.woolly, seed).unwrap());
                    let ([_, y, _, h], [_, first, _, rows]) = (a.canvas(true), b.area);
                    assert!(a.area[1] + a.area[3] <= first && y + h <= first && (first + rows - long).abs() < 1e-3, "{name} {seed}");
                    let along = |code: usize, at: Placement, kind: WireKind, tended: bool| {
                        let site = Site { cube: &cube, code, spot: spot(code), limb: Some(limb), at, over: None, skin: 0.0 };
                        let mark = Mark { part: code, kind, severe: false, tended, seed };
                        let quads: Vec<_> = laid(&site, mark, true, 0).into_iter().flat_map(|(_, quads)| quads).collect();
                        let (min, max) = span(&quads);
                        let far = |v: f32| if limb.sign > 0.0 { v - cube.min[limb.axis] } else { cube.max[limb.axis] - v };
                        [far(min[limb.axis]), far(max[limb.axis])]
                    };
                    for (kind, tended) in [(WireKind::Cut, false), (WireKind::Cut, true), (WireKind::Frostbite, false)] {
                        let [upper, lower] = [along(leg, a, kind, tended), along(foot, b, kind, tended)];
                        assert!(upper[0].max(upper[1]) <= first + 1e-3 && lower[0].min(lower[1]) >= first - 1e-3, "{name} {kind:?} {seed}: {upper:?} {lower:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_short_leg_gives_its_foot_the_last_row() {
        assert_eq!((rows(Spot::Any, true, false, 3.0, 0.0), rows(Spot::Foot, true, false, 3.0, 0.0)), ([0.0, 2.0], [2.0, 3.0]));
        assert_eq!((rows(Spot::Any, true, false, 2.0, 0.0), rows(Spot::Foot, true, false, 2.0, 0.0)), ([0.0, 1.0], [1.0, 2.0]));
        assert_eq!((rows(Spot::Any, true, false, 12.0, 0.0), rows(Spot::Foot, true, false, 12.0, 0.0)), ([0.0, 9.0], [9.0, 12.0]));
        // What the body hides of a leg leaves two rows to it, or one: a cow's, a young sniffer's and a goat's.
        for (height, hidden, leg, foot) in [(12.0, 1.0, [1.0, 9.0], 9.0), (5.0, 3.0, [3.0, 4.0], 4.0), (10.0, 6.0, [6.0, 8.0], 8.0)] {
            assert_eq!((rows(Spot::Any, true, false, height, hidden), rows(Spot::Foot, true, false, height, hidden)), (leg, [foot, height]));
        }
        // An adult armadillo's front leg.
        let leg = cube([-1.0, 0.0, -1.0], [1.0, 3.0, 1.0], [0.0; 3]);
        for (part, [top, bottom]) in [("front_left_leg", [0.0, 2.0]), ("front_left_foot", [2.0, 3.0])] {
            for seed in 0..16 {
                let site = site(&leg, part, seed);
                for (kind, tended) in [(WireKind::Cut, false), (WireKind::Cut, true), (WireKind::Frostbite, false)] {
                    let mark = Mark { part: site.code, kind, severe: false, tended, seed };
                    for (sprite, quads) in laid(&site, mark, true, 0) {
                        let (min, max) = span(&quads);
                        assert!(min[1] >= top - 1e-3 && max[1] <= bottom + 0.04, "{part} {sprite} {seed}: {min:?} {max:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_places_a_judge_refused_fail_the_eye_check() {
        let samples = samples();
        // An adult's eyes scaled to the young head: the right one's texels, then the left one's.
        for (name, areas) in [
            ("fox_baby", [[0.0, 3.0, 2.0, 1.0], [4.0, 3.0, 2.0, 1.0]]),
            ("horse_baby", [[4.0, 1.0, 3.0, 1.0], [2.0, 1.0, 3.0, 1.0]]),
            ("donkey_baby", [[4.0, 1.0, 3.0, 1.0], [2.0, 1.0, 3.0, 1.0]]),
            ("hoglin_baby", [[0.0, 4.0, 1.0, 1.0], [9.0, 4.0, 1.0, 1.0]]),
            ("zoglin_baby", [[0.0, 4.0, 1.0, 1.0], [9.0, 4.0, 1.0, 1.0]]),
            ("turtle_baby", [[2.0, 1.0, 1.0, 1.0], [0.0, 1.0, 1.0, 1.0]]),
            ("armadillo_baby", [[2.0, 1.0, 2.0, 1.0], [0.0, 1.0, 2.0, 1.0]]),
            ("panda_baby", [[1.0, 2.0, 1.0, 1.0], [5.0, 2.0, 1.0, 1.0]]),
        ] {
            for (texels, area) in samples[name].eyes.iter().zip(areas) {
                assert!(!on_the_eye(texels, area, [area[0], area[1]]), "{name} {area:?}");
            }
        }
        // The same for the cow's, which were right.
        let cow = &samples["cow"].eyes;
        assert!(on_the_eye(&cow[0], [0.0, 3.0, 2.0, 1.0], [0.0, 3.0]) && on_the_eye(&cow[1], [6.0, 3.0, 2.0, 1.0], [6.0, 3.0]));
    }

    #[test]
    fn an_ear_no_skin_paints_is_marked_on_the_skull() {
        let horse = |layer: &str| {
            matches!(layer, "minecraft:horse#main" | "minecraft:skeleton_horse#main").then(|| {
                baked(|mesh, root| {
                    let head = add(mesh, root, "head", [6.0, 5.0, 7.0]);
                    add(mesh, head, "left_ear", [2.0, 3.0, 1.0]);
                    add(mesh, head, "right_ear", [2.0, 3.0, 1.0]);
                })
            })
        };
        let all = bake_all(horse);
        let ear = |kind: &'static str| model_parts(Shape::Horse, "left_ear").iter().copied().find(|name| all[&(kind, false, false)].parts.contains_key(name));
        assert_eq!(ear("minecraft:horse"), Some("head:left_ear"));
        assert_eq!(ear("minecraft:skeleton_horse"), Some("head:side"));
        // The holes of the armadillo's ear stay bare.
        let samples = samples();
        for (name, painted) in [("armadillo", 7.0), ("armadillo_baby", 5.0)] {
            let code = part_code("left_ear").unwrap();
            let (on, cube) = samples[name].on(code).unwrap();
            let spot = spot_of(Shape::Beast, code, on, &cube);
            let site = Site { cube: &cube, code, spot, limb: None, at: place(&cube, code, spot, None, false, 0).unwrap(), over: None, skin: 0.0 };
            let mut quads = Vec::new();
            frost(&site, 0.0, &mut quads);
            let area: f32 = quads.iter().map(|q| (q.vertices[0].pos[0] - q.vertices[1].pos[0]).abs() * (q.vertices[2].pos[1] - q.vertices[1].pos[1]).abs()).sum();
            assert!((area - painted).abs() < 1e-3, "{name} {area}");
        }
    }

    #[test]
    fn the_young_models_with_odd_parts_get_the_right_boxes() {
        let at = |x: f32| PartPose::offset(x, 0.0, 0.0);
        // A young rabbit's body holds only its head, legs and a turned part with the trunk.
        let rabbit = baked(|mesh, root| {
            let body = add(mesh, root, "body", [0.0; 3]);
            add(mesh, body, "head", [5.0, 4.0, 4.0]);
            add(mesh, body, "body_r1", [4.0, 3.0, 6.0]);
        });
        assert_eq!(plain(&rabbit, Shape::Beast)["body"].part, "body_r1");
        // A young armadillo's left front leg stands on the right.
        let leg = |width: f32| CubeListBuilder::create().add_box([-width / 2.0, 0.0, -1.0], [width, 2.0, 2.0]);
        let armadillo = baked(|mesh, root| {
            mesh.add_or_replace_child(root, "left_front_leg", leg(2.0), at(-1.0));
            mesh.add_or_replace_child(root, "right_front_leg", leg(3.0), at(1.0));
            mesh.add_or_replace_child(root, "left_hind_leg", leg(2.0), at(1.0));
            mesh.add_or_replace_child(root, "right_hind_leg", leg(3.0), at(-1.0));
        });
        let found = plain(&armadillo, Shape::Beast);
        assert_eq!(["left_front_leg", "right_front_leg", "left_hind_leg", "right_hind_leg"].map(|n| size(&found[n])[0]), [3.0, 2.0, 2.0, 3.0]);
        // A young villager holds both arms in one part below.
        let villager = baked(|mesh, root| {
            let arms = add(mesh, root, "arms", [0.0; 3]);
            let hands = CubeListBuilder::create().add_box([-1.0, -2.0, -2.0], [2.0, 4.0, 2.0]).add_box([5.0, -2.0, -2.0], [2.0, 4.0, 2.0]);
            mesh.add_or_replace_child(arms, "right_hand", hands, PartPose::ZERO);
        });
        let found = plain(&villager, Shape::Folk);
        assert_eq!((found["arms:left"].min[0], found["arms:right"].min[0], found["arms:left"].rest.len()), (5.0, -1.0, 3));
        // A young fox's snout is two texels wide; a strider's face is on its body.
        let fox = baked(|mesh, root| {
            let head = CubeListBuilder::create().add_box([-3.0, -3.0, -3.0], [6.0, 5.0, 5.0]).add_box([-1.0, 0.0, -5.0], [2.0, 2.0, 2.0]);
            mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
        });
        assert_eq!(size(&plain(&fox, Shape::Beast)["head:muzzle"]), [2.0; 3]);
        for part in ["head", "left_eye", "beak"] {
            assert_eq!(model_parts(Shape::Bird, part).last(), Some(&"body"), "{part}");
        }
    }

    #[test]
    fn a_mobs_drop_leaves_the_run_that_shows() {
        let leg = cube([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0], [0.0; 3]);
        // A young fox's front leg.
        let short = cube([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0], [0.0; 3]);
        for (cube, part) in [(&leg, "rear_left_leg"), (&leg, "rear_left_foot"), (&cow_body(), "torso"), (&short, "front_left_leg"), (&short, "front_left_foot")] {
            for (seed, order) in (0..16).map(|seed| (seed, usize::from(seed) % MAX_MARKS)) {
                // On skin, on cloth and on a hood.
                for (over, skin) in [(None, 0.0), (Some(0.5), 0.0), (None, 0.5)] {
                    let site = Site { over, skin, ..site(cube, part, seed) };
                    for severe in [false, true] {
                        let mark = Mark { part: site.code, kind: WireKind::Bleeding, severe, tended: false, seed };
                        let from = site.drip(mark, order).unwrap();
                        let quads = &laid(&site, mark, true, order)[0].1;
                        let (min, max) = span(quads);
                        assert!((0..3).all(|i| from[i] >= min[i] - 1e-3 && from[i] <= max[i] + 1e-3), "{part} {seed} {from:?}");
                        let k = site.at.grid.axis;
                        assert!((from[k] - quads[0].vertices[0].pos[k]).abs() < 1e-4, "{part} {seed}: the drop leaves the plane of the mark");
                    }
                }
            }
        }
    }

    #[test]
    fn a_wound_on_a_two_row_leg_keeps_off_the_foot_and_runs_over_it_only_below() {
        let bleeding = |cube: &Cube, part: &str, seed: u8| {
            let site = site(cube, part, seed);
            let mark = Mark { part: site.code, kind: WireKind::Bleeding, severe: true, tended: false, seed };
            (span(&laid(&site, mark, true, 0)[0].1), site.drip(mark, 0).unwrap()[1])
        };
        let short = cube([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0], [0.0; 3]);
        let three = cube([-1.0, 0.0, -1.0], [1.0, 3.0, 1.0], [0.0; 3]);
        for seed in 0..16 {
            let ((min, max), drop) = bleeding(&short, "front_left_leg", seed);
            assert_eq!((min[1], max[1], drop), (0.0, 1.0, 1.0), "{seed}");
            let ((min, max), drop) = bleeding(&three, "front_left_leg", seed);
            assert_eq!((min[1], max[1], drop), (0.0, 3.0, 3.0), "{seed}: the trail runs on");
        }
    }

    #[test]
    fn a_tiny_wound_never_shows_its_hole_on_an_eye_of_one_texel() {
        // Two rows of the wound, the lowest bit its first column; the mild cut and the scar have the same shape.
        let (_, ink) = super::super::wound_runs::RUNS.iter().find(|(sprite, _)| *sprite == "bleed_skin_tiny_0").unwrap();
        let inked = |at: Placement, texel: [usize; 2]| {
            let [x, y] = std::array::from_fn(|i| texel[i] as f32 - at.at[i]);
            let column = if at.mirror { 1.0 - x } else { x };
            (0.0..2.0).contains(&column) && (0.0..2.0).contains(&y) && (ink[y as usize] >> column as u32) & 1 == 1
        };
        let samples = samples();
        let (mut single, mut missed) = (0, 0);
        for (name, sample) in &samples {
            for (code, &(part, hint)) in PARTS.iter().enumerate() {
                let Spot::Face(Feature::Eye, left) = hint else { continue };
                let Some((on, cube)) = sample.on(code) else { continue };
                let &[texel] = &sample.eyes[usize::from(left)][..] else { continue };
                single += 1;
                for seed in 0..16 {
                    let at = place(&cube, code, spot_of(sample.shape(), code, on, &cube), None, sample.woolly, seed).unwrap();
                    assert!(inked(at, texel), "{name} {part} {seed}: {at:?}");
                }
                // The second round laid it unturned.
                let at = place(&cube, code, spot_of(sample.shape(), code, on, &cube), None, sample.woolly, 0).unwrap();
                missed += usize::from(!inked(Placement { mirror: false, ..at }, texel));
            }
        }
        assert!(single > 40 && missed > 20, "{missed} of {single}");
        // Read off the skins by eye: the pink nose of a cat on its muzzle and of a Persian on its flat face.
        for (name, part, texel) in [("fox_baby", "left_eye", [4, 2]), ("armadillo_baby", "left_eye", [1, 0]), ("panda_baby", "left_eye", [5, 3]), ("cat", "nose", [1, 0]), ("cat persian", "nose", [2, 1]), ("cat_baby persian", "nose", [2, 1])] {
            let code = part_code(part).unwrap();
            let (on, cube) = samples[name].on(code).unwrap();
            assert!(inked(place(&cube, code, spot_of(Shape::Beast, code, on, &cube), None, false, 0).unwrap(), texel), "{name} {part}");
        }
        // What is turned over is the picture, not the place.
        let head = cube([-4.0, -4.0, -6.0], [4.0, 4.0, 0.0], [0.0; 3]);
        let plain = site(&head, "nose", 0);
        let turned = Site { at: Placement { mirror: true, ..plain.at }, ..plain };
        let mark = Mark { part: plain.code, kind: WireKind::Cut, severe: false, tended: false, seed: 0 };
        let [a, b] = [plain, turned].map(|site| laid(&site, mark, true, 0).remove(0).1.remove(0).vertices);
        assert!(a.iter().zip(&b).all(|(a, b)| a.pos == b.pos && a.v == b.v && (a.u + b.u - 1.0).abs() < 1e-6));
    }

    #[test]
    fn a_persian_cat_is_marked_on_its_flat_face() {
        let mut nbt = Compound::new();
        assert!(!is_persian(&nbt));
        nbt.insert(JavaString::from("variant"), Tag::String("minecraft:tabby".into()));
        assert!(!is_persian(&nbt));
        nbt.insert(JavaString::from("variant"), Tag::String("minecraft:persian".into()));
        assert!(is_persian(&nbt));
        assert!(bare_of(CAT).is_some_and(|look| look(&nbt)) && bare_of("minecraft:ocelot").is_none());
        let samples = samples();
        for (name, flat) in [("cat", "cat persian"), ("cat_baby", "cat_baby persian")] {
            for part in ["nose", "jaw"] {
                let on = |name: &str| samples[name].on(part_code(part).unwrap()).unwrap();
                let ((there, muzzle), (here, face)) = (on(name), on(flat));
                assert_eq!((there, here), ("head:muzzle", "head:face"), "{name} {part}");
                assert!(face.min[2] >= muzzle.min[2] + 1.0 && face.skin.is_blank(&muzzle.part, muzzle.nth), "{name} {part}");
            }
        }
        // Both looks come from the one model.
        let all = bake_all(|layer| {
            (layer == "minecraft:cat#main").then(|| {
                baked(|mesh, root| {
                    let head = CubeListBuilder::create().add_box([-2.5, -2.0, -3.0], [5.0, 4.0, 5.0]).add_box([-1.5, 0.0, -4.0], [3.0, 2.0, 2.0]);
                    mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
                })
            })
        });
        assert!(all[&(CAT, false, false)].parts.contains_key("head:muzzle") && !all[&(CAT, false, true)].parts.contains_key("head:muzzle"));
    }

    #[test]
    fn a_coat_is_marked_to_the_waist_and_a_robe_over_the_legs() {
        let samples = samples();
        for name in ["evoker", "illusioner", "vindicator", "pillager", "witch", "villager", "zombie_villager", "wandering_trader"] {
            let code = part_code("torso").unwrap();
            let (_, cube) = samples[name].on(code).unwrap();
            assert!((-0.5..=0.0).contains(&cube.min[1]) && cube.max[1] == 12.0, "{name}");
            for seed in 0..16 {
                let site = Site { cube: &cube, code, spot: Spot::Any, limb: None, at: place(&cube, code, Spot::Any, None, false, seed).unwrap(), over: Some(0.0), skin: 0.0 };
                for tended in [false, true] {
                    let mark = Mark { part: code, kind: WireKind::Bleeding, severe: true, tended, seed };
                    for (sprite, quads) in laid(&site, mark, true, 0) {
                        assert!(span(&quads).1[1] <= 12.0 + 1e-3, "{name} {sprite} {seed}");
                    }
                }
            }
        }
        for name in ["evoker", "illusioner", "witch"] {
            for (part, left) in [("left_leg", true), ("right_leg", false)] {
                let code = part_code(part).unwrap();
                let (on, cube) = samples[name].on(code).unwrap();
                assert_eq!(on, if left { "robe:left" } else { "robe:right" }, "{name}");
                assert_eq!(cube.size(), [4.5, cube.max[1] - cube.min[1], 7.0]);
                assert!(cube.min[1] >= 12.0 && (cube.min[0] == 0.0) == left && (cube.max[0] == 0.0) != left, "{name} {part}");
                let limb = limb_of(part, &cube);
                for seed in 0..16 {
                    let at = place(&cube, code, Spot::Any, limb, false, seed).unwrap();
                    // Never where the two halves meet.
                    assert!(at.grid.axis == 2 || (at.grid.axis, at.grid.sign > 0.0) == (0, left), "{name} {part} {seed}");
                }
                let foot = samples[name].on(part_code(if left { "left_foot" } else { "right_foot" }).unwrap()).unwrap();
                assert_eq!(foot.0, part, "{name}: a foot shows under the robe");
            }
        }
        // The same from a model: the coat gives its width, the body its lower edge.
        let evoker = baked(|mesh, root| {
            let body = CubeListBuilder::create().add_box([-4.0, 0.0, -3.0], [8.0, 12.0, 6.0]).add_box([-4.5, -0.5, -3.5], [9.0, 21.0, 7.0]);
            mesh.add_or_replace_child(root, "body", body, PartPose::ZERO);
        });
        let found = geometry(&evoker, Shape::Folk, mob_face::of("evoker#main")).parts;
        assert_eq!((found["body"].min, found["body"].max, found["body"].nth), ([-4.5, -0.5, -3.5], [4.5, 12.0, 3.5], mob_face::WHOLE));
        assert_eq!((found["robe:left"].min[0], found["robe:right"].max[0], found["robe:left"].max), (0.0, 0.0, [4.5, 20.5, 3.5]));
        assert!(!plain(&evoker, Shape::Folk).contains_key("robe:left"));
    }

    #[test]
    fn a_young_sniffers_front_legs_are_marked_below_its_belly() {
        let samples = samples();
        for (part, hidden) in [("front_left_leg", 2.0), ("front_right_leg", 3.0)] {
            let code = part_code(part).unwrap();
            let (_, cube) = samples["sniffer_baby"].on(code).unwrap();
            let limb = limb_of(part, &cube);
            assert_eq!(hidden_rows(&cube, limb), hidden, "{part}");
            for seed in 0..16 {
                let site = Site { cube: &cube, code, spot: Spot::Any, limb, at: place(&cube, code, Spot::Any, limb, false, seed).unwrap(), over: None, skin: 0.0 };
                for (kind, tended) in [(WireKind::Cut, false), (WireKind::Cut, true), (WireKind::Frostbite, false)] {
                    let quads: Vec<_> = laid(&site, Mark { part: code, kind, severe: true, tended, seed }, true, 0).into_iter().flat_map(|(_, quads)| quads).collect();
                    let (min, max) = span(&quads);
                    assert!(min[1] >= cube.min[1] + hidden - 1e-3 && max[1] <= cube.min[1] + 4.0 + 1e-3, "{part} {kind:?} {seed}");
                }
            }
        }
    }

    #[test]
    fn marks_start_where_the_sheets_show_them() {
        let samples = samples();
        for (name, part, seed, column, row) in [("rabbit", "right_ear", 0, None, 3.0), ("rabbit", "left_ear", 2, None, 3.0), ("skeleton_horse_baby", "jaw", 0, Some(2.0), 2.0)] {
            let code = part_code(part).unwrap();
            let sample = &samples[name];
            let (on, cube) = sample.on(code).unwrap();
            let [x, y] = place(&cube, code, spot_of(sample.shape(), code, on, &cube), None, false, seed).unwrap().at;
            assert!(y == row && column.is_none_or(|c| c == x), "{name} {part}: {x} {y}");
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
