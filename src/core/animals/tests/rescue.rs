//! `animals_tests::rescue` (specs/ANIMALS.md 5.3, 5.4, 5.5).

use super::super::butcher::{self, CARRY_LIFT_TICKS};
use super::super::big_beds::{self, LARGE_BED, MEDIUM_BED};
use super::super::rescue::{self, BedSize, RESCUE_XP, bed_occupied, free_bed, is_on_bed};
use super::super::{ANIMAL_BED, ANIMAL_SLEEPING_SPOT, AnimalData, HerdAnimal, Order, Owner, handle_of};
use crate::core::bed_place::{self, Facing, Size};
use crate::core::camp::{Camp, Task, TaskKind};
use crate::core::jobs::{Action, JobKey};
use crate::core::medical_policy::MedicinePolicy;
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
struct RescueWorld {
    time: u64,
    blocks: HashMap<Pos, String>,
    colonists: HashMap<ColonistId, Vec3>,
    animal_data: HashMap<u64, AnimalData>,
    carries: Vec<(ColonistId, u64, Option<Pos>)>,
    cargo: Counts,
    containers: HashMap<Pos, Counts>,
    props: HashMap<(Pos, String), String>,
    hitboxes: HashMap<u64, [f32; 2]>,
}

impl World for RescueWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.colonists.get(&c).copied()
    }
    fn property(&self, p: Pos, key: &str) -> Option<String> {
        self.props.get(&(p, key.to_owned())).cloned()
    }
    fn animal_hitbox(&self, handle: u64) -> Option<[f32; 2]> {
        self.hitboxes.get(&handle).copied()
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None => BlockView::Air,
        }
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.containers.get(&p).cloned()
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        self.cargo.clone()
    }
    fn consume(&mut self, _c: ColonistId, item: &str) -> Result<(), Reason> {
        match self.cargo.get_mut(item) {
            Some(n) if *n > 0 => {
                *n -= 1;
                Ok(())
            }
            _ => Err(Reason::WaitingFor(item.to_owned())),
        }
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn set_animal_data(&mut self, handle: u64, data: &AnimalData) -> bool {
        self.animal_data.insert(handle, data.clone());
        true
    }
    fn carry_animal(&mut self, c: ColonistId, handle: u64, to: Option<Pos>) -> Result<(), Reason> {
        self.carries.push((c, handle, to));
        Ok(())
    }
}

fn downed_creature(handle: u64, kind: &str, pos: Vec3, tamed: bool) -> Creature {
    Creature {
        handle,
        kind: kind.to_owned(),
        pos,
        hostile: false,
        can_breed: false,
        woolly: false,
        tamed,
        downed: true,
        corpse: false,
        baby: false,
        owner: None,
        calm: false,
        mad: false,
        carrying_loot: false,
        prey: None,
    }
}

fn camp_with_handler() -> (Camp, ColonistId) {
    let mut camp = Camp::new(1, "TestCamp", [0, 64, 0]);
    camp.colony_id = 7;
    camp.enlist(1, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Ranch, crate::core::passions::Passion::Interested);
    let id = camp.colonists[0].id;
    (camp, id)
}

#[test]
fn scan_indexes_animal_beds_separately_from_colonist_beds() {
    let (mut camp, _) = camp_with_handler();
    let animal_bed = [2, 64, 0];
    let colonist_bed = [4, 64, 0];
    let mut w = RescueWorld::default();
    w.blocks.insert(animal_bed, ANIMAL_BED.to_owned());
    w.blocks.insert(colonist_bed, "minecraft:red_bed".to_owned());

    camp.scan(&w);

    assert!(camp.rt.animal_beds.contains(&animal_bed), "scan must index animal_bed in rt.animal_beds");
    assert!(!camp.rt.beds.contains(&animal_bed), "animal_bed must not be claimed as a colonist bed");
    assert!(camp.rt.beds.contains(&colonist_bed));
    assert!(!camp.rt.animal_beds.contains(&colonist_bed));
}

#[test]
fn plan_assigns_nearest_free_bed_one_per_animal_and_skips_wild_or_already_on_bed() {
    let (mut camp, _) = camp_with_handler();
    let bed_a = [2, 64, 0];
    let bed_b = [10, 64, 0];
    camp.rt.animal_beds = vec![bed_b, bed_a];
    camp.rt.downed_animals = vec![
        downed_creature(10, "minecraft:wolf", [1.5, 64.0, 0.5], true),
        downed_creature(11, "minecraft:cow", [3.5, 64.0, 0.5], true),
        downed_creature(12, "minecraft:pig", [5.5, 64.0, 0.5], false),
        downed_creature(13, "minecraft:sheep", [2.5, 64.35, 0.5], true),
    ];
    let mut w = RescueWorld::default();
    w.animal_data.insert(10, AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() });
    w.animal_data.insert(11, AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() });
    w.animal_data.insert(13, AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() });

    let mut board = Vec::new();
    rescue::plan(&camp, &w, &mut board);

    // bed_a is occupied by animal 13; wild animal 12 is skipped; animal 10 gets bed_b; animal 11 has no bed left.
    assert_eq!(board.len(), 1);
    assert!(matches!(board[0].key, JobKey::RescueAnimal { target: 10, bed } if bed == bed_b));
    assert!(board[0].urgent);
    assert_eq!(board[0].key.work(), Work::Ranch);
    assert!(is_on_bed([2.5, 64.35, 0.5], bed_a));
    assert!(is_on_bed([2.5, 65.0, 0.5], bed_a));
    assert!(bed_occupied(&camp, bed_a, None));
    assert_eq!(free_bed(&camp, [1, 64, 0], BedSize::Small, None, &[]), Some(bed_b));
}

#[test]
fn plan_respects_rules_disabled_and_other_colony_owners() {
    let (mut camp, _) = camp_with_handler();
    camp.rt.animal_beds = vec![[2, 64, 0]];
    camp.rt.downed_animals = vec![
        downed_creature(20, "minecraft:wolf", [1.0, 64.0, 0.0], true),
        downed_creature(21, "minecraft:wolf", [3.0, 64.0, 0.0], true),
    ];
    let mut w = RescueWorld::default();
    w.animal_data.insert(20, AnimalData { owner: Some(Owner::Colony(99)), ..Default::default() });
    w.animal_data.insert(21, AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() });

    let mut board = Vec::new();
    rescue::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    assert!(matches!(board[0].key, JobKey::RescueAnimal { target: 21, .. }));

    board.clear();
    camp.rt.animal_rules.downed = false;
    rescue::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
}

#[test]
fn stage_and_act_lift_carry_follow_lay_down_sets_free_and_awards_handling_xp() {
    let (mut camp, handler) = camp_with_handler();
    let bed = [4, 64, 0];
    let uuid: u128 = 0x1234_5678_9abc_def0;
    let handle = handle_of(uuid);
    camp.rt.animal_beds = vec![bed];
    camp.rt.downed_animals = vec![downed_creature(handle, "minecraft:wolf", [1.5, 64.0, 0.5], true)];
    camp.herd.push(HerdAnimal {
        uuid,
        kind: "minecraft:wolf".to_owned(),
        name: "Bramble".to_owned(),
        pos: [1, 64, 0],
        pen: None,
        data: AnimalData {
            owner: Some(Owner::Colony(7)),
            order: Order::Stay,
            ..Default::default()
        },
        marks: Default::default(),
        ..Default::default()
    });

    let mut w = RescueWorld::default();
    w.blocks.insert(bed, ANIMAL_BED.to_owned());
    w.colonists.insert(handler, [2.0, 64.0, 0.0]);
    w.animal_data.insert(handle, camp.herd[0].data.clone());

    let mut board = Vec::new();
    rescue::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    let job = board.pop().unwrap();

    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    rescue::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).expect("stage succeeds");
    assert_eq!(stages.len(), 2);
    assert_eq!(stages[0].dwell, CARRY_LIFT_TICKS);
    assert!(matches!(stages[0].action, Action::CarryAnimal { target, to } if target == handle && to == bed));
    assert!(matches!(stages[1].action, Action::LayAnimal { target, to } if target == handle && to == bed));

    // Stage 1 lifts the downed animal.
    butcher::act(&mut camp, 0, &mut w, &stages[0].action, 100).expect("lift succeeds");
    assert_eq!(camp.rt.carried_animal.get(&handle), Some(&handler));

    // While walking to the bed with only the LayAnimal stage left, carry_follow must keep holding the animal.
    camp.colonists[0].task = Some(Task::new(TaskKind::Job(job.key.clone()), vec![stages[1].clone()], Vec::new(), 100));
    butcher::carry_follow(&mut camp, &mut w);
    assert_eq!(camp.rt.carried_animal.get(&handle), Some(&handler), "carry_follow must retain animal during LayAnimal");

    // Stage 2 sets the animal down on the bed, switches order to Free, and awards Handling XP.
    let xp_before = camp.colonists[0].xp.0[Work::Ranch.index()];
    rescue::act(&mut camp, 0, &mut w, &stages[1].action, 140).expect("lay down succeeds");
    assert!(!camp.rt.carried_animal.contains_key(&handle));
    assert_eq!(w.carries.last(), Some(&(handler, handle, Some(bed))));
    assert_eq!(w.animal_data[&handle].order, Order::Free);
    assert_eq!(camp.herd[0].data.order, Order::Free);
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + RESCUE_XP);
}

#[test]
fn act_with_missing_bed_sets_animal_down_and_returns_no_bed() {
    let (mut camp, handler) = camp_with_handler();
    let bed = [4, 64, 0];
    let handle = 55;
    camp.rt.carried_animal.insert(handle, handler);

    let mut w = RescueWorld::default();
    w.colonists.insert(handler, [2.0, 64.0, 0.0]);

    let err = rescue::act(&mut camp, 0, &mut w, &Action::LayAnimal { target: handle, to: bed }, 200).unwrap_err();
    assert_eq!(err, Reason::NoBed);
    assert!(!camp.rt.carried_animal.contains_key(&handle));
    assert_eq!(w.carries.last(), Some(&(handler, handle, Some([2, 64, 0]))));
}

#[test]
fn animal_bed_assets_and_recipe_match_spec() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for tex in ["animal_bed_rim.png", "animal_bed_rim_top.png", "animal_bed_center.png"] {
        let p = root.join("assets/foundry_settlements/textures/block").join(tex);
        let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("missing {tex}: {e}"));
        assert!(bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]), "{tex} must be a valid PNG");
        let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        assert_eq!((w, h), (16, 16), "{tex} must be 16x16");
    }
    let model_source = std::fs::read_to_string(root.join("assets/foundry_settlements/models/block/animal_bed.json")).unwrap();
    let model: serde_json::Value = serde_json::from_str(&model_source).unwrap();
    let textures = model["textures"].as_object().unwrap();
    for name in ["animal_bed_rim", "animal_bed_rim_top", "animal_bed_center"] {
        let expected = format!("foundry_settlements:block/{name}");
        assert!(textures.values().any(|texture| texture.as_str() == Some(expected.as_str())), "missing texture {name}");
    }
    assert!(!model_source.contains("prison_iron"), "animal beds must have no iron hardware");
    assert!(!model_source.contains("prison"), "animal beds must use their own textures");
    assert!(!model_source.contains("hay_block"), "placeholder hay_block texture must be gone");
    let model_boxes: Vec<[f64; 6]> = model["elements"].as_array().unwrap().iter().map(|part| {
        std::array::from_fn(|i| part[if i < 3 { "from" } else { "to" }][i % 3].as_f64().unwrap() / 16.0)
    }).collect();

    let support: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
        root.join("data/foundry_settlements/sunrise/block/animal_bed.json"),
    ).unwrap()).unwrap();
    let shapes: Vec<[f64; 6]> = serde_json::from_value(support["shapes"]["default"].clone()).unwrap();
    assert_eq!(model_boxes.len(), shapes.len());
    assert!(model_boxes.iter().all(|part| shapes.contains(part)), "collision boxes must follow the cushion model");
    let top = |x: f64, z: f64| {
        shapes.iter().filter(|b| b[0] <= x && x <= b[3] && b[2] <= z && z <= b[5])
            .map(|b| b[4]).fold(0.0_f64, f64::max)
    };
    assert_eq!(top(0.5, 0.5), 3.0 / 16.0, "the middle must sit below the rim");
    for (x, z) in [(8.0, 2.5), (8.0, 13.5), (2.5, 8.0), (13.5, 8.0)] {
        assert_eq!(top(x / 16.0, z / 16.0), 5.0 / 16.0, "raised rim at ({x}, {z})");
    }

    let recipe = std::fs::read_to_string(root.join("data/foundry_settlements/recipe/animal_bed.json")).unwrap();
    assert!(recipe.contains("#minecraft:wool"));
    assert!(recipe.contains("#minecraft:planks"));
    assert!(recipe.contains("foundry_settlements:animal_bed"));
}

#[test]
fn a_free_bed_beats_a_nearer_sleeping_spot_and_the_spot_is_the_fallback() {
    let (mut camp, _) = camp_with_handler();
    camp.rt.animal_beds = vec![[20, 64, 0]];
    camp.rt.animal_spots = vec![[1, 64, 0]];
    assert_eq!(free_bed(&camp, [0, 64, 0], BedSize::Small, None, &[]), Some([20, 64, 0]));
    assert_eq!(free_bed(&camp, [0, 64, 0], BedSize::Small, None, &[[20, 64, 0]]), Some([1, 64, 0]));
    assert_eq!(free_bed(&camp, [0, 64, 0], BedSize::Small, None, &[[20, 64, 0], [1, 64, 0]]), None);
}

#[test]
fn a_spot_alone_gets_a_rescue_and_is_released_by_death_or_removal() {
    let (mut camp, _) = camp_with_handler();
    let mut w = RescueWorld::default();
    let spot = [2, 64, 0];
    w.blocks.insert(spot, ANIMAL_SLEEPING_SPOT.to_owned());
    camp.rt.animal_spots = vec![spot];
    camp.rt.downed_animals = vec![downed_creature(1, "minecraft:wolf", [8.5, 64.0, 0.5], true)];
    let mut board = Vec::new();
    rescue::plan(&camp, &w, &mut board);
    assert_eq!(board.iter().map(|j| j.key.clone()).collect::<Vec<_>>(), [JobKey::RescueAnimal { target: 1, bed: spot }]);

    camp.rt.downed_animals = vec![downed_creature(2, "minecraft:wolf", [2.5, 64.0625, 0.5], true)];
    assert!(bed_occupied(&camp, spot, None));
    camp.rt.downed_animals[0].corpse = true;
    assert!(!bed_occupied(&camp, spot, None));
    camp.rt.downed_animals.clear();
    assert!(!bed_occupied(&camp, spot, None));
}

#[test]
fn scan_indexes_sleeping_spots_and_drops_a_removed_one() {
    let (mut camp, _) = camp_with_handler();
    let mut w = RescueWorld::default();
    let spot = [2, 64, 0];
    w.blocks.insert(spot, ANIMAL_SLEEPING_SPOT.to_owned());
    camp.scan(&w);
    assert_eq!(camp.rt.animal_spots, [spot]);
    assert!(camp.rt.animal_beds.is_empty());
    assert!(!camp.rt.beds.contains(&spot) && !camp.rt.home_beds.contains(&spot));
    w.blocks.remove(&spot);
    camp.scan(&w);
    assert!(camp.rt.animal_spots.is_empty());
}

#[test]
fn a_sleeping_spot_rests_worse_than_a_bed() {
    let spot = rescue::rest_bonus(ANIMAL_SLEEPING_SPOT).unwrap();
    assert!(spot > 1.0 && spot < rescue::rest_bonus(ANIMAL_BED).unwrap());
    assert_eq!(rescue::rest_bonus("minecraft:stone"), None);
}

#[test]
fn laying_a_hurt_animal_tends_it_only_as_the_animal_rule_allows() {
    let body: crate::core::health::CreatureBody = serde_json::from_value(serde_json::json!({
        "plan_id": "quadruped", "health_scale": 1.0, "bleeds": true,
        "parts": [{"name": "torso", "max_hp": 40.0, "damage": 20.0, "bleed": 0.5, "coverage": 1.0}]
    }))
    .unwrap();
    let herbal = crate::core::body::HERBAL_MEDICINE;
    let lay = |policy: MedicinePolicy, carried: u32| {
        let (mut camp, handler) = camp_with_handler();
        camp.default_animal_med = policy;
        let bed = [2, 64, 0];
        let mut w = RescueWorld::default();
        w.blocks.insert(bed, ANIMAL_BED.to_owned());
        w.colonists.insert(handler, [2.0, 64.0, 0.0]);
        w.animal_data.insert(10, AnimalData { owner: Some(Owner::Colony(7)), body: Some(body.clone()), ..Default::default() });
        w.cargo.insert(herbal.to_owned(), carried);
        rescue::act(&mut camp, 0, &mut w, &Action::LayAnimal { target: 10, to: bed }, 100).expect("lay down");
        (w.animal_data[&10].body.clone().unwrap(), w.cargo[herbal])
    };
    let (untended, left) = lay(MedicinePolicy::NoCare, 1);
    assert_eq!((untended, left), (body.clone(), 1));
    let (bare, left) = lay(MedicinePolicy::NoMedicine, 1);
    assert!(bare.bleed_rate() < body.bleed_rate() && left == 1);
    let (dressed, left) = lay(MedicinePolicy::Herbal, 1);
    assert!(dressed.bleed_rate() < body.bleed_rate() && dressed.parts[0].damage < body.parts[0].damage);
    assert_eq!(left, 0);
}

#[test]
fn a_hurt_animal_gets_the_ranchers_pack_before_the_stores() {
    use crate::core::body::{HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
    let (mut camp, _) = camp_with_handler();
    camp.default_animal_med = MedicinePolicy::Advanced;
    let store = [1, 64, 0];
    camp.rt.stockpiles = vec![store];
    let mut w = RescueWorld::default();
    w.containers.insert(store, Counts::from([(INDUSTRIAL_MEDICINE.to_owned(), 1)]));
    let body = serde_json::from_value(serde_json::json!({
        "plan_id": "quadruped", "health_scale": 1.0, "bleeds": true,
        "parts": [{"name": "torso", "max_hp": 40.0, "damage": 20.0, "bleed": 0.5, "coverage": 1.0}]
    }))
    .unwrap();
    w.animal_data.insert(10, AnimalData { body: Some(body), ..Default::default() });
    let fetches = |cargo: &Counts| {
        let (mut stages, mut reserved) = (Vec::new(), Vec::new());
        super::super::tend::fetch(&camp, &w, 10, [0, 64, 0], cargo, &mut stages, &mut reserved);
        stages.len()
    };
    assert_eq!(fetches(&Counts::from([(HERBAL_MEDICINE.to_owned(), 1)])), 0);
    assert_eq!(fetches(&Counts::new()), 1);
}

#[test]
fn an_animals_hitbox_picks_the_bed_size() {
    use rescue::BedSize::{self, Large, Medium, Small};
    for (width, height, size) in [(0.6, 0.85, Small), (0.4, 0.7, Small), (0.9, 0.9, Medium), (0.6, 1.95, Medium), (1.6, 1.6, Medium), (1.7, 2.3, Large), (1.95, 2.2, Large)] {
        assert_eq!(BedSize::for_hitbox(width, height), size, "{width} x {height}");
    }
}

#[test]
fn a_fitting_bed_beats_a_larger_one_and_a_smaller_one_is_last() {
    use rescue::{BedSize::{Large, Medium, Small}, choose_bed};
    let (small, medium, large): (Pos, Pos, Pos) = ([1, 64, 0], [5, 64, 0], [9, 64, 0]);
    let beds = [(small, Small), (medium, Medium), (large, Large)];
    assert_eq!(choose_bed(Medium, [0, 64, 0], &beds, &[]), Some(medium));
    assert_eq!(choose_bed(Medium, [0, 64, 0], &beds, &[medium]), Some(large));
    assert_eq!(choose_bed(Medium, [0, 64, 0], &beds, &[medium, large]), Some(small));
    assert_eq!(choose_bed(Medium, [0, 64, 0], &beds, &[medium, large, small]), None);
    assert_eq!(choose_bed(Small, [9, 64, 0], &beds, &[]), Some(small));
    assert_eq!(choose_bed(Small, [9, 64, 0], &beds, &[small]), Some(medium));
    assert_eq!(choose_bed(Large, [0, 64, 0], &beds, &[large]), Some(medium));
}

/// A whole 2x2 or 3x3 bed with its origin at `origin`, facing `front`; returns its cells, origin first.
fn big_bed(w: &mut RescueWorld, block: &str, front: &str, origin: Pos) -> Vec<Pos> {
    let cells = big_beds::cells(origin, big_beds::state_of(block, front, "0").unwrap()).unwrap();
    for (index, cell) in cells.iter().enumerate() {
        w.blocks.insert(*cell, block.to_owned());
        w.props.insert((*cell, "facing".to_owned()), front.to_owned());
        w.props.insert((*cell, "index".to_owned()), index.to_string());
    }
    cells
}

#[test]
fn scan_indexes_a_whole_big_bed_once_by_its_origin_and_skips_a_broken_one() {
    let (mut camp, _) = camp_with_handler();
    let mut w = RescueWorld::default();
    let medium = big_bed(&mut w, MEDIUM_BED, "north", [2, 64, 2]);
    let large = big_bed(&mut w, LARGE_BED, "east", [-4, 64, -4]);
    camp.scan(&w);
    assert_eq!(camp.rt.animal_beds.len(), 2);
    assert!(camp.rt.animal_beds.contains(&medium[0]) && camp.rt.animal_beds.contains(&large[0]));
    assert_eq!(big_beds::size_of(&camp, medium[0]), BedSize::Medium);
    assert_eq!(big_beds::size_of(&camp, large[0]), BedSize::Large);
    assert!(medium.iter().chain(&large).all(|cell| !camp.rt.beds.contains(cell)), "no cell is a colonist bed");

    w.blocks.remove(&large[5]);
    camp.scan(&w);
    assert_eq!(camp.rt.animal_beds, [medium[0]]);
}

#[test]
fn a_bed_resolves_from_each_of_its_cells_and_not_when_one_is_wrong() {
    let mut w = RescueWorld::default();
    for front in ["north", "east", "south", "west"] {
        let cells = big_bed(&mut w, LARGE_BED, front, [10, 64, 10]);
        let read = |w: &RescueWorld, c: Pos| Some((w.block(c).id()?.to_owned(), w.property(c, "facing")?, w.property(c, "index")?));
        for cell in &cells {
            assert_eq!(big_beds::intact(*cell, |c| read(&w, c)).map(|(origin, _)| origin), Some([10, 64, 10]), "{front} {cell:?}");
        }
        w.props.insert((cells[4], "index".to_owned()), "1".to_owned());
        assert!(cells.iter().all(|cell| big_beds::intact(*cell, |c| read(&w, c)).is_none()), "{front}: a wrong index");
        w.blocks.clear();
        w.props.clear();
    }
}

#[test]
fn an_animal_takes_the_fitting_bed_then_a_larger_one_and_a_smaller_only_at_last() {
    let (mut camp, _) = camp_with_handler();
    let mut w = RescueWorld::default();
    let small = [1, 64, 0];
    w.blocks.insert(small, ANIMAL_BED.to_owned());
    let medium = big_bed(&mut w, MEDIUM_BED, "north", [4, 64, 0])[0];
    let large = big_bed(&mut w, LARGE_BED, "north", [10, 64, 0])[0];
    camp.scan(&w);
    let pick = |fit, taken: &[Pos]| free_bed(&camp, [0, 64, 0], fit, None, taken);
    assert_eq!(pick(BedSize::Medium, &[]), Some(medium));
    assert_eq!(pick(BedSize::Medium, &[medium]), Some(large));
    assert_eq!(pick(BedSize::Medium, &[medium, large]), Some(small));
    assert_eq!(pick(BedSize::Small, &[]), Some(small));
    assert_eq!(pick(BedSize::Large, &[large]), Some(medium));
    assert_eq!(pick(BedSize::Small, &[small, medium, large]), None);
}

#[test]
fn an_animal_on_any_cell_takes_the_whole_bed() {
    let (mut camp, _) = camp_with_handler();
    let mut w = RescueWorld::default();
    let cells = big_bed(&mut w, MEDIUM_BED, "south", [4, 64, 0]);
    camp.scan(&w);
    for cell in &cells {
        let pos = [f64::from(cell[0]) + 0.5, 64.35, f64::from(cell[2]) + 0.5];
        camp.rt.downed_animals = vec![downed_creature(5, "minecraft:cow", pos, true)];
        assert!(bed_occupied(&camp, cells[0], None), "{cell:?}");
        assert!(!bed_occupied(&camp, cells[0], Some(5)), "its own animal does not take it from itself");
    }
}

#[test]
fn a_rescue_takes_a_cow_to_the_medium_bed_past_a_nearer_small_one() {
    let (mut camp, _) = camp_with_handler();
    let mut w = RescueWorld::default();
    w.blocks.insert([3, 64, 0], ANIMAL_BED.to_owned());
    let medium = big_bed(&mut w, MEDIUM_BED, "north", [8, 64, 0])[0];
    camp.scan(&w);
    camp.rt.downed_animals = vec![downed_creature(5, "minecraft:cow", [1.5, 64.0, 0.5], true)];
    w.hitboxes.insert(5, [0.9, 1.4]);
    let mut board = Vec::new();
    rescue::plan(&camp, &w, &mut board);
    assert!(matches!(board.as_slice(), [job] if matches!(job.key, JobKey::RescueAnimal { target: 5, bed } if bed == medium)));
}

#[test]
fn a_big_bed_is_refused_when_any_cell_is_blocked_unloaded_or_unsupported() {
    let cells = bed_place::footprint([0, 64, 0], Size::Large, Facing::South).unwrap();
    let free = big_beds::Ground { loaded: true, own: false, replaceable: true, sturdy: true };
    assert!(big_beds::fits(&cells, |_| free));
    assert!(big_beds::fits(&cells, |_| big_beds::Ground { own: true, replaceable: false, ..free }));
    let bad = [
        big_beds::Ground { replaceable: false, ..free },
        big_beds::Ground { sturdy: false, ..free },
        big_beds::Ground { loaded: false, ..free },
    ];
    for blocked in bad {
        for one in &cells {
            assert!(!big_beds::fits(&cells, |c| if c == one { blocked } else { free }), "{one:?} {blocked:?}");
        }
    }
}

#[test]
fn an_animal_lies_in_the_middle_of_a_big_bed() {
    let mut w = RescueWorld::default();
    let cells = big_bed(&mut w, MEDIUM_BED, "south", [4, 64, 0]);
    let at = big_beds::middle(&cells, big_beds::LIE_HEIGHT);
    assert_eq!([at[0], at[2]], [5.0, 0.0]);
    assert!((at[1] - 64.35).abs() < 1e-9);
}

#[test]
fn losing_any_loaded_cell_takes_a_big_bed_down() {
    let cells = bed_place::footprint([0, 64, 0], Size::Medium, Facing::East).unwrap();
    assert!(!big_beds::torn(&cells, |_| Some(true)));
    assert!(!big_beds::torn(&cells, |_| None), "an unloaded cell is not a lost one");
    for gone in &cells {
        assert!(big_beds::torn(&cells, |c| Some(c != gone)), "{gone:?}");
    }
}

#[test]
fn a_hurt_mod_mob_is_tended_as_a_cow_is() {
    let body: crate::core::health::CreatureBody = serde_json::from_value(serde_json::json!({
        "plan_id": "quadruped", "health_scale": 1.0, "bleeds": true,
        "parts": [{"name": "torso", "max_hp": 40.0, "damage": 20.0, "bleed": 0.5, "coverage": 1.0}]
    }))
    .unwrap();
    let herbal = crate::core::body::HERBAL_MEDICINE;
    let tended = ["minecraft:cow", "elephant:elephant"].map(|kind| {
        let (mut camp, handler) = camp_with_handler();
        camp.default_animal_med = MedicinePolicy::Herbal;
        let (bed, target) = ([2, 64, 0], handle_of(10));
        camp.herd.push(HerdAnimal { uuid: 10, kind: kind.into(), ..Default::default() });
        let mut w = RescueWorld::default();
        w.blocks.insert(bed, ANIMAL_BED.to_owned());
        w.colonists.insert(handler, [2.0, 64.0, 0.0]);
        w.animal_data.insert(target, AnimalData { owner: Some(Owner::Colony(7)), body: Some(body.clone()), ..Default::default() });
        w.cargo.insert(herbal.to_owned(), 1);
        rescue::act(&mut camp, 0, &mut w, &Action::LayAnimal { target, to: bed }, 100).expect("lay down");
        let after = w.animal_data[&target].body.clone().unwrap();
        assert!(after.bleed_rate() < body.bleed_rate() && after.parts[0].damage < body.parts[0].damage, "{kind}");
        assert_eq!(w.cargo[herbal], 0, "{kind}");
        after
    });
    assert_eq!(tended[0], tended[1]);
}

#[test]
fn a_patient_lies_along_the_bed_head_to_the_pillow() {
    for (facing, dx, dz) in [("south", 0.0, 1.0), ("north", 0.0, -1.0), ("east", 1.0, 0.0), ("west", -1.0, 0.0)] {
        for (part, off) in [("head", -0.45), ("foot", 0.45)] {
            let ([x, z], yaw) = crate::core::animals::rescue::lie_along(facing, part).unwrap();
            let turn = f64::from(yaw).to_radians();
            assert!((turn.cos() - dx).abs() < 1e-6 && (turn.sin() - dz).abs() < 1e-6, "{facing}: head to the pillow");
            assert!((x - 0.5 - dx * off).abs() < 1e-9 && (z - 0.5 - dz * off).abs() < 1e-9, "{facing} {part}");
            assert!(x > 0.0 && x < 1.0 && z > 0.0 && z < 1.0, "still in the bed's cell");
        }
    }
    assert!(crate::core::animals::rescue::lie_along("up", "head").is_none());
    assert!(crate::core::animals::rescue::lie_along("south", "middle").is_none());
}
