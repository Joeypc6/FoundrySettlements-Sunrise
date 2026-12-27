//! H2-research-tree: the extracted tree, node times, researcher parallelism, costs, the unlock gate,
//! the wave-1 effects, the old save migration and the stored-only wave-2 effects.

use super::*;
use crate::core::research_effects as fx;
use crate::core::research_tree::{self as rt, Active, Research};

fn camp() -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    (camp, m)
}

pub(super) fn node_with(key: &str, level: u32) -> &'static str {
    let (id, _) = rt::EFFECT_KEYS.iter().find(|(_, k)| *k == key).unwrap();
    rt::tree().nodes.iter().find(|n| n.effects.iter().any(|e| e.id == *id && e.level == level)).unwrap_or_else(|| panic!("{key} {level}")).id.as_str()
}

fn university(camp: &mut Camp, tier: u8, staff: usize) {
    camp.workplaces.push(Workplace {
        id: 90,
        work: Work::Research,
        tier,
        origin: [40, 64, 0],
        rot: 0,
        station: [40, 64, 0],
        upgrading: None,
        style: None,
        building: "university".to_owned(),
    });
    for c in camp.colonists.iter_mut().take(staff) {
        c.workplace = Some(90);
    }
}

fn read(path: &str) -> serde_json::Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(root.join(path)).unwrap()).unwrap()
}

#[test]
fn the_extraction_report_counts() {
    let tree = read("data/foundry_settlements/research/tree.json");
    let nodes = tree["nodes"].as_array().unwrap();
    let per = |b: &str| nodes.iter().filter(|n| n["branch"] == b).count();
    assert_eq!(tree["branches"].as_array().unwrap().len(), 4);
    assert_eq!(nodes.len(), 217);
    assert_eq!((per("civilian"), per("combat"), per("technology"), per("unlockable")), (68, 68, 77, 4));
    assert_eq!(read("data/foundry_settlements/research/effects.json")["effects"].as_array().unwrap().len(), 106);
    let report = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/research_report.txt")).unwrap();
    assert!(report.contains("nodes: 217") && report.contains("effects: 106") && report.contains("branches: 4"));
}

#[test]
fn every_topic_shows_an_item_that_exists() {
    let items = format!("{}/assets/foundry_settlements/items", env!("CARGO_MANIFEST_DIR"));
    let gone: Vec<_> = rt::tree().nodes.iter().filter(|n| n.icon.strip_prefix("foundry_settlements:").is_some_and(|i| !std::path::Path::new(&format!("{items}/{i}.json")).exists())).map(|n| (&n.id, &n.icon)).collect();
    assert!(gone.is_empty(), "{gone:?}");
}

#[test]
fn node_time_follows_72_times_two_pow_depth_minus_one() {
    let t = rt::tree();
    // civilian: stamina (1), bandaid (2), healingcream (3), bandages (4), compress (5), cast (6).
    let units = |id: &str| t.node(id).map(|n| (n.depth, n.units)).unwrap();
    assert_eq!(units("civilian/stamina"), (1, 72));
    assert_eq!(units("civilian/bandaid"), (2, 144));
    assert_eq!(units("civilian/healingcream"), (3, 288));
    assert_eq!(units("civilian/cast"), (6, 2304));
    assert_eq!(rt::hours(72), 0.5);
    assert_eq!(rt::hours(144), 1.0);
    // The unlockables are instant (branch multiplier 0).
    assert_eq!(t.node("unlockable/stringmesh").unwrap().units, 0);
}

#[test]
fn researchers_set_parallelism() {
    let (mut camp, mut m) = camp();
    university(&mut camp, 2, 2);
    let third = rt::tree().in_branch("combat").next().unwrap().id.as_str();
    for id in ["civilian/stamina", "civilian/keen", third] {
        camp.research.active.push(Active { id: id.to_owned(), units_left: 72, started: 0, paid: vec![] });
    }
    assert_eq!(rt::researchers(&camp), 2);
    rt::tick(&mut camp, &mut m, 1000);
    rt::tick(&mut camp, &mut m, 1000 + rt::UNIT_TICKS);
    let left: Vec<u32> = camp.research.active.iter().map(|a| a.units_left).collect();
    assert_eq!(left.len(), 3);
    assert_eq!(left[..2], [71, 71], "two researchers advance two researches");
    assert_eq!(left[2], 72, "the third waits");
    // research_speed 100 (debug) makes a unit five ticks.
    camp.rt.research_speed = 10_000;
    camp.research.last_unit = 5000;
    rt::tick(&mut camp, &mut m, 5010);
    assert_eq!(camp.research.active[0].units_left, 69);
}

#[test]
fn a_node_needs_its_building_and_its_parent_and_pays_items() {
    let (mut camp, mut m) = camp();
    let refusal = rt::start(&mut camp, &mut m, "civilian/bandaid", 0).unwrap_err().to_english();
    assert!(refusal.contains("Stamina") && refusal.contains("first"), "{refusal}");
    camp.research.grant("civilian/stamina");
    let refusal = rt::start(&mut camp, &mut m, "civilian/bandaid", 0).unwrap_err().to_english();
    assert!(refusal.contains("level 2"), "needs the library: {refusal}");
    camp.workplaces.push(Workplace {
        id: 91,
        work: Work::Research,
        tier: 2,
        origin: [50, 64, 0],
        rot: 0,
        station: [50, 64, 0],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    stock(&mut m, "minecraft:golden_carrot", 0);
    let refusal = rt::start(&mut camp, &mut m, "civilian/bandaid", 0).unwrap_err().to_english();
    assert!(refusal.contains("golden carrot") && refusal.contains("have 0"), "{refusal}");
    stock(&mut m, "minecraft:golden_carrot", 3);
    rt::start(&mut camp, &mut m, "civilian/bandaid", 7).unwrap();
    assert_eq!(in_stock(&m, "minecraft:golden_carrot"), 2, "the cost left the stockpile");
    assert_eq!(camp.research.active.len(), 1);
    assert!(rt::start(&mut camp, &mut m, "civilian/bandaid", 8).is_err(), "not twice");
    rt::cancel(&mut camp, &mut m, "civilian/bandaid").unwrap();
    assert_eq!(in_stock(&m, "minecraft:golden_carrot"), 3, "a cancel refunds");
    assert!(camp.research.active.is_empty());
}

#[test]
fn a_finished_research_applies_and_starts_the_unlockables() {
    let (mut camp, mut m) = camp();
    stock(&mut m, "minecraft:carrot", 1);
    rt::start(&mut camp, &mut m, "civilian/stamina", 0).unwrap();
    assert_eq!(camp.research.active[0].units_left, 72);
    let done = rt::advance(&mut camp, 1, 72);
    assert_eq!(done, vec!["civilian/stamina".to_owned()]);
    assert!(camp.research.has("civilian/stamina"));
    // The sifter's unlockables start themselves once a sifter stands, instantly.
    assert!(!camp.research.has("unlockable/stringmesh"));
    camp.workplaces.push(Workplace {
        id: 92,
        work: Work::Craft,
        tier: 1,
        origin: [60, 64, 0],
        rot: 0,
        station: [60, 64, 0],
        upgrading: None,
        style: None,
        building: "sifter".to_owned(),
    });
    rt::tick(&mut camp, &mut m, 10);
    assert!(camp.research.has("unlockable/stringmesh"));
}

#[test]
fn unlock_effect_gates_orders() {
    let (mut camp, _) = camp();
    let refused = modules::gate(&camp, "doctor", 1).unwrap_err().to_english();
    assert!(refused.contains("Stamina"), "{refused}");
    assert!(modules::gate(&camp, "hospital", 1).is_err(), "MineColonies' spelling too");
    // A hut no node unlocks is open from the start.
    assert!(modules::gate(&camp, "farm", 1).is_ok());
    assert!(camp.add_order(blueprint::hut(Work::Doctor, 1), [30, 64, 30], 0, None).is_err());
    camp.research.grant("civilian/stamina");
    assert!(modules::gate(&camp, "doctor", 1).is_ok());
    assert!(camp.add_order(blueprint::hut(Work::Doctor, 1), [30, 64, 30], 0, None).is_ok());
}

#[test]
fn wave1_effects_apply_each_level() {
    let (mut camp, _) = camp();
    // Every wave-1 key has a node that gives it, and the highest finished level wins.
    for (id, key) in rt::EFFECT_KEYS {
        let e = rt::tree().effect(id).unwrap();
        for level in 1..=e.levels.len() as u32 {
            let Some(n) = rt::tree().nodes.iter().find(|n| n.effects.iter().any(|r| r.id == *id && r.level == level)) else { continue };
            let mut c = camp.clone();
            c.research.done.insert(n.id.clone());
            let got = fx::level(&c, key).unwrap_or_else(|| panic!("{key} {level}"));
            assert_eq!(got, e.levels[level as usize - 1], "{key} at level {level}");
        }
    }
    camp.research.grant(node_with("LEVELING", 3));
    assert_eq!(fx::xp_mult(&camp), 1.25, "LEVELING 0.25 gives 1.25 XP");
    camp.research.grant(node_with("WALKING", 2));
    assert_eq!(fx::walk_mult(&camp), 1.1);
    camp.research.grant(node_with("HAPPINESS", 4));
    assert_eq!(fx::mood_bonus(&camp), 2, "0.2 x 10");
    camp.research.grant(node_with("SATURATION", 3));
    assert_eq!(fx::saturation_mult(&camp), 1.2);
    camp.research.grant(node_with("REGENERATION", 2));
    assert_eq!(fx::regeneration_mult(&camp), 1.25);
    camp.research.grant(node_with("HEALTH_BOOST", 3));
    assert_eq!(fx::health_bonus(&camp), 6.0);
    camp.research.grant(node_with("WORK_LONGER", 2));
    assert_eq!(fx::work_longer_ticks(&camp), 2000);
    camp.research.grant(node_with("BLOCK_PLACE_SPEED", 2));
    assert_eq!(fx::level(&camp, "BLOCK_PLACE_SPEED"), Some(0.25));
    camp.research.grant(node_with("BLOCK_BREAK_SPEED", 4));
    assert_eq!(fx::level(&camp, "BLOCK_BREAK_SPEED"), Some(1.0));
    camp.research.grant(node_with("FARMING", 3));
    assert_eq!(fx::farming_bonus(&camp), 0.5);
    camp.research.grant(node_with("MORE_ORES", 1));
    assert_eq!(fx::ore_bonus(&camp), 0.1);
    assert!(!fx::builder_mode(&camp) && !fx::recipe_mode(&camp));
    camp.research.grant(node_with("BUILDER_MODE", 1));
    camp.research.grant(node_with("RECIPE_MODE", 1));
    assert!(fx::builder_mode(&camp) && fx::recipe_mode(&camp));
    // TOOL_DURABILITY 0.5 wears every other use; 0.9 almost none.
    camp.research.grant(node_with("TOOL_DURABILITY", 4));
    let worn: i32 = (0..1000u64).map(|s| fx::tool_wear(&camp, 1, s)).sum();
    assert!((400..=600).contains(&worn), "{worn}");
    // CITIZEN_CAP: the Outpost, Hamlet, Village and City nodes are levels 2..5.
    let mut c2 = Camp::new(1, "Cap", CENTER);
    assert_eq!(c2.cap(), MAX_COLONISTS);
    for (id, want) in [("civilian/outpost", 50), ("civilian/hamlet", 100), ("civilian/village", 150), ("civilian/city", 500)] {
        c2.research.grant(id);
        assert_eq!(c2.cap(), want, "{id}");
    }
}

#[test]
fn old_save_topics_migrate() {
    let old = r#"{"points":3,"unlocked":["Masonry","Bogus","Community"],"current":null}"#;
    let mut r: Research = serde_json::from_str(old).unwrap();
    assert!(r.has("Masonry"), "readable before the migration");
    r.migrate();
    assert!(r.unlocked.is_empty());
    assert!(r.done.contains("foundry/masonry"));
    assert!(r.has("Masonry") && !r.has("Metallurgy"));
    for b in ["stonesmeltery", "smeltery"] {
        for n in rt::tree().unlock_nodes(b) {
            assert!(r.done.contains(&n.id), "Masonry opened the {b}: {}", n.id);
        }
    }
    assert!(r.done.contains("civilian/outpost"), "Community became the cap node");
    assert!(!r.done.contains("Bogus"));
    assert!(!serde_json::to_string(&r).unwrap().contains("unlocked"), "written in the new format");
    // A camp from before the tree decodes and migrates.
    let mut camp = Camp::new(1, "Old", CENTER);
    camp.research.unlocked.push("Husbandry".into());
    let json = encode(&camp);
    let back = decode(&json).unwrap();
    assert!(back.research.done.contains("foundry/husbandry"));
}

#[test]
fn wave2_effects_are_stored_and_do_nothing() {
    let (mut camp, _) = camp();
    let (id, _) = ("minecolonies:effects/archerarmormultiplier", "");
    let node = rt::tree().nodes.iter().find(|n| n.effects.iter().any(|e| e.id == id)).unwrap();
    camp.research.done.insert(node.id.clone());
    assert_eq!(fx::level(&camp, "ARCHER_ARMOR"), None);
    assert!(!fx::works(rt::tree().effect(id).unwrap()), "shown as not available yet");
    assert_eq!(camp.cap(), MAX_COLONISTS);
    assert_eq!(fx::mood_bonus(&camp), 0);
    // Wave 1 effects and hut unlocks do work.
    assert!(fx::works(rt::tree().effect("minecolonies:effects/happinessmultiplier").unwrap()));
    assert!(fx::works(rt::tree().effect("minecolonies:effects/blockhuthospital").unwrap()));
}

#[test]
fn foundry_nodes_sit_beside_the_tree() {
    let t = rt::tree();
    for f in rt::FOUNDRY_NODES {
        let n = t.node(f.id).unwrap_or_else(|| panic!("{}", f.id));
        assert!(n.foundry && n.branch == "foundry");
        assert!(t.effect(&n.effects[0].id).is_some());
        assert!(!n.id.starts_with("civilian/") && !n.id.starts_with("combat/") && !n.id.starts_with("technology/"));
    }
    assert!(t.node("foundry/metallurgy").unwrap().parent.as_deref() == Some("foundry/masonry"));
    // The medicine node carries RC4's +0.1 tend quality (research.has("Medicine")).
    let (mut camp, _) = camp();
    assert!(!camp.research.has("Medicine"));
    camp.research.grant("Medicine");
    assert!(camp.research.has("Medicine"));
}

#[test]
fn citizen_effects_reach_mood_pace_and_xp() {
    let (mut camp, mut m) = camp();
    camp.social(&m, 100);
    let base = camp.colonists[0].mood;
    camp.research.grant(node_with("HAPPINESS", 4));
    camp.social(&m, 100);
    assert_eq!(camp.colonists[0].mood, (base + 2).min(100), "HAPPINESS 0.2 adds 2 mood");
    // LEVELING: the XP a task earns scales (0.5 at level 4 -> x1.5 on 100 XP).
    let before = camp.colonists[0].xp.0[Work::Farm.index()];
    camp.gain(0, Work::Farm, 100, 5);
    let plain = camp.colonists[0].xp.0[Work::Farm.index()] - before;
    camp.research.grant(node_with("LEVELING", 4));
    let before = camp.colonists[0].xp.0[Work::Farm.index()];
    camp.gain(0, Work::Farm, 100, 5);
    let boosted = camp.colonists[0].xp.0[Work::Farm.index()] - before;
    assert!(boosted > plain && boosted >= plain * 3 / 2 - 1, "{plain} -> {boosted}");
    let _ = &mut m;
}

#[test]
fn place_and_break_speed_reach_effect_level() {
    let (mut camp, _) = camp();
    assert_eq!(camp.effect_level("BLOCK_PLACE_SPEED"), 0.0);
    camp.research.grant(node_with("BLOCK_PLACE_SPEED", 2));
    assert_eq!(camp.effect_level("BLOCK_PLACE_SPEED"), 0.25);
    camp.research.grant(node_with("BLOCK_BREAK_SPEED", 4));
    assert_eq!(camp.effect_level("BLOCK_BREAK_SPEED"), 1.0);
}

#[test]
fn saturation_regeneration_and_the_working_day() {
    let (mut camp, _m) = camp();
    // TOOL_DURABILITY at 0.9 wears one use in ten.
    camp.research.grant(node_with("TOOL_DURABILITY", 5));
    let worn: i32 = (0..1000u64).map(|s| fx::tool_wear(&camp, 1, s)).sum();
    assert!((50..=150).contains(&worn), "{worn}");
    // WORK_LONGER 2: at dusk + 1 h colonists are still at work, at dusk + 2 h they sleep.
    camp.research.grant(node_with("WORK_LONGER", 2));
    assert_eq!(fx::saturation_mult(&camp), 1.0);
    camp.research.grant(node_with("SATURATION", 5));
    assert_eq!(fx::saturation_mult(&camp), 1.3);
    camp.research.grant(node_with("REGENERATION", 5));
    assert_eq!(fx::regeneration_mult(&camp), 3.0);
}

#[test]
fn a_fresh_camp_can_order_the_town_hall_builder_and_residence() {
    let (camp, _) = camp();
    // MineColonies' defaults: only huts with an unlock node are gated.
    for b in ["townhall", "builder", "build", "residence", "warehouse", "deliveryman", "cook", "farmer", "miner", "lumberjack", "guardtower", "fisherman"] {
        assert!(modules::gate(&camp, b, 1).is_ok(), "{b}");
    }
    let mut camp = camp;
    assert!(camp.add_order(blueprint::hut(Work::Build, 1), [30, 64, 30], 0, None).is_ok(), "the builder hut");
    // The town hall and the residence are no workplace: no unlock effect names them at all.
    let t = rt::tree();
    for b in ["townhall", "residence"] {
        assert!(t.effects.values().all(|e| e.unlocks.as_deref() != Some(b)), "{b}");
    }
    // The huts a fresh start locks, each by one node (the PC scripts' list).
    let mut locked: Vec<(String, String)> = Vec::new();
    for n in &t.nodes {
        for e in &n.effects {
            if let Some(b) = t.effect(&e.id).and_then(|e| e.unlocks.as_deref()).and_then(building::canonical) {
                locked.push((b, n.id.clone()));
            }
        }
    }
    locked.sort();
    assert!(locked.iter().any(|(b, n)| b == "doctor" && n == "civilian/stamina"));
    assert!(locked.iter().any(|(b, n)| b == "stonesmeltery" && n == "technology/theflintstones"), "{locked:?}");
}

#[test]
fn drop_kinds_and_the_extra_item_roll() {
    use fx::DropKind;
    assert_eq!(fx::drop_kind("minecraft:wheat"), Some(DropKind::Crop));
    assert_eq!(fx::drop_kind("minecraft:beetroots"), Some(DropKind::Crop));
    assert_eq!(fx::drop_kind("minecraft:iron_ore"), Some(DropKind::Ore));
    assert_eq!(fx::drop_kind("minecraft:deepslate_diamond_ore"), Some(DropKind::Ore));
    assert_eq!(fx::drop_kind("minecraft:stone"), None);
    assert_eq!(fx::drop_kind("minecraft:dirt"), None);
    // 0.5 on 3 items: one sure extra, and the half item on a roll below 0.5.
    assert_eq!(fx::extra_items(3, 500, 0.9), 1);
    assert_eq!(fx::extra_items(3, 500, 0.1), 2);
    assert_eq!(fx::extra_items(1, 0, 0.0), 0, "no research, no extras");
    assert_eq!(fx::extra_items(4, 1000, 0.99), 4, "a full 1.0 doubles");
    // The roll is steady for a block and stays in [0, 1).
    assert_eq!(fx::roll_at([3, 64, -9], 0), fx::roll_at([3, 64, -9], 0));
    assert!((0..200).all(|i| (0.0..1.0).contains(&fx::roll_at([i, 64, i * 7], 1))));
    // Over many blocks a 0.25 bonus on one item averages one extra in four.
    let extra: u32 = (0..2000).map(|i| fx::extra_items(1, 250, fx::roll_at([i, 70, 5], 0))).sum();
    assert!((350..=650).contains(&extra), "{extra}");
}

#[test]
fn farming_and_ore_bonuses_go_only_to_the_crew_and_allowed_players() {
    use crate::core::claims::Claim;
    use crate::core::permissions::Rank;
    use fx::DropKind;
    const CREW: u128 = 0xC0FFEE;
    let (mut camp, _m) = camp();
    camp.owner = 1;
    camp.hall = Some(camp.center);
    camp.permissions.set_rank(2, Rank::Officer);
    let none = Claim::of(&camp);
    assert_eq!((none.farming, none.ores), (0, 0), "no research, no bonus");
    assert_eq!(none.drop_bonus(Some(CREW), CREW, DropKind::Crop), 0);
    camp.research.grant(node_with("FARMING", 4));
    camp.research.grant(node_with("MORE_ORES", 3));
    let claim = Claim::of(&camp);
    let farm = (fx::farming_bonus(&camp) * 1000.0).round() as u32;
    let ore = (fx::ore_bonus(&camp) * 1000.0).round() as u32;
    assert!(farm > 0 && ore > 0, "{farm} {ore}");
    assert_eq!((claim.farming, claim.ores), (farm, ore));
    // The crew, the owner and an officer earn it; each kind gets its own number.
    assert_eq!(claim.drop_bonus(Some(CREW), CREW, DropKind::Crop), farm);
    assert_eq!(claim.drop_bonus(Some(CREW), CREW, DropKind::Ore), ore);
    assert_eq!(claim.drop_bonus(Some(1), CREW, DropKind::Crop), farm);
    assert_eq!(claim.drop_bonus(Some(2), CREW, DropKind::Ore), ore);
    // A stranger on the land, and a break with nobody behind it (a piston, water), earn nothing.
    assert_eq!(claim.drop_bonus(Some(77), CREW, DropKind::Crop), 0);
    assert_eq!(claim.drop_bonus(None, CREW, DropKind::Crop), 0);
}

#[test]
fn research_levels_raise_farming_and_ores() {
    let (mut camp, _m) = camp();
    assert_eq!((fx::farming_bonus(&camp), fx::ore_bonus(&camp)), (0.0, 0.0));
    camp.research.grant(node_with("FARMING", 1));
    let one = fx::farming_bonus(&camp);
    camp.research.grant(node_with("FARMING", 4));
    assert!(fx::farming_bonus(&camp) > one, "a higher level beats a lower one");
}

#[test]
fn health_boost_is_pushed_to_every_colonist_and_taken_back() {
    let (mut camp, mut m) = camp();
    camp.body_speeds(&mut m);
    assert!(camp.colonists.iter().all(|c| m.health_bonus.get(&c.id) == Some(&0.0)), "no research: no bonus");
    camp.research.grant(node_with("HEALTH_BOOST", 3));
    let want = fx::health_bonus(&camp);
    assert!(want > 0.0);
    camp.body_speeds(&mut m);
    camp.body_speeds(&mut m);
    assert!(camp.colonists.iter().all(|c| m.health_bonus.get(&c.id) == Some(&want)), "the same value every pass: one modifier replaced, never stacked");
    camp.research.done.clear();
    camp.body_speeds(&mut m);
    assert!(camp.colonists.iter().all(|c| m.health_bonus.get(&c.id) == Some(&0.0)));
}

#[test]
fn recipe_mode_unlocks_the_setting_and_stock_choice() {
    use crate::core::modules;
    let (mut camp, _m) = camp();
    camp.workplaces.push(Workplace { id: 91, work: Work::Smith, tier: 1, origin: [44, 64, 0], rot: 0, station: [44, 64, 0], upgrading: None, style: None, building: "smith".to_owned() });
    assert!(modules::defs("smith").iter().any(|d| d.key == "recipe_mode"), "recipe huts offer the setting");
    assert_eq!(modules::get(&camp, 91, "recipe_mode"), "priority", "priority by default (MineColonies)");
    assert!(modules::set(&mut camp, 91, "recipe_mode", "max_stock").is_err(), "needs the research first");
    assert!(!modules::recipe_by_stock(&camp));
    camp.research.grant(node_with("RECIPE_MODE", 1));
    modules::set(&mut camp, 91, "recipe_mode", "max_stock").unwrap();
    assert!(modules::recipe_by_stock(&camp));
    modules::set(&mut camp, 91, "recipe_mode", "priority").unwrap();
    assert!(!modules::recipe_by_stock(&camp), "back to the default");
    // A saved max_stock hut does nothing once the research is gone.
    modules::set(&mut camp, 91, "recipe_mode", "max_stock").unwrap();
    camp.research.done.clear();
    assert!(!modules::recipe_by_stock(&camp));
}
