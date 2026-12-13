//! `animals_tests::creeper`.

use crate::core::animals::creeper::{self, Blast};
use crate::core::animals::volatile_oil::{Source, fire_allowed};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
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
    assert_eq!(creeper::death_blast("generic_kill", false, &rules), None);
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

/// Two colonies, and a spot just outside the second one's western border.
fn two_colonies() -> (Vec<Claim>, [f64; 3], [f64; 3]) {
    let claims = vec![Claim::of(&Camp::new(1, "Home", [0, 64, 0])), Claim::of(&Camp::new(2, "Other", [1000, 64, 0]))];
    let border = (500..).find(|x| claims[1].holds([*x, 64, 0])).unwrap();
    (claims, [0.5, 64.0, 0.5], [f64::from(border) - 3.0, 64.0, 0.5])
}

fn fire(claims: &[Claim], source: Source, at: [f64; 3], burns: bool) -> bool {
    creeper::death_plan(claims, source, at, 2.5, false, burns).fire
}

#[test]
fn a_kill_burns_a_claim_only_for_a_player_with_rights_there() {
    let (claims, inside, _) = two_colonies();
    let home = |_| Some([0, 64, 0]);
    let stranger = creeper::blast_source(Some(Owner::Player(9)), None, home);
    let member = creeper::blast_source(Some(Owner::Player(1)), None, home);
    assert!(!fire(&claims, stranger, inside, true));
    assert!(fire(&claims, member, inside, true));
    assert!(!fire(&claims, member, inside, fire_allowed(false, 128, true)), "mobGriefing off");
    assert!(!fire(&claims, member, inside, fire_allowed(true, 0, true)), "fire tick radius 0");
    assert!(!fire(&claims, member, inside, fire_allowed(true, 128, false)), "fire_spread off");
}

#[test]
fn an_environment_death_never_burns_another_colonys_claim() {
    let (claims, inside, near_other) = two_colonies();
    let home = |owner| matches!(owner, Owner::Colony(1)).then_some([0, 64, 0]);
    let own = creeper::blast_source(None, Some(Owner::Colony(1)), home);
    assert!(fire(&claims, own, inside, true), "its own colony");
    assert!(!fire(&claims, own, near_other, true), "beside another colony");
    assert!(!fire(&claims, own, [1000.5, 64.0, 0.5], true));
    assert!(fire(&claims, own, [500.5, 64.0, 500.5], true), "wilderness");
    let wild = creeper::blast_source(None, None, home);
    assert!(!fire(&claims, wild, inside, true));
    assert!(fire(&claims, wild, [500.5, 64.0, 500.5], true));
    assert_eq!(creeper::blast_source(Some(Owner::Colony(1)), None, home), Source::Thrown(None), "an animal of a colony is not a player");
}

#[test]
fn another_colonys_animal_cannot_make_a_wild_creeper_burn_its_claim() {
    let (claims, inside, near_other) = two_colonies();
    let home = |owner| matches!(owner, Owner::Colony(2)).then_some([1000, 64, 0]);
    let source = creeper::blast_source(Some(Owner::Colony(2)), None, home);
    assert_eq!(source, Source::Thrown(None));
    assert!(!fire(&claims, source, near_other, true));
    assert!(!fire(&claims, source, inside, true));
}

#[test]
fn a_body_needs_corpses_and_room_for_one() {
    let rules = Settings::default();
    assert!(creeper::keeps_body(&rules));
    assert!(!creeper::keeps_body(&Settings { corpse_cap: 0, ..rules }));
    assert!(!creeper::keeps_body(&Settings { corpses: false, ..rules }));
    assert!(!creeper::keeps_body(&Settings { animals: false, ..rules }));
}

#[test]
fn the_swell_rule_leaves_a_dying_creepers_blast_alone() {
    let rules = Settings { creeper_swell_block_damage: false, ..Settings::default() };
    assert!(creeper::swell_spares_blocks(&rules, false, 20.0));
    assert!(!creeper::swell_spares_blocks(&rules, false, 0.0), "no corpse: the death blast's own rule decides");
    assert!(!creeper::swell_spares_blocks(&rules, true, 1.0));
    assert!(!creeper::swell_spares_blocks(&Settings::default(), false, 20.0));
}

#[test]
fn death_fire_off_leaves_victims_unlit() {
    let rules = Settings::default();
    assert!(creeper::burns_victims(&rules));
    assert!(!creeper::burns_victims(&Settings { creeper_death_fire: false, ..rules }));
}
