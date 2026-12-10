use crate::core::animals::data::AnimalDef;
use crate::core::camp::Camp;
use crate::core::mobs::{pets, PET_CAT, PET_PARROT};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, World};

#[derive(Default)]
struct PetWorld { animals: Vec<Creature> }

impl World for PetWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { Some([0.0, 64.0, 0.0]) }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, _: Pos) -> BlockView { BlockView::Air }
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
        let mood = match kind { "cat" => "pet_cat", "parrot" => "pet_parrot", _ => return None };
        Some(AnimalDef { mood: Some(mood.into()), ..Default::default() })
    }
}

#[test]
fn pet_thoughts_require_tamed_nearby_animals_and_do_not_stack() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(10, "Ada", 100);
    let animal = |kind: &str, x: f64, tamed: bool| Creature { kind: kind.into(), pos: [x, 64.0, 0.0], tamed, ..Default::default() };
    let mut world = PetWorld { animals: vec![animal("cat", 8.0, true), animal("cat", 1.0, true), animal("parrot", 8.01, true), animal("parrot", 1.0, false)] };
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
