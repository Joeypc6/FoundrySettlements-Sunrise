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

#[test]
fn a_mold_shared_by_two_machine_steps_is_held_once_and_returned() {
    const PRESS: Pos = [-5, 64, 5];
    const MOLD: &str = "test:mold";
    let (mut m, mut camp) = setup(1);
    camp.colonists[0].priorities.set(Work::Operate, 1);
    m.blocks.insert(
        PRESS,
        BlockView::Block {
            id: "ae2:inscriber".into(),
            mature: false,
        },
    );
    m.containers.insert(PRESS, Counts::new());
    let press = |id: &str, input: &str, output: &str| {
        let mut r = recipe(id, &[(input, 1), (MOLD, 1)], output);
        r.kind = "ae2:inscriber".into();
        r.station = Some(BlockId("ae2:inscriber".into()));
        r.inputs.as_mut().unwrap()[1].consumption = Consumption::Reusable;
        r
    };
    let graph = RecipeGraph {
        generation: 1,
        recipes: vec![
            press("test:d", "test:ore", "test:cast"),
            press("test:e", "test:cast", "test:rod"),
        ],
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    stock(&mut m, MOLD, 1);
    camp.request_craft_job(&m, "test:rod", 1, Requester::Player(1))
        .unwrap();
    assert_eq!(camp.craft_jobs[0].held.get(MOLD), Some(&1));
    assert_eq!(camp.stock(&m, MOLD), 0);
    for (input, output) in [("test:ore", "test:cast"), ("test:cast", "test:rod")] {
        assert!(run(&mut camp, &mut m, 3000, |_, m| {
            let inside = &m.containers[&PRESS];
            inside.get(input) == Some(&1) && inside.get(MOLD) == Some(&1)
        }));
        let inside = m.containers.get_mut(&PRESS).unwrap();
        inside.remove(input);
        add(inside, output, 1);
        // The cast is also the next step's input: wait until it has left the machine.
        if output == "test:cast" {
            assert!(run(&mut camp, &mut m, 3000, |c, _| c.craft_jobs[0].steps
                [0]
            .done));
        }
    }
    assert!(run(&mut camp, &mut m, 3000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, "test:rod") == 1
        && in_stock(m, MOLD) == 1));
    assert_eq!(camp.stock(&m, MOLD), 1);
}
