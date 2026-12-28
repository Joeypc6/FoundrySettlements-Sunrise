//! The colonists drawn as MineColonies' citizens (models and textures by ldtteam, GPL-3.0, copied by
//! `tools/import_citizens.py`): a male or female model and texture for each job, posed like a player
//! (walk cycle, head turn, arms swinging), with the item in hand drawn in the right hand and worn
//! armour drawn over it.
//!
//! Armour follows each piece's equipment asset (`equippable.asset_id` to
//! `assets/<ns>/equipment/<name>.json`, its `humanoid` / `humanoid_leggings` layers), as vanilla's
//! `EquipmentLayerRenderer` does, so any mod's armour that declares an asset shows, dyed where its
//! layer is dyeable. A head item without an asset (a pumpkin, a skull) is drawn on the head.
//!
//! The villager body the colonist's template brings is hidden each frame (`hide_body`); the citizen
//! is drawn by a layer (`CitizenLayer`), so the name tag, shadow and hurt flash stay the game's. The
//! client can't read another entity's equipment, so the server sends each colonist's look and held
//! item (`sync`, a few times a second when something changed).

use super::state::with_state;
use super::action_poses::ActionPose;
use std::time::Instant;
use super::{lang, COLONIST, DIMENSION};
use mod_api::text::TextStyle;
use crate::core::apparel::Apparel;
use crate::core::body_look::{self, Len, LimbSig};
use crate::core::gore::GoreMode;
use crate::core::break_visual::{forced_pose, pose_rots, BreakVisual, INSPIRED};
use crate::core::garments::{self, Garment, GarmentKind, Material, Quality};
use crate::core::recreation::{Activity, Pose};
use mod_api::*;
use std::collections::HashMap;
use std::io::Read;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// One colonist's look, as the server sends it.
#[derive(Wire, Clone, Debug, PartialEq)]
pub struct Look {
    /// The entity's network id.
    pub id: u32,
    /// The work its model shows (`Work::name`, or `none`).
    pub job: String,
    pub female: bool,
    /// Texture variant (1-based) and skin suffix index.
    pub variant: u8,
    pub suffix: u8,
    /// The right-hand item id, empty for an empty hand.
    pub hand: String,
    pub main_stack: Option<ItemStack>,
    pub off_stack: Option<ItemStack>,
    pub head_stack: Option<ItemStack>,
    /// Worn armour, head to feet.
    pub armour: Vec<Worn>,
    /// At a job now (MineColonies' `RENDER_META_WORKING`): work gear shows.
    pub working: bool,
    /// What it carries, as MineColonies' render metadata (`pickaxe`, `torch`, `logs`, ...): the
    /// matching parts of its model show.
    pub meta: Vec<String>,
    /// Body pose (`core::recreation::Pose` as a number): sitting, lying, throwing.
    pub pose: u8,
    /// The activity it plays at its spot (`Activity::ALL` index + 1, 0 for none): its gestures.
    pub act: u8,
    pub action: u8,
    pub action_ticks: u16,
    /// AP0: the citizen model's own clothes (the job outfit) are worn over the underwear. False for
    /// a new colonist: the underwear-only body is drawn. The underwear itself is always drawn.
    pub outfit: bool,
    /// MB2: the mental break it is in (`BreakVisual::as_u8`, 0 for none): its pose, walk and eyes.
    pub brk: u8,
    /// AP1-AP3: the garments worn over the underwear, inner layer first; each is drawn as a layer
    /// over the body in the citizen's own style (under any armour).
    pub garments: Vec<WornGarment>,
    /// BN2: how the body shows (`body_look::encode`: a byte per limb/face slot, then the organ cues). Empty = all natural.
    pub limbs: Vec<u8>,
    /// Overhead mark: `0` none, `1` the rumour carrier's `"?"` (KIDNAP K7b), `2` the sword of the drafted (#192).
    pub mark: u8,
    /// Impaired side and severity packed into one byte.
    pub limp: u8,
    pub wounds: Vec<u16>,
    /// Current bleeding scaled from 0 (none) to 255 (fastest drip cadence).
    pub bleed: u8,
    /// How high the bed it sleeps in is, in quarter pixels; 0 when it is in none.
    pub bed: u8,
}

impl Look {
    fn dressed(&self) -> super::wound_render::Dressed<'_> {
        super::wound_render::Dressed { wounds: &self.wounds, bleed: self.bleed, female: self.female, garments: &self.garments, outfit: self.outfit, armour: &self.armour, painted: false }
    }
}

pub(super) fn encode_bleed(body: &crate::core::body::Body) -> u8 {
    let percent = body.bleed_rate() * 2400.0;
    if !percent.is_finite() || percent <= 0.0 { return 0; }
    ((percent / 50.0).clamp(0.1, 1.0) * 255.0).round() as u8
}

/// One worn garment, as the server sends it (indexes into `GarmentKind::ALL`, `Material::ALL` and
/// `Quality::ALL`).
#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct WornGarment {
    pub kind: u8,
    pub material: u8,
    pub quality: u8,
    /// Worn by someone who died: drawn darker and dirtier.
    pub tainted: bool,
}

/// One worn armour piece.
#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct Worn {
    /// 0 head, 1 chest, 2 legs, 3 feet.
    pub slot: u8,
    /// The item id.
    pub item: String,
    /// Its equipment asset (`minecraft:iron`), empty where it has none.
    pub asset: String,
    /// Its dye (`dyed_color`, 0xRRGGBB), -1 where undyed.
    pub color: i32,
}

/// Client: one layer of an equipment asset: its texture, whether it takes the dye, and the colour
/// when undyed (vanilla skips a dyeable layer that has neither).
#[derive(Clone, Debug)]
struct AssetLayer {
    sprite: String,
    dyeable: bool,
    undyed: Option<i32>,
}

/// Client: equipment assets read so far, by id: the humanoid layers and the leggings layers.
static ASSETS: Mutex<Option<HashMap<String, Option<(Vec<AssetLayer>, Vec<AssetLayer>)>>>> = Mutex::new(None);
/// Client: the armour models, as `HumanoidArmorModel` bakes them: head, chest, legs, feet.
static ARMOUR: Mutex<Option<HashMap<String, [ModelPart; 4]>>> = Mutex::new(None);
/// Client: whether gore is on (the player's option), as last read when a look arrived.
static GORE_ON: AtomicBool = AtomicBool::new(true);

pub(super) fn gore_on() -> bool {
    GORE_ON.load(Ordering::Relaxed)
}
/// Most limb signatures kept baked at once (armour, clothing and base models); the cache starts over beyond it.
const SIG_CACHE: usize = 64;

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct Looks {
    pub all: Vec<Look>,
}

const NET_LOOKS: &str = "foundry_settlements:looks";
static TOKEN: OnceLock<ToClient<Looks>> = OnceLock::new();

/// Client: a look as received, with the held stack (and a worn head item without an equipment
/// asset) made ready to draw.
#[derive(Clone)]
struct Seen {
    look: Look,
    hand: Option<ItemStack>,
    off: Option<ItemStack>,
    head: Option<ItemStack>,
    cue_at: Instant,
}

/// Client: the looks last received, by entity id.
static SEEN: Mutex<Option<HashMap<u32, Seen>>> = Mutex::new(None);
/// Client: baked models by `<job>_<sex>`.
static MODELS: Mutex<Option<HashMap<String, ModelPart>>> = Mutex::new(None);

/// The copied model data (see `tools/import_citizens.py`).
const DATA: &str = include_str!("citizen_models.json");

#[derive(serde::Deserialize)]
struct Data {
    variants: HashMap<String, u8>,
    suffixes: Vec<String>,
    models: HashMap<String, ModelDef>,
}

#[derive(serde::Deserialize)]
struct ModelDef {
    texture: [u32; 2],
    parts: Vec<PartDef>,
    /// MineColonies' `setupAnim` part visibility.
    #[serde(default)]
    rules: Vec<Rule>,
}

/// A part shown only while every flag holds (`[flag, negated]`).
#[derive(serde::Deserialize)]
struct Rule {
    path: Vec<String>,
    when: Vec<(String, bool)>,
}

/// Shows and hides the job parts as MineColonies' model does for this look.
fn apply_rules(key: &str, root: &mut ModelPart, look: &Look) {
    let Some(def) = data().models.get(key) else { return };
    let helmet = look.armour.iter().any(|w| w.slot == 0) || covers(&look.garments, garments::Coverage::HEAD);
    let flag = |f: &str| match f {
        "working" => look.working,
        "hat" => !helmet,
        "never" => false,
        _ => {
            if let Some(slot) = f.strip_prefix("wear_") {
                let i = ["head", "chest", "legs", "feet"].iter().position(|s| *s == slot).unwrap_or(9) as u8;
                look.armour.iter().any(|w| w.slot == i)
            } else if let Some(m) = f.strip_prefix("meta_") {
                look.meta.iter().any(|x| x == m)
            } else {
                false
            }
        }
    };
    for r in &def.rules {
        let shown = r.when.iter().all(|(f, neg)| flag(f) != *neg);
        let mut part = Some(&mut *root);
        for name in &r.path {
            part = part.and_then(|p| p.get_child_mut(name));
        }
        if let Some(p) = part {
            p.visible = shown;
        }
    }
    // Trousers over a skirt: the dress/skirt parts stand out far past any leggings box, so they
    // are hidden while legs armour is worn (the leggings then show instead of the skirt). The
    // underwear-only body has no skirt either.
    if !look.outfit || look.armour.iter().any(|w| w.slot == 2) || covers(&look.garments, garments::Coverage::LEGS) {
        if let Some(body) = root.get_child_mut("body") {
            for name in SKIRT_PARTS {
                if let Some(p) = body.get_child_mut(name) {
                    p.visible = false;
                }
            }
        }
    }
}

/// Body children that hang over the legs (female dress, cook skirt).
const SKIRT_PARTS: [&str; 2] = ["dress", "skirt"];

#[derive(serde::Deserialize)]
struct PartDef {
    name: String,
    parent: i32,
    pose: [f32; 6],
    cubes: Vec<CubeDef>,
}

#[derive(serde::Deserialize)]
struct CubeDef {
    uv: [i32; 2],
    origin: [f32; 3],
    size: [f32; 3],
    grow: [f32; 3],
    mirror: bool,
}

fn data() -> &'static Data {
    static PARSED: OnceLock<Data> = OnceLock::new();
    PARSED.get_or_init(|| ::serde_json::from_str(DATA).expect("citizen_models.json is generated valid"))
}

/// `HumanoidModel.createMesh(NONE, 0)` with the job model's parts added over it, as the citizen
/// models' `createMesh` does.
fn layer(def: &ModelDef, dims: &body_look::Dims) -> LayerDefinition {
    // BN2: a limb is drawn at its length (a missing hand ends the arm at the wrist); hidden ones are switched off after posing.
    let len = |l: Len| match l {
        Len::Px(n) => n as f32,
        Len::Hidden => body_look::FULL as f32,
    };
    let [ra, la, rl, ll] = [len(dims.arm[0]), len(dims.arm[1]), len(dims.leg[0]), len(dims.leg[1])];
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let boxed = |u, v, mirror| CubeListBuilder::create().tex_offs(u, v).set_mirror(mirror);
    mesh.add_or_replace_child(root, "head", boxed(0, 0, false).add_box([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0]), PartPose::ZERO);
    mesh.add_or_replace_child(root, "hat", boxed(32, 0, false).add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], CubeDeformation::new(0.5)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "body", boxed(16, 16, false).add_box([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0]), PartPose::ZERO);
    mesh.add_or_replace_child(root, "right_arm", boxed(40, 16, false).add_box([-3.0, -2.0, -2.0], [4.0, ra, 4.0]), PartPose::offset(-5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "left_arm", boxed(40, 16, true).add_box([-1.0, -2.0, -2.0], [4.0, la, 4.0]), PartPose::offset(5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "right_leg", boxed(0, 16, false).add_box([-2.0, 0.0, -2.0], [4.0, rl, 4.0]), PartPose::offset(-1.9, 12.0, 0.0));
    mesh.add_or_replace_child(root, "left_leg", boxed(0, 16, true).add_box([-2.0, 0.0, -2.0], [4.0, ll, 4.0]), PartPose::offset(1.9, 12.0, 0.0));
    let mut ids = Vec::with_capacity(def.parts.len());
    for p in &def.parts {
        let parent = if p.parent < 0 { root } else { ids[p.parent as usize] };
        let mut cubes = CubeListBuilder::create();
        for c in &p.cubes {
            cubes = cubes.tex_offs(c.uv[0], c.uv[1]).set_mirror(c.mirror).add_box_with(c.origin, c.size, CubeDeformation::xyz(c.grow[0], c.grow[1], c.grow[2]));
        }
        let [x, y, z, xr, yr, zr] = p.pose;
        ids.push(mesh.add_or_replace_child(parent, &p.name, cubes, PartPose::offset_and_rotation(x, y, z, xr, yr, zr)));
    }
    LayerDefinition::create(mesh, def.texture[0], def.texture[1])
}

#[cfg(test)]
fn bake(key: &str) -> Option<ModelPart> {
    bake_dims(key, &body_look::dims(&LimbSig::default()))
}

fn bake_dims(key: &str, dims: &body_look::Dims) -> Option<ModelPart> {
    let def = data().models.get(key)?;
    let mut root = layer(def, dims).bake_root();
    // The citizen models hide the hat layer (their head carries its own second skin).
    if let Some(hat) = root.get_child_mut("hat") {
        hat.visible = false;
    }
    Some(root)
}

/// `HumanoidModel.createMesh(deformation)` with the parts one armour slot shows, at 64x32.
#[cfg(test)]
fn armour_model(slot: usize) -> ModelPart {
    armour_model_for(slot, &LimbSig::default())
}

/// The armour model of one slot for a body: sleeves, leggings and boots as `body_look::armour_parts` lets them draw.
fn armour_model_for(slot: usize, sig: &LimbSig) -> ModelPart {
    let len = |name: &str| match body_look::part_len(sig, name) {
        Some(Len::Px(n)) => n as f32,
        _ => body_look::FULL as f32,
    };
    let [ra, la, rl, ll] = [len("right_arm"), len("left_arm"), len("right_leg"), len("left_leg")];
    // Leggings sit closer (the inner layer); helmets, chestplates and boots wear the outer one.
    let d = if slot == 2 { 0.5 } else { 1.0 };
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let boxed = |u, v, mirror| CubeListBuilder::create().tex_offs(u, v).set_mirror(mirror);
    let grow = CubeDeformation::new;
    mesh.add_or_replace_child(root, "head", boxed(0, 0, false).add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], grow(d)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "hat", boxed(32, 0, false).add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], grow(d + 0.5)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "body", boxed(16, 16, false).add_box_with([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], grow(d)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "right_arm", boxed(40, 16, false).add_box_with([-3.0, -2.0, -2.0], [4.0, ra, 4.0], grow(d)), PartPose::offset(-5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "left_arm", boxed(40, 16, true).add_box_with([-1.0, -2.0, -2.0], [4.0, la, 4.0], grow(d)), PartPose::offset(5.0, 2.0, 0.0));
    // Leggings sit just outside the citizen's own legs (grow 0.25); boots outside the leggings.
    let leg = if slot == 2 { d } else { d - 0.1 };
    mesh.add_or_replace_child(root, "right_leg", boxed(0, 16, false).add_box_with([-2.0, 0.0, -2.0], [4.0, rl, 4.0], grow(leg)), PartPose::offset(-1.9, 12.0, 0.0));
    mesh.add_or_replace_child(root, "left_leg", boxed(0, 16, true).add_box_with([-2.0, 0.0, -2.0], [4.0, ll, 4.0], grow(leg)), PartPose::offset(1.9, 12.0, 0.0));
    let mut model = LayerDefinition::create(mesh, 64, 32).bake_root();
    let shown = body_look::armour_parts(sig, slot.min(3));
    for name in ["head", "hat", "body", "right_arm", "left_arm", "right_leg", "left_leg"] {
        if let Some(p) = model.get_child_mut(name) {
            p.visible = shown.iter().any(|(n, _)| *n == name);
        }
    }
    model
}

// ------------------------------------------------------------------------------------ garments

/// The kind of a wire index.
fn kind_of(i: u8) -> Option<GarmentKind> {
    GarmentKind::ALL.get(i as usize).copied()
}

/// Whether any worn garment covers `part` (trousers and long coats cover the legs, hats the head).
pub(crate) fn covers(worn: &[WornGarment], part: garments::Coverage) -> bool {
    worn.iter().filter_map(|w| kind_of(w.kind)).any(|k| k.coverage().overlaps(part))
}

/// Server: the garments worn as the wire carries them, inner layer first (so each draws over the
/// ones under it): skin, middle, outer, headgear, then by kind.
pub(super) fn worn_garments(list: &[Garment]) -> Vec<WornGarment> {
    let index = |k: GarmentKind| GarmentKind::ALL.iter().position(|x| *x == k).unwrap_or(0);
    let mut sorted: Vec<&Garment> = list.iter().collect();
    sorted.sort_by_key(|g| (g.layer, index(g.kind)));
    sorted
        .into_iter()
        .map(|g| WornGarment {
            kind: index(g.kind) as u8,
            material: Material::ALL.iter().position(|m| *m == g.material).unwrap_or(0) as u8,
            quality: Quality::ALL.iter().position(|q| *q == g.quality).unwrap_or(2) as u8,
            tainted: g.tainted,
        })
        .collect()
}

/// Server: whether the citizen model's own clothes (the job outfit of a colonist saved before AP0)
/// are worn. Real garments in the middle layer replace them, so a shirt never shows over the outfit.
pub(super) fn job_outfit(a: &Apparel) -> bool {
    a.wears(crate::core::apparel::Layer::Middle) && !a.worn().iter().any(|g| g.layer == garments::Layer::Middle)
}

/// The texture of a garment kind (greyscale, tinted per garment; `tools/make_garment_layers.py`).
fn garment_sprite(kind: GarmentKind) -> &'static str {
    match kind {
        GarmentKind::Thermals => "foundry_settlements:entity/citizen/garment_thermals",
        GarmentKind::Shirt => "foundry_settlements:entity/citizen/garment_shirt",
        GarmentKind::Trousers => "foundry_settlements:entity/citizen/garment_trousers",
        GarmentKind::Jacket => "foundry_settlements:entity/citizen/garment_jacket",
        GarmentKind::Duster => "foundry_settlements:entity/citizen/garment_duster",
        GarmentKind::Parka => "foundry_settlements:entity/citizen/garment_parka",
        GarmentKind::Hat => "foundry_settlements:entity/citizen/garment_hat",
        GarmentKind::Cap => "foundry_settlements:entity/citizen/garment_cap",
    }
}

/// How far a garment stands out from the body: outside the citizen's own second skin (0.25) and
/// the underwear, under armour. Outer layers and long coats are thicker.
pub(super) fn garment_grow(kind: GarmentKind) -> f32 {
    match kind {
        GarmentKind::Thermals => 0.3,
        GarmentKind::Shirt | GarmentKind::Trousers => 0.4,
        GarmentKind::Jacket => 0.52,
        GarmentKind::Duster => 0.57,
        GarmentKind::Parka => 0.65,
        GarmentKind::Hat | GarmentKind::Cap => 0.6,
    }
}

/// The model parts a garment kind draws (its coverage).
fn garment_parts(kind: GarmentKind) -> Vec<&'static str> {
    let c = kind.coverage();
    let mut out = Vec::new();
    if c.overlaps(garments::Coverage::HEAD) {
        out.push("head");
    }
    if c.overlaps(garments::Coverage::TORSO) {
        out.push("body");
    }
    if c.overlaps(garments::Coverage::ARMS) {
        out.extend(["right_arm", "left_arm"]);
    }
    if c.overlaps(garments::Coverage::LEGS) {
        out.extend(["right_leg", "left_leg"]);
    }
    out
}

/// A garment's colour (0xRRGGBB) over its greyscale texture: the material's colours for the kind,
/// brighter for better quality, darker and duller (sickly olive) when tainted.
pub fn tint(kind: GarmentKind, material: Material, quality: Quality, tainted: bool) -> u32 {
    let base: [f32; 3] = match material {
        Material::Cloth => match kind {
            GarmentKind::Trousers => [212.0, 198.0, 164.0],
            GarmentKind::Duster => [214.0, 202.0, 170.0],
            _ => [232.0, 226.0, 206.0],
        },
        Material::Wool => match kind {
            GarmentKind::Thermals => [222.0, 184.0, 150.0],
            GarmentKind::Shirt => [200.0, 110.0, 70.0],
            GarmentKind::Trousers => [140.0, 112.0, 88.0],
            GarmentKind::Jacket => [168.0, 86.0, 60.0],
            GarmentKind::Duster => [150.0, 112.0, 72.0],
            GarmentKind::Parka => [190.0, 70.0, 56.0],
            GarmentKind::Hat => [196.0, 84.0, 64.0],
            GarmentKind::Cap => [110.0, 124.0, 150.0],
        },
        Material::Leather => {
            let m = match kind {
                GarmentKind::Thermals => 0.9,
                GarmentKind::Shirt | GarmentKind::Parka => 1.0,
                GarmentKind::Trousers => 0.85,
                GarmentKind::Jacket => 0.8,
                GarmentKind::Duster => 0.9,
                GarmentKind::Hat => 0.95,
                GarmentKind::Cap => 0.75,
            };
            [150.0 * m, 98.0 * m, 60.0 * m]
        }
    };
    const SHADE: [f32; 7] = [0.72, 0.85, 1.0, 1.04, 1.08, 1.12, 1.16];
    let q = SHADE[Quality::ALL.iter().position(|x| *x == quality).unwrap_or(2)];
    let dirt = [92.0, 84.0, 48.0];
    let mut out = 0u32;
    for (c, d) in base.into_iter().zip(dirt) {
        let mut v = c * q;
        if tainted {
            v = v * 0.78 * 0.7 + d * 0.3;
        }
        out = (out << 8) | v.round().clamp(0.0, 255.0) as u32;
    }
    out
}

/// `HumanoidModel.createMesh(deformation)` at 64x64 with the parts one garment kind covers, grown by
/// [`garment_grow`]; a hat also has its brim, a cap its visor. Same UV layout as the armour models.
#[cfg(test)]
fn garment_model(kind: GarmentKind) -> ModelPart {
    garment_model_for(kind, &LimbSig::default())
}

/// The garment model of one kind for a body: no part on a missing limb, sleeves and legs at the limb's length.
fn garment_model_for(kind: GarmentKind, sig: &LimbSig) -> ModelPart {
    let len = |name: &str| match body_look::part_len(sig, name) {
        Some(Len::Px(n)) => n as f32,
        _ => body_look::FULL as f32,
    };
    let [ra, la, rl, ll] = [len("right_arm"), len("left_arm"), len("right_leg"), len("left_leg")];
    let d = garment_grow(kind);
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let boxed = |u, v, mirror| CubeListBuilder::create().tex_offs(u, v).set_mirror(mirror);
    let grow = CubeDeformation::new;
    let head = mesh.add_or_replace_child(root, "head", boxed(0, 0, false).add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], grow(d)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "body", boxed(16, 16, false).add_box_with([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], grow(d)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "right_arm", boxed(40, 16, false).add_box_with([-3.0, -2.0, -2.0], [4.0, ra, 4.0], grow(d)), PartPose::offset(-5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "left_arm", boxed(40, 16, true).add_box_with([-1.0, -2.0, -2.0], [4.0, la, 4.0], grow(d)), PartPose::offset(5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "right_leg", boxed(0, 16, false).add_box_with([-2.0, 0.0, -2.0], [4.0, rl, 4.0], grow(d)), PartPose::offset(-1.9, 12.0, 0.0));
    mesh.add_or_replace_child(root, "left_leg", boxed(0, 16, true).add_box_with([-2.0, 0.0, -2.0], [4.0, ll, 4.0], grow(d)), PartPose::offset(1.9, 12.0, 0.0));
    match kind {
        GarmentKind::Hat => {
            mesh.add_or_replace_child(head, "brim", boxed(0, 32, false).add_box([-6.0, -5.4, -6.0], [12.0, 1.0, 12.0]), PartPose::ZERO);
        }
        GarmentKind::Cap => {
            mesh.add_or_replace_child(head, "visor", boxed(0, 48, false).add_box([-4.0, -5.4, -7.2], [8.0, 1.0, 3.0]), PartPose::ZERO);
        }
        _ => {}
    }
    let mut model = LayerDefinition::create(mesh, 64, 64).bake_root();
    let shown = body_look::garment_lens(sig, &garment_parts(kind));
    for name in ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"] {
        if let Some(p) = model.get_child_mut(name) {
            p.visible = shown.iter().any(|(n, _)| *n == name);
        }
    }
    model
}

/// `/foundry dress`: `<material>_<kind>[_<quality>][_tainted]` to the garment it names.
pub fn parse_dress(text: &str) -> Option<(GarmentKind, Material, Quality, bool)> {
    let mut rest = text.trim().to_ascii_lowercase();
    let tainted = rest.strip_suffix("_tainted").map(str::to_owned);
    let tainted_flag = tainted.is_some();
    if let Some(r) = tainted {
        rest = r;
    }
    let mut quality = Quality::Normal;
    for q in Quality::ALL {
        if let Some(r) = rest.strip_suffix(&format!("_{}", q.name())) {
            quality = q;
            rest = r.to_owned();
            break;
        }
    }
    let (kind, material) = garments::parse_item_id(&format!("foundry_settlements:{rest}"))?;
    Some((kind, material, quality, tainted_flag))
}

/// Client: the garment models, one per kind (`GarmentKind::ALL` order), baked on first use.
static GARMENTS: Mutex<Option<HashMap<String, [ModelPart; 8]>>> = Mutex::new(None);

/// Draws the worn garments over the citizen, inner layer first, posed with its body. The models and
/// sprite names are baked once; a frame only copies the pose and issues one draw per garment.
fn draw_garments(draw: &mut dyn BlockEntityDrawContext, citizen: &ModelPart, worn: &[WornGarment], hurt: u32, sig: &LimbSig) {
    if worn.is_empty() {
        return;
    }
    let Ok(mut models) = GARMENTS.lock() else { return };
    let models = models.get_or_insert_with(HashMap::new);
    if models.len() >= SIG_CACHE {
        models.clear();
    }
    let models = models.entry(sig.key()).or_insert_with(|| GarmentKind::ALL.map(|k| garment_model_for(k, sig)));
    for w in worn {
        let Some(kind) = kind_of(w.kind) else { continue };
        let material = Material::ALL.get(w.material as usize).copied().unwrap_or(Material::Cloth);
        let quality = Quality::ALL.get(w.quality as usize).copied().unwrap_or(Quality::Normal);
        let model = &mut models[w.kind as usize];
        copy_pose(citizen, model);
        draw.model_part(model, garment_sprite(kind), mul_tint(tint(kind, material, quality, w.tainted), hurt));
    }
}

/// The parts of `to` posed as `from`'s (the armour follows the citizen's head, arms and legs).
fn copy_pose(from: &ModelPart, to: &mut ModelPart) {
    for name in ["head", "hat", "body", "right_arm", "left_arm", "right_leg", "left_leg"] {
        let src = if name == "hat" { "head" } else { name };
        let (Some(a), Some(b)) = (from.get_child(src), to.get_child_mut(name)) else { continue };
        b.x = a.x;
        b.y = a.y;
        b.z = a.z;
        b.x_rot = a.x_rot;
        b.y_rot = a.y_rot;
        b.z_rot = a.z_rot;
    }
}

/// Client: reads equipment asset `id` (`ns:name` to `assets/ns/equipment/name.json`).
fn read_asset(host: &dyn Host, id: &str) -> Option<(Vec<AssetLayer>, Vec<AssetLayer>)> {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let file = Identifier::parse(&format!("{ns}:equipment/{path}.json")).ok()?;
    let mut text = String::new();
    host.open_resource(PackType::ClientResources, &file).ok()??.read_to_string(&mut text).ok()?;
    let json: ::serde_json::Value = ::serde_json::from_str(&text).ok()?;
    let layers = |kind: &str| -> Vec<AssetLayer> {
        json["layers"][kind]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|l| {
                        let tex = l["texture"].as_str()?;
                        let (tns, tpath) = tex.split_once(':').unwrap_or(("minecraft", tex));
                        Some(AssetLayer {
                            sprite: format!("{tns}:entity/equipment/{kind}/{tpath}"),
                            dyeable: l.get("dyeable").is_some(),
                            undyed: l["dyeable"]["color_when_undyed"].as_i64().map(|c| c as i32),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Some((layers("humanoid"), layers("humanoid_leggings")))
}

/// Client: reads the equipment assets `worn` names that are not read yet.
pub(super) fn load_assets<'a>(host: &dyn Host, worn: impl Iterator<Item = &'a Worn>) {
    let Ok(mut assets) = ASSETS.lock() else { return };
    let assets = assets.get_or_insert_with(HashMap::new);
    for w in worn {
        if !w.asset.is_empty() && !assets.contains_key(&w.asset) {
            let read = read_asset(host, &w.asset);
            log_once(&w.asset, || format!("foundry: equipment asset {} for {}: {}", w.asset, w.item, read.as_ref().map_or("unreadable".to_owned(), |(h, l)| format!("{} + {} layers", h.len(), l.len()))));
            assets.insert(w.asset.clone(), read);
        }
    }
}

/// The model key and texture for a look.
fn names(look: &Look) -> (String, String) {
    let sex = if look.female { "female" } else { "male" };
    if !look.outfit {
        // AP0: no job clothes: the plain body (no job parts) in its skin, wearing the underwear.
        let d = data();
        let suffix = d.suffixes.get(look.suffix as usize % d.suffixes.len().max(1)).map_or("a", String::as_str);
        return (format!("none_{sex}"), format!("foundry_settlements:entity/citizen/underwear_{sex}_{suffix}"));
    }
    let key = format!("{}_{sex}", look.job);
    let d = data();
    let variants = d.variants.get(&key).copied().unwrap_or(1).max(1);
    let variant = (look.variant.max(1) - 1) % variants + 1;
    let suffix = d.suffixes.get(look.suffix as usize % d.suffixes.len().max(1)).map_or("a", String::as_str);
    let sprite = format!("foundry_settlements:entity/citizen/{key}{variant}_{suffix}");
    (key, sprite)
}

/// `HumanoidModel.setupAnim` for a citizen standing, walking or working: head turn, arms and legs
/// swinging with the walk, arms bobbing, the right arm raised a little while it holds something.
pub(super) fn animate(root: &mut ModelPart, s: &LivingRenderState, age: f32, holding: bool) {
    let set = |root: &mut ModelPart, name: &str, x: f32, y: f32, z: f32| {
        if let Some(p) = root.get_child_mut(name) {
            p.x_rot = x;
            p.y_rot = y;
            p.z_rot = z;
        }
    };
    let (pos, speed) = (s.walk_animation_pos, s.walk_animation_speed.min(1.0));
    set(root, "head", s.x_rot.to_radians(), s.y_rot.to_radians(), 0.0);
    // The models are shared by every colonist of a job: a lean left by the last one drawn goes.
    set(root, "body", 0.0, 0.0, 0.0);
    let swing = (pos * 0.6662).cos();
    let mut right = (pos * 0.6662 + PI).cos() * speed;
    let left = swing * speed;
    if holding {
        right = right * 0.5 - PI / 10.0;
    }
    let bob_z = (age * 0.09).cos() * 0.05 + 0.05;
    let bob_x = (age * 0.067).sin() * 0.05;
    set(root, "right_arm", right + bob_x, 0.0, bob_z);
    set(root, "left_arm", left - bob_x, 0.0, -bob_z);
    set(root, "right_leg", swing * 1.4 * speed, 0.0, 0.0);
    set(root, "left_leg", (pos * 0.6662 + PI).cos() * 1.4 * speed, 0.0, 0.0);
}

/// The recreation poses on top of the walk cycle (numbers: `core::recreation::Pose`). Rotations are
/// HumanoidModel's: a negative `x_rot` swings a limb forward.
fn pose(root: &mut ModelPart, pose: u8, act: Option<Activity>, age: f32) {
    let set = |root: &mut ModelPart, name: &str, x: f32, y: f32, z: f32| {
        if let Some(p) = root.get_child_mut(name) {
            p.x_rot = x;
            p.y_rot = y;
            p.z_rot = z;
        }
    };
    pose_body(root, pose, age);
    let Some(act) = act else { return };
    // A gesture that comes back every `period` ticks and lasts `share` of it: 0 to 1 and back.
    let pulse = |period: f32, share: f32, offset: f32| {
        let c = ((age + offset) % period) / period;
        if c < share { (c / share * PI).sin() } else { 0.0 }
    };
    let head_y = |root: &ModelPart| root.get_child("head").map_or(0.0, |h| h.y_rot);
    match act {
        // Over the board: one hand rests on the table edge, the other reaches out to move a piece
        // every few seconds; the head bent over the game, glancing up at the opponent now and then.
        Activity::Chess | Activity::Ur => {
            let (period, glance) = if act == Activity::Ur { (50.0, 0.0) } else { (70.0, 0.35) };
            let reach = pulse(period, 0.3, 0.0);
            let look = pulse(period * 2.3, 0.2, period * 0.6);
            let hy = head_y(root);
            set(root, "head", 0.55 - glance * look, hy, 0.0);
            set(root, "left_arm", -0.8, 0.25, 0.0);
            set(root, "right_arm", -0.8 - 0.55 * reach, -0.15 + 0.3 * reach, 0.0);
        }
        // A hand of cards held up in both hands; every few seconds the right hand pushes chips in.
        Activity::Poker => {
            let bet = pulse(90.0, 0.25, 20.0);
            let hy = head_y(root);
            set(root, "head", 0.3, hy, 0.0);
            set(root, "left_arm", -1.05, 0.35, 0.0);
            set(root, "right_arm", -1.05 - 0.35 * bet, -0.35 + 0.35 * bet, 0.0);
        }
        // The book held open in both hands, head bent to it; the left hand turns a page now and then.
        Activity::Read => {
            let page = pulse(110.0, 0.2, 0.0);
            set(root, "head", 0.6, 0.0, 0.0);
            set(root, "right_arm", -1.1, -0.4, 0.0);
            set(root, "left_arm", -1.1 + 0.15 * page, 0.4 - 0.7 * page, 0.0);
        }
        // Chatting with the patient: a hand that talks, a slow nod.
        Activity::VisitSick => {
            let hy = head_y(root);
            set(root, "head", 0.15 + 0.12 * (age * 0.09).sin(), hy, 0.0);
            set(root, "right_arm", -0.55 - 0.3 * pulse(45.0, 0.5, 0.0), -0.2, 0.0);
            set(root, "left_arm", -0.3, 0.1, 0.0);
        }
        // Eyes down, breathing slowly (the shoulders rise and fall with each breath).
        Activity::Meditate => {
            let breath = (age * 0.06).sin();
            set(root, "head", 0.3 + 0.04 * breath, 0.0, 0.0);
            set(root, "right_arm", -0.75 + 0.04 * breath, -0.25, 0.05 * breath);
            set(root, "left_arm", -0.75 + 0.04 * breath, 0.25, -0.05 * breath);
        }
        // Hands folded behind the head, elbows out, one knee up; the head wanders across the sky.
        Activity::Skygaze => {
            set(root, "head", 0.0, 0.45 * (age * 0.015).sin(), 0.0);
            set(root, "right_arm", -2.75, 0.0, -0.55);
            set(root, "left_arm", -2.75, 0.0, 0.55);
            set(root, "right_leg", -0.6, 0.0, 0.05);
        }
        // Lining up the shot, drawing the cue back slowly, then the stroke; head down along the cue.
        Activity::Billiards => {
            let c = (age % 60.0) / 60.0;
            let back = if c < 0.6 { c / 0.6 } else if c < 0.7 { 1.0 - (c - 0.6) / 0.1 } else { 0.0 };
            set(root, "head", 0.5, 0.0, 0.0);
            set(root, "right_arm", -1.0 + 0.45 * back, -0.25, 0.0);
            set(root, "left_arm", -1.35, 0.45, 0.0);
            set(root, "body", 0.5, 0.0, 0.0);
        }
        // Throwing: the free arm swings against the throw, the head follows the stone or shoe.
        Activity::Hoopstone | Activity::Horseshoes => {
            let c = (age % 40.0) / 40.0;
            let swing = if c < 0.5 { 0.9 * (c / 0.5) } else { 0.9 - 2.6 * ((c - 0.5) / 0.5) };
            set(root, "left_arm", 0.4 * swing, 0.0, -0.1);
            set(root, "head", if c > 0.5 { -0.2 * (c - 0.5) * 2.0 } else { 0.1 }, 0.0, 0.0);
        }
        // Patting the snowman into shape with both hands.
        Activity::Snowman => {
            let pat = (age * 0.35).sin();
            set(root, "head", 0.5, 0.0, 0.0);
            set(root, "right_arm", -0.9 + 0.25 * pat, -0.2, 0.0);
            set(root, "left_arm", -0.9 - 0.25 * pat, 0.2, 0.0);
        }
        Activity::Walk | Activity::Swim | Activity::Feast | Activity::Gathering => {}
    }
}

/// The legs, sitting and lying for a pose (`pose`'s gestures go on top).
fn pose_body(root: &mut ModelPart, pose: u8, age: f32) {
    let set = |root: &mut ModelPart, name: &str, x: f32, y: f32, z: f32| {
        if let Some(p) = root.get_child_mut(name) {
            p.x_rot = x;
            p.y_rot = y;
            p.z_rot = z;
        }
    };
    match pose {
        // Sitting (chair, ground): legs straight forward, a little apart, as vanilla riders sit.
        1 | 2 => {
            set(root, "right_leg", -1.4137, PI / 10.0, 0.0707);
            set(root, "left_leg", -1.4137, -PI / 10.0, -0.0707);
        }
        // Lying on the back: the whole body turns in `lower`; arms at the sides, head straight.
        3 => {
            for (name, z) in [("right_arm", 0.1), ("left_arm", -0.1), ("right_leg", 0.0), ("left_leg", 0.0)] {
                set(root, name, 0.0, 0.0, z);
            }
            set(root, "head", 0.0, 0.0, 0.0);
        }
        // An underarm throw every two seconds: the arm swings back, then forward and up.
        4 => {
            let t = (age % 40.0) / 40.0;
            let swing = if t < 0.5 { 0.9 * (t / 0.5) } else { 0.9 - 2.6 * ((t - 0.5) / 0.5) };
            set(root, "right_arm", -swing, 0.0, 0.05);
        }
        // Cross-legged, hands on the knees.
        5 => {
            set(root, "right_leg", -1.4137, PI / 3.0, 0.0);
            set(root, "left_leg", -1.4137, -PI / 3.0, 0.0);
            set(root, "right_arm", -0.75, -0.25, 0.0);
            set(root, "left_arm", -0.75, 0.25, 0.0);
        }
        // Leaning in over the table with both arms forward on the cue.
        6 => {
            set(root, "right_arm", -1.2, -0.3, 0.0);
            set(root, "left_arm", -1.3, 0.4, 0.0);
            if let Some(b) = root.get_child_mut("body") {
                b.x_rot = 0.5;
            }
        }
        _ => {}
    }
}

/// Crawling: the head up to see ahead, the arms reaching past it and pulling back in turn as the body
/// moves (`walk` is the walk cycle's position), the legs dragging.
fn crawl_limbs(root: &mut ModelPart, walk: f32) {
    let stroke = (walk * 0.6662).sin();
    for (name, x, y, z) in [
        ("head", -1.25, 0.0, 0.0),
        ("right_arm", -2.9 - 0.2 * stroke, 0.0, 0.25 + 0.45 * stroke.max(0.0)),
        ("left_arm", -2.9 + 0.2 * stroke, 0.0, -0.25 - 0.45 * (-stroke).max(0.0)),
        ("right_leg", 0.0, 0.0, 0.08),
        ("left_leg", 0.0, 0.0, -0.08),
    ] {
        if let Some(p) = root.get_child_mut(name) {
            (p.x_rot, p.y_rot, p.z_rot) = (x, y, z);
        }
    }
}

/// `HumanoidModel`'s crouch offsets (`k` 1 adds them, -1 takes them off again): the body bent
/// forward, head and arms down with it, legs back under the hips.
fn crouch(root: &mut ModelPart, k: f32) {
    for (name, dy, dz) in [("head", 4.2, 0.0), ("body", 3.2, 0.0), ("right_arm", 3.2, 0.0), ("left_arm", 3.2, 0.0), ("right_leg", 0.2, 4.0), ("left_leg", 0.2, 4.0)] {
        if let Some(p) = root.get_child_mut(name) {
            p.y += k * dy;
            p.z += k * dz;
        }
    }
}

/// Where a sleeper's feet lie from its bed's head block, and the way its body faces: along the bed with the head on the
/// pillow, whichever way it last looked (as the game lays villagers and players down). `top` is the bed's height in pixels.
fn lie_in_bed(bed: Direction, top: f32) -> ([f32; 3], f32) {
    // The standing eye height less a tenth, as the game does.
    const LENGTH: f32 = 1.52;
    // The game holds a sleeper where it lies right on a vanilla bed; `lower` puts a body on bare ground a little higher.
    let down = (top - crate::core::beds::TOP) / 16.0 - 0.14;
    let ([x, z], yaw) = match bed {
        Direction::North => ([0.0, 1.0], 0.0),
        Direction::South => ([0.0, -1.0], 180.0),
        Direction::West => ([1.0, 0.0], 270.0),
        Direction::East => ([-1.0, 0.0], 90.0),
        _ => return ([0.0; 3], 0.0),
    };
    ([x * LENGTH, down, z * LENGTH], yaw)
}

/// A body on its back on the ground: turned about X, then about Y, then moved by these. The head points forward and the
/// body is centred over the entity. Its hit boxes are the standing ones laid down the same way
/// (`hitboxes::Pose::Supine`), so a blow at what is drawn finds its box.
const ON_GROUND: ([f32; 3], f32, f32) = ([0.0, crate::core::hitboxes::SUPINE_LIFT, -crate::core::hitboxes::SUPINE_BACK], 180.0, -90.0);

/// `head_turn` is the head's yaw from the body as the client has it: the body lies along the head, which is where the
/// server's boxes are (`hitscan::box_yaw`).
pub(super) fn lay_on_ground(draw: &mut dyn BlockEntityDrawContext, head_turn: f32) {
    let (at, yaw, pitch) = ON_GROUND;
    draw.rotate_about([0.0, 1.0, 0.0], -head_turn, [0.0; 3]);
    draw.translate(at);
    draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], pitch, [0.0; 3]);
}

/// Moves the whole model for a pose, in the entity's space (feet at 0, +y up): seated hips at the
/// seat or the ground, a lying body turned onto its back just above the ground.
fn lower(draw: &mut dyn BlockEntityDrawContext, pose: u8) {
    match pose {
        // The colonist stands on the chair's seat: hips down onto it.
        1 => draw.translate([0.0, -0.62, 0.0]),
        2 | 5 => draw.translate([0.0, -0.62, 0.0]),
        3 => {
            draw.translate([0.0, 0.15, 0.0]);
            draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        }
        // Face down, head first, the body centred over where the entity stands.
        7 | 9 => {
            draw.translate([0.0, 0.2, -0.85]);
            draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
        }
        _ => {}
    }
}

/// MB2: puts a break's rotations on the model, over the walk cycle.
fn apply_break(root: &mut ModelPart, brk: BreakVisual, age: f32) {
    for (name, [x, y, z]) in pose_rots(brk, age) {
        if let Some(p) = root.get_child_mut(name) {
            p.x_rot = x;
            p.y_rot = y;
            p.z_rot = z;
        }
    }
}

/// Client: the baked red-eye overlay model (128x64 to match `rage_eyes.png`), posed from the citizen's head.
static EYES: Mutex<Option<ModelPart>> = Mutex::new(None);

/// MB2: which eye overlay sprite a break shows, or `None` when the citizen's normal eyes stay.
fn eye_sprite(brk: BreakVisual) -> Option<&'static str> {
    brk.red_eyes().then_some(EYES_SPRITE)
}

/// MB2: the red-eye overlay on the citizen's head (128x64 to match `rage_eyes.png`, standing
/// 0.2 px in front of the base face so it never z-fights with the skin, bionic eyes or second skin).
fn eyes_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let head = CubeListBuilder::create()
        .tex_offs(0, 0)
        .add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], CubeDeformation::new(0.2));
    mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
    LayerDefinition::create(mesh, 128, 64).bake_root()
}

/// Copies the citizen's head pose and visibility onto the red-eye overlay model.
fn pose_eyes(citizen: &ModelPart, eyes: &mut ModelPart) {
    copy_pose(citizen, eyes);
    if let (Some(src), Some(dst)) = (citizen.get_child("head"), eyes.get_child_mut("head")) {
        dst.visible = src.visible;
    }
}

/// MB2: the red eyes of berserk and rage: a dedicated head-posed overlay drawn unlit over the
/// finished face (so it follows head turns, crouching and 128x128 job models without touching `hat`).
fn draw_red_eyes(draw: &mut dyn BlockEntityDrawContext, citizen: &ModelPart, brk: BreakVisual) {
    let Some(sprite) = eye_sprite(brk) else { return };
    let Ok(mut guard) = EYES.lock() else { return };
    let model = guard.get_or_insert_with(eyes_model);
    pose_eyes(citizen, model);
    draw.unlit(true);
    if !draw.model_part(model, sprite, 0xFFFFFF) {
        log_once(sprite, || format!("foundry: no eye sprite {sprite}"));
    }
    draw.unlit(false);
}

const EYES_SPRITE: &str = "foundry_settlements:entity/citizen/rage_eyes";
const MARK_SPRITE: &str = "minecraft:block/white_concrete";
static QUESTION_MARK: Mutex<Option<ModelPart>> = Mutex::new(None);

fn question_mark_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let cubes = CubeListBuilder::create()
        .tex_offs(0, 0)
        .add_box([-1.0, -13.0, -1.0], [2.0, 2.0, 2.0])
        .add_box([-1.0, -17.0, -1.0], [2.0, 2.5, 2.0])
        .add_box([0.5, -19.0, -1.0], [2.5, 2.0, 2.0])
        .add_box([1.0, -21.5, -1.0], [2.0, 2.5, 2.0])
        .add_box([-2.5, -23.0, -1.0], [5.5, 2.0, 2.0])
        .add_box([-2.5, -21.0, -1.0], [2.0, 1.5, 2.0]);
    mesh.add_or_replace_child(root, "qmark", cubes, PartPose::ZERO);
    LayerDefinition::create(mesh, 16, 16).bake_root()
}

const DRAFTED_MARK: u8 = 2;
static SWORD_MARK: Mutex<Option<ModelPart>> = Mutex::new(None);

fn sword_mark_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let cubes = CubeListBuilder::create()
        .tex_offs(0, 0)
        .add_box([-1.0, -13.0, -1.0], [2.0, 2.0, 2.0])
        .add_box([-0.5, -15.0, -0.5], [1.0, 2.0, 1.0])
        .add_box([-3.5, -16.5, -1.0], [7.0, 1.5, 2.0])
        .add_box([-1.0, -23.0, -0.5], [2.0, 6.5, 1.0])
        .add_box([-0.5, -24.0, -0.5], [1.0, 1.0, 1.0]);
    mesh.add_or_replace_child(root, "sword", cubes, PartPose::ZERO);
    LayerDefinition::create(mesh, 16, 16).bake_root()
}

fn draw_mark(draw: &mut dyn BlockEntityDrawContext, age: f32, mark: u8) {
    let (slot, bake, tint): (_, fn() -> ModelPart, u32) = match mark {
        1 => (&QUESTION_MARK, question_mark_model, 0xFFD83D),
        DRAFTED_MARK => (&SWORD_MARK, sword_mark_model, 0xE0452B),
        _ => return,
    };
    let Ok(mut guard) = slot.lock() else { return };
    let model = guard.get_or_insert_with(bake);
    draw.push();
    draw.translate([0.0, -(age * 0.12).sin() * 0.05, 0.0]);
    draw.unlit(true);
    draw_sprite(draw, model, MARK_SPRITE, tint);
    draw.unlit(false);
    draw.pop();
}

/// Player-sized, as MineColonies draws its citizens.
pub(super) const SCALE: f32 = 0.9375;

pub(super) fn pose_lying_still(root: &mut ModelPart, dims: &body_look::Dims, head_missing: bool) {
    for name in ["head", "hat", "body", "right_arm", "left_arm", "right_leg", "left_leg"] {
        if let Some(p) = root.get_child_mut(name) {
            (p.x_rot, p.y_rot, p.z_rot) = (0.0, 0.0, 0.0);
        }
    }
    pose_body(root, 3, 0.0);
    hide_limbs(root, dims);
    if head_missing {
        for name in ["head", "hat"] {
            if let Some(p) = root.get_child_mut(name) {
                p.visible = false;
            }
        }
    }
}

pub(super) fn draw_lying_citizen(
    draw: &mut dyn BlockEntityDrawContext,
    look: &Look,
    head: Option<&ItemStack>,
    head_missing: bool,
    tint: u32,
) -> Result<(), String> {
    let mut look = look.clone();
    if !look.outfit {
        look.job = "none".into();
        look.working = false;
        look.meta.clear();
    }
    let (key, sprite) = names(&look);
    let sig = body_look::decode(&look.limbs);
    let dims = body_look::dims(&sig);
    let Ok(mut guard) = MODELS.lock() else { return Ok(()) };
    let models = guard.get_or_insert_with(HashMap::new);
    if models.len() >= 4 * SIG_CACHE {
        models.clear();
    }
    let mkey = format!("{key}#{}", sig.key());
    if !models.contains_key(&mkey) {
        let Some(model) = bake_dims(&key, &dims).or_else(|| bake_dims("none_male", &dims)) else {
            return Err(format!("no citizen model {key}"));
        };
        models.insert(mkey.clone(), model);
    }
    let Some(root) = models.get_mut(&mkey) else { return Ok(()) };
    let prev_head = root.get_child("head").map(|p| p.visible);
    let prev_hat = root.get_child("hat").map(|p| p.visible);
    apply_rules(&key, root, &look);
    pose_lying_still(root, &dims, head_missing);
    let drawn = draw.model_part(root, &sprite, tint);
    let garments: Vec<WornGarment> = if head_missing {
        look.garments
            .iter()
            .filter(|w| !kind_of(w.kind).is_some_and(|k| k.coverage().overlaps(garments::Coverage::HEAD)))
            .cloned()
            .collect()
    } else {
        look.garments.clone()
    };
    let armour: Vec<Worn> = if head_missing {
        look.armour.iter().filter(|w| w.slot != 0).cloned().collect()
    } else {
        look.armour.clone()
    };
    let torso_covered = !body_look::torso_cues_visible(covers(&garments, garments::Coverage::TORSO), armour.iter().any(|w| w.slot == 1));
    draw_limbs(draw, root, &sig, GoreMode::of(GORE_ON.load(Ordering::Relaxed)), torso_covered, tint);
    draw_garments(draw, root, &garments, tint, &sig);
    draw_armour(draw, root, &armour, tint, &sig);
    if !head_missing {
        if let (Some(stack), Some(h)) = (head, root.get_child("head")) {
            draw.push();
            draw.translate([h.x / 16.0, h.y / 16.0, h.z / 16.0]);
            draw.rotate_about([0.0, 0.0, 1.0], h.z_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], h.y_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], h.x_rot.to_degrees(), [0.0; 3]);
            draw.translate([0.0, -0.25, 0.0]);
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
            draw.scale([0.625, -0.625, -0.625]);
            draw.item(stack, ItemDisplayContext::Head, None, 0);
            draw.pop();
        }
    }
    if let (Some(vis), Some(p)) = (prev_head, root.get_child_mut("head")) {
        p.visible = vis;
    }
    if let (Some(vis), Some(p)) = (prev_hat, root.get_child_mut("hat")) {
        p.visible = vis;
    }
    if drawn { Ok(()) } else { Err(format!("no sprite {sprite}")) }
}

fn holds_on_side(sig: &LimbSig, side: crate::core::body::Side) -> bool {
    use crate::core::body::Kind;
    use body_look::{LimbState, LIMB_SLOTS};
    let slot = |kind| LIMB_SLOTS.iter().position(|s| *s == (kind, side)).map_or(LimbState::Natural, |i| sig.0[i]);
    let arm = slot(Kind::Arm);
    arm != LimbState::Missing && (arm != LimbState::Natural || slot(Kind::Hand) != LimbState::Missing)
}

pub struct CitizenLayer;

impl EntityRenderLayer for CitizenLayer {
    fn submit(&self, entity: &EntityRenderState, _model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext, _stock: &mut dyn StockLayerDraw) -> Result<(), String> {
        let Some(living) = entity.living.as_ref() else { return Ok(()) };
        let Seen { mut look, mut hand, mut off, head, cue_at } = SEEN
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|m| m.get(&entity.id).cloned()))
            .unwrap_or_else(|| Seen { look: default_look(entity.id), hand: None, off: None, head: None, cue_at: Instant::now() });
        if !look.outfit {
            // The underwear-only body shows no job gear.
            look.job = "none".into();
            look.working = false;
            look.meta.clear();
        }
        let (key, sprite) = names(&look);
        // BN2: the body's missing and fitted parts: limb lengths bake into the model, hidden limbs switch off below.
        let sig = body_look::decode(&look.limbs);
        let dims = body_look::dims(&sig);
        if !holds_on_side(&sig, crate::core::body::Side::Right) {
            hand = None;
        }
        if !holds_on_side(&sig, crate::core::body::Side::Left) {
            off = None;
        }
        let Ok(mut guard) = MODELS.lock() else { return Ok(()) };
        let models = guard.get_or_insert_with(HashMap::new);
        if models.len() >= 4 * SIG_CACHE {
            models.clear();
        }
        let mkey = format!("{key}#{}", sig.key());
        if !models.contains_key(&mkey) {
            let Some(model) = bake_dims(&key, &dims).or_else(|| bake_dims("none_male", &dims)) else { return Err(format!("no citizen model {key}")) };
            models.insert(mkey.clone(), model);
        }
        let Some(root) = models.get_mut(&mkey) else { return Ok(()) };
        apply_rules(&key, root, &look);
        animate(root, living, entity.age, hand.is_some());
        let act = look.act.checked_sub(1).and_then(|i| Activity::ALL.get(i as usize).copied());
        // MB2: a break may lie it down (catatonic), crouch it (hiding) and swing its limbs its own way.
        let brk = BreakVisual::from_u8(look.brk);
        let body_pose = forced_pose(brk).unwrap_or(look.pose);
        let body_pose = downed_pose(body_pose, living.pose, living.is_in_water);
        pose(root, body_pose, act, entity.age);
        if matches!(body_pose, 0 | 8) && look.brk == 0 {
            if let Some(action) = ActionPose::from_code(look.action).filter(|a| *a != ActionPose::DrawBow || cue_at.elapsed().as_secs_f32() < 0.5) {
                let elapsed = f32::from(look.action_ticks) / 100.0 + if action == ActionPose::DrawBow { 0.0 } else { cue_at.elapsed().as_secs_f32() * 20.0 };
                let (pitch, yaw) = root.get_child("head").map_or((0.0, 0.0), |h| (h.x_rot, h.y_rot));
                if let Some(rot) = action.rotations(elapsed, pitch, yaw) {
                    if let Some(arm) = root.get_child_mut("right_arm") {
                        [arm.x_rot, arm.y_rot, arm.z_rot] = rot.right;
                    }
                    if let (Some(arm), Some(left)) = (root.get_child_mut("left_arm"), rot.left) {
                        [arm.x_rot, arm.y_rot, arm.z_rot] = left;
                    }
                }
            }
        }
        apply_break(root, brk, entity.age);
        if body_pose == Pose::Crawl as u8 || body_pose == 9 {
            crawl_limbs(root, living.walk_animation_pos);
        }
        hide_limbs(root, &dims);
        let bent = body_pose == Pose::Cue as u8 || body_pose == 8 || (body_pose != 9 && brk.crouched());
        if bent {
            if body_pose == 8 {
                if let Some(body) = root.get_child_mut("body") { body.x_rot = 0.5; }
            }
            crouch(root, 1.0);
        }
        let (limp_side, limp_severity, hop) = decode_limp(look.limp);
        let rest = super::action_poses::places(root);
        let limp_dip = if limp_walking(body_pose, bent, living.pose, living.walk_animation_speed) {
            super::limp::apply(root, limp_side, limp_severity, hop, living.walk_animation_pos, living.walk_animation_speed)
        } else { 0.0 };
        if look.action == 0 && limp_walking(body_pose, bent, living.pose, living.walk_animation_speed) {
            use crate::core::body::Side;
            super::action_poses::apply_clutch(root, super::action_poses::clutch(&look.wounds), |left| holds_on_side(&sig, if left { Side::Left } else { Side::Right }));
        }
        let shift = if matches!(body_pose, 0 | 8) { super::action_poses::apply_reactions(root, entity.id, entity.age) } else { [0.0; 3] };
        let tint = if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF };
        draw.push();
        draw.translate(shift);
        if let Some(bed) = living.bed_orientation.filter(|_| body_pose == Pose::Lie as u8) {
            let (feet, yaw) = lie_in_bed(bed, if look.bed == 0 { crate::core::beds::TOP } else { f32::from(look.bed) / 4.0 });
            draw.rotate_about([0.0, 1.0, 0.0], living.body_rot, [0.0; 3]);
            draw.translate(feet);
            draw.rotate_about([0.0, 1.0, 0.0], -yaw, [0.0; 3]);
        }
        let grounded = body_pose == Pose::Lie as u8 && living.bed_orientation.is_none() && matches!(living.pose, mod_api::Pose::Swimming) && !living.is_in_water;
        if grounded { lay_on_ground(draw, living.y_rot) } else { lower(draw, body_pose) }
        // Both legs gone: the torso rests on the ground (render only; hitbox and eye height stay). Seated, lying and crawling poses place the body themselves.
        if !matches!(body_pose, 1 | 2 | 3 | 5 | 7 | 9) {
            draw.translate([0.0, -body_look::model_drop_sig(&sig) / 16.0 * SCALE, 0.0]);
        }
        draw.translate([0.0, -limp_dip, 0.0]);
        draw.scale([SCALE, SCALE, SCALE]);
        draw.scale([1.0, -1.0, -1.0]);
        draw.translate([0.0, -1.501, 0.0]);
        let drawn = draw.model_part(root, &sprite, tint);
        let torso_covered = !body_look::torso_cues_visible(covers(&look.garments, garments::Coverage::TORSO), look.armour.iter().any(|w| w.slot == 1));
        draw_limbs(draw, root, &sig, GoreMode::of(GORE_ON.load(Ordering::Relaxed)), torso_covered, tint);
        let gore = gore_on();
        let dressed = look.dressed();
        super::wound_render::skin(draw, root, &dressed, &sig, gore, tint);
        draw_garments(draw, root, &look.garments, tint, &sig);
        super::wound_render::clothing(draw, root, &dressed, &sig, gore, tint);
        // Downed on the ground it drips under itself; a bed or a chair keeps the ground clean.
        let lying = matches!(body_pose, 3 | 7 | 9) && living.bed_orientation.is_none();
        if drawn && (body_pose == 0 || lying) {
            let drop = body_look::model_drop_sig(&sig) / 16.0 * SCALE + limp_dip;
            super::wound_render::note_drip(entity, root, &dressed, &sig, gore, super::wound_render::Stance { scale: [SCALE; 3], drop, shift, lying });
        }
        draw_armour(draw, root, &look.armour, tint, &sig);
        draw_red_eyes(draw, root, brk);
        draw_mark(draw, entity.age, look.mark);
        if let (Some(stack), Some(h)) = (head.as_ref(), root.get_child("head").filter(|h| h.visible)) {
            // CustomHeadLayer: on the head along its pose.
            draw.push();
            draw.translate([h.x / 16.0, h.y / 16.0, h.z / 16.0]);
            draw.rotate_about([0.0, 0.0, 1.0], h.z_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], h.y_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], h.x_rot.to_degrees(), [0.0; 3]);
            draw.translate([0.0, -0.25, 0.0]);
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
            draw.scale([0.625, -0.625, -0.625]);
            draw.item(stack, ItemDisplayContext::Head, None, entity.id as i32);
            draw.pop();
        }
        for (stack, part, left) in [(hand.as_ref(), "right_arm", false), (off.as_ref(), "left_arm", true)] {
            let (Some(stack), Some(arm)) = (stack, root.get_child(part).filter(|arm| arm.visible)) else { continue };
            draw.push();
            draw.translate([arm.x / 16.0, arm.y / 16.0, arm.z / 16.0]);
            draw.rotate_about([0.0, 0.0, 1.0], arm.z_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], arm.y_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], arm.x_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
            draw.translate([if left { -1.0 / 16.0 } else { 1.0 / 16.0 }, 0.125, -0.625]);
            let context = if left { ItemDisplayContext::ThirdPersonLeftHand } else { ItemDisplayContext::ThirdPersonRightHand };
            draw.item(stack, context, None, entity.id as i32);
            draw.pop();
        }
        draw.pop();
        super::action_poses::put_back(root, &rest);
        if bent {
            crouch(root, -1.0);
        }
        if drawn { Ok(()) } else { Err(format!("no sprite {sprite}")) }
    }
}

/// Worn armour over the citizen, each piece's layers in its asset's order, posed with the body.
pub(super) fn draw_armour(draw: &mut dyn BlockEntityDrawContext, citizen: &ModelPart, worn: &[Worn], tint: u32, sig: &LimbSig) {
    if worn.is_empty() {
        return;
    }
    let Ok(assets) = ASSETS.lock() else { return };
    let Some(assets) = assets.as_ref() else { return };
    let Ok(mut models) = ARMOUR.lock() else { return };
    let models = models.get_or_insert_with(HashMap::new);
    if models.len() >= SIG_CACHE {
        models.clear();
    }
    let models = models.entry(sig.key()).or_insert_with(|| [0, 1, 2, 3].map(|slot| armour_model_for(slot, sig)));
    for w in worn {
        let Some(Some((humanoid, leggings))) = assets.get(&w.asset) else { continue };
        let slot = (w.slot as usize).min(3);
        let layers = if slot == 2 { leggings } else { humanoid };
        let model = &mut models[slot];
        copy_pose(citizen, model);
        for layer in layers {
            let color = if layer.dyeable {
                match (w.color, layer.undyed) {
                    (c, _) if c >= 0 => c,
                    (_, Some(c)) => c,
                    _ => continue,
                }
            } else {
                0xFFFFFF
            };
            let color = mul_tint(color as u32, tint);
            draw_sprite(draw, model, &layer.sprite, color);
        }
    }
}

/// Server: what the body shows (`Look.limbs`); empty for an unhurt one, so a healthy colony sends nothing extra.
pub(super) fn limbs_of(body: &crate::core::body::Body) -> Vec<u8> {
    let sig = body_look::limb_states(body);
    if sig.is_natural() { Vec::new() } else { body_look::encode(&sig) }
}

/// Client: a hidden limb (a missing arm or leg) is not drawn, nor what hangs off it.
fn hide_limbs(root: &mut ModelPart, dims: &body_look::Dims) {
    for (name, len) in [("right_arm", dims.arm[0]), ("left_arm", dims.arm[1]), ("right_leg", dims.leg[0]), ("left_leg", dims.leg[1])] {
        if len == Len::Hidden {
            if let Some(p) = root.get_child_mut(name) {
                p.visible = false;
            }
        }
    }
}

/// Client: the overlay model (every part of `limb_parts.json` under the head, body and limbs) and, per signature, which
/// of its parts show.
struct LimbCache {
    model: ModelPart,
    shown: HashMap<String, Vec<bool>>,
}

static LIMBS: Mutex<Option<LimbCache>> = Mutex::new(None);

const LIMBS_SPRITE: &str = "foundry_settlements:entity/citizen/limbs";
const LIMBS_GORE_SPRITE: &str = "foundry_settlements:entity/citizen/limbs_gore";
const LIMBS_GLOW_SPRITE: &str = "foundry_settlements:entity/citizen/limbs_glow";

/// `limb_model`: bandages, patches, wooden and bionic parts as boxes on the posed body (texture 64x64).
fn limb_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let mut ids = HashMap::new();
    for (name, offset) in [("head", PartPose::ZERO), ("body", PartPose::ZERO), ("right_arm", PartPose::offset(-5.0, 2.0, 0.0)), ("left_arm", PartPose::offset(5.0, 2.0, 0.0)), ("right_leg", PartPose::offset(-1.9, 12.0, 0.0)), ("left_leg", PartPose::offset(1.9, 12.0, 0.0))] {
        ids.insert(name, mesh.add_or_replace_child(root, name, CubeListBuilder::create(), offset));
    }
    for p in body_look::parts() {
        let Some(parent) = ids.get(p.parent.as_str()) else { continue };
        let cubes = CubeListBuilder::create().tex_offs(p.uv[0], p.uv[1]).set_mirror(p.mirror).add_box_with(p.origin, p.size, CubeDeformation::new(p.grow));
        mesh.add_or_replace_child(*parent, &p.id, cubes, PartPose::ZERO);
    }
    let mut model = LayerDefinition::create(mesh, 64, 64).bake_root();
    for name in ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"] {
        if let Some(part) = model.get_child_mut(name) {
            let ids: Vec<String> = part.children().map(|(n, _)| n.to_owned()).collect();
            for id in ids {
                if let Some(c) = part.get_child_mut(&id) {
                    c.visible = false;
                }
            }
        }
    }
    model
}

/// Draws the body's overlays over the skin: the lit atlas for the mode (clean or raw), then the glowing pixels unlit.
fn draw_limbs(draw: &mut dyn BlockEntityDrawContext, citizen: &ModelPart, sig: &LimbSig, mode: GoreMode, torso_covered: bool, tint: u32) {
    if sig.is_natural() {
        return;
    }
    let Ok(mut guard) = LIMBS.lock() else { return };
    let cache = guard.get_or_insert_with(|| LimbCache { model: limb_model(), shown: HashMap::new() });
    if cache.shown.len() >= SIG_CACHE {
        cache.shown.clear();
    }
    let key = format!("{}{}{}", sig.key(), if mode == GoreMode::On { 'g' } else { 'c' }, if torso_covered { 't' } else { 'b' });
    let shown = cache.shown.entry(key).or_insert_with(|| {
        let ids: Vec<&str> = body_look::overlay_ids(sig, mode).into_iter().filter(|id| !(torso_covered && body_look::is_torso_cue(id))).collect();
        body_look::parts().iter().map(|p| body_look::part_shown(p, &ids)).collect()
    });
    if !shown.iter().any(|s| *s) {
        return;
    }
    copy_pose(citizen, &mut cache.model);
    let head_hidden = citizen.get_child("head").is_some_and(|h| !h.visible);
    if let Some(h) = cache.model.get_child_mut("head") {
        h.visible = !head_hidden;
    }
    for (p, on) in body_look::parts().iter().zip(shown.iter()) {
        let Some(parent) = cache.model.get_child_mut(&p.parent) else { continue };
        if let Some(c) = parent.get_child_mut(&p.id) {
            c.visible = *on;
        }
    }
    let color = mul_tint(0xFFFFFF, tint);
    let lit = if mode == GoreMode::On { LIMBS_GORE_SPRITE } else { LIMBS_SPRITE };
    if !draw.model_part(&cache.model, lit, color) {
        log_once(lit, || format!("foundry: no limb sprite {lit}"));
    }
    // The lights stay bright at night.
    draw.unlit(true);
    if !draw.model_part(&cache.model, LIMBS_GLOW_SPRITE, color) {
        log_once(LIMBS_GLOW_SPRITE, || format!("foundry: no limb sprite {LIMBS_GLOW_SPRITE}"));
    }
    draw.unlit(false);
}

/// Look diagnostics for `foundry debug` (assets read, sprites missing).
pub static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Logs `what` once per key (a missing sprite or asset would otherwise log every frame).
fn log_once(key: &str, what: impl FnOnce() -> String) {
    static DONE: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);
    if let Ok(mut d) = DONE.lock() {
        if d.get_or_insert_with(Default::default).insert(key.to_owned()) {
            let line = what();
            if let Ok(mut n) = NOTES.lock() {
                n.push(line.clone());
            }
            log::warn!("{line}");
        }
    }
}

/// Draws `model` with texture `sprite`, trying the spellings the game may know it by (the first
/// that draws is kept for next time).
fn draw_sprite(draw: &mut dyn BlockEntityDrawContext, model: &ModelPart, sprite: &str, color: u32) {
    static FORM: Mutex<Option<usize>> = Mutex::new(None);
    let (ns, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
    let forms = [sprite.to_owned(), path.to_owned(), format!("{ns}:textures/{path}.png"), format!("textures/{path}.png")];
    let known = FORM.lock().ok().and_then(|f| *f);
    if let Some(i) = known {
        if draw.model_part(model, &forms[i], color) {
            return;
        }
    }
    for (i, f) in forms.iter().enumerate() {
        if Some(i) != known && draw.model_part(model, f, color) {
            if let Ok(mut k) = FORM.lock() {
                *k = Some(i);
            }
            log_once(&format!("form {i}"), || format!("foundry: armour sprites drawn as {f}"));
            return;
        }
    }
    log_once(sprite, || format!("foundry: no armour sprite {sprite}"));
}

pub(super) fn mul_tint(color: u32, tint: u32) -> u32 {
    if tint == 0xFFFFFF {
        return color & 0xFFFFFF;
    }
    let r = (((color >> 16) & 0xFF) * ((tint >> 16) & 0xFF)) / 255;
    let g = (((color >> 8) & 0xFF) * ((tint >> 8) & 0xFF)) / 255;
    let b = ((color & 0xFF) * (tint & 0xFF)) / 255;
    (r << 16) | (g << 8) | b
}

pub(super) fn encode_limp(body: &crate::core::body::Body) -> u8 {
    use crate::core::body::{Kind, Side, State};
    for (side, other) in [(Side::Left, Side::Right), (Side::Right, Side::Left)] {
        if body.find(Kind::Leg, side).is_some_and(|i| matches!(body.parts[i].state, State::Missing)) && body.leg_efficiency(other) > 0.0 {
            return 127 | if side == Side::Right { 128 } else { 0 };
        }
    }
    let Some((side, severity)) = body.limp() else { return 0 };
    if !severity.is_finite() || severity <= 0.0 { return 0; }
    let amount = (severity.clamp(0.0, 1.0) * 126.0).round().max(1.0) as u8;
    amount | match side { Side::Left => 0, Side::Right => 128, Side::Center => return 0 }
}

pub(super) fn decode_limp(encoded: u8) -> (u8, f32, bool) {
    let amount = encoded & 127;
    if amount == 0 { return (0, 0.0, false); }
    (if encoded & 128 == 0 { 1 } else { 2 }, f32::from(amount.min(126)) / 126.0, amount == 127)
}

/// The walk speed decays in f32 and sticks at the smallest denormal, so it never returns to 0.
pub(super) const WALKING: f32 = 0.01;

fn limp_walking(body_pose: u8, bent: bool, entity_pose: mod_api::Pose, speed: f32) -> bool {
    body_pose == 0 && !bent && entity_pose == mod_api::Pose::Standing && speed.is_finite() && speed > WALKING
}

/// Before any look arrived: an unemployed citizen chosen by the entity id.
fn default_look(id: u32) -> Look {
    Look { id, job: "none".into(), female: id % 2 == 0, variant: (id % 3) as u8 + 1, suffix: (id / 3 % 4) as u8, hand: String::new(), main_stack: None, off_stack: None, head_stack: None, armour: Vec::new(), working: false, meta: Vec::new(), pose: 0, act: 0, action: 0, action_ticks: 0, outfit: false, brk: 0, garments: Vec::new(), limbs: Vec::new(), mark: 0, limp: 0, wounds: Vec::new(), bleed: 0, bed: 0 }
}

/// Client: hides the villager body (and the layers drawn on it) of every colonist.
pub fn hide_body(event: &mut RenderLivingPreEvent<'_>) {
    if event.entity.kind != COLONIST {
        return;
    }
    let root = event.model.root().index;
    event.model.hide(root);
}

/// Client: the citizen layer on the colonist, the villager's own held-item layer hidden.
pub fn register_layers(layers: &mut dyn EntityLayers) {
    let target = LayerTarget::Entity(COLONIST.to_owned());
    let held: Vec<StockLayer> = layers.stock_layers(&target).iter().copied().filter(|l| matches!(l, StockLayer::HeldItem(_))).collect();
    for l in held {
        if let Err(e) = layers.hide(target.clone(), l) {
            log::warn!("foundry: couldn't hide the colonist's {l:?}: {e}");
        }
    }
    if let Err(e) = layers.add(target, Arc::new(CitizenLayer)) {
        log::warn!("foundry: the citizen layer was refused: {e}");
    }
}

/// GORE: the player flipped the option; BN2's overlays take the new look on the next frame (the baked-model key carries the mode).
pub fn set_gore_on(on: bool) {
    GORE_ON.store(on, Ordering::Relaxed);
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<Looks>(PayloadId(NET_LOOKS.into()), |looks, cx| {
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        let stack_of = |id: &str| (!id.is_empty()).then(|| Identifier::parse(id).ok()).flatten().and_then(|id| host.item_key(&id)).and_then(|key| ItemStack::new(key, 1));
        // A colonist missing from this message (dead, its body still lying there) keeps the look it
        // last had, underwear included, instead of falling back to a default one.
        // BN2/GORE: the player's own gore option, read on every look update (a change shows within a few seconds).
        GORE_ON.store(super::gore::gore_on(host), Ordering::Relaxed);
        let mut seen = SEEN.lock().ok().and_then(|g| g.clone()).filter(|m| m.len() <= 1024).unwrap_or_default();
        load_assets(host, looks.all.iter().flat_map(|l| &l.armour));
        for look in looks.all {
            let hand = look.main_stack.clone().or_else(|| stack_of(&look.hand));
            let off = look.off_stack.clone();
            let head = look.armour.iter().find(|w| w.slot == 0 && w.asset.is_empty()).and_then(|w| look.head_stack.clone().or_else(|| stack_of(&w.item)));
            let cue_at = cue_received_at(seen.get(&look.id), &look, Instant::now());
            seen.insert(look.id, Seen { look, hand, off, head, cue_at });
        }
        if let Ok(mut g) = SEEN.lock() {
            *g = Some(seen);
        }
        Ok(())
    });
    let _ = TOKEN.set(token);
    let mut keys = HashMap::new();
    for fx in BreakVisual::ALL.into_iter().flat_map(|b| b.fx()).chain([&INSPIRED]) {
        keys.entry(fx.id).or_insert_with(|| r.particle_key(fx.id));
    }
    let _ = FX_KEYS.set(keys);
}

pub fn look_traits(name: &str, look_uuid: u128) -> (bool, u8, u8) {
    crate::core::corpses::look_traits(name, look_uuid)
}

fn project_hands<T>(body: &crate::core::body::Body, main: Option<T>, off: Option<T>, min_efficiency: f32) -> (Option<T>, Option<T>) {
    use crate::core::body::Side;
    let hands = crate::core::hand_use::working_hands(body, min_efficiency);
    match (hands.main_hand(), hands.off_hand()) {
        (Some(Side::Right), Some(Side::Left)) => (main, off),
        (Some(Side::Right), _) => (main, None),
        (Some(Side::Left), _) => (None, main),
        _ => (None, None),
    }
}

fn cue_received_at(old: Option<&Seen>, look: &Look, now: Instant) -> Instant {
    old.filter(|old| old.look.action == look.action && old.look.action_ticks == look.action_ticks)
        .map_or(now, |old| old.cue_at)
}

static ACTION_EVENTS: Mutex<Option<HashMap<u128, (ActionPose, u64)>>> = Mutex::new(None);

pub(super) fn emit_action_cue(uuid: u128, action: ActionPose, time: u64) {
    if let Ok(mut events) = ACTION_EVENTS.lock() {
        let events = events.get_or_insert_with(HashMap::new);
        events.retain(|_, (kind, at)| time >= *at && time - *at < kind.duration() as u64);
        events.insert(uuid, (action, time));
    }
}

fn event_cue(uuid: u128, time: u64) -> Option<(u8, u16)> {
    let events = ACTION_EVENTS.lock().ok()?;
    let (action, at) = *events.as_ref()?.get(&uuid)?;
    let elapsed = time.checked_sub(at)?;
    (elapsed < action.duration() as u64).then_some((action.code(), (elapsed * 100) as u16))
}

fn live_draw_cue(body: &crate::core::body::Body, pose: u8, hand: &str, crossbow: bool, draw: Option<crate::core::bow_draw::DrawCue>, time: u64, min_efficiency: f32) -> Option<(u8, u16)> {
    use crate::core::hand_use::{working_hands, Requirement};
    if !matches!(pose, 0 | 8) || hand.is_empty() || crossbow || !working_hands(body, min_efficiency).supports(Requirement::TwoHanded) { return None; }
    super::action_poses::bow_draw_cue(draw.map(|cue| (cue.started_at, cue.duration_ticks)), time)
}

/// #93: a faction colony's resident is sent no pose of its own: one the server laid down is drawn on its back.
fn downed_pose(pose: u8, engine_pose: mod_api::Pose, in_water: bool) -> u8 {
    let lies = pose == 0 && !in_water && matches!(engine_pose, mod_api::Pose::Swimming);
    if lies { Pose::Lie as u8 } else { pose }
}

fn movement_pose(pose: u8, engine_pose: Option<&str>, crouching: bool, swimming: bool) -> u8 {
    if matches!(pose, 3 | 7) || engine_pose == Some("sleeping") {
        return if pose == 0 { Pose::Lie as u8 } else { pose };
    }
    if swimming || engine_pose == Some("swimming") {
        return 9;
    }
    if pose != 0 {
        return pose;
    }
    match crate::core::hitboxes::Pose::from_name(engine_pose, crouching, swimming) {
        crate::core::hitboxes::Pose::Standing => 0,
        crate::core::hitboxes::Pose::Crouching => 8,
        crate::core::hitboxes::Pose::Prone | crate::core::hitboxes::Pose::Supine => 9,
    }
}

/// Server: what each loaded colonist looks like and holds.
fn looks(host: &mut dyn ServerHost, level: LevelRef, time: u64) -> Looks {
    with_state(|s| {
        let min_hand_efficiency = crate::core::hand_use::threshold(&s.rules);
        let mut all = Vec::new();
        for camp in &s.camps {
            for c in &camp.colonists {
                let Some(e) = level.entity_by_uuid(host, EntityUuid(c.uuid)) else { continue };
                let host: &dyn Host = host;
                let living = host.living(e);
                let equipment = |slot| living.and_then(|l| l.with_equipment(host, slot, |v| v.project()).flatten());
                let main_stack = equipment(EquipmentSlot::MainHand).or_else(|| s.cargo.get(&c.uuid).and_then(|cargo| cargo.hand.clone()));
                let off_stack = equipment(EquipmentSlot::OffHand);
                let head_stack = equipment(EquipmentSlot::Head);
                let hand = main_stack.as_ref().and_then(|st| st.item().id(host).map(str::to_owned)).unwrap_or_default();
                let hand_id = hand.clone();
                let carried = s.cargo.get(&c.uuid).map(|cargo| cargo.counts(host)).unwrap_or_default();
                let working = camp.rt.claims.values().any(|id| *id == c.id);
                let trade = crate::core::camp::Camp::trade(c);
                let armour = living.map(|living| worn(host, living)).unwrap_or_default();
                log_once(&format!("look {} {}", c.name, armour.len()), || format!("foundry: look {} living {} worn {:?}", c.name, living.is_some(), armour.iter().map(|w| (&w.item, &w.asset)).collect::<Vec<_>>()));
                let (female, variant, suffix) = look_traits(&c.name, c.look_id());
                // Playing at its spot: the model takes the activity's pose (sitting on a chair, lying...).
                let (pose, act) = match c.task.as_ref().map(|t| &t.kind) {
                    Some(crate::core::camp::TaskKind::Recreate { activity, spot, .. }) => {
                        // At the spot: within a block of its centre (a seated colonist sits on its centre).
                        let here = e
                            .position(host)
                            .map(|p| {
                                let (dx, dz) = (p[0] - (spot[0] as f64 + 0.5), p[2] - (spot[2] as f64 + 0.5));
                                dx * dx + dz * dz < 1.0 && (p[1] - spot[1] as f64).abs() < 1.2
                            })
                            .unwrap_or(false);
                        let chair = level
                            .block_state(host, *spot)
                            .and_then(|st| st.block().id(host).map(crate::core::recreation::is_chair))
                            .unwrap_or(false);
                        if here {
                            let i = Activity::ALL.iter().position(|a| a == activity).map_or(0, |i| i as u8 + 1);
                            (activity.pose(chair) as u8, i)
                        } else {
                            (0, 0)
                        }
                    }
                    _ => (0, 0),
                };
                let pose = if camp.colonist_crawling(c.id) {
                    Pose::Crawl as u8
                } else if camp.colonist_downed(c.id) {
                    Pose::Lie as u8
                } else {
                    pose
                };
                let (cautious, swimming) = super::pathing::motion_mode(e);
                let pose = movement_pose(pose, e.pose(host), cautious || e.is_crouching(host).unwrap_or(false), swimming || e.is_swimming(host).unwrap_or(false));
                // What it plays with, in its hand (a book, cards, a cue...), over what it carries.
                let prop = Activity::ALL.get((act as usize).wrapping_sub(1)).and_then(|a| a.prop());
                let main_stack = if let Some(prop) = prop {
                    Identifier::parse(prop).ok().and_then(|id| host.item_key(&id)).and_then(|key| ItemStack::new(key, 1))
                } else {
                    main_stack
                };
                let hand = prop.map_or(hand, str::to_owned);
                let (main_stack, off_stack) = project_hands(&c.body, main_stack, off_stack, min_hand_efficiency);
                let (hand, _) = project_hands(&c.body, Some(hand), None, min_hand_efficiency);
                let hand = hand.unwrap_or_default();
                let (main_stack, off_stack, hand) = if camp.colonist_downed(c.id) { (None, None, String::new()) } else { (main_stack, off_stack, hand) };
                let crossbow = main_stack.as_ref().is_some_and(|st| super::crossbow::is_crossbow_item(host, st.item()));
                let (action, action_ticks) = event_cue(c.uuid, time).or_else(|| live_draw_cue(&c.body, pose, &hand, crossbow, camp.bow_draw_cue(c.id, time), time, min_hand_efficiency)).or_else(|| {
                    let task = c.task.as_ref()?;
                    let stage = task.stages.front()?;
                    if task.worked == 0 { return None; }
                    let pos = e.position(host)?;
                    let d2: f64 = (0..3).map(|i| (pos[i] - (stage.at[i] as f64 + if i == 1 { 0.0 } else { 0.5 })).powi(2)).sum();
                    let reach = if matches!(stage.action, crate::core::jobs::Action::Attack { .. }) { crate::core::jobs::MELEE2 } else { crate::core::jobs::REACH2 };
                    if d2 > reach { return None; }
                    match stage.action {
                        crate::core::jobs::Action::Break { .. } | crate::core::jobs::Action::Attack { .. } =>
                            Some((ActionPose::Swing.code(), (task.worked % 600) as u16)),
                        _ => None,
                    }
                }).unwrap_or((0, 0));
                all.push(Look {
                    id: e.id().get(),
                    job: trade.map_or("none", |w| w.name()).to_owned(),
                    female,
                    variant,
                    suffix,
                    hand,
                    main_stack,
                    off_stack,
                    head_stack,
                    armour,
                    working,
                    meta: meta(&carried, &hand_id, trade.map_or("none", |w| w.name()), working),
                    pose,
                    act,
                    action,
                    action_ticks,
                    outfit: job_outfit(&c.apparel),
                    brk: visual_of(c).as_u8(),
                    garments: worn_garments(c.apparel.worn()),
                    limbs: limbs_of(&c.body),
                    limp: encode_limp(&c.body),
                    wounds: super::wound_wire::of_person(super::wound_wire::encode_body(&c.body), c.uuid),
                    bleed: encode_bleed(&c.body),
                    bed: 0,
                    mark: if c.drafted { DRAFTED_MARK } else { 0 },
                });
            }
            // KIDNAP K7a: render held and escorted outpost captives with their saved look and body.
            for site in &camp.outpost_sites {
                let Some(uuid) = site.captive_entity else { continue };
                let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == site.record_id) else { continue };
                let Some(e) = level.entity_by_uuid(host, EntityUuid(uuid)) else { continue };
                let (female, variant, suffix) = look_traits(&rec.info.name, rec.look);
                let pose = if rec.colonist.body.capacities().is_downed() { Pose::Lie as u8 } else { 0 };
                all.push(Look {
                    id: e.id().get(),
                    job: "none".to_owned(),
                    female,
                    variant,
                    suffix,
                    hand: String::new(),
                    main_stack: None,
                    off_stack: None,
                    head_stack: None,
                    armour: Vec::new(),
                    working: false,
                    meta: Vec::new(),
                    pose,
                    act: 0,
                    action: 0,
                    action_ticks: 0,
                    outfit: job_outfit(&rec.colonist.apparel),
                    brk: 0,
                    garments: worn_garments(rec.colonist.apparel.worn()),
                    limbs: limbs_of(&rec.colonist.body),
                    limp: encode_limp(&rec.colonist.body),
                    wounds: super::wound_wire::of_person(super::wound_wire::encode_body(&rec.colonist.body), rec.colonist.uuid),
                    bleed: encode_bleed(&rec.colonist.body),
                    bed: 0,
                    mark: 0,
                });
            }
            // KIDNAP K7b (begin): render rumour carriers (caravan lead trader, traveller, messenger) with the "?" mark.
            if let Some(c) = camp.trade.caravan.as_ref() {
                if let Some(e) = level.entity_by_uuid(host, EntityUuid(c.uuid)) {
                    let (female, variant, suffix) = look_traits(&c.name, c.uuid);
                    all.push(Look {
                        id: e.id().get(),
                        job: "none".to_owned(),
                        female,
                        variant,
                        suffix,
                        hand: String::new(),
                        main_stack: None,
                        off_stack: None,
                        head_stack: None,
                        armour: Vec::new(),
                        working: false,
                        meta: Vec::new(),
                        pose: 0,
                        act: 0,
                        action: 0,
                        action_ticks: 0,
                        outfit: false,
                        brk: 0,
                        garments: Vec::new(),
                        limbs: Vec::new(),
                        limp: 0,
                        wounds: Vec::new(),
                        bleed: 0,
                        bed: 0,
                        mark: u8::from(crate::core::rumour::is_carrier(camp, c.uuid)),
                    });
                }
            }
            if let Some(v) = camp.visitor.as_ref() {
                if let Some(e) = level.entity_by_uuid(host, EntityUuid(v.uuid)) {
                    let (female, variant, suffix) = look_traits(&v.name, v.uuid);
                    all.push(Look {
                        id: e.id().get(),
                        job: "none".to_owned(),
                        female,
                        variant,
                        suffix,
                        hand: String::new(),
                        main_stack: None,
                        off_stack: None,
                        head_stack: None,
                        armour: Vec::new(),
                        working: false,
                        meta: Vec::new(),
                        pose: 0,
                        act: 0,
                        action: 0,
                        action_ticks: 0,
                        outfit: false,
                        brk: 0,
                        garments: Vec::new(),
                        limbs: Vec::new(),
                        limp: 0,
                        wounds: Vec::new(),
                        bleed: 0,
                        bed: 0,
                        mark: u8::from(crate::core::rumour::is_carrier(camp, v.uuid)),
                    });
                }
            }
            for g in &camp.trade.guests {
                if !matches!(g.role, crate::core::events::Role::Messenger | crate::core::events::Role::Fighter) {
                    continue;
                }
                let Some(e) = level.entity_by_uuid(host, EntityUuid(g.uuid)) else { continue };
                let (female, variant, suffix) = look_traits(&g.name, g.uuid);
                all.push(Look {
                    id: e.id().get(),
                    job: "none".to_owned(),
                    female,
                    variant,
                    suffix,
                    hand: String::new(),
                    main_stack: None,
                    off_stack: None,
                    head_stack: None,
                    armour: Vec::new(),
                    working: false,
                    meta: Vec::new(),
                    pose: 0,
                    act: 0,
                    action: 0,
                    action_ticks: 0,
                    outfit: false,
                    brk: 0,
                    garments: Vec::new(),
                    limbs: Vec::new(),
                    limp: 0,
                    wounds: Vec::new(),
                    bleed: 0,
                    bed: 0,
                    mark: u8::from(crate::core::rumour::is_carrier(camp, g.uuid)),
                });
            }
            // KIDNAP K7b (end)
            // KIDNAP K10: render turned raiders with their saved colonist look and body_look.
            super::turned::looks(host, level, camp, &mut all);
        }
        for look in &mut all {
            let bed = host.entity(look.id).and_then(|e| host.living(e)).and_then(|l| l.sleeping_pos(host)).and_then(|p| level.block_state(host, p));
            if let Some(id) = bed.and_then(|state| state.block().id(host).map(str::to_owned)) {
                look.bed = (crate::core::beds::top(&id) * 4.0).round() as u8;
            }
        }
        // #219-#224: faction colony NPCs show their wounds too; the rest of their look stays the default one.
        all.extend(super::raider_body::wounded_npcs().into_iter().map(|(id, shown)| Look { limp: shown.limp, wounds: super::wound_wire::of_person(shown.wounds, host.entity(id).and_then(|e| e.uuid(host)).unwrap_or(u128::from(id))), bleed: shown.bleed, limbs: shown.limbs, ..default_look(id) }));
        Looks { all }
    })
}

/// Server: breaks forced by `/foundry breakvis` (visual only: no rules run), by colonist uuid.
static FORCED: Mutex<Option<HashMap<u128, BreakVisual>>> = Mutex::new(None);

/// Forces (or with `None` clears) the visual of a colonist's break, for tests before the rules land.
pub fn force_visual(uuid: u128, b: BreakVisual) {
    if let Ok(mut f) = FORCED.lock() {
        let map = f.get_or_insert_with(HashMap::new);
        if b.active() {
            map.insert(uuid, b);
        } else {
            map.remove(&uuid);
        }
    }
}

/// The break a colonist shows now. MB1 (`core::mind`): the colonist's current break goes here,
/// behind the forced one.
pub fn visual_of(c: &crate::core::camp::Colonist) -> BreakVisual {
    let forced = FORCED.lock().ok().and_then(|f| f.as_ref().and_then(|m| m.get(&c.uuid).copied()));
    // MB1's break, when nothing is forced (its "fire_starting" is BreakVisual's "fire").
    forced
        .or_else(|| match crate::core::mind::visual_name(c) {
            "fire_starting" => Some(BreakVisual::FireStarting),
            name => BreakVisual::parse(name).filter(|b| b.active()),
        })
        .unwrap_or_default()
}

/// Client and server: the particle keys of every effect a break plays, resolved at registration.
static FX_KEYS: OnceLock<HashMap<&'static str, ParticleKey>> = OnceLock::new();

/// What the server last showed for each colonist (name tag and start sound follow changes).
static SHOWN: Mutex<Option<HashMap<u128, (BreakVisual, u8, crate::core::hall::Txt, Badge)>>> = Mutex::new(None);

/// The home colony a raider wears on its name plate, with its colour.
type Badge = Option<(String, &'static str)>;

const DOWN_LYING: u8 = 1;
const DOWN_CRAWLING: u8 = 2;
const DOWN_SLEEPING: u8 = 3;

/// The name plate state: 0 up, else lying down, crawling or asleep in bed.
fn down_state(camp: &crate::core::camp::Camp, c: &crate::core::camp::Colonist) -> u8 {
    if camp.colonist_crawling(c.id) {
        DOWN_CRAWLING
    } else if camp.colonist_downed(c.id) {
        if c.asleep { DOWN_SLEEPING } else { DOWN_LYING }
    } else {
        0
    }
}

/// Server, every tick: the particles over each colonist in a break, and (when a break starts or
/// ends) its sound; the name tag follows the shown name and its suffix.
fn break_effects(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    let Some(keys) = FX_KEYS.get() else { return };
    let phase = |uuid: u128| (uuid as u64 ^ (uuid >> 64) as u64) % 7;
    let glints = |c: &crate::core::camp::Colonist| c.inspiration.is_some_and(|x| time < x.until) && (time + phase(c.uuid)) % INSPIRED.every == 0;
    let jobs: Vec<(u128, crate::core::hall::Txt, BreakVisual, u8, Badge, bool)> = with_state(|s| {
        s.camps.iter().flat_map(|camp| camp.colonists.iter().map(|c| (c.uuid, camp.shown_name(c), visual_of(c), down_state(camp, c), camp.pvp_badge(c), glints(c)))).collect()
    });
    let Ok(mut shown) = SHOWN.lock() else { return };
    let shown = shown.get_or_insert_with(HashMap::new);
    for (uuid, name, brk, down, badge, glint) in jobs {
        let last = shown.get(&uuid);
        let was = last.map(|l| l.0).unwrap_or_default();
        let badged = last.is_some_and(|l| l.3.is_some());
        let changed = last.is_none_or(|(b, d, n, g)| (*b, *d) != (brk, down) || *n != name || *g != badge);
        if !changed && !brk.active() && !glint {
            continue;
        }
        let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
        if changed {
            let mut tag = match brk.tag_suffix() {
                Some(suffix) => lang::txt(&name).append(lang::lit(" ")).append(lang::text(&suffix)),
                None => lang::txt(&name),
            };
            shown.insert(uuid, (brk, down, name, badge.clone()));
            match down {
                DOWN_LYING => tag = tag.append(lang::lit(" ")).append(lang::text(&crate::line!("message.foundry_settlements.downed_tag", "(downed)"))),
                DOWN_CRAWLING => tag = tag.append(lang::lit(" ")).append(lang::text(&crate::line!("message.foundry_settlements.crawling_tag", "(crawling)"))),
                DOWN_SLEEPING => tag = tag.append(lang::lit(" ")).append(lang::text(&crate::line!("message.foundry_settlements.sleeping_tag", "(sleeping)"))),
                _ => {}
            }
            if let Some((home, colour)) = &badge {
                let mut style = TextStyle::default();
                style.color = Some((*colour).into());
                let flag = lang::text(&crate::line!("message.foundry_settlements.pvp_badge", "\u{2691} %s", home.clone()));
                tag = tag.append(lang::lit(" ")).append(flag.with_style(style));
            }
            let _ = e.set_custom_name(host, Some(tag));
            if badged || badge.is_some() {
                let _ = e.set_custom_name_visible(host, badge.is_some());
            }
            if let (Some((sound, pitch)), true) = (brk.start_sound(), brk.active() && brk != was) {
                let _ = e.play_sound(host, sound, 1.0, pitch);
            }
        }
        let Some(p) = e.position(&*host) else { continue };
        for fx in brk.fx().iter().chain(glint.then_some(&INSPIRED)) {
            if (time + phase(uuid)) % fx.every != 0 {
                continue;
            }
            let Some(key) = keys.get(fx.id) else { continue };
            let mut options = ParticleOptions::simple(*key);
            if let Some([r, g, b, _]) = fx.tint {
                options = options.with_color([r, g, b, 1.0]);
            }
            let at = [p[0] + fx.at[0], p[1] + fx.at[1], p[2] + fx.at[2]];
            let _ = level.send_particles(host, &options, None, at, fx.spread, fx.speed, fx.count);
        }
    }
}

/// MineColonies' render metadata from what a colonist carries and holds.
fn meta(carried: &crate::core::Counts, hand: &str, job: &str, working: bool) -> Vec<String> {
    let has = |f: &dyn Fn(&str) -> bool| f(hand) || carried.keys().any(|k| f(k));
    let mut out = Vec::new();
    let mut add = |on: bool, m: &str| {
        if on {
            out.push(m.to_owned());
        }
    };
    add(has(&|k| k.ends_with("_pickaxe")), "pickaxe");
    add(has(&|k| k.ends_with("_shovel")), "shovel");
    add(has(&|k| k.ends_with("torch")), "torch");
    add(has(&|k| k.ends_with("cobblestone") || k.ends_with(":stone") || k.ends_with("deepslate")), "stone");
    add(has(&|k| k.ends_with("_log") || k.ends_with("_stem")), "logs");
    add(has(&|k| k.ends_with("bucket")), "bucket");
    add(has(&|k| k.ends_with("book")) || (job == "research" && working), "book");
    add(job == "haul" && (working || !carried.is_empty()), "backpack");
    out
}

pub(super) fn worn_from_stack(host: &dyn Host, slot: u8, stack: &ItemStack) -> Option<Worn> {
    let item = stack.item().id(host).map(str::to_owned)?;
    let res = ItemResource::of(stack);
    let component = |id: &str| -> Option<Tag> {
        let cid = ComponentId::new(id)?;
        res.component(&cid).or_else(|| host.item_default_component(stack.item(), id))
    };
    let text = |t: &Tag| match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    };
    let equippable = component("minecraft:equippable");
    log_once(&item, || format!("foundry: {item} equippable {equippable:?}"));
    let asset = match equippable {
        Some(Tag::Compound(c)) => c.get(&JavaString::from("asset_id")).and_then(text).unwrap_or_default(),
        _ => String::new(),
    };
    let color = match component("minecraft:dyed_color") {
        Some(Tag::Int(c)) => c & 0xFFFFFF,
        Some(Tag::Compound(c)) => match c.get(&JavaString::from("rgb")) {
            Some(Tag::Int(c)) => c & 0xFFFFFF,
            _ => -1,
        },
        _ => -1,
    };
    Some(Worn { slot, item, asset, color })
}

/// Server: the armour a colonist wears, with each piece's equipment asset and dye.
pub(super) fn worn(host: &dyn Host, living: LivingRef) -> Vec<Worn> {
    let mut out = Vec::new();
    for (i, slot) in [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet].into_iter().enumerate() {
        let Some(stack) = living.with_equipment(host, slot, |v| v.project()).flatten() else { continue };
        if let Some(w) = worn_from_stack(host, i as u8, &stack) {
            out.push(w);
        }
    }
    out
}

/// Server: sends the looks when they changed (checked every 5 ticks), and every 5 s for players
/// who joined since.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    static LAST: Mutex<Option<(Looks, u64)>> = Mutex::new(None);
    if level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    break_effects(host, level, time);
    if time % 5 != 0 {
        return;
    }
    let Some(token) = TOKEN.get() else { return };
    let now = looks(host, level, time);
    let Ok(mut last) = LAST.lock() else { return };
    let changed = last.as_ref().is_none_or(|(l, at)| *l != now || time >= at + 100 || time < *at);
    if changed {
        if let Err(e) = token.send_to_all(host, &now) {
            log::warn!("foundry: colonist looks not sent: {e:?}");
        }
        *last = Some((now, time));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_on_the_ground_is_drawn_where_its_hit_boxes_are() {
        use crate::core::body::Kind;
        use crate::core::hitboxes::{humanoid_boxes, Pose as HitPose};
        let (at, yaw, pitch) = ON_GROUND;
        let (ps, pc) = pitch.to_radians().sin_cos();
        let (ys, yc) = yaw.to_radians().sin_cos();
        // Where a point of the standing model comes to lie.
        let lay = |[x, y, z]: [f32; 3]| {
            let (y, z) = (y * pc - z * ps, y * ps + z * pc);
            let (x, z) = (x * yc + z * ys, -x * ys + z * yc);
            [x + at[0], y + at[1], z + at[2]]
        };
        let lying = humanoid_boxes(HitPose::Supine);
        // Every part drawn, the model's left arm and leg included, lies in the middle of its own box.
        for b in humanoid_boxes(HitPose::Standing) {
            let drawn = lay(std::array::from_fn(|i| 0.5 * (b.min[i] + b.max[i])));
            let found = lying.iter().find(|l| (l.kind, l.side) == (b.kind, b.side)).unwrap();
            for i in 0..3 {
                let middle = 0.5 * (found.min[i] + found.max[i]);
                assert!((middle - drawn[i]).abs() < 1e-3, "{:?} {:?} axis {i}: drawn {drawn:?}, box middle {middle}", b.kind, b.side);
            }
        }
        for (kind, height) in [(Kind::Head, 1.75), (Kind::Torso, 1.1), (Kind::Leg, 0.5), (Kind::Foot, 0.05)] {
            let z = lay([0.0, height * SCALE, 0.0])[2];
            assert!(lying.iter().any(|b| b.kind == kind && (b.min[2]..=b.max[2]).contains(&z)), "{kind:?} at {z}");
        }
    }

    #[test]
    fn a_downed_body_with_no_pose_of_its_own_is_drawn_lying() {
        assert_eq!(downed_pose(0, mod_api::Pose::Swimming, false), Pose::Lie as u8);
        assert_eq!(downed_pose(0, mod_api::Pose::Swimming, true), 0, "swimming in water is not lying");
        assert_eq!(downed_pose(0, mod_api::Pose::Standing, false), 0);
        assert_eq!(downed_pose(9, mod_api::Pose::Swimming, false), 9, "a pose that was sent stands");
    }

    #[test]
    fn a_sleeper_lies_along_its_bed_with_the_head_on_the_pillow() {
        for (bed, [x, z]) in [(Direction::North, [0.0, -1.0]), (Direction::South, [0.0, 1.0]), (Direction::West, [-1.0, 0.0]), (Direction::East, [1.0, 0.0])] {
            let (feet, yaw) = lie_in_bed(bed, 9.0);
            // Lying on the back, the head is behind the way the body faces.
            let (sin, cos) = yaw.to_radians().sin_cos();
            let head = [feet[0] + sin * 1.7, feet[2] - cos * 1.7];
            assert!((head[0] - x * 0.18).abs() < 0.01 && (head[1] - z * 0.18).abs() < 0.01, "{bed:?}: head at {head:?}");
            assert!((feet[0] + x * 1.52).abs() < 0.01 && (feet[2] + z * 1.52).abs() < 0.01, "{bed:?}: feet at {feet:?}");
            // The back rests on the bed: held 11/16 over the block, raised by `lower`, half a body (2 pixels) thick.
            for top in [1.0, 6.25, 9.0] {
                let back = 0.6875 + lie_in_bed(bed, top).0[1] + 0.15 - 0.125;
                assert!((0.0..0.03).contains(&(back - top / 16.0)), "{top}: back at {back}");
            }
        }
    }

    #[test]
    fn live_draw_tracks_progress_and_clears_when_interrupted_or_hands_fail() {
        use crate::core::body::{Body, Kind, Side, State};
        let mut body = Body::new();
        let cue = crate::core::bow_draw::DrawCue { started_at: 10, duration_ticks: 20, aim: [1.0, 2.0, 3.0] };
        assert_eq!(live_draw_cue(&body, 0, "minecraft:bow", false, Some(cue), 10, 0.25), Some((ActionPose::DrawBow.code(), 0)));
        assert_eq!(live_draw_cue(&body, 8, "minecraft:bow", false, Some(cue), 20, 0.25), Some((ActionPose::DrawBow.code(), 50)));
        assert_eq!(live_draw_cue(&body, 0, "minecraft:bow", false, None, 20, 0.25), None);
        assert_eq!(live_draw_cue(&body, 3, "minecraft:bow", false, Some(cue), 20, 0.25), None);
        assert_eq!(live_draw_cue(&body, 0, "minecraft:crossbow", true, Some(cue), 20, 0.25), None);
        assert_eq!(live_draw_cue(&body, 0, "", false, Some(cue), 20, 0.25), None);
        let arm = body.find(Kind::Arm, Side::Right).unwrap();
        body.parts[arm].scar = 0.7;
        assert!(live_draw_cue(&body, 0, "minecraft:bow", false, Some(cue), 20, 0.25).is_some());
        assert!(live_draw_cue(&body, 0, "minecraft:bow", false, Some(cue), 20, 0.4).is_none());

        let hand = body.find(Kind::Hand, Side::Left).unwrap();
        body.force_state(hand, State::Missing);
        assert_eq!(live_draw_cue(&body, 0, "minecraft:bow", false, Some(cue), 20, 0.25), None);
    }

    #[test]
    fn movement_pose_matches_hitboxes_and_survives_viewport_wire() {
        use crate::core::hitboxes::Pose as HitPose;
        for (cautious, swimming, model, hitbox) in [
            (false, false, 0, HitPose::Standing),
            (true, false, 8, HitPose::Crouching),
            (false, true, 9, HitPose::Prone),
            (true, true, 9, HitPose::Prone),
        ] {
            let mut look = default_look(42);
            look.pose = movement_pose(0, Some("standing"), cautious, swimming);
            assert_eq!(look.pose, model);
            assert_eq!(HitPose::from_name(Some("standing"), cautious, swimming), hitbox);
            let packet = Looks { all: vec![look] };
            let mut writer = mod_api::wire::Writer::new();
            writer.put(&packet);
            let received: Looks = mod_api::wire::Reader::new(&writer.into_bytes()).take().unwrap();
            assert_eq!(received, packet);
        }
        assert_eq!(movement_pose(3, Some("swimming"), true, true), 3);
        assert_eq!(movement_pose(7, Some("swimming"), true, true), 7);
        assert_eq!(movement_pose(0, Some("sleeping"), true, true), 3);
        assert_eq!(movement_pose(1, Some("standing"), true, true), 9);
        assert_eq!(movement_pose(0, Some("standing"), false, false), 0);
    }

    #[test]
    fn bleed_packet_tracks_body_and_tending() {
        use crate::core::body::{Body, Damage, Kind, Medicine, Rng, Side, TendCtx};
        let mut body = Body::new();
        assert_eq!(encode_bleed(&body), 0);
        let arm = body.find(Kind::Arm, Side::Left).unwrap();
        body.hurt(arm, 5.0, Damage::Cut);
        assert!(encode_bleed(&body) > 0);
        body.tend_all(&mut Rng::new(1), 5, Medicine::Medicine, TendCtx::default()).unwrap();
        assert_eq!(encode_bleed(&body), 0);
    }

    #[test]
    fn limp_packet_tracks_live_body_and_round_trips() {
        use crate::core::body::{Body, Kind, Side, State};
        let mut body = Body::new();
        assert_eq!(encode_limp(&body), 0);
        let right = body.parts.iter().position(|p| p.kind == Kind::Leg && p.side == Side::Right).unwrap();
        body.force_state(right, State::Fitted { item: "peg".into(), efficiency: 0.6 });
        let mut look = default_look(42);
        look.limp = encode_limp(&body);
        look.wounds = vec![0x3527, 0x0121];
        look.bleed = 127;
        let (side, severity, hop) = decode_limp(look.limp);
        assert!(!hop);
        assert_eq!(side, 2);
        assert!((severity - body.limp().unwrap().1).abs() <= 1.0 / 126.0);
        let mut writer = mod_api::wire::Writer::new();
        writer.put(&look);
        let decoded: Look = mod_api::wire::Reader::new(&writer.into_bytes()).take().unwrap();
        assert_eq!(decoded.limp, look.limp);
        assert_eq!(decoded.wounds, look.wounds);
        assert_eq!(decoded.bleed, look.bleed);
        body.force_state(right, State::Natural);
        assert_eq!(encode_limp(&body), 0);
        assert_eq!(decode_limp(128), (0, 0.0, false));
        let left = body.parts.iter().position(|p| p.kind == Kind::Leg && p.side == Side::Left).unwrap();
        body.force_state(left, State::Missing);
        assert_eq!(decode_limp(encode_limp(&body)), (1, 1.0, true));
        body.force_state(right, State::Missing);
        assert!(!decode_limp(encode_limp(&body)).2);
        body.force_state(left, State::Fitted { item: "bionic".into(), efficiency: 1.25 });
        assert_eq!(decode_limp(encode_limp(&body)), (2, 1.0, true));
        body.force_state(right, State::Fitted { item: "bionic".into(), efficiency: 1.25 });
        assert_eq!(decode_limp(encode_limp(&body)), (0, 0.0, false));
    }

    #[test]
    fn limp_only_applies_to_upright_walking() {
        assert!(limp_walking(0, false, mod_api::Pose::Standing, 0.5));
        assert!(!limp_walking(0, false, mod_api::Pose::Standing, 0.0));
        assert!(!limp_walking(0, false, mod_api::Pose::Standing, f32::NAN));
        assert!(!limp_walking(0, false, mod_api::Pose::Standing, f32::from_bits(1)));
        assert!(!limp_walking(1, false, mod_api::Pose::Standing, 0.5));
        assert!(!limp_walking(0, true, mod_api::Pose::Standing, 0.5));
        assert!(!limp_walking(0, false, mod_api::Pose::Swimming, 0.5));
        assert!(!limp_walking(0, false, mod_api::Pose::Crouching, 0.5));
    }

    #[test]
    fn equipment_look_preserves_stack_snapshots_on_wire() {
        let mut look = default_look(42);
        use mod_api::prelude::ItemsHost;
        let mut host = mod_api::testing::FakeHost::new();
        let ids: Vec<_> = ["minecraft:diamond_sword", "minecraft:shield", "minecraft:carved_pumpkin"]
            .iter().map(|id| Identifier::parse(id).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let mut main = ItemStack::of(host.item_key(&ids[0]).unwrap());
        main.set_damage(12);
        look.main_stack = Some(main);
        look.off_stack = Some(ItemStack::of(host.item_key(&ids[1]).unwrap()));
        look.head_stack = Some(ItemStack::of(host.item_key(&ids[2]).unwrap()));
        look.action = ActionPose::DrawBow.code();
        look.action_ticks = 1275;
        look.armour = (0..4).map(|slot| Worn { slot, item: format!("test:armour_{slot}"), asset: "test:asset".into(), color: slot as i32 }).collect();
        let mut writer = mod_api::wire::Writer::new();
        writer.put(&look);
        let bytes = writer.into_bytes();
        let decoded: Look = mod_api::wire::Reader::new(&bytes).take().unwrap();
        assert_eq!(decoded, look);
    }

    #[test]
    fn hand_projection_follows_live_body_and_survives_wire() {
        use crate::core::body::{Body, Kind, Side, State};
        use mod_api::prelude::ItemsHost;
        let mut host = mod_api::testing::FakeHost::new();
        let ids: Vec<_> = ["minecraft:diamond_sword", "minecraft:shield"].iter().map(|id| Identifier::parse(id).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let mut main = ItemStack::of(host.item_key(&ids[0]).unwrap());
        main.set_damage(12);
        let off = ItemStack::of(host.item_key(&ids[1]).unwrap());
        let mut body = Body::new();
        for expected in [(Some(main.clone()), Some(off.clone())), (None, Some(main.clone())), (None, None)] {
            let (right, left) = project_hands(&body, Some(main.clone()), Some(off.clone()), 0.25);
            assert_eq!((right.clone(), left.clone()), expected);
            let mut look = default_look(42);
            look.main_stack = right;
            look.off_stack = left;
            let mut writer = mod_api::wire::Writer::new();
            writer.put(&look);
            let decoded: Look = mod_api::wire::Reader::new(&writer.into_bytes()).take().unwrap();
            assert_eq!(decoded, look);
            if body.find(Kind::Hand, Side::Right).is_some_and(|i| !body.is_missing(i)) {
                body.force_state(body.find(Kind::Hand, Side::Right).unwrap(), State::Missing);
            } else {
                body.force_state(body.find(Kind::Hand, Side::Left).unwrap(), State::Missing);
            }
        }
    }

    #[test]
    fn hand_projection_uses_configured_threshold() {
        use crate::core::body::{Body, Kind, Side, State};
        let mut body = Body::new();
        let hand = body.find(Kind::Hand, Side::Right).unwrap();
        body.force_state(hand, State::Fitted { item: "test:hand".into(), efficiency: 0.4 });
        assert_eq!(project_hands(&body, Some(1), Some(2), 0.4), (Some(1), Some(2)));
        assert_eq!(project_hands(&body, Some(1), Some(2), 0.5), (None, Some(1)));
    }

    #[test]
    fn unchanged_packets_do_not_restart_a_cue() {
        let mut look = default_look(1);
        look.action = ActionPose::Swing.code();
        look.action_ticks = 100;
        let start = Instant::now();
        let seen = Seen { look: look.clone(), hand: None, off: None, head: None, cue_at: start };
        let later = start + std::time::Duration::from_millis(250);
        assert_eq!(cue_received_at(Some(&seen), &look, later), start);
        look.action_ticks = 200;
        assert_eq!(cue_received_at(Some(&seen), &look, later), later);
        look.action = 0;
        look.action_ticks = 0;
        assert_eq!(cue_received_at(Some(&seen), &look, later), later);
    }

    #[test]
    fn event_cues_expire_and_do_not_wrap_when_time_rewinds() {
        emit_action_cue(987654321, ActionPose::Eat, 100);
        assert_eq!(event_cue(987654321, 100), Some((ActionPose::Eat.code(), 0)));
        assert_eq!(event_cue(987654321, 115), Some((ActionPose::Eat.code(), 1500)));
        assert_eq!(event_cue(987654321, 132), None);
        assert_eq!(event_cue(987654321, 99), None);
    }

    #[test]
    fn hands_require_their_own_arm_and_hand() {
        use crate::core::body::{Kind, Side};
        use body_look::LimbState;
        let natural = LimbSig::default();
        assert!(holds_on_side(&natural, Side::Left));
        assert!(!holds_on_side(&natural.with(Kind::Arm, Side::Left, LimbState::Missing), Side::Left));
        assert!(!holds_on_side(&natural.with(Kind::Hand, Side::Left, LimbState::Missing), Side::Left));
        assert!(holds_on_side(&natural.with(Kind::Hand, Side::Right, LimbState::Missing), Side::Left));
    }

    fn look(job: &str, female: bool, slots: &[u8]) -> Look {
        let mut l = default_look(0);
        l.job = job.into();
        l.female = female;
        l.outfit = true;
        l.armour = slots.iter().map(|&slot| Worn { slot, item: String::new(), asset: String::new(), color: -1 }).collect();
        l
    }

    fn skirt_visible(key: &str, name: &str, l: &Look) -> bool {
        let mut root = bake(key).expect("model");
        apply_rules(key, &mut root, l);
        root.get_child_mut("body").and_then(|b| b.get_child_mut(name)).map(|p| p.visible).expect("skirt part")
    }

    #[test]
    fn new_colonists_are_drawn_in_underwear_only() {
        for female in [false, true] {
            let mut l = look("build", female, &[]);
            l.outfit = false;
            let (key, sprite) = names(&l);
            let sex = if female { "female" } else { "male" };
            // The plain body (never a job model, whatever the job) in the underwear texture.
            assert_eq!(key, format!("none_{sex}"));
            assert!(sprite.contains(&format!("underwear_{sex}_")), "{sprite}");
        }
        // The default look (an entity the server has not described, a body) is the underwear too.
        assert!(!default_look(7).outfit);
        // Colonists from before AP0 keep the job model and its clothes.
        let mut old = look("build", false, &[]);
        old.outfit = true;
        assert_eq!(names(&old).0, "build_male");
        assert!(names(&old).1.contains("build_male"));
    }

    #[test]
    fn the_underwear_body_has_no_skirt_and_every_body_has_an_underwear_texture() {
        let mut l = look("none", true, &[]);
        l.outfit = false;
        assert!(!skirt_visible("none_female", "dress", &l));
        // Every texture the underwear look can name ships in the assets, for both sexes and skins.
        let d = data();
        for sex in ["male", "female"] {
            for s in &d.suffixes {
                let p = format!("{}/assets/foundry_settlements/textures/entity/citizen/underwear_{sex}_{s}.png", env!("CARGO_MANIFEST_DIR"));
                assert!(std::path::Path::new(&p).exists(), "{p}");
            }
        }
    }

    #[test]
    fn leggings_hide_the_dress_and_skirt() {
        // Without trousers the skirt shows, as MineColonies draws it.
        assert!(skirt_visible("none_female", "dress", &look("none", true, &[])));
        assert!(skirt_visible("none_female", "dress", &look("none", true, &[1])));
        // With legs armour it is hidden, so the leggings are seen.
        assert!(!skirt_visible("none_female", "dress", &look("none", true, &[1, 2])));
        assert!(!skirt_visible("cook_female", "skirt", &look("cook", true, &[2])));
    }

    #[test]
    fn armour_slots_show_their_parts() {
        let shown = |slot| {
            let m = armour_model(slot);
            ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"].into_iter().filter(|n| m.get_child(n).is_some_and(|p| p.visible)).collect::<Vec<_>>()
        };
        assert_eq!(shown(1), ["body", "right_arm", "left_arm"]);
        assert_eq!(shown(2), ["body", "right_leg", "left_leg"]);
    }

    fn dressed(kinds: &[(GarmentKind, Material)]) -> Vec<Garment> {
        kinds.iter().enumerate().map(|(i, (k, m))| Garment::new(i as u32 + 1, *k, *m, Quality::Normal)).collect()
    }

    #[test]
    fn garments_go_on_the_wire_inner_layer_first() {
        use GarmentKind::*;
        let list = dressed(&[(Cap, Material::Leather), (Parka, Material::Wool), (Trousers, Material::Cloth), (Thermals, Material::Cloth), (Shirt, Material::Wool)]);
        let wire = worn_garments(&list);
        let kinds: Vec<GarmentKind> = wire.iter().map(|w| kind_of(w.kind).unwrap()).collect();
        assert_eq!(kinds, [Thermals, Shirt, Trousers, Parka, Cap]);
        assert_eq!(Material::ALL[wire[1].material as usize], Material::Wool);
        let mut tainted = Garment::new(9, Shirt, Material::Cloth, Quality::Legendary);
        tainted.tainted = true;
        let w = &worn_garments(&[tainted])[0];
        assert!(w.tainted && Quality::ALL[w.quality as usize] == Quality::Legendary);
        assert!(worn_garments(&[]).is_empty());
    }

    #[test]
    fn each_kind_draws_the_parts_it_covers() {
        use GarmentKind::*;
        assert_eq!(garment_parts(Shirt), ["body", "right_arm", "left_arm"]);
        assert_eq!(garment_parts(Jacket), ["body", "right_arm", "left_arm"]);
        assert_eq!(garment_parts(Trousers), ["right_leg", "left_leg"]);
        assert_eq!(garment_parts(Hat), ["head"]);
        assert_eq!(garment_parts(Cap), ["head"]);
        // Long coats and thermals reach the legs too.
        for k in [Duster, Parka, Thermals] {
            assert!(garment_parts(k).contains(&"right_leg") && garment_parts(k).contains(&"body"), "{k:?}");
        }
        // The baked model shows exactly those parts (hat: the brim, cap: the visor).
        for k in GarmentKind::ALL {
            let m = garment_model(k);
            let shown: Vec<&str> = ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"].into_iter().filter(|n| m.get_child(n).is_some_and(|p| p.visible)).collect();
            let mut want = garment_parts(k);
            want.sort();
            let mut got = shown.clone();
            got.sort();
            assert_eq!(got, want, "{k:?}");
        }
        assert!(garment_model(Hat).get_child("head").and_then(|h| h.get_child("brim")).is_some());
        assert!(garment_model(Cap).get_child("head").and_then(|h| h.get_child("visor")).is_some());
        assert!(garment_model(Shirt).get_child("head").and_then(|h| h.get_child("brim")).is_none());
    }

    #[test]
    fn layers_stack_outward_and_stay_under_armour() {
        use GarmentKind::*;
        // Each layer stands out further than the one under it, and the citizen's own second skin
        // (0.25) is inside the lot; chest armour (1.0) is outside.
        assert!(garment_grow(Thermals) > 0.25);
        assert!(garment_grow(Thermals) < garment_grow(Shirt));
        assert!(garment_grow(Shirt) < garment_grow(Jacket) && garment_grow(Jacket) < garment_grow(Duster) && garment_grow(Duster) < garment_grow(Parka));
        assert!(garment_grow(Parka) < 1.0);
    }

    #[test]
    fn tints_follow_material_quality_and_taint() {
        use GarmentKind::*;
        let rgb = |c: u32| [(c >> 16) & 255, (c >> 8) & 255, c & 255];
        let sum = |c: u32| rgb(c).iter().sum::<u32>();
        for k in GarmentKind::ALL {
            for m in Material::ALL {
                let mut last = 0;
                for q in Quality::ALL {
                    let c = tint(k, m, q, false);
                    assert!(c <= 0xFFFFFF);
                    // Better quality never darkens.
                    assert!(sum(c) >= last, "{k:?} {m:?} {q:?}");
                    last = sum(c);
                }
                // Tainted is darker than clean, at every quality.
                for q in Quality::ALL {
                    assert!(sum(tint(k, m, q, true)) < sum(tint(k, m, q, false)), "{k:?} {m:?} {q:?}");
                }
            }
        }
        // The materials look different: leather is brown, linen off-white, wool warm.
        let leather = rgb(tint(Shirt, Material::Leather, Quality::Normal, false));
        assert!(leather[0] > leather[1] && leather[1] > leather[2] && leather[0] < 200);
        let cloth = rgb(tint(Shirt, Material::Cloth, Quality::Normal, false));
        assert!(cloth.iter().all(|c| *c > 200));
        assert_ne!(tint(Shirt, Material::Wool, Quality::Normal, false), tint(Shirt, Material::Cloth, Quality::Normal, false));
        assert_ne!(tint(Shirt, Material::Wool, Quality::Normal, false), tint(Jacket, Material::Wool, Quality::Normal, false));
    }

    #[test]
    fn every_garment_kind_has_a_texture() {
        for k in GarmentKind::ALL {
            let sprite = garment_sprite(k);
            assert!(sprite.ends_with(&format!("garment_{}", k.id())), "{sprite}");
            let p = format!("{}/assets/foundry_settlements/textures/entity/citizen/garment_{}.png", env!("CARGO_MANIFEST_DIR"), k.id());
            assert!(std::path::Path::new(&p).exists(), "{p}");
        }
    }

    #[test]
    fn trousers_and_long_coats_hide_the_dress_and_skirt_like_leggings() {
        use GarmentKind::*;
        let with = |kinds: &[GarmentKind]| {
            let mut l = look("none", true, &[]);
            l.garments = worn_garments(&dressed(&kinds.iter().map(|k| (*k, Material::Wool)).collect::<Vec<_>>()));
            l
        };
        assert!(skirt_visible("none_female", "dress", &with(&[])));
        // A shirt covers no legs: the dress stays.
        assert!(skirt_visible("none_female", "dress", &with(&[Shirt])));
        for k in [Trousers, Duster, Parka, Thermals] {
            assert!(!skirt_visible("none_female", "dress", &with(&[k])), "{k:?}");
        }
        assert!(!skirt_visible("cook_female", "skirt", &with(&[Trousers])));
        // A hat takes the place of a job hat.
        assert!(covers(&with(&[Hat]).garments, garments::Coverage::HEAD));
        assert!(!covers(&with(&[Shirt]).garments, garments::Coverage::HEAD));
    }

    #[test]
    fn garments_replace_the_job_outfit_instead_of_showing_over_it() {
        let mut a = Apparel::starting();
        assert!(!job_outfit(&a));
        a.dress(Garment::new(1, GarmentKind::Shirt, Material::Cloth, Quality::Normal));
        assert!(!job_outfit(&a), "a shirt on a new colonist is not the job outfit");
        // A colonist from before AP0 keeps its outfit, with a jacket or hat over it...
        let mut old = Apparel::legacy();
        assert!(job_outfit(&old));
        old.dress(Garment::new(2, GarmentKind::Jacket, Material::Wool, Quality::Normal));
        old.dress(Garment::new(3, GarmentKind::Hat, Material::Wool, Quality::Normal));
        assert!(job_outfit(&old));
        // ...until real middle-layer clothes replace it.
        old.dress(Garment::new(4, GarmentKind::Trousers, Material::Wool, Quality::Normal));
        assert!(!job_outfit(&old));
    }

    #[test]
    fn dress_command_names_parse() {
        use GarmentKind::*;
        assert_eq!(parse_dress("wool_shirt"), Some((Shirt, Material::Wool, Quality::Normal, false)));
        assert_eq!(parse_dress("leather_duster_good_tainted"), Some((Duster, Material::Leather, Quality::Good, true)));
        assert_eq!(parse_dress("Cloth_Cap_legendary"), Some((Cap, Material::Cloth, Quality::Legendary, false)));
        assert_eq!(parse_dress("silk_shirt"), None);
        assert_eq!(parse_dress("wool_cape"), None);
        assert_eq!(parse_dress("clear"), None);
    }

    #[test]
    fn the_wire_look_carries_the_garments_and_the_default_has_none() {
        assert!(default_look(3).garments.is_empty());
        let mut a = look("none", false, &[]);
        let b = a.clone();
        a.garments.push(WornGarment { kind: 1, material: 2, quality: 3, tainted: true });
        assert_ne!(a, b, "a change of clothes is a change of look (re-sent)");
    }

    #[test]
    fn berserk_and_rage_select_red_eyes_and_follow_head_pose() {
        // Eye-state selection: only Berserk and Rage draw the red-eye overlay; ending the break
        // (BreakVisual::None) and every other break leave the citizen's normal eyes.
        for b in BreakVisual::ALL {
            let want = matches!(b, BreakVisual::Berserk | BreakVisual::Rage).then_some(EYES_SPRITE);
            assert_eq!(eye_sprite(b), want, "{b:?}");
        }
        let tex = format!("{}/assets/foundry_settlements/textures/entity/citizen/rage_eyes.png", env!("CARGO_MANIFEST_DIR"));
        assert!(std::path::Path::new(&tex).exists(), "{tex}");

        // The overlay follows the citizen's head pose (turn, pitch, crouch) and visibility, even
        // while the citizen's own `hat` part stays hidden and unposed.
        let mut citizen = bake("none_male").expect("none_male model");
        let mut eyes = eyes_model();
        {
            let head = citizen.get_child_mut("head").expect("head");
            head.x = 0.25;
            head.y = 4.2;
            head.z = -0.5;
            head.x_rot = -0.35;
            head.y_rot = 0.8;
            head.z_rot = 0.1;
        }
        pose_eyes(&citizen, &mut eyes);
        let e = eyes.get_child("head").expect("eyes head");
        assert!(e.visible);
        assert_eq!((e.x, e.y, e.z), (0.25, 4.2, -0.5));
        assert_eq!((e.x_rot, e.y_rot, e.z_rot), (-0.35, 0.8, 0.1));
        assert!(!citizen.get_child("hat").expect("hat").visible);

        // If the citizen's head is hidden, the eye overlay hides with it.
        citizen.get_child_mut("head").expect("head").visible = false;
        pose_eyes(&citizen, &mut eyes);
        assert!(!eyes.get_child("head").expect("eyes head").visible);
    }

    #[test]
    fn rumour_question_mark_model_bakes_and_look_carries_mark() {
        let model = question_mark_model();
        let part = model.get_child("qmark").expect("qmark part");
        assert!(part.visible);
        let mut l = default_look(42);
        assert_eq!(l.mark, 0);
        l.mark = 1;
        assert_eq!(l.mark, 1);
    }
}
