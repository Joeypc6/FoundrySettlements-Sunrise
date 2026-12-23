//! RAIDS R1: raider stats, gear tiers, culture mapping and the data each of the 15 types needs.

use super::*;
use std::path::PathBuf;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn stat_formula() {
    let s = stats("foundry_settlements:barbarian", 100, 1.0, false).unwrap();
    assert!(close(s.health, 12.5) && close(s.armour, 1.0) && close(s.damage, 2.0));
    assert!(close(s.speed, 0.25) && close(s.follow_range, 70.0));
    // Damage grows by the modifier for every 400 raid levels, three steps at most.
    assert!(close(stats("foundry_settlements:barbarian", 799, 2.0, false).unwrap().damage, 4.0));
    assert!(close(stats("foundry_settlements:barbarian", 800, 2.0, false).unwrap().damage, 6.0));
    assert!(close(stats("foundry_settlements:barbarian", 99_999, 2.0, false).unwrap().damage, 8.0));
    assert!(close(stats("foundry_settlements:barbarian", 99_999, 9.0, false).unwrap().damage, 20.0), "clamped");
    // Health: never under 10 before the modifier.
    assert!(close(stats("foundry_settlements:barbarian", 0, 0.5, false).unwrap().health, 5.0));
    // Fast from a modifier of 2.4.
    assert!(close(stats("foundry_settlements:pirate", 100, 2.4, false).unwrap().speed, 0.3));
    assert!(close(stats("foundry_settlements:pirate", 100, 2.39, false).unwrap().speed, 0.25));
    assert!(stats("minecraft:ravager", 100, 1.0, false).is_none(), "an extra keeps its own");
}

#[test]
fn per_unit_stats() {
    // Level 800, modifier 2: base health 60, armour 2, damage 6.
    let of = |id: &str| stats(&format!("foundry_settlements:{id}"), 800, 2.0, false).unwrap();
    let is = |id: &str, health: f64, armour: f64, damage: f64| {
        let s = of(id);
        assert!(close(s.health, health) && close(s.armour, armour) && close(s.damage, damage), "{id}: {s:?}");
    };
    is("barbarian", 60.0, 2.0, 6.0);
    is("chiefbarbarian", 90.0, 4.0, 7.0);
    is("chiefpirate", 78.0, 0.0, 8.0);
    is("pharao", 270.0, 4.0, 7.0);
    is("norsemenchief", 60.0, 19.0, 7.0);
    is("amazonchief", 90.0, 8.0, 7.0);
    is("norsemenarcher", 48.0, 2.0, 6.0);
    is("shieldmaiden", 48.0, 15.0, 6.0);
    let elite = stats("foundry_settlements:chiefbarbarian", 800, 2.0, true).unwrap();
    assert!(close(elite.health, 180.0));
}

fn items(l: &Loadout) -> [Option<&'static str>; 4] {
    l.armour.map(|p| p.map(|p| p.item.rsplit(':').next().unwrap()))
}

fn hand(l: &Loadout) -> &'static str {
    l.hand.map_or("", |h| h.item.rsplit(':').next().unwrap())
}

#[test]
fn tier_zero_is_minecolonies_gear() {
    let of = |id: &str| loadout(&format!("foundry_settlements:{id}"), 0, false);
    for (id, item) in [
        ("barbarian", "stone_axe"),
        ("shieldmaiden", "stone_axe"),
        ("norsemenchief", "stone_axe"),
        ("chiefbarbarian", "chief_sword"),
        ("pirate", "scimitar"),
        ("chiefpirate", "scimitar"),
        ("archerbarbarian", "bow"),
        ("amazonchief", "bow"),
        ("amazonspearman", "iron_spear"),
        ("mummy", ""),
    ] {
        assert_eq!(hand(&of(id)), item, "{id}");
        assert!(of(id).hand.is_none_or(|h| h.enchant.is_none()));
    }
    let scepter = of("pharao").hand.unwrap();
    assert_eq!((scepter.item, scepter.model), ("minecraft:bow", Some("foundry_settlements:pharaoh_scepter")));
    assert_eq!(items(&of("barbarian")), [None; 4]);
    assert_eq!(items(&of("chiefbarbarian")), [Some("chainmail_helmet"), Some("chainmail_chestplate"), Some("chainmail_leggings"), Some("chainmail_boots")]);
    assert_eq!(items(&of("chiefpirate"))[0], Some("pirate_hat"));
    assert_eq!(items(&loadout("foundry_settlements:chiefpirate", 0, true))[0], Some("pirate_cap"));
}

#[test]
fn gear_tiers() {
    let of = |id: &str, tier: u8| loadout(&format!("foundry_settlements:{id}"), tier, false);
    // Tier 1: chainmail head and chest on a bare unit; the axe stays stone.
    assert_eq!(items(&of("barbarian", 1)), [Some("chainmail_helmet"), Some("chainmail_chestplate"), None, None]);
    assert_eq!(of("barbarian", 1).armour[0].unwrap().quality, Some(Quality::Normal));
    assert_eq!(hand(&of("barbarian", 1)), "stone_axe");
    // Tier 2: iron replaces the chief's chainmail only where the tier gives a piece.
    assert_eq!(items(&of("chiefbarbarian", 2)), [Some("iron_helmet"), Some("iron_chestplate"), Some("chainmail_leggings"), Some("chainmail_boots")]);
    assert_eq!(of("chiefbarbarian", 2).armour[2].unwrap().quality, None, "the raid's own piece");
    assert_eq!(hand(&of("barbarian", 2)), "iron_axe");
    assert_eq!(hand(&of("chiefbarbarian", 2)), "chief_sword");
    // Tier 1 does not downgrade the chief.
    assert_eq!(items(&of("chiefbarbarian", 1))[0], Some("chainmail_helmet"));
    // Tier 3: full iron, enchanted weapons.
    assert_eq!(items(&of("mummy", 3)), [Some("iron_helmet"), Some("iron_chestplate"), Some("iron_leggings"), Some("iron_boots")]);
    assert_eq!(of("barbarian", 3).hand.unwrap().enchant, Some(("minecraft:sharpness", 1)));
    assert_eq!(of("archermummy", 3).hand.unwrap().enchant, Some(("minecraft:power", 1)));
    assert!(of("barbarian", 2).hand.unwrap().enchant.is_none());
    // Tier 4: diamond. Tier 5: netherite and legendary on chiefs only.
    assert_eq!(items(&of("amazon", 4))[3], Some("diamond_boots"));
    assert_eq!(hand(&of("shieldmaiden", 4)), "diamond_axe");
    assert_eq!(items(&of("amazon", 5))[0], Some("diamond_helmet"));
    assert_eq!(items(&of("amazonchief", 5))[0], Some("netherite_helmet"));
    assert_eq!(of("amazonchief", 5).armour[0].unwrap().quality, Some(Quality::Legendary));
    assert_eq!(of("amazon", 5).armour[0].unwrap().quality, Some(Quality::Masterwork));
    assert_eq!(hand(&of("norsemenchief", 5)), "netherite_axe");
    assert_eq!(hand(&of("shieldmaiden", 5)), "diamond_axe");
    // The captain's set stays.
    assert_eq!(items(&of("chiefpirate", 5))[0], Some("pirate_hat"));
}

#[test]
fn extras_join_on_top_of_the_horde() {
    let hordes = [Horde::of(24)];
    let plain = units(Culture::Barbarian, &hordes, 0, 24);
    assert_eq!(plain[0].len() as u32, hordes[0].total());
    assert!(plain[0].iter().all(|u| !u.elite && u.rider.is_none()));
    let count = |list: &[Unit], kind: &str| list.iter().filter(|u| u.kind == kind).count();
    let veteran = &units(Culture::Barbarian, &hordes, 3, 24)[0];
    assert_eq!((count(veteran, WITCH), count(veteran, EVOKER), count(veteran, RAVAGER)), (1, 1, 2));
    assert_eq!(veteran.len() as u32, hordes[0].total() + 4);
    assert!(veteran.iter().all(|u| !u.elite && u.rider.is_none()));
    let elite = &units(Culture::Egyptian, &hordes, 4, 24)[0];
    assert!(elite.iter().filter(|u| u.kind == RAVAGER).all(|u| u.rider == Some("foundry_settlements:archermummy")));
    assert_eq!(elite.iter().filter(|u| u.elite).count(), 1);
    assert!(elite.iter().filter(|u| u.elite).all(|u| u.kind == "foundry_settlements:pharao"));
    // Two spawn points: the extras once, the elite chiefs spread over the hordes' own.
    let split = units(Culture::Amazon, &[Horde::of(20), Horde::of(20)], 5, 40);
    assert_eq!(split.iter().flatten().filter(|u| u.elite).count(), 4);
    assert_eq!(count(&split[0], WITCH), 1);
    assert_eq!(count(&split[1], WITCH) + count(&split[1], RAVAGER), 0);
}

#[test]
fn culture_mapping() {
    for culture in Culture::ALL {
        for role in [Role::Melee, Role::Archer, Role::Chief] {
            assert_eq!(crate::core::raids::member(kind_of(culture, role)), Some((culture, role)));
        }
    }
    assert_eq!(kind_of(Culture::Egyptian, Role::Chief), "foundry_settlements:pharao");
    assert_eq!(kind_of(Culture::Norsemen, Role::Melee), "foundry_settlements:shieldmaiden");
}

#[test]
fn height_stays_in_range() {
    let all: Vec<f32> = (0..2000).map(height).collect();
    assert!(all.iter().all(|h| (0.85..=1.15).contains(h)));
    let mean = all.iter().sum::<f32>() / all.len() as f32;
    assert!((mean - 1.0).abs() < 0.01, "{mean}");
    assert_eq!(height(7), height(7));
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn json(path: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A mod item (every foundry id a loadout or a loot table names has an item and a client definition).
fn has_item(id: &str) {
    if let Some(name) = id.strip_prefix("foundry_settlements:") {
        json(&format!("data/foundry_settlements/sunrise/item/{name}.json"));
        json(&format!("assets/foundry_settlements/items/{name}.json"));
        json(&format!("assets/foundry_settlements/models/item/{name}.json"));
    }
}

#[test]
fn only_non_tribal_raiders_may_carry_silver() {
    for (id, culture, _) in RAIDERS {
        let name = short(id);
        let loot = json(&format!("data/foundry_settlements/loot_table/entities/{name}.json"));
        let carries = loot["pools"].as_array().unwrap().iter().flat_map(|p| p["entries"].as_array().unwrap()).any(|e| e["name"] == crate::core::silver::SILVER);
        assert_eq!(carries, culture != crate::core::raids::Culture::Amazon, "{name}");
    }
}

#[test]
fn fifteen_ids_have_type_loot_texture_lang() {
    let languages = ["en_us", "de_de"].map(|l| json(&format!("assets/foundry_settlements/lang/{l}.json")));
    let models = json("src/engine/raider_models.json");
    for (id, _, role) in RAIDERS {
        let name = short(id);
        let kind = json(&format!("data/foundry_settlements/sunrise/entity_type/{name}.json"));
        assert_eq!(kind["allowed_in_peaceful"], false, "{name}");
        let ranged = role == Role::Archer || matches!(name, "pharao" | "amazonchief");
        assert_eq!(kind["template"], if ranged { "minecraft:skeleton" } else { "minecraft:zombie" }, "{name}");
        // Ranged types shoot: the skeleton's goal wants a vanilla bow.
        assert_eq!(loadout(id, 0, false).hand.map(|h| h.item) == Some("minecraft:bow"), ranged, "{name}");
        let loot = json(&format!("data/foundry_settlements/loot_table/entities/{name}.json"));
        for entry in loot["pools"].as_array().unwrap().iter().flat_map(|p| p["entries"].as_array().unwrap()) {
            if let Some(item) = entry["name"].as_str() {
                assert!(!item.starts_with("minecolonies:"), "{name}: {item}");
                has_item(item);
            }
        }
        let (model, textures) = look(id).unwrap();
        assert!([HUMANOID_OUTER, HUMANOID_INNER].contains(&model) || models["models"].get(model).is_some(), "{name}: model {model}");
        for texture in textures {
            assert!(root().join(format!("assets/foundry_settlements/textures/entity/raiders/{texture}.png")).is_file(), "{texture}");
        }
        let key = format!("entity.foundry_settlements.{name}");
        for l in &languages {
            assert!(l[&key].as_str().is_some_and(|s| !s.is_empty()), "{key}");
        }
        for tier in 0..=5 {
            for second in [false, true] {
                let gear = loadout(id, tier, second);
                if let Some(h) = gear.hand {
                    has_item(h.item);
                    h.model.map(has_item);
                }
                for p in gear.armour.into_iter().flatten() {
                    has_item(p.item);
                }
            }
        }
    }
}

#[test]
fn raid_sounds_have_their_files() {
    let sounds = json("assets/foundry_settlements/sounds.json");
    for (key, event) in sounds.as_object().unwrap() {
        for s in event["sounds"].as_array().unwrap() {
            let name = s["name"].as_str().unwrap().strip_prefix("foundry_settlements:").unwrap();
            assert!(root().join(format!("assets/foundry_settlements/sounds/{name}.ogg")).is_file(), "{key}: {name}");
        }
    }
    for key in ["raid.raid_alert", "raid.raid_alert_early", "raid.raid_won", "raid.raid_won_early", "raid.desert.desert_raid_warning"] {
        assert!(sounds.get(key).is_some(), "{key}");
    }
}
