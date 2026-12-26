use super::*;
use crate::core::health::{CreatureBody, HealthData, Observed, Stage};
use crate::engine::mob_shapes::tests::{
    Flat, beast, biped, bird, clawed, crawler, flapper, heavy, scaled, scorpion, scorpions, solid,
};
use crate::engine::mob_shapes::work;
use mod_api::__private::{built, frame_model_part};

type V3 = [f32; 3];

/// What is known of a kind is shared by all of them.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

const SKIN: &str = "testmod:entity/skin";

/// The mobs a mod could add: a name, the body plan its health follows, and its boxes in texels of 1/16 block.
fn mobs() -> Vec<(&'static str, &'static str, Vec<Solid>)> {
    let side = |x: f32| solid([x, 3.0, 0.0], [3.0, 1.0, 2.0]);
    let fish = vec![
        solid([-2.0, 2.0, -6.0], [4.0, 5.0, 12.0]),
        solid([-2.0, 3.0, 6.0], [4.0, 4.0, 3.0]),
        solid([-0.5, 2.0, -10.0], [1.0, 5.0, 4.0]),
        side(-5.0),
        side(2.0),
    ];
    vec![
        ("beast", "quadruped", beast()),
        ("biped", "golem", biped()),
        ("bird", "bird", bird()),
        ("crawler", "insect", crawler()),
        ("fish", "fish", fish),
        (
            "blob",
            "slime",
            vec![solid([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0])],
        ),
    ]
}

/// Notes what reaches the screen, in the renderer's frame.
struct Canvas {
    pose: Affine,
    stack: Vec<Affine>,
    /// The mob's own boxes.
    boxes: Vec<Solid>,
    /// The corners of everything else, by sprite.
    marks: Vec<(String, Vec<V3>)>,
    light: u32,
}

impl Canvas {
    fn new() -> Canvas {
        Canvas {
            pose: Affine::NONE,
            stack: Vec::new(),
            boxes: Vec::new(),
            marks: Vec::new(),
            light: 240,
        }
    }

    fn tree(&mut self, part: &ModelPart, pose: &Affine, sprite: &str) {
        let here = stacked(pose, part);
        if sprite == SKIN {
            self.boxes
                .extend(boxes(part).filter_map(|b| Solid::new(&here, blocks(&b).0, blocks(&b).1)));
        } else {
            let corners = part
                .polygons
                .iter()
                .flat_map(|p| p.vertices.map(|v| here.point(v.pos.map(|c| c / 16.0))))
                .collect();
            self.marks.push((sprite.to_owned(), corners));
        }
        for (_, child) in part.children() {
            self.tree(child, &here, sprite);
        }
    }
}

impl BlockEntityDrawContext for Canvas {
    fn push(&mut self) {
        self.stack.push(self.pose);
    }
    fn pop(&mut self) {
        self.pose = self.stack.pop().expect("a pose nobody pushed");
    }
    fn translate(&mut self, by: V3) {
        self.pose = self.pose.then(Op::Move(by));
    }
    fn rotate_about(&mut self, axis: V3, degrees: f32, pivot: V3) {
        self.pose = self.pose.then(Op::Turn(axis, degrees, pivot));
    }
    fn scale(&mut self, by: V3) {
        self.pose = self.pose.then(Op::Scale(by));
    }
    fn light(&self) -> u32 {
        self.light
    }
    fn set_light(&mut self, light: u32) {
        self.light = light;
    }
    fn unlit(&mut self, _on: bool) {}
    fn crumbling(&mut self, _on: bool) {}
    fn still(&mut self) {}
    fn cube(&mut self, from: V3, to: V3, _faces: [Option<CubeFace<'_>>; 6], _tint: u32) -> bool {
        let (min, max) = blocks(&(from, to));
        self.boxes.extend(Solid::new(&self.pose, min, max));
        true
    }
    fn quad(&mut self, _sprite: &str, _corners: [V3; 4], _uv: [f32; 4], _tint: u32) -> bool {
        true
    }
    fn model_part(&mut self, part: &ModelPart, sprite: &str, _tint: u32) -> bool {
        let pose = self.pose;
        self.tree(part, &pose, sprite);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Cubes,
    Quads,
    /// One model of parts with names no table has.
    Tree,
}

/// A mod's renderer; `legs` swing about their upper ends, forward or back.
struct Beast {
    boxes: Vec<Solid>,
    legs: Vec<(usize, f32)>,
    how: How,
}

const FACES: [[[f32; 3]; 4]; 6] = [
    [
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
    ],
    [
        [-1.0, 1.0, 1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
    ],
    [
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ],
    [
        [1.0, 1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
    ],
    [
        [-1.0, -1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, -1.0, -1.0],
    ],
    [
        [-1.0, 1.0, -1.0],
        [-1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, -1.0],
    ],
];

/// The boxes as one model, each part hung at the upper end of its box; the names are given back by `name`.
fn tree(
    boxes: &[Solid],
    swing: impl Fn(usize) -> f32,
    name: impl Fn(usize) -> String,
) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let trunk = mesh.add_or_replace_child(
        root,
        "everything",
        CubeListBuilder::create(),
        PartPose::ZERO,
    );
    for (i, b) in boxes.iter().enumerate() {
        let ([x, y, z], [w, h, d]) = (b.at.map(|v| v * 16.0), b.half.map(|v| v * 32.0));
        let hung = CubeListBuilder::create().add_box([-w / 2.0, 0.0, -d / 2.0], [w, h, d]);
        let at = PartPose::offset_and_rotation(x, 24.016 - (y + h / 2.0), -z, swing(i), 0.0, 0.0);
        mesh.add_or_replace_child(trunk, &name(i), hung, at);
    }
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

impl EntityRenderer for Beast {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let living = entity.living.as_ref().ok_or("no mob")?;
        let step = (living.walk_animation_pos * 0.6662).cos() * 1.4 * living.walk_animation_speed;
        let swing = |i: usize| {
            self.legs
                .iter()
                .find(|l| l.0 == i)
                .map_or(0.0, |l| l.1 * step)
        };
        draw.push();
        draw.rotate_about(UP, -living.body_rot, [0.0; 3]);
        draw.scale([living.scale; 3]);
        if self.how == How::Tree {
            draw.scale([1.0, -1.0, -1.0]);
            draw.translate([0.0, -1.501, 0.0]);
            draw.model_part(
                &tree(&self.boxes, |i| -swing(i), |i| format!("piece_{i}")),
                SKIN,
                0xFFFFFF,
            );
        } else {
            for (i, b) in self.boxes.iter().enumerate() {
                draw.push();
                let hip = [b.at[0], b.high(1), b.at[2]];
                draw.rotate_about([1.0, 0.0, 0.0], -swing(i).to_degrees(), hip);
                if self.how == How::Cubes {
                    let ends = [-16.0, 16.0]
                        .map(|s| std::array::from_fn(|k| b.at[k] * 16.0 + b.half[k] * s));
                    draw.cube(ends[0], ends[1], [Some(CubeFace::new(SKIN)); 6], 0xFFFFFF);
                } else {
                    for face in FACES {
                        draw.quad(
                            SKIN,
                            face.map(|c| std::array::from_fn(|k| b.at[k] + b.half[k] * c[k])),
                            [0.0, 0.0, 16.0, 16.0],
                            0xFFFFFF,
                        );
                    }
                }
                draw.pop();
            }
        }
        draw.pop();
        Ok(())
    }
}

fn state(id: u32, turn: f32, scale: f32, walk: [f32; 2]) -> EntityRenderState {
    let living = built::LivingRenderState {
        body_rot: turn,
        y_rot: 20.0,
        x_rot: 5.0,
        death_time: 0.0,
        walk_animation_pos: walk[0],
        walk_animation_speed: walk[1],
        scale,
        age_scale: 1.0,
        is_upside_down: false,
        is_baby: false,
        is_in_water: false,
        has_red_overlay: false,
        pose: Pose::Standing,
        bed_orientation: None,
    };
    built::EntityRenderState {
        id,
        partial: 0.0,
        age: 0.0,
        yaw: turn,
        pitch: 0.0,
        position: [0.0; 3],
        size: [1.0, 1.5],
        eye_height: 1.0,
        distance_to_camera_sq: 9.0,
        living: Some(living.into()),
        tnt_fuse: None,
        orb_value: None,
        painting: None,
        item_frame: None,
        attachments: None,
        equipment: None,
    }
    .into()
}

fn wound(part: &str, tended: bool, seed: u8) -> MobWound {
    let mark = Mark {
        part: part_code(part).unwrap(),
        kind: WireKind::Cut,
        severe: false,
        tended,
        seed,
    };
    MobWound {
        marks: vec![mark.encode()],
        ..MobWound::default()
    }
}

fn drawn(
    kind: &str,
    inner: &dyn EntityRenderer,
    state: &EntityRenderState,
    effects: &Effects,
) -> Canvas {
    let mut canvas = Canvas::new();
    let living = state.living.as_ref().unwrap();
    submit_with(
        &Subject {
            kind,
            inner,
            entity: state,
            living,
            scale: living.scale,
        },
        effects,
        &mut canvas,
    )
    .unwrap();
    assert!(canvas.stack.is_empty(), "{kind}: a pose was left behind");
    canvas
}

/// The box as it stands on a mob that is `scale` times as large, turned by `turn`.
fn placed(solid: &Solid, scale: f32, turn: f32) -> Solid {
    let pose = Affine::NONE
        .then(Op::Turn(UP, -turn, [0.0; 3]))
        .then(Op::Scale([scale; 3]));
    Solid::of(
        pose.point(solid.at),
        std::array::from_fn(|i| pose.vector(solid.axes[i].map(|a| a * solid.half[i]))),
    )
    .unwrap()
}

/// How far a point lies outside a box, in texels.
fn outside(solid: &Solid, p: V3) -> f32 {
    let off: V3 = std::array::from_fn(|i| p[i] - solid.at[i]);
    (0..3)
        .map(|k| (0..3).map(|i| off[i] * solid.axes[k][i]).sum::<f32>().abs() - solid.half[k])
        .fold(f32::MIN, f32::max)
        * 16.0
}

fn outer_parts(plan: &str) -> Vec<String> {
    let path = format!("data/foundry_settlements/foundry_health/body/{plan}.json");
    let plan: crate::core::health::Plan =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    CreatureBody::from_plan("test", &plan, 1.0)
        .parts
        .iter()
        .filter(|p| !p.inside)
        .map(|p| p.name.clone())
        .collect()
}

#[test]
fn every_part_of_every_plan_is_marked_on_its_box_of_a_mod_mob() {
    let _alone = alone();
    let (turn, scale) = (37.0, 1.5);
    for (name, plan, boxes) in mobs() {
        let build = Build::new(&boxes).unwrap();
        for how in [How::Cubes, How::Quads, How::Tree] {
            let kind = format!("testmod:{name}_{how:?}");
            let renderer = Beast {
                boxes: boxes.clone(),
                legs: Vec::new(),
                how,
            };
            for part in outer_parts(plan) {
                let on = placed(&boxes[build.host(&boxes, &part).solid], scale, turn);
                for (tended, seed) in [(false, 0), (false, 7), (true, 3)] {
                    let effects = Effects {
                        wounds: Some(wound(&part, tended, seed)),
                        ..Effects::default()
                    };
                    let canvas =
                        drawn(&kind, &renderer, &state(1, turn, scale, [0.0; 2]), &effects);
                    let points: Vec<V3> = canvas
                        .marks
                        .iter()
                        .flat_map(|(_, p)| p.iter().copied())
                        .collect();
                    assert!(
                        !points.is_empty(),
                        "{kind} {part} {tended} {seed}: nothing is drawn"
                    );
                    let far = points
                        .iter()
                        .map(|p| outside(&on, *p))
                        .fold(f32::MIN, f32::max);
                    // A bandage stands a little further out than a cut, on both edges of a corner.
                    assert!(
                        far < if tended { 0.6 } else { 0.2 } * scale,
                        "{kind} {part} {tended} {seed}: {far} texels off"
                    );
                }
            }
        }
    }
}

#[test]
fn a_mod_mob_lies_on_its_flank_with_its_wounds_on_it() {
    let _alone = alone();
    let (turn, scale) = (-70.0, 2.0);
    let boxes = beast();
    for how in [How::Cubes, How::Tree] {
        let renderer = Beast {
            boxes: boxes.clone(),
            legs: Vec::new(),
            how,
        };
        let mut state = state(2, turn, scale, [0.0; 2]);
        state.living.as_mut().unwrap().pose = Pose::Sleeping;
        let effects = Effects {
            lying: true,
            wounds: Some(wound("rear_right_leg", false, 2)),
            ..Effects::default()
        };
        let canvas = drawn(
            &format!("testmod:sleeper_{how:?}"),
            &renderer,
            &state,
            &effects,
        );
        // Into the body's frame: what was up lies to the left, what was left lies below, as the game's own models do.
        let body = Affine::NONE.then(Op::Turn(UP, turn, [0.0; 3]));
        for (was, is) in boxes.iter().zip(&canvas.boxes) {
            let at = body.point(is.at);
            let want = [was.at[1] - 0.75, 0.375 - was.at[0], was.at[2]].map(|v| v * scale);
            assert!(
                (0..3).all(|i| (at[i] - want[i]).abs() < 1e-3),
                "{how:?}: {at:?} is not {want:?}"
            );
        }
        let low = canvas
            .boxes
            .iter()
            .map(|b| b.low(1))
            .fold(f32::MAX, f32::min);
        assert!(
            low.abs() < 1e-3,
            "{how:?}: it lies on the ground, not {low} off it"
        );
        let leg = Build::new(&boxes)
            .unwrap()
            .host(&boxes, "rear_right_leg")
            .solid;
        assert!(!canvas.marks.is_empty());
        for p in canvas.marks.iter().flat_map(|(_, p)| p) {
            assert!(
                outside(&canvas.boxes[leg], *p) < 0.4,
                "{how:?}: the wound stays on the leg"
            );
        }
    }
}

#[test]
fn a_hurt_leg_of_a_mod_mob_limps_as_a_cows_does() {
    let _alone = alone();
    let boxes = beast();
    let build = Build::new(&boxes).unwrap();
    // Right front, left front, right hind, left hind; the diagonal pairs swing together.
    let legs = vec![(4, 1.0), (5, -1.0), (6, -1.0), (7, 1.0)];
    let (turn, scale, code) = (25.0, 1.5, 3);
    let body = Affine::NONE.then(Op::Turn(UP, turn, [0.0; 3]));
    for how in [How::Cubes, How::Quads, How::Tree] {
        let renderer = Beast {
            boxes: boxes.clone(),
            legs: legs.clone(),
            how,
        };
        let kind = format!("testmod:limper_{how:?}");
        let state = state(3, turn, scale, [0.0, 0.5]);
        let mut canvas = Canvas::new();
        let mut watch = Recorder::new(
            &mut canvas,
            Mode::Draw,
            Affine::NONE.then(Op::Turn(UP, turn, [0.0; 3])),
        );
        renderer.submit(&state, &mut watch).unwrap();
        let sound: Vec<Solid> = watch.finish().iter().map(|d| d.solid).collect();
        assert_eq!(sound.len(), boxes.len(), "{kind}");

        let living = state.living.as_ref().unwrap();
        let mob = Subject {
            kind: &kind,
            inner: &renderer,
            entity: &state,
            living,
            scale,
        };
        let look = mob.look(&state, &mut canvas);
        let steps = mob
            .known(look.len(), &state, &mut canvas, |known, _| {
                Steps::new(&look, known, code, living, scale)
            })
            .flatten()
            .unwrap();
        let mut limps = Recorder::new(&mut canvas, Mode::Limp(&steps), body);
        renderer.submit(&state, &mut limps).unwrap();
        let hurt: Vec<Solid> = limps.finish().iter().map(|d| d.solid).collect();
        assert_eq!(hurt.len(), sound.len(), "{kind}");

        let texel = scale / 16.0;
        let dip = limp::quad_dip(code, 0.0, 0.5);
        assert!(dip > 0.0);
        for i in [0, 1, 2, 3] {
            assert!(
                (sound[i].at[1] - hurt[i].at[1] - dip * texel).abs() < 1e-3,
                "{kind}: box {i} drops with the body"
            );
        }
        for (nth, (left, row)) in [(true, 0), (false, 0), (true, 1), (false, 1)]
            .into_iter()
            .enumerate()
        {
            let leg = build.leg(left, row, 2).unwrap();
            let ((hip, before), (lifted, after)) = (
                build.swing(&sound, leg).unwrap(),
                build.swing(&hurt, leg).unwrap(),
            );
            let (want, up) = limp::quad_leg(before, 0.0, limp::amount(code, nth), 0.5, 0.0);
            assert!(
                (after - want).abs() < 2e-3,
                "{kind} leg {nth}: {before} becomes {after}, not {want}"
            );
            assert!(
                (lifted[1] - hip[1] + up * texel).abs() < 2e-3,
                "{kind} leg {nth}: lifted by {}",
                lifted[1] - hip[1]
            );
        }
        // What the screen gets is what was worked out.
        if how != How::Quads {
            let shown = drawn(
                &kind,
                &renderer,
                &state,
                &Effects {
                    limp: code,
                    ..Effects::default()
                },
            );
            for (seen, worked) in shown.boxes.iter().zip(&hurt) {
                let at = body.point(seen.at);
                assert!(
                    (0..3).all(|k| (at[k] - worked.at[k]).abs() < 1e-3),
                    "{kind}: {at:?} is not {:?}",
                    worked.at
                );
            }
        }
    }
    // Two legs, or six, keep their gait, as a chicken and a spider do.
    for (name, boxes) in [
        ("bird", bird()),
        ("biped", biped()),
        ("blob", vec![boxes[0]]),
    ] {
        let known = Known::new(&boxes, 1.0).unwrap();
        assert!(!known.four_legged(), "{name}");
    }
}

#[test]
fn a_mod_mobs_bones_and_a_bites_lunge() {
    let _alone = alone();
    for (name, _, boxes) in mobs() {
        let renderer = Beast {
            boxes: boxes.clone(),
            legs: Vec::new(),
            how: How::Cubes,
        };
        let kind = format!("testmod:bones_{name}");
        let state = state(4, 0.0, 1.0, [0.0; 2]);
        let bones = drawn(
            &kind,
            &renderer,
            &state,
            &Effects {
                bones: true,
                lying: true,
                ..Effects::default()
            },
        );
        assert!(
            bones.boxes.is_empty() && !bones.marks.is_empty(),
            "{kind}: bones alone"
        );
        let rest = RESTS.lock().unwrap().as_ref().unwrap()[&(kind.clone(), false)];
        assert_eq!(rest.biped, matches!(name, "bird" | "biped"), "{kind}");
        let ahead = drawn(
            &kind,
            &renderer,
            &state,
            &Effects {
                lunge: 0.3,
                ..Effects::default()
            },
        );
        let far = ahead.boxes[0].at[2] - boxes[0].at[2];
        assert!((far - 0.3).abs() < 1e-4, "{kind}: {far}");
    }
}

/// Draws what no sane renderer does.
struct Strange(u8);

impl EntityRenderer for Strange {
    fn submit(
        &self,
        _entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let face = [Some(CubeFace::new(SKIN)); 6];
        match self.0 {
            0 => {}
            1 => {
                draw.cube([f32::NAN; 3], [1.0; 3], face, 0);
                draw.cube([4.0; 3], [4.0; 3], face, 0);
                draw.cube([0.0; 3], [f32::INFINITY; 3], face, 0);
            }
            2 => {
                // Takes back a pose it was only lent, and leaves its own behind.
                draw.pop();
                draw.pop();
                draw.push();
                draw.translate([1.0, 0.0, 0.0]);
                draw.push();
                draw.scale([0.0; 3]);
                draw.cube([0.0; 3], [8.0; 3], face, 0);
            }
            3 => {
                for _ in 0..2 * MAX_BOXES {
                    draw.cube([-8.0, 0.0, -8.0], [8.0, 16.0, 8.0], face, 0);
                }
            }
            _ => {
                draw.push();
                draw.translate([0.0, 0.5, 0.0]);
                return Err("it gave up".to_owned());
            }
        }
        Ok(())
    }
}

#[test]
fn strange_renderers_draw_nothing_wrong_and_never_panic() {
    let _alone = alone();
    for way in 0..5 {
        let mut state = state(5, 10.0, 1.0, [1.0, 1.0]);
        let mut canvas = Canvas::new();
        for sleeping in [false, true] {
            if sleeping {
                state.living.as_mut().unwrap().pose = Pose::Sleeping;
            }
            let effects = Effects {
                wounds: Some(wound("head", false, 1)),
                limp: 255,
                lying: sleeping,
                ..Effects::default()
            };
            let living = state.living.as_ref().unwrap();
            let answer = submit_with(
                &Subject {
                    kind: &format!("testmod:strange_{way}"),
                    inner: &Strange(way),
                    entity: &state,
                    living,
                    scale: 1.0,
                },
                &effects,
                &mut canvas,
            );
            assert_eq!(answer.is_err(), way == 4);
            assert!(canvas.stack.is_empty(), "{way}: every pose is taken back");
        }
        assert_eq!(canvas.marks.is_empty(), way != 3, "{way}");
        assert!(
            canvas
                .marks
                .iter()
                .flat_map(|(_, p)| p)
                .flatten()
                .all(|v| v.is_finite()),
            "{way}"
        );
    }
}

#[test]
fn a_sound_mob_reaches_its_own_renderer_as_it_is() {
    let _alone = alone();
    struct Same(EntityRenderState);
    impl EntityRenderer for Same {
        fn submit(
            &self,
            entity: &EntityRenderState,
            draw: &mut dyn BlockEntityDrawContext,
        ) -> Result<(), String> {
            assert!(entity == &self.0);
            draw.set_light(7);
            Ok(())
        }
    }
    let state = state(0xFFFF_FFF0, 0.0, 1.0, [0.5, 1.0]);
    assert_eq!(
        Effects::of(&state, state.living.as_ref().unwrap()),
        Effects::default()
    );
    let mut canvas = Canvas::new();
    Watched {
        kind: "testmod:sound".to_owned(),
        inner: Arc::new(Same(state.clone())),
    }
    .submit(&state, &mut canvas)
    .unwrap();
    // The light would have been put back had anything been laid over it.
    assert_eq!(canvas.light, 7);
    assert!(
        !KNOWN
            .lock()
            .unwrap()
            .iter()
            .flatten()
            .any(|(key, _)| key.0 == "testmod:sound")
    );
}

#[test]
fn renderers_of_other_mods_are_watched_and_ours_are_left_alone() {
    #[derive(Default)]
    struct Shelf(Vec<String>);
    impl EntityRenderers for Shelf {
        fn register(&mut self, entity_type: String, _renderer: Arc<dyn EntityRenderer>) {
            self.0.push(entity_type);
        }
    }
    let mut shelf = Shelf::default();
    let ours = "foundry_settlements:colonist";
    let answer = watch_renderers(&mut shelf, &mut |edits| {
        for kind in ["testmod:watched", ours, "minecraft:arrow"] {
            edits.register(kind.to_owned(), Arc::new(Strange(0)));
        }
        true
    });
    assert!(answer);
    assert_eq!(shelf.0, ["testmod:watched", ours, "minecraft:arrow"]);
    assert!(
        draws_itself("testmod:watched") && !draws_itself(ours) && !draws_itself("minecraft:arrow")
    );
    // The game forgets what a failed listener registered.
    assert!(!watch_renderers(&mut shelf, &mut |edits| {
        edits.register("testmod:dropped".to_owned(), Arc::new(Strange(0)));
        false
    }));
    assert!(!draws_itself("testmod:dropped"));
}

/// A missing method would panic in the other mod's renderer, in its name.
#[test]
fn every_call_of_the_draw_context_is_passed_on() {
    let context =
        std::fs::read_to_string(".sunrise/sdk/api/crates/sunrise-mod-vocab/src/host/draw.rs")
            .unwrap();
    let own = include_str!("../drawn.rs");
    let methods = |text: &str, from: &str| -> std::collections::BTreeSet<String> {
        let body = text.split_once(from).unwrap().1;
        let end = body.find("\n}").unwrap();
        let calls = body[..end]
            .lines()
            .filter_map(|l| l.strip_prefix("    fn "));
        calls
            .map(|l| l.split(['(', '<']).next().unwrap().to_owned())
            .collect()
    };
    let wanted = methods(&context, "pub trait BlockEntityDrawContext {");
    assert!(wanted.len() > 25 && wanted.contains("textured_quad"));
    assert_eq!(
        methods(own, "impl BlockEntityDrawContext for Recorder<'_> {"),
        wanted
    );
}

#[test]
fn the_mixin_names_its_helper_and_the_helper_our_function() {
    let manifest = include_str!("../../../../sunrise-mod.toml");
    let helper = include_str!("../../../mixins/mob_renderers.rs");
    assert!(
        manifest.contains("helper = \"src/mixins/mob_renderers.rs\"")
            && manifest.contains("::native_register_entity_renderers\"")
    );
    assert!(
        helper.contains("mod_foundry_settlements::watch_renderers(")
            && helper.contains("ControlFlow::Break(())")
    );
}

const ALL: Showing = [u64::MAX; MAX_BOXES / 64];

/// The posed parts of a model, and the names of the hidden ones, as the game lends them.
struct Frame(Vec<(String, Option<usize>, [f32; 9])>, Vec<&'static str>);

impl Frame {
    fn new(root: &ModelPart) -> Frame {
        fn add(
            part: &ModelPart,
            name: &str,
            parent: Option<usize>,
            out: &mut Vec<(String, Option<usize>, [f32; 9])>,
        ) {
            let pose = [
                part.x,
                part.y,
                part.z,
                part.x_rot,
                part.y_rot,
                part.z_rot,
                part.x_scale,
                part.y_scale,
                part.z_scale,
            ];
            out.push((name.to_owned(), parent, pose));
            let at = out.len() - 1;
            for (name, child) in part.children() {
                add(child, name, Some(at), out);
            }
        }
        let mut all = Vec::new();
        add(root, "root", None, &mut all);
        Frame(all, Vec::new())
    }
}

impl FrameModel for Frame {
    fn root(&self) -> FrameModelPart<'_> {
        self.part_at(0).unwrap()
    }
    fn part(&self, name: &str) -> Option<FrameModelPart<'_>> {
        self.part_at(self.0.iter().position(|p| p.0 == name)?)
    }
    fn part_at(&self, index: usize) -> Option<FrameModelPart<'_>> {
        let (name, parent, pose) = self.0.get(index)?;
        Some(frame_model_part(
            index,
            name,
            *parent,
            None,
            None,
            pose,
            !self.1.contains(&name.as_str()),
        ))
    }
}

#[test]
fn a_model_with_odd_part_names_is_read_by_its_boxes() {
    for (name, plan, boxes) in mobs() {
        let root = tree(&boxes, |_| 0.0, |i| format!("odd_{i}"));
        let (mut baked, build, frame) = (
            Baked::new(&root),
            Build::new(&boxes).unwrap(),
            Frame::new(&root),
        );
        for part in outer_parts(plan) {
            let host = build.host(&boxes, &part).solid;
            let state = state(6, 0.0, 1.0, [0.0; 2]);
            let seen = wound(&part, false, 4);
            let mut canvas = Canvas::new();
            baked.draw(
                &Marked {
                    entity: &state,
                    living: state.living.as_ref().unwrap(),
                    seen: &seen,
                    scale: 1.0,
                },
                &frame,
                &mut canvas,
            );
            assert!(!canvas.marks.is_empty(), "{name} {part}");
            for p in canvas.marks.iter().flat_map(|(_, p)| p) {
                assert!(
                    outside(&boxes[host], *p) < 0.2,
                    "{name} {part}: on another box"
                );
            }
        }
    }
    // Known names say more than the boxes do.
    let boxes = beast();
    let named = tree(
        &boxes,
        |_| 0.0,
        |i| {
            ["body", "tail", "nozzle", "head"]
                .get(i)
                .map_or_else(|| format!("odd_{i}"), |n| (*n).to_owned())
        },
    );
    let mut named = Baked::new(&named);
    let named = named.view(ALL);
    let head = named.frames.cube(named.parts["head"].solid).unwrap();
    assert_eq!(head.part, "head");
    // Two parts of one name cannot be told apart, and a model may have no box at all.
    let bones = |names: [&str; 2]| {
        ModelPart::new(
            Vec::new(),
            names
                .map(|n| (n.to_owned(), tree(&boxes, |_| 0.0, |i| format!("same_{i}"))))
                .into(),
            PartPose::ZERO,
        )
    };
    assert!(Baked::new(&bones(["a", "b"])).view(ALL).parts.is_empty());
    assert!(
        Baked::new(&ModelPart::new(Vec::new(), Vec::new(), PartPose::ZERO))
            .view(ALL)
            .parts
            .is_empty()
    );
}

struct NoStock;
impl StockLayerDraw for NoStock {
    fn draw_stock_layer(&mut self, _layer: StockLayer) -> Result<(), String> {
        Err("none here".to_owned())
    }
}

#[derive(Default)]
struct Layers {
    kinds: Vec<String>,
    added: Vec<(String, Arc<dyn EntityRenderLayer>)>,
}

impl EntityLayers for Layers {
    fn entity_types(&self) -> &[String] {
        &self.kinds
    }
    fn is_living(&self, entity_type: &str) -> bool {
        entity_type != "testmod:cart"
    }
    fn player_models(&self) -> &[PlayerModel] {
        &[]
    }
    fn has_mod_renderer(&self, entity_type: &str) -> bool {
        entity_type == "testmod:drawn"
    }
    fn stock_layers(&self, _target: &LayerTarget) -> &[StockLayer] {
        &[]
    }
    fn hide(&mut self, _target: LayerTarget, _layer: StockLayer) -> Result<(), String> {
        Ok(())
    }
    fn add(
        &mut self,
        target: LayerTarget,
        layer: Arc<dyn EntityRenderLayer>,
    ) -> Result<(), String> {
        let LayerTarget::Entity(kind) = target else {
            return Err("not a mob".to_owned());
        };
        self.added.push((kind, layer));
        Ok(())
    }
}

/// The one test that uses the shared lists of wounds, models and bakes.
#[test]
fn a_mod_mob_on_the_games_body_shows_the_same_wounds() {
    let _alone = alone();
    let kinds = [
        "minecraft:wolf",
        "minecraft:cod",
        "testmod:beast",
        "testmod:cart",
        "testmod:drawn",
        "foundry_settlements:colonist",
    ];
    let mut layers = Layers {
        kinds: kinds.map(str::to_owned).to_vec(),
        added: Vec::new(),
    };
    super::super::register_layers(&mut layers);
    let layer = |kind: &str| {
        layers
            .added
            .iter()
            .find(|l| l.0 == kind)
            .map(|l| l.1.clone())
    };
    for kind in [
        "minecraft:cod",
        "testmod:cart",
        "testmod:drawn",
        "foundry_settlements:colonist",
    ] {
        assert!(layer(kind).is_none(), "{kind}");
    }
    let vanilla = [
        "body",
        "head",
        "nose",
        "tail",
        "right_front_leg",
        "left_front_leg",
        "right_hind_leg",
        "left_hind_leg",
    ];
    let wolf = tree(&beast(), |_| 0.0, |i| vanilla[i].to_owned());
    *GEOMETRY.lock().unwrap() = Some(bake_all(|name| {
        (name == "minecraft:wolf#main").then(|| wolf.clone())
    }));
    let frame = Frame::new(&wolf);
    let id = 0xFFFF_FF07;
    let seen = MobWound {
        id,
        marks: ["left_eye", "torso", "rear_left_leg", "nose"]
            .iter()
            .flat_map(|p| wound(p, false, 5).marks)
            .collect(),
        ..MobWound::default()
    };
    *SEEN.lock().unwrap() = Some(received(MobWounds { all: vec![seen] }));
    let marks = |kind: &str| {
        let mut canvas = Canvas::new();
        layer(kind)
            .unwrap()
            .submit(
                &state(id, 0.0, 1.0, [0.0; 2]),
                Some(&frame),
                &mut canvas,
                &mut NoStock,
            )
            .unwrap();
        canvas.marks
    };
    let game = marks("minecraft:wolf");
    assert!(game.len() >= 3);
    // The game names the body it draws the mob with, its own namespace or not.
    for body in ["wolf#main", "minecraft:wolf#main"] {
        clear();
        note_model(id, body);
        note_model(id, "wolf#armor");
        assert_eq!(marks("testmod:beast"), game, "{body}");
    }
    // Without a name the model a mod bakes for its kind is asked for, and drawn once it is there.
    clear();
    assert!(marks("testmod:beast").is_empty());
    assert!(
        WANTED
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .contains("testmod:beast#main")
    );
    insert(
        &BAKED,
        CACHE,
        "testmod:beast#main".to_owned(),
        Some(Baked::new(&wolf)),
    );
    assert!(marks("testmod:beast").len() >= 3);
    insert(&BAKED, CACHE, "testmod:beast#main".to_owned(), None);
    assert!(marks("testmod:beast").is_empty());
    // The next resource load starts over.
    super::super::register_layers(&mut Layers::default());
    assert!(BAKED.lock().unwrap().is_none() && KNOWN.lock().unwrap().is_none());
    super::super::clear();
    assert!(wounds_of(id).is_none() && MODELS.lock().unwrap().is_none());
}

#[test]
fn the_games_bodies_are_known_by_the_names_of_their_models() {
    for (name, kind, baby) in [
        ("wolf", "minecraft:wolf", false),
        ("minecraft:cat_baby", "minecraft:cat", true),
        ("zombie", "minecraft:zombie", false),
        ("parrot", "minecraft:parrot", false),
        ("villager", "minecraft:villager", false),
    ] {
        let (at, young) = game_model(name).unwrap();
        assert_eq!((KINDS[at].0, young), (kind, baby));
    }
    assert!(game_model("testmod:wolf").is_none() && game_model("hovercraft").is_none());
}

#[test]
fn the_server_sends_the_wounds_of_every_mods_mobs() {
    for kind in ["testmod:beast", "testmod:bird", "minecraft:cow"] {
        assert!(draws(kind), "{kind}");
    }
    for kind in [
        "foundry_settlements:colonist",
        "minecraft:arrow",
        "nonsense",
        "",
    ] {
        assert!(!draws(kind), "{kind}");
    }
    let plan = |name: &str| {
        std::fs::read_to_string(format!(
            "data/foundry_settlements/foundry_health/body/{name}.json"
        ))
        .unwrap()
    };
    let plans: Vec<(String, String)> = ["quadruped", "bird", "insect", "fish", "slime", "golem"]
        .iter()
        .map(|p| (format!("body/{p}"), plan(p)))
        .collect();
    let (data, problems) = HealthData::load(
        plans
            .iter()
            .map(|(id, text)| ("foundry_settlements", id.as_str(), text.as_str())),
    );
    assert!(problems.is_empty(), "{problems:?}");
    let beast = Observed {
        tagged: None,
        max_health: 20.0,
        width: 1.4,
        height: 1.5,
        monster: false,
        animal: true,
        aquatic: false,
        ambient: false,
        misc: false,
        undead: false,
        arthropod: false,
    };
    let kinds = [
        ("testmod:beast", beast, "rear_left_leg"),
        (
            "testmod:bird",
            Observed {
                width: 0.5,
                height: 0.8,
                ..beast
            },
            "beak",
        ),
        (
            "testmod:biped",
            Observed {
                width: 0.6,
                height: 1.9,
                ..beast
            },
            "left_hand",
        ),
        (
            "testmod:crawler",
            Observed {
                arthropod: true,
                ..beast
            },
            "leg_6",
        ),
        // A tag names the plan whatever the size says; the marks bring its part names along.
        (
            "testmod:vulture",
            Observed {
                tagged: Some(crate::core::health::BIRD),
                ..beast
            },
            "beak",
        ),
        (
            "testmod:fish",
            Observed {
                aquatic: true,
                ..beast
            },
            "left_fin",
        ),
    ];
    for (id, (kind, observed, part)) in kinds.into_iter().enumerate() {
        let mut body = CreatureBody::from_creature(
            &data.creature(kind, || Some(observed)).unwrap(),
            Stage::Adult,
        );
        let hurt = body
            .parts
            .iter_mut()
            .find(|p| p.name == part)
            .unwrap_or_else(|| panic!("{kind} has no {part}"));
        hurt.marks = MARK_CUT;
        let sent = MobWounds {
            all: vec![MobWound {
                id: id as u32,
                marks: encode_body(&body, 9),
                ..MobWound::default()
            }],
        };
        let got = received(sent);
        let mark = Mark::decode(got[&(id as u32)].marks[0]).unwrap();
        assert_eq!(
            (PARTS[mark.part].0, mark.kind),
            (part, WireKind::Cut),
            "{kind}"
        );
    }
}

#[test]
fn a_kind_forgotten_while_it_walks_is_learnt_standing() {
    let _alone = alone();
    let (kind, swing) = ("testmod:walker", [0.0, 0.5]);
    let renderer = Beast {
        boxes: beast(),
        legs: vec![(5, 1.0)],
        how: How::Cubes,
    };
    let state = state(8, 0.0, 1.0, swing);
    let effects = Effects {
        limp: 3,
        ..Effects::default()
    };
    let first = drawn(kind, &renderer, &state, &effects).boxes;
    *KNOWN.lock().unwrap() = None;
    assert_eq!(drawn(kind, &renderer, &state, &effects).boxes, first);
}

#[test]
fn the_server_follows_only_what_lives_of_another_mods_kinds() {
    assert!(followed("testmod:beast", || true) && !followed("testmod:cart", || false));
    // The game's own kinds are a list, and nothing is asked of them.
    assert!(followed("minecraft:cow", || panic!("asked")));
    assert!(!followed("minecraft:arrow", || true));
    assert!(!followed("foundry_settlements:colonist", || true));
}

/// Shows these wounds on a mob, as the server's message does.
fn hurt(id: u32, wound: MobWound) {
    let all = vec![MobWound { id, ..wound }];
    *SEEN.lock().unwrap() = Some(received(MobWounds { all }));
}

#[test]
fn each_effect_is_found_by_what_the_server_sent() {
    let _alone = alone();
    let _stages = lying_client::STAGES_IN_USE.lock();
    let id = 0xFFFF_FE00;
    let of = |state: &EntityRenderState| Effects::of(state, state.living.as_ref().unwrap());
    let none = Effects::default();
    let mut walks = state(id, 0.0, 1.0, [0.0, 0.5]);
    let stands = state(id, 0.0, 1.0, [0.0; 2]);
    assert_eq!(of(&walks), none);

    let cut = wound("torso", false, 1);
    hurt(id, cut.clone());
    let wounds = Some(MobWound { id, ..cut });
    assert_eq!(
        of(&stands),
        Effects {
            wounds,
            ..none.clone()
        }
    );
    let mut dead = stands.clone();
    dead.living.as_mut().unwrap().death_time = 3.0;
    assert_eq!(of(&dead), none);
    hurt(id, MobWound::default());
    assert_eq!(of(&stands), none);

    limp::show(id, 3);
    assert_eq!(
        of(&walks),
        Effects {
            limp: 3,
            ..none.clone()
        }
    );
    assert_eq!(of(&stands), none);
    walks.living.as_mut().unwrap().walk_animation_pos = f32::NAN;
    assert_eq!(of(&walks), none);

    // Its own sleep is not ours to change; a body or a knocked out mob lies.
    let mut sleeps = stands.clone();
    sleeps.living.as_mut().unwrap().pose = Pose::Sleeping;
    lying_client::clear();
    assert_eq!(of(&sleeps), none);
    let sent = |stage| {
        lying_client::set_stages(&[crate::engine::animals::corpse::AnimalCorpseStage { id, stage }])
    };
    for (stage, bones) in [(0, false), (1, false), (2, true), (3, false)] {
        sent(stage);
        assert_eq!(
            of(&sleeps),
            Effects {
                lying: true,
                bones,
                ..none.clone()
            },
            "{stage}"
        );
        assert_eq!(of(&stands).bones, bones, "{stage}");
        assert!(!of(&stands).lying, "{stage}");
    }
    lying_client::clear();

    action_poses::bite(id);
    let mut bites = stands.clone();
    bites.age = 10.0;
    assert_eq!(of(&bites), none);
    bites.age = 14.0;
    assert!((of(&bites).lunge - 0.3).abs() < 1e-4);
    bites.age = 18.0;
    assert_eq!(of(&bites), none);
}

#[test]
fn a_watched_renderer_shows_the_wounds_until_our_drawing_fails() {
    let _alone = alone();
    let (kind, id) = ("testmod:guarded", 0xFFFF_FE01);
    let inner = Beast {
        boxes: beast(),
        legs: Vec::new(),
        how: How::Cubes,
    };
    let watched = Watched {
        kind: kind.to_owned(),
        inner: Arc::new(inner),
    };
    let state = state(id, 30.0, 1.0, [0.0; 2]);
    let shown = || {
        let mut canvas = Canvas::new();
        watched.submit(&state, &mut canvas).unwrap();
        (canvas.boxes.len(), canvas.marks.len())
    };
    hurt(id, wound("torso", false, 1));
    assert!(shown().0 == 8 && shown().1 > 0);
    let failed = guarded(kind, || {
        let _held = KNOWN.lock();
        panic!("ours");
    });
    assert!(failed.is_err() && has_failed(kind) && !has_failed("testmod:other"));
    // Other kinds keep their effects, and this one its own look.
    assert!(!KNOWN.is_poisoned());
    assert_eq!(shown(), (8, 0));
    super::super::register_layers(&mut Layers::default());
    assert!(shown().1 > 0);
}

/// Turns by the yaw of the entity, as the example of the game's own guide does.
struct ByYaw(Beast);

impl EntityRenderer for ByYaw {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let mut state = entity.clone();
        state.living.as_mut().ok_or("no mob")?.body_rot = entity.yaw;
        self.0.submit(&state, draw)
    }
}

#[test]
fn a_mob_first_seen_turning_is_learnt_facing_ahead() {
    let _alone = alone();
    let boxes = beast();
    let renderer = ByYaw(Beast {
        boxes: boxes.clone(),
        legs: Vec::new(),
        how: How::Cubes,
    });
    let mut state = state(12, 0.0, 1.0, [0.0; 2]);
    state.yaw = 90.0;
    let leg = Build::new(&boxes)
        .unwrap()
        .host(&boxes, "front_left_leg")
        .solid;
    let effects = Effects {
        wounds: Some(wound("front_left_leg", false, 2)),
        ..Effects::default()
    };
    let canvas = drawn("testmod:by_yaw", &renderer, &state, &effects);
    assert!(!canvas.marks.is_empty());
    for p in canvas.marks.iter().flat_map(|(_, p)| p) {
        assert!(outside(&canvas.boxes[leg], *p) < 0.2);
    }
}

/// Draws nothing until its model is there.
struct Late(AtomicBool, Beast);

impl EntityRenderer for Late {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        if self.0.load(Ordering::Relaxed) {
            self.1.submit(entity, draw)
        } else {
            Ok(())
        }
    }
}

#[test]
fn a_renderer_that_draws_nothing_at_first_is_learnt_when_it_does() {
    let _alone = alone();
    let kind = "testmod:late";
    let late = Late(
        AtomicBool::new(false),
        Beast {
            boxes: biped(),
            legs: Vec::new(),
            how: How::Cubes,
        },
    );
    let state = state(13, 0.0, 1.0, [0.0; 2]);
    let effects = Effects {
        bones: true,
        ..Effects::default()
    };
    let known = || {
        RESTS
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|m| m.get(&(kind.to_owned(), false)).copied())
    };
    assert!(!drawn(kind, &late, &state, &effects).marks.is_empty());
    assert!(known().is_none());
    late.0.store(true, Ordering::Relaxed);
    drawn(kind, &late, &state, &effects);
    assert!(known().is_some_and(|rest| rest.biped && rest.size.is_some()));
}

/// Draws its mob from a pose `up` blocks above the feet.
struct Raised(Beast, f32);

impl EntityRenderer for Raised {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        draw.push();
        draw.translate([0.0, self.1, 0.0]);
        let answer = self.0.submit(entity, draw);
        draw.pop();
        answer
    }
}

/// The lowest and the highest of `values`.
fn ends(values: impl Iterator<Item = f32>) -> [f32; 2] {
    values.fold([f32::MAX, f32::MIN], |[low, high], v| {
        [low.min(v), high.max(v)]
    })
}

#[test]
fn bones_and_bodies_lie_on_the_ground_as_large_as_the_mob() {
    let _alone = alone();
    let large = |boxes: Vec<Solid>, by: f32| -> Vec<Solid> {
        let larger = |b: &Solid| Solid {
            at: b.at.map(|v| v * by),
            half: b.half.map(|v| v * by),
            ..*b
        };
        boxes.iter().map(larger).collect()
    };
    let lowered = |mut boxes: Vec<Solid>, by: f32| {
        for b in &mut boxes {
            b.at[1] -= by;
        }
        boxes
    };
    // Name, its boxes as they stand, those its renderer draws, the scale of its pose, how far that is raised, and how.
    let cases = [
        ("small", beast(), beast(), 1.0, 0.0, How::Cubes),
        (
            "big",
            large(beast(), 3.5),
            large(beast(), 3.5),
            1.0,
            0.0,
            How::Cubes,
        ),
        ("scaled", large(beast(), 3.0), beast(), 3.0, 0.0, How::Cubes),
        (
            "raised",
            large(beast(), 3.0),
            lowered(large(beast(), 3.0), 1.5),
            1.0,
            1.5,
            How::Cubes,
        ),
        ("model", large(beast(), 2.0), beast(), 2.0, 0.0, How::Tree),
        (
            "flat",
            large(crawler(), 2.0),
            crawler(),
            2.0,
            0.0,
            How::Cubes,
        ),
        ("bird", large(bird(), 2.0), bird(), 2.0, 0.0, How::Cubes),
    ];
    for (name, stands, boxes, scale, up, how) in cases {
        let renderer = Raised(
            Beast {
                boxes,
                legs: Vec::new(),
                how,
            },
            up,
        );
        let kind = format!("testmod:remains_{name}");
        let build = Build::new(&stands).unwrap();
        let mut own = vec![build.body];
        own.extend(build.head);
        own.extend(build.legs.iter().flat_map(|l| l.boxes.iter().copied()));
        let span = |axis: usize| {
            let of = |i: &usize| [stands[*i].low(axis), stands[*i].high(axis)];
            let [low, high] = ends(own.iter().flat_map(of));
            high - low
        };
        let mut state = state(6, 0.0, scale, [0.0; 2]);
        state.living.as_mut().unwrap().pose = Pose::Sleeping;
        let bones = Effects {
            bones: true,
            lying: true,
            ..Effects::default()
        };
        let canvas = drawn(&kind, &renderer, &state, &bones);
        let along = |axis: usize| {
            ends(
                canvas
                    .marks
                    .iter()
                    .flat_map(|(_, p)| p.iter().map(move |c| c[axis])),
            )
        };
        let [low, high] = along(1);
        assert!(
            low.abs() < 0.01,
            "{name}: the bones are {low} off the ground"
        );
        let wide = (high - low) / (2.0 * stands[build.body].reach(0));
        assert!(
            (0.5..1.05).contains(&wide),
            "{name}: {wide} of the trunk's width"
        );
        let [front, rear] = along(2);
        let long = (rear - front) / span(2);
        assert!((0.9..1.1).contains(&long), "{name}: {long} of its length");
        let [back, feet] = along(0);
        let tall = (feet - back) / span(1);
        assert!((0.7..1.1).contains(&tall), "{name}: {tall} of its height");

        let lying = Effects {
            lying: true,
            ..Effects::default()
        };
        let canvas = drawn(&kind, &renderer, &state, &lying);
        // Wings and the like lie flat beside it, so they do not count.
        let of = |i: &usize| [canvas.boxes[*i].low(1), canvas.boxes[*i].high(1)];
        let [low, high] = ends(own.iter().flat_map(of));
        assert!(
            low.abs() < 2e-3,
            "{name}: the body is {low} off the ground, up to {high}"
        );
    }
}

/// A mob with a trunk, a head and legs of three nested boxes each, a wing over either flank and an ear over either cheek.
fn nested() -> Vec<Solid> {
    let mut all = vec![
        solid([-7.0, 14.0, -13.0], [14.0, 18.0, 26.0]),
        solid([-9.0, 15.0, -14.0], [18.0, 15.0, 28.0]),
        solid([-11.0, 16.0, -12.0], [22.0, 11.0, 24.0]),
        solid([-5.0, 22.0, 14.0], [10.0, 14.0, 14.0]),
        solid([-6.0, 23.0, 14.5], [12.0, 11.0, 13.0]),
        solid([-7.0, 24.0, 15.0], [14.0, 8.0, 12.0]),
    ];
    for (min, size) in [
        ([11.0, 18.0, -8.0], [1.0, 8.0, 10.0]),
        ([7.0, 26.0, 16.0], [1.0, 7.0, 3.0]),
        ([3.0, 0.0, 5.0], [6.0, 16.0, 6.0]),
        ([2.5, 1.0, 4.5], [7.0, 10.0, 7.0]),
        ([2.0, 2.0, 4.0], [8.0, 7.0, 8.0]),
        ([3.0, 0.0, -11.0], [6.0, 16.0, 6.0]),
        ([2.5, 1.0, -11.5], [7.0, 10.0, 7.0]),
        ([2.0, 2.0, -12.0], [8.0, 7.0, 8.0]),
    ] {
        let [x, y, z]: V3 = min;
        all.push(solid([-x - size[0], y, z], size));
        all.push(solid(min, size));
    }
    all
}

/// Points all over the four corners `quad`, and the way it faces.
fn spread(quad: &[V3]) -> (Vec<V3>, V3) {
    let mix = |a: V3, b: V3, t: f32| -> V3 { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
    let points = (0..=8)
        .flat_map(|i| (0..=8).map(move |j| (i as f32 / 8.0, j as f32 / 8.0)))
        .map(|(s, t)| mix(mix(quad[0], quad[1], s), mix(quad[3], quad[2], s), t))
        .collect();
    let [u, w]: [V3; 2] = [quad[1], quad[3]].map(|to| std::array::from_fn(|i| to[i] - quad[0][i]));
    let normal: V3 = std::array::from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        u[j] * w[k] - u[k] * w[j]
    });
    let long = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    (points, normal.map(|v| v / long))
}

#[test]
fn a_mark_on_nested_boxes_lies_on_the_outermost_one() {
    let _alone = alone();
    let boxes = nested();
    let legs = ["front_left", "front_right", "rear_left", "rear_right"];
    let parts: Vec<String> = ["torso", "head", "neck", "left_eye", "right_ear", "nose"]
        .map(String::from)
        .into_iter()
        .chain(
            legs.iter()
                .flat_map(|l| [format!("{l}_leg"), format!("{l}_foot")]),
        )
        .collect();
    let kinds = [
        (WireKind::Cut, false),
        (WireKind::Burn, false),
        (WireKind::Infection, false),
        (WireKind::Bleeding, false),
        (WireKind::Scar, false),
        (WireKind::Cut, true),
    ];
    let mut wrong = Vec::new();
    for how in [How::Cubes, How::Tree] {
        let renderer = Beast {
            boxes: boxes.clone(),
            legs: Vec::new(),
            how,
        };
        for part in &parts {
            for (kind, tended) in kinds {
                let mut sides = HashSet::new();
                for seed in 0..16 {
                    let mark = Mark {
                        part: part_code(part).unwrap(),
                        kind,
                        severe: true,
                        tended,
                        seed,
                    };
                    let effects = Effects {
                        wounds: Some(MobWound {
                            marks: vec![mark.encode()],
                            ..MobWound::default()
                        }),
                        ..Effects::default()
                    };
                    let state = state(1, 0.0, 1.0, [0.0; 2]);
                    let canvas = drawn(
                        &format!("testmod:stack_{how:?}"),
                        &renderer,
                        &state,
                        &effects,
                    );
                    let quads = canvas.marks.iter().flat_map(|(_, p)| p.chunks(4));
                    let (mut hidden, mut count) = (0, 0);
                    for quad in quads {
                        let (points, normal) = spread(quad);
                        // A bandage goes under the wings and over the legs.
                        let own = |i: usize| match () {
                            _ if !tended => true,
                            _ if part == "torso" => i < 3,
                            _ if part.ends_with("leg") || part.ends_with("foot") => i >= 10,
                            _ => (3..6).contains(&i),
                        };
                        for p in points {
                            count += 1;
                            let over: V3 = std::array::from_fn(|i| p[i] + normal[i] * 0.5 / 16.0);
                            let at = if tended { p } else { over };
                            let mut near = boxes.iter().enumerate().filter(|(i, _)| own(*i));
                            hidden += usize::from(
                                near.any(|(_, b)| outside(b, p).min(outside(b, at)) < 0.0),
                            );
                        }
                        let way = (0..3)
                            .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
                            .unwrap();
                        sides.insert((way, normal[way] > 0.0));
                    }
                    if hidden > 0 || count == 0 {
                        wrong.push(format!(
                            "{how:?} {part} {kind:?} {tended} {seed}: {hidden} of {count}"
                        ));
                    }
                }
                let all: &[(usize, bool)] = match part.as_str() {
                    "torso" | "head" => &[(0, false), (0, true), (1, true)],
                    leg if leg.ends_with("leg") => &[(0, false), (0, true), (2, false), (2, true)],
                    _ => &[],
                };
                for side in all.iter().filter(|s| !sides.contains(*s)) {
                    wrong.push(format!(
                        "{how:?} {part} {kind:?} {tended}: never on {side:?}"
                    ));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(40)]
    );
}

#[test]
fn frost_covers_the_outermost_of_nested_boxes() {
    let _alone = alone();
    let boxes = nested();
    let renderer = Beast {
        boxes: boxes.clone(),
        legs: Vec::new(),
        how: How::Cubes,
    };
    for part in ["torso", "head", "front_left_leg", "rear_right_foot"] {
        let mark = Mark {
            part: part_code(part).unwrap(),
            kind: WireKind::Frostbite,
            severe: true,
            tended: false,
            seed: 3,
        };
        let effects = Effects {
            wounds: Some(MobWound {
                marks: vec![mark.encode()],
                ..MobWound::default()
            }),
            ..Effects::default()
        };
        let canvas = drawn(
            "testmod:frost",
            &renderer,
            &state(1, 0.0, 1.0, [0.0; 2]),
            &effects,
        );
        for side in [[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]] {
            let seen = canvas
                .marks
                .iter()
                .flat_map(|(_, p)| p.chunks(4))
                .any(|quad| {
                    let (points, normal) = spread(quad);
                    let faces = (0..3).map(|i| normal[i] * side[i]).sum::<f32>() > 0.9;
                    let open = points.iter().filter(|p| {
                        let over: V3 = std::array::from_fn(|i| p[i] + normal[i] * 0.5 / 16.0);
                        boxes
                            .iter()
                            .all(|b| outside(b, **p) > 0.0 && outside(b, over) > 0.0)
                    });
                    faces && open.count() > points.len() / 3
                });
            assert!(seen, "{part} {side:?}");
        }
    }
}

#[test]
fn a_part_of_one_box_is_marked_where_it_always_was() {
    for (name, plan, boxes) in mobs() {
        let mut known = Known::new(&boxes, 1.0).unwrap();
        for part in outer_parts(plan) {
            let (code, host) = (part_code(&part).unwrap(), known.build.host(&boxes, &part));
            let cube = cube_of_solid(&boxes[host.solid], known.unit);
            let (spot, limb) = spot_on(code, host.found, host.foot, &cube);
            for seed in 0..16 {
                let old = place(&cube, code, spot, limb, false, seed);
                let new = known.frames.fix(code, host, false, seed);
                assert_eq!(new.first().map(|f| f.at), old, "{name} {part} {seed}");
                assert!(
                    new.iter()
                        .all(|f| f.solid == host.solid && f.cube == cube && f.round.is_none()),
                    "{name} {part} {seed}: {:?}",
                    new[0].band
                );
            }
        }
    }
}

#[test]
fn a_baked_model_of_nested_boxes_is_marked_on_the_outermost_too() {
    let boxes = nested();
    let mut baked = Baked::new(&tree(&boxes, |_| 0.0, |i| format!("piece_{i}")));
    let baked = baked.view(ALL);
    for (part, own) in [
        ("torso", 0..3),
        ("head", 3..6),
        ("left_eye", 3..6),
        ("front_left_leg", 10..22),
        ("rear_right_foot", 10..22),
    ] {
        let code = part_code(part).unwrap();
        for seed in 0..16 {
            let found = baked.frames.fix(code, baked.parts[part], false, seed);
            let (first, solids) = (&found[0], &baked.frames.solids);
            let on = |p: V3| on_body(&solids[first.solid], &first.cube, p);
            for lift in [OFFSET, 0.5, 1.0] {
                let p = on(first.at.middle(lift));
                let clear = solids.iter().all(|b| outside(b, p) > 0.0);
                assert!(clear, "{part} {seed} {lift}");
            }
            let site = Site {
                cube: first.round.as_ref().unwrap(),
                code,
                spot: first.spot,
                limb: first.limb,
                at: first.at,
                over: None,
                skin: 0.0,
            };
            for cloth in dressing(&site, BANDAGE) {
                let [x, y, w, h] = cloth.rect;
                let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
                    .map(|p| on(cloth.grid.point(p, cloth.lift)));
                let (points, _) = spread(&corners);
                let clear = |p: &V3| solids[own.clone()].iter().all(|b| outside(b, *p) > 0.0);
                assert!(points.iter().all(clear), "{part} {seed}: under a box");
            }
        }
    }
}

#[test]
fn a_box_a_model_hides_takes_no_mark_and_covers_none() {
    let mut boxes = beast();
    boxes.extend([
        solid([-7.5, 10.5, -10.5], [15.0, 13.0, 21.0]),
        solid([-5.0, 15.0, 8.0], [10.0, 10.0, 8.0]),
    ]);
    let vanilla = |i: usize| ["body", "head"].get(i).map(|n| (*n).to_owned());
    for named in [false, true] {
        let name = |i: usize| match i {
            8 => "wool".to_owned(),
            9 => "mask".to_owned(),
            _ => vanilla(i)
                .filter(|_| named)
                .unwrap_or_else(|| format!("odd_{i}")),
        };
        let mut dressed = Baked::new(&tree(&boxes, |_| 0.0, name));
        let mut bare = Baked::new(&tree(&boxes[..8], |_| 0.0, name));
        let mut frame = Frame::new(&tree(&boxes, |_| 0.0, name));
        let marks = |baked: &mut Baked, frame: &Frame, part: &str, tended: bool, seed: u8| {
            let state = state(6, 0.0, 1.0, [0.0; 2]);
            let seen = wound(part, tended, seed);
            let mut canvas = Canvas::new();
            let mob = Marked {
                entity: &state,
                living: state.living.as_ref().unwrap(),
                seen: &seen,
                scale: 1.0,
            };
            baked.draw(&mob, frame, &mut canvas);
            canvas.marks
        };
        for part in [
            "torso",
            "head",
            "neck",
            "left_eye",
            "tail",
            "front_left_leg",
            "rear_right_foot",
        ] {
            for (tended, seed) in (0..16).flat_map(|seed| [(false, seed), (true, seed)]) {
                frame.1 = vec!["wool", "mask"];
                let shorn = marks(&mut dressed, &frame, part, tended, seed);
                assert!(
                    !shorn.is_empty(),
                    "{named} {part} {tended} {seed}: nothing is drawn"
                );
                assert_eq!(
                    shorn,
                    marks(&mut bare, &frame, part, tended, seed),
                    "{part}"
                );
                frame.1 = Vec::new();
                let woolly = marks(&mut dressed, &frame, part, tended, seed);
                let over = |p: &V3| boxes.iter().all(|b| outside(b, *p) > 0.0);
                assert!(!woolly.is_empty());
                if !tended && ["torso", "head"].contains(&part) {
                    assert!(
                        woolly.iter().all(|(_, p)| p.iter().all(over)),
                        "{named} {part} {seed}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_bandage_touches_the_skin_on_every_side() {
    let _alone = alone();
    let mut tufted = beast();
    tufted.push(solid([-1.0, 20.0, 11.0], [2.0, 9.0, 2.0]));
    for (name, boxes, own) in [
        ("nested", nested(), vec![3, 4, 5]),
        ("tufted", tufted, vec![1, 8]),
    ] {
        for part in [
            "torso",
            "head",
            "neck",
            "right_ear",
            "front_left_leg",
            "rear_right_foot",
        ] {
            let head = ["head", "right_ear"].contains(&part);
            for (how, seed) in (0..16).flat_map(|seed| [(How::Cubes, seed), (How::Tree, seed)]) {
                let renderer = Beast {
                    boxes: boxes.clone(),
                    legs: Vec::new(),
                    how,
                };
                let effects = Effects {
                    wounds: Some(wound(part, true, seed)),
                    ..Effects::default()
                };
                let state = state(1, 0.0, 1.0, [0.0; 2]);
                let canvas = drawn(
                    &format!("testmod:{name}_{how:?}"),
                    &renderer,
                    &state,
                    &effects,
                );
                // By the way it faces, how far out it is, and on a head its height.
                let mut nearest: HashMap<(usize, bool, i32, i32), f32> = HashMap::new();
                for quad in canvas.marks.iter().flat_map(|(_, p)| p.chunks(4)) {
                    let (points, normal) = spread(quad);
                    let way = (0..3)
                        .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
                        .unwrap();
                    for p in points {
                        let texel = |i: usize| p[i] * 16.0;
                        let row = if head && way != 1 {
                            (texel(1) * 2.0).floor() as i32
                        } else {
                            0
                        };
                        let key = (
                            way,
                            normal[way] > 0.0,
                            (texel(way) * 4.0).round() as i32,
                            row,
                        );
                        let far = (0..boxes.len())
                            .filter(|i| !head || own.contains(i))
                            .map(|i| outside(&boxes[i], p))
                            .fold(f32::MAX, f32::min);
                        let best = nearest.entry(key).or_insert(f32::MAX);
                        *best = best.min(far);
                    }
                }
                assert!(!nearest.is_empty());
                // Round the skull, not the tuft.
                let skull = |k: &(usize, bool, i32, i32)| k.0 == 0 && k.2.abs() >= 16;
                assert!(!head || nearest.keys().any(skull), "{name} {part} {seed}");
                for (side, far) in nearest {
                    assert!(
                        far < 0.6,
                        "{name} {part} {how:?} {seed}: {side:?} hangs {far} texels off"
                    );
                }
            }
        }
    }
}

#[test]
fn a_flat_box_has_the_texels_of_the_mob() {
    let fin = solid([0.0, 0.0, 0.0], [0.0, 8.0, 4.0]);
    for unit in [0.2, 1.0, 3.0] {
        let by = texels(&fin, &cube_of_solid(&fin, unit));
        for v in by {
            assert!((v - 16.0 / unit).abs() < 1e-2, "{unit} {by:?}");
        }
    }
}

#[test]
fn a_model_that_shows_ever_new_boxes_is_not_learnt_without_end() {
    let boxes = beast();
    let mut baked = Baked::new(&tree(&boxes, |_| 0.0, |i| format!("odd_{i}")));
    let count = |baked: &mut Baked, sets: u64| {
        for set in 0..sets {
            baked.view([set, 0, 0, 0]);
        }
        baked.views.len()
    };
    assert_eq!(count(&mut baked, 200), VIEWS);
    assert_eq!(count(&mut baked, 200), VIEWS);
}

#[test]
fn a_mark_stays_where_it_is_however_many_sets_of_boxes_a_model_shows() {
    const TUFTS: [&str; 7] = [
        "tuft_0", "tuft_1", "tuft_2", "tuft_3", "tuft_4", "tuft_5", "tuft_6",
    ];
    let mut boxes = beast();
    for n in 0..7 {
        let z = -8.0 + 2.3 * n as f32;
        boxes.push(solid([-6.5, 13.0, z], [13.0, 9.5, 2.0]));
    }
    let name = |i: usize| match i.checked_sub(8) {
        Some(n) => TUFTS[n].to_owned(),
        None => format!("odd_{i}"),
    };
    let mut baked = Baked::new(&tree(&boxes, |_| 0.0, name));
    let mut frame = Frame::new(&tree(&boxes, |_| 0.0, name));
    let (state, mut seen) = (state(14, 0.0, 1.0, [0.0; 2]), HashMap::new());
    for set in (0..128_u32).chain((0..128).rev()) {
        let hidden = TUFTS.iter().enumerate().filter(|(n, _)| set >> n & 1 == 0);
        frame.1 = hidden.map(|(_, name)| *name).collect();
        // One that has seen no other set.
        let mut fresh = Baked::new(&tree(&boxes, |_| 0.0, name));
        for part in ["torso", "head", "front_left_leg"] {
            let wound = wound(part, false, 3);
            let mut canvas = Canvas::new();
            let mob = Marked {
                entity: &state,
                living: state.living.as_ref().unwrap(),
                seen: &wound,
                scale: 1.0,
            };
            baked.draw(&mob, &frame, &mut canvas);
            assert!(!canvas.marks.is_empty(), "{set} {part}: it is gone");
            let alone = seen.entry((set, part)).or_insert_with(|| {
                let mut canvas = Canvas::new();
                fresh.draw(&mob, &frame, &mut canvas);
                canvas.marks
            });
            assert_eq!(*alone, canvas.marks, "{set} {part}: it jumped");
        }
    }
    assert_eq!(baked.views.len(), VIEWS);
}

/// Draws one box more on the screen than when it is only looked at.
struct Shy(Beast, std::sync::atomic::AtomicUsize);

impl EntityRenderer for Shy {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        self.1.fetch_add(1, Ordering::Relaxed);
        draw.set_light(7);
        if draw.light() == 7 {
            draw.cube([-1.0; 3], [1.0; 3], [Some(CubeFace::new(SKIN)); 6], 0);
        }
        self.0.submit(entity, draw)
    }
}

#[test]
fn a_mob_that_is_drawn_unlike_it_is_learnt_is_not_learnt_every_frame() {
    let _alone = alone();
    let beast = Beast {
        boxes: beast(),
        legs: Vec::new(),
        how: How::Cubes,
    };
    let shy = Shy(beast, std::sync::atomic::AtomicUsize::new(0));
    let state = state(15, 0.0, 1.0, [0.0; 2]);
    let effects = Effects {
        wounds: Some(wound("torso", false, 1)),
        ..Effects::default()
    };
    let frame = || {
        let from = shy.1.load(Ordering::Relaxed);
        let canvas = drawn("testmod:shy", &shy, &state, &effects);
        assert_eq!(canvas.boxes.len(), 9);
        shy.1.load(Ordering::Relaxed) - from
    };
    assert!(frame() > 1);
    assert_eq!([frame(), frame(), frame()], [1; 3]);
    super::super::register_layers(&mut Layers::default());
    assert!(frame() > 1, "a resource load gives it another try");
}

#[test]
fn a_bird_with_toes_walks_on_two_legs() {
    let _alone = alone();
    let boxes = clawed();
    assert!(!Known::new(&boxes, 1.0).unwrap().four_legged());
    let renderer = Beast {
        boxes: boxes.clone(),
        legs: Vec::new(),
        how: How::Cubes,
    };
    let kind = "testmod:clawed";
    let state = state(16, 0.0, 1.0, [0.0, 0.5]);
    let draw = |effects: Effects| drawn(kind, &renderer, &state, &effects);
    let sound = draw(Effects {
        lunge: 0.1,
        ..Effects::default()
    });
    let limps = draw(Effects {
        lunge: 0.1,
        limp: 3,
        ..Effects::default()
    });
    assert_eq!(limps.boxes, sound.boxes);
    draw(Effects {
        bones: true,
        ..Effects::default()
    });
    let rest = RESTS.lock().unwrap().as_ref().unwrap()[&(kind.to_owned(), false)];
    assert!(rest.biped);
}

/// Boxes heaped on each other, each turned another way.
fn heap(count: usize, size: f32, turned: bool) -> Vec<Solid> {
    (0..count)
        .map(|i| {
            let n = i as f32;
            let pose = if turned {
                Affine::NONE
                    .then(Op::Turn(UP, n * 7.0, [0.0; 3]))
                    .then(Op::Turn([1.0, 0.0, 0.0], n * 3.0, [0.0; 3]))
            } else {
                Affine::NONE
            };
            let half = [
                size + (n * 0.37) % 2.0,
                size + (n * 0.53) % 2.0,
                size + (n * 0.71) % 2.0,
            ];
            let [low, high] = [-1.0, 1.0].map(|s| half.map(|h| s * h / 16.0));
            Solid::new(&pose, low, high).unwrap()
        })
        .collect()
}

/// A trunk and a head with as many flat boxes beside them as there can be, down to the ground; `knit` ones touch.
fn swarm(knit: bool) -> Vec<Solid> {
    let mut all = beast();
    all.truncate(2);
    let step = if knit { 1.5 } else { 3.0 };
    for i in 0..MAX_BOXES - 2 {
        let [row, column, layer] = [i / 2 % 4, i / 8 % 8, i / 64].map(|n| n as f32 * step);
        let (x, z) = (6.0 + row, -9.0 + column);
        let x = if i % 2 == 0 { x } else { -x - 2.0 };
        all.push(solid([x, layer, z], [2.0, 1.0, 2.0]));
    }
    all
}

/// A trunk under a pile of as many sheets as there can be.
fn pile() -> Vec<Solid> {
    let mut all = beast();
    all.truncate(2);
    all.extend((0..MAX_BOXES - 2).map(|i| {
        let up = 22.0 + 0.01 * i as f32;
        solid([-4.0, up, -8.0], [8.0, 0.0, 14.0])
    }));
    all
}

#[test]
fn the_most_boxes_there_can_be_are_learnt_with_bounded_work() {
    // About half as much again as was counted: to learn it, for the first mark on a part, for one more.
    let mobs = [
        (heap(MAX_BOXES, 8.0, false), [250_000, 110_000, 30_000]),
        (heap(MAX_BOXES, 8.0, true), [250_000, 450_000, 90_000]),
        (
            heap(MAX_BOXES, 60.0, false),
            [250_000, 1_700_000, 1_600_000],
        ),
        (heap(MAX_BOXES, 60.0, true), [250_000, 1_500_000, 300_000]),
        (swarm(false), [700_000, 3_000, 400]),
        (swarm(true), [600_000, 3_000, 400]),
        (pile(), [110_000, 21_000, 2_500]),
    ];
    let mut over = Vec::new();
    for (nth, (boxes, most)) in mobs.into_iter().enumerate() {
        let poses = vec![boxes.clone(); AGES.len()];
        let (mut known, learnt) = work::of(|| {
            let (_, build) = Build::agreed(&poses).unwrap();
            Known::of(build, &boxes, 1.0).unwrap()
        });
        let mut done = [learnt, 0, 0];
        for part in ["torso", "head", "left_eye", "front_left_leg", "left_foot"] {
            let code = part_code(part).unwrap();
            for seed in 0..2 {
                let host = known.build.host(&boxes, part);
                let before = known.frames.looks.len();
                let (_, by) = work::of(|| known.frames.fix(code, host, false, seed));
                let again = usize::from(known.frames.looks.len() == before);
                done[1 + again] = by.max(done[1 + again]);
            }
        }
        println!("{nth}: {done:?} of {most:?}");
        if done.iter().zip(&most).any(|(done, most)| done > most) {
            over.push((nth, done, most));
        }
    }
    assert!(over.is_empty(), "{over:?}");
}

/// A mob whose boxes stand another way at every age.
struct Restless(fn(f32) -> Vec<Solid>);

impl EntityRenderer for Restless {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let turn = entity.living.as_ref().ok_or("no mob")?.body_rot;
        draw.push();
        draw.rotate_about(UP, -turn, [0.0; 3]);
        for b in (self.0)(entity.age) {
            for face in FACES {
                let corner = |c: V3| -> V3 {
                    std::array::from_fn(|i| {
                        b.at[i] + (0..3).map(|k| b.axes[k][i] * b.half[k] * c[k]).sum::<f32>()
                    })
                };
                draw.quad(SKIN, face.map(corner), [0.0, 0.0, 16.0, 16.0], 0xFFFFFF);
            }
        }
        draw.pop();
        Ok(())
    }
}

fn swinging(age: f32) -> Vec<Solid> {
    heavy(25.0 * (age * 0.09).sin(), 30.0 * (age * 0.067).sin())
}

fn flapping(age: f32) -> Vec<Solid> {
    flapper(55.0 * (age * 0.3).sin())
}

#[test]
fn a_leg_is_the_same_whenever_a_mob_is_first_seen() {
    let _alone = alone();
    let heavy: (&str, fn(f32) -> Vec<Solid>, &[(&str, &[usize])]) = (
        "heavy",
        swinging,
        &[
            ("front_left_leg", &[12, 14, 16]),
            ("front_right_foot", &[11, 13, 15]),
            ("rear_left_leg", &[18, 20, 22]),
        ],
    );
    let flapper: (&str, fn(f32) -> Vec<Solid>, &[(&str, &[usize])]) = (
        "flapper",
        flapping,
        &[
            ("left_leg", &[10]),
            ("right_leg", &[9]),
            ("left_foot", &[12]),
        ],
    );
    for (name, boxes, parts) in [heavy, flapper] {
        for seen in (0..12).map(|n| n as f32 * 9.0) {
            *KNOWN.lock().unwrap() = None;
            *RESTS.lock().unwrap() = None;
            let mut state = state(21, 0.0, 1.0, [0.0; 2]);
            for (part, own) in parts {
                for (age, (tended, seed)) in [seen, seen + 5.0, seen + 31.0]
                    .into_iter()
                    .flat_map(|age| [(false, 1), (true, 6)].map(|w| (age, w)))
                {
                    state.age = age;
                    let effects = Effects {
                        wounds: Some(wound(part, tended, seed)),
                        ..Effects::default()
                    };
                    let kind = format!("testmod:{name}");
                    let canvas = drawn(&kind, &Restless(boxes), &state, &effects);
                    let now = boxes(age);
                    assert!(!canvas.marks.is_empty());
                    for p in canvas.marks.iter().flat_map(|(_, p)| p) {
                        let far = own
                            .iter()
                            .map(|&i| outside(&now[i], *p))
                            .fold(f32::MAX, f32::min);
                        assert!(
                            far < 2.0,
                            "{name} {part} first seen {seen}, at {age}: {far} off"
                        );
                    }
                }
            }
        }
    }
}

/// A trunk of over a thousand times the texels of the thin slab on its back, on four legs.
fn vast(_: f32) -> Vec<Solid> {
    let mut all = vec![
        solid([-16.0, 20.0, -24.0], [32.0, 32.0, 48.0]),
        solid([-8.0, 34.0, 24.0], [16.0, 16.0, 12.0]),
        solid([-7.0, 52.0, -12.0], [14.0, 0.5, 20.0]),
    ];
    for (x, z) in [(-16.0, 14.0), (8.0, 14.0), (-16.0, -22.0), (8.0, -22.0)] {
        all.push(solid([x, 0.0, z], [8.0, 20.0, 8.0]));
    }
    all
}

#[test]
fn frost_and_a_bandage_cross_a_slab_on_the_back() {
    let _alone = alone();
    crosses_the_slab("testmod:slab", |_| heavy(0.0, 0.0), 10);
    crosses_the_slab("testmod:vast", vast, 2);
}

fn crosses_the_slab(name: &str, boxes: fn(f32) -> Vec<Solid>, slab: usize) {
    let renderer = Restless(boxes);
    let boxes = boxes(0.0);
    let slab = &boxes[slab];
    for (kind, tended) in [(WireKind::Frostbite, false), (WireKind::Cut, true)] {
        for seed in 0..16 {
            let mark = Mark {
                part: part_code("torso").unwrap(),
                kind,
                severe: true,
                tended,
                seed,
            };
            let effects = Effects {
                wounds: Some(MobWound {
                    marks: vec![mark.encode()],
                    ..MobWound::default()
                }),
                ..Effects::default()
            };
            let state = state(22, 0.0, 1.0, [0.0; 2]);
            let canvas = drawn(name, &renderer, &state, &effects);
            // Over the middle of the slab, right on its upper side.
            let over = |p: &V3| {
                let lift = p[1] * 16.0 - slab.high(1) * 16.0;
                lift > 0.0 && lift < 0.6 && p[0].abs() * 16.0 < 1.0
            };
            let quads = canvas.marks.iter().flat_map(|(_, p)| p.chunks(4));
            let crossed = quads
                .map(spread)
                .any(|(points, normal)| normal[1].abs() > 0.9 && points.iter().any(over));
            let near = |p: &V3| p[2] > slab.low(2) && p[2] < slab.high(2);
            let beside = tended && !canvas.marks.iter().any(|(_, p)| p.iter().any(near));
            assert!(crossed || beside, "{kind:?} {seed}");
        }
    }
}

/// How far the points of `quad` lie over the nearest of the quads `on` that face the same way, in texels.
fn over(quad: &[V3], on: &[&[V3]]) -> Option<f32> {
    let (points, normal) = spread(quad);
    let mut most = 0.0_f32;
    for p in points {
        let above = on.iter().filter_map(|cloth| {
            let (_, facing) = spread(cloth);
            let dot = |a: V3, b: V3| (0..3).map(|i| a[i] * b[i]).sum::<f32>();
            let less = |a: V3, b: V3| -> V3 { std::array::from_fn(|i| a[i] - b[i]) };
            let (u, v) = (less(cloth[1], cloth[0]), less(cloth[3], cloth[0]));
            let at = less(p, cloth[0]);
            let within = |side: V3| {
                let share = dot(at, side) / dot(side, side);
                (-0.01..=1.01).contains(&share)
            };
            let lift = dot(at, normal) * 16.0;
            (dot(facing, normal) > 0.99 && within(u) && within(v) && lift > 0.0).then_some(lift)
        });
        most = most.max(above.min_by(f32::total_cmp)?);
    }
    Some(most)
}

#[test]
fn the_blood_of_a_deep_cut_on_a_head_lies_on_the_cloth_over_it() {
    let _alone = alone();
    let vast: fn(f32) -> Vec<Solid> = vast;
    let mobs: [(&str, fn(f32) -> Vec<Solid>); 5] = [
        ("beast", |_| beast()),
        ("nested", |_| nested()),
        ("heavy", |_| heavy(0.0, 0.0)),
        ("vast", vast),
        ("clawed", |_| clawed()),
    ];
    for (name, boxes) in mobs {
        for severe in [false, true] {
            for seed in 0..16 {
                let mark = Mark {
                    part: part_code("head").unwrap(),
                    kind: WireKind::Cut,
                    severe,
                    tended: true,
                    seed,
                };
                let effects = Effects {
                    wounds: Some(MobWound {
                        marks: vec![mark.encode()],
                        ..MobWound::default()
                    }),
                    ..Effects::default()
                };
                let state = state(23, 0.0, 1.0, [0.0; 2]);
                let kind = format!("testmod:stained_{name}");
                let canvas = drawn(&kind, &Restless(boxes), &state, &effects);
                let of = |sprite: &str| -> Vec<&[V3]> {
                    let own = canvas
                        .marks
                        .iter()
                        .filter(|(name, _)| name.contains(sprite));
                    own.flat_map(|(_, p)| p.chunks(4)).collect()
                };
                let (cloth, blood) = (of("bandage"), of("stain"));
                assert!(!cloth.is_empty(), "{name} {seed}");
                assert_eq!(blood.is_empty(), !severe, "{name} {seed}");
                assert!(of("cut").is_empty(), "{name} {seed}: the cut itself shows");
                for quad in blood {
                    let lift = over(quad, &cloth);
                    assert!(lift.is_some_and(|l| l < STEP), "{name} {seed}: {lift:?}");
                }
            }
        }
    }
}

#[test]
fn a_small_head_is_dressed_as_a_small_one_of_the_games() {
    let _alone = alone();
    let code = part_code("head").unwrap();
    let text = include_str!("../../../../tests/fixtures/mob_boxes.json");
    let samples: HashMap<String, serde_json::Value> = serde_json::from_str(text).unwrap();
    let side =
        |v: &serde_json::Value| -> V3 { std::array::from_fn(|k| v[k].as_f64().unwrap() as f32) };
    let mut sizes: Vec<(String, V3, V3)> = Vec::new();
    for (kind, sample) in samples {
        let Some(nth) = sample["names"]["head"].as_u64() else {
            continue;
        };
        let head = &sample["boxes"][nth as usize];
        sizes.push((kind, side(&head[3]), side(&head[4])));
    }
    let (mut small, mut large) = (0, 0);
    for (kind, min, max) in sizes {
        let size: V3 = std::array::from_fn(|k| max[k] - min[k]);
        if size.iter().any(|s| (s - s.round()).abs() > 1e-3) {
            continue;
        }
        // The game's box as it hangs in the model, and a mod's of the same size on a body of ours.
        let cube = Cube {
            part: "of a mod".to_owned(),
            nth: 0,
            skin: &mob_face::PERSON,
            min,
            max,
            rest: vec![[0.0; 3]],
            planes: Vec::new(),
        };
        let boxes = [
            solid([-16.0, 4.0, -30.0], [32.0, 32.0, 40.0]),
            solid([-size[0] / 2.0, 14.0, 10.0], size),
        ];
        let mut known = Known::new(&boxes, 1.0).unwrap();
        assert_eq!(known.build.head, Some(1), "{kind}");
        for seed in 0..16 {
            let at = place(&cube, code, Spot::Any, None, false, seed).unwrap();
            let site = |cube, at| Site {
                cube,
                code,
                spot: Spot::Any,
                limb: None,
                at,
                over: None,
                skin: 0.0,
            };
            let host = known.build.host(&boxes, "head");
            let ours = known.frames.fix(code, host, false, seed).remove(0);
            for (severe, tended) in [(true, true), (false, true), (true, false)] {
                let mark = Mark {
                    part: code,
                    kind: WireKind::Cut,
                    severe,
                    tended,
                    seed,
                };
                let layers = |site: &Site<'_>| -> Vec<String> {
                    let all = laid(site, mark, true, 0);
                    all.into_iter().map(|(sprite, _)| sprite).collect()
                };
                let own = ours.round.as_ref().unwrap_or(&ours.cube);
                let (game, own) = (site(&cube, at), site(own, ours.at));
                assert_eq!(layers(&own), layers(&game), "{kind} {seed}");
                let cloths = [&game, &own].map(|site| dressing(site, 0.0).len());
                if tended {
                    // A band is four pieces, the pad over the wound one.
                    let band = size[1] >= 6.0;
                    assert_eq!(cloths, [if band { 5 } else { 1 }; 2], "{kind} {size:?}");
                    *(if band { &mut large } else { &mut small }) += 1;
                }
            }
        }
    }
    assert!(small > 0 && large > 0, "{small} {large}");
}

#[test]
fn each_leg_of_a_flat_mob_takes_its_own_marks_and_nothing_else_does() {
    for (of, legs) in scorpions() {
        for scale in [1.0, 0.2] {
            let boxes = scaled(&scorpion(of), scale);
            let mut known = Known::new(&boxes, 1.0).unwrap();
            let mut used = HashSet::new();
            for part in ["leg_1", "leg_2", "leg_3", "leg_4", "leg_5", "leg_6"] {
                let host = known.build.host(&known.frames.solids, part);
                assert!(host.found, "{of:?} {scale} {part}");
                let leg = legs.iter().position(|l| l.contains(&host.solid));
                assert!(leg.is_some_and(|l| used.insert(l)), "{of:?} {scale} {part}");
                // Odd ones are on the left, which is the animal's own.
                let left = boxes[host.solid].at[0] > 0.0;
                assert_eq!(left, ["leg_1", "leg_3", "leg_5"].contains(&part));
                let found = known.frames.fix(part_code(part).unwrap(), host, false, 3);
                assert!(!found.is_empty(), "{of:?} {scale} {part}");
                for fixed in found {
                    assert!(legs[leg.unwrap()].contains(&fixed.solid), "{of:?} {part}");
                }
            }
        }
    }
}

fn tiny(_: f32) -> Vec<Solid> {
    let of = Flat {
        belly: 0.2,
        foot: 0.0,
        joints: 2,
        thick: 2.0,
        out: 5.0,
    };
    scaled(&scorpion(of), 0.2)
}

fn bleeding(part: &str) -> MobWound {
    let mark = Mark {
        part: part_code(part).unwrap(),
        kind: WireKind::Bleeding,
        severe: false,
        tended: false,
        seed: 3,
    };
    MobWound {
        marks: vec![mark.encode()],
        bleed: 255,
        ..MobWound::default()
    }
}

/// The drops noted since the last call for mobs that stand this far out, from where they stand.
fn drops(out: f64) -> Vec<[f64; 3]> {
    let all = crate::engine::wound_render::take_drips(true);
    let near = all.into_iter().filter(|p| (p[0] - out).abs() < 2.0);
    near.map(|[x, y, z]| [x - out, y, z]).collect()
}

/// Two fifths up a mob of [`state`].
const MIDDLE: [f64; 3] = [0.0, 1.5 * 0.4_f32 as f64, 0.0];

fn is_middle(drops: &[[f64; 3]]) -> bool {
    matches!(drops, [p] if (0..3).all(|k| (p[k] - MIDDLE[k]).abs() < 1e-3))
}

fn legless(_: f32) -> Vec<Solid> {
    vec![solid([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0])]
}

#[test]
fn a_mark_of_a_leg_is_drawn_on_that_leg_or_not_at_all() {
    let _alone = alone();
    for part in ["leg_1", "leg_2", "leg_3", "leg_4", "leg_5", "leg_6"] {
        for tended in [false, true] {
            let effects = Effects {
                wounds: Some(wound(part, tended, 3)),
                ..Effects::default()
            };
            let state = state(41, 0.0, 1.0, [0.0; 2]);
            let canvas = drawn("testmod:tiny", &Restless(tiny), &state, &effects);
            assert!(!canvas.marks.is_empty(), "{part} {tended}");
            // Off the flat body and the claws, on a box of a leg.
            let legs = &tiny(0.0)[9..25];
            for p in canvas.marks.iter().flat_map(|(_, points)| points) {
                let near = legs.iter().any(|leg| outside(leg, *p) < 0.2);
                assert!(near, "{part} {tended}: {p:?}");
            }
            let canvas = drawn("testmod:legless", &Restless(legless), &state, &effects);
            assert!(canvas.marks.is_empty(), "{part} {tended}: on the body");
        }
    }
}

#[test]
fn a_wound_without_a_place_still_drips() {
    let _alone = alone();
    const OUT: f64 = 40_000.0;
    let mut id = 4_100;
    for part in ["leg_1", "leg_6"] {
        let mut next = || {
            id += 1;
            let mut state = state(id, 0.0, 1.0, [0.0; 2]);
            state.position = [OUT, 0.0, 0.0];
            state
        };
        for (kind, boxes) in [("legless", legless as fn(f32) -> _), ("tiny", tiny)] {
            let effects = Effects {
                wounds: Some(bleeding(part)),
                ..Effects::default()
            };
            let canvas = drawn(
                &format!("testmod:{kind}"),
                &Restless(boxes),
                &next(),
                &effects,
            );
            let (drops, lost) = (drops(OUT), kind == "legless");
            assert_eq!(canvas.marks.is_empty(), lost, "{kind} {part}");
            assert_eq!(drops.len(), 1, "{kind} {part}");
            assert_eq!(is_middle(&drops), lost, "{kind} {part}: {drops:?}");
        }
        // On a model: legs thinner than a texel, and legs it does not show.
        for (thin, boxes) in [(true, scaled(&crawler(), 0.2)), (false, crawler())] {
            let root = tree(&boxes, |_| 0.0, |i| format!("odd_{i}"));
            let (mut baked, mut frame) = (Baked::new(&root), Frame::new(&root));
            assert!(baked.view(ALL).parts[part].found, "{part} {thin}");
            if !thin {
                let legs = [
                    "odd_3", "odd_4", "odd_5", "odd_6", "odd_7", "odd_8", "odd_9", "odd_10",
                ];
                frame.1 = legs.to_vec();
            }
            for tended in [false, true] {
                let seen = if tended {
                    wound(part, true, 3)
                } else {
                    bleeding(part)
                };
                let (state, mut canvas) = (next(), Canvas::new());
                let mob = Marked {
                    entity: &state,
                    living: state.living.as_ref().unwrap(),
                    seen: &seen,
                    scale: 1.0,
                };
                baked.draw(&mob, &frame, &mut canvas);
                assert!(
                    canvas.marks.is_empty(),
                    "{part} {thin} {tended}: on the body"
                );
                let drops = drops(OUT);
                assert_eq!(is_middle(&drops), !tended, "{part} {thin}: {drops:?}");
                assert_eq!(drops.is_empty(), tended, "{part} {thin}: {drops:?}");
            }
        }
    }
}

/// A beast with a slab before the upper half of its head, which is one box or three; the slab is no part of the head.
fn browed(boxes: usize, high: f32) -> Vec<Solid> {
    let mut all = if boxes == 1 { beast() } else { nested() };
    let head = if boxes == 1 { 1 } else { 3 };
    let front = all[head..head + boxes].iter().map(|s| s.high(2) * 16.0);
    let front = front.fold(f32::MIN, f32::max);
    let (top, half) = (all[head].high(1) * 16.0, all[head].reach(0) * 16.0);
    all.push(solid(
        [-half, top + 1.0 - high, front],
        [2.0 * half, high, 2.0],
    ));
    all
}

/// How much of the front of the band round a head no other box covers, looking at it from ahead.
fn seen_ahead(boxes: &[Solid]) -> Option<f32> {
    let mut known = Known::new(boxes, 1.0).unwrap();
    let host = known.build.host(boxes, "head");
    let found = known.frames.fix(part_code("head").unwrap(), host, false, 3);
    let first = &found[0];
    let site = Site {
        cube: first.round.as_ref().unwrap_or(&first.cube),
        code: part_code("head").unwrap(),
        spot: first.spot,
        limb: first.limb,
        at: first.at,
        over: None,
        skin: 0.0,
    };
    let cloths = dressing(&site, BANDAGE);
    if cloths.len() < 5 {
        return None;
    }
    let mut best = None;
    for cloth in &cloths[..4] {
        let [x, y, w, h] = cloth.rect;
        let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|p| {
            on_body(
                &boxes[first.solid],
                &first.cube,
                cloth.grid.point(p, cloth.lift),
            )
        });
        let (points, normal) = spread(&corners);
        if normal[2].abs() < 0.9 {
            continue;
        }
        let centre: V3 = std::array::from_fn(|i| corners.iter().map(|p| p[i]).sum::<f32>() / 4.0);
        let open = points.iter().filter(|p| {
            // Clear of the very edge, where a box may touch it.
            let from: V3 = std::array::from_fn(|i| p[i] + (centre[i] - p[i]) * 0.05);
            let to = [from[0], from[1], from[2] + 1.0];
            !boxes.iter().any(|b| b.crosses(from, to))
        });
        let share = open.count() as f32 / points.len() as f32;
        if best.is_none_or(|(z, _)| centre[2] > z) {
            best = Some((centre[2], share));
        }
    }
    best.map(|(_, share)| share)
}

#[test]
fn a_band_round_a_head_shows_in_front_under_a_slab_that_would_hide_it() {
    for (name, boxes) in [("beast", beast()), ("nested", nested())] {
        assert!(seen_ahead(&boxes).unwrap() > 0.9, "{name}");
    }
    for boxes in [1, 3] {
        for high in [4.0, 5.0] {
            let share = seen_ahead(&browed(boxes, high));
            // The snout of the beast reaches up before half of the lower one.
            let least = if (boxes, high) == (1, 5.0) { 0.6 } else { 0.9 };
            assert!(
                share.is_some_and(|s| s > least),
                "{boxes} {high}: {share:?}"
            );
        }
    }
}
