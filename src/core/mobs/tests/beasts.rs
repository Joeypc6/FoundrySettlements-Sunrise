use crate::core::animals::Flags;
use crate::core::animals::data::{AnimalDef, PredatorDef, Trainability, breed_food};
use crate::core::animals::mobrules::Behaviour;
use crate::core::mobs::beasts::{
    HOGLIN, KIN_REVENGE_RADIUS, NETHER, OVERWORLD_HOGLIN_CAP, OVERWORLD_HOGLIN_CAP_RADIUS,
    PASSING_SNIFFER_LEAVE_GRACE, PASSING_SNIFFER_LOOT_TABLE, PASSING_SNIFFER_STAY_TICKS,
    PassingAction, RAVAGER, SNIFFER, child_inherits_overworld_hoglin, count_nearby_hoglins,
    keep_from_despawn, kin_in_range, kin_may_join, kin_revenge_eligible, leave_target,
    overworld_hoglin_allowed, overworld_hoglin_tags, passing_sniffer_action,
    passing_sniffer_bonus_loot, passing_sniffer_done, ravager_griefing_blocked,
};
use crate::core::mobs::traits::{Traits, traits};
use crate::core::mobs::{TAG_NEUTRAL, TAG_OVERWORLD, TAG_RAID};
use std::collections::HashMap;

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum DataMapEntry<V> {
    Conditional { value: V },
    Direct(V),
}

impl<V> DataMapEntry<V> {
    fn into_inner(self) -> V {
        match self {
            DataMapEntry::Conditional { value } | DataMapEntry::Direct(value) => value,
        }
    }
}

#[derive(serde::Deserialize)]
struct DataMapFile<V> {
    values: HashMap<String, DataMapEntry<V>>,
}

const ANIMAL_JSON: &str = include_str!("../../../../data/foundry_settlements/data_maps/entity_type/animal.json");
const PASSING_SNIFFER_LOOT_JSON: &str =
    include_str!("../../../../data/foundry_settlements/loot_table/entities/passing_sniffer.json");

#[test]
fn kin_revenge_radius_and_eligibility() {
    let victim = [10.0, 64.0, 10.0];
    assert!(kin_in_range(victim, [10.0 + KIN_REVENGE_RADIUS, 64.0, 10.0]));
    assert!(!kin_in_range(victim, [10.0 + KIN_REVENGE_RADIUS + 0.01, 64.0, 10.0]));

    let def = AnimalDef { kin_revenge: Some(true), ..AnimalDef::default() };
    let wild = Flags::default();
    assert!(kin_revenge_eligible(&def, wild, false, Behaviour::Vanilla, false));
    assert!(kin_revenge_eligible(&def, wild, false, Behaviour::Neutral, false));
    assert!(!kin_revenge_eligible(&def, wild, true, Behaviour::Vanilla, false));
    assert!(!kin_revenge_eligible(&def, wild, false, Behaviour::Harmless, false));
    assert!(!kin_revenge_eligible(&def, wild, false, Behaviour::Vanilla, true));
    assert!(!kin_revenge_eligible(&def, Flags { tamed: true, ..wild }, false, Behaviour::Vanilla, false));
    assert!(!kin_revenge_eligible(&def, Flags { downed: true, ..wild }, false, Behaviour::Vanilla, false));
    assert!(!kin_revenge_eligible(&def, Flags { corpse: true, ..wild }, false, Behaviour::Vanilla, false));
    assert!(!kin_revenge_eligible(&AnimalDef::default(), wild, false, Behaviour::Vanilla, false));

    assert!(kin_may_join(wild, Behaviour::Vanilla));
    assert!(kin_may_join(wild, Behaviour::Neutral));
    assert!(!kin_may_join(wild, Behaviour::Harmless));
    assert!(!kin_may_join(Flags { tamed: true, ..wild }, Behaviour::Vanilla));
    assert!(!kin_may_join(Flags { baby: true, ..wild }, Behaviour::Vanilla));
}

#[test]
fn overworld_hoglin_tags_only_outside_nether() {
    assert!(overworld_hoglin_tags(NETHER).is_empty());
    assert_eq!(overworld_hoglin_tags("minecraft:overworld"), &[TAG_OVERWORLD, TAG_NEUTRAL]);
    assert_eq!(overworld_hoglin_tags("minecraft:the_end"), &[TAG_OVERWORLD, TAG_NEUTRAL]);
}

#[test]
fn overworld_hoglin_switch_veto_and_local_cap() {
    assert!(!overworld_hoglin_allowed("minecraft:overworld", false, 0));
    assert!(overworld_hoglin_allowed("minecraft:overworld", true, 0));
    assert!(overworld_hoglin_allowed("minecraft:overworld", true, OVERWORLD_HOGLIN_CAP - 1));
    assert!(!overworld_hoglin_allowed("minecraft:overworld", true, OVERWORLD_HOGLIN_CAP));
    assert!(overworld_hoglin_allowed(NETHER, false, 99));

    let origin = [0.0, 64.0, 0.0];
    let others = [
        [10.0, 64.0, 0.0],
        [OVERWORLD_HOGLIN_CAP_RADIUS, 64.0, 0.0],
        [OVERWORLD_HOGLIN_CAP_RADIUS + 1.0, 64.0, 0.0],
    ];
    assert_eq!(count_nearby_hoglins(origin, others), 2);
}

#[test]
fn overworld_hoglin_young_and_despawn_rules() {
    assert!(!child_inherits_overworld_hoglin(false, false));
    assert!(child_inherits_overworld_hoglin(true, false));
    assert!(child_inherits_overworld_hoglin(false, true));
    assert!(child_inherits_overworld_hoglin(true, true));

    assert!(!keep_from_despawn(false, false));
    assert!(keep_from_despawn(true, false));
    assert!(keep_from_despawn(false, true));
}

#[test]
fn passing_sniffer_timer_leave_and_tame_cancels_leave() {
    let arrived = 10_000;
    assert!(!passing_sniffer_done(arrived, arrived + PASSING_SNIFFER_STAY_TICKS - 1, false));
    assert!(passing_sniffer_done(arrived, arrived + PASSING_SNIFFER_STAY_TICKS, false));
    assert!(!passing_sniffer_done(arrived, arrived + PASSING_SNIFFER_STAY_TICKS * 5, true));

    assert_eq!(passing_sniffer_action(arrived, arrived + 1000, false, false), PassingAction::Stay);
    assert_eq!(passing_sniffer_action(arrived, arrived + PASSING_SNIFFER_STAY_TICKS, false, false), PassingAction::WalkOut);
    assert_eq!(passing_sniffer_action(arrived, arrived + PASSING_SNIFFER_STAY_TICKS, false, true), PassingAction::Discard);
    assert_eq!(
        passing_sniffer_action(arrived, arrived + PASSING_SNIFFER_STAY_TICKS + PASSING_SNIFFER_LEAVE_GRACE, false, false),
        PassingAction::Discard
    );
    assert_eq!(passing_sniffer_action(arrived, arrived + PASSING_SNIFFER_STAY_TICKS, true, true), PassingAction::ClearTag);

    let away = leave_target([20.0, 64.0, 0.0], [0, 64, 0]);
    assert!(away[0] > 40.0);
    assert!((away[2] - 0.0).abs() < 1e-6);
}

#[test]
fn passing_sniffer_bonus_loot_requires_tag_and_loot_table_is_valid() {
    assert!(passing_sniffer_bonus_loot(SNIFFER, true));
    assert!(!passing_sniffer_bonus_loot(SNIFFER, false));
    assert!(!passing_sniffer_bonus_loot(HOGLIN, true));

    let loot: serde_json::Value = serde_json::from_str(PASSING_SNIFFER_LOOT_JSON).unwrap();
    assert_eq!(loot["type"], "minecraft:entity");
    assert_eq!(loot["random_sequence"], PASSING_SNIFFER_LOOT_TABLE);
    let pools = loot["pools"].as_array().unwrap();
    let names: Vec<&str> = pools
        .iter()
        .flat_map(|p| p["entries"].as_array().unwrap())
        .filter_map(|e| e["name"].as_str())
        .collect();
    assert!(names.contains(&"minecraft:emerald"));
    assert!(names.contains(&"minecraft:torchflower_seeds"));
    assert!(names.contains(&"minecraft:pitcher_pod"));
    let emerald_count = &pools[0]["entries"][0]["functions"][0]["count"];
    assert_eq!(emerald_count["min"], 12.0);
    assert_eq!(emerald_count["max"], 24.0);
}

#[test]
fn raid_ravager_is_refused_and_tamed_ravager_blocks_griefing() {
    let row = AnimalDef {
        wildness: Some(0.9),
        tame_only_when_downed: Some(true),
        guards: Some(true),
        ..AnimalDef::default()
    };
    assert_eq!(traits(RAVAGER, Some(&row), &[]), Traits { tameable: true, downable: true, corpse: true });
    assert_eq!(traits(RAVAGER, Some(&row), &[TAG_RAID.to_owned()]), Traits::NONE);

    assert!(ravager_griefing_blocked(RAVAGER, true));
    assert!(!ravager_griefing_blocked(RAVAGER, false));
    assert!(!ravager_griefing_blocked(HOGLIN, true));
}

#[test]
fn shipped_beast_rows_match_spec_section_3() {
    let animals: HashMap<String, AnimalDef> = serde_json::from_str::<DataMapFile<AnimalDef>>(ANIMAL_JSON)
        .unwrap()
        .values
        .into_iter()
        .map(|(k, v)| (k, v.into_inner()))
        .collect();

    let bear = &animals["minecraft:polar_bear"];
    assert!(bear.kin_revenge());
    assert!((bear.revenge_harm() - 0.9).abs() < 1e-6);
    assert_eq!(bear.predator(), Some(PredatorDef { max_prey_size: 1.0 }));

    let panda = &animals["minecraft:panda"];
    assert!(panda.kin_revenge());
    assert!((panda.revenge_harm() - 0.5).abs() < 1e-6);

    let hoglin = &animals[HOGLIN];
    assert!((hoglin.wildness() - 0.7).abs() < 1e-6);
    assert!(hoglin.pen());
    assert_eq!(hoglin.herd.as_deref(), Some("swineherder"));
    assert!(hoglin.kin_revenge());
    assert!((hoglin.revenge_harm() - 0.6).abs() < 1e-6);
    assert_eq!(breed_food(HOGLIN, Some(hoglin)).as_deref(), Some("minecraft:crimson_fungus"));

    let ravager = &animals[RAVAGER];
    assert!((ravager.wildness() - 0.9).abs() < 1e-6);
    assert_eq!(ravager.min_handling(), 12);
    assert!(ravager.tame_only_when_downed());
    assert!(ravager.guards());
    assert_eq!(ravager.trainability(), Trainability::Advanced);

    let sniffer = &animals[SNIFFER];
    assert!((sniffer.wildness() - 0.97).abs() < 1e-6);
    assert_eq!(sniffer.min_handling(), 16);
    assert!((sniffer.revenge_harm() - 1.0).abs() < 1e-6);
    assert!((sniffer.revenge_tame() - 0.5).abs() < 1e-6);
    assert_eq!(sniffer.trainability(), Trainability::Intermediate);
}

#[test]
fn shipped_beast_body_sizes_come_from_health_data() {
    for (json, size) in [
        (include_str!("../../../../data/foundry_settlements/foundry_health/polar_bear.json"), 2.2),
        (include_str!("../../../../data/foundry_settlements/foundry_health/ravager.json"), 2.5),
        (include_str!("../../../../data/foundry_settlements/foundry_health/sniffer.json"), 4.0),
    ] {
        let row: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(row["body_size"].as_f64(), Some(size), "{}", row["entity"]);
    }
}
