//! I3a hive insect stats, defence radius, heatstroke and behaviour tests.

use super::super::insects::*;
use super::super::{INSECTS, Site, SiteKind};
use crate::core::animals::mobrules::Behaviour;
use crate::core::camp::Camp;

#[test]
fn attribute_table_covers_only_the_three_hive_insects() {
    assert_eq!(stats("minecraft:spider"), Some(Stats { max_health: 40.0, armour: 4.0, attack: 5.0 }));
    assert_eq!(stats("minecraft:cave_spider"), Some(Stats { max_health: 24.0, armour: 3.0, attack: 3.0 }));
    assert_eq!(stats("minecraft:silverfish"), Some(Stats { max_health: 10.0, armour: 12.0, attack: 2.0 }));
    assert_eq!(stats("minecraft:zombie"), None);
    assert_eq!(stats("minecraft:bee"), None);
}

#[test]
fn pick_kind_respects_turn_order_2x2_clearance_and_spawn_switches() {
    let [spider, cave_spider, silverfish] = INSECTS;
    let all = |_: &str| true;
    assert_eq!(pick_kind(true, 0, &all), Some(silverfish));
    assert_eq!(pick_kind(true, 1, &all), Some(cave_spider));
    assert_eq!(pick_kind(true, 2, &all), Some(spider));
    assert_eq!(pick_kind(true, 3, &all), Some(silverfish));

    assert_eq!(pick_kind(false, 2, &all), Some(cave_spider));
    assert_eq!(pick_kind(false, 2, &|k| k == spider), None);
    assert_eq!(pick_kind(true, 2, &|k| k == spider), Some(spider));
    assert_eq!(pick_kind(true, 0, &|k| k != silverfish), Some(cave_spider));
    assert_eq!(pick_kind(true, 0, &|_| false), None);
}

#[test]
fn defence_radius_measures_ten_blocks_from_any_outbreak_hive() {
    let hives = [[0, 64, 0], [20, 64, 0]];
    assert!(!within_defence([0.5, 64.5, 0.5], &[]));
    assert!(within_defence([0.5, 64.5, 0.5], &hives));
    assert!(within_defence([10.5, 64.5, 0.5], &hives));
    assert!(!within_defence([10.51, 64.5, 0.5], &hives[..1]));
    assert!(within_defence([10.51, 64.5, 0.5], &hives));
    assert!(!within_defence([15.5, 64.5, 0.5], &[[0, 64, 0]]));
    assert!(within_defence([15.5, 64.5, 0.5], &hives));
}

#[test]
fn heatstroke_triggers_strictly_above_100_c() {
    assert!(!takes_heat_damage(99.9));
    assert!(!takes_heat_damage(100.0));
    assert!(takes_heat_damage(100.1));
    assert!(takes_heat_damage(150.0));
    assert!(!takes_heat_damage(f32::NAN));
    assert!(!takes_heat_damage(f32::INFINITY));
}

#[test]
fn tag_parsers_and_outbreak_hive_lookup() {
    let tags = vec![
        "foundry.hive".to_owned(),
        "foundry.hive_of.7".to_owned(),
        "foundry.hive_at.-12.40.8".to_owned(),
    ];
    assert_eq!(outbreak_of_tags(&tags), Some(7));
    assert_eq!(home_of_tags(&tags), Some([-12, 40, 8]));
    assert_eq!(outbreak_of_tags(&["foundry.hive_of.bad".to_owned()]), None);
    assert_eq!(home_of_tags(&["foundry.hive_at.1.2".to_owned()]), None);

    let mut camp = Camp::new(1, "Deephold", [0, 64, 0]);
    camp.infest_sites.push(Site { id: 1, kind: SiteKind::Hive, pos: [1, 2, 3], outbreak: Some(7), ..Default::default() });
    camp.infest_sites.push(Site { id: 2, kind: SiteKind::Hive, pos: [4, 5, 6], outbreak: Some(8), ..Default::default() });
    camp.infest_sites.push(Site { id: 3, kind: SiteKind::Spawner, pos: [7, 8, 9], outbreak: Some(7), ..Default::default() });
    assert_eq!(outbreak_hives(&[camp.clone()], Some(7)), vec![[1, 2, 3]]);
    assert!(outbreak_hives(&[camp], None).is_empty());
}

#[test]
fn targeting_respects_defence_radius_retaliation_and_mob_rules() {
    assert!(may_target(Behaviour::Vanilla, true, false, false, false, true));
    assert!(!may_target(Behaviour::Vanilla, false, false, false, false, true));
    assert!(may_target(Behaviour::Vanilla, false, true, false, false, true));
    assert!(may_target(Behaviour::Vanilla, false, false, false, false, false));

    assert!(!may_target(Behaviour::Harmless, true, true, false, false, true));
    assert!(!may_target(Behaviour::Neutral, true, false, false, false, true));
    assert!(may_target(Behaviour::Neutral, false, true, false, false, true));

    assert!(!may_target(Behaviour::Vanilla, true, true, true, false, true));
    assert!(!may_target(Behaviour::Vanilla, true, true, false, true, true));
}

#[test]
fn block_changes_stats_guard_and_persistence_release() {
    assert!(blocks_block_change("minecraft:spider", true, false));
    assert!(blocks_block_change("minecraft:silverfish", true, false));
    assert!(blocks_block_change("minecraft:silverfish", false, true));
    assert!(!blocks_block_change("minecraft:silverfish", false, false));
    assert!(!blocks_block_change("minecraft:spider", false, true));

    let spider = stats("minecraft:spider").unwrap();
    assert!(needs_initial_stats(16.0, spider));
    assert!(!needs_initial_stats(40.0, spider));

    assert!(should_release_persistence(true, false));
    assert!(!should_release_persistence(true, true));
    assert!(!should_release_persistence(false, false));
}

#[test]
fn tame_lock_holds_while_any_outbreak_hive_stands_and_lifts_after() {
    let tags = vec!["foundry.hive_of.7".to_owned(), "foundry.hive_at.1.2.3".to_owned()];
    let mut camp = Camp::new(1, "Deephold", [0, 64, 0]);
    camp.infest_sites.push(Site { id: 1, kind: SiteKind::Hive, pos: [1, 2, 3], outbreak: Some(7), ..Default::default() });
    camp.infest_sites.push(Site { id: 2, kind: SiteKind::Hive, pos: [4, 5, 6], outbreak: Some(7), ..Default::default() });
    assert!(hive_blocks_tame(&camp, Some(7)));
    assert!(!hive_blocks_tame(&camp, Some(8)));
    assert!(!hive_blocks_tame(&camp, None));

    camp.infest_sites.remove(0);
    assert_eq!(lock_wanted(&[camp.clone()], &tags, Some(false)), Some(true));
    camp.infest_sites.clear();
    assert_eq!(lock_wanted(&[camp.clone()], &tags, Some(false)), Some(false));
    assert_eq!(lock_wanted(&[], &tags, Some(true)), Some(true));
    assert_eq!(lock_wanted(&[], &tags, None), None);
    assert_eq!(lock_wanted(&[], &[], None), Some(false));
}

#[test]
fn only_hive_link_tags_are_shed_on_taming() {
    assert!(is_hive_link_tag("foundry.hive_of.7"));
    assert!(is_hive_link_tag("foundry.hive_at.1.2.3"));
    assert!(!is_hive_link_tag("foundry.hive"));
    assert!(!is_hive_link_tag("foundry.hive_locked"));
    assert!(!is_hive_link_tag("foundry.tamed"));
}

#[test]
fn only_a_hives_own_insect_is_refused_mob_griefing() {
    use crate::core::animals::Flags;
    use crate::core::mobs::traits::sync_flags;
    let hive = |tags: &[String]| sync_flags(Flags::default(), "minecraft:silverfish", None, tags, None, None, false).hive;
    let (ordinary, ours) = (hive(&[]), hive(&[crate::core::infest::TAG_HIVE.to_owned()]));
    assert!(may_grief(ordinary, true), "an ordinary silverfish may still hide");
    assert!(!may_grief(ours, true));
    assert!(!may_grief(ordinary, false), "a world with mob griefing off stays off");
}
