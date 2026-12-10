use crate::core::camp::Camp;
use crate::core::mobs::boss::{counts_for_camp, remains_pos, BossKind};

#[test]
fn members_and_nearby_claims_count() {
    let camp = Camp::new(1, "Test", [0, 64, 0]);
    assert!(counts_for_camp(&camp, BossKind::Dragon, [1000, 64, 0], Some(1)));
    assert!(counts_for_camp(&camp, BossKind::Wither, [192, 64, 0], None));
    assert!(!counts_for_camp(&camp, BossKind::Warden, [300, 64, 0], None));
}

#[test]
fn dragon_uses_the_hall_other_bosses_the_death_site() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.hall = Some([10, 64, 10]);
    assert_eq!(remains_pos(&camp, BossKind::Dragon, [30, 64, 30]), [10, 64, 10]);
    assert_eq!(remains_pos(&camp, BossKind::Wither, [30, 64, 30]), [30, 64, 30]);
}
