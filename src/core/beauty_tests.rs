use super::*;

#[test]
fn flowers_carpets_and_art_are_pretty_filth_is_ugly() {
    assert!(beauty_of("minecraft:poppy", None) > 0.0);
    assert_eq!(beauty_of("minecraft:red_carpet", None), 2.0);
    assert_eq!(beauty_of("minecraft:light_blue_carpet", None), 2.0);
    assert!(beauty_of("foundry_settlements:blood", None) <= -30.0);
    assert_eq!(beauty_of("foundry_settlements:corpse", None), -50.0);
    assert!(beauty_of("foundry_settlements:rubble", None) < 0.0);
    assert!(beauty_of("minecraft:dirt", None) < 0.0);
    assert_eq!(beauty_of("minecraft:stone", None), 0.0);
    assert_eq!(beauty_of("minecraft:air", None), 0.0);
}

#[test]
fn quality_scales_positive_beauty_only() {
    assert_eq!(beauty_of("foundry_settlements:chair", Some(Quality::Good)), 4.0);
    assert_eq!(beauty_of("foundry_settlements:chair", Some(Quality::Legendary)), 16.0);
    assert_eq!(beauty_of("foundry_settlements:blood", Some(Quality::Legendary)), -30.0);
    assert_eq!(beauty_of("foundry_settlements:chair", None), beauty_of("foundry_settlements:chair", Some(Quality::Normal)));
}

#[test]
fn sculptures_follow_size_and_round_above_100() {
    assert_eq!(beauty_of("foundry_settlements:sculpture_small", Some(Quality::Good)), 100.0);
    assert_eq!(beauty_of("foundry_settlements:sculpture_grand", None), 400.0);
    // 100 x 1.5 would not be exact; 50 x 3 = 150, a multiple of 5.
    assert_eq!(beauty_of("foundry_settlements:sculpture_small", Some(Quality::Excellent)) % 5.0, 0.0);
}

#[test]
fn area_is_the_average() {
    let cells = ["minecraft:red_carpet", "minecraft:stone", "foundry_settlements:blood", "minecraft:stone"];
    let b = area_beauty(cells.iter().copied());
    assert!((b - (2.0 - 30.0) / 4.0).abs() < 1e-4);
    assert_eq!(area_beauty(std::iter::empty()), 0.0);
}

#[test]
fn stacked_cells_sum_before_averaging() {
    let cells = vec![vec![("minecraft:red_carpet", None), ("foundry_settlements:chair", Some(Quality::Good))], vec![("minecraft:stone", None)]];
    let b = area_beauty_stacked(cells.into_iter().map(|c| c.into_iter()));
    assert!((b - 3.0).abs() < 1e-4);
}

#[test]
fn mood_thresholds_match_the_reference() {
    for (beauty, mood) in [(6.0, 15), (5.0, 10), (4.5, 10), (3.0, 5), (2.5, 5), (0.0, 0), (-0.5, 0), (-1.0, -5), (-3.5, -5), (-3.7, -10), (-4.0, -15), (-9.0, -15)] {
        assert_eq!(mood_for_beauty(beauty), mood, "beauty {beauty}");
    }
}

#[test]
fn need_target_is_monotone_and_hits_the_bands() {
    assert_eq!(need_target(6.0), 100.0);
    assert!((need_target(4.5) - 85.0).abs() < 1e-3);
    assert!((need_target(2.5) - 65.0).abs() < 1e-3);
    assert!((need_target(-0.5) - 35.0).abs() < 1e-3);
    assert!((need_target(-3.5) - 15.0).abs() < 1e-3);
    assert_eq!(need_target(-4.0), 0.0);
    let mut last = -1.0;
    let mut b = -6.0;
    while b < 8.0 {
        let n = need_target(b);
        assert!(n >= last);
        last = n;
        b += 0.1;
    }
    assert_eq!(mood_for_need(need_target(0.0)), 0);
    assert_eq!(mood_for_need(100.0), 15);
    assert_eq!(mood_for_need(0.0), -15);
}

#[test]
fn need_rises_faster_than_it_falls_and_holds_asleep() {
    let up = tick_need(50.0, 6.0, 1000, true) - 50.0;
    let down = 50.0 - tick_need(50.0, -4.0, 1000, true);
    assert!(up > down && down > 0.0);
    assert_eq!(tick_need(50.0, 6.0, 1000, false), 50.0);
    assert_eq!(tick_need(99.0, 6.0, 100_000, true), 100.0);
    assert_eq!(tick_need(10.0, -4.0, 100_000, true), 0.0);
}

#[test]
fn cleanliness_follows_filth() {
    assert!(cleanliness_of("foundry_settlements:vomit") < cleanliness_of("foundry_settlements:blood"));
    assert_eq!(cleanliness_of("minecraft:stone"), 0.0);
    assert!(is_filth("minecraft:cobweb") && !is_filth("minecraft:poppy"));
    let dirty = area_cleanliness(["foundry_settlements:vomit", "minecraft:stone"].into_iter());
    assert!(dirty < 0.0);
    assert_eq!(cleanliness_label(0.0), "Clean");
    assert_eq!(cleanliness_label(-2.0), "Very dirty");
    assert!(cleanliness_factor(-2.0) < cleanliness_factor(0.0));
}

#[test]
fn thought_labels() {
    assert_eq!(thought_label(5), "Pretty environment");
    assert_eq!(thought_label(-5), "Unsightly environment");
    assert_eq!(thought_label(0), "");
}

#[test]
fn the_royal_bed_adds_room_beauty() {
    for side in ["left", "right"] {
        let id = format!("foundry_settlements:royal_bed_{side}");
        assert_eq!(beauty_of(&id, None), 3.0);
        assert!(beauty_of(&id, None) > beauty_of("foundry_settlements:double_bed_left", None));
    }
    let plain = ["minecraft:stone"; 8];
    let furnished = ["minecraft:stone", "minecraft:stone", "minecraft:stone", "minecraft:stone", "foundry_settlements:royal_bed_left", "foundry_settlements:royal_bed_right", "foundry_settlements:royal_bed_left", "foundry_settlements:royal_bed_right"];
    assert!(area_beauty(furnished.into_iter()) > area_beauty(plain.into_iter()));
}
