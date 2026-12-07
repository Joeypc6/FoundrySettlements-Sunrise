//! TS3-icebox: the pure rules (ice life and temperature, the consume/burn cycle, the supply
//! threshold, the freezer rule).

use super::*;
use crate::core::body;

fn held(items: &[(&str, u32)]) -> Counts {
    items.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
}

const P: Pos = [0, 64, 0];

#[test]
fn life_and_temp_tables() {
    assert_eq!([life(IceKind::Ice), life(IceKind::Packed), life(IceKind::Blue)], [24_000, 48_000, 96_000]);
    assert_eq!([internal_c(IceKind::Ice), internal_c(IceKind::Packed), internal_c(IceKind::Blue)], [-1.0, -4.0, -10.0]);
    assert_eq!(IceKind::of_item("minecraft:blue_ice"), Some(IceKind::Blue));
    assert_eq!(IceKind::of_item("minecraft:snow_block"), None);
}

#[test]
fn consumes_one_ice_at_a_time() {
    let mut b = IceBox::new(P);
    let mut h = held(&[("minecraft:packed_ice", 3)]);
    for round in 0..3 {
        assert_eq!(b.tick(&h, 20.0, 120), Action::Consume(IceKind::Packed), "round {round}");
        assert_eq!(b.left, 48_000);
        *h.get_mut("minecraft:packed_ice").unwrap() -= 1;
        for _ in 0..399 {
            assert_eq!(b.tick(&h, 20.0, 120), Action::None);
        }
        assert_eq!(b.left, 120);
        let last = b.tick(&h, 20.0, 120);
        if round < 2 {
            assert_eq!(last, Action::None, "ice is still held: the next pass consumes");
            assert_eq!(b.left, 0);
        } else {
            assert_eq!(last, Action::Dry, "the last one ran out");
        }
    }
    assert_eq!(b.tick(&h, 20.0, 120), Action::None, "dry stays quiet");
}

#[test]
fn prefers_blue_then_packed() {
    let h = held(&[("minecraft:ice", 5), ("minecraft:packed_ice", 2), ("minecraft:blue_ice", 1)]);
    assert_eq!(best(&h), Some(IceKind::Blue));
    let h = held(&[("minecraft:ice", 5), ("minecraft:packed_ice", 2)]);
    assert_eq!(best(&h), Some(IceKind::Packed));
    assert_eq!(best(&held(&[("minecraft:ice", 1)])), Some(IceKind::Ice));
    assert_eq!(best(&held(&[("minecraft:bread", 1)])), None);
}

#[test]
fn hot_room_burns_double() {
    let h = Counts::new();
    for (ambient, per_pass) in [(30.0, 240), (25.0, 120), (25.01, 240), (-5.0, 120)] {
        let mut b = IceBox { pos: P, kind: Some(IceKind::Packed), left: 10_000, queued: 0 };
        b.tick(&h, ambient, 120);
        assert_eq!(10_000 - b.left, per_pass, "ambient {ambient}");
    }
}

#[test]
fn temperature_while_cold_else_ambient() {
    let mut b = IceBox { pos: P, kind: Some(IceKind::Packed), left: 5, queued: 0 };
    assert_eq!(b.temp(20.0), -4.0);
    assert!(b.cold());
    b.left = 0;
    assert_eq!(b.temp(20.0), 20.0);
    assert!(!b.cold());
    assert_eq!(IceBox::new(P).temp(-3.0), -3.0);
}

#[test]
fn wants_ice_threshold() {
    let mut b = IceBox::new(P);
    assert!(b.wants_ice(&held(&[("minecraft:packed_ice", 1)])), "held 1, nothing burning");
    assert!(!b.wants_ice(&held(&[("minecraft:packed_ice", 4)])));
    assert!(b.wants_ice(&Counts::new()));
    b.left = 100;
    assert!(!b.wants_ice(&held(&[("minecraft:packed_ice", 1)])), "1 held + 1 burning = 2 > 1");
    assert!(b.wants_ice(&Counts::new()), "0 held + 1 burning = 1 <= 1");
    // Ice in the box counts across the three kinds.
    assert_eq!(ice_held(&held(&[("minecraft:ice", 1), ("minecraft:blue_ice", 2), ("minecraft:bread", 9)])), 3);
}

#[test]
fn accepts_rule() {
    let heart = body::natural_part_items()[0];
    assert!(needs_freezer(heart));
    assert!(is_loose_part(heart));
    assert!(!accepts(false, heart), "a dry chest rejects a heart");
    assert!(!accepts(true, heart), "TS4: no container takes a part, a freezer chest included");
    assert!(accepts(false, "minecraft:bread") && accepts(true, "minecraft:bread"));
    assert!(needs_freezer("foundry_settlements:corpse") && !is_loose_part("foundry_settlements:corpse"));
    assert!(!needs_freezer("foundry_settlements:bionic_arm"));
}

#[test]
fn free_slots_count_stacks() {
    assert_eq!(free_slots(&Counts::new()), 27);
    assert_eq!(free_slots(&held(&[("minecraft:bread", 65), ("minecraft:coal", 1)])), 24);
    assert_eq!(free_slots(&held(&(0..40).map(|i| (Box::leak(format!("x:{i}").into_boxed_str()) as &str, 1)).collect::<Vec<_>>())), 0);
}

#[test]
fn perishables_rank_fish_then_raw_then_cooked() {
    let (cod, beef, cooked) = (perishable_rank("minecraft:cod").unwrap(), perishable_rank("minecraft:beef").unwrap(), perishable_rank("minecraft:cooked_beef").unwrap());
    assert!(cod < beef && beef < cooked, "raw fish, raw meat, then meals: {cod} {beef} {cooked}");
    assert!(perishable_rank("minecraft:bread").is_some(), "bread rots in 4 days");
    assert_eq!(perishable_rank("minecraft:wheat"), None, "40 days is not worth the haul");
    assert_eq!(perishable_rank("minecraft:golden_apple"), None);
}

#[test]
fn days_left_counts_the_burning_item_and_the_held_ones() {
    let b = IceBox { pos: P, kind: Some(IceKind::Packed), left: 24_000, queued: 0 };
    let d = b.days_left(&held(&[("minecraft:packed_ice", 2), ("minecraft:blue_ice", 1)]));
    assert!((d - (1.0 + 4.0 + 4.0)).abs() < 1e-4, "{d}");
}
