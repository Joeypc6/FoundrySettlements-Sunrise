use super::super::{apiary, guano};

#[test]
fn hive_limit_follows_hut_level() {
    for level in 0..=8 {
        assert_eq!(apiary::max_hives(level), usize::from(level.min(6)));
    }
}

#[test]
fn guano_drop_respects_rule_and_nearby_cap() {
    assert!(guano::may_drop(0, true));
    assert!(guano::may_drop(7, true));
    assert!(!guano::may_drop(8, true));
    assert!(!guano::may_drop(9, true));
    assert!(!guano::may_drop(0, false));
}

#[test]
fn guano_clock_waits_a_full_day() {
    assert!(!guano::due(24_999, 1_000));
    assert!(guano::due(25_000, 1_000));
    assert!(!guano::due(999, 1_000));
}

#[test]
fn harvest_mode_selects_only_available_allowed_tools() {
    use apiary::HarvestMode;
    assert_eq!(HarvestMode::Comb.tool(true, true), Some("minecraft:shears"));
    assert_eq!(HarvestMode::Comb.tool(false, true), None);
    assert_eq!(HarvestMode::Honey.tool(true, true), Some("minecraft:glass_bottle"));
    assert_eq!(HarvestMode::Honey.tool(true, false), None);
    assert_eq!(HarvestMode::Both.tool(false, true), Some("minecraft:glass_bottle"));
    assert_eq!(HarvestMode::Both.tool(false, false), None);
}

#[test]
fn armadillo_data_defines_brushing() {
    use crate::core::animals::data::{self, ProductType};
    let map: serde_json::Value = serde_json::from_str(include_str!("../../../../data/foundry_settlements/data_maps/entity_type/animal.json")).unwrap();
    let def = data::decode(&map["values"]["minecraft:armadillo"]).unwrap();
    assert!(def.pen());
    assert_eq!(def.herd.as_deref(), Some("shepherd"));
    let product = &def.products()[0];
    assert_eq!(product.kind, ProductType::Interact);
    assert_eq!(product.tool.as_deref(), Some("minecraft:brush"));
    assert_eq!(product.result, "minecraft:armadillo_scute");
    assert_eq!(product.count, 1);
    assert_eq!(product.interval, 12_000);
}
