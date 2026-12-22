use super::*;
use crate::core::craft_permission::Answer;
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const TABLE: Pos = [-5, 64, -5];

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(id: &str, inputs: &[(&str, u64)], output: &str) -> GraphRecipe {
    GraphRecipe {
        id: id.into(),
        kind: "minecraft:crafting".into(),
        inputs: Some(
            inputs
                .iter()
                .map(|(i, n)| Input {
                    ingredient: exact(i),
                    amount: Some(*n),
                    consumption: Consumption::Consumed,
                })
                .collect(),
        ),
        outputs: Some(vec![Output {
            ingredient: exact(output),
            amount: Some(1),
            chance: Some(1.0),
        }]),
        station: Some(BlockId("minecraft:crafting_table".into())),
        time_ticks: Some(10),
        energy: None,
    }
}

fn setup(colonists: usize) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(colonists, &mut m);
    for c in &mut camp.colonists {
        c.priorities.set(Work::Craft, 1);
    }
    m.blocks.insert(
        TABLE,
        BlockView::Block {
            id: "minecraft:crafting_table".into(),
            mature: false,
        },
    );
    let recipes = vec![
        recipe("test:a", &[("test:ore", 1)], "test:plate"),
        recipe("test:b", &[("test:wire_raw", 1)], "test:wire"),
        recipe(
            "test:c",
            &[("test:plate", 1), ("test:wire", 1)],
            "test:gear",
        ),
    ];
    let graph = RecipeGraph {
        generation: 1,
        recipes,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    stock(&mut m, "test:ore", 1);
    stock(&mut m, "test:wire_raw", 1);
    camp.scan(&m);
    (m, camp)
}

fn allow(camp: &mut Camp) {
    for item in ["test:plate", "test:wire", "test:gear"] {
        camp.answer_craft(item, Some(Answer::Allowed));
    }
}

#[test]
fn permission_is_asked_once_and_materials_are_held_then_released() {
    let (m, mut camp) = setup(1);
    let ask = camp.request_craft_job(&m, "test:gear", 1, Requester::Build);
    assert!(matches!(ask, Err(CraftError::NeedsPermission(_))));
    allow(&mut camp);
    let id = camp
        .request_craft_job(&m, "test:gear", 1, Requester::Build)
        .unwrap();
    assert_eq!(camp.stock(&m, "test:ore"), 0, "held for the job");
    assert!(camp.cancel_craft_job(id));
    assert_eq!(camp.stock(&m, "test:ore"), 1);
}

#[test]
fn a_revoked_permission_cancels_the_colonys_job_but_not_a_players() {
    let (m, mut camp) = setup(1);
    allow(&mut camp);
    camp.request_craft_job(&m, "test:gear", 1, Requester::Build)
        .unwrap();
    camp.answer_craft("test:plate", None);
    assert!(camp.craft_jobs.is_empty());
    camp.request_craft_job(&m, "test:gear", 1, Requester::Player(1))
        .unwrap();
    camp.answer_craft("test:plate", Some(Answer::Refused));
    assert_eq!(camp.craft_jobs.len(), 1);
}

#[test]
fn two_colonists_share_a_tree() {
    let (mut m, mut camp) = setup(2);
    camp.request_craft_job(&m, "test:gear", 1, Requester::Player(1))
        .unwrap();
    assert!(run(&mut camp, &mut m, 4000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:gear") == 1));
    assert_eq!(total(&m, "test:ore") + total(&m, "test:plate"), 0);
}
