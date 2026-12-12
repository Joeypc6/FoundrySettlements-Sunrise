//! `animals_tests::allegiance`.

use crate::core::animals::Owner;
use crate::core::animals::allegiance::{
    Relations, Side, Stance, blocks_ally_damage, clears_target, defender_clears, hostile_to, is_defender, keeps_target, people, relation,
};
use crate::core::camp::Camp;
use crate::core::factions::{Faction, FactionKind, Status};
use crate::core::prison::{self, Kind};
use crate::core::raids::{Active, Member, Point};
use crate::core::Creature;
use crate::core::permissions::Rank;

#[test]
fn colony_ranks_and_other_colonies_follow_their_current_standing() {
    let mut first = Camp::new(10, "first", [0, 0, 0]);
    first.colony_id = 1;
    let mut second = Camp::new(20, "second", [0, 0, 0]);
    second.colony_id = 2;
    first.permissions.set_rank(30, Rank::Friend);
    first.permissions.set_rank(20, Rank::Hostile);
    let table = Relations::build(&[first, second]);
    assert_eq!(relation(&table, Side::Colony(1), Side::Player(10)), Stance::Ally);
    assert_eq!(relation(&table, Side::Colony(1), Side::Player(30)), Stance::Ally);
    assert_eq!(relation(&table, Side::Colony(1), Side::Player(20)), Stance::Hostile);
    assert_eq!(relation(&table, Side::Colony(1), Side::Colony(2)), Stance::Hostile);
    assert_eq!(relation(&table, Side::Colony(1), Side::Player(40)), Stance::Neutral);
    assert_eq!(relation(&table, Side::Player(40), Side::Player(40)), Stance::Ally);
    assert_eq!(relation(&table, Side::Player(40), Side::Monster), Stance::Hostile);
}

#[test]
fn shared_owner_colony_standings_do_not_depend_on_camp_order() {
    let mut first = Camp::new(10, "first", [0, 0, 0]);
    first.colony_id = 1;
    first.permissions.set_rank(30, Rank::Friend);
    let mut second = Camp::new(10, "second", [0, 0, 0]);
    second.colony_id = 2;
    second.permissions.set_rank(30, Rank::Hostile);
    for camps in [[first.clone(), second.clone()], [second.clone(), first.clone()]] {
        let table = Relations::build(&camps);
        assert_eq!(relation(&table, Side::Colony(1), Side::Player(30)), Stance::Ally);
        assert_eq!(relation(&table, Side::Colony(2), Side::Player(30)), Stance::Hostile);
        assert_eq!(relation(&table, Side::Player(10), Side::Player(30)), Stance::Ally);
    }
}

#[test]
fn only_hostiles_and_provoking_neutrals_stay_targets() {
    assert!(!keeps_target(Stance::Ally, true));
    assert!(!keeps_target(Stance::Neutral, false));
    assert!(keeps_target(Stance::Neutral, true));
    assert!(keeps_target(Stance::Hostile, false));
    assert!(is_defender("minecraft:iron_golem"));
    assert!(!is_defender("minecraft:wolf"));
}

#[test]
fn faction_standing_reaches_the_colony_and_its_owner() {
    let mut camp = Camp::new(10, "first", [0, 0, 0]);
    camp.colony_id = 1;
    let mut faction = Faction::new(FactionKind::CivilSettlement, "f".into(), "l".into(), Vec::new());
    faction.status = Status::Hostile;
    let id = faction.id;
    camp.factions.list = vec![faction];
    let table = Relations::build(&[camp]);
    assert_eq!(relation(&table, Side::Colony(1), Side::Faction(id)), Stance::Hostile);
    assert_eq!(relation(&table, Side::Player(10), Side::Faction(id)), Stance::Hostile);
    assert_eq!(relation(&table, Side::Player(40), Side::Faction(id)), Stance::Neutral);
}

#[test]
fn animals_of_an_enemy_owner_are_threats() {
    let mut first = Camp::new(10, "first", [0, 0, 0]);
    first.colony_id = 1;
    first.permissions.set_rank(20, Rank::Hostile);
    let mut second = Camp::new(20, "second", [0, 0, 0]);
    second.colony_id = 2;
    let mut camps = [first, second];
    Relations::build(&camps).mark_hostile_colonies(&mut camps);
    let tamed = |owner| Creature { tamed: true, owner: Some(owner), ..Default::default() };
    assert!(hostile_to(&camps[0], &tamed(Owner::Player(20))));
    assert!(hostile_to(&camps[0], &tamed(Owner::Colony(2))));
    assert!(!hostile_to(&camps[0], &tamed(Owner::Colony(1))));
    assert!(!hostile_to(&camps[0], &tamed(Owner::Player(10))));
    assert!(!hostile_to(&camps[0], &tamed(Owner::Player(30))));
    assert!(!hostile_to(&camps[1], &tamed(Owner::Colony(1))));
    assert!(camps[0].is_threat(&tamed(Owner::Player(20))));
}

#[test]
fn prisoners_are_on_no_side_and_raiders_are_monsters() {
    let mut camp = Camp::new(10, "first", [0, 0, 0]);
    camp.colony_id = 1;
    camp.recruit(100, "Ada", 0).unwrap();
    camp.recruit(101, "Bo", 0).unwrap();
    camp.colonists[1].prisoner = Some(prison::capture(7, 1, Kind::Raider, true, false, Some([0, 0, 0])).unwrap().prisoner);
    let member = Member { uuid: 500, kind: "foundry_settlements:barbarian".into(), elite: false, turned_record: None };
    camp.raids.active = Some(Active { points: vec![Point { members: vec![member], ..Point::default() }], ..Active::default() });
    let list = people(&[camp]);
    assert_eq!(list.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), vec![(100, Side::Colony(1)), (500, Side::Monster)]);
}

#[test]
fn colony_land_is_the_claim_around_its_hall() {
    let mut camp = Camp::new(10, "first", [0, 0, 0]);
    camp.colony_id = 1;
    camp.claim_radius = 1;
    camp.hall = Some([160, 64, 0]);
    let table = Relations::build(&[camp]);
    assert!(table.colony_holds(1, [160 + 16, 64, -1]));
    assert!(!table.colony_holds(1, [0, 64, 0]));
    assert!(!table.colony_holds(2, [160, 64, 0]));
}

#[test]
fn a_players_animals_share_the_books_of_their_colonies() {
    let mut own = Camp::new(10, "own", [0, 0, 0]);
    own.colony_id = 1;
    own.permissions.set_rank(30, Rank::Friend);
    own.permissions.set_rank(20, Rank::Hostile);
    let mut enemy = Camp::new(20, "enemy", [0, 0, 0]);
    enemy.colony_id = 2;
    let table = Relations::build(&[own, enemy]);
    let me = Side::Player(10);
    assert_eq!(relation(&table, me, Side::Colony(1)), Stance::Ally);
    assert_eq!(relation(&table, me, Side::Player(30)), Stance::Ally);
    assert_eq!(relation(&table, me, Side::Player(20)), Stance::Hostile);
    assert_eq!(relation(&table, me, Side::Colony(2)), Stance::Hostile);
    assert_eq!(relation(&table, me, Side::Player(40)), Stance::Neutral);
    let owner = Owner::Player(10);
    assert!(blocks_ally_damage(&table, owner, Some(Side::Colony(1))));
    assert!(!blocks_ally_damage(&table, owner, Some(Side::Colony(2))));
}

#[test]
fn targets_damage_and_golems_follow_the_owner() {
    let mut camp = Camp::new(10, "first", [0, 0, 0]);
    camp.colony_id = 1;
    camp.claim_radius = 1;
    let table = Relations::build(&[camp]);
    let owner = Owner::Colony(1);
    assert!(clears_target(&table, owner, Side::Colony(1), true));
    assert!(clears_target(&table, owner, Side::Other, false));
    assert!(!clears_target(&table, owner, Side::Other, true));
    assert!(!clears_target(&table, owner, Side::Monster, false));
    assert!(blocks_ally_damage(&table, owner, Some(Side::Player(10))));
    assert!(!blocks_ally_damage(&table, owner, Some(Side::Monster)));
    assert!(!blocks_ally_damage(&table, owner, None));
    assert!(defender_clears(&table, "minecraft:iron_golem", owner, [0, 64, 0]));
    assert!(!defender_clears(&table, "minecraft:iron_golem", owner, [200, 64, 0]));
    assert!(!defender_clears(&table, "minecraft:zombie", owner, [0, 64, 0]));
    assert!(!defender_clears(&table, "minecraft:iron_golem", Owner::Player(10), [0, 64, 0]));
}

/// Player 10 owns two colonies; player 20 owns colony 3 and gets one rank from each.
fn ranked_twice(first: u32, second: u32, ranks: [Rank; 2]) -> [Camp; 3] {
    let mut a = Camp::new(10, "a", [0, 0, 0]);
    a.colony_id = first;
    a.permissions.set_rank(20, ranks[0]);
    let mut b = Camp::new(10, "b", [0, 0, 0]);
    b.colony_id = second;
    b.permissions.set_rank(20, ranks[1]);
    let mut theirs = Camp::new(20, "theirs", [0, 0, 0]);
    theirs.colony_id = 3;
    [a, b, theirs]
}

#[test]
fn any_ally_ranking_wins_for_a_players_own_animals() {
    let owner = Owner::Player(10);
    for (first, second) in [(1, 2), (2, 1)] {
        let camps = ranked_twice(first, second, [Rank::Friend, Rank::Hostile]);
        let mut reversed = camps.clone();
        reversed.reverse();
        for camps in [camps, reversed] {
            let table = Relations::build(&camps);
            for person in [Side::Player(20), Side::Colony(3)] {
                assert_eq!(relation(&table, Side::Player(10), person), Stance::Ally);
                assert!(clears_target(&table, owner, person, true));
                assert!(blocks_ally_damage(&table, owner, Some(person)));
            }
            // Each colony's own animals still follow that colony's book.
            assert_eq!(relation(&table, Side::Colony(first), Side::Player(20)), Stance::Ally);
            assert_eq!(relation(&table, Side::Colony(second), Side::Player(20)), Stance::Hostile);
            assert_eq!(relation(&table, Side::Colony(second), Side::Colony(3)), Stance::Hostile);
        }
    }
}

#[test]
fn a_person_every_colony_calls_hostile_is_still_an_enemy() {
    let owner = Owner::Player(10);
    let table = Relations::build(&ranked_twice(1, 2, [Rank::Hostile, Rank::Hostile]));
    for person in [Side::Player(20), Side::Colony(3)] {
        assert_eq!(relation(&table, Side::Player(10), person), Stance::Hostile);
        assert!(!clears_target(&table, owner, person, false));
        assert!(!blocks_ally_damage(&table, owner, Some(person)));
    }
}
