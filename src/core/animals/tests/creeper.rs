//! `animals_tests::creeper`.

use crate::core::animals::creeper::{self, Blast};
use crate::core::animals::data::{AnimalDef, Product, ProductType};
use crate::core::animals::{AnimalData, Owner, Settings, gather};

#[test]
fn the_death_blast_follows_damage_type_and_charge() {
    let rules = Settings::default();
    let plain = Some(Blast { power: 2.5, fire: true, break_blocks: false });
    assert_eq!(creeper::death_blast("minecraft:player_attack", false, &rules), plain);
    assert_eq!(creeper::death_blast("minecraft:lava", false, &rules), plain);
    assert_eq!(creeper::death_blast(creeper::BURST, false, &rules), plain);
    assert_eq!(creeper::death_blast("minecraft:player_attack", true, &rules).map(|b| b.power), Some(5.0));
    assert_eq!(creeper::death_blast("minecraft:generic_kill", false, &rules), None);
    assert_eq!(creeper::death_blast("minecraft:out_of_world", true, &rules), None);
}

#[test]
fn rules_gate_the_death_blast() {
    let rules = Settings::default();
    let hit = |r: Settings| creeper::death_blast("minecraft:arrow", false, &r);
    assert_eq!(hit(Settings { animals: false, ..rules }), None);
    assert_eq!(hit(Settings { creeper_death_explosion: false, ..rules }), None);
    assert_eq!(hit(Settings { creeper_death_fire: false, ..rules }).map(|b| b.fire), Some(false));
    assert_eq!(hit(Settings { creeper_death_block_damage: true, ..rules }).map(|b| b.break_blocks), Some(true));
}

#[test]
fn a_tamed_creeper_is_lit_only_by_its_owner() {
    let never = |_| false;
    assert!(creeper::may_light(None, 1, never));
    assert!(creeper::may_light(Some(Owner::Player(1)), 1, never));
    assert!(!creeper::may_light(Some(Owner::Player(1)), 2, never));
    assert!(creeper::may_light(Some(Owner::Colony(4)), 2, |id| id == 4));
    assert!(!creeper::may_light(Some(Owner::Colony(4)), 2, never));
    assert!(creeper::is_lighter("minecraft:flint_and_steel") && creeper::is_lighter("minecraft:fire_charge"));
    assert!(!creeper::is_lighter("minecraft:stick"));
}

#[test]
fn the_sac_fills_over_a_day_and_slows_with_hunger() {
    let def = AnimalDef { body_size: Some(1.0), ..Default::default() };
    let sac = Product { kind: ProductType::Interact, tool: None, result: "foundry_settlements:volatile_oil".into(), count: 11, extra: Vec::new(), interval: 24_000 };
    let due = |food: f32| {
        let data = AnimalData { food, ..Default::default() };
        gather::effective_interval(&sac, &data, &def, false, true)
    };
    assert_eq!(due(1.0), Some(24_000));
    assert_eq!(due(0.2), Some(48_000));
    assert_eq!(due(0.0), None);
    let mut data = AnimalData { next_product: vec![gather::next_due_at(100, &sac, &AnimalData::default(), &def, false, false)], ..Default::default() };
    assert!(!gather::is_due(0, &sac, &data, &def, false, false, 24_099));
    assert!(gather::is_due(0, &sac, &data, &def, false, false, 24_100));
    data.next_product.clear();
    assert!(gather::is_due(0, &sac, &data, &def, false, false, 0));
}
