//! CFG-rules.

use super::rules::Rules;

#[test]
fn a_save_with_the_removed_biome_title_rule_still_loads() {
    let mut old = serde_json::to_value(Rules::default()).unwrap();
    old["biome_titles"] = true.into();
    old["ghost_contribute"] = true.into();
    let loaded = Rules::decode(&old.to_string());
    assert!(loaded.ghost_contribute, "the rest of the old save is kept, not reset to defaults");
    assert!(Rules::default().set("titles.biome", "on").is_err());
}

#[test]
fn defaults_match_the_table() {
    let r = Rules::default();
    assert_eq!(
        (r.min_colony_distance, r.initial_colony_size, r.max_colony_size, r.max_sites_per_owner, r.abandon_after_hours),
        (8, 4, 20, 3, 0)
    );
    assert_eq!((r.abandon_clear_officers, r.research_speed, r.debug_away_speed, r.op_bypass_level, r.creative_research_completion), (false, 100, 1, 2, false));
    assert_eq!(r.list().len(), 270);
    assert_eq!((r.season_days, r.seasonal_temperature, r.winter_crop_freeze), (5, true, true));
    assert!(r.offline_pause && r.dormant_ark);
    assert_eq!((r.cap_turrets, r.cap_sieges, r.cap_threats, r.cap_quests, r.cap_quest_sites), (40, 1, 5, 2, 40));
    assert_eq!((r.storyteller, r.threat_min_percent, r.threat_max_percent, r.cap_raids_server), (true, 25, 250, 4));
    assert!(!r.ghost_contribute);
    assert!(!Rules::decode("{}").ghost_contribute);
    let mut enabled = r.clone();
    assert!(enabled.set("ghost_contribute", "true").is_ok());
    assert!(Rules::decode(&enabled.encode()).ghost_contribute);
    assert_eq!((r.pvp_raids_enabled, r.pvp_offline_protection, r.pvp_offline_grace_minutes), (false, true, 15));
    assert_eq!((r.pvp_target_cooldown_hours, r.pvp_attacker_cooldown_hours, r.pvp_max_party_size), (24, 6, 8));
    assert_eq!((r.pvp_allow_arson, r.pvp_allow_kidnap), (false, true));
    assert!(r.revival_serum_loot);
    assert!(!r.revival_serum_craftable);
    assert!(r.revival_side_effects);
    assert!(!r.raid_doctors_shelter);
    assert_eq!((r.raid_tactics, r.raid_breach_blocks), (true, 48));
    // VILLAGES-V1
    assert_eq!((r.villages_vanilla, r.villages_convert, r.zombie_infection), (false, true, false));
    // ANIMALS
    assert_eq!(
        (r.animals, r.animal_downed, r.animal_downed_seconds, r.animal_death_down_percent, r.animal_low_health_down_percent),
        (true, true, 120, 33, 15)
    );
    assert_eq!(
        (r.animal_corpses, r.animal_corpse_cap, r.taming, r.tame_revenge_percent, r.player_tame_skill),
        (true, 128, true, 100, 8)
    );
    assert_eq!(
        (r.animal_training, r.animal_bonding, r.tamed_undead_burn, r.animal_hunger, r.animal_hunger_percent),
        (true, true, false, true, 100)
    );
    assert_eq!(
        (r.creeper_death_explosion, r.creeper_death_fire, r.creeper_death_block_damage, r.creeper_swell_block_damage, r.volatile_oil_explodes),
        (true, true, false, true, true)
    );
    // FILTH-FL1 / NEW-BLOOD1
    assert_eq!((r.filth, r.filth_tracking_percent, r.filth_blood_percent, r.filth_weathering, r.rubble_slows_players), (true, 100, 100, true, true));
    // FIRE-F1
    assert_eq!((r.fire_spread, r.fire_spread_percent, r.arson), (true, 100, true));
    // BURN1 / BURN2
    assert_eq!((r.fire_burns, r.player_burns, r.burn_severity_percent), (true, true, 100));
    // FOOD1 / FOOD2
    assert_eq!((r.food_rebalance, r.food_rebalance_affects_player, r.crop_yield_percent, r.crop_growth_percent), (true, true, 100, 100));
    // PWR1
    assert_eq!((r.power_enabled, r.power_overvolt_explodes, r.power_cable_loss, r.power_shock_damage, r.power_brownout), (true, true, true, true, true));
    // BAT1/BAT2
    assert_eq!((r.battery_self_discharge, r.battery_capacity_percent), (true, 100));
    // PWR4
    assert_eq!((r.power_rf_converter, r.power_rf_efficiency_percent, r.power_rf_wear), (true, 75, true));
    // LIGHT1 / LIGHT2
    assert_eq!((r.lights_dynamic, r.lights_colored, r.lights_alarm, r.lights_flicker), (true, true, true, true));
    // EVENTS (#172)
    assert_eq!((r.events_enabled, r.events_difficulty.as_str(), r.events_min_gap_days), (true, "normal", 2));
    assert!(r.events_threat_big && r.events_threat_small && r.events_good && r.events_neutral && r.events_weather);
    // ORES (#232)
    assert!(r.ore_worldgen);
    assert!(r.ruin_vaults);
    // PASS1 (#508)
    assert_eq!((r.passion_xp_none_percent, r.passion_xp_interested_percent, r.passion_xp_burning_percent), (35, 100, 150));
    // PASSION3 (#870)
    assert_eq!(r.skill_decay_percent, 100);
    assert_eq!((r.caravan_speed_percent, r.caravan_ambush_chance_percent, r.max_active_caravans_per_camp), (100, 100, 4));
    // TS4: held spoilage is on by default, the cap of placed parts is 256.
    assert_eq!((r.held_spoilage, r.max_placed_parts), (true, 256));
    assert!(r.list().iter().all(|(_, v, d)| v == d));
}

#[test]
fn hand_efficiency_rule_validates_and_survives_saved_rules() {
    let mut rules = Rules::decode(r#"{"research_speed":250}"#);
    assert_eq!(rules.get("hand_min_efficiency_percent").as_deref(), Some("25"));
    for value in ["0", "100"] { rules.set("hand_min_efficiency_percent", value).unwrap(); }
    for value in ["-1", "101", "no"] { assert!(rules.set("hand_min_efficiency_percent", value).is_err()); }
    rules.set("hand_min_efficiency_percent", "40").unwrap();
    assert_eq!(Rules::decode(&rules.encode()).get("hand_min_efficiency_percent").as_deref(), Some("40"));
    let bad = Rules::decode(r#"{"research_speed":250,"hand_min_efficiency_percent":101}"#);
    assert_eq!(bad.research_speed, 250);
    assert_eq!(bad.get("hand_min_efficiency_percent").as_deref(), Some("100"));
}

#[test]
fn revival_serum_loot_rule_defaults_on_and_loads_old_saves() {
    let mut rules = Rules::default();
    assert!(rules.revival_serum_loot);
    rules.set("revival_serum_loot", "false").unwrap();
    assert!(!rules.revival_serum_loot);
    assert!(Rules::decode(r#"{"revival_serum_craftable":false}"#).revival_serum_loot);
}

#[test]
fn vehicle_riding_is_opt_in_and_old_saves_remain_off() {
    let mut rules = Rules::default();
    assert!(!rules.vehicle_riding);
    assert!(!Rules::decode(r#"{"animal_training":true}"#).vehicle_riding);
    rules.set("vehicle_riding", "true").unwrap();
    assert!(Rules::decode(&rules.encode()).vehicle_riding);
}

#[test]
fn horse_riding_is_opt_in_and_old_saves_remain_off() {
    let mut rules = Rules::default();
    assert!(!rules.horse_riding);
    assert_eq!(rules.get("horse_riding").as_deref(), Some("false"));
    assert!(!Rules::decode(r#"{"animal_training":true}"#).horse_riding);
    rules.set("horse_riding", "true").unwrap();
    assert!(Rules::decode(&rules.encode()).horse_riding);
    rules.set("horse_riding", "false").unwrap();
    assert!(!Rules::decode(&rules.encode()).horse_riding);
    assert!(rules.set("horse_riding", "invalid").is_err());
}

#[test]
fn heldspoil_switches_food_in_inventories_and_the_cap_has_a_range() {
    let mut r = Rules::default();
    assert_eq!(r.set("heldspoil", "off").unwrap().to_english(), "heldspoil = false");
    assert!(!r.held_spoilage);
    assert_eq!(r.get("heldspoil").as_deref(), Some("false"));
    r.set("heldspoil", "on").unwrap();
    assert!(r.held_spoilage);
    assert!(r.set("heldspoil", "maybe").is_err());
    r.set("max_placed_parts", "40").unwrap();
    assert_eq!(r.max_placed_parts, 40);
    assert!(r.set("max_placed_parts", "0").is_err());
    assert!(Rules::decode(r#"{"research_speed": 250}"#).held_spoilage, "an older save has it on");
}

#[test]
fn set_validates_the_range_and_names_it_in_the_error() {
    let mut r = Rules::default();
    assert_eq!(r.set("abandon_after_hours", "1").unwrap().to_english(), "abandon_after_hours = 1");
    let e = r.set("abandon_after_hours", "9999999").unwrap_err().to_english();
    assert!(e.contains("0") && e.contains("87600"), "{e}");
    assert_eq!(r.abandon_after_hours, 1);
    assert!(r.set("min_colony_distance", "0").is_err());
    assert!(r.set("min_colony_distance", "abc").is_err());
    assert!(r.set("op_bypass_level", "5").is_err());
    assert_eq!(r.set("creative_research_completion", "true").unwrap().to_english(), "creative_research_completion = true");
    assert!(r.set("creative_research_completion", "maybe").is_err());
}

#[test]
fn round_trip_json_with_missing_fields_uses_defaults() {
    let mut r = Rules::default();
    r.set("research_speed", "500").unwrap();
    assert_eq!(Rules::decode(&r.encode()), r);
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert_eq!(old.research_speed, 250);
    assert_eq!(old.min_colony_distance, 8);
    assert_eq!(Rules::decode("garbage"), Rules::default());
}

#[test]
fn initial_colony_size_changes_apply_to_new_claims_only() {
    let mut r = Rules::default();
    let mut radii = vec![r.new_claim_radius()];
    r.set("initial_colony_size", "6").unwrap();
    radii.push(r.new_claim_radius());
    assert_eq!(radii, vec![4, 6]);
}

#[test]
fn unknown_key_is_refused() {
    let mut r = Rules::default();
    assert!(r.set("nonsense", "1").unwrap_err().to_english().contains("nonsense"));
    assert_eq!(r, Rules::default());
}

#[test]
fn pvp_keys_have_defaults_ranges_and_old_save_compatibility() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("pvp_offline_grace_minutes", 15, 0, 1440),
        ("pvp_target_cooldown_hours", 24, 0, 87600),
        ("pvp_attacker_cooldown_hours", 6, 0, 87600),
        ("pvp_max_party_size", 8, 1, 64),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key}");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key}");
    }
    for (key, default) in [
        ("pvp_raids_enabled", false),
        ("pvp_offline_protection", true),
        ("pvp_allow_arson", false),
        ("pvp_allow_kidnap", true),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &(!default).to_string()).unwrap();
        assert_eq!(r.get(key), Some((!default).to_string()), "{key}");
    }
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert!(!old.pvp_raids_enabled && old.pvp_offline_protection && !old.pvp_allow_arson && old.pvp_allow_kidnap);
    assert_eq!((old.pvp_offline_grace_minutes, old.pvp_target_cooldown_hours, old.pvp_attacker_cooldown_hours, old.pvp_max_party_size), (15, 24, 6, 8));
}

#[test]
fn faction_and_evolution_keys_have_the_spec_defaults_and_ranges() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("evolution_time_weight", 6600, 0, 1000000),
        ("evolution_colony_weight", 1000, 0, 1000000),
        ("evolution_industry_weight", 8400, 0, 1000000),
        ("evolution_industry_daily_cap", 5000, 0, 1000000),
        ("evolution_destroy_weight", 29000, 0, 1000000),
        ("evolution_kill_weight", 720, 0, 1000000),
        ("faction_inhabited_percent", 70, 0, 100),
        ("faction_expansion_days", 10, 0, 1000),
        ("faction_expansion_percent", 15, 0, 100),
        ("faction_resettle_days", 20, 1, 1000),
        ("faction_npcs_per_site", 12, 0, 32),
        ("debug_faction_speed", 1, 1, 1000),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key}");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key}");
    }
    for key in ["evolution_enabled", "factions_enabled"] {
        assert_eq!(r.get(key).as_deref(), Some("true"));
        r.set(key, "false").unwrap();
        assert_eq!(r.get(key).as_deref(), Some("false"));
    }
    assert_eq!(Rules::decode(r#"{"research_speed": 250}"#).evolution_time_weight, 6600, "an older save has the defaults");
}

#[test]
fn the_village_keys_are_set_by_their_dotted_names() {
    let mut r = Rules::default();
    assert_eq!(r.set("villages.vanilla", "true").unwrap().to_english(), "villages.vanilla = true");
    r.set("villages.convert", "off").unwrap();
    assert_eq!((r.villages_vanilla, r.villages_convert), (true, false));
    assert_eq!(Rules::decode(&r.encode()), r);
    assert!(!Rules::decode("{}").villages_vanilla, "an older save has no vanilla villages");
}

#[test]
fn animal_keys_have_the_spec_defaults_and_ranges() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("animal_downed_seconds", 120, 10, 3600),
        ("animal_death_down_percent", 33, 0, 100),
        ("animal_low_health_down_percent", 15, 0, 100),
        ("animal_corpse_cap", 128, 0, 1024),
        ("tame_revenge_percent", 100, 0, 500),
        ("player_tame_skill", 8, 0, 20),
        ("self_tend_min_skill", 8, 0, 10),
        ("taint_armour_percent", 25, 0, 100),
        ("taint_tool_speed_percent", 20, 0, 100),
        ("taint_tool_wear_percent", 50, 0, 500),
        ("taint_weapon_damage_percent", 15, 0, 100),
        ("animal_hunger_percent", 100, 0, 500),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key}");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key}");
    }
    for (key, default) in [
        ("animals", true),
        ("animal_downed", true),
        ("animal_corpses", true),
        ("taming", true),
        ("animal_training", true),
        ("animal_bonding", true),
        ("tamed_undead_burn", false),
        ("animal_hunger", true),
        ("creeper_death_explosion", true),
        ("creeper_death_fire", true),
        ("creeper_death_block_damage", false),
        ("creeper_swell_block_damage", true),
        ("volatile_oil_explodes", true),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        let flipped = (!default).to_string();
        r.set(key, &flipped).unwrap();
        assert_eq!(r.get(key), Some(flipped), "{key}");
    }
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert!(old.animals && old.animal_corpses && !old.tamed_undead_burn);
    assert_eq!(old.animal_downed_seconds, 120);
}

#[test]
fn infestation_keys_have_the_spec_defaults_and_ranges() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("infestation_first_day", 10, 0, 1000),
        ("infestation_days", 20, 1, 1000),
        ("infestation_max_hives", 30, 0, 128),
        ("infestation_insect_cap", 24, 0, 96),
        ("infestation_roof_depth", 8, 1, 24),
        ("infestation_max_light", 7, 0, 15),
        ("infestation_mining_permille", 1, 0, 100),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key}");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key}");
    }
    for key in ["infestations", "infestation_spread", "infestation_sites", "infestation_auto_clear"] {
        assert_eq!(r.get(key).as_deref(), Some("true"), "{key}");
        r.set(key, "false").unwrap();
        assert_eq!(r.get(key).as_deref(), Some("false"), "{key}");
    }
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert!(old.infestations && old.infestation_spread && old.infestation_sites && old.infestation_auto_clear);
    assert_eq!((old.infestation_first_day, old.infestation_days, old.infestation_max_hives), (10, 20, 30));
    assert_eq!((old.infestation_insect_cap, old.infestation_roof_depth, old.infestation_max_light, old.infestation_mining_permille), (24, 8, 7, 1));
}

#[test]
fn kidnap_keys_have_spec_defaults_and_bounds() {
    let mut r = Rules::default();
    assert_eq!((r.captive_max_records, r.captive_max_days, r.debug_captive_speed), (8, 20, 1));
    assert_eq!((r.romance_enabled, r.children_enabled), (true, true));
    assert_eq!(r.mood_my_lover_died, -20);
    r.set("captive_max_records", "1").unwrap();
    r.set("captive_max_records", "32").unwrap();
    assert!(r.set("captive_max_records", "0").is_err());
    assert!(r.set("captive_max_records", "33").is_err());
    r.set("mood_kidnapped_lover", "-50").unwrap();
    r.set("mood_kidnapped_lover", "50").unwrap();
    assert!(r.set("mood_kidnapped_lover", "-51").is_err());
    assert!(r.set("mood_kidnapped_lover", "51").is_err());
    assert_eq!(Rules::decode(r#"{"research_speed": 250}"#).captive_max_days, 20);
}

#[test]
fn mobs_keys_have_the_spec_defaults_and_ranges() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("undead_rise_percent", 25, 0, 100),
        ("undead_rise_after_hours", 24, 0, 240),
        ("undead_rise_cap", 4, 0, 32),
        ("phantom_after_days", 3, 1, 30),
        ("enderman_theft_percent", 10, 0, 100),
        ("golem_cap", 4, 0, 32),
        ("mob_event_days", 8, 1, 60),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key}");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key}");
    }
    for (key, default) in [
        ("pack_animals", true),
        ("caravan_animals", true),
        ("predators", true),
        ("fox_theft", true),
        ("overworld_hoglins", true),
        ("bat_guano", true),
        ("fisher_water_life", true),
        ("undead_rise", true),
        ("sleepless_phantoms", true),
        ("witch_trader", true),
        ("snow_golem_melts", false),
        ("mob_events", true),
        ("event_rampage", true),
        ("event_insanity", true),
        ("event_migration", true),
        ("event_sniffer", true),
        ("event_undead", true),
        ("piglin_faction", true),
        ("illager_raids", true),
        ("old_dangers", true),
        ("boss_remains", true),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        let flipped = (!default).to_string();
        r.set(key, &flipped).unwrap();
        assert_eq!(r.get(key), Some(flipped), "{key}");
    }
    let old = Rules::decode(r#"{"research_speed": 250}"#);
    assert!(old.pack_animals && !old.undead_rise && !old.snow_golem_melts && old.boss_remains);
    assert_eq!((old.undead_rise_percent, old.golem_cap, old.mob_event_days), (25, 4, 8));
}

#[test]
fn undead_rise_old_saves_default_off_and_explicit_values_survive() {
    assert!(!Rules::decode(r#"{}"#).undead_rise);
    assert!(!Rules::decode(r#"{"undead_rise":false}"#).undead_rise);
    assert!(Rules::decode(r#"{"undead_rise":true}"#).undead_rise);
    assert!(Rules::default().undead_rise);
}

#[test]
fn ghost_contribute_saved_values_survive_reload() {
    assert!(!Rules::decode(r#"{"research_speed":250}"#).ghost_contribute, "a save from before the rule keeps it off");
    assert!(Rules::default().encode().contains(r#""ghost_contribute":false"#), "every save since writes the value");
    for value in [false, true] {
        let saved = Rules::decode(&format!(r#"{{"ghost_contribute":{value}}}"#));
        assert_eq!(saved.ghost_contribute, value);
        assert_eq!(Rules::decode(&saved.encode()).ghost_contribute, value);
    }
}

#[test]
fn caravan_rules_validate_ranges_and_old_saves_keep_defaults() {
    let mut r = Rules::default();
    for (key, default, low, high) in [
        ("caravan_speed_percent", 100, 10, 500),
        ("caravan_ambush_chance_percent", 100, 0, 500),
        ("max_active_caravans_per_camp", 4, 1, 16),
    ] {
        assert_eq!(r.get(key), Some(default.to_string()), "{key}");
        r.set(key, &low.to_string()).unwrap();
        r.set(key, &high.to_string()).unwrap();
        assert!(r.set(key, &(low - 1).to_string()).is_err(), "{key}");
        assert!(r.set(key, &(high + 1).to_string()).is_err(), "{key}");
    }
    let old = Rules::decode(r#"{"research_speed":250}"#);
    assert_eq!((old.caravan_speed_percent, old.caravan_ambush_chance_percent, old.max_active_caravans_per_camp), (100, 100, 4));
}

#[test]
fn comms_pod_rules_have_limits_and_old_saves_get_the_defaults() {
    let mut r = Rules::decode("{}");
    assert_eq!((r.pods_enabled, r.pod_max_range, r.pod_max_flights), (true, 4_000, 4));
    assert!(r.set("pods_enabled", "false").is_ok() && r.set("pod_max_range", "100").is_ok() && r.set("pod_max_flights", "16").is_ok());
    assert!(r.set("pod_max_range", "99").is_err() && r.set("pod_max_flights", "17").is_err());
    assert_eq!((r.pods_enabled, r.pod_max_range, r.pod_max_flights), (false, 100, 16));
}
