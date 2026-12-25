//! The lying pose and rot visuals of downed animals and bodies (client). Filled by A1.

use super::corpse::{AnimalCorpseStage, DOWN};
use crate::core::animals::corpse::is_corpse_eligible_kind;
use mod_api::*;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const CAP: usize = 512;
const SKELETON_CACHE: usize = 32;
const BONE_SPRITE: &str = "block/white_concrete";
const TINT_BONE: u32 = 0xD8D4C5;
const TINT_SOCKET: u32 = 0x2A2824;
const ROT_DUST_RGB: [f32; 3] = [0x8A as f32 / 255.0, 0xA6 as f32 / 255.0, 0x84 as f32 / 255.0];
const ROT_RANGE: f64 = 32.0;
const ROT_PARTICLE_CAP: usize = 12;

static DIMS: Mutex<Option<HashMap<u32, (f32, f32)>>> = Mutex::new(None);
static STAGES: Mutex<Option<HashMap<u32, u8>>> = Mutex::new(None);
/// The tests that set stages take turns.
#[cfg(test)]
pub(in crate::engine) static STAGES_IN_USE: Mutex<()> = Mutex::new(());
static SKELETONS: Mutex<Option<HashMap<([u16; 3], bool), (ModelPart, ModelPart)>>> = Mutex::new(None);
static DUST_KEY: OnceLock<ParticleKey> = OnceLock::new();
static TICK: AtomicU64 = AtomicU64::new(0);

pub fn register(r: &mut dyn Registrar) {
    let _ = DUST_KEY.set(r.particle_key("minecraft:dust"));
}

pub fn set_stages(entries: &[AnimalCorpseStage]) {
    let mut map = HashMap::with_capacity(entries.len());
    for e in entries {
        map.insert(e.id, e.stage);
    }
    if let Ok(mut g) = STAGES.lock() {
        *g = Some(map);
    }
}

pub fn corpse_stage(id: u32) -> Option<u8> {
    sent(id).filter(|stage| *stage < DOWN)
}

fn sent(id: u32) -> Option<u8> {
    STAGES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&id).copied())
}

/// Whether we laid the animal down: a body, or knocked out. A sleeper of another mod is neither.
pub(in crate::engine) fn is_down(id: u32) -> bool {
    sent(id).is_some()
}

/// Whether a sleeping pose of the kind may be turned onto its flank; the game's own kinds sleep in no other way.
fn may_lie(kind: &str, id: u32) -> bool {
    !crate::engine::mob_wounds::modded(kind) || is_down(id)
}

/// Whether its bones are drawn in place of its model here; a mob its own mod draws gets them there, in its own size.
fn shows_bones(kind: &str, id: u32) -> bool {
    corpse_stage(id) == Some(2) && !crate::engine::mob_wounds::draws_itself(kind)
}

pub fn clear() {
    if let Ok(mut g) = STAGES.lock() {
        *g = None;
    }
    if let Ok(mut g) = DIMS.lock() {
        *g = None;
    }
}

pub(in crate::engine) fn note(id: u32, dims: Option<(f32, f32)>) {
    let mut map = DIMS.lock().unwrap_or_else(|e| e.into_inner());
    match dims {
        Some(pair) => {
            let map = map.get_or_insert_with(HashMap::new);
            if map.len() >= CAP {
                map.clear();
            }
            map.insert(id, pair);
        }
        None => {
            if let Some(map) = map.as_mut() {
                map.remove(&id);
            }
        }
    }
}

fn noted(id: u32) -> Option<(f32, f32)> {
    DIMS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&id).copied())
}

pub fn is_biped_animal(kind: &str) -> bool {
    matches!(kind, "minecraft:chicken" | "minecraft:parrot" | "minecraft:bat")
}

/// Whether a mob's bones stand on two legs: the game's own kinds by name, another mod's by the legs of its model.
fn is_biped(kind: &str, has: impl Fn(&str) -> bool) -> bool {
    if kind.starts_with("minecraft:") {
        return is_biped_animal(kind);
    }
    has("left_leg") && !["left_front_leg", "left_hind_leg"].into_iter().any(has)
}

/// Root pose rotated 90 degrees onto its flank with feet anchored at y = 24 texels.
fn lying_pose(base: [f32; 9], width: f32, height: f32) -> PartPose {
    let (w, h) = (width * 16.0, height * 16.0);
    let mut pose = PartPose::offset_and_rotation(
        base[0] + (24.0 - h * 0.5),
        base[1] + (24.0 - w * 0.5),
        base[2],
        base[3],
        base[4],
        base[5] + FRAC_PI_2,
    );
    pose.x_scale = base[6];
    pose.y_scale = base[7];
    pose.z_scale = base[8];
    pose
}

/// The bones of an animal of that size in blocks, lying on the ground; `length` is from its nose to its rump, where known.
pub(crate) fn animal_skeleton_model(width: f32, height: f32, length: Option<f32>, biped: bool) -> (ModelPart, ModelPart) {
    let w = (width * 16.0).max(4.0);
    let h = (height * 16.0).max(4.0);
    let leg_h = (h * 0.48).max(2.0);
    let body_h = (h * 0.36).max(2.5);
    let body_y = 24.0 - leg_h - body_h;
    let body_w = (w * 0.65).max(2.5);
    let rib_t = (body_h * 0.22).max(0.8);
    let leg_t = (w * 0.14).max(1.0);
    let head_s = (w * 0.48).min(h).max(2.5);
    let body_l = length.map_or(w * 1.15, |l| l * 16.0 - head_s * 0.45).max(4.0);
    let head_y = body_y - head_s * 0.25;
    let head_z = -(body_l * 0.5 + head_s * 0.45);
    let box_part = || CubeListBuilder::create().tex_offs(0, 0);

    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let mut torso = box_part()
        .add_box([-rib_t * 0.6, body_y, -body_l * 0.5], [rib_t * 1.2, rib_t * 1.2, body_l])
        .add_box([-body_w * 0.5, body_y + rib_t * 0.4, body_l * 0.32], [body_w, body_h * 0.75, rib_t * 1.4]);
    for &frac in &[-0.32_f32, -0.08, 0.14] {
        torso = torso.add_box([-body_w * 0.5, body_y + rib_t * 0.3, body_l * frac], [body_w, body_h, rib_t]);
    }
    mesh.add_or_replace_child(root, "body", torso, PartPose::ZERO);
    mesh.add_or_replace_child(
        root,
        "head",
        box_part().add_box([-head_s * 0.5, head_y, head_z], [head_s, head_s * 0.85, head_s]),
        PartPose::ZERO,
    );
    let leg_x = (body_w * 0.42).max(leg_t * 0.7);
    let leg_y = 24.0 - leg_h;
    if biped {
        mesh.add_or_replace_child(root, "right_leg", box_part().add_box([-leg_t * 0.5, leg_y, -leg_t * 0.5], [leg_t, leg_h, leg_t]), PartPose::offset(-leg_x, 0.0, 0.0));
        mesh.add_or_replace_child(root, "left_leg", box_part().add_box([-leg_t * 0.5, leg_y, -leg_t * 0.5], [leg_t, leg_h, leg_t]), PartPose::offset(leg_x, 0.0, 0.0));
    } else {
        let fz = -body_l * 0.36;
        let bz = body_l * 0.36;
        mesh.add_or_replace_child(root, "right_front_leg", box_part().add_box([-leg_t * 0.5, leg_y, fz - leg_t * 0.5], [leg_t, leg_h, leg_t]), PartPose::offset(-leg_x, 0.0, 0.0));
        mesh.add_or_replace_child(root, "left_front_leg", box_part().add_box([-leg_t * 0.5, leg_y, fz - leg_t * 0.5], [leg_t, leg_h, leg_t]), PartPose::offset(leg_x, 0.0, 0.0));
        mesh.add_or_replace_child(root, "right_hind_leg", box_part().add_box([-leg_t * 0.5, leg_y, bz - leg_t * 0.5], [leg_t, leg_h, leg_t]), PartPose::offset(-leg_x, 0.0, 0.0));
        mesh.add_or_replace_child(root, "left_hind_leg", box_part().add_box([-leg_t * 0.5, leg_y, bz - leg_t * 0.5], [leg_t, leg_h, leg_t]), PartPose::offset(leg_x, 0.0, 0.0));
    }
    // Room for every unfolded box: a face past the sheet shows the next sprites of the atlas.
    let sheet = (2.0 * (body_w + body_l + body_h + leg_h) + 4.0 * head_s).ceil() as u32;
    let mut bones = LayerDefinition::create(mesh, sheet, sheet).bake_root();

    let mut face_mesh = MeshDefinition::new();
    let froot = face_mesh.root();
    let eye = (head_s * 0.24).max(0.6);
    let face = box_part()
        .add_box([-head_s * 0.36, head_y + head_s * 0.25, head_z - 0.1], [eye, eye, 0.2])
        .add_box([head_s * 0.36 - eye, head_y + head_s * 0.25, head_z - 0.1], [eye, eye, 0.2]);
    face_mesh.add_or_replace_child(froot, "head", face, PartPose::ZERO);
    let mut sockets = LayerDefinition::create(face_mesh, sheet, sheet).bake_root();

    // They rest on their widest bone, not on the flank the skin had.
    let half = (body_w * 0.5).max(leg_x + leg_t * 0.5).max(head_s * 0.5).max(rib_t * 0.6);
    let pose = lying_pose([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0], half / 8.0, height);
    bones.load_pose(pose);
    sockets.load_pose(pose);
    (bones, sockets)
}

pub(in crate::engine) fn draw_animal_skeleton(draw: &mut dyn BlockEntityDrawContext, width: f32, height: f32, length: Option<f32>, biped: bool) {
    let key = ([width, height, length.unwrap_or(0.0)].map(|v| (v * 100.0).round() as u16), biped);
    let Ok(mut guard) = SKELETONS.lock() else { return };
    let cache = guard.get_or_insert_with(HashMap::new);
    if cache.len() >= SKELETON_CACHE {
        cache.clear();
    }
    let (bones, sockets) = cache.entry(key).or_insert_with(|| animal_skeleton_model(width, height, length, biped));
    draw.push();
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -1.501, 0.0]);
    draw.model_part(bones, BONE_SPRITE, TINT_BONE);
    draw.model_part(sockets, BONE_SPRITE, TINT_SOCKET);
    draw.pop();
}

/// Emits green-grey rot dust over nearby rotting animal corpses (vanilla mob models lack a per-entity tint hook).
pub fn client_tick(host: &mut dyn ClientHost) {
    let tick = TICK.fetch_add(1, Ordering::Relaxed);
    if tick % 10 != 0 {
        return;
    }
    let Some(key) = DUST_KEY.get() else { return };
    let rotting: Vec<u32> = STAGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|m| m.iter().filter_map(|(&id, &st)| (st == 1).then_some(id)).collect())
        .unwrap_or_default();
    if rotting.is_empty() {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let Some(level) = player.level(&*host) else { return };
    let Some(body) = player.body(&*host) else { return };
    let Some(here) = body.entity().position(&*host) else { return };
    let (min, max) = ([here[0] - ROT_RANGE, here[1] - ROT_RANGE, here[2] - ROT_RANGE], [here[0] + ROT_RANGE, here[1] + ROT_RANGE, here[2] + ROT_RANGE]);
    let mut spots = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e: EntityRef| {
        if rotting.contains(&e.id().get()) {
            if let Some(p) = e.position(&*host) {
                spots.push((e.id().get(), p));
            }
        }
        if spots.len() >= ROT_PARTICLE_CAP { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
    });
    let options = ParticleOptions::dust(*key, ROT_DUST_RGB, 0.9);
    for (id, p) in spots {
        let Some(size) = noted(id) else { continue };
        for n in 0..2 {
            let turn = tick.wrapping_add(u64::from(id)).wrapping_add(n * 5) as f64 * 2.399_963;
            let _ = host.add_particle(&options, rot_dust_at(p, size, turn), [0.0, 0.02, 0.0]);
        }
    }
}

/// A spot just above a body lying on its side at `p`: that body is `width` high, so lower dust stays hidden inside it.
fn rot_dust_at(p: [f64; 3], (width, height): (f32, f32), turn: f64) -> [f64; 3] {
    let reach = f64::from(height) * 0.35;
    [p[0] + turn.cos() * reach, p[1] + f64::from(width) + 0.1, p[2] + turn.sin() * reach]
}

/// A1.
pub fn render(host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
    let kind = event.entity.kind;
    if !is_corpse_eligible_kind(kind) {
        note(event.entity.id, None);
        return Flow::Continue;
    }
    let Some(dims) = host.entity_type_dimensions(kind) else {
        note(event.entity.id, None);
        return Flow::Continue;
    };
    let scale = if event.entity.baby { 0.5 } else { 1.0 };
    let (w, h) = (dims.width * scale, dims.height * scale);
    note(event.entity.id, may_lie(kind, event.entity.id).then_some((w, h)));
    if shows_bones(kind, event.entity.id) {
        let biped = is_biped(kind, |part| event.model.part(part).is_some());
        draw_animal_skeleton(event.draw, w, h, None, biped);
        return Flow::Cancel;
    }
    Flow::Continue
}

/// A1.
pub fn posed(event: &mut LivingModelPosedEvent<'_>) {
    let Some(living) = event.entity.living else { return };
    if !matches!(living.pose, Pose::Sleeping) || living.bed_orientation.is_some() {
        return;
    }
    let Some((width, height)) = noted(event.entity.id) else { return };
    let root = event.model.root();
    let pose = lying_pose(*root.local_pose, width, height);
    let _ = event.model.set_pose(root.index, pose);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rot_dust_shows_above_the_lying_body() {
        for (w, h) in [(0.9, 1.4), (0.4, 0.7), (1.4, 1.4)] {
            for turn in [0.0, 1.0, 2.5, 4.0] {
                let at = rot_dust_at([10.0, 64.0, -3.0], (w, h), turn);
                assert!(at[1] > 64.0 + f64::from(w), "{w}x{h}");
                assert!((at[0] - 10.0).hypot(at[2] + 3.0) <= f64::from(h) * 0.5, "{w}x{h}");
            }
        }
    }

    #[test]
    fn lying_pose_rotates_ninety_degrees_and_places_flank_on_ground() {
        let base = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let cow = lying_pose(base, 0.9, 1.4);
        assert!((cow.x - (24.0 - 11.2)).abs() < 1e-4);
        assert!((cow.y - (24.0 - 7.2)).abs() < 1e-4);
        assert!((cow.z_rot - FRAC_PI_2).abs() < 1e-5);
        assert_eq!((cow.x_scale, cow.y_scale, cow.z_scale), (1.0, 1.0, 1.0));

        let shifted = [1.0, -2.0, 3.0, 0.1, 0.2, 0.3, 0.5, 0.5, 0.5];
        let baby = lying_pose(shifted, 0.45, 0.7);
        assert!((baby.x - (1.0 + 24.0 - 5.6)).abs() < 1e-4);
        assert!((baby.y - (-2.0 + 24.0 - 3.6)).abs() < 1e-4);
        assert!((baby.z - 3.0).abs() < 1e-4);
        assert!((baby.z_rot - (0.3 + FRAC_PI_2)).abs() < 1e-5);
        assert_eq!((baby.x_scale, baby.y_scale, baby.z_scale), (0.5, 0.5, 0.5));
    }

    #[test]
    fn animal_skeleton_models_lay_quadrupeds_and_birds_on_their_side() {
        let (cow, cow_sockets) = animal_skeleton_model(0.9, 1.4, None, false);
        assert!((cow.z_rot - FRAC_PI_2).abs() < 1e-5);
        assert!((cow_sockets.z_rot - FRAC_PI_2).abs() < 1e-5);
        assert!(cow.get_child("head").is_some());
        assert!(cow.get_child("body").is_some());
        assert!(cow.get_child("right_front_leg").is_some());
        assert!(cow.get_child("left_hind_leg").is_some());
        assert!(cow.get_child("right_leg").is_none());

        let (chicken, _) = animal_skeleton_model(0.4, 0.7, None, true);
        assert!((chicken.z_rot - FRAC_PI_2).abs() < 1e-5);
        assert!(chicken.get_child("right_leg").is_some());
        assert!(chicken.get_child("left_leg").is_some());
        assert!(chicken.get_child("right_front_leg").is_none());
        assert!(is_biped_animal("minecraft:chicken"));
        assert!(!is_biped_animal("minecraft:cow"));
    }

    /// Every corner of the bones: `[height above the ground, how far towards the feet, along the body]` in texels, with its texture spot.
    fn corners(bones: &ModelPart) -> Vec<([f32; 3], [f32; 2])> {
        let mut all = Vec::new();
        for (_, part) in bones.children() {
            for vertex in part.polygons.iter().flat_map(|p| p.vertices.iter()) {
                let [x, y, z] = vertex.pos;
                all.push(([24.0 - (bones.y + x + part.x), y + part.y - bones.x, z + part.z], [vertex.u, vertex.v]));
            }
        }
        all
    }

    #[test]
    fn bones_lie_on_the_ground_and_grow_with_the_animal() {
        let kinds = [("chicken", 0.4, 0.7, None), ("cow", 0.9, 1.4, None), ("horse", 1.4, 1.6, None), ("flat", 2.0, 0.6, Some(2.5)), ("giant", 3.2, 4.0, Some(5.0))];
        for (name, width, height, length) in kinds {
            let (bones, _) = animal_skeleton_model(width, height, length, name == "chicken");
            let all = corners(&bones);
            let ends = |i: usize| all.iter().map(|c| c.0[i]).fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)));
            let (low, high) = ends(0);
            assert!(low.abs() < 0.01, "{name}: {low} texels off the ground");
            assert!(high > width * 16.0 * 0.5 && high < width * 16.0, "{name}: {high} texels thick");
            // The legs reach out to where the feet were.
            let (back, feet) = ends(1);
            assert!((feet - height * 8.0).abs() < 0.01 && feet - back > height * 16.0 * 0.7, "{name}: {back} to {feet}");
            let (front, rear) = ends(2);
            if let Some(length) = length {
                assert!(((rear - front) / (length * 16.0) - 1.0).abs() < 0.05, "{name}: {} texels long", rear - front);
            }
            assert!(all.iter().all(|c| c.1.iter().all(|v| (0.0..=1.0).contains(v))), "{name}: the texture runs into its neighbours");
        }
    }

    #[test]
    fn a_mod_mobs_bones_have_the_legs_of_its_model() {
        let four = |part: &str| ["left_front_leg", "right_front_leg", "left_hind_leg", "right_hind_leg"].contains(&part);
        let two = |part: &str| ["left_leg", "right_leg"].contains(&part);
        assert!(!is_biped("testmod:beast", four));
        assert!(is_biped("testmod:bird", two));
        assert!(!is_biped("testmod:blob", |_| false));
        // The game's own kinds keep the bones they had, whatever their model.
        assert!(is_biped("minecraft:chicken", four) && !is_biped("minecraft:zombie", two));
    }

    #[test]
    fn only_our_downed_mod_mobs_are_laid_down_and_a_watched_kind_draws_its_own_bones() {
        let _g = STAGES_IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        struct Shelf;
        impl EntityRenderers for Shelf {
            fn register(&mut self, _entity_type: String, _renderer: std::sync::Arc<dyn EntityRenderer>) {}
        }
        struct Nothing;
        impl EntityRenderer for Nothing {
            fn submit(&self, _entity: &EntityRenderState, _draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
                Ok(())
            }
        }
        crate::engine::mob_wounds::watch_renderers(&mut Shelf, &mut |edits| {
            edits.register("testmod:lying_drawn".to_owned(), std::sync::Arc::new(Nothing));
            true
        });
        let stages = [(51, 0), (52, 2), (53, DOWN)].map(|(id, stage)| AnimalCorpseStage { id, stage });
        set_stages(&stages);
        for kind in ["testmod:lying_plain", "testmod:lying_drawn"] {
            assert_eq!([50, 51, 52, 53].map(|id| may_lie(kind, id)), [false, true, true, true], "{kind}");
        }
        assert!(may_lie("minecraft:cow", 50) && may_lie("foundry_settlements:raider", 50));
        assert_eq!([50, 51, 52, 53].map(|id| shows_bones("testmod:lying_plain", id)), [false, false, true, false]);
        assert!(shows_bones("minecraft:cow", 52) && !shows_bones("testmod:lying_drawn", 52));
        assert_eq!((corpse_stage(53), is_down(53), is_down(50)), (None, true, false));
        clear();
        assert!(!is_down(52));
    }

    #[test]
    fn synced_animal_corpse_stages_round_trip_and_clear() {
        let _g = STAGES_IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        clear();
        assert_eq!(corpse_stage(42), None);
        set_stages(&[AnimalCorpseStage { id: 42, stage: 1 }, AnimalCorpseStage { id: 43, stage: 2 }]);
        assert_eq!(corpse_stage(42), Some(1));
        assert_eq!(corpse_stage(43), Some(2));
        clear();
        assert_eq!(corpse_stage(42), None);
    }
}
