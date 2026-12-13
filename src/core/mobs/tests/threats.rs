use crate::core::Creature;
use crate::core::animals::Flags;
use crate::core::animals::data::AnimalDef;
use crate::core::animals::mobrules::{Behaviour, MobRule};
use crate::core::mobs::traits::{MobTag, apply_tag, should_drive_target, valid_driver_target};
use crate::core::mobs::{TAG_LOOT, TAG_MAD, TAG_NEUTRAL};
use std::collections::HashMap;

fn creature_from_flags(kind: &str, hostile: bool, f: Flags) -> Creature {
    Creature {
        handle: 1,
        kind: kind.to_owned(),
        pos: [0.0, 64.0, 0.0],
        hostile,
        can_breed: !hostile,
        woolly: false,
        tamed: f.tamed,
        downed: f.downed,
        corpse: f.corpse,
        baby: f.baby,
        owner: f.owner,
        calm: f.calm,
        mad: f.mad,
        carrying_loot: f.loot,
        prey: None,
    }
}

#[test]
fn mad_wolf_and_mad_overworld_hoglin_are_threats() {
    let mut table = HashMap::new();
    let row = AnimalDef::default();

    let mut wolf_tags = Vec::new();
    let wolf_flags = apply_tag(&mut table, 10, "minecraft:wolf", Some(&row), &mut wolf_tags, MobTag::Mad, true, None, None);
    assert!(wolf_tags.iter().any(|t| t == TAG_MAD));
    assert!(wolf_flags.mad);
    assert!(creature_from_flags("minecraft:wolf", false, wolf_flags).is_threat());

    let mut hoglin_tags = vec![TAG_NEUTRAL.to_owned()];
    let calm_hoglin = apply_tag(&mut table, 11, "minecraft:hoglin", Some(&row), &mut hoglin_tags, MobTag::Neutral, true, None, None);
    assert!(calm_hoglin.calm);
    assert!(!creature_from_flags("minecraft:hoglin", true, calm_hoglin).is_threat());

    let mad_hoglin = apply_tag(&mut table, 11, "minecraft:hoglin", Some(&row), &mut hoglin_tags, MobTag::Mad, true, None, None);
    assert!(mad_hoglin.mad);
    assert!(creature_from_flags("minecraft:hoglin", true, mad_hoglin).is_threat());
}

#[test]
fn unprovoked_neutral_witch_and_enderman_are_not_threats() {
    let neutral = MobRule { behaviour: Some(Behaviour::Neutral), ..Default::default() };
    for kind in ["minecraft:witch", "minecraft:enderman"] {
        let mut table = HashMap::new();
        let mut tags = Vec::new();
        let f = apply_tag(&mut table, 20, kind, None, &mut tags, MobTag::Held, false, Some(&neutral), None);
        assert!(f.calm, "{kind}");
        assert!(!creature_from_flags(kind, true, f).is_threat(), "{kind}");
    }
}

#[test]
fn fox_is_threat_only_while_carrying_stolen_food() {
    let mut table = HashMap::new();
    let row = AnimalDef::default();
    let mut tags = Vec::new();

    let wild = creature_from_flags("minecraft:fox", false, Flags::default());
    assert!(!wild.is_threat());

    let carrying = apply_tag(&mut table, 30, "minecraft:fox", Some(&row), &mut tags, MobTag::Loot, true, None, None);
    assert!(tags.iter().any(|t| t == TAG_LOOT));
    assert!(carrying.loot);
    assert!(creature_from_flags("minecraft:fox", false, carrying).is_threat());

    let dropped = apply_tag(&mut table, 30, "minecraft:fox", Some(&row), &mut tags, MobTag::Loot, false, None, None);
    assert!(!tags.iter().any(|t| t == TAG_LOOT));
    assert!(!dropped.loot);
    assert!(!creature_from_flags("minecraft:fox", false, dropped).is_threat());
}

#[test]
fn tag_writer_inserts_row_for_entity_unflagged_at_join_and_covers_all_tags() {
    let mut table = HashMap::new();
    let row = AnimalDef::default();
    let mut tags = Vec::new();
    assert!(!table.contains_key(&99));

    let f = apply_tag(&mut table, 99, "minecraft:spider", Some(&row), &mut tags, MobTag::Hive, true, None, None);
    assert!(table.contains_key(&99));
    assert!(f.hive && f.tameable);

    let f = apply_tag(&mut table, 99, "minecraft:spider", Some(&row), &mut tags, MobTag::HiveLocked, true, None, None);
    assert!(f.hive && !f.tameable);

    let f = apply_tag(&mut table, 99, "minecraft:spider", Some(&row), &mut tags, MobTag::Risen, true, None, None);
    assert!(!f.tameable && !f.downable && !f.corpse_ok);
}

#[test]
fn target_driver_gates_and_filters() {
    let mad = Flags { mad: true, ..Default::default() };
    let hive = Flags { hive: true, ..Default::default() };
    assert!(should_drive_target(mad, Behaviour::Vanilla));
    assert!(!should_drive_target(mad, Behaviour::Harmless));
    assert!(!should_drive_target(Flags { mad: true, downed: true, ..Default::default() }, Behaviour::Vanilla));
    assert!(!should_drive_target(Flags { mad: true, tamed: true, ..Default::default() }, Behaviour::Vanilla));

    assert!(!valid_driver_target(mad, "minecraft:wolf", Flags::default(), "minecraft:wolf"));
    assert!(valid_driver_target(mad, "minecraft:wolf", Flags::default(), "minecraft:cow"));
    assert!(!valid_driver_target(hive, "minecraft:spider", hive, "minecraft:cave_spider"));
    assert!(valid_driver_target(hive, "minecraft:spider", Flags::default(), "minecraft:player"));
    assert!(!valid_driver_target(mad, "minecraft:wolf", Flags { downed: true, ..Default::default() }, "minecraft:cow"));
}
