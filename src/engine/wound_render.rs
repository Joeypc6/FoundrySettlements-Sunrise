//! Wounds on the humanoid models: which texels of which face each one takes, on skin or over clothes, and where its blood drips.

use super::citizens::{covers, garment_grow, Worn, WornGarment};
use super::wound_face::{sheet, Grid, Strip};
use super::wound_layers::{self, Shape, Size, Surface, WoundKind, WoundVisual};
use super::wound_wire::{VisiblePart, WireKind, WoundWire};
use crate::core::body_look::{LimbSig, LimbState};
use crate::core::garments::{Coverage, GarmentKind};
use crate::core::gore::MAX_WOUNDS;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How far marks lie off bare skin, and how far those beside each other are kept apart.
const SKIN: f32 = 0.03;
const STEP: f32 = 0.01;
/// Over the second skin that carries the hair.
const HAIR: f32 = 0.53;
/// A job outfit's own second skin, and past the details on its chest.
const OUTFIT: f32 = 0.25;
const DETAILS: f32 = 0.75;
/// Rows of a woman's torso front that lie behind the chest.
const CHEST: f32 = 6.0;
/// Rows of the head a bandage takes, and the pad under it for wounds in the face.
const HEADBAND: [f32; 2] = [1.0, 2.0];
const PAD: [f32; 2] = [4.0, 2.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass { Skin, Clothing }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Facing { Front, East, Back, West, End }

/// The sides of a part in the order a wrap runs round them.
const ROUND: [Facing; 4] = [Facing::Front, Facing::East, Facing::Back, Facing::West];

#[derive(Clone, Copy, Debug, PartialEq)]
struct PartBox { min: [f32; 3], max: [f32; 3] }

impl Facing {
    fn grid(self, part: PartBox) -> Grid {
        let (axis, sign, down) = match self {
            Facing::Front => (2, -1.0, 1),
            Facing::Back => (2, 1.0, 1),
            Facing::West => (0, -1.0, 1),
            Facing::East => (0, 1.0, 1),
            Facing::End => (1, 1.0, 2),
        };
        Grid::new(part.min, part.max, axis, sign, (down, 1.0))
    }
}

/// What a drawn body wears over its wounds.
#[derive(Clone, Copy, Default)]
pub(super) struct Dressed<'a> {
    pub wounds: &'a [u16],
    /// Current bleeding, 0 (none) to 255.
    pub bleed: u8,
    pub female: bool,
    pub garments: &'a [WornGarment],
    pub outfit: bool,
    pub armour: &'a [Worn],
    /// Its clothes are painted on the body itself (raiders).
    pub painted: bool,
}

fn mix(value: u32) -> u32 {
    let mut h = value.wrapping_mul(0x9E37_79B1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^ (h >> 13)
}

/// A step near the golden section of `n` that visits all of `n` places before it repeats one.
pub(super) fn stride(n: usize) -> usize {
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let mut step = (n * 618 / 1000).max(1);
    while gcd(step, n) != 1 {
        step += 1;
    }
    step
}

/// Which of `n` places a wound takes; `salt` separates parts that share a seed.
pub(super) fn pick(n: usize, seed: u8, salt: u8) -> usize {
    (mix(u32::from(salt) + 1) as usize % n + usize::from(seed & 15) * stride(n)) % n
}

/// The bounds of a part's first cube as baked, so slim arms and short limbs are measured.
fn part_box(part: &ModelPart) -> Option<PartBox> {
    let mut vertices = part.polygons.iter().take(6).flat_map(|face| face.vertices.iter());
    let first = vertices.next()?.pos;
    let (min, max) = vertices.fold((first, first), |(min, max), v| {
        (std::array::from_fn(|i| min[i].min(v.pos[i])), std::array::from_fn(|i| max[i].max(v.pos[i])))
    });
    Some(PartBox { min, max })
}

/// Which rows of its model part a body part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rows {
    Whole,
    /// Down to the hand or foot; all of a limb that ends in a stump.
    Upper,
    /// The last three: a hand or a foot.
    End,
    /// The last two: fingers or toes.
    Tip,
    /// The first two, where the neck meets the body.
    Collar,
}

impl Rows {
    fn of(self, height: f32) -> [f32; 2] {
        let height = height.round();
        match self {
            Rows::Whole => [0.0, height],
            Rows::Upper => [0.0, if height <= 9.0 { height } else { height - 3.0 }],
            Rows::End => [(height - 3.0).max(0.0), height],
            Rows::Tip => [(height - 2.0).max(0.0), height],
            Rows::Collar => [0.0, 2.0],
        }
    }
}

/// Where on its part a mark may sit.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    /// Any texel of these faces, within the part's rows.
    Spread(&'static [Facing]),
    /// The middle of the front.
    Middle,
    /// One of these texels.
    At(&'static [(Facing, [f32; 2])]),
}

/// Where frostbite shows on a part.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Frost {
    /// All round, from this many rows below the part's first; with the end of the limb.
    Round(f32, bool),
    /// These rectangles: column, row, width, height.
    Patch(&'static [(Facing, [f32; 4])]),
}

#[derive(Clone, Copy)]
struct Target {
    model: &'static str,
    coverage: Coverage,
    armour: &'static [u8],
    slots: &'static [usize],
    rows: Rows,
    spot: Spot,
    frost: Frost,
    size: Size,
}

fn target(part: VisiblePart) -> Target {
    use Facing::*;
    use VisiblePart::*;
    const HEAD: Target = Target { model: "head", coverage: Coverage::HEAD, armour: &[0], slots: &[], rows: Rows::Whole, spot: Spot::Middle, frost: Frost::Patch(&[]), size: Size::Tiny };
    const ARM: Target = Target { model: "", coverage: Coverage::ARMS, armour: &[1], slots: &[], rows: Rows::Upper, spot: Spot::Middle, frost: Frost::Round(3.0, false), size: Size::Small };
    const LEG: Target = Target { coverage: Coverage::LEGS, armour: &[2, 3], ..ARM };
    const LEFT: Spot = Spot::Spread(&[Front, Back, East]);
    const RIGHT: Spot = Spot::Spread(&[Front, Back, West]);
    const TOES: Frost = Frost::Patch(&[(Front, [0.0, 11.0, 4.0, 1.0]), (East, [0.0, 11.0, 1.0, 1.0]), (West, [3.0, 11.0, 1.0, 1.0])]);
    let end = |limb: Target| Target { rows: Rows::End, frost: Frost::Round(0.0, true), size: Size::Tiny, ..limb };
    let tip = |limb: Target| Target { rows: Rows::Tip, spot: Spot::Middle, frost: Frost::Round(1.0, true), size: Size::Tiny, ..limb };
    match part {
        Head => Target {
            spot: Spot::At(&[(Front, [2.0, 1.0]), (Front, [0.0, 5.0]), (Front, [4.0, 1.0]), (Front, [6.0, 5.0]), (Front, [0.0, 1.0]), (Front, [6.0, 6.0]), (Front, [6.0, 1.0]), (Front, [0.0, 6.0])]),
            frost: Frost::Patch(&[(Front, [0.0, 5.0, 8.0, 3.0])]),
            ..HEAD
        },
        Torso => Target { model: "body", coverage: Coverage::TORSO, armour: &[1], spot: Spot::Spread(&[Front, Back]), frost: Frost::Round(1.0, false), size: Size::Large, ..HEAD },
        Neck => Target {
            model: "body",
            coverage: Coverage::TORSO,
            armour: &[1],
            rows: Rows::Collar,
            spot: Spot::At(&[(Front, [3.0, 0.0]), (Front, [2.0, 0.0]), (Back, [3.0, 0.0]), (Front, [4.0, 0.0])]),
            frost: Frost::Patch(&[(Front, [2.0, 0.0, 4.0, 1.0]), (Back, [2.0, 0.0, 4.0, 1.0])]),
            ..HEAD
        },
        LeftEye => Target { slots: &[9], spot: Spot::At(&[(Front, [5.0, 4.0])]), frost: Frost::Patch(&[(Front, [5.0, 4.0, 2.0, 1.0])]), ..HEAD },
        RightEye => Target { slots: &[8], spot: Spot::At(&[(Front, [1.0, 4.0])]), frost: Frost::Patch(&[(Front, [1.0, 4.0, 2.0, 1.0])]), ..HEAD },
        LeftEar => Target { slots: &[11], spot: Spot::At(&[(East, [2.0, 4.0])]), frost: Frost::Patch(&[(East, [2.0, 4.0, 2.0, 2.0])]), ..HEAD },
        RightEar => Target { slots: &[10], spot: Spot::At(&[(West, [4.0, 4.0])]), frost: Frost::Patch(&[(West, [4.0, 4.0, 2.0, 2.0])]), ..HEAD },
        Jaw => Target { slots: &[12], spot: Spot::At(&[(Front, [5.0, 6.0])]), frost: Frost::Patch(&[(Front, [2.0, 7.0, 4.0, 1.0])]), ..HEAD },
        Nose => Target { slots: &[13], spot: Spot::At(&[(Front, [3.0, 5.0])]), frost: Frost::Patch(&[(Front, [3.0, 5.0, 2.0, 1.0])]), ..HEAD },
        LeftArm => Target { model: "left_arm", slots: &[1], spot: LEFT, ..ARM },
        RightArm => Target { model: "right_arm", slots: &[0], spot: RIGHT, ..ARM },
        LeftHand => end(Target { model: "left_arm", slots: &[1, 3], spot: LEFT, ..ARM }),
        RightHand => end(Target { model: "right_arm", slots: &[0, 2], spot: RIGHT, ..ARM }),
        LeftFinger => tip(Target { model: "left_arm", slots: &[1, 3], ..ARM }),
        RightFinger => tip(Target { model: "right_arm", slots: &[0, 2], ..ARM }),
        LeftLeg => Target { model: "left_leg", slots: &[5], spot: LEFT, ..LEG },
        RightLeg => Target { model: "right_leg", slots: &[4], spot: RIGHT, ..LEG },
        LeftFoot => end(Target { model: "left_leg", slots: &[5, 7], spot: LEFT, ..LEG }),
        RightFoot => end(Target { model: "right_leg", slots: &[4, 6], spot: RIGHT, ..LEG }),
        LeftToe => Target { frost: TOES, ..tip(Target { model: "left_leg", slots: &[5, 7], ..LEG }) },
        RightToe => Target { frost: TOES, ..tip(Target { model: "right_leg", slots: &[4, 6], ..LEG }) },
    }
}

/// How far the cloth over a part reaches, in rows from its top, and how far it stands out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cloth { rows: f32, lift: f32, wide: bool }

fn garment_rows(kind: GarmentKind, model: &str) -> f32 {
    match (model, kind) {
        ("head", GarmentKind::Hat) => 4.0,
        ("head", _) => 3.0,
        ("left_arm" | "right_arm", GarmentKind::Shirt) => 10.0,
        ("left_arm" | "right_arm", _) => 11.0,
        ("left_leg" | "right_leg", GarmentKind::Parka) => 7.0,
        ("left_leg" | "right_leg", GarmentKind::Duster) => 9.0,
        _ => 12.0,
    }
}

fn cloth(dressed: &Dressed<'_>, target: &Target) -> Cloth {
    let arm = matches!(target.model, "left_arm" | "right_arm");
    let mut cloth = Cloth { rows: 0.0, lift: 0.0, wide: arm && covers(dressed.garments, target.coverage) };
    if (dressed.outfit || dressed.painted) && target.model != "head" {
        cloth = Cloth { rows: if arm { 10.0 } else { 12.0 }, lift: OUTFIT, ..cloth };
    }
    for kind in dressed.garments.iter().filter_map(|w| GarmentKind::ALL.get(w.kind as usize)).filter(|k| k.coverage().overlaps(target.coverage)) {
        cloth.rows = cloth.rows.max(garment_rows(*kind, target.model));
        cloth.lift = cloth.lift.max(garment_grow(*kind));
    }
    cloth.lift += SKIN;
    cloth
}

/// Garments are cut for full arms, also over slim ones.
fn sleeve(part: PartBox, model: &str) -> PartBox {
    let (lo, hi) = if model == "left_arm" { (-1.0, 3.0) } else { (-3.0, 1.0) };
    PartBox { min: [part.min[0].min(lo), part.min[1], part.min[2]], max: [part.max[0].max(hi), part.max[1], part.max[2]] }
}

/// The texels a wound takes: its canvas starts at `at` on `facing`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place { facing: Facing, at: [f32; 2] }

fn place(part: PartBox, target: &Target, wire: WoundWire, female: bool) -> Option<Place> {
    let [w, h] = target.size.canvas();
    let height = part.max[1] - part.min[1];
    let [top, bottom] = target.rows.of(height);
    let salt = wire.part as u8;
    match target.spot {
        Spot::At(cells) => cells.get(pick(cells.len().max(1), wire.seed, salt)).map(|&(facing, at)| Place { facing, at }),
        Spot::Middle => Some(Place { facing: Facing::Front, at: [((Facing::Front.grid(part).size[0] - w) / 2.0).floor(), bottom - h] }),
        Spot::Spread(faces) => {
            let room = |facing: Facing| {
                let top = if female && target.model == "body" && facing == Facing::Front { CHEST } else { top };
                let places = |span: f32| (span + 1.001).floor().max(0.0) as usize;
                (places(facing.grid(part).size[0] - w), places(bottom - top - h), top)
            };
            let total: usize = faces.iter().map(|&f| room(f)).map(|(across, down, _)| across * down).sum();
            if total == 0 {
                return None;
            }
            let mut index = pick(total, wire.seed, salt);
            for &facing in faces {
                let (across, down, top) = room(facing);
                if index < across * down {
                    return Some(Place { facing, at: [(index % across) as f32, top + (index / across) as f32] });
                }
                index -= across * down;
            }
            None
        }
    }
}

/// A wound's place on the surface it is drawn on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid { place: Place, grid: Grid, lift: f32, cloth: bool }

fn lay(part: PartBox, target: &Target, wire: WoundWire, dressed: &Dressed<'_>) -> Option<Laid> {
    let place = place(part, target, wire, dressed.female)?;
    let over = cloth(dressed, target);
    let cloth = place.at[1] + target.size.canvas()[1] / 2.0 < over.rows;
    let part = if cloth && over.wide { sleeve(part, target.model) } else { part };
    let lift = match (cloth, target.model, place.facing) {
        (true, "body", Facing::Front) if dressed.outfit => DETAILS,
        (true, "head", _) => over.lift.max(HAIR),
        (true, _, _) => over.lift,
        (false, "head", facing) if facing != Facing::Front || place.at[1] < 3.0 => HAIR,
        _ => SKIN,
    };
    Some(Laid { place, grid: place.facing.grid(part), lift, cloth })
}

/// The first row and the height of a bandage over the wound at `place`.
fn band(target: &Target, rows: [f32; 2], place: Place, female: bool) -> [f32; 2] {
    if target.model == "head" {
        return HEADBAND;
    }
    let height: f32 = match target.rows { Rows::Whole => 6.0, Rows::Upper => 4.0, Rows::End => 3.0, Rows::Tip | Rows::Collar => 2.0 };
    let top = if female && target.rows == Rows::Whole && place.facing == Facing::Front { CHEST } else { rows[0] };
    let middle = place.at[1] + target.size.canvas()[1] / 2.0;
    [(middle - height / 2.0).round().min(rows[1] - height).max(top), height]
}

fn round(part: PartBox, [y, h]: [f32; 2], ends: [f32; 2], edge: [f32; 2], from: f32, lift: f32, out: &mut Vec<ModelPolygon>) {
    let mut from = from;
    for facing in ROUND {
        let grid = facing.grid(part);
        grid.strip(Strip { x: 0.0, w: grid.size[0], y, h, ends, edge, from }, lift, out);
        from += grid.size[0];
    }
}

/// The rows of the frost tile's ragged ends.
const RAGGED: [f32; 2] = [2.0, 2.0];

fn frost(part: PartBox, target: &Target, covered: f32, seed: u8, lift: f32, out: &mut Vec<ModelPolygon>) {
    let from = f32::from(seed & 15) * 5.0;
    match target.frost {
        Frost::Round(skip, cap) => {
            let [top, bottom] = target.rows.of(part.max[1] - part.min[1]);
            let top = (top + skip).max(covered);
            let h = bottom - top;
            if h < 1.0 {
                return;
            }
            let end = if h >= 6.0 { 2.0 } else if h >= 3.0 { 1.0 } else { 0.0 };
            round(part, [top, h], [end, if cap { 0.0 } else { end }], RAGGED, from, lift, out);
            if cap {
                let grid = Facing::End.grid(part);
                grid.strip(Strip { x: 0.0, w: grid.size[0], y: 0.0, h: grid.size[1], ends: [0.0; 2], edge: RAGGED, from }, lift, out);
            }
        }
        Frost::Patch(patches) => {
            for &(facing, [x, y, w, h]) in patches.iter().filter(|(_, [_, y, _, _])| *y >= covered) {
                let lift = if target.model == "head" && facing != Facing::Front { lift + HAIR - SKIN } else { lift };
                facing.grid(part).strip(Strip { x, w, y, h, ends: [0.0; 2], edge: RAGGED, from }, lift, out);
            }
        }
    }
}

/// One sprite of a wound, in the space of its model part.
struct Mark { sprite: String, quads: Vec<ModelPolygon> }

fn allowed(surface: Surface, pass: Pass, cloth: bool, armour: bool) -> bool {
    match (surface, pass) {
        (Surface::Skin, Pass::Skin) => !cloth && !armour,
        (Surface::Clothing, Pass::Clothing) => cloth,
        (Surface::Both, Pass::Clothing) => true,
        _ => false,
    }
}

fn visual_kind(wire: WoundWire) -> WoundKind {
    match wire.kind {
        WireKind::Cut => WoundKind::Cut,
        WireKind::Burn => WoundKind::Burn,
        WireKind::Infection => WoundKind::Infection,
        WireKind::Bleeding => WoundKind::Bleeding,
        WireKind::Frostbite => WoundKind::Frostbite,
        WireKind::Scar if wire.severe => WoundKind::BurnScar,
        WireKind::Scar => WoundKind::Scar,
    }
}

fn visual(wire: WoundWire, size: Size) -> WoundVisual {
    WoundVisual { kind: visual_kind(wire), severe: wire.severe, tended: wire.tended, seed: wire.seed, size }
}

fn armoured(dressed: &Dressed<'_>, target: &Target) -> bool {
    dressed.armour.iter().any(|w| target.armour.contains(&w.slot))
}

/// What `pass` shows of one wound; `order` keeps the wounds of a body from sharing a plane.
fn marks(part: PartBox, wire: WoundWire, dressed: &Dressed<'_>, gore: bool, pass: Pass, order: usize) -> Vec<Mark> {
    let target = target(wire.part);
    let Some(laid) = lay(part, &target, wire, dressed) else { return Vec::new() };
    let armour = armoured(dressed, &target);
    let over = cloth(dressed, &target);
    let raise = STEP * (order + 1) as f32;
    let head = target.model == "head";
    let rows = target.rows.of(part.max[1] - part.min[1]);
    let band = band(&target, rows, laid.place, dressed.female);
    let wrap = if over.wide && band[0] < over.rows { sleeve(part, target.model) } else { part };
    let wrapped = raise + if head { over.lift.max(HAIR) } else if band[0] < over.rows { over.lift + 0.1 } else { 0.2 };
    // A wound in the face is beside the headband, under a pad.
    let padded = head && !(laid.place.facing == Facing::Front && laid.place.at[1] == HEADBAND[0]);
    let mut out = Vec::new();
    for layer in wound_layers::layers(visual(wire, target.size), gore) {
        let on_cloth = if layer.shape == Shape::Frost { false } else { laid.cloth };
        if !allowed(layer.surface, pass, on_cloth, armour) {
            continue;
        }
        let mut quads = Vec::new();
        match layer.shape {
            Shape::Decal | Shape::Run | Shape::Halo => {
                let (from, size) = layer.shape.frame(target.size);
                let lift = if layer.shape == Shape::Halo { laid.lift } else { laid.lift + raise };
                quads.extend(laid.grid.decal([laid.place.at[0] + from[0], laid.place.at[1] + from[1]], size, lift));
            }
            Shape::Frost => frost(part, &target, over.rows, wire.seed, SKIN + raise, &mut quads),
            // Round the neck, which is no part of the body's box: on its front and back alone.
            Shape::Wrap if target.rows == Rows::Collar => {
                for facing in [Facing::Front, Facing::Back] {
                    facing.grid(part).strip(Strip { x: 2.0, w: 4.0, y: band[0], h: band[1], ends: [0.0, 1.0], edge: [0.0, 1.0], from: 0.0 }, wrapped, &mut quads);
                }
            }
            Shape::Wrap => {
                round(wrap, band, [0.0, 1.0], [0.0, 1.0], 0.0, wrapped, &mut quads);
                if padded {
                    let at = [laid.place.at[0] - 1.0, laid.place.at[1]];
                    out.push(Mark { sprite: "pad".to_owned(), quads: laid.grid.decal(at, PAD, wrapped + STEP / 2.0).into_iter().collect() });
                }
            }
            // The wrap of a hand goes round the cuff, on a slim arm further out than the hand.
            Shape::Stain => {
                let out = laid.place.facing.grid(wrap).above(&laid.grid);
                quads.extend(laid.grid.decal(laid.place.at, target.size.canvas(), wrapped + out + STEP * 0.75));
            }
        }
        out.push(Mark { sprite: layer.sprite, quads });
    }
    out.retain(|mark| !mark.quads.is_empty());
    out
}

fn visible_wounds<'a>(wounds: &'a [u16], sig: &'a LimbSig) -> impl Iterator<Item = WoundWire> + 'a {
    wounds.iter().take(MAX_WOUNDS).filter_map(|raw| WoundWire::decode(*raw)).filter(|wire| {
        target(wire.part).slots.iter().all(|&slot| sig.0[slot] == LimbState::Natural)
    })
}

/// The wounds to draw with their numbers, infections first; without gore a bleeding wound is all bandage and hides its own.
fn drawn_wounds(wounds: &[u16], sig: &LimbSig, gore: bool) -> Vec<(usize, WoundWire)> {
    let all: Vec<_> = visible_wounds(wounds, sig).collect();
    let wrapped = |hue: &WoundWire| !gore && all.iter().any(|w| w.kind == WireKind::Bleeding && (w.part, w.seed) == (hue.part, hue.seed));
    let mut drawn: Vec<_> = all.iter().copied().enumerate().filter(|(_, wire)| wire.kind != WireKind::Infection || !wrapped(wire)).collect();
    drawn.sort_by_key(|(_, wire)| wire.kind != WireKind::Infection);
    drawn
}

fn draw_pass(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, dressed: &Dressed<'_>, sig: &LimbSig, gore: bool, tint: u32, pass: Pass) {
    for (order, wire) in drawn_wounds(dressed.wounds, sig, gore) {
        let Some(part) = root.get_child(target(wire.part).model).filter(|part| part.visible) else { continue };
        let Some(bounds) = part_box(part) else { continue };
        let marks = marks(bounds, wire, dressed, gore, pass, order);
        if marks.is_empty() {
            continue;
        }
        draw.push();
        draw.translate([part.x / 16.0, part.y / 16.0, part.z / 16.0]);
        draw.rotate_about([0.0, 0.0, 1.0], part.z_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], part.y_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], part.x_rot.to_degrees(), [0.0; 3]);
        for mark in marks {
            draw.model_part(&sheet(mark.quads), &wound_layers::texture_id(&mark.sprite), tint);
        }
        draw.pop();
    }
}

pub(super) fn skin(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, dressed: &Dressed<'_>, sig: &LimbSig, gore: bool, tint: u32) {
    draw_pass(draw, root, dressed, sig, gore, tint, Pass::Skin);
}

pub(super) fn clothing(draw: &mut dyn BlockEntityDrawContext, root: &ModelPart, dressed: &Dressed<'_>, sig: &LimbSig, gore: bool, tint: u32) {
    draw_pass(draw, root, dressed, sig, gore, tint, Pass::Clothing);
}

const DRIP_INTERVAL: Duration = Duration::from_secs(1);
const SAMPLE_LIFETIME: Duration = Duration::from_millis(250);
const CACHE_LIFETIME: Duration = Duration::from_secs(30);
const DRIP_CAP: usize = 256;

struct Sample { at: [f64; 3], seen: Instant, bleed: u8 }

fn drip_interval(bleed: u8) -> Duration {
    let interval_ms = 255_000 / u64::from(bleed.max(1));
    Duration::from_millis(interval_ms.min(10_000))
}

#[derive(Default)]
struct Drips { pending: HashMap<u32, Sample>, last: HashMap<u32, Instant> }

impl Drips {
    fn note(&mut self, id: u32, at: [f64; 3], bleed: u8, now: Instant) {
        self.pending.retain(|_, sample| now.saturating_duration_since(sample.seen) <= SAMPLE_LIFETIME);
        if bleed == 0 || at.iter().any(|v| !v.is_finite()) || (self.pending.len() >= DRIP_CAP && !self.pending.contains_key(&id)) { return; }
        self.pending.insert(id, Sample { at, seen: now, bleed });
    }
    fn drain(&mut self, now: Instant) -> Vec<[f64; 3]> {
        self.last.retain(|_, last| now.saturating_duration_since(*last) <= CACHE_LIFETIME);
        let pending = std::mem::take(&mut self.pending);
        let mut result = Vec::new();
        for (id, sample) in pending {
            if now.saturating_duration_since(sample.seen) > SAMPLE_LIFETIME { continue; }
            if self.last.get(&id).is_some_and(|last| now.saturating_duration_since(*last) < drip_interval(sample.bleed)) { continue; }
            if self.last.len() >= DRIP_CAP && !self.last.contains_key(&id) { continue; }
            self.last.insert(id, now);
            result.push(sample.at);
        }
        result
    }
}

static DRIPS: Mutex<Option<Drips>> = Mutex::new(None);

fn rotate_x(p: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}
fn rotate_y(p: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}
fn rotate_z(p: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

/// How a body stands: its drawn scale, how far it is let down and where a blow moves it (left, up, forward), in blocks.
#[derive(Clone, Copy)]
pub(super) struct Stance { pub scale: [f32; 3], pub drop: f32, pub shift: [f32; 3], pub lying: bool }

fn world_point(entity: [f64; 3], yaw: f32, part: &ModelPart, local: [f32; 3], stance: Stance) -> [f64; 3] {
    let mut p = local.map(|v| f64::from(v) / 16.0);
    p = rotate_x(p, f64::from(part.x_rot));
    p = rotate_y(p, f64::from(part.y_rot));
    p = rotate_z(p, f64::from(part.z_rot));
    p[0] += f64::from(part.x) / 16.0;
    p[1] += f64::from(part.y) / 16.0 - 1.501;
    p[2] += f64::from(part.z) / 16.0;
    let [x, y, z] = stance.scale.map(f64::from);
    let [left, up, forward] = stance.shift.map(f64::from);
    p = [p[0] * x + left, -p[1] * y - f64::from(stance.drop) + up, -p[2] * z + forward];
    p = rotate_y(p, -f64::from(yaw).to_radians());
    [entity[0] + p[0], entity[1] + p[1], entity[2] + p[2]]
}

fn drip_eligible(wire: WoundWire, gore: bool, visible: bool, armour: bool) -> bool {
    gore && visible && !armour && wire.kind == WireKind::Bleeding && !wire.tended
}

/// The point of its part a bleeding wound drips from: under the lowest texel of its run that shows.
fn drip_point(laid: &Laid, wire: WoundWire, size: Size) -> Option<[f32; 3]> {
    let surface = if laid.cloth { Surface::Clothing } else { Surface::Skin };
    let run = wound_layers::layers(visual(wire, size), true).into_iter().find(|l| l.shape == Shape::Run && l.surface == surface)?;
    Some(laid.grid.point(wound_layers::drip(&run.sprite, laid.place.at, laid.grid.size, false, |_| true)?, laid.lift))
}

/// Where the body's worst open wound drips from, if any does.
pub(super) fn note_drip(entity: &EntityRenderState, root: &ModelPart, dressed: &Dressed<'_>, sig: &LimbSig, gore: bool, stance: Stance) {
    if let Ok(mut guard) = DRIPS.lock() { if let Some(drips) = guard.as_mut() { drips.pending.remove(&entity.id); } }
    let Some(living) = entity.living.as_ref().filter(|l| gore && l.body_rot.is_finite()) else { return };
    for wire in visible_wounds(dressed.wounds, sig) {
        let target = target(wire.part);
        let Some(part) = root.get_child(target.model) else { continue };
        if !drip_eligible(wire, gore, part.visible, armoured(dressed, &target)) { continue; }
        let Some(laid) = part_box(part).and_then(|bounds| lay(bounds, &target, wire, dressed)) else { continue };
        let at = if stance.lying {
            [entity.position[0], entity.position[1] + 0.15, entity.position[2]]
        } else {
            let Some(from) = drip_point(&laid, wire, target.size) else { continue };
            world_point(entity.position, living.body_rot, part, from, stance)
        };
        if let Ok(mut guard) = DRIPS.lock() { guard.get_or_insert_with(Drips::default).note(entity.id, at, dressed.bleed, Instant::now()); }
        break;
    }
}

/// A mob's drip, throttled with the colonists'; a `bleed` of 0 drips nothing.
pub(super) fn note_mob_drip(id: u32, at: [f64; 3], bleed: u8) {
    if let Ok(mut guard) = DRIPS.lock() { guard.get_or_insert_with(Drips::default).note(id, at, bleed, Instant::now()); }
}

pub(super) fn take_drips(gore: bool) -> Vec<[f64; 3]> {
    let Ok(mut guard) = DRIPS.lock() else { return Vec::new() };
    let drips = guard.get_or_insert_with(Drips::default);
    if !gore { drips.pending.clear(); return Vec::new(); }
    drips.drain(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::citizens::SCALE;

    const PARTS: [VisiblePart; 21] = {
        use VisiblePart::*;
        [Head, Torso, LeftArm, RightArm, LeftHand, RightHand, LeftLeg, RightLeg, LeftFoot, RightFoot, LeftEye, RightEye, LeftEar, RightEar, Jaw, Nose, LeftFinger, RightFinger, LeftToe, RightToe, Neck]
    };
    const STANDING: Stance = Stance { scale: [SCALE; 3], drop: 0.0, shift: [0.0; 3], lying: false };

    fn wound(part: VisiblePart, kind: WireKind, seed: u8) -> WoundWire {
        WoundWire { part, kind, severe: false, tended: false, seed }
    }

    /// The baked boxes a part comes in: full and slim arms, and limbs that end in a stump.
    fn boxes(part: VisiblePart) -> Vec<PartBox> {
        let one = |min, max| PartBox { min, max };
        let target = target(part);
        let mut all = match target.model {
            "head" => vec![one([-4.0, -8.0, -4.0], [4.0, 0.0, 4.0])],
            "body" => vec![one([-4.0, 0.0, -2.0], [4.0, 12.0, 2.0])],
            "left_arm" => vec![one([-1.0, -2.0, -2.0], [3.0, 10.0, 2.0]), one([-1.0, -2.0, -2.0], [2.0, 10.0, 2.0])],
            "right_arm" => vec![one([-3.0, -2.0, -2.0], [1.0, 10.0, 2.0]), one([-2.0, -2.0, -2.0], [1.0, 10.0, 2.0])],
            _ => vec![one([-2.0, 0.0, -2.0], [2.0, 12.0, 2.0])],
        };
        if target.rows == Rows::Upper {
            let stump = all[0];
            all.push(PartBox { max: [stump.max[0], stump.max[1] - 3.0, stump.max[2]], ..stump });
        }
        all
    }

    fn wearing(kinds: &[GarmentKind]) -> Vec<WornGarment> {
        kinds.iter().map(|kind| WornGarment { kind: GarmentKind::ALL.iter().position(|k| k == kind).unwrap() as u8, ..Default::default() }).collect()
    }

    fn drawn(part: PartBox, wire: WoundWire, dressed: &Dressed<'_>, gore: bool) -> Vec<Mark> {
        let mut all = marks(part, wire, dressed, gore, Pass::Skin, 0);
        all.extend(marks(part, wire, dressed, gore, Pass::Clothing, 0));
        all
    }

    fn sprites(marks: &[Mark]) -> Vec<&str> {
        marks.iter().map(|m| m.sprite.as_str()).collect()
    }

    fn span(mark: &Mark, axis: usize) -> [f32; 2] {
        mark.quads.iter().flat_map(|q| q.vertices).fold([f32::MAX, f32::MIN], |[lo, hi], v| [lo.min(v.pos[axis]), hi.max(v.pos[axis])])
    }

    fn arm(slim: bool) -> ModelPart {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        mesh.add_or_replace_child(root, "left_arm", CubeListBuilder::create().add_box([-1.0, -2.0, -2.0], [if slim { 3.0 } else { 4.0 }, 12.0, 4.0]), PartPose::offset(5.0, 2.0, 0.0));
        LayerDefinition::create(mesh, 64, 64).bake_root()
    }

    #[test]
    fn every_wound_takes_whole_texels_of_its_own_part() {
        for part in PARTS {
            let target = target(part);
            let [w, h] = target.size.canvas();
            for bounds in boxes(part) {
                for female in [false, true] {
                    for seed in 0..16 {
                        let Place { facing, at: [x, y] } = place(bounds, &target, wound(part, WireKind::Cut, seed), female).unwrap();
                        let [width, height] = facing.grid(bounds).size;
                        assert_eq!((x.fract(), y.fract()), (0.0, 0.0));
                        let [top, bottom] = target.rows.of(height);
                        assert!(x >= 0.0 && x + w <= width && y >= top && y + h <= bottom, "{part:?} {seed} {facing:?} {x} {y}");
                        if female && part == VisiblePart::Torso && facing == Facing::Front {
                            assert!(y >= CHEST);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn seeds_give_sixteen_places_over_a_torso_or_a_limb() {
        use VisiblePart::*;
        for part in [Torso, LeftArm, RightArm, LeftLeg, RightLeg] {
            let target = target(part);
            for bounds in boxes(part) {
                let places: Vec<_> = (0..16).map(|seed| place(bounds, &target, wound(part, WireKind::Cut, seed), false).unwrap()).collect();
                assert!(places.iter().enumerate().all(|(i, a)| !places[..i].contains(a)), "{part:?}");
                let Spot::Spread(faces) = target.spot else { panic!("{part:?} is not spread") };
                assert!(faces.iter().all(|f| places.iter().any(|p| p.facing == *f)), "{part:?}");
                let rows = places.iter().map(|p| p.at[1]).fold([f32::MAX, f32::MIN], |[lo, hi], y| [lo.min(y), hi.max(y)]);
                assert!(rows[1] - rows[0] >= 4.0, "{part:?} {rows:?}");
            }
        }
        for n in 1..200 {
            let mut seen: Vec<_> = (0..n).map(|i| i * stride(n) % n).collect();
            seen.sort_unstable();
            assert_eq!(seen, (0..n).collect::<Vec<_>>());
        }
    }

    #[test]
    fn face_wounds_sit_on_their_feature_and_ears_on_the_side() {
        use VisiblePart::*;
        let head = boxes(Head)[0];
        for (part, facing, at) in [(RightEye, Facing::Front, [1.0, 4.0]), (LeftEye, Facing::Front, [5.0, 4.0]), (Nose, Facing::Front, [3.0, 5.0]), (RightEar, Facing::West, [4.0, 4.0]), (LeftEar, Facing::East, [2.0, 4.0])] {
            for seed in 0..16 {
                assert_eq!(place(head, &target(part), wound(part, WireKind::Cut, seed), false), Some(Place { facing, at }));
            }
        }
        // A left eye is on the left half of the model, which looks along -z.
        let mark = &drawn(head, wound(LeftEye, WireKind::Cut, 0), &Dressed::default(), true)[0];
        assert_eq!(span(mark, 0), [1.0, 3.0]);
        assert!(span(mark, 2)[0] < -4.0);
        assert!(drawn(head, wound(LeftEar, WireKind::Frostbite, 0), &Dressed::default(), true)[0].quads.iter().all(|q| q.normal == [1.0, 0.0, 0.0]));
    }

    #[test]
    fn frostbite_colours_the_whole_of_its_part_and_nothing_else() {
        use VisiblePart::*;
        let bare = Dressed::default();
        for part in PARTS {
            for (severe, sprite) in [(false, "frost_mild"), (true, "frost_severe")] {
                for gore in [false, true] {
                    let marks = drawn(boxes(part)[0], WoundWire { severe, ..wound(part, WireKind::Frostbite, 3) }, &bare, gore);
                    assert_eq!(sprites(&marks), [sprite], "{part:?}");
                }
            }
        }
        let rows = |part| span(&drawn(boxes(part)[0], wound(part, WireKind::Frostbite, 0), &bare, true)[0], 1);
        let near = |a: [f32; 2], b: [f32; 2]| assert!((a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1, "{a:?} {b:?}");
        near(rows(LeftHand), [7.0, 10.0]);
        near(rows(LeftFinger), [9.0, 10.0]);
        near(rows(RightFoot), [9.0, 12.0]);
        near(rows(RightToe), [11.0, 12.0]);
        near(rows(LeftArm), [1.0, 7.0]);
        near(rows(Nose), [-3.0, -2.0]);
        near(rows(Neck), [0.0, 1.0]);
        let hand = &drawn(boxes(LeftHand)[0], wound(LeftHand, WireKind::Frostbite, 0), &bare, true)[0];
        for normal in [[0.0, 0.0, -1.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            assert!(hand.quads.iter().any(|q| q.normal == normal), "{normal:?}");
        }
    }

    #[test]
    fn sleeves_hide_frostbite_down_to_the_cuff() {
        use VisiblePart::*;
        let garments = wearing(&[GarmentKind::Shirt]);
        let dressed = Dressed { garments: &garments, ..Default::default() };
        assert!(drawn(boxes(LeftArm)[0], wound(LeftArm, WireKind::Frostbite, 0), &dressed, true).is_empty());
        let hand = drawn(boxes(LeftHand)[0], wound(LeftHand, WireKind::Frostbite, 0), &dressed, true);
        assert!((span(&hand[0], 1)[0] - 8.0).abs() < 0.1);
        assert_eq!(drawn(boxes(LeftFinger)[0], wound(LeftFinger, WireKind::Frostbite, 0), &dressed, true).len(), 1);
    }

    #[test]
    fn cuts_and_burns_mark_the_cloth_they_went_through() {
        use VisiblePart::*;
        let garments = wearing(&[GarmentKind::Shirt]);
        let dressed = Dressed { garments: &garments, ..Default::default() };
        for seed in 0..16 {
            for (kind, skin, cloth) in [(WireKind::Cut, "cut_skin", "cut_cloth"), (WireKind::Burn, "burn_skin", "burn_cloth"), (WireKind::Bleeding, "bleed_skin", "bleed_cloth")] {
                let bounds = boxes(LeftArm)[1];
                let bare = drawn(bounds, wound(LeftArm, kind, seed), &Dressed::default(), true);
                let shirt = drawn(bounds, wound(LeftArm, kind, seed), &dressed, true);
                assert!(bare.len() == 1 && bare[0].sprite.starts_with(skin), "{:?}", sprites(&bare));
                assert!(shirt.len() == 1 && shirt[0].sprite.starts_with(cloth), "{:?}", sprites(&shirt));
            }
        }
        // The shirt ends above the fingers and does not reach the legs.
        for part in [LeftFinger, LeftLeg] {
            assert!(drawn(boxes(part)[0], wound(part, WireKind::Cut, 2), &dressed, true)[0].sprite.starts_with("cut_skin"));
        }
        let painted = Dressed { painted: true, ..Default::default() };
        assert!(drawn(boxes(Torso)[0], wound(Torso, WireKind::Cut, 1), &painted, true)[0].sprite.starts_with("cut_cloth"));
        assert!(drawn(boxes(Head)[0], wound(Head, WireKind::Cut, 1), &painted, true)[0].sprite.starts_with("cut_skin"));
    }

    #[test]
    fn marks_lie_just_outside_the_cloth_also_on_slim_arms() {
        use VisiblePart::*;
        for (kind, grow) in [(GarmentKind::Shirt, 0.4), (GarmentKind::Parka, 0.65)] {
            let garments = wearing(&[kind]);
            let dressed = Dressed { garments: &garments, ..Default::default() };
            for seed in 0..16 {
                let wire = wound(LeftArm, WireKind::Cut, seed);
                let mark = &drawn(boxes(LeftArm)[1], wire, &dressed, true)[0];
                let (axis, surface) = match lay(boxes(LeftArm)[1], &target(LeftArm), wire, &dressed).unwrap().place.facing {
                    Facing::Front => (2, -2.0 - grow),
                    Facing::Back => (2, 2.0 + grow),
                    _ => (0, 3.0 + grow),
                };
                let [at, _] = span(mark, axis);
                assert!(at.abs() > f32::abs(surface) && at.abs() < f32::abs(surface) + 0.1, "{seed} {at} {surface}");
            }
        }
    }

    #[test]
    fn a_bandage_goes_round_the_limb_over_the_wound() {
        use VisiblePart::*;
        for (part, height) in [(LeftArm, 4.0), (RightLeg, 4.0), (Torso, 6.0), (LeftHand, 3.0), (RightToe, 2.0)] {
            for seed in 0..16 {
                let wire = WoundWire { severe: true, tended: true, ..wound(part, WireKind::Cut, seed) };
                let bounds = boxes(part)[0];
                let marks = drawn(bounds, wire, &Dressed::default(), true);
                assert_eq!(marks[0].sprite, "bandage");
                assert!(marks[1].sprite.starts_with("stain"));
                let normals = marks[0].quads.iter().map(|q| q.normal.map(|n| n as i32)).collect::<std::collections::BTreeSet<_>>();
                assert_eq!(normals.len(), 4);
                let ([top, bottom], [from, to]) = (span(&marks[0], 1), span(&marks[1], 1));
                assert!((bottom - top - height).abs() < 1e-4 && from >= top - 1e-4 && to <= bottom + 1e-4, "{part:?} {seed}");
                let at = place(bounds, &target(part), wire, false).unwrap().at[1] + bounds.min[1];
                assert!(at < bottom && at + target(part).size.canvas()[1] > top, "{part:?} {seed}: the band is over the wound");
            }
        }
    }

    #[test]
    fn a_stain_is_where_the_wound_was_and_on_the_bandage() {
        for part in PARTS {
            let bounds = boxes(part)[0];
            for female in [false, true] {
                let bare = Dressed { female, ..Default::default() };
                for seed in 0..16 {
                    let cut = wound(part, WireKind::Cut, seed);
                    let was = drawn(bounds, cut, &bare, true);
                    let marks = drawn(bounds, WoundWire { severe: true, tended: true, ..cut }, &bare, true);
                    let stain = marks.iter().find(|m| m.sprite.starts_with("stain")).unwrap();
                    assert_eq!(stain.quads[0].normal, was[0].quads[0].normal);
                    for axis in (0..3).filter(|&a| was[0].quads[0].normal[a] == 0.0) {
                        assert_eq!(span(stain, axis), span(&was[0], axis), "{part:?} {seed} female {female}");
                        // On one of the bandage's pieces: the wrap or the pad.
                        let covers = |m: &Mark| {
                            let same: Vec<_> = m.quads.iter().filter(|q| q.normal == stain.quads[0].normal).cloned().collect();
                            if same.is_empty() { return false; }
                            let ([a, b], [c, d]) = (span(stain, axis), span(&Mark { sprite: String::new(), quads: same }, axis));
                            c <= a + 0.01 && d >= b - 0.01
                        };
                        assert!(marks.iter().filter(|m| m.sprite == "bandage" || m.sprite == "pad").any(covers), "{part:?} {seed} female {female}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_stain_lies_on_the_wrap_that_goes_round_a_wide_sleeve() {
        use VisiblePart::*;
        let mut past = 0;
        for kind in GarmentKind::ALL {
            let garments = wearing(&[kind]);
            let dressed = Dressed { garments: &garments, ..Default::default() };
            for part in [LeftArm, RightArm, LeftHand, RightHand] {
                for (bounds, seed) in boxes(part).into_iter().flat_map(|bounds| (0..16).map(move |seed| (bounds, seed))) {
                    let wire = WoundWire { severe: true, tended: true, ..wound(part, WireKind::Cut, seed) };
                    let marks = drawn(bounds, wire, &dressed, true);
                    let [stain, wrap] = ["stain", "bandage"].map(|name| marks.iter().find(|m| m.sprite.starts_with(name)).unwrap());
                    let normal = stain.quads[0].normal;
                    let axis = (0..3).find(|&i| normal[i] != 0.0).unwrap();
                    let under = wrap.quads.iter().find(|q| q.normal == normal).unwrap();
                    let out = (stain.quads[0].vertices[0].pos[axis] - under.vertices[0].pos[axis]) * normal[axis];
                    assert!(out > 0.0 && out < STEP, "{kind:?} {part:?} {seed}: {out}");
                    past += usize::from(axis == 0 && sleeve(bounds, target(part).model) != bounds && !lay(bounds, &target(part), wire, &dressed).unwrap().cloth);
                }
            }
        }
        assert!(past > 0, "a bare hand under the wrap of its cuff");
    }

    #[test]
    fn a_neck_wound_sits_on_the_collar_and_its_bandage_leaves_the_shoulders_free() {
        let part = VisiblePart::Neck;
        for seed in 0..16 {
            let wire = WoundWire { tended: true, ..wound(part, WireKind::Cut, seed) };
            let cut = &drawn(boxes(part)[0], WoundWire { tended: false, ..wire }, &Dressed::default(), true)[0];
            assert!(span(cut, 1) == [0.0, 2.0] && span(cut, 0)[0] >= -2.0 && span(cut, 0)[1] <= 2.0, "{seed}");
            let wrap = &drawn(boxes(part)[0], wire, &Dressed::default(), true)[0];
            assert_eq!((wrap.sprite.as_str(), span(wrap, 0), span(wrap, 1)), ("bandage", [-2.0, 2.0], [0.0, 2.0]));
        }
    }

    #[test]
    fn without_gore_the_infection_of_a_bleeding_wound_is_under_its_bandage() {
        use VisiblePart::*;
        let hue = |part, seed| WoundWire { kind: WireKind::Infection, severe: true, ..wound(part, WireKind::Cut, seed) };
        let wounds = [wound(Torso, WireKind::Bleeding, 1), wound(Torso, WireKind::Cut, 2), hue(Torso, 1), hue(Torso, 2), hue(LeftArm, 1)].map(WoundWire::encode);
        let kinds = |gore| drawn_wounds(&wounds, &LimbSig::default(), gore).into_iter().map(|(order, w)| (order, w.kind, w.part, w.seed)).collect::<Vec<_>>();
        use WireKind::{Bleeding, Cut, Infection};
        assert_eq!(kinds(true), [(2, Infection, Torso, 1), (3, Infection, Torso, 2), (4, Infection, LeftArm, 1), (0, Bleeding, Torso, 1), (1, Cut, Torso, 2)]);
        assert_eq!(kinds(false), [(3, Infection, Torso, 2), (4, Infection, LeftArm, 1), (0, Bleeding, Torso, 1), (1, Cut, Torso, 2)]);
    }

    #[test]
    fn a_drop_leaves_the_run_that_shows_and_follows_a_step() {
        use VisiblePart::*;
        let from = |part, seed, dressed: &Dressed<'_>| {
            let wire = wound(part, WireKind::Bleeding, seed);
            let laid = lay(boxes(part)[0], &target(part), wire, dressed).unwrap();
            (laid, drip_point(&laid, wire, target(part).size).unwrap())
        };
        // The run of this one is in column 4 down to row 8 of the front.
        let (laid, at) = from(Torso, 1, &Dressed::default());
        assert_eq!((laid.place, at[0], at[1]), (Place { facing: Facing::Front, at: [0.0, 0.0] }, 0.5, 9.0));
        let painted = Dressed { painted: true, ..Default::default() };
        for part in PARTS {
            for seed in 0..16 {
                for dressed in [&Dressed::default(), &painted] {
                    let (laid, at) = from(part, seed, dressed);
                    let mark = &drawn(boxes(part)[0], wound(part, WireKind::Bleeding, seed), dressed, true)[0];
                    for axis in (0..3).filter(|&a| a != laid.grid.axis) {
                        let [low, high] = span(mark, axis);
                        assert!(at[axis] >= low && at[axis] <= high + 1e-4, "{part:?} {seed}");
                    }
                }
            }
        }
        let model = arm(false);
        let part = model.get_child("left_arm").unwrap();
        for (yaw, step) in [(0.0, [0.16, 0.0, -0.1]), (90.0, [0.1, 0.0, 0.16])] {
            let still = world_point([10.0, 20.0, 30.0], yaw, part, [0.0; 3], STANDING);
            let moved = world_point([10.0, 20.0, 30.0], yaw, part, [0.0; 3], Stance { shift: [0.16, 0.0, -0.1], ..STANDING });
            for i in 0..3 {
                assert!((moved[i] - still[i] - step[i]).abs() < 1e-6, "{yaw} {still:?} {moved:?}");
            }
        }
    }

    #[test]
    fn a_head_bandage_leaves_the_eyes_free_and_pads_a_face_wound() {
        use VisiblePart::*;
        let head = boxes(Head)[0];
        for part in [Head, LeftEye, RightEye, LeftEar, RightEar, Jaw, Nose] {
            for seed in 0..16 {
                let wire = WoundWire { tended: true, ..wound(part, WireKind::Cut, seed) };
                let marks = drawn(head, wire, &Dressed::default(), true);
                let band = marks.iter().find(|m| m.sprite == "bandage").unwrap();
                assert!(span(band, 1)[1] <= -4.0, "above row 4, where the eyes are");
                let above = part == Head && place(head, &target(part), wire, false).unwrap().at[1] == HEADBAND[0];
                assert_eq!(marks.iter().any(|m| m.sprite == "pad"), !above, "{part:?} {seed}");
            }
        }
    }

    #[test]
    fn an_infection_surrounds_its_wound() {
        for part in PARTS {
            let bounds = boxes(part)[0];
            for seed in 0..16 {
                let source = wound(part, WireKind::Cut, seed);
                let halo = WoundWire { kind: WireKind::Infection, severe: true, ..source };
                assert_eq!(place(bounds, &target(part), source, false), place(bounds, &target(part), halo, false));
                let (cut, hue) = (drawn(bounds, source, &Dressed::default(), true), drawn(bounds, halo, &Dressed::default(), true));
                assert!(hue[0].sprite.starts_with("infection_severe"));
                for axis in 0..3 {
                    let ([a, b], [c, d]) = (span(&cut[0], axis), span(&hue[0], axis));
                    assert!(c <= a + 0.02 && d >= b - 0.02, "{part:?} {seed}");
                }
            }
        }
    }

    #[test]
    fn wounds_of_one_body_never_share_a_plane() {
        let part = VisiblePart::RightEye;
        let depth = |kind, order| span(&marks(boxes(part)[0], wound(part, kind, 0), &Dressed::default(), true, Pass::Skin, order)[0], 2)[0];
        let mut depths = vec![depth(WireKind::Infection, 3)];
        depths.extend((0..MAX_WOUNDS).map(|order| depth(WireKind::Cut, order)));
        assert!(depths.windows(2).all(|d| d[1] < d[0] - 0.005), "{depths:?}");
    }

    #[test]
    fn surfaces_respect_coverage_and_draw_order() {
        assert!(allowed(Surface::Skin, Pass::Skin, false, false));
        assert!(!allowed(Surface::Skin, Pass::Skin, true, false));
        assert!(!allowed(Surface::Skin, Pass::Skin, false, true));
        assert!(!allowed(Surface::Clothing, Pass::Clothing, false, false));
        assert!(allowed(Surface::Clothing, Pass::Clothing, true, false));
        assert!(allowed(Surface::Both, Pass::Clothing, false, false));
        assert!(!allowed(Surface::Both, Pass::Skin, false, false));
    }

    #[test]
    fn drips_require_a_visible_untended_bleeding_wound() {
        let bleeding = wound(VisiblePart::LeftArm, WireKind::Bleeding, 0);
        assert!(drip_eligible(bleeding, true, true, false));
        assert!(!drip_eligible(bleeding, false, true, false));
        assert!(!drip_eligible(bleeding, true, false, false));
        assert!(!drip_eligible(bleeding, true, true, true));
        assert!(!drip_eligible(WoundWire { tended: true, ..bleeding }, true, true, false));
        assert!(!drip_eligible(WoundWire { kind: WireKind::Cut, ..bleeding }, true, true, false));
    }
    #[test]
    fn drip_throttle_is_per_colonist_and_prunes_stale_entries() {
        let mut drips = Drips::default();
        let now = Instant::now();
        drips.note(1, [1.0, 2.0, 3.0], 255, now);
        drips.note(1, [4.0, 5.0, 6.0], 255, now);
        drips.note(2, [7.0, 8.0, 9.0], 255, now);
        assert_eq!(drips.drain(now).len(), 2);
        drips.note(1, [0.0; 3], 255, now);
        assert!(drips.drain(now).is_empty());
        let later = now + DRIP_INTERVAL;
        drips.note(1, [0.0; 3], 255, later);
        assert_eq!(drips.drain(later).len(), 1);
        drips.note(3, [0.0; 3], 255, later);
        assert!(drips.drain(later + CACHE_LIFETIME + DRIP_INTERVAL).is_empty());
        assert!(drips.last.is_empty());
    }
    #[test]
    fn drip_cadence_tracks_current_bleed_and_stops_at_zero() {
        let mut drips = Drips::default();
        let now = Instant::now();
        drips.note(1, [0.0; 3], 26, now);
        assert_eq!(drips.drain(now).len(), 1);
        let later = now + Duration::from_secs(1);
        drips.note(1, [0.0; 3], 26, later);
        assert!(drips.drain(later).is_empty());
        drips.note(1, [0.0; 3], 255, later);
        assert_eq!(drips.drain(later).len(), 1);
        drips.note(1, [0.0; 3], 0, later + Duration::from_secs(10));
        assert!(drips.drain(later + Duration::from_secs(10)).is_empty());
        assert_eq!(drip_interval(1), Duration::from_secs(10));
        assert_eq!(drip_interval(255), Duration::from_secs(1));
    }
    #[test]
    fn world_point_tracks_part_rotation_and_body_yaw() {
        let mut model = arm(true);
        let part = model.get_child_mut("left_arm").unwrap();
        [part.x, part.y, part.z] = [0.0; 3];
        part.x_rot = std::f32::consts::FRAC_PI_2;
        let a = world_point([10.0, 20.0, 30.0], 0.0, part, [0.0, 16.0, 0.0], STANDING);
        let b = world_point([10.0, 20.0, 30.0], 90.0, part, [0.0, 16.0, 0.0], STANDING);
        assert!((a[2] - (30.0 - f64::from(SCALE))).abs() < 1e-5);
        assert!((b[0] - (10.0 + f64::from(SCALE))).abs() < 1e-5);
        assert!((b[2] - 30.0).abs() < 1e-5);
        let let_down = world_point([10.0, 20.0, 30.0], 0.0, part, [0.0, 16.0, 0.0], Stance { drop: 0.25, ..STANDING });
        assert!((a[1] - let_down[1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn slim_arms_are_measured_as_baked() {
        for (slim, right) in [(true, 2.0), (false, 3.0)] {
            let model = arm(slim);
            assert_eq!(part_box(model.get_child("left_arm").unwrap()), Some(PartBox { min: [-1.0, -2.0, -2.0], max: [right, 10.0, 2.0] }));
        }
    }

    #[test]
    fn malformed_excess_and_missing_parts_are_ignored() {
        use crate::core::body::{Kind, Side};
        let wire = wound(VisiblePart::LeftHand, WireKind::Cut, 3).encode();
        let mut input = vec![wire; MAX_WOUNDS + 1];
        input[0] = 31;
        assert_eq!(visible_wounds(&input, &LimbSig::default()).count(), MAX_WOUNDS - 1);
        let missing = LimbSig::default().with(Kind::Arm, Side::Left, LimbState::Missing);
        assert_eq!(visible_wounds(&input, &missing).count(), 0);
    }

    #[test]
    fn parts_follow_the_correct_limb_and_prosthetic_ancestors() {
        let hand = target(VisiblePart::LeftHand);
        assert_eq!(hand.model, "left_arm");
        assert_eq!(hand.slots, &[1, 3]);
        assert_eq!(target(VisiblePart::RightToe).slots, &[4, 6]);
        assert_eq!(target(VisiblePart::RightEye).model, "head");
    }
}
