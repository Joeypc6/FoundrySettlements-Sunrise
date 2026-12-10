//! Lint: every block json's `sounds` must be a real vanilla block id (a bad one, `minecraft:wood`, crashed the game
//! at load and `sunrise-mod check` did not catch it).

const VANILLA: [&str; 15] = [
    "minecraft:oak_planks", "minecraft:stone", "minecraft:deepslate", "minecraft:iron_block", "minecraft:white_wool", "minecraft:glass", "minecraft:dirt", "minecraft:gravel",
    "minecraft:sand", "minecraft:copper_block", "minecraft:gold_block", "minecraft:bricks", "minecraft:hay_block",
    "minecraft:slime_block", "minecraft:honey_block",
];

#[test]
fn block_sounds_are_real_vanilla_blocks() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/sunrise/block");
    let mut n = 0;
    for e in std::fs::read_dir(&dir).expect("block dir") {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        if let Some(s) = v.pointer("/properties/sounds").and_then(|s| s.as_str()) {
            assert!(VANILLA.contains(&s), "{}: sounds {s:?} is not a known vanilla block id (add it to VANILLA if real)", p.display());
            n += 1;
        }
    }
    assert!(n > 10, "only {n} blocks had sounds");
}

/// Every block id the camp itself places (the decals of [`FILTH_BLOCKS`]) must exist for real: a block json, a blockstate
/// and a model, or the game refuses the placement (the Mock world used to accept any id).
#[test]
fn every_decal_the_camp_can_place_is_a_real_block() {
    // The filth block's models and textures are per kind and level (filth_tests).
    for id in [crate::core::filth::OLD_BLOOD, crate::core::filth::OLD_VOMIT] {
        let path = id.strip_prefix("foundry_settlements:").unwrap_or_else(|| panic!("{id}: not a mod block"));
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for rel in [
            format!("data/foundry_settlements/sunrise/block/{path}.json"),
            format!("assets/foundry_settlements/blockstates/{path}.json"),
            format!("assets/foundry_settlements/models/block/{path}.json"),
            format!("assets/foundry_settlements/textures/block/{path}.png"),
        ] {
            assert!(root.join(&rel).is_file(), "{id}: missing {rel}");
        }
        let lang: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("assets/foundry_settlements/lang/en_us.json")).unwrap()).unwrap();
        assert!(lang.get(format!("block.foundry_settlements.{path}")).is_some(), "{id}: no lang name");
    }
}

/// The set of block ids the data folder declares (a mod block needs its block json and its blockstate), for the Mock world.
pub fn declared_mod_block(id: &str) -> bool {
    let Some(path) = id.strip_prefix("foundry_settlements:") else { return false };
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.join(format!("data/foundry_settlements/sunrise/block/{path}.json")).is_file() && root.join(format!("assets/foundry_settlements/blockstates/{path}.json")).is_file()
}

/// Whether a real game would accept `id` as a block: any vanilla id, or a mod block the data declares.
pub fn is_known_block(id: &str) -> bool {
    id.starts_with("minecraft:") || declared_mod_block(id)
}

/// TS4: every natural part item places its own block (`placed_part_<kind>`): block json (a 10/16 high snow-template block
/// with facing, stage and frozen, immovable, an item that places it), blockstate with every variant (the gore select's two
/// models, both shipped), the case's two textures per stage and frost, an empty loot table and both names.
#[test]
fn every_part_item_has_its_placed_block_in_every_stage() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))).unwrap() };
    let en = read("assets/foundry_settlements/lang/en_us.json");
    let de = read("assets/foundry_settlements/lang/de_de.json");
    let items = crate::core::body::natural_part_items();
    assert_eq!(items.len(), 15);
    for item in items {
        let kind = item.strip_prefix("foundry_settlements:part_").unwrap();
        let block = read(&format!("data/foundry_settlements/sunrise/block/placed_part_{kind}.json"));
        assert_eq!(block["block_item"], *item, "{kind}: the block's item");
        assert_eq!(block["item"], false, "{kind}: no extra item");
        assert_eq!(block["properties"]["push_reaction"], "IMMOVEABLE", "{kind}");
        let shape = &block["shapes"]["default"][0];
        assert_eq!(shape[4].as_f64(), Some(0.625), "{kind}: 10/16 high");
        let item_json = read(&format!("data/foundry_settlements/sunrise/item/part_{kind}.json"));
        assert_eq!(item_json["block"], format!("foundry_settlements:placed_part_{kind}"), "{kind}: the item places its block");
        let states = read(&format!("assets/foundry_settlements/blockstates/placed_part_{kind}.json"));
        let variants = states["variants"].as_object().unwrap();
        assert_eq!(variants.len(), 24, "{kind}: 4 facings x 3 stages x 2 frost");
        for facing in ["north", "east", "south", "west"] {
            for stage in ["fresh", "stale", "rotten"] {
                for frozen in ["false", "true"] {
                    let v = variants.get(&format!("facing={facing},frozen={frozen},stage={stage}")).unwrap_or_else(|| panic!("{kind}: {facing} {stage} {frozen}"));
                    let select = &v["sunrise:select"];
                    for arm in [&select["cases"][0]["apply"], &select["fallback"]] {
                        let model = arm["model"].as_str().unwrap().strip_prefix("foundry_settlements:").unwrap();
                        assert!(root.join(format!("assets/foundry_settlements/models/{model}.json")).is_file(), "{kind}: model {model}");
                    }
                }
            }
        }
        for stage in ["fresh", "stale", "rotten"] {
            for frost in ["", "_f"] {
                for face in ["top", "side"] {
                    let rel = format!("assets/foundry_settlements/textures/block/placed_part_{kind}_{stage}{frost}_{face}.png");
                    assert!(root.join(&rel).is_file(), "missing {rel}");
                }
            }
        }
        assert!(root.join(format!("data/foundry_settlements/loot_table/blocks/placed_part_{kind}.json")).is_file());
        let key = format!("block.foundry_settlements.placed_part_{kind}");
        assert!(en.get(&key).is_some() && de.get(&key).is_some(), "{key}");
    }
}

/// Sunrise refuses to start when a shape names a state the block's template doesn't have.
#[test]
fn block_shapes_name_exactly_the_facings_of_their_template() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/sunrise/block");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("block dir") {
        let path = entry.expect("entry").path();
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        let facings: &[&str] = match json["template"].as_str() {
            Some("minecraft:white_glazed_terracotta") => &["east", "north", "south", "west"],
            Some("minecraft:barrel") => &["down", "east", "north", "south", "up", "west"],
            _ => continue,
        };
        for key in ["shapes", "collision_shapes"] {
            let shape = &json[key];
            if shape["properties"] != serde_json::json!(["facing"]) {
                continue;
            }
            let mut named: Vec<&str> = shape["values"].as_object().expect("values").keys().map(String::as_str).collect();
            named.sort_unstable();
            assert_eq!(named, facings, "{}: {key}", path.display());
            checked += 1;
        }
    }
    assert!(checked > 0);
}

/// `engine/freezer.rs` gives these blocks the barrel's block entity, so they keep the barrel's states too.
#[test]
fn storage_machines_keep_the_barrel_template() {
    for name in ["ice_box", "electric_freezer", "electric_furnace"] {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("data/foundry_settlements/sunrise/block/{name}.json"));
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
        assert_eq!(json["template"], "minecraft:barrel", "{name}");
    }
}
