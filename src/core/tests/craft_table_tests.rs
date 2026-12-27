//! #706: machines added by a row of `foundry_machines`.

use super::*;
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::machines::Machines;
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];
const CLAY: &str = "test:clay";
const BRICK: &str = "test:brick";
const KILN: &str =
    r#"[{"block": "test:kiln", "recipe": "test:firing", "input": [3], "output": [4]}]"#;

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(kind: &str, station: &str) -> GraphRecipe {
    GraphRecipe {
        id: "test:brick".into(),
        kind: kind.into(),
        inputs: Some(vec![Input {
            ingredient: exact(CLAY),
            amount: Some(1),
            consumption: Consumption::Consumed,
        }]),
        outputs: Some(vec![Output {
            ingredient: exact(BRICK),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId(station.into())),
        time_ticks: Some(200),
        energy: None,
    }
}

fn setup(block: &str, made: GraphRecipe, pack: Option<&str>) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for work in [Work::Operate, Work::Craft, Work::Smith] {
        camp.colonists[0].priorities.set(work, 1);
    }
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: block.into(),
            mature: false,
        },
    );
    m.containers.insert(AT, Counts::new());
    stock(&mut m, CLAY, 1);
    stock(&mut m, "minecraft:coal", 1);
    let graph = RecipeGraph {
        generation: 1,
        recipes: vec![made],
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    let mut registry = RecipeRegistry::new(graph, tags).unwrap();
    if let Some(json) = pack {
        let mut table = (**Machines::builtin()).clone();
        table.insert_json(json).unwrap();
        registry.set_machines(std::sync::Arc::new(table));
    }
    m.registry = Some(std::sync::Arc::new(registry));
    camp.scan(&m);
    (m, camp)
}

fn order(camp: &mut Camp, m: &Mock) -> Result<u32, CraftError> {
    camp.request_craft_job(m, BRICK, 1, Requester::Player(1))
}

#[test]
fn a_packs_row_makes_its_block_a_machine_loaded_by_its_slots() {
    let made = || recipe("test:firing", "test:kiln");
    let (m, mut camp) = setup("test:kiln", made(), None);
    assert!(order(&mut camp, &m).is_err(), "no row, no machine");
    let (mut m, mut camp) = setup("test:kiln", made(), Some(KILN));
    order(&mut camp, &m).unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT]
        .contains_key(CLAY)));
    assert_eq!(m.slot_puts, [(CLAY.to_owned(), vec![3])]);
    m.containers
        .insert(AT, Counts::from([(BRICK.to_owned(), 1)]));
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, BRICK) == 1));
}

#[test]
fn a_shipped_row_lets_an_iron_furnace_take_smelting_orders() {
    let made = recipe("minecraft:smelting", "minecraft:furnace");
    let (mut m, mut camp) = setup("ironfurnaces:iron_furnace", made, None);
    order(&mut camp, &m).unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m.containers[&AT]
        .contains_key(CLAY)));
    assert_eq!(
        m.slot_puts,
        [
            ("minecraft:coal".to_owned(), vec![1]),
            (CLAY.to_owned(), vec![0])
        ]
    );
}

#[test]
fn a_soul_campfire_cooks_campfire_orders() {
    let made = recipe("minecraft:campfire_cooking", "minecraft:campfire");
    let (mut m, mut camp) = setup("minecraft:soul_campfire", made, None);
    order(&mut camp, &m).unwrap();
    assert!(run(&mut camp, &mut m, 3000, |_, m| m
        .campfires
        .get(&AT)
        .is_some_and(|f| f.len() == 1)));
}
