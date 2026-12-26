use crate::core::animals::data::{AnimalDef, Breed, WardKind};
use crate::core::animals::train::{apply_step, learnt};
use crate::core::animals::{AnimalData, Trainable};
use crate::core::camp::Camp;
use crate::core::event_registry::MobDisposition;
use crate::core::mobs::{pets, PET_CAT, PET_PARROT};
use crate::core::raids::Pending;
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, World};

#[derive(Default)]
struct PetWorld { animals: Vec<Creature>, now: u64, day_time: u64, spawned: Vec<(String, Pos)>, sounds: Vec<String> }

impl World for PetWorld {
    fn time(&self) -> u64 { self.now }
    fn day_time(&self) -> u64 { self.day_time }
    fn raid_sound(&mut self, _: &[u128], sound: &str) { self.sounds.push(sound.into()); }
    fn spawn_event_mobs(&mut self, entity: &str, at: Pos, count: u32, _: MobDisposition) -> u32 {
        self.spawned.push((entity.into(), at));
        count
    }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { Some([0.0, 64.0, 0.0]) }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView { if p[1] < 64 || p[1] == 83 { BlockView::Block { id: "minecraft:stone".into(), mature: false } } else { BlockView::Air } }
    fn container(&self, _: Pos) -> Option<Counts> { None }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
    fn creatures(&self, _: Pos, _: i32) -> Vec<Creature> { self.animals.clone() }
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        if kind == "minecraft:parrot" {
            return Some(AnimalDef { ward: Some(WardKind::Raid), ..Default::default() });
        }
        let mood = match kind { "cat" => "pet_cat", "parrot" => "pet_parrot", _ => return None };
        Some(AnimalDef { mood: Some(mood.into()), ..Default::default() })
    }
}

#[test]
fn pet_thoughts_require_tamed_nearby_animals_and_do_not_stack() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(10, "Ada", 100);
    let animal = |kind: &str, x: f64, tamed: bool| Creature { kind: kind.into(), pos: [x, 64.0, 0.0], tamed, ..Default::default() };
    let mut world = PetWorld { animals: vec![animal("cat", 8.0, true), animal("cat", 1.0, true), animal("parrot", 8.01, true), animal("parrot", 1.0, false)], ..Default::default() };
    pets::tick(&mut camp, &mut world, 100);
    assert_eq!(camp.colonists[0].thoughts.list.iter().filter(|e| e.key == PET_CAT.key).count(), 1);
    assert!(!camp.colonists[0].thoughts.list.iter().any(|e| e.key == PET_PARROT.key));
    world.animals.push(animal("parrot", 1.0, true));
    pets::tick(&mut camp, &mut world, 120);
    assert_eq!(camp.colonists[0].thoughts.list.iter().filter(|e| e.key == PET_CAT.key).count(), 1);
    assert!(camp.colonists[0].thoughts.list.iter().any(|e| e.key == PET_PARROT.key));
}

#[test]
fn ward_distance_is_spherical() {
    assert!(pets::distance_squared([0.0; 3], [16.0, 0.0, 0.0]) <= 16.0_f64.powi(2));
    assert!(pets::distance_squared([0.0; 3], [16.0, 1.0, 0.0]) > 16.0_f64.powi(2));
}

fn wolf() -> AnimalDef {
    AnimalDef {
        breeds: Some(vec![
            Breed { key: "carries_more".into(), pack_slots: 2, train_bonus: 0 },
            Breed { key: "quick_learner".into(), pack_slots: 0, train_bonus: -1 },
        ]),
        trainability: Some(crate::core::animals::data::Trainability::Advanced),
        ..Default::default()
    }
}

#[test]
fn wolf_traits_split_evenly_and_other_kinds_have_none() {
    let quick = (0..1000).filter(|&s| pets::pick_breed(&wolf(), s) == 2).count();
    assert!((400..600).contains(&quick));
    assert!((0..1000).all(|s| (1..=2).contains(&pets::pick_breed(&wolf(), s))));
    assert_eq!(pets::pick_breed(&AnimalDef::default(), 7), 0);
}

#[test]
fn quick_learner_needs_one_step_less_with_a_floor_of_one() {
    assert_eq!(pets::training_steps(3, &wolf(), 2), 2);
    assert_eq!(pets::training_steps(3, &wolf(), 1), 3);
    assert_eq!(pets::training_steps(3, &wolf(), 0), 3);
    assert_eq!(pets::training_steps(1, &wolf(), 2), 1);
    let mut data = AnimalData { breed: 2, ..Default::default() };
    assert!(apply_step(&mut data, &wolf(), Trainable::Obedience, 100));
    assert!(!learnt(&data, Trainable::Obedience));
    assert!(apply_step(&mut data, &wolf(), Trainable::Obedience, 7000));
    assert!(learnt(&data, Trainable::Obedience));
}

#[test]
fn parrot_warns_once_at_dusk_before_a_booked_raid() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let mut world = PetWorld { day_time: 12_500, now: 50_000, ..Default::default() };
    world.animals.push(Creature { kind: "minecraft:parrot".into(), pos: [1.0, 64.0, 0.0], tamed: true, ..Default::default() });
    pets::tick(&mut camp, &mut world, 50_000);
    assert!(world.sounds.is_empty(), "no raid booked");
    camp.raids.next = Some(Pending { forced: true, ..Pending::default() });
    world.day_time = 6_000;
    pets::tick(&mut camp, &mut world, 50_020);
    assert!(world.sounds.is_empty(), "not dusk");
    world.day_time = 12_500;
    pets::tick(&mut camp, &mut world, 50_040);
    pets::tick(&mut camp, &mut world, 50_060);
    assert_eq!(world.sounds, vec![pets::PARROT_SOUND.to_owned()]);
    assert_eq!(camp.rt.jail.notes.len(), 1);
    pets::tick(&mut camp, &mut world, 74_040);
    assert_eq!(world.sounds.len(), 2, "next night warns again");
}

#[test]
fn stray_cats_come_once_a_day_and_stop_at_one_per_four_beds() {
    assert_eq!([3, 4, 8, 40].map(pets::stray_cap), [0, 1, 2, 3]);
    let run = |beds: i32, cats: usize, days: u64| {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.rt.home_beds = (0..beds).map(|i| [i * 8, 64, 0]).collect();
        let cat = Creature { kind: "minecraft:cat".into(), pos: [1.0, 64.0, 0.0], ..Default::default() };
        let mut world = PetWorld { animals: (0..cats).map(|i| Creature { handle: i as u64, ..cat.clone() }).collect(), ..Default::default() };
        for t in 0..days * 4 {
            world.now = t * 6_000;
            pets::tick(&mut camp, &mut world, t * 6_000);
        }
        world.spawned
    };
    let spawned = run(4, 0, 200);
    assert!((25..80).contains(&spawned.len()), "about 25% of 200 days, got {}", spawned.len());
    assert!(spawned.iter().all(|(kind, at)| kind == "minecraft:cat" && at[1] == 64));
    assert!(run(3, 0, 50).is_empty());
    assert!(run(4, 1, 50).is_empty());
}

fn days_of_strays(beds: &[Pos]) -> Vec<(String, Pos)> {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.rt.home_beds = beds.to_vec();
    let mut world = PetWorld::default();
    for day in 0..100 {
        world.now = day * 24_000;
        pets::tick(&mut camp, &mut world, day * 24_000);
    }
    world.spawned
}

#[test]
fn stray_cats_never_appear_where_the_count_cannot_see_them() {
    let far = [[1000, 64, 0], [1000, 64, 8], [1000, 64, 16], [1000, 64, 24]];
    assert!(days_of_strays(&far).is_empty(), "far beds");
    let high = [[0, 84, 0], [8, 84, 0], [0, 84, 8], [8, 84, 8]];
    assert!(days_of_strays(&high).is_empty(), "high beds");
    let mixed = [[0, 64, 0], [1000, 64, 0], [0, 84, 0], [1000, 84, 0]];
    let spawned = days_of_strays(&mixed);
    assert!(!spawned.is_empty());
    assert!(spawned.iter().all(|(_, at)| at[0].abs() <= 3 && at[2].abs() <= 3 && at[1] == 64));
}

#[test]
fn the_daily_roll_waits_until_beds_are_planned() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let mut world = PetWorld { now: 100, ..Default::default() };
    pets::tick(&mut camp, &mut world, 100);
    assert_eq!(camp.pets.stray_rolled, None);
    camp.rt.home_beds = vec![[0, 64, 0]];
    pets::tick(&mut camp, &mut world, 120);
    assert_eq!(camp.pets.stray_rolled, Some(120));
}

#[test]
fn parrot_stays_quiet_about_raids_that_cannot_come() {
    let warned = |forced: bool, server: bool, colony: bool| {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.rt.raid_settings.enabled = server;
        camp.raids.enabled = colony;
        camp.raids.next = Some(Pending { forced, ..Pending::default() });
        let mut world = PetWorld { day_time: 12_500, now: 50_000, ..Default::default() };
        world.animals.push(Creature { kind: "minecraft:parrot".into(), pos: [1.0, 64.0, 0.0], tamed: true, ..Default::default() });
        pets::tick(&mut camp, &mut world, 50_000);
        !world.sounds.is_empty()
    };
    assert!(warned(false, true, true));
    assert!(!warned(false, false, true), "server raids off");
    assert!(!warned(false, true, false), "colony raids off");
    assert!(warned(true, false, false), "a forced raid comes anyway");
}

#[test]
fn old_camp_saves_load_without_pet_state() {
    let camp = Camp::new(1, "Test", [0, 64, 0]);
    let mut value = serde_json::to_value(&camp).unwrap();
    value.as_object_mut().unwrap().remove("pets").unwrap();
    let loaded: Camp = serde_json::from_value(value).unwrap();
    assert_eq!(loaded.pets, pets::PetState::default());
}
