use std::path::PathBuf;
use std::sync::OnceLock;

use super::body::Body;
use super::health::*;

const VANILLA: &str = "allay armadillo axolotl bat bee blaze bogged breeze camel camel_husk cat cave_spider chicken cod copper_golem \
    cow creaking creeper dolphin donkey drowned elder_guardian ender_dragon enderman endermite evoker fox frog ghast giant glow_squid \
    goat guardian happy_ghast hoglin horse husk illusioner iron_golem llama magma_cube mooshroom mule nautilus ocelot panda parched \
    parrot phantom pig piglin piglin_brute pillager player polar_bear pufferfish rabbit ravager salmon sheep shulker silverfish \
    skeleton skeleton_horse slime sniffer snow_golem spider squid stray strider sulfur_cube tadpole trader_llama tropical_fish turtle \
    vex villager vindicator wandering_trader warden witch wither wither_skeleton wolf zoglin zombie zombie_horse zombie_nautilus \
    zombie_villager zombified_piglin";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements")
}

fn shipped_files() -> &'static [(String, String)] {
    static FILES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut out = Vec::new();
        for sub in ["", "body/"] {
            for file in std::fs::read_dir(root().join(FOLDER).join(sub)).expect("health folder") {
                let path = file.expect("entry").path();
                if path.extension().is_some_and(|e| e == "json") {
                    let name = format!("{sub}{}", path.file_stem().expect("name").to_string_lossy());
                    out.push((name, std::fs::read_to_string(&path).expect("read")));
                }
            }
        }
        out
    })
}

fn with_pack(extra: &[(&str, &str, &str)]) -> (HealthData, Vec<String>) {
    let shipped = shipped_files().iter().map(|(path, text)| ("foundry_settlements", path.as_str(), text.as_str()));
    HealthData::load(shipped.chain(extra.iter().copied()))
}

fn shipped() -> HealthData {
    let (data, problems) = with_pack(&[]);
    assert_eq!(problems, Vec::<String>::new());
    data
}

fn listed<'a>(data: &'a HealthData, entity: &str) -> Creature<'a> {
    data.creature(entity, || None).unwrap_or_else(|| panic!("{entity} has no health data"))
}

fn near(a: Option<f32>, b: f32) {
    assert!(a.is_some_and(|a| (a - b).abs() < 1e-4), "{a:?} != {b}");
}

#[test]
fn every_vanilla_creature_and_foundry_entity_has_an_entry() {
    let data = shipped();
    assert_eq!(VANILLA.split_whitespace().count(), 91);
    for name in VANILLA.split_whitespace() {
        assert!(data.entry(&format!("minecraft:{name}")).is_some(), "{name}");
    }
    let mut ours = 0;
    for file in std::fs::read_dir(root().join("sunrise/entity_type")).expect("entity types") {
        let name = file.expect("entry").path().file_stem().expect("name").to_string_lossy().into_owned();
        assert!(data.entry(&format!("foundry_settlements:{name}")).is_some(), "{name}");
        ours += 1;
    }
    assert!(ours >= 17, "{ours}");
}

#[test]
fn the_humanoid_plan_is_the_colonist_body() {
    let data = shipped();
    let plan = data.plan(HUMANOID).expect("humanoid");
    let body = Body::new();
    assert_eq!(plan.parts.len(), body.parts.len());
    for (a, b) in plan.parts.iter().zip(&body.parts) {
        assert_eq!((a.hp, a.coverage, a.inside), (b.max_hp, b.coverage, b.inside), "{}", a.name);
        assert_eq!(a.parent.is_some(), b.parent.is_some(), "{}", a.name);
    }
    let names: std::collections::BTreeSet<&str> = plan.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names.len(), plan.parts.len());
    assert!(["head", "torso", "heart", "left_lung", "right_arm", "left_finger_5", "right_toe_1", "nose"].iter().all(|n| names.contains(n)));
}

#[test]
fn the_undead_humanoid_does_not_bleed_and_needs_no_organs() {
    let data = shipped();
    let plan = data.plan(UNDEAD_HUMANOID).expect("undead");
    assert!(!plan.bleeds);
    let vital: Vec<&str> = plan.parts.iter().filter_map(|p| p.vital.as_deref()).collect();
    assert_eq!(vital, ["head", "brain", "torso"]);
    assert_eq!(plan.parts.len(), data.plan(HUMANOID).expect("humanoid").parts.len());
}

#[test]
fn every_body_plan_ships() {
    let data = shipped();
    for id in [HUMANOID, UNDEAD_HUMANOID, QUADRUPED, BIRD, INSECT, GOLEM, SLIME, FISH] {
        assert!(data.plan(id).is_some(), "{id}");
    }
}

#[test]
fn part_hp_is_base_times_scale_times_stage() {
    let data = shipped();
    let cow = listed(&data, "minecraft:cow");
    near(cow.part_hp("torso", Stage::Adult), 40.0 * 1.5);
    near(cow.part_hp("front_left_leg", Stage::Adult), 30.0 * 1.5);
    near(cow.part_hp("torso", Stage::Juvenile), 40.0 * 1.5 * 0.6);
    near(cow.part_hp("torso", Stage::Baby), 40.0 * 1.5 * 0.3);
    near(Some(cow.body_size(Stage::Adult)), 2.4);
    near(Some(cow.body_size(Stage::Baby)), 2.4 * 0.2);
    assert_eq!(cow.part_hp("left_hand", Stage::Adult), None);
    assert!(!cow.is_fallback());
}

#[test]
fn an_entry_can_set_its_own_stage_factors_and_corpse_hp() {
    let text = r#"{"entity":"minecraft:cow","body":"foundry_settlements:quadruped","health_scale":2.0,"body_size":3.0,
        "life_stages":[{"stage":"baby","health_scale":0.5,"body_size":0.25}],"corpse_hp":90}"#;
    let (data, problems) = with_pack(&[("pack", "cow", text)]);
    assert!(problems.is_empty(), "{problems:?}");
    let cow = listed(&data, "minecraft:cow");
    near(cow.part_hp("torso", Stage::Baby), 40.0 * 2.0 * 0.5);
    near(Some(cow.body_size(Stage::Baby)), 0.75);
    assert_eq!(cow.entry.corpse_hp, Some(90.0));
    assert_eq!(listed(&shipped(), "minecraft:cow").entry.corpse_hp, None);
}

#[test]
fn a_datapack_entry_and_plan_win() {
    let worm = r#"{"bleeds":true,"parts":[{"name":"segment","hp":50,"coverage":1.0,"vital":"segment"}]}"#;
    let cow = r#"{"entity":"minecraft:cow","body":"pack:worm","health_scale":3.0,"body_size":1.0}"#;
    // "aaa" sorts before the mod's namespace and still wins.
    let (data, problems) = with_pack(&[("aaa", "cow", cow), ("pack", "body/worm", worm)]);
    assert!(problems.is_empty(), "{problems:?}");
    near(listed(&data, "minecraft:cow").part_hp("segment", Stage::Adult), 150.0);
}

#[test]
fn bad_data_is_skipped_and_named() {
    let unknown = r#"{"entity":"minecraft:cow","body":"pack:none","health_scale":1.0,"body_size":1.0}"#;
    let zero = r#"{"entity":"minecraft:pig","body":"foundry_settlements:quadruped","health_scale":0.0,"body_size":1.0}"#;
    let orphan = r#"{"bleeds":true,"parts":[{"name":"a","hp":1,"coverage":1.0,"parent":"b","vital":"a"}]}"#;
    let human = r#"{"bleeds":true,"parts":[{"name":"a","hp":1,"coverage":1.0,"vital":"a"}]}"#;
    let (data, problems) = with_pack(&[
        ("pack", "cow", unknown),
        ("pack", "pig", zero),
        ("pack", "body/orphan", orphan),
        ("foundry_settlements", "body/humanoid", human),
        ("pack", "junk", "{"),
    ]);
    assert_eq!(problems.len(), 5, "{problems:?}");
    near(listed(&data, "minecraft:cow").part_hp("torso", Stage::Adult), 60.0);
    assert_eq!(data.plan(HUMANOID).expect("humanoid").parts.len(), Body::new().parts.len());
}

fn seen(max_health: f32, width: f32, height: f32) -> Observed {
    Observed {
        max_health,
        width,
        height,
        monster: false,
        animal: false,
        aquatic: false,
        ambient: false,
        misc: false,
        undead: false,
        arthropod: false,
    }
}

#[test]
fn an_unlisted_creature_scales_with_its_max_health() {
    let data = shipped();
    let beast = data.creature("mod:beast", || Some(Observed { animal: true, ..seen(50.0, 1.2, 1.4) })).expect("creature");
    assert!(beast.is_fallback());
    assert_eq!(beast.entry.body, QUADRUPED);
    near(Some(beast.health_scale(Stage::Adult)), 2.5);
    near(beast.part_hp("torso", Stage::Adult), 100.0);
    near(Some(beast.body_size(Stage::Adult)), 1.2 * 1.2 * 1.4 / (0.6 * 0.6 * 1.8));
    assert!(data.creature("mod:boat", || None).is_none());
    assert!(data.creature("mod:ghost", || Some(seen(0.0, 1.0, 1.0))).is_none());
}

#[test]
fn a_listed_creature_is_never_observed() {
    let data = shipped();
    data.creature("minecraft:cow", || panic!("observed a listed creature"));
}

#[test]
fn the_fallback_guesses_the_plan_from_shape_and_category() {
    let monster = |w, h| Observed { monster: true, ..seen(20.0, w, h) };
    let animal = |w, h| Observed { animal: true, ..seen(10.0, w, h) };
    let misc = |w, h| Observed { misc: true, ..seen(20.0, w, h) };
    for (observed, plan) in [
        (Observed { undead: true, ..monster(0.6, 1.95) }, UNDEAD_HUMANOID),
        (Observed { undead: true, ..monster(1.4, 1.4) }, QUADRUPED),
        (Observed { arthropod: true, ..monster(1.4, 0.9) }, INSECT),
        (Observed { aquatic: true, ..seen(3.0, 0.5, 0.3) }, FISH),
        (Observed { ambient: true, ..seen(6.0, 0.5, 0.9) }, BIRD),
        (animal(0.4, 0.7), BIRD),
        (animal(0.9, 1.4), QUADRUPED),
        (monster(0.52, 0.52), SLIME),
        (monster(0.6, 1.95), HUMANOID),
        (misc(0.6, 1.95), HUMANOID),
        (misc(1.4, 2.7), GOLEM),
        (monster(1.4, 0.9), QUADRUPED),
        (monster(1.4, 1.4), QUADRUPED),
    ] {
        assert_eq!(guess_plan(&observed), plan, "{observed:?}");
    }
}

#[test]
fn raider_scales_follow_their_health_stats() {
    let data = shipped();
    let health = |kind: &str| super::raiders::stats(kind, 0, 1.0, false).map(|s| s.health);
    let base = health("foundry_settlements:barbarian").expect("barbarian");
    for r in super::raids::RAIDERS.iter() {
        let scale = listed(&data, r.0).health_scale(Stage::Adult);
        near(health(r.0).map(|h| (h / base) as f32), scale);
    }
}

#[test]
fn body_sizes_agree_with_the_animal_data_map() {
    let data = shipped();
    let map: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("data_maps/entity_type/animal.json")).expect("animal map")).expect("json");
    let mut checked = 0;
    for (id, value) in map["values"].as_object().expect("values") {
        let Some(size) = value["body_size"].as_f64().filter(|_| id.starts_with("minecraft:")) else { continue };
        near(Some(listed(&data, id).body_size(Stage::Adult)), size as f32);
        checked += 1;
    }
    assert!(checked > 20, "{checked}");
}

#[test]
fn part_groups_fold_sides_and_digits() {
    let data = shipped();
    let groups = listed(&data, "minecraft:cow").part_groups(Stage::Adult);
    assert!(groups.contains(&("leg".to_owned(), 4, 45.0)), "{groups:?}");
    assert!(listed(&data, "minecraft:villager").part_groups(Stage::Adult).contains(&("finger".to_owned(), 10, 8.0)));
}
