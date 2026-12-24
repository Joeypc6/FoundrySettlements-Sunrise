//! #713: the pack's own recipe files (tests/fixtures/pack_recipes), read and run by a colonist through
//! machines that keep the pack's slot rules.

use serde_json::Value;

use super::*;
use crate::core::recipes::jobs::Requester;
use crate::core::recipes::mod_decode::{decode, item_ingredient, item_result};
use crate::core::recipes::run::BatchError;
use crate::core::recipes::{
    Ingredient, Recipe as GraphRecipe, RecipeGraph, RecipeRegistry, TagMembership, TagSnapshot,
};
use crate::engine::recipes::{powah_input, station};

const AT: Pos = [-5, 64, -5];
const SILICON_PRESS: &str = "ae2:silicon_press";
const LOGIC_PRESS: &str = "ae2:logic_processor_press";
const SILICON: &str = "ae2:silicon";
const GOLD: &str = "minecraft:gold_ingot";
const IRON: &str = "minecraft:iron_ingot";
const REDSTONE: &str = "minecraft:redstone";
const BLUE_ICE: &str = "minecraft:blue_ice";
const PRINTED_SILICON: &str = "ae2:printed_silicon";
const PRINTED_LOGIC: &str = "ae2:printed_logic_processor";
const PROCESSOR: &str = "ae2:logic_processor";
const CERTUS: &str = "ae2:certus_quartz_crystal";
const CHARGED: &str = "ae2:charged_certus_quartz_crystal";
const STEEL: &str = "powah:steel_energized";
const DRY_ICE: &str = "powah:dry_ice";
const CHARGER_RECIPE: &str = "ae2:charger/charged_certus_quartz_crystal";
const STEEL_RECIPE: &str = "powah:energizing/energized_steel";
const TRANSFORM_RECIPE: &str = "ae2:transform/certus_quartz_crystals";

macro_rules! fixture {
    ($id:literal, $path:literal) => {
        (
            $id,
            include_str!(concat!(
                "../../../tests/fixtures/pack_recipes/",
                $path,
                ".json"
            )),
        )
    };
}

const FILES: [(&str, &str); 7] = [
    fixture!("ae2:inscriber/silicon_print", "ae2/inscriber/silicon_print"),
    fixture!(
        "ae2:inscriber/logic_processor_print",
        "ae2/inscriber/logic_processor_print"
    ),
    fixture!(
        "ae2:inscriber/logic_processor",
        "ae2/inscriber/logic_processor"
    ),
    fixture!(
        "ae2:charger/charged_certus_quartz_crystal",
        "ae2/charger/charged_certus_quartz_crystal"
    ),
    fixture!(
        "ae2:transform/certus_quartz_crystals",
        "ae2/transform/certus_quartz_crystals"
    ),
    fixture!(
        "powah:energizing/energized_steel",
        "powah/energizing/energized_steel"
    ),
    fixture!("powah:energizing/dry_ice", "powah/energizing/dry_ice"),
];

const TAGS: [(&str, &str); 4] = [
    ("c:silicon", SILICON),
    ("c:gold_ingots", GOLD),
    ("c:ingots/iron", IRON),
    ("c:ingots/gold", GOLD),
];

fn read(id: &str, text: &str) -> GraphRecipe {
    let json: Value = serde_json::from_str(text).unwrap();
    let kind = json["type"].as_str().unwrap().to_owned();
    // Powah is read by the engine, which asks the game for each ingredient; the rest is its shape.
    if kind == "powah:energizing" {
        let listed = json["ingredients"].as_array().unwrap();
        return GraphRecipe {
            id: id.into(),
            inputs: Some(
                listed
                    .iter()
                    .map(|v| powah_input(item_ingredient(Some(v))))
                    .collect(),
            ),
            outputs: Some(vec![item_result(json.get("result"))]),
            station: station(None, &kind),
            time_ticks: None,
            energy: json["energy"].as_u64(),
            kind,
        };
    }
    let d = decode(&kind, &json).expect("known kind");
    GraphRecipe {
        id: id.into(),
        inputs: Some(d.inputs),
        outputs: Some(d.outputs),
        station: d.station,
        time_ticks: d.time_ticks,
        energy: d.energy,
        kind,
    }
}

fn registry() -> RecipeRegistry {
    let tags = TAGS.map(|(tag, item)| (tag.to_owned(), TagMembership::Members(vec![item.into()])));
    RecipeRegistry::new(
        RecipeGraph {
            generation: 1,
            recipes: FILES.iter().map(|(id, text)| read(id, text)).collect(),
            diagnostics: Vec::new(),
        },
        TagSnapshot::new(1, tags.into_iter().collect(), Default::default()),
    )
    .unwrap()
}

/// The items a recipe file's ingredient allows.
fn allowed(value: &Value) -> Vec<String> {
    match item_ingredient(Some(value)) {
        Ingredient::ItemTag(tag) => TAGS
            .iter()
            .filter(|(t, _)| *t == tag)
            .map(|(_, item)| (*item).to_owned())
            .collect(),
        Ingredient::Item { id, .. } => vec![id],
        other => panic!("unread ingredient {other:?}"),
    }
}

/// One inscriber recipe's three slots: top, middle, bottom.
struct Row([Option<Vec<String>>; 3]);

/// A pack machine's own slots and what automation may put in or take out, as its container behaves.
pub(super) struct PackMachine {
    rules: Rules,
    slots: Vec<Option<(String, u32)>>,
}

enum Rules {
    /// AE2-Sunrise src/inscriber.rs `can_insert`, `insert_limit`, `may_extract` with separate sides off:
    /// top, middle, bottom, output; only the output comes out.
    Inscriber(Vec<Row>),
    /// AE2-Sunrise src/world.rs `charger_items`: one item, only what it charges goes in, only what is done out.
    Charger(Vec<String>),
    /// Powah-Sunrise src/energy.rs `ItemGate`: slot 0 the result (out only), slots 1..6 one ingredient each.
    Orb,
}

fn inscriber() -> PackMachine {
    let rows = FILES
        .iter()
        .filter(|(id, _)| id.starts_with("ae2:inscriber/"))
        .map(|(_, text)| {
            let json: Value = serde_json::from_str(text).unwrap();
            Row(["top", "middle", "bottom"].map(|slot| json["ingredients"].get(slot).map(allowed)))
        })
        .collect();
    PackMachine {
        rules: Rules::Inscriber(rows),
        slots: vec![None; 4],
    }
}

fn charger_slots() -> PackMachine {
    let charges = FILES
        .iter()
        .filter(|(id, _)| id.starts_with("ae2:charger/"))
        .flat_map(|(_, text)| {
            let json: Value = serde_json::from_str(text).unwrap();
            allowed(&json["ingredient"])
        })
        .collect();
    PackMachine {
        rules: Rules::Charger(charges),
        slots: vec![None; 1],
    }
}

fn orb() -> PackMachine {
    PackMachine {
        rules: Rules::Orb,
        slots: vec![None; 7],
    }
}

/// `InscriberBlockEntity.BaseFilter`: an item goes in only where some recipe could still use what is held.
fn could_use(rows: &[Row], held: [Option<&str>; 3]) -> bool {
    let has = |row: &Row, slot: usize, item: &str| {
        row.0[slot]
            .as_ref()
            .is_some_and(|s| s.iter().any(|i| i == item))
    };
    let [top, middle, bottom] = held;
    rows.iter().any(|row| {
        middle.is_none_or(|m| has(row, 1, m))
            && match (top, bottom) {
                (None, None) => true,
                (Some(p), None) | (None, Some(p)) => has(row, 0, p) || has(row, 2, p),
                (Some(a), Some(b)) => {
                    has(row, 0, a) && has(row, 2, b) || has(row, 2, a) && has(row, 0, b)
                }
            }
    })
}

impl PackMachine {
    pub(super) fn counts(&self) -> Counts {
        let mut counts = Counts::new();
        for (item, n) in self.slots.iter().flatten() {
            add(&mut counts, item, *n);
        }
        counts
    }

    /// The most of `item` automation may have in `slot`.
    fn limit(&self, slot: usize, item: &str) -> u32 {
        match &self.rules {
            Rules::Inscriber(rows) => {
                let mut held =
                    [0, 1, 2].map(|i| self.slots[i].as_ref().map(|(held, _)| held.as_str()));
                if slot > 2 {
                    return 0;
                }
                held[slot] = Some(item);
                if could_use(rows, held) { 64 } else { 0 }
            }
            Rules::Charger(charges) => u32::from(charges.iter().any(|c| c == item)),
            Rules::Orb => u32::from(slot != 0 && self.slots[0].is_none()),
        }
    }

    pub(super) fn insert(&mut self, item: &str, n: u32) -> u32 {
        let mut left = n;
        for slot in 0..self.slots.len() {
            let have = match &self.slots[slot] {
                Some((held, count)) if held == item => *count,
                Some(_) => continue,
                None => 0,
            };
            let k = left.min(self.limit(slot, item).saturating_sub(have));
            if k > 0 {
                self.slots[slot] = Some((item.to_owned(), have + k));
                left -= k;
            }
        }
        n - left
    }

    fn may_extract(&self, slot: usize, item: &str) -> bool {
        match &self.rules {
            Rules::Inscriber(_) => slot == 3,
            Rules::Charger(charges) => !charges.iter().any(|c| c == item),
            Rules::Orb => slot == 0,
        }
    }

    fn remove(&mut self, item: &str, n: u32, by_hand: bool) -> u32 {
        let mut got = 0;
        for slot in 0..self.slots.len() {
            let count = match &self.slots[slot] {
                Some((held, count))
                    if held == item && (by_hand || self.may_extract(slot, item)) =>
                {
                    *count
                }
                _ => continue,
            };
            let k = (n - got).min(count);
            got += k;
            self.slots[slot] = (count > k).then(|| (item.to_owned(), count - k));
        }
        got
    }

    pub(super) fn extract(&mut self, item: &str, n: u32) -> u32 {
        self.remove(item, n, false)
    }

    pub(super) fn hand_take(&mut self, item: &str, n: u32) -> u32 {
        self.remove(item, n, true)
    }

    /// What the machine does with power: one of each `used`, then `count` of `made` in its result slot.
    fn work(&mut self, used: &[&str], made: &str, count: u32) {
        let result = match self.rules {
            Rules::Inscriber(_) => 3,
            Rules::Charger(_) | Rules::Orb => 0,
        };
        for item in used {
            assert_eq!(
                self.remove(item, 1, true),
                1,
                "{item} is not in the machine"
            );
        }
        self.slots[result] = Some((made.to_owned(), count));
    }
}

/// A camp with one operator, `block` at `AT` behaving as `machine`, and `items` in storage.
fn bench(block: &str, machine: PackMachine, items: &[(&str, u32)]) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    m.machines.insert(AT, machine);
    for (item, n) in items {
        stock(&mut m, item, *n);
    }
    m.registry = Some(std::sync::Arc::new(registry()));
    run(&mut camp, &mut m, 1, |_, _| false);
    (m, camp)
}

fn setup() -> (Mock, Camp) {
    let items = [SILICON_PRESS, LOGIC_PRESS, SILICON, GOLD, REDSTONE].map(|item| (item, 1));
    bench("ae2:inscriber", inscriber(), &items)
}

fn charger(crystals: u32) -> (Mock, Camp) {
    bench("ae2:charger", charger_slots(), &[(CERTUS, crystals)])
}

fn holds(m: &Mock, items: &[&str]) -> bool {
    let inside = &m.containers[&AT];
    inside.len() == items.len() && items.iter().all(|i| inside.get(*i) == Some(&1))
}

fn process(m: &mut Mock, used: &[&str], made: &str, count: u32) {
    let machine = m.machines.get_mut(&AT).unwrap();
    machine.work(used, made, count);
    m.containers.insert(AT, machine.counts());
}

/// Runs until the machine is empty, no batch is left and storage holds each of `stored`.
fn comes_back(m: &mut Mock, camp: &mut Camp, stored: &[(&str, u32)]) {
    assert!(
        run(camp, m, 3000, |c, m| c.machine_runs.is_empty()
            && c.craft_jobs.is_empty()
            && m.containers[&AT].is_empty()
            && stored.iter().all(|(item, n)| in_stock(m, item) == *n)),
        "machine holds {:?}, storage {:?}",
        m.containers[&AT],
        m.containers[&STOCK]
    );
}

#[test]
fn pack_inscriber_recipes_make_a_processor_in_three_steps_with_a_press_swap() {
    let (mut m, mut camp) = setup();
    let recipes = registry();
    for id in ["silicon_print", "logic_processor_print"] {
        let id = format!("ae2:inscriber/{id}");
        camp.start_recipe_run(&m, &recipes, &id, 1).unwrap();
    }
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(
        m,
        &[SILICON_PRESS, SILICON]
    )));
    process(&mut m, &[SILICON], PRINTED_SILICON, 1);
    // The press comes out by hand: the machine gives automation only its output.
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(
        m,
        &[LOGIC_PRESS, GOLD]
    )));
    process(&mut m, &[GOLD], PRINTED_LOGIC, 1);
    comes_back(
        &mut m,
        &mut camp,
        &[
            (SILICON_PRESS, 1),
            (LOGIC_PRESS, 1),
            (PRINTED_SILICON, 1),
            (PRINTED_LOGIC, 1),
        ],
    );
    camp.start_recipe_run(&m, &recipes, "ae2:inscriber/logic_processor", 1)
        .unwrap();
    let loaded = [PRINTED_SILICON, REDSTONE, PRINTED_LOGIC];
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(m, &loaded)));
    process(&mut m, &loaded, PROCESSOR, 1);
    comes_back(&mut m, &mut camp, &[(PROCESSOR, 1)]);
}

#[test]
fn an_inscriber_step_without_its_press_is_missing() {
    let (mut m, mut camp) = setup();
    m.containers
        .values_mut()
        .for_each(|c| _ = c.remove(SILICON_PRESS));
    assert_eq!(
        camp.start_recipe_run(&m, &registry(), "ae2:inscriber/silicon_print", 1),
        Err(BatchError::Missing)
    );
}

#[test]
fn cancelling_an_inscriber_batch_brings_the_press_and_silicon_back() {
    let (mut m, mut camp) = setup();
    let id = camp
        .start_recipe_run(&m, &registry(), "ae2:inscriber/silicon_print", 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(
        m,
        &[SILICON_PRESS, SILICON]
    )));
    assert!(camp.cancel_machine_run(id));
    comes_back(&mut m, &mut camp, &[(SILICON_PRESS, 1), (SILICON, 1)]);
}

#[test]
fn a_dead_pack_inscriber_reports_no_power() {
    let (mut m, mut camp) = setup();
    camp.start_recipe_run(&m, &registry(), "ae2:inscriber/silicon_print", 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |c, _| c
        .rt
        .backoff
        .values()
        .any(|(_, r)| *r == Reason::NoPower)));
    assert!(holds(&m, &[SILICON_PRESS, SILICON]), "the batch stays in");
}

fn charges(m: &mut Mock, camp: &mut Camp, stored: u32) {
    assert!(run(camp, m, 3000, |_, m| holds(m, &[CERTUS])));
    process(m, &[CERTUS], CHARGED, 1);
    assert!(run(camp, m, 3000, |_, m| in_stock(m, CHARGED) == stored));
}

#[test]
fn a_colonist_charges_a_crystal_in_the_pack_charger() {
    let (mut m, mut camp) = charger(1);
    camp.start_recipe_run(&m, &registry(), CHARGER_RECIPE, 1)
        .unwrap();
    charges(&mut m, &mut camp, 1);
    comes_back(&mut m, &mut camp, &[(CHARGED, 1)]);
}

#[test]
fn a_craft_job_for_two_charged_crystals_loads_the_charger_one_at_a_time() {
    let (mut m, mut camp) = charger(2);
    camp.request_craft_job(&m, CHARGED, 2, Requester::Player(1))
        .unwrap();
    charges(&mut m, &mut camp, 1);
    charges(&mut m, &mut camp, 2);
    comes_back(&mut m, &mut camp, &[(CHARGED, 2), (CERTUS, 0)]);
}

#[test]
fn the_charger_takes_no_batch_of_two() {
    let (m, mut camp) = charger(2);
    assert_eq!(
        camp.start_recipe_run(&m, &registry(), CHARGER_RECIPE, 2),
        Err(BatchError::TooLarge)
    );
}

#[test]
fn cancelling_a_charge_takes_the_uncharged_crystal_back() {
    let (mut m, mut camp) = charger(1);
    let id = camp
        .start_recipe_run(&m, &registry(), CHARGER_RECIPE, 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(m, &[CERTUS])));
    assert!(camp.cancel_machine_run(id));
    comes_back(&mut m, &mut camp, &[(CERTUS, 1)]);
}

#[test]
fn a_colonist_energizes_steel_in_the_pack_orb() {
    let (mut m, mut camp) = bench("powah:energizing_orb", orb(), &[(IRON, 1), (GOLD, 1)]);
    camp.request_craft_job(&m, STEEL, 2, Requester::Player(1))
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(m, &[IRON, GOLD])));
    assert_eq!(m.apart, [(GOLD.to_owned(), 1), (IRON.to_owned(), 1)]);
    process(&mut m, &[IRON, GOLD], STEEL, 2);
    comes_back(&mut m, &mut camp, &[(STEEL, 2), (IRON, 0), (GOLD, 0)]);
}

#[test]
fn dry_ices_two_blocks_go_into_two_slots_of_the_orb() {
    let (mut m, mut camp) = bench("powah:energizing_orb", orb(), &[(BLUE_ICE, 2)]);
    camp.start_recipe_run(&m, &registry(), "powah:energizing/dry_ice", 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT]
        .get(BLUE_ICE)
        == Some(&2)));
    let ice = Some((BLUE_ICE.to_owned(), 1));
    assert_eq!(m.machines[&AT].slots[1..3], [ice.clone(), ice]);
    process(&mut m, &[BLUE_ICE, BLUE_ICE], DRY_ICE, 1);
    comes_back(&mut m, &mut camp, &[(DRY_ICE, 1)]);
}

#[test]
fn cancelling_an_orb_batch_brings_the_ingredients_back() {
    let (mut m, mut camp) = bench("powah:energizing_orb", orb(), &[(IRON, 1), (GOLD, 1)]);
    let id = camp
        .start_recipe_run(&m, &registry(), STEEL_RECIPE, 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| holds(m, &[IRON, GOLD])));
    assert!(camp.cancel_machine_run(id));
    comes_back(&mut m, &mut camp, &[(IRON, 1), (GOLD, 1)]);
}

#[test]
fn an_orb_without_energy_reports_no_power() {
    let (mut m, mut camp) = bench("powah:energizing_orb", orb(), &[(IRON, 1), (GOLD, 1)]);
    camp.start_recipe_run(&m, &registry(), STEEL_RECIPE, 1)
        .unwrap();
    assert!(run(&mut camp, &mut m, 3000, |c, _| c
        .rt
        .backoff
        .values()
        .any(|(_, r)| *r == Reason::NoPower)));
    assert!(holds(&m, &[IRON, GOLD]), "the batch stays in");
}

#[test]
fn an_in_world_transform_is_never_planned_as_a_machine() {
    let (m, mut camp) = charger(1);
    assert_eq!(
        camp.start_recipe_run(&m, &registry(), TRANSFORM_RECIPE, 1),
        Err(BatchError::NotAMachine)
    );
    assert!(
        camp.request_craft_job(&m, CERTUS, 2, Requester::Player(1))
            .is_err()
    );
    assert!(camp.craft_jobs.is_empty());
}

#[test]
fn the_packs_chests_and_drawers_are_colony_storage() {
    let tag: Value = serde_json::from_str(include_str!(
        "../../../data/foundry_settlements/tags/block/colony_storage.json"
    ))
    .unwrap();
    let listed: Vec<&str> = tag["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            assert_eq!(entry["required"], false, "a world may lack the mod");
            entry["id"].as_str().unwrap()
        })
        .collect();
    // Huts built with mod blocks put these where a chest or barrel stood.
    for block in crate::core::blueprint::MOD_BLOCKS
        .iter()
        .filter(|b| matches!(b.vanilla, "minecraft:chest" | "minecraft:barrel"))
    {
        assert!(listed.contains(&block.block), "{}", block.block);
    }
    // A compacting drawer is storage only because its three forms count as one stock.
    assert!(listed.contains(&"storagedrawers:compacting_drawers_3"));
    assert!(tag_ids(include_str!("../../../data/foundry_settlements/tags/block/shared_stock.json"))
        .contains(&"storagedrawers:compacting_drawers_3".to_owned()));
}

fn tag_ids(text: &str) -> Vec<String> {
    let tag: Value = serde_json::from_str(text).unwrap();
    tag["values"].as_array().unwrap().iter().map(|entry| entry["id"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_drawer_controller_in_a_stockpile_zone_is_not_stock_of_its_own() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let [drawer, controller, slave] = [[9, 64, 9], [11, 64, 11], [9, 64, 11]];
    let views = tag_ids(include_str!("../../../data/foundry_settlements/tags/block/stock_view.json"));
    for id in &views {
        m.block_tags.insert((id.clone(), crate::core::colony_chests::STOCK_VIEW.into()));
    }
    let blocks = [(drawer, "storagedrawers:oak_full_drawers_1"), (controller, "storagedrawers:controller"), (slave, "storagedrawers:controller_slave")];
    for (p, id) in blocks {
        m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
        m.containers.insert(p, [(IRON.to_owned(), 5)].into_iter().collect());
    }
    camp.scan(&m);
    assert!(camp.rt.stockpiles.contains(&drawer), "the drawer itself is still used");
    assert!(!camp.rt.stockpiles.contains(&controller) && !camp.rt.stockpiles.contains(&slave));
    assert_eq!(camp.stock(&m, IRON), 5, "one drawer's items, not three views of them");
}
