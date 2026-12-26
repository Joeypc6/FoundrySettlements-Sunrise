//! RAIDS R1: the raiders drawn with MineColonies' models and textures (ldtteam, GPL-3.0, copied by
//! `tools/import_raiders.py`). The zombie or skeleton body the type's template brings is hidden each
//! frame ([`hide_body`]); a layer draws the raider, posed with the walk, with its armour over it and
//! its weapon in hand. The client can't read another entity's hand, so the server sends what each
//! raider holds and wears ([`sync`]).

use super::citizens::{self, Worn};
use super::wound_render::{self, Dressed, Stance};
use super::{action_poses, raiders, DIMENSION};
use crate::core::body_look::LimbSig;
use crate::core::mobs::constructs::is_construct;
use crate::core::raiders::{height, look, HUMANOID_INNER, HUMANOID_OUTER};
use crate::core::raids;
use mod_api::*;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

/// What one raider holds and wears, as the server sends it.
#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct RaiderLook {
    /// The entity's network id.
    pub id: u32,
    /// The main-hand item id, empty for an empty hand.
    pub hand: String,
    /// An item model worn instead of the item's own, or empty.
    pub model: String,
    pub glint: bool,
    /// Worn armour, head to feet.
    pub armour: Vec<Worn>,
    /// Health lost, 0 (under a quarter) to 3 (over three quarters): drives the clutch.
    pub hurt: u8,
    /// The leg its wounds spare, as `citizens::encode_limp` puts it.
    pub limp: u8,
    /// Its wounds, as `wound_wire::encode_body` puts them.
    pub wounds: Vec<u16>,
    /// As `citizens::encode_bleed` puts it.
    pub bleed: u8,
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct RaiderLooks {
    pub all: Vec<RaiderLook>,
}

const NET: &str = "foundry_settlements:raiders";
static TOKEN: OnceLock<ToClient<RaiderLooks>> = OnceLock::new();

/// Client: a look as received, with the held stack made ready to draw.
#[derive(Clone, Default)]
struct Seen {
    armour: Vec<Worn>,
    hand: Option<ItemStack>,
    hurt: u8,
    limp: u8,
    wounds: Vec<u16>,
    bleed: u8,
}

static SEEN: Mutex<Option<HashMap<u32, Seen>>> = Mutex::new(None);
/// Client: baked models by model key.
static MODELS: Mutex<Option<HashMap<&'static str, ModelPart>>> = Mutex::new(None);

// ---------------------------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------------------------

const DATA: &str = include_str!("raider_models.json");

#[derive(serde::Deserialize)]
struct Data {
    models: HashMap<String, ModelDef>,
}

#[derive(serde::Deserialize)]
struct ModelDef {
    texture: [u32; 2],
    parts: Vec<PartDef>,
}

#[derive(serde::Deserialize)]
struct PartDef {
    name: String,
    /// -1 for the root, else the index of an earlier part.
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
    PARSED.get_or_init(|| ::serde_json::from_str(DATA).expect("raider_models.json is generated valid"))
}

/// `HumanoidModel.createMesh(grow)` with a raider model's own parts added over it.
fn layer(grow: f32, texture: [u32; 2], parts: &[PartDef]) -> LayerDefinition {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let boxed = |u, v, mirror| CubeListBuilder::create().tex_offs(u, v).set_mirror(mirror);
    let g = CubeDeformation::new;
    // Legs sit a little closer than the rest, as vanilla's outer armour mesh does.
    let leg = grow - 0.1;
    let leg = if grow == 0.0 { 0.0 } else { leg };
    mesh.add_or_replace_child(root, "head", boxed(0, 0, false).add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], g(grow)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "hat", boxed(32, 0, false).add_box_with([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], g(grow + 0.5)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "body", boxed(16, 16, false).add_box_with([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], g(grow)), PartPose::ZERO);
    mesh.add_or_replace_child(root, "right_arm", boxed(40, 16, false).add_box_with([-3.0, -2.0, -2.0], [4.0, 12.0, 4.0], g(grow)), PartPose::offset(-5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "left_arm", boxed(40, 16, true).add_box_with([-1.0, -2.0, -2.0], [4.0, 12.0, 4.0], g(grow)), PartPose::offset(5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "right_leg", boxed(0, 16, false).add_box_with([-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], g(leg)), PartPose::offset(-1.9, 12.0, 0.0));
    mesh.add_or_replace_child(root, "left_leg", boxed(0, 16, true).add_box_with([-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], g(leg)), PartPose::offset(1.9, 12.0, 0.0));
    let mut ids = Vec::with_capacity(parts.len());
    for p in parts {
        let parent = if p.parent < 0 { root } else { ids[p.parent as usize] };
        let mut cubes = CubeListBuilder::create();
        for c in &p.cubes {
            cubes = cubes.tex_offs(c.uv[0], c.uv[1]).set_mirror(c.mirror).add_box_with(c.origin, c.size, CubeDeformation::xyz(c.grow[0], c.grow[1], c.grow[2]));
        }
        let [x, y, z, xr, yr, zr] = p.pose;
        ids.push(mesh.add_or_replace_child(parent, &p.name, cubes, PartPose::offset_and_rotation(x, y, z, xr, yr, zr)));
    }
    LayerDefinition::create(mesh, texture[0], texture[1])
}

/// The baked model of a key from [`look`].
fn bake(key: &str) -> Option<ModelPart> {
    // The humanoids are a hair under vanilla's armour deformations (1 and 0.5), so that armour worn
    // over them does not flicker against the skin.
    let plain = match key {
        HUMANOID_OUTER => Some(0.95),
        HUMANOID_INNER => Some(0.45),
        _ => None,
    };
    if let Some(grow) = plain {
        return Some(layer(grow, [64, 32], &[]).bake_root());
    }
    let def = data().models.get(key)?;
    let mut root = layer(0.0, def.texture, &def.parts).bake_root();
    if let Some(hat) = root.get_child_mut("hat") {
        hat.visible = false;
    }
    // Where `HumanoidModel.setupAnim` puts the limbs, whatever the mesh said, and the Amazons' own lift.
    for (name, x) in [("right_arm", -5.0), ("left_arm", 5.0)] {
        if let Some(arm) = root.get_child_mut(name) {
            arm.x = x;
        }
    }
    if key.starts_with("amazon") {
        for name in ["right_leg", "left_leg"] {
            if let Some(leg) = root.get_child_mut(name) {
                leg.y = 8.5;
            }
        }
    }
    Some(root)
}

fn rotation(root: &ModelPart, name: &str) -> [f32; 3] {
    root.get_child(name).map_or([0.0; 3], |p| [p.x_rot, p.y_rot, p.z_rot])
}

fn rotate(root: &mut ModelPart, parent: &str, name: &str, to: [f32; 3]) {
    if let Some(part) = root.get_child_mut(parent).and_then(|p| p.get_child_mut(name)) {
        [part.x_rot, part.y_rot, part.z_rot] = to;
    }
}

/// Health lost in quarters below full: under a quarter is 0.
fn hurt_step(health: f32, max: f32) -> u8 {
    if !health.is_finite() || !max.is_finite() || max <= 0.0 {
        return 0;
    }
    ((1.0 - health / max).clamp(0.0, 1.0) * 4.0).floor().min(3.0) as u8
}

/// What each model adds to the walk cycle (`ModelMummy`, `ModelArcherMummy`, `ModelPharaoh`), and
/// the humanoids' hat following the head.
fn extra_motion(key: &str, root: &mut ModelPart, age: f32) {
    match key {
        HUMANOID_OUTER | HUMANOID_INNER => {
            let [x, y, z] = rotation(root, "head");
            if let Some(hat) = root.get_child_mut("hat") {
                [hat.x_rot, hat.y_rot, hat.z_rot] = [x, y, z];
            }
        }
        "mummy" | "archer_mummy" => {
            let f = (0.05 * (PI * age / 30.0).sin()) % 2.0;
            for (arm, strips) in [("left_arm", &["stripLeftA"][..]), ("right_arm", &["stripRightA", "stripRightB"][..])] {
                let [x, y, z] = rotation(root, arm);
                for strip in strips {
                    rotate(root, arm, strip, [-1.1 * x + f, -y, -z + f]);
                }
            }
        }
        "pharao" => {
            let legs = rotation(root, "right_leg")[0].max(rotation(root, "left_leg")[0]);
            rotate(root, "body", "bodyGoldenStrip", [-legs, 0.0, 0.0]);
            let jaw = [0.3 - (0.1 * (PI * age / 20.0).sin()) % 2.0, (0.05 * (PI * (age + 10.0) / 20.0).sin()) % 2.0, 0.0];
            rotate(root, "head", "jaw", jaw);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------

struct RaiderLayer {
    kind: &'static str,
}

impl EntityRenderLayer for RaiderLayer {
    fn submit(&self, entity: &EntityRenderState, _model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext, _stock: &mut dyn StockLayerDraw) -> Result<(), String> {
        let Some(living) = entity.living.as_ref() else { return Ok(()) };
        let Some((key, textures)) = look(self.kind) else { return Ok(()) };
        let machine = is_construct(self.kind);
        let seen = SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&entity.id).cloned())).unwrap_or_default();
        let Ok(mut guard) = MODELS.lock() else { return Ok(()) };
        let models = guard.get_or_insert_with(HashMap::new);
        if !models.contains_key(key) {
            let Some(model) = bake(key) else { return Err(format!("no raider model {key}")) };
            models.insert(key, model);
        }
        let Some(root) = models.get_mut(key) else { return Ok(()) };
        let rest = action_poses::places(root);
        citizens::animate(root, living, entity.age, seen.hand.is_some());
        let lying = matches!(living.pose, mod_api::Pose::Swimming | mod_api::Pose::Sleeping) && !living.is_in_water;
        let mut dip = 0.0;
        if !lying && living.walk_animation_speed > citizens::WALKING {
            let (side, severity, hop) = citizens::decode_limp(seen.limp);
            dip = super::limp::apply(root, side, severity, hop, living.walk_animation_pos, living.walk_animation_speed);
            if !machine {
                action_poses::apply_clutch(root, action_poses::raider_hold(&seen.wounds, seen.hurt), |_| true);
            }
        }
        let shift = if lying { [0.0; 3] } else { action_poses::apply_reactions(root, entity.id, entity.age) };
        extra_motion(key, root, entity.age);
        let tint = if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF };
        let sprite = format!("foundry_settlements:entity/raiders/{}", textures[entity.id as usize % textures.len()]);
        draw.push();
        // Downed (`raid_damage::down` gives the pose) or dead outside a raid (sleeping): flat on its back, as a citizen lies.
        draw.translate([shift[0], -dip, shift[2]]);
        if lying {
            draw.translate([0.0, 0.15, 0.0]);
            draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        }
        let tall = height(u64::from(entity.id));
        draw.scale([1.0, tall, 1.0]);
        draw.scale([1.0, -1.0, -1.0]);
        draw.translate([0.0, -1.501, 0.0]);
        let drawn = draw.model_part(root, &sprite, tint);
        let (sig, gore) = (LimbSig::default(), citizens::gore_on());
        let dressed = Dressed { wounds: &seen.wounds, bleed: seen.bleed, armour: &seen.armour, painted: true, ..Dressed::default() };
        wound_render::skin(draw, root, &dressed, &sig, gore, tint);
        wound_render::clothing(draw, root, &dressed, &sig, gore, tint);
        wound_render::note_drip(entity, root, &dressed, &sig, gore, Stance { scale: [1.0, tall, 1.0], drop: dip, shift, lying });
        citizens::draw_armour(draw, root, &seen.armour, tint, &sig);
        // A construct's weapon is part of its frame.
        if let (Some(stack), Some(arm)) = (seen.hand.as_ref().filter(|_| !machine), root.get_child("right_arm")) {
            // ItemInHandLayer: to the hand along the arm's pose, then the held-item turn.
            draw.push();
            draw.translate([arm.x / 16.0, arm.y / 16.0, arm.z / 16.0]);
            draw.rotate_about([0.0, 0.0, 1.0], arm.z_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], arm.y_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], arm.x_rot.to_degrees(), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
            draw.translate([1.0 / 16.0, 0.125, -0.625]);
            draw.item(stack, ItemDisplayContext::ThirdPersonRightHand, None, entity.id as i32);
            draw.pop();
        }
        draw.pop();
        action_poses::put_back(root, &rest);
        if drawn { Ok(()) } else { Err(format!("no sprite {sprite}")) }
    }
}

pub(super) fn draw_lying_raider(
    draw: &mut dyn BlockEntityDrawContext,
    kind: &str,
    variant: u8,
    armour: &[Worn],
    head_missing: bool,
    tint: u32,
) -> Result<(), String> {
    let Some((key, textures)) = look(kind) else {
        return Err(format!("no raider look {kind}"));
    };
    let Ok(mut guard) = MODELS.lock() else { return Ok(()) };
    let models = guard.get_or_insert_with(HashMap::new);
    if !models.contains_key(key) {
        let Some(model) = bake(key) else {
            return Err(format!("no raider model {key}"));
        };
        models.insert(key, model);
    }
    let Some(root) = models.get_mut(key) else { return Ok(()) };
    let prev_head = root.get_child("head").map(|p| p.visible);
    let prev_hat = root.get_child("hat").map(|p| p.visible);
    let dims = crate::core::body_look::dims(&LimbSig::default());
    citizens::pose_lying_still(root, &dims, head_missing);
    let sprite = format!("foundry_settlements:entity/raiders/{}", textures[variant as usize % textures.len()]);
    let drawn = draw.model_part(root, &sprite, tint);
    let armour: Vec<Worn> = if head_missing {
        armour.iter().filter(|w| w.slot != 0).cloned().collect()
    } else {
        armour.to_vec()
    };
    citizens::draw_armour(draw, root, &armour, tint, &LimbSig::default());
    if let (Some(vis), Some(p)) = (prev_head, root.get_child_mut("head")) {
        p.visible = vis;
    }
    if let (Some(vis), Some(p)) = (prev_hat, root.get_child_mut("hat")) {
        p.visible = vis;
    }
    if drawn { Ok(()) } else { Err(format!("no sprite {sprite}")) }
}

/// Client: hides the template's body.
pub fn hide_body(event: &mut RenderLivingPreEvent<'_>) {
    if raids::raider(event.entity.kind).is_none() && event.entity.kind != crate::core::turned::ENTITY {
        return;
    }
    let root = event.model.root().index;
    event.model.hide(root);
}

/// Client: the raider layer on each type, the template's own held items and armour hidden.
pub fn register_layers(layers: &mut dyn EntityLayers) {
    for (kind, _, _) in raids::RAIDERS {
        let target = LayerTarget::Entity(kind.to_owned());
        let stock: Vec<StockLayer> = layers.stock_layers(&target).iter().copied().filter(|l| matches!(l, StockLayer::HeldItem(_) | StockLayer::Armor(..) | StockLayer::CustomHead)).collect();
        for l in stock {
            if let Err(e) = layers.hide(target.clone(), l) {
                log::warn!("foundry: couldn't hide {kind}'s {l:?}: {e}");
            }
        }
        if let Err(e) = layers.add(target, Arc::new(RaiderLayer { kind })) {
            log::warn!("foundry: the {kind} layer was refused: {e}");
        }
    }
    // KIDNAP K10: turned raiders draw with the citizen model, look and body_look.
    let target = LayerTarget::Entity(crate::core::turned::ENTITY.to_owned());
    let stock: Vec<StockLayer> = layers.stock_layers(&target).iter().copied().filter(|l| matches!(l, StockLayer::HeldItem(_) | StockLayer::Armor(..) | StockLayer::CustomHead)).collect();
    for l in stock {
        if let Err(e) = layers.hide(target.clone(), l) {
            log::warn!("foundry: couldn't hide turned_raider's {l:?}: {e}");
        }
    }
    if let Err(e) = layers.add(target, Arc::new(citizens::CitizenLayer)) {
        log::warn!("foundry: the turned_raider layer was refused: {e}");
    }
}

// ---------------------------------------------------------------------------------------------
// The sync
// ---------------------------------------------------------------------------------------------

/// Client: the held stack of a look, with its item model and glint.
fn held(host: &dyn Host, look: &RaiderLook) -> Option<ItemStack> {
    if look.hand.is_empty() {
        return None;
    }
    let key = host.item_key(&Identifier::parse(&look.hand).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    let mut set = |id: &str, value: Tag| {
        let Some(component) = ComponentId::new(id) else { return };
        if let Some(next) = ItemResource::of(&stack).with_component(host, &component, value).ok().and_then(|r| r.to_stack(1)) {
            stack = next;
        }
    };
    if !look.model.is_empty() {
        set("minecraft:item_model", Tag::String(look.model.as_str().into()));
    }
    if look.glint {
        set("minecraft:enchantment_glint_override", Tag::Byte(1));
    }
    Some(stack)
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<RaiderLooks>(PayloadId(NET.into()), |looks, cx| {
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        citizens::load_assets(host, looks.all.iter().flat_map(|l| &l.armour));
        // One missing from this message (dying) keeps what it last had.
        let mut seen = SEEN.lock().ok().and_then(|g| g.clone()).filter(|m| m.len() <= 1024).unwrap_or_default();
        for look in looks.all {
            let hand = held(host, &look);
            seen.insert(look.id, Seen { armour: look.armour, hand, hurt: look.hurt, limp: look.limp, wounds: look.wounds, bleed: look.bleed });
        }
        if let Ok(mut g) = SEEN.lock() {
            *g = Some(seen);
        }
        Ok(())
    });
    let _ = TOKEN.set(token);
}

/// Server: what each loaded raider holds and wears.
fn looks(host: &mut dyn ServerHost) -> RaiderLooks {
    let mut all = Vec::new();
    for id in raiders::loaded() {
        // One in a section that is not accessible yet is not found; it stays listed until it leaves.
        let Some(entity) = host.entity(id) else { continue };
        let Some(living) = host.living(entity) else { continue };
        let hurt = match (living.health(host), living.max_health(host)) {
            (Some(health), Some(max)) => hurt_step(health, max),
            _ => 0,
        };
        let super::raider_body::Shown { limp, wounds, bleed } = super::raider_body::shown(id);
        let mut out = RaiderLook { id, armour: citizens::worn(host, living), hurt, limp, wounds: super::wound_wire::of_person(wounds, entity.uuid(host).unwrap_or(u128::from(id))), bleed, ..RaiderLook::default() };
        if let Some(stack) = living.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()).flatten() {
            out.hand = stack.item().id(host).map(str::to_owned).unwrap_or_default();
            let res = ItemResource::of(&stack);
            let patch = |id: &str| ComponentId::new(id).and_then(|c| res.component(&c));
            if let Some(Tag::String(model)) = patch("minecraft:item_model") {
                out.model = model.to_string_lossy();
            }
            out.glint = matches!(patch("minecraft:enchantments"), Some(Tag::Compound(_)));
        }
        all.push(out);
    }
    RaiderLooks { all }
}

/// Server: sends the looks when they changed (checked every 5 ticks), and every 5 s for players
/// who joined since.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    static LAST: Mutex<Option<(RaiderLooks, u64)>> = Mutex::new(None);
    if time % 5 != 0 || level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    let Some(token) = TOKEN.get() else { return };
    let now = looks(host);
    let Ok(mut last) = LAST.lock() else { return };
    if now.all.is_empty() && last.as_ref().is_none_or(|(l, _)| l.all.is_empty()) {
        return;
    }
    if last.as_ref().is_none_or(|(l, at)| *l != now || time >= at + 100 || time < *at) {
        if let Err(e) = token.send_to_all(host, &now) {
            log::warn!("foundry: raider looks not sent: {e:?}");
        }
        *last = Some((now, time));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_raider_model_bakes_with_a_right_arm() {
        for (kind, _, _) in raids::RAIDERS {
            let (key, _) = look(kind).unwrap();
            let root = bake(key).unwrap_or_else(|| panic!("{kind}: {key}"));
            for part in ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"] {
                assert!(root.get_child(part).is_some(), "{kind}: {part}");
            }
        }
    }

    #[test]
    fn health_lost_is_stepped_in_quarters() {
        assert_eq!(hurt_step(20.0, 20.0), 0);
        assert_eq!(hurt_step(16.0, 20.0), 0);
        assert_eq!(hurt_step(14.0, 20.0), 1);
        assert_eq!(hurt_step(10.0, 20.0), 2);
        assert_eq!(hurt_step(0.0, 20.0), 3);
        assert_eq!(hurt_step(5.0, 0.0), 0);
    }

    #[test]
    fn the_moving_parts_exist() {
        for (key, parent, child) in [("mummy", "left_arm", "stripLeftA"), ("archer_mummy", "right_arm", "stripRightB"), ("pharao", "head", "jaw"), ("pharao", "body", "bodyGoldenStrip")] {
            let root = bake(key).unwrap();
            assert!(root.get_child(parent).and_then(|p| p.get_child(child)).is_some(), "{key}: {parent}/{child}");
        }
    }
}
