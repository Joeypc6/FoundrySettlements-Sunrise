//! Every sprite, model and lang name the art issues ask for, so a missing file fails.
use serde_json::Value;
use std::path::PathBuf;

fn file(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn json(path: &str) -> Value {
    let text = std::fs::read_to_string(file(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The PNG's size, bit depth and color type.
fn png(path: &str) -> ((u32, u32), u8, u8) {
    let b = std::fs::read(file(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n", "{path}: not a PNG");
    let size = (
        u32::from_be_bytes(b[16..20].try_into().unwrap()),
        u32::from_be_bytes(b[20..24].try_into().unwrap()),
    );
    (size, b[24], b[25])
}

fn named(key: &str) {
    for lang in ["en_us", "de_de", "ar_sa", "tr_tr"] {
        let table = json(&format!("assets/foundry_settlements/lang/{lang}.json"));
        assert!(table.get(key).is_some(), "{lang}: missing {key}");
    }
}

/// The model `id`, its parents and every texture any of them names must be there.
fn model(id: &str) {
    let Some(path) = id.strip_prefix("foundry_settlements:") else {
        return;
    };
    let model_json = json(&format!("assets/foundry_settlements/models/{path}.json"));
    if let Some(parent) = model_json.get("parent").and_then(Value::as_str) {
        model(parent);
    }
    for texture in model_json
        .get("textures")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if let Some(path) = texture
            .1
            .as_str()
            .and_then(|t| t.strip_prefix("foundry_settlements:"))
        {
            png(&format!("assets/foundry_settlements/textures/{path}.png"));
        }
    }
}

/// Every model a blockstate or item definition names.
fn models_in(value: &Value) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                match inner.as_str() {
                    Some(id) if key == "model" => model(id),
                    _ => models_in(inner),
                }
            }
        }
        Value::Array(list) => list.iter().for_each(models_in),
        _ => {}
    }
}

fn block(name: &str) {
    models_in(&json(&format!(
        "assets/foundry_settlements/blockstates/{name}.json"
    )));
    named(&format!("block.foundry_settlements.{name}"));
}

fn item(name: &str) {
    models_in(&json(&format!(
        "assets/foundry_settlements/items/{name}.json"
    )));
    assert_eq!(
        png(&format!(
            "assets/foundry_settlements/textures/item/{name}.png"
        )),
        ((16, 16), 8, 6),
        "{name}: a 16x16 RGBA sprite"
    );
    named(&format!("item.foundry_settlements.{name}"));
}

/// #600: the 2x2 and 3x3 animal beds have a model for every cell and way they face, an item, a recipe
/// and loot that drops one item, from the origin cell alone.
#[test]
fn big_animal_beds_are_complete() {
    for (name, cells) in [("medium_animal_bed", 4), ("large_animal_bed", 9)] {
        block(name);
        let states = json(&format!(
            "assets/foundry_settlements/blockstates/{name}.json"
        ));
        let variants = states["variants"].as_object().unwrap();
        assert_eq!(variants.len(), cells * 4, "{name}");
        for front in ["north", "east", "south", "west"] {
            for index in 0..cells {
                assert!(
                    variants.contains_key(&format!("facing={front},index={index}")),
                    "{name} {front} {index}"
                );
            }
        }
        models_in(&json(&format!(
            "assets/foundry_settlements/items/{name}.json"
        )));
        let data = json(&format!(
            "data/foundry_settlements/sunrise/block/{name}.json"
        ));
        assert_eq!(
            data["properties"]["push_reaction"], "POPPED",
            "{name}: a piston must break it, not move one cell"
        );
        assert_eq!(
            data["state_properties"]["index"]["values"]
                .as_array()
                .unwrap()
                .len(),
            cells
        );
        let loot = json(&format!(
            "data/foundry_settlements/loot_table/blocks/{name}.json"
        ));
        assert_eq!(
            loot["pools"][0]["entries"][0]["condition"]["state"]["index"], "0",
            "{name}"
        );
        let recipe = json(&format!("data/foundry_settlements/recipe/{name}.json"));
        assert_eq!(
            recipe["result"]["id"],
            format!("foundry_settlements:{name}")
        );
    }
}

/// #503: the stone and metal frames of the single, double and royal beds, with their items and recipes.
#[test]
fn material_beds_are_complete() {
    for material in ["stone", "metal"] {
        for (kind, sides) in [
            ("single_bed", &[""][..]),
            ("double_bed", &["_left", "_right"]),
            ("royal_bed", &["_left", "_right"]),
        ] {
            let name = format!("{material}_{kind}");
            for side in sides {
                block(&format!("{name}{side}"));
                json(&format!(
                    "data/foundry_settlements/sunrise/block/{name}{side}.json"
                ));
                json(&format!(
                    "data/foundry_settlements/loot_table/blocks/{name}{side}.json"
                ));
            }
            models_in(&json(&format!(
                "assets/foundry_settlements/items/{name}.json"
            )));
            if sides.len() > 1 {
                named(&format!("item.foundry_settlements.{name}"));
            }
            let recipe = json(&format!("data/foundry_settlements/recipe/{name}.json"));
            assert_eq!(
                recipe["result"]["id"],
                format!("foundry_settlements:{name}")
            );
        }
    }
}

/// #388: each boss's remains has its own shaped model, and guano has its sprite.
#[test]
fn boss_remains_and_guano_are_complete() {
    block("boss_remains");
    item("guano");
    let states = json("assets/foundry_settlements/blockstates/boss_remains.json");
    let data = json("data/foundry_settlements/sunrise/block/boss_remains.json");
    for boss in ["dragon", "wither", "warden"] {
        let id = format!("foundry_settlements:block/boss_remains_{boss}");
        assert_eq!(states["variants"][format!("boss={boss}")]["model"], id);
        let shape = json(&format!(
            "assets/foundry_settlements/models/block/boss_remains_{boss}.json"
        ));
        assert!(
            shape["elements"].as_array().is_some_and(|e| e.len() > 3),
            "{boss}: a shaped model"
        );
        for key in ["shapes", "collision_shapes"] {
            assert_eq!(data[key]["properties"][0], "boss");
            assert!(
                data[key]["values"][boss]
                    .as_array()
                    .is_some_and(|boxes| !boxes.is_empty()),
                "{boss}: {key} of its own"
            );
        }
    }
}

/// #388: the page icons are there: the paw of the Animals tab and the two golems of the golem page.
#[test]
fn mob_page_icons_are_complete() {
    let paw = png("assets/foundry_settlements/textures/gui/window/animals.png");
    assert_eq!(paw, ((20, 20), 8, 6));
    for name in ["page_iron_golem", "page_snow_golem"] {
        models_in(&json(&format!(
            "assets/foundry_settlements/items/{name}.json"
        )));
        let icon = png(&format!(
            "assets/foundry_settlements/textures/item/{name}.png"
        ));
        assert_eq!(icon, ((16, 16), 8, 6), "{name}");
    }
}

/// #360: the animal blocks and volatile oil have their models, shaded textures and names.
#[test]
fn oil_and_animal_blocks_are_complete() {
    for name in [
        "animal_bed",
        "feed_trough",
        "feeding_spot",
        "animal_sleeping_spot",
        "wedding_spot",
    ] {
        block(name);
    }
    item("volatile_oil");
}

/// #496: every weapon in every material has its own hand-held sprite and name.
#[test]
fn material_weapon_sprites_are_complete() {
    for material in ["steel", "plasteel", "uranium", "jade", "gold"] {
        for weapon in [
            "knife",
            "gladius",
            "longsword",
            "ikwa",
            "spear",
            "axe",
            "breach_axe",
            "club",
            "mace",
            "warhammer",
        ] {
            let name = format!("{material}_{weapon}");
            item(&name);
            let shape = json(&format!(
                "assets/foundry_settlements/models/item/{name}.json"
            ));
            assert_eq!(shape["parent"], "minecraft:item/handheld", "{name}");
        }
    }
}
