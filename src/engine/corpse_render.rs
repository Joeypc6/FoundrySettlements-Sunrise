//! Full-size lying corpse rendering via a block entity on `foundry_settlements:corpse`.

use super::citizens::{self, Look, Worn, WornGarment};
use super::raider_render;
use super::state::{self, with_state};
use super::DIMENSION;
use crate::core::body_look::{self, Len, LimbSig};
use crate::core::camp::Camp;
use crate::core::corpses::{self, Corpse, Stage};
use crate::core::{Pos, Slot};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const NET_CORPSES: &str = "foundry_settlements:corpses";
const BONE_SPRITE: &str = "block/white_concrete";
const TINT_FRESH: u32 = 0xFFFFFF;
const TINT_ROTTING: u32 = 0x8AA684;
const TINT_BONE: u32 = 0xD8D4C5;
const TINT_SOCKET: u32 = 0x2A2824;
const SKELETON_CACHE: usize = 32;

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct CorpseLook {
    pub pos: [i32; 3],
    pub stage: u8,
    pub job: String,
    pub female: bool,
    pub variant: u8,
    pub suffix: u8,
    pub outfit: bool,
    pub limbs: Vec<u8>,
    pub head_missing: bool,
    pub raider_kind: String,
    pub raider_variant: u8,
    pub yaw: f32,
    pub garments: Vec<WornGarment>,
    pub armour: Vec<Worn>,
}

#[derive(Wire, Clone, Debug, PartialEq, Default)]
pub struct CorpseLooks {
    pub all: Vec<CorpseLook>,
}

#[derive(Clone)]
struct Seen {
    look: CorpseLook,
    head: Option<ItemStack>,
}

static TOKEN: OnceLock<ToClient<CorpseLooks>> = OnceLock::new();
static SEEN: Mutex<Option<HashMap<Pos, Seen>>> = Mutex::new(None);
static SKELETONS: Mutex<Option<HashMap<String, ModelPart>>> = Mutex::new(None);
static SKELETON_FACE: Mutex<Option<ModelPart>> = Mutex::new(None);

pub fn corpse_tint(stage: u8) -> u32 {
    match stage {
        0 => TINT_FRESH,
        1 => TINT_ROTTING,
        _ => TINT_BONE,
    }
}

pub fn stage_byte(stage: Stage) -> u8 {
    match stage {
        Stage::Fresh => 0,
        Stage::Rotting => 1,
        Stage::Dessicated => 2,
    }
}

pub fn corpse_look_of(corpse: &Corpse, armour: Vec<Worn>) -> CorpseLook {
    let app = corpse.look.clone().unwrap_or_else(|| {
        let seed = u128::from(corpse.id);
        let (female, variant, suffix) = corpses::look_traits(&corpse.name, seed);
        corpses::CorpseAppearance {
            legacy_body: None,
            job: "none".to_owned(),
            female,
            variant,
            suffix,
            outfit: false,
            limbs: Vec::new(),
            head_missing: false,
            raider_kind: String::new(),
            raider_variant: 0,
            yaw: corpses::yaw_of(seed),
        }
    });
    CorpseLook {
        pos: corpse.pos,
        stage: stage_byte(corpse.stage()),
        job: if app.job.is_empty() && app.raider_kind.is_empty() { "none".to_owned() } else { app.job },
        female: app.female,
        variant: app.variant.max(1),
        suffix: app.suffix,
        outfit: app.outfit,
        limbs: app.limbs,
        head_missing: app.head_missing,
        raider_kind: app.raider_kind,
        raider_variant: app.raider_variant,
        yaw: app.yaw,
        garments: citizens::worn_garments(&corpse.apparel),
        armour,
    }
}

pub fn corpse_looks_for(camp: &Camp, mut armour_of: impl FnMut(&Corpse) -> Vec<Worn>) -> Vec<CorpseLook> {
    camp.corpses
        .iter()
        .filter(|c| c.placed && !camp.corpse_aloft(c))
        .map(|c| corpse_look_of(c, armour_of(c)))
        .collect()
}

fn slot_index(slot: Slot) -> Option<u8> {
    match slot {
        Slot::Head => Some(0),
        Slot::Chest => Some(1),
        Slot::Legs => Some(2),
        Slot::Feet => Some(3),
        Slot::MainHand | Slot::OffHand => None,
    }
}

fn armour_of_corpse(host: &dyn Host, state: &state::State, corpse: &Corpse) -> Vec<Worn> {
    if corpse.gear_key == 0 || corpse.gear.is_empty() {
        return Vec::new();
    }
    let Some(cargo) = state.cargo.get(&corpse.gear_key) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (g, stack) in corpse.gear.iter().zip(cargo.stacks.iter()) {
        let Some(slot) = g.slot.and_then(slot_index) else { continue };
        if let Some(w) = citizens::worn_from_stack(host, slot, stack) {
            out.push(w);
        }
    }
    out
}

fn build_looks(host: &dyn Host) -> CorpseLooks {
    with_state(|s| {
        let mut all = Vec::new();
        for camp in &s.camps {
            all.extend(corpse_looks_for(camp, |c| armour_of_corpse(host, s, c)));
        }
        CorpseLooks { all }
    })
}

fn default_look_at(pos: Pos) -> CorpseLook {
    let seed = ((pos[0] as u64).wrapping_mul(73856093) ^ (pos[2] as u64).wrapping_mul(19349663)) as u128;
    let (female, variant, suffix) = corpses::look_traits("corpse", seed);
    CorpseLook {
        pos,
        stage: 0,
        job: "none".to_owned(),
        female,
        variant,
        suffix,
        outfit: false,
        limbs: Vec::new(),
        head_missing: false,
        raider_kind: String::new(),
        raider_variant: 0,
        yaw: corpses::yaw_of(seed),
        garments: Vec::new(),
        armour: Vec::new(),
    }
}

fn to_citizen_look(c: &CorpseLook) -> Look {
    Look {
        id: 0,
        job: if c.job.is_empty() { "none".to_owned() } else { c.job.clone() },
        female: c.female,
        variant: c.variant.max(1),
        suffix: c.suffix,
        hand: String::new(),
        main_stack: None,
        off_stack: None,
        head_stack: None,
        armour: c.armour.clone(),
        working: false,
        meta: Vec::new(),
        pose: 3,
        act: 0,
        action: 0,
        action_ticks: 0,
        outfit: c.outfit,
        brk: 0,
        garments: c.garments.clone(),
        limbs: c.limbs.clone(),
        limp: 0,
        wounds: Vec::new(),
        bleed: 0,
        bed: 0,
        mark: 0,
    }
}

pub(crate) fn skeleton_model_for(sig: &LimbSig, head_missing: bool) -> ModelPart {
    let dims = body_look::dims(sig);
    let len = |l: Len| match l {
        Len::Px(n) => n as f32,
        Len::Hidden => body_look::FULL as f32,
    };
    let [ra, la, rl, ll] = [len(dims.arm[0]), len(dims.arm[1]), len(dims.leg[0]), len(dims.leg[1])];
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let box_part = || CubeListBuilder::create().tex_offs(0, 0);
    mesh.add_or_replace_child(root, "head", box_part().add_box([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0]), PartPose::ZERO);
    let torso = box_part()
        .add_box([-1.5, 0.0, -1.0], [3.0, 12.0, 2.0])
        .add_box([-4.0, 1.5, -2.0], [8.0, 1.5, 4.0])
        .add_box([-4.0, 4.5, -2.0], [8.0, 1.5, 4.0])
        .add_box([-4.0, 7.5, -2.0], [8.0, 1.5, 4.0])
        .add_box([-3.5, 10.0, -1.5], [7.0, 2.0, 3.0]);
    mesh.add_or_replace_child(root, "body", torso, PartPose::ZERO);
    mesh.add_or_replace_child(root, "right_arm", box_part().add_box([-1.0, -2.0, -1.0], [2.0, ra, 2.0]), PartPose::offset(-5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "left_arm", box_part().add_box([-1.0, -2.0, -1.0], [2.0, la, 2.0]), PartPose::offset(5.0, 2.0, 0.0));
    mesh.add_or_replace_child(root, "right_leg", box_part().add_box([-1.0, 0.0, -1.0], [2.0, rl, 2.0]), PartPose::offset(-1.9, 12.0, 0.0));
    mesh.add_or_replace_child(root, "left_leg", box_part().add_box([-1.0, 0.0, -1.0], [2.0, ll, 2.0]), PartPose::offset(1.9, 12.0, 0.0));
    let mut model = LayerDefinition::create(mesh, 16, 16).bake_root();
    citizens::pose_lying_still(&mut model, &dims, head_missing);
    model
}

fn skeleton_face_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let face = CubeListBuilder::create()
        .tex_offs(0, 0)
        .add_box([-3.0, -5.0, -4.1], [2.0, 2.0, 0.2])
        .add_box([1.0, -5.0, -4.1], [2.0, 2.0, 0.2])
        .add_box([-1.0, -3.0, -4.1], [2.0, 1.0, 0.2]);
    mesh.add_or_replace_child(root, "head", face, PartPose::ZERO);
    LayerDefinition::create(mesh, 16, 16).bake_root()
}

fn draw_lying_skeleton(draw: &mut dyn BlockEntityDrawContext, look: &CorpseLook, sig: &LimbSig) {
    let Ok(mut guard) = SKELETONS.lock() else { return };
    let cache = guard.get_or_insert_with(HashMap::new);
    if cache.len() >= SKELETON_CACHE {
        cache.clear();
    }
    let key = format!("{}#{}", sig.key(), u8::from(look.head_missing));
    let model = cache.entry(key).or_insert_with(|| skeleton_model_for(sig, look.head_missing));
    draw.model_part(model, BONE_SPRITE, TINT_BONE);
    if !look.head_missing {
        if let Ok(mut fg) = SKELETON_FACE.lock() {
            let face = fg.get_or_insert_with(skeleton_face_model);
            draw.model_part(face, BONE_SPRITE, TINT_SOCKET);
        }
    }
    let armour: Vec<Worn> = if look.head_missing {
        look.armour.iter().filter(|w| w.slot != 0).cloned().collect()
    } else {
        look.armour.clone()
    };
    citizens::draw_armour(draw, model, &armour, TINT_BONE, sig);
}

pub struct CorpsePart;

#[mod_api::sunrise_part]
impl BlockPart for CorpsePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for CorpsePart {
    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        // Widen frustum bounds so a full-size lying body (~1.8 blocks) never pops out at screen edges.
        *event.bounds = [-1.5, 0.0, -1.5, 2.5, 1.0, 2.5];
    }

    fn block_entity_submit(&self, _host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Seen { look, head } = SEEN
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|m| m.get(&event.pos).cloned()))
            .unwrap_or_else(|| Seen { look: default_look_at(event.pos), head: None });
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5, 0.15, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], look.yaw, [0.0; 3]);
        draw.translate([0.0, 0.0, 0.85]);
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.scale([citizens::SCALE, citizens::SCALE, citizens::SCALE]);
        draw.scale([1.0, -1.0, -1.0]);
        draw.translate([0.0, -1.501, 0.0]);
        if look.stage >= 2 {
            let sig = body_look::decode(&look.limbs);
            draw_lying_skeleton(draw, &look, &sig);
        } else {
            let tint = corpse_tint(look.stage);
            let res = if !look.raider_kind.is_empty() {
                raider_render::draw_lying_raider(draw, &look.raider_kind, look.raider_variant, &look.armour, look.head_missing, tint)
            } else {
                let clook = to_citizen_look(&look);
                citizens::draw_lying_citizen(draw, &clook, head.as_ref(), look.head_missing, tint)
            };
            if let Err(e) = res {
                log::debug!("foundry: corpse draw at {:?}: {e}", event.pos);
            }
        }
        draw.pop();
    }
}

pub fn clear() {
    if let Ok(mut g) = SEEN.lock() {
        *g = None;
    }
}

pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<CorpseLooks>(PayloadId(NET_CORPSES.into()), |looks, cx| {
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        let stack_of = |id: &str| (!id.is_empty()).then(|| Identifier::parse(id).ok()).flatten().and_then(|id| host.item_key(&id)).and_then(|key| ItemStack::new(key, 1));
        citizens::load_assets(host, looks.all.iter().flat_map(|l| &l.armour));
        let mut seen = HashMap::with_capacity(looks.all.len());
        for look in looks.all {
            let head = look.armour.iter().find(|w| w.slot == 0 && w.asset.is_empty()).and_then(|w| stack_of(&w.item));
            seen.insert(look.pos, Seen { look, head });
        }
        if let Ok(mut g) = SEEN.lock() {
            *g = Some(seen);
        }
        Ok(())
    });
    let _ = TOKEN.set(token);
    let kind = r.block_entity_type("corpse").blocks(&["corpse"]).build();
    if let Err(e) = r.block_entity_part(&kind, CorpsePart) {
        log::warn!("foundry: corpse block entity: {e:?}");
    }
}

pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    static LAST: Mutex<Option<(CorpseLooks, u64)>> = Mutex::new(None);
    if level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    if time % 5 != 0 {
        return;
    }
    let Some(token) = TOKEN.get() else { return };
    let now = build_looks(&*host);
    let Ok(mut last) = LAST.lock() else { return };
    let changed = last.as_ref().is_none_or(|(l, at)| *l != now || time >= at + 100 || time < *at);
    if changed {
        if let Err(e) = token.send_to_all(host, &now) {
            log::warn!("foundry: corpse looks not sent: {e:?}");
        }
        *last = Some((now, time));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Kind, Side};
    use crate::core::body_look::LimbState;

    #[test]
    fn rot_tints_and_skeleton_respect_missing_limbs_and_head() {
        assert_eq!(corpse_tint(0), 0xFFFFFF);
        assert_eq!(corpse_tint(1), 0x8AA684);
        assert_eq!(corpse_tint(2), 0xD8D4C5);

        let sig = LimbSig::default().with(Kind::Leg, Side::Left, LimbState::Missing);
        let skel = skeleton_model_for(&sig, false);
        assert!(!skel.get_child("left_leg").unwrap().visible);
        assert!(skel.get_child("right_leg").unwrap().visible);
        assert!(skel.get_child("head").unwrap().visible);

        let headless = skeleton_model_for(&sig, true);
        assert!(!headless.get_child("head").unwrap().visible);
    }
}
