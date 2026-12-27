//! #706: craft orders at a smithing table and a campfire, and what potion orders have crafted for them.

use super::*;
use crate::core::arcana_orders::{BOTTLE, POWDER, SUPPLY};
use crate::core::recipes::jobs::{CraftError, Requester};
use crate::core::recipes::{
    BlockId, Consumption, Ingredient, Input, Metadata, Output, Recipe as GraphRecipe, RecipeGraph,
    RecipeRegistry, TagSnapshot,
};

const AT: Pos = [-5, 64, -5];
const BEEF: &str = "minecraft:beef";
const STEAK: &str = "minecraft:cooked_beef";
const TEMPLATE: &str = "minecraft:netherite_upgrade_smithing_template";
const SWORD: &str = "minecraft:diamond_sword";
const INGOT: &str = "minecraft:netherite_ingot";
const UPGRADED: &str = "minecraft:netherite_sword";

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(kind: &str, station: &str, inputs: &[&str], (output, count): (&str, u64)) -> GraphRecipe {
    GraphRecipe {
        id: format!("test:{output}"),
        kind: kind.into(),
        inputs: Some(
            inputs
                .iter()
                .map(|i| Input {
                    ingredient: exact(i),
                    amount: Some(1),
                    consumption: Consumption::Consumed,
                })
                .collect(),
        ),
        outputs: Some(vec![Output {
            ingredient: exact(output),
            amount: Some(count),
            chance: Some(1.0),
        }]),
        station: Some(BlockId(station.into())),
        time_ticks: Some(600),
        energy: None,
    }
}

fn steak() -> GraphRecipe {
    let fire = "minecraft:campfire";
    recipe("minecraft:campfire_cooking", fire, &[BEEF], (STEAK, 1))
}

fn upgrade() -> GraphRecipe {
    let table = "minecraft:smithing_table";
    recipe(
        "minecraft:smithing",
        table,
        &[TEMPLATE, SWORD, INGOT],
        (UPGRADED, 1),
    )
}

fn setup(station: &str, made: Vec<GraphRecipe>, stocked: &[(&str, u32)]) -> (Mock, Camp) {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    for work in [Work::Operate, Work::Craft, Work::Smith] {
        camp.colonists[0].priorities.set(work, 1);
    }
    m.blocks.insert(
        AT,
        BlockView::Block {
            id: station.into(),
            mature: false,
        },
    );
    for (item, n) in stocked {
        stock(&mut m, item, *n);
    }
    let graph = RecipeGraph {
        generation: 1,
        recipes: made,
        diagnostics: Vec::new(),
    };
    let tags = TagSnapshot::new(1, Default::default(), Default::default());
    m.registry = RecipeRegistry::new(graph, tags)
        .ok()
        .map(std::sync::Arc::new);
    camp.scan(&m);
    (m, camp)
}

fn order(camp: &mut Camp, m: &Mock, item: &str, n: u32) -> Result<u32, CraftError> {
    camp.request_craft_job(m, item, n, Requester::Player(1))
}

fn on_fire(m: &Mock) -> usize {
    m.campfires.get(&AT).map_or(0, Vec::len)
}

/// Everything on the fire is done: it pops off beside it.
fn pop(m: &mut Mock) {
    for _ in m.campfires.remove(&AT).unwrap_or_default() {
        let handle = 900 + m.loose.len() as u64;
        m.loose.push(Loose {
            handle,
            item: STEAK.into(),
            count: 1,
            pos: [f64::from(AT[0]) + 0.5, 64.5, f64::from(AT[2]) + 0.5],
        });
    }
}

#[test]
fn a_campfire_cooks_four_at_a_time_and_the_food_is_stored() {
    let (mut m, mut camp) = setup("minecraft:campfire", vec![steak()], &[(BEEF, 6)]);
    order(&mut camp, &m, STEAK, 6).unwrap();
    assert!(run(&mut camp, &mut m, 6000, |_, m| on_fire(m) == 4));
    assert_eq!(in_stock(&m, BEEF), 2, "the rest waits for the fire");
    pop(&mut m);
    assert!(run(&mut camp, &mut m, 6000, |_, m| on_fire(m) == 2));
    pop(&mut m);
    // The cook packs a few as meals on the way: all six exist, stored or carried.
    assert!(run(&mut camp, &mut m, 6000, |c, m| {
        let carried: u32 = m.cargo.values().filter_map(|c| c.get(STEAK)).sum();
        c.craft_jobs.is_empty() && c.machine_runs.is_empty() && in_stock(m, STEAK) + carried == 6
    }));
}

#[test]
fn an_unlit_campfire_is_no_workplace() {
    let (mut m, mut camp) = setup("minecraft:campfire", vec![steak()], &[(BEEF, 1)]);
    m.props.insert((AT, "lit".into()), "false".into());
    assert_eq!(order(&mut camp, &m, STEAK, 1), Err(CraftError::NoPlan));
}

#[test]
fn a_netherite_upgrade_uses_up_the_template_at_the_smithing_table() {
    let stocked = [(TEMPLATE, 1), (SWORD, 1), (INGOT, 1)];
    let (mut m, mut camp) = setup("minecraft:smithing_table", vec![upgrade()], &stocked);
    order(&mut camp, &m, UPGRADED, 1).unwrap();
    assert!(run(&mut camp, &mut m, 6000, |c, m| c.craft_jobs.is_empty()
        && in_stock(m, UPGRADED) == 1));
    for used in [TEMPLATE, SWORD, INGOT] {
        assert_eq!(total(&m, used), 0, "{used}");
    }
}

/// A stand with water, and recipes making glass bottles at a table beside it.
fn brewing(stocked: &[(&str, u32)]) -> (Mock, Camp) {
    let glass = "minecraft:glass";
    let table = "minecraft:crafting_table";
    let bottles = recipe(
        "minecraft:crafting",
        table,
        &[glass, glass, glass],
        (BOTTLE, 3),
    );
    let powder = recipe(
        "minecraft:crafting",
        table,
        &["minecraft:blaze_rod"],
        (POWDER, 2),
    );
    let (mut m, mut camp) = setup(table, vec![bottles, powder], stocked);
    for (at, id) in [
        ([7, 64, 9], "minecraft:brewing_stand"),
        ([8, 64, 9], "minecraft:water"),
    ] {
        m.blocks.insert(
            at,
            BlockView::Block {
                id: id.into(),
                mature: false,
            },
        );
    }
    camp.scan(&m);
    (m, camp)
}

fn supplies(camp: &Camp) -> Vec<(&str, u32)> {
    camp.craft_jobs
        .iter()
        .filter(|j| j.requester == SUPPLY)
        .map(|j| (j.item.as_str(), j.count))
        .collect()
}

#[test]
fn a_potion_order_has_its_bottles_and_powder_crafted_until_it_is_cancelled() {
    let (m, mut camp) = brewing(&[("minecraft:glass", 6), ("minecraft:blaze_rod", 1)]);
    camp.order_brew("healing", 2);
    camp.request_brew_supplies(&m);
    assert_eq!(supplies(&camp), [(BOTTLE, 6), (POWDER, 1)]);
    camp.cancel_brew("healing", 2);
    assert!(supplies(&camp).is_empty());
}

#[test]
fn a_potion_order_says_which_raw_material_keeps_its_bottles() {
    let (m, mut camp) = brewing(&[("minecraft:blaze_powder", 1)]);
    camp.order_brew("healing", 1);
    camp.request_brew_supplies(&m);
    assert!(supplies(&camp).is_empty());
    assert_eq!(
        camp.rt.brew_short,
        [(
            BOTTLE.to_owned(),
            CraftError::Missing(vec![("minecraft:glass".into(), 3)])
        )]
    );
}
