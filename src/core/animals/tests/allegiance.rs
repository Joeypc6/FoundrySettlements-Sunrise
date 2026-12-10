//! `animals_tests::allegiance`.

use crate::core::animals::allegiance::{relation, Relations, Side, Stance};
use crate::core::camp::Camp;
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
        assert_eq!(relation(&table, Side::Player(10), Side::Player(30)), Stance::Neutral);
    }
}
