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
        let path = file.expect("entry").path();
        let name = path.file_stem().expect("name").to_string_lossy().into_owned();
        let kind: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        // A thrown item has no body.
        if kind.get("item").is_some() {
            continue;
        }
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
    assert!(["head", "torso", "heart", "left_lung", "right_arm", "left_finger_5", "right_toe_1", "nose", "neck"].iter().all(|n| names.contains(n)));
    assert_eq!(plan.part("neck").unwrap().vital.as_deref(), Some("neck"));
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
        tagged: None,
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

/// #157: a mod's type tells only its template's size, so our tags name the plan of the creatures we know.
#[test]
fn shipped_plan_tags_are_read_and_name_a_plan() {
    let dir = root().join("../foundry/tags/entity_type/body");
    let mut kinds = std::collections::HashSet::new();
    for file in std::fs::read_dir(dir).expect("plan tags") {
        let path = file.expect("file").path();
        let tag = format!("foundry:body/{}", path.file_stem().unwrap().to_string_lossy());
        let plan = PLAN_TAGS.iter().find(|t| t.0 == tag).unwrap_or_else(|| panic!("{tag} is not read")).1;
        assert!(HealthData::builtin().plan(plan).is_some() || root().join(FOLDER).join("body").join(format!("{}.json", crate::core::short(plan))).exists(), "{plan}");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for value in json["values"].as_array().unwrap() {
            assert_eq!(value["required"], false, "{tag}: other mods are optional");
            assert!(kinds.insert(value["id"].as_str().unwrap().to_owned()), "{value} has two plans");
        }
    }
    assert!(kinds.contains("vulture:vulture") && kinds.contains("scorpions:scorpion"));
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
        (Observed { tagged: Some(BIRD), ..animal(0.9, 1.4) }, BIRD),
        (Observed { tagged: Some(INSECT), aquatic: true, ..monster(0.6, 1.95) }, INSECT),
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
fn animal_data_map_drops_duplicate_body_size_and_every_entry_has_health_data() {
    let data = shipped();
    let map: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("data_maps/entity_type/animal.json")).expect("animal map")).expect("json");
    let mut checked = 0;
    for (id, value) in map["values"].as_object().expect("values") {
        assert!(value.get("body_size").is_none(), "{id} should not duplicate body_size in animal.json");
        if id.starts_with("minecraft:") {
            assert!(listed(&data, id).body_size(Stage::Adult) > 0.0, "{id}");
            checked += 1;
        }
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

#[test]
fn corpse_hp_derives_from_body_plan_and_health_scale_and_respects_override() {
    let data = shipped();
    near(Some(listed(&data, "minecraft:villager").corpse_hp(Stage::Adult)), 100.0);
    near(Some(listed(&data, "minecraft:cow").corpse_hp(Stage::Adult)), 150.0);
    near(Some(listed(&data, "minecraft:cow").corpse_hp(Stage::Baby)), 45.0);
    near(Some(listed(&data, "minecraft:iron_golem").corpse_hp(Stage::Adult)), 45.0 * 2.5 * 4.32);

    let custom = r#"{"entity":"minecraft:cow","body":"foundry_settlements:quadruped","health_scale":1.5,"body_size":2.4,"corpse_hp":90}"#;
    let (over, problems) = with_pack(&[("pack", "cow", custom)]);
    assert!(problems.is_empty(), "{problems:?}");
    near(Some(listed(&over, "minecraft:cow").corpse_hp(Stage::Adult)), 90.0);
    near(Some(listed(&over, "minecraft:cow").corpse_hp(Stage::Baby)), 27.0);
}

#[test]
fn creature_body_scales_parts_and_handles_hits_and_descendants() {
    let data = shipped();
    let cow = listed(&data, "minecraft:cow");
    let mut body = CreatureBody::from_creature(&cow, Stage::Adult);
    assert!(body.is_unhurt());
    assert_eq!(body.parts[0].name, "torso");
    near(Some(body.parts[0].max_hp), 60.0);

    let leg_idx = body.parts.iter().position(|p| p.name == "front_left_leg").expect("leg");
    let foot_idx = body.parts.iter().position(|p| p.name == "front_left_foot").expect("foot");
    assert_eq!(body.parts[foot_idx].parent, Some(leg_idx));

    let out = body.hit(5.0, true, 42).expect("hit");
    assert!(!body.is_unhurt());
    assert!(body.health_fraction() < 1.0);
    assert!(out.damage > 0.0);
    assert!(body.bleed_rate() > 0.0, "quadruped bleeds on sharp hit");
}

#[test]
fn creature_body_vital_groups_kill_only_when_group_is_exhausted() {
    let data = shipped();
    let cow = listed(&data, "minecraft:cow");
    let mut body = CreatureBody::from_creature(&cow, Stage::Adult);
    let left_lung = body.parts.iter().position(|p| p.name == "left_lung").expect("left lung");
    let right_lung = body.parts.iter().position(|p| p.name == "right_lung").expect("right lung");
    body.parts[left_lung].missing = true;
    assert!(!body.is_dead(), "one remaining lung keeps the creature alive");
    body.parts[right_lung].missing = true;
    assert!(body.is_dead(), "losing both lungs kills");
}

#[test]
fn creature_body_bleeding_downs_and_kills_only_bleeding_plans() {
    let data = shipped();
    let mut cow = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);
    cow.parts[0].bleed = 1.0;
    let (downed, dead) = cow.tick_bleeding(15_000);
    assert!(downed && !dead, "blood loss >= 0.6 downs");
    let (_, dead) = cow.tick_bleeding(24_000);
    assert!(dead, "blood loss >= 1.0 kills");

    let mut golem = CreatureBody::from_creature(&listed(&data, "minecraft:iron_golem"), Stage::Adult);
    let _ = golem.hit(10.0, true, 7);
    assert_eq!(golem.bleed_rate(), 0.0, "golems do not bleed");
    let (_, dead) = golem.tick_bleeding(48_000);
    assert!(!dead);
}

#[test]
fn creature_body_mobility_loss_downs_and_healing_reduces_wounds() {
    let data = shipped();
    let mut sheep = CreatureBody::from_creature(&listed(&data, "minecraft:sheep"), Stage::Adult);
    for p in &mut sheep.parts {
        if p.name.contains("leg") || p.name.contains("foot") {
            p.missing = true;
        }
    }
    assert!(sheep.is_downed(), "losing all legs downs the animal");
    assert!(sheep.missing_fraction() > 0.0);

    let mut wolf = CreatureBody::from_creature(&listed(&data, "minecraft:wolf"), Stage::Adult);
    wolf.parts[0].damage = 20.0;
    wolf.parts[0].bleed = 0.5;
    wolf.blood_loss = 0.2;
    wolf.heal(5.0);
    assert!(wolf.parts[0].damage < 20.0);
    assert!(wolf.blood_loss < 0.2);
}

#[test]
fn jade_animal_health_lines_show_injured_and_missing_parts() {
    let data = shipped();
    let mut cow = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);
    assert!(super::jade_view::animal_health_lines(&cow).is_empty());
    cow.parts[0].damage = 15.0;
    cow.parts[0].bleed = 0.3;
    let leg = cow.parts.iter().position(|p| p.name == "front_left_leg").expect("leg");
    cow.parts[leg].missing = true;
    let lines = super::jade_view::animal_health_lines(&cow);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].to_english().contains("bleeding"), "{}", lines[0].to_english());
    assert!(lines[1].to_english().contains("front left leg (missing)"), "{}", lines[1].to_english());
}

#[test]
fn creature_body_targeted_hit_damages_aimed_part_and_redirects_missing_part_to_parent() {
    let data = shipped();
    let mut cow = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);

    for seed in 1..=8 {
        let out = cow.hit_part("front_left_foot", 0.5, true, seed).expect("foot hit");
        assert_eq!(out.part, "front_left_foot");
    }

    let foot_idx = cow.parts.iter().position(|p| p.name == "front_left_foot").expect("foot");
    let leg_idx = cow.parts.iter().position(|p| p.name == "front_left_leg").expect("leg");
    cow.parts[foot_idx].missing = true;

    let redirected = cow.hit_part("front_left_foot", 2.0, true, 19).expect("redirected");
    assert_eq!(redirected.part, "front_left_leg");
    assert!(cow.parts[leg_idx].damage > 0.0);

    cow.parts[leg_idx].missing = true;
    let to_torso = cow.hit_part("front_left_foot", 2.0, false, 23).expect("torso");
    assert_eq!(to_torso.part, "torso");

    let fallback = cow.hit_part("nonexistent_part", 1.0, false, 31);
    assert!(fallback.is_some());
}

#[test]
fn a_spreading_blow_carries_a_share_to_the_parent_part() {
    let data = shipped();
    let mut cow = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);
    let part = |cow: &CreatureBody, name: &str| cow.parts.iter().position(|p| p.name == name).unwrap();
    let (leg, torso) = (part(&cow, "front_left_leg"), part(&cow, "torso"));
    cow.hit_spread(Some("front_left_leg"), 4.0, false, 0.25, 1).expect("hit");
    assert!(cow.parts[torso].damage > 0.0);
    assert!((cow.parts[leg].damage / cow.parts[torso].damage - 3.0).abs() < 1e-3);
    let before = cow.parts[torso].damage;
    cow.hit_spread(Some("front_left_leg"), 1.0, false, 0.25, 2).expect("hit");
    assert_eq!(cow.parts[torso].damage, before);
}

#[test]
fn old_animal_data_saves_load_and_accept_targeted_hits() {
    let legacy = r#"{"owner":null,"down_until":0,"food":0.5,"order":"Free"}"#;
    let loaded: super::animals::AnimalData = serde_json::from_str(legacy).expect("legacy AnimalData");
    assert!(loaded.body.is_none());

    let data = shipped();
    let mut with_body = loaded;
    with_body.body = Some(CreatureBody::from_creature(&listed(&data, "minecraft:chicken"), Stage::Adult));
    let json = serde_json::to_string(&with_body).expect("serialize");
    let mut round_tripped: super::animals::AnimalData = serde_json::from_str(&json).expect("deserialize");
    let out = round_tripped.body.as_mut().expect("body").hit_part("tail", 1.0, true, 7).expect("tail hit");
    assert_eq!(out.part, "tail");
}

#[test]
fn wound_marks_land_outside_load_from_old_saves_and_close_at_full_health() {
    let data = shipped();
    let mut cow = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);
    let old = serde_json::to_string(&cow).unwrap();
    assert!(!old.contains("marks"));
    assert_eq!(serde_json::from_str::<CreatureBody>(&old).unwrap(), cow);
    let torso = cow.parts.iter().position(|p| p.name == "torso").unwrap();
    assert!(cow.mark(MARK_BURN, false, "heart"));
    assert_eq!(cow.parts[torso].marks, MARK_BURN);
    assert!(!cow.mark(MARK_BURN, false, "heart"));
    assert!(cow.mark(MARK_CUT, true, "torso"));
    assert_eq!(cow.parts[torso].marks, MARK_BURN | MARK_CUT | MARK_DEEP_CUT);
    assert!(!cow.mark(MARK_CUT, false, "no_such_part"));
    assert!(!cow.close_wounds(false, 3));
    cow.parts[torso].damage = 4.0;
    assert!(!cow.close_wounds(true, 3));
    cow.parts[torso].damage = 0.0;
    assert!(cow.close_wounds(true, 3));
    assert_eq!(cow.parts[torso].marks & !MARK_SCAR, 0);
    assert!(!cow.close_wounds(true, 3));
    assert!(cow.mark(MARK_FROST, false, "left_lung"));
    assert!(cow.parts[torso].marks & MARK_FROST != 0);
}

#[test]
fn a_part_remembers_each_cut_until_the_wounds_close() {
    let data = shipped();
    let mut cow = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);
    let torso = cow.parts.iter().position(|p| p.name == "torso").unwrap();
    for n in 1..=MAX_PART_CUTS {
        assert!(cow.mark(MARK_CUT, false, "torso"));
        assert_eq!(cow.parts[torso].cuts, n);
    }
    assert!(!cow.mark(MARK_CUT, false, "torso"), "a full part takes no more");
    assert!(cow.mark(MARK_BURN, false, "torso"));
    assert_eq!(cow.parts[torso].cuts, MAX_PART_CUTS);
    let saved: CreatureBody = serde_json::from_str(&serde_json::to_string(&cow).unwrap()).unwrap();
    assert_eq!(saved, cow);
    assert!(cow.close_wounds(true, 1));
    assert_eq!(cow.parts[torso].cuts, 0);
    // An older save marked a cut and counted none: the next blow is the second.
    cow.parts[torso].marks = MARK_CUT;
    assert!(cow.mark(MARK_CUT, false, "torso"));
    assert_eq!(cow.parts[torso].cuts, 2);
}

#[test]
fn a_mob_scar_remembers_whether_a_burn_left_it() {
    let data = shipped();
    let fresh = CreatureBody::from_creature(&listed(&data, "minecraft:cow"), Stage::Adult);
    let torso = fresh.parts.iter().position(|p| p.name == "torso").unwrap();
    for (kind, scar) in [(MARK_BURN, MARK_SCAR | MARK_SCAR_BURN), (MARK_CUT, MARK_SCAR)] {
        let mut cow = (0..10_000)
            .find_map(|seed| {
                let mut cow = fresh.clone();
                assert!(cow.mark(kind, true, "torso"));
                assert!(cow.close_wounds(true, seed));
                (cow.parts[torso].marks != 0).then_some(cow)
            })
            .expect("a deep wound scars under some seed");
        assert_eq!(cow.parts[torso].marks, scar);
        let saved = serde_json::to_string(&cow).unwrap();
        assert_eq!(serde_json::from_str::<CreatureBody>(&saved).unwrap(), cow);
        // A later wound of the other kind does not move the scar.
        assert!(cow.mark(if kind == MARK_BURN { MARK_CUT } else { MARK_BURN }, true, "torso"));
        for seed in 0..64 {
            let mut again = cow.clone();
            assert!(again.close_wounds(true, seed));
            assert_eq!(again.parts[torso].marks, scar);
        }
    }
}

#[test]
fn a_dressing_stops_the_drips_until_the_part_is_hurt_again() {
    let plan: Plan = serde_json::from_str(&std::fs::read_to_string("data/foundry_settlements/foundry_health/body/quadruped.json").unwrap()).unwrap();
    let mut cow = CreatureBody::from_plan("test", &plan, 1.0);
    let torso = cow.parts.iter().position(|p| p.name == "torso").unwrap();
    cow.hit_part_raw("torso", 20.0, true, 1).unwrap();
    assert!(cow.drip_rate() > 0.0 && !cow.parts[torso].dressed);
    assert!(!serde_json::to_string(&cow).unwrap().contains("dressed"));
    cow.tend(0.25);
    assert!(cow.parts[torso].dressed && cow.bleed_rate() > 0.0);
    assert_eq!(cow.drip_rate(), 0.0);
    let saved: CreatureBody = serde_json::from_str(&serde_json::to_string(&cow).unwrap()).unwrap();
    assert_eq!(saved, cow);
    cow.hit_part_raw("torso", 3.0, true, 2).unwrap();
    assert!(!cow.parts[torso].dressed && cow.drip_rate() > 0.0);
    cow.mark(MARK_CUT, false, "torso");
    cow.tend(1.0);
    cow.parts[torso].damage = 0.0;
    cow.close_wounds(true, 1);
    assert!(!cow.parts[torso].dressed);
}

#[test]
fn a_low_attacker_finds_an_animals_legs_and_a_tall_one_its_head() {
    let data = shipped();
    let cow = listed(&data, "minecraft:cow");
    let struck = |height: Option<f32>| {
        let (mut head, mut legs) = (0, 0);
        for seed in 0..2000 {
            let mut body = CreatureBody::from_creature(&cow, Stage::Adult);
            let part = body.hit_spread_at(None, 1.0, false, 0.0, height, seed).expect("hit").part;
            head += u32::from(part == "head" || part == "neck");
            legs += u32::from(part.contains("leg") || part.contains("foot"));
        }
        (head, legs)
    };
    let (level, short, tall) = (struck(None), struck(Some(0.5)), struck(Some(1.5)));
    assert!(short.1 > level.1 && short.0 < level.0, "{short:?} against {level:?}");
    assert!(tall.0 > level.0 && tall.1 < level.1, "{tall:?} against {level:?}");
}
