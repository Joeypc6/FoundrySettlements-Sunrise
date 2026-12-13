use crate::core::animals::data::{AnimalDef, Breed, PredatorDef, ThiefKind, WardKind};
use crate::core::animals::mobrules::{Behaviour, Group, MobRule};
use crate::core::mobs::traits::{entity_behaviour, event_spawn_allowed, pick_event_kind};
use crate::core::mobs::{BOSS_REMAINS, GUANO, TAG_HOSTILE, TAG_NEUTRAL, WaterLife};
use std::collections::{BTreeMap, HashMap};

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
const WATER_LIFE_JSON: &str = include_str!("../../../../data/foundry_settlements/data_maps/entity_type/water_life.json");
const MOB_RULES_JSON: &str = include_str!("../../../../data/foundry_settlements/data_maps/entity_type/mob_rules.json");

#[test]
fn new_fields_decode_and_merge() {
    let base_json = r#"{
        "wildness": 0.85,
        "tameable": true,
        "downable": true,
        "corpse": true,
        "pack_slots": 2,
        "kin_revenge": true,
        "predator": { "max_prey_size": 1.4 },
        "thief": "food",
        "ward": "phantom",
        "mood": "pet_cat",
        "hauls": false,
        "breeds": [
            { "key": "carries_more", "pack_slots": 2, "train_bonus": 0 }
        ]
    }"#;
    let mut def: AnimalDef = serde_json::from_str(base_json).unwrap();
    assert!(def.tameable() && def.downable() && def.corpse());
    assert_eq!(def.pack_slots(), 2);
    assert!(def.kin_revenge());
    assert_eq!(def.predator(), Some(PredatorDef { max_prey_size: 1.4 }));
    assert_eq!(def.thief(), Some(ThiefKind::Food));
    assert_eq!(def.ward(), Some(WardKind::Phantom));
    assert_eq!(def.mood(), Some("pet_cat"));
    assert!(!def.hauls());
    assert_eq!(def.breeds(), &[Breed { key: "carries_more".into(), pack_slots: 2, train_bonus: 0 }]);

    let over_json = r#"{
        "tameable": false,
        "downable": false,
        "corpse": false,
        "pack_slots": 12,
        "thief": "items",
        "ward": "raid",
        "mood": "pet_parrot",
        "hauls": true
    }"#;
    let over: AnimalDef = serde_json::from_str(over_json).unwrap();
    def.overlay(over);
    assert!(!def.tameable() && !def.downable() && !def.corpse());
    assert_eq!(def.pack_slots(), 9);
    assert_eq!(def.thief(), Some(ThiefKind::Items));
    assert_eq!(def.ward(), Some(WardKind::Raid));
    assert_eq!(def.mood(), Some("pet_parrot"));
    assert!(def.hauls());
    assert!(def.kin_revenge());
}

#[test]
fn shipped_data_maps_decode_and_obey_exclusions() {
    let animals: HashMap<String, AnimalDef> = serde_json::from_str::<DataMapFile<AnimalDef>>(ANIMAL_JSON)
        .unwrap()
        .values
        .into_iter()
        .map(|(k, v)| (k, v.into_inner()))
        .collect();
    assert_eq!(animals["minecraft:horse"].pack_slots(), 4);
    assert_eq!(animals["minecraft:donkey"].pack_slots(), 6);
    assert_eq!(animals["minecraft:mule"].pack_slots(), 6);
    assert_eq!(animals["minecraft:llama"].pack_slots(), 5);
    assert_eq!(animals["minecraft:trader_llama"].pack_slots(), 5);
    assert_eq!(animals["minecraft:camel"].pack_slots(), 7);
    assert_eq!(animals["minecraft:strider"].pack_slots(), 5);
    assert_eq!(animals["minecraft:wolf"].breeds().len(), 2);
    assert_eq!(animals["minecraft:fox"].thief(), Some(ThiefKind::Food));
    assert_eq!(animals["minecraft:cat"].ward(), Some(WardKind::Phantom));
    assert_eq!(animals["minecraft:parrot"].ward(), Some(WardKind::Raid));
    assert!(animals["minecraft:allay"].hauls());
    assert!(!animals["minecraft:allay"].corpse());
    assert!(!animals["minecraft:bee"].downable());
    assert!(!animals["minecraft:zombie_villager"].tameable());
    assert!(animals["minecraft:zombie_villager"].downable());
    assert!(!animals["minecraft:zombie_villager"].corpse());
    assert_eq!(animals["minecraft:spider"].pack_slots(), 2);
    assert!((animals["minecraft:spider"].wildness() - 0.4).abs() < 1e-6);
    assert!((animals["minecraft:cave_spider"].wildness() - 0.3).abs() < 1e-6);
    assert!((animals["minecraft:silverfish"].wildness() - 0.2).abs() < 1e-6);

    for excluded in [
        "minecraft:ender_dragon",
        "minecraft:wither",
        "minecraft:warden",
        "minecraft:elder_guardian",
        "minecraft:bat",
        "minecraft:cod",
        "minecraft:salmon",
        "minecraft:pufferfish",
        "minecraft:tropical_fish",
        "minecraft:squid",
        "minecraft:glow_squid",
        "minecraft:dolphin",
        "minecraft:guardian",
        "minecraft:iron_golem",
        "minecraft:snow_golem",
    ] {
        assert!(!animals.contains_key(excluded), "{excluded} must have no animal row");
    }

    let water: HashMap<String, WaterLife> = serde_json::from_str::<DataMapFile<WaterLife>>(WATER_LIFE_JSON)
        .unwrap()
        .values
        .into_iter()
        .map(|(k, v)| (k, v.into_inner()))
        .collect();
    assert_eq!(water.get("minecraft:cod"), Some(&WaterLife::School));
    assert_eq!(water.get("minecraft:squid"), Some(&WaterLife::Ink));
    assert_eq!(water.get("minecraft:dolphin"), Some(&WaterLife::Helper));

    let rules: HashMap<String, MobRule> = serde_json::from_str::<DataMapFile<MobRule>>(MOB_RULES_JSON)
        .unwrap()
        .values
        .into_iter()
        .map(|(k, v)| (k, v.into_inner()))
        .collect();
    assert_eq!(rules["minecraft:witch"].behaviour, Some(Behaviour::Neutral));
    assert_eq!(rules["minecraft:enderman"].behaviour, Some(Behaviour::Neutral));
    assert_eq!(rules["minecraft:creeper"].behaviour, Some(Behaviour::Neutral));
}

#[test]
fn spawn_off_and_harmless_beat_events_and_per_entity_behaviour_order() {
    let mut spawn_off = MobRule::default();
    spawn_off.spawn.insert(Group::Event, false);
    assert!(!event_spawn_allowed(Some(&spawn_off), None));
    assert!(event_spawn_allowed(None, None));

    let harmless = MobRule { behaviour: Some(Behaviour::Harmless), spawn: BTreeMap::new() };
    let neutral = MobRule { behaviour: Some(Behaviour::Neutral), spawn: BTreeMap::new() };

    let candidates = ["minecraft:wolf", "minecraft:polar_bear", "minecraft:hoglin"];
    let picked = pick_event_kind(
        &candidates,
        |k| match k {
            "minecraft:wolf" => (Some(spawn_off.clone()), None),
            "minecraft:polar_bear" => (Some(harmless.clone()), None),
            _ => (None, None),
        },
        true,
        7,
    );
    assert_eq!(picked, Some("minecraft:hoglin"));

    let none_picked = pick_event_kind(&["minecraft:wolf"], |_| (Some(spawn_off.clone()), None), false, 0);
    assert_eq!(none_picked, None);

    let hostile_tag = vec![TAG_HOSTILE.to_owned()];
    let neutral_tag = vec![TAG_NEUTRAL.to_owned()];
    assert_eq!(entity_behaviour(Some(&harmless), None, &hostile_tag), Behaviour::Harmless);
    assert_eq!(entity_behaviour(Some(&neutral), None, &hostile_tag), Behaviour::Vanilla);
    assert_eq!(entity_behaviour(None, None, &neutral_tag), Behaviour::Neutral);
    assert_eq!(entity_behaviour(Some(&neutral), None, &[]), Behaviour::Neutral);
    assert_eq!(entity_behaviour(None, None, &[]), Behaviour::Vanilla);
}

#[test]
fn seam_integrations_guano_beauty_research_and_saves() {
    assert!(crate::core::work::is_fertiliser(GUANO));
    assert!(!crate::core::work::is_fertiliser("minecraft:bone_meal"));
    assert_eq!(crate::core::beauty::base_beauty(BOSS_REMAINS), 20.0);
    assert!(crate::core::research_tree::tree().node("foundry/golemcraft").is_some());

    let camp = crate::core::camp::Camp::new(1, "Test", [0, 64, 0]);
    let encoded = crate::core::camp::encode_all(&[camp]);
    let decoded = crate::core::camp::decode_all(&encoded).unwrap();
    assert!(decoded[0].golem_orders.is_empty());
    assert!(decoded[0].dangers.is_empty());
    assert!(decoded[0].mob_events.is_empty());
}
