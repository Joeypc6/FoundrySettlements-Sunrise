use super::*;

#[test]
fn default_roads_are_half_again_as_fast_and_cheaper_to_path() {
    let s = Settings::default();
    assert_eq!(s, Settings { preference: true, speed_percent: 150, players: false });
    assert_eq!(s.speed_bonus(RoadData::default()), 0.5);
    assert!((s.path_cost(RoadData::default()) - 2.0 / 3.0).abs() < 1e-6);
}

#[test]
fn the_rules_change_the_bonus_and_are_bounded() {
    let mut r = Rules::default();
    assert!(r.set("road_speed_percent", "300").is_ok());
    assert!(r.set("road_speed_percent", "301").is_err());
    assert!(r.set("road_speed_percent", "99").is_err());
    assert!(r.set("road_preference", "off").is_ok());
    assert!(r.set("road_speed_players", "on").is_ok());
    let s = Settings::of(&r);
    assert_eq!((s.preference, s.players), (false, true));
    assert_eq!(s.speed_bonus(RoadData::default()), 2.0);
    assert_eq!(s.path_cost(RoadData::default()), MIN_PATH_COST);
    assert_eq!(Rules::decode(r#"{"road_speed_percent":9000}"#).road_speed_percent, 300);
    assert_eq!(Rules::decode("{}").road_speed_percent, 150);
}

#[test]
fn a_road_with_its_own_data_overrides_the_rule() {
    let data: RoadData = serde_json::from_str(r#"{"speed_percent":200,"path_cost_percent":90}"#).unwrap();
    let s = Settings::default();
    assert_eq!(s.speed_bonus(data), 1.0);
    assert!((s.path_cost(data) - 0.9).abs() < 1e-6);
    let wild = RoadData { speed_percent: Some(10_000), path_cost_percent: Some(1) };
    assert_eq!(s.speed_bonus(wild), 2.0);
    assert_eq!(s.path_cost(wild), MIN_PATH_COST);
}

#[test]
fn the_tag_lists_the_default_roads_and_has_a_name() {
    let tag: serde_json::Value = serde_json::from_str(include_str!("../../data/foundry_settlements/tags/block/road.json")).unwrap();
    let values: Vec<&str> = tag["values"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    for id in ["minecraft:dirt_path", "minecraft:gravel", "minecraft:stone_brick_slab", "minecraft:brick_stairs"] {
        assert!(values.contains(&id), "{id}");
    }
    assert_eq!(tag["replace"], false);
    for lang in [include_str!("../../assets/foundry_settlements/lang/en_us.json"), include_str!("../../assets/foundry_settlements/lang/de_de.json")] {
        assert!(lang.contains("\"tag.block.foundry_settlements.road\""));
    }
}
