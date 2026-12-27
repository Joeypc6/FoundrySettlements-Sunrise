use super::*;
use crate::core::recipes::{Input, Output, Recipe, RecipeGraph, TagSnapshot};
use std::collections::HashMap;

fn item(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.into(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

fn recipe(id: &str, input: Ingredient, output: Ingredient) -> Recipe {
    Recipe {
        id: id.into(),
        kind: "minecraft:smelting".into(),
        station: Some(BlockId("minecraft:furnace".into())),
        time_ticks: Some(1),
        energy: Some(0),
        inputs: Some(vec![Input {
            ingredient: input,
            amount: Some(1),
            consumption: Consumption::Consumed,
        }]),
        outputs: Some(vec![Output {
            ingredient: output,
            amount: Some(1),
            chance: Some(1.0),
        }]),
    }
}

fn registry(recipes: Vec<Recipe>, tags: HashMap<String, TagMembership>) -> RecipeRegistry {
    RecipeRegistry::new(
        RecipeGraph {
            generation: 1,
            recipes,
            diagnostics: vec![],
        },
        TagSnapshot::new(1, tags, HashMap::new()),
    )
    .unwrap()
}

fn station() -> Vec<Machine> {
    vec![Machine {
        id: "machine-1".into(),
        kind: BlockId("minecraft:furnace".into()),
    }]
}

fn two_furnaces() -> Vec<Machine> {
    let mut machines = station();
    machines.push(Machine {
        id: "machine-2".into(),
        kind: machines[0].kind.clone(),
    });
    machines
}
fn stack(id: &str, amount: u64) -> Stack {
    Stack {
        ingredient: item(id),
        amount,
    }
}

fn gather(id: &str, item_id: &str, amount: u64) -> Gatherable {
    Gatherable {
        id: id.into(),
        stack: stack(item_id, amount),
        eligible: Some(true),
    }
}

#[test]
fn a_stocked_recipe_is_tried_before_a_deep_dead_one() {
    // "a_uncraft" sorts first and has more dead branches than the search can walk.
    let mut recipes = vec![
        recipe("a_uncraft", item("p"), item("gear")),
        recipe("b_direct", item("ore"), item("gear")),
    ];
    for i in 0..70 {
        for (input, output) in [("q", "p"), ("none", "q")] {
            let mut r = recipe(&format!("{output}{i:02}"), item(input), item(output));
            r.energy = Some(i);
            recipes.push(r);
        }
    }
    let r = registry(recipes, HashMap::new());
    let p = plan(Some(&r), 1, item("gear"), 1, &[stack("ore", 1)], &station()).unwrap();
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].recipe_id, "b_direct");
}

#[test]
fn large_single_lot_does_not_exhaust_search_budget() {
    let mut make = recipe("make", item("ore"), item("gear"));
    make.inputs.as_mut().unwrap()[0].amount = Some(4096);
    let r = registry(vec![make], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("gear"),
        1,
        &[stack("ore", 4096)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].allocations[0].stack.amount, 4096);
}

#[test]
fn opaque_recipe_does_not_defeat_bulk_lot_pruning_or_hide_coverage() {
    let mut make = recipe("make", item("ore"), item("gear"));
    make.inputs.as_mut().unwrap()[0].amount = Some(4096);
    let mut opaque = recipe("smithing", item("unrelated"), item("unknown"));
    opaque.kind = "minecraft:smithing".into();
    opaque.outputs = None;
    let r = registry(vec![make, opaque], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("gear"),
        1,
        &[stack("ore", 4096)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].allocations[0].stack.amount, 4096);
    assert_eq!(
        plan(Some(&r), 1, item("missing"), 1, &[], &station()),
        Err(Blocker::UnknownSemantics)
    );
}

#[test]
fn split_continuations_have_a_bounded_call_stack_and_typed_failure() {
    let a = recipe("a", item("y"), item("x"));
    let mut b = recipe("b", item("y"), item("x"));
    b.energy = Some(1);
    let dep = recipe("dep", item("z"), item("y"));
    let r = registry(vec![a, b, dep], HashMap::new());
    let mut path = Vec::new();
    for remaining in (1..=200).rev() {
        path.extend([0, remaining - 1, 0, 0]);
    }
    let mut search = Search {
        deadline: None,
        path,
        widths: Vec::new(),
        trace: Vec::new(),
        partial: None,
        capture_partial: false,
        frames: 0,
        work: 0,
        exhausted: false,
        producers: Producers::default(),
    };
    let mut state = State {
        lots: vec![Lot {
            stack: stack("z", 200),
            source: Source::Stock(0),
        }],
        steps: vec![],
        reusable: vec![],
        known_ticks: 0,
        untimed_runs: BTreeMap::new(),
        next_allocation: 0,
        used_gather: false,
    };
    assert_eq!(
        satisfy(
            &r,
            &mut state,
            &station(),
            &item("x"),
            200,
            &mut Vec::new(),
            &mut search
        ),
        Err(Blocker::SearchLimit)
    );
    assert!(!search.exhausted);
    assert!((MAX_SEARCH_FRAMES..=3 * MAX_SEARCH_FRAMES).contains(&search.work));
    assert_eq!(search.frames, 0);
}

#[test]
fn twenty_two_step_dependency_chain_remains_feasible() {
    let recipes = (0..22)
        .map(|i| {
            recipe(
                &format!("r{i:02}"),
                item(&format!("i{i}")),
                item(&format!("i{}", i + 1)),
            )
        })
        .collect();
    let r = registry(recipes, HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("i22"),
        1,
        &[stack("i0", 1)],
        &two_furnaces(),
    )
    .unwrap();
    assert_eq!(p.steps.len(), 22);
    assert!(p.search_complete);
    assert!(p.steps.iter().all(|step| step.machine.id == "machine-1"));
}

#[test]
fn equivalent_stew_producers_use_one_batch_on_the_faster_station() {
    let soybean = item("foundry_settlements:soybean");
    let stew = item("foundry_settlements:soybean_stew");
    let mut smelt = recipe("soybean_stew_smelting", soybean.clone(), stew.clone());
    smelt.time_ticks = Some(200);
    let mut smoke = recipe("soybean_stew_smoking", soybean.clone(), stew.clone());
    smoke.kind = "minecraft:smoking".into();
    smoke.station = Some(BlockId("minecraft:smoker".into()));
    smoke.time_ticks = Some(100);
    let mut machines = station();
    machines.push(Machine {
        id: "smoker".into(),
        kind: smoke.station.clone().unwrap(),
    });
    let r = registry(vec![smelt, smoke], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        stew,
        8,
        &[Stack {
            ingredient: soybean,
            amount: 8,
        }],
        &machines,
    )
    .unwrap();
    assert!(p.search_complete);
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].machine.id, "smoker");
    assert_eq!(p.steps[0].runs, 8);
}

#[test]
fn feasible_result_survives_a_bounded_search() {
    let a = recipe("a", item("ore_a"), item("part"));
    let b = recipe("b", item("ore_b"), item("part"));
    let r = registry(vec![a, b], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("part"),
        32,
        &[stack("ore_a", 32), stack("ore_b", 32)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].runs, 32);
    assert!(!p.search_complete);
    assert!(p.operations(Some(&r)).is_ok());
}

#[test]
fn decoded_inscriber_reserves_one_press_for_three_runs() {
    let id = "ae2:printed_engineering_processor";
    let decoded = crate::core::recipes::mod_decode::decode(
        "ae2:inscriber",
        &serde_json::json!({
            "type": "ae2:inscriber",
            "ingredients": {"middle": "#c:diamonds", "top": "ae2:engineering_processor_press"},
            "mode": "inscribe",
            "result": {"id": id}
        }),
    )
    .unwrap();
    let machine = Machine {
        id: "inscriber".into(),
        kind: decoded.station.clone().unwrap(),
    };
    let r = registry(
        vec![Recipe {
            id: "ae2:engineering_processor_print".into(),
            kind: "ae2:inscriber".into(),
            inputs: Some(decoded.inputs),
            outputs: Some(decoded.outputs),
            station: decoded.station,
            time_ticks: decoded.time_ticks,
            energy: decoded.energy,
        }],
        HashMap::from([(
            "c:diamonds".into(),
            TagMembership::Members(vec!["minecraft:diamond".into()]),
        )]),
    );
    let stock = [
        stack("ae2:engineering_processor_press", 1),
        stack("minecraft:diamond", 3),
    ];
    let target = Ingredient::Item {
        id: id.into(),
        metadata: Metadata::IdOnly,
    };
    let p = plan(
        Some(&r),
        1,
        target.clone(),
        3,
        &stock,
        std::slice::from_ref(&machine),
    )
    .unwrap();
    assert_eq!(p.steps[0].runs, 3);
    assert_eq!(p.steps[0].allocations[0].reserved_amount, 1);
    assert!(p.steps[0].allocations[0].reusable);
    assert_eq!(p.steps[0].allocations[1].reserved_amount, 3);
    assert!(matches!(
        p.operations(Some(&r)).unwrap()[2].kind,
        OperationKind::MachineRun { step: 0 }
    ));
    for exact_requirement in [
        item(id),
        Ingredient::Difference {
            base: Box::new(target),
            excluded: Box::new(item(id)),
        },
    ] {
        assert!(
            plan(
                Some(&r),
                1,
                exact_requirement,
                3,
                &stock,
                std::slice::from_ref(&machine)
            )
            .is_err()
        );
    }
}

#[test]
fn repeated_plank_slots_batch_runs_and_preserve_reservations() {
    let mut planks = recipe("acacia_planks", item("acacia_log"), item("acacia_planks"));
    planks.outputs.as_mut().unwrap()[0].amount = Some(4);
    let plank_tag = Ingredient::ItemTag("planks".into());
    let mut trough = recipe("feed_trough", plank_tag, item("feed_trough"));
    trough.inputs = Some(vec![trough.inputs.as_ref().unwrap()[0].clone(); 5]);
    for r in [&mut planks, &mut trough] {
        r.kind = "minecraft:crafting".into();
        r.station = Some(BlockId("minecraft:crafting_table".into()));
        r.time_ticks = None;
    }
    let r = registry(
        vec![planks, trough],
        HashMap::from([(
            "planks".into(),
            TagMembership::Members(vec!["acacia_planks".into()]),
        )]),
    );
    let machines = [Machine {
        id: "table".into(),
        kind: BlockId("minecraft:crafting_table".into()),
    }];
    let p = plan(
        Some(&r),
        1,
        item("feed_trough"),
        1,
        &[stack("acacia_log", 2)],
        &machines,
    )
    .unwrap();
    assert_eq!(p.steps.len(), 2);
    assert_eq!(p.steps[0].runs, 2);
    assert_eq!(p.steps[0].allocations[0].reserved_amount, 2);
    assert_eq!(p.steps[1].allocations[0].reserved_amount, 5);
    assert_eq!(p.steps[1].allocations[0].source, Source::Step(0));
}

#[test]
fn known_empty_tags_are_nonmatches_in_compound_requirements() {
    let r = registry(
        vec![],
        HashMap::from([("empty".into(), TagMembership::Members(vec![]))]),
    );
    let empty = Ingredient::ItemTag("empty".into());
    let stock = [stack("oak", 1)];
    for requirement in [
        Ingredient::AnyOf(vec![empty.clone(), item("oak")]),
        Ingredient::Difference {
            base: Box::new(item("oak")),
            excluded: Box::new(empty.clone()),
        },
    ] {
        assert!(plan(Some(&r), 1, requirement, 1, &stock, &[]).is_ok());
    }
    assert_eq!(
        plan(Some(&r), 1, empty, 1, &stock, &[]),
        Err(Blocker::EmptyCandidates)
    );
}

#[test]
fn shared_untimed_recipe_preserves_known_duration_order() {
    let mut slow = recipe("a_slow", item("ore_a"), item("part"));
    slow.time_ticks = Some(200);
    let mut fast = recipe("b_fast", item("ore_b"), item("part"));
    fast.time_ticks = Some(100);
    let mut craft = recipe("craft", item("part"), item("finished"));
    craft.kind = "minecraft:crafting".into();
    craft.station = Some(BlockId("minecraft:crafting_table".into()));
    craft.time_ticks = None;
    let mut machines = station();
    machines.push(Machine {
        id: "table".into(),
        kind: craft.station.clone().unwrap(),
    });
    let r = registry(vec![slow, fast, craft], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("finished"),
        1,
        &[stack("ore_a", 1), stack("ore_b", 1)],
        &machines,
    )
    .unwrap();
    assert_eq!(p.steps[0].recipe_id, "b_fast");
}

#[test]
fn lot_pruning_keeps_alternatives_needed_by_later_inputs() {
    let mut make = recipe(
        "make",
        Ingredient::AnyOf(vec![item("a"), item("b")]),
        item("x"),
    );
    make.inputs.as_mut().unwrap().push(Input {
        ingredient: item("a"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(vec![make], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("x"),
        1,
        &[stack("a", 1), stack("b", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(
        p.steps[0]
            .allocations
            .iter()
            .map(|a| &a.source)
            .collect::<Vec<_>>(),
        vec![&Source::Stock(1), &Source::Stock(0)]
    );
}

#[test]
fn requirement_can_combine_distinct_producers_without_double_spending() {
    let r = registry(
        vec![
            recipe("a", item("a"), item("x")),
            recipe("b", item("b"), item("x")),
        ],
        HashMap::new(),
    );
    let p = plan(
        Some(&r),
        1,
        item("x"),
        2,
        &[stack("a", 1), stack("b", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps.len(), 2);
    assert_eq!(
        p.steps
            .iter()
            .map(|s| s.recipe_id.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    assert_eq!(
        p.tree
            .allocations
            .iter()
            .map(|a| a.stack.amount)
            .sum::<u64>(),
        2
    );
    assert!(
        plan(
            Some(&r),
            1,
            item("x"),
            3,
            &[stack("a", 1), stack("b", 1)],
            &station()
        )
        .is_err()
    );
}

#[test]
fn reusable_reservation_has_exact_ordered_step_uses() {
    let mut first = recipe("first", item("a"), item("p"));
    let mut second = recipe("second", item("b"), item("q"));
    for (r, amount) in [(&mut first, 2), (&mut second, 1)] {
        r.inputs.as_mut().unwrap().push(Input {
            ingredient: item("tool"),
            amount: Some(amount),
            consumption: Consumption::Reusable,
        });
    }
    let mut finish = recipe("finish", item("p"), item("x"));
    finish.inputs.as_mut().unwrap().push(Input {
        ingredient: item("q"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(vec![first, second, finish], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("x"),
        1,
        &[stack("a", 1), stack("b", 1), stack("tool", 2)],
        &station(),
    )
    .unwrap();
    let first_use = p.steps[0].allocations.iter().find(|a| a.reusable).unwrap();
    let second_use = p.steps[1].allocations.iter().find(|a| a.reusable).unwrap();
    assert_eq!(
        (
            first_use.stack.amount,
            second_use.stack.amount,
            second_use.reserved_amount
        ),
        (2, 1, 2)
    );
    assert_eq!(first_use.id, second_use.id);
    assert!(p.steps[1].prerequisites.contains(&0));
    p.operations(Some(&r)).unwrap();
}

#[test]
fn blocked_preview_retains_path_to_local_leaf_blocker() {
    let r = registry(
        vec![
            recipe("one", item("missing"), item("a")),
            recipe("two", item("a"), item("b")),
            recipe("three", item("b"), item("x")),
        ],
        HashMap::new(),
    );
    let budget = Duration::from_secs(60);
    let Preview::Blocked(tree) = preview(Some(&r), 1, item("x"), 1, &[], &[], &station(), budget) else {
        panic!("expected diagnostic tree")
    };
    let mut node = tree.root();
    for expected in ["x", "b", "a"] {
        assert_eq!(node.requirement(), &item(expected));
        assert_eq!(node.blocker(), None);
        node = &node.children()[0];
    }
    assert_eq!(node.requirement(), &item("missing"));
    assert_eq!(
        node.blocker(),
        Some(&Blocker::NoKnownProducer(item("missing")))
    );
}

#[test]
fn a_preview_out_of_time_reports_the_search_limit() {
    let r = registry(vec![recipe("one", item("a"), item("x"))], HashMap::new());
    let Preview::Blocked(tree) = preview(Some(&r), 1, item("x"), 1, &[], &[], &station(), Duration::ZERO) else {
        panic!("expected a search limit")
    };
    assert_eq!(tree.root().blocker(), Some(&Blocker::SearchLimit));
}

#[test]
fn gather_supply_supports_chain_and_emits_gather_operation() {
    let r = registry(
        vec![recipe("make", item("ore"), item("gear"))],
        HashMap::new(),
    );
    let p = plan_with_gatherables(
        Some(&r),
        1,
        item("gear"),
        1,
        &[],
        &[gather("vein", "ore", 1)],
        &station(),
    )
    .unwrap();
    let operations = p.operations(Some(&r)).unwrap();
    assert!(
        matches!(&operations[0].kind, OperationKind::Gather(a) if a.source == Source::Gather("vein".into()))
    );
    assert_eq!(operations[1].prerequisites, vec![0]);
}

#[test]
fn stock_is_preferred_over_gatherable_supply() {
    let r = registry(
        vec![recipe("make", item("ore"), item("gear"))],
        HashMap::new(),
    );
    let p = plan_with_gatherables(
        Some(&r),
        1,
        item("gear"),
        1,
        &[stack("ore", 1)],
        &[gather("wild", "gear", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].recipe_id, "make");
    assert!(
        p.operations(Some(&r))
            .unwrap()
            .iter()
            .all(|o| !matches!(o.kind, OperationKind::Gather(_)))
    );
}

#[test]
fn gathering_plans_prefer_fewer_steps_over_fewer_gathered_units() {
    let mut direct = recipe("direct", item("ore"), item("gear"));
    direct.inputs.as_mut().unwrap()[0].amount = Some(2);
    let r = registry(
        vec![
            direct,
            recipe("part", item("ore"), item("part")),
            recipe("finish", item("part"), item("gear")),
        ],
        HashMap::new(),
    );
    let p = plan_with_gatherables(
        Some(&r),
        1,
        item("gear"),
        1,
        &[],
        &[gather("vein", "ore", 2)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].recipe_id, "direct");
}

#[test]
fn unavailable_unknown_and_competing_gather_supply_are_blocked() {
    let mut r = recipe("make", item("ore"), item("gear"));
    r.inputs.as_mut().unwrap().push(Input {
        ingredient: item("ore"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(vec![r], HashMap::new());
    assert!(
        plan_with_gatherables(
            Some(&r),
            1,
            item("gear"),
            1,
            &[],
            &[gather("vein", "ore", 1)],
            &station()
        )
        .is_err()
    );
    let mut unknown = gather("vein", "ore", 2);
    unknown.eligible = None;
    assert_eq!(
        plan_with_gatherables(Some(&r), 1, item("gear"), 1, &[], &[unknown], &station()),
        Err(Blocker::UnknownSemantics)
    );
    let mut unreachable = gather("vein", "ore", 2);
    unreachable.eligible = Some(false);
    assert!(
        plan_with_gatherables(
            Some(&r),
            1,
            item("gear"),
            1,
            &[],
            &[unreachable],
            &station()
        )
        .is_err()
    );
}

#[test]
fn sibling_recipes_cannot_double_spend_a_gather_source() {
    let mut final_recipe = recipe("final", item("left"), item("gear"));
    final_recipe.inputs.as_mut().unwrap().push(Input {
        ingredient: item("right"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(
        vec![
            recipe("left", item("ore"), item("left")),
            recipe("right", item("ore"), item("right")),
            final_recipe,
        ],
        HashMap::new(),
    );
    assert!(
        plan_with_gatherables(
            Some(&r),
            1,
            item("gear"),
            1,
            &[],
            &[gather("vein", "ore", 1)],
            &station()
        )
        .is_err()
    );
}

#[test]
fn three_step_chain_records_prerequisites_and_allocations() {
    let r = registry(
        vec![
            recipe("a", item("ore"), item("ingot")),
            recipe("b", item("ingot"), item("plate")),
            recipe("c", item("plate"), item("gear")),
        ],
        HashMap::new(),
    );
    let p = plan(Some(&r), 1, item("gear"), 2, &[stack("ore", 2)], &station()).unwrap();
    assert_eq!(
        p.steps
            .iter()
            .map(|s| s.recipe_id.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b", "c"]
    );
    assert_eq!(p.steps[2].prerequisites, vec![1]);
    assert_eq!(p.steps[0].allocations[0].stack.amount, 2);
    assert_eq!(p.tree.allocations[0].source, Source::Step(2));
    let ops = p.operations(Some(&r)).unwrap();
    assert!(matches!(ops[0].kind, OperationKind::FetchStock(_)));
    assert!(matches!(ops[1].kind, OperationKind::MachineRun { step: 0 }));
    assert_eq!(ops[1].prerequisites, vec![0]);
    assert!(matches!(ops[2].kind, OperationKind::FetchProduced(_)));
    assert_eq!(ops[2].prerequisites, vec![1]);
    assert_eq!(ops[3].prerequisites, vec![1, 2]);
    assert_eq!(ops[4].prerequisites, vec![3]);
    assert_eq!(ops[5].prerequisites, vec![3, 4]);
    assert_eq!(ops[6].prerequisites, vec![5]);
}

#[test]
fn tags_and_id_only_match_concrete_stock() {
    let mut tags = HashMap::new();
    tags.insert("planks".into(), TagMembership::Members(vec!["oak".into()]));
    let r = registry(
        vec![recipe(
            "make",
            Ingredient::ItemTag("planks".into()),
            item("chest"),
        )],
        tags,
    );
    let p = plan(
        Some(&r),
        1,
        item("chest"),
        1,
        &[stack("oak", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].allocations[0].stack, stack("oak", 1));
    let id = Ingredient::Item {
        id: "oak".into(),
        metadata: Metadata::IdOnly,
    };
    assert!(plan(Some(&r), 1, id, 1, &[stack("oak", 1)], &station()).is_ok());
}

#[test]
fn empty_unknown_and_unavailable_are_blocked() {
    let mut tags = HashMap::new();
    tags.insert("empty".into(), TagMembership::Members(vec![]));
    let r = registry(vec![], tags);
    assert_eq!(
        plan(
            Some(&r),
            1,
            Ingredient::ItemTag("empty".into()),
            1,
            &[],
            &station()
        ),
        Err(Blocker::EmptyCandidates)
    );
    assert_eq!(
        plan(Some(&r), 1, Ingredient::Unknown, 1, &[], &station()),
        Err(Blocker::UnknownSemantics)
    );
    assert_eq!(
        plan(
            Some(&r),
            1,
            Ingredient::ItemTag("missing".into()),
            1,
            &[],
            &station()
        ),
        Err(Blocker::UnknownSemantics)
    );
}

#[test]
fn cannot_double_spend_stock() {
    let mut r = recipe("make", item("ore"), item("gear"));
    r.inputs.as_mut().unwrap().push(Input {
        ingredient: item("ore"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(vec![r], HashMap::new());
    assert!(plan(Some(&r), 1, item("gear"), 1, &[stack("ore", 1)], &station()).is_err());
}

#[test]
fn broad_tag_does_not_steal_stock_needed_by_exact_input() {
    let mut tags = HashMap::new();
    tags.insert(
        "wood".into(),
        TagMembership::Members(vec!["oak".into(), "birch".into()]),
    );
    let mut r = recipe("make", Ingredient::ItemTag("wood".into()), item("gear"));
    r.inputs.as_mut().unwrap().push(Input {
        ingredient: item("oak"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(vec![r], tags);
    let p = plan(
        Some(&r),
        1,
        item("gear"),
        1,
        &[stack("oak", 1), stack("birch", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].allocations[0].stack.ingredient, item("birch"));
}

#[test]
fn producer_choice_does_not_starve_sibling() {
    let mut final_recipe = recipe("final", item("part"), item("gear"));
    final_recipe.inputs.as_mut().unwrap().push(Input {
        ingredient: item("oak"),
        amount: Some(1),
        consumption: Consumption::Consumed,
    });
    let r = registry(
        vec![
            recipe("a-oak", item("oak"), item("part")),
            recipe("b-birch", item("birch"), item("part")),
            final_recipe,
        ],
        HashMap::new(),
    );
    let p = plan(
        Some(&r),
        1,
        item("gear"),
        1,
        &[stack("oak", 1), stack("birch", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].recipe_id, "b-birch");
}

#[test]
fn feasible_recipe_ties_prefer_fewer_steps_then_time_then_id() {
    let mut slow = recipe("slow", item("ore"), item("gear"));
    slow.time_ticks = Some(10);
    let mut fast = recipe("fast", item("ore"), item("gear"));
    fast.time_ticks = Some(2);
    let r = registry(vec![slow, fast], HashMap::new());
    let p = plan(Some(&r), 1, item("gear"), 1, &[stack("ore", 1)], &station()).unwrap();
    assert_eq!(p.steps[0].recipe_id, "fast");
}

#[test]
fn reusable_input_is_reserved_once_for_repeated_runs() {
    let mut r = recipe("make", item("ore"), item("gear"));
    r.inputs.as_mut().unwrap().push(Input {
        ingredient: item("mold"),
        amount: Some(1),
        consumption: Consumption::Reusable,
    });
    let r = registry(vec![r], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("gear"),
        3,
        &[stack("ore", 3), stack("mold", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].runs, 3);
    assert_eq!(p.steps[0].allocations[1].stack.amount, 1);
    assert!(p.steps[0].allocations[1].reusable);
}

#[test]
fn reusable_is_shared_between_steps_on_the_same_machine() {
    let mut first = recipe("first", item("ore"), item("part"));
    let mut second = recipe("second", item("part"), item("gear"));
    for r in [&mut first, &mut second] {
        r.inputs.as_mut().unwrap().push(Input {
            ingredient: item("mold"),
            amount: Some(1),
            consumption: Consumption::Reusable,
        });
    }
    let r = registry(vec![first, second], HashMap::new());
    let p = plan(
        Some(&r),
        1,
        item("gear"),
        1,
        &[stack("ore", 1), stack("mold", 1)],
        &station(),
    )
    .unwrap();
    assert_eq!(p.steps[0].allocations[1], p.steps[1].allocations[1]);
    let operations = p.operations(Some(&r)).unwrap();
    let fetches = operations
        .iter()
        .filter(|op| matches!(&op.kind, OperationKind::FetchStock(a) if a.reusable))
        .count();
    assert_eq!(fetches, 1);
}

#[test]
fn crafting_operation_is_explicit_and_unknown_classification_blocks() {
    let mut craft = recipe("table", item("wood"), item("chest"));
    craft.kind = "minecraft:crafting".into();
    craft.station = Some(BlockId("minecraft:crafting_table".into()));
    let r = registry(vec![craft], HashMap::new());
    let table = vec![Machine {
        id: "table".into(),
        kind: BlockId("minecraft:crafting_table".into()),
    }];
    let p = plan(Some(&r), 1, item("chest"), 1, &[stack("wood", 1)], &table).unwrap();
    let operations = p.operations(Some(&r)).unwrap();
    assert!(matches!(
        operations[1].kind,
        OperationKind::Craft { step: 0 }
    ));
    assert_eq!(operations[1].prerequisites, vec![0]);
    assert_eq!(p.operations(None), Err(Blocker::PendingGeneration));
    let unknown = registry(
        vec![recipe("table", item("wood"), item("chest"))],
        HashMap::new(),
    );
    assert_eq!(p.operations(Some(&unknown)), Err(Blocker::UnknownSemantics));
}

#[test]
fn identical_reusable_slots_need_distinct_stock() {
    let mut r = recipe("make", item("ore"), item("gear"));
    for _ in 0..2 {
        r.inputs.as_mut().unwrap().push(Input {
            ingredient: item("mold"),
            amount: Some(1),
            consumption: Consumption::Reusable,
        });
    }
    let r = registry(vec![r], HashMap::new());
    assert!(
        plan(
            Some(&r),
            1,
            item("gear"),
            1,
            &[stack("ore", 1), stack("mold", 1)],
            &station()
        )
        .is_err()
    );
}

#[test]
fn crafting_tree_uses_tag_producers_with_unknown_times() {
    let craft = |id, input, output| {
        let mut r = recipe(id, input, output);
        r.kind = "minecraft:crafting".into();
        r.station = Some(BlockId("minecraft:crafting_table".into()));
        r.time_ticks = None;
        r
    };
    let mut unsupported = craft("a_unsupported", item("oak_log"), item("oak_planks"));
    unsupported.kind = "mod:unsupported".into();
    let r = registry(
        vec![
            craft(
                "sticks",
                Ingredient::ItemTag("planks".into()),
                item("stick"),
            ),
            craft("oak", item("oak_log"), item("oak_planks")),
            craft("birch", item("birch_log"), item("birch_planks")),
            unsupported,
        ],
        HashMap::from([(
            "planks".into(),
            TagMembership::Members(vec!["oak_planks".into(), "birch_planks".into()]),
        )]),
    );
    let machines = [Machine {
        id: "table".into(),
        kind: BlockId("minecraft:crafting_table".into()),
    }];
    let stock = [stack("oak_log", 1), stack("birch_log", 1)];
    let p = plan(Some(&r), 1, item("stick"), 1, &stock, &machines).unwrap();
    assert_eq!(p.steps[0].recipe_id, "birch");
    assert_eq!(p.steps[1].recipe_id, "sticks");
    let operations = p.operations(Some(&r)).unwrap();
    assert!(matches!(
        operations[1].kind,
        OperationKind::Craft { step: 0 }
    ));
    assert!(matches!(
        operations[3].kind,
        OperationKind::Craft { step: 1 }
    ));
    assert_eq!(operations[3].prerequisites, vec![1, 2]);
}

#[test]
fn cycles_missing_and_reload_are_blocked() {
    let r = registry(
        vec![
            recipe("a", item("b"), item("a")),
            recipe("b", item("a"), item("b")),
        ],
        HashMap::new(),
    );
    assert!(matches!(
        plan(Some(&r), 1, item("a"), 1, &[], &station()),
        Err(Blocker::Cycle(_))
    ));
    assert!(matches!(
        plan(Some(&r), 1, item("missing"), 1, &[], &station()),
        Err(Blocker::NoKnownProducer(_))
    ));
    assert_eq!(
        plan(None, 1, item("a"), 1, &[], &station()),
        Err(Blocker::PendingGeneration)
    );
    let p = plan(Some(&r), 1, item("a"), 1, &[stack("a", 1)], &station()).unwrap();
    assert_eq!(p.validate_generation(None), Err(Blocker::PendingGeneration));
    assert_eq!(
        p.validate_generation(Some(2)),
        Err(Blocker::StaleGeneration {
            expected: 1,
            actual: 2
        })
    );
}

#[test]
fn station_and_unverified_outputs_block_planning() {
    let r = registry(
        vec![recipe("make", item("ore"), item("gear"))],
        HashMap::new(),
    );
    assert_eq!(
        plan(Some(&r), 1, item("gear"), 1, &[stack("ore", 1)], &[]),
        Err(Blocker::MissingStation(BlockId("minecraft:furnace".into())))
    );
    let mut unknown = recipe("make", item("ore"), item("gear"));
    unknown.outputs = None;
    let r = registry(vec![unknown], HashMap::new());
    assert_eq!(
        plan(Some(&r), 1, item("gear"), 1, &[], &station()),
        Err(Blocker::UnknownSemantics)
    );
}

#[test]
fn only_guaranteed_outputs_are_credited() {
    let mut r = recipe("make", item("ore"), item("gear"));
    r.outputs.as_mut().unwrap().push(Output {
        ingredient: item("bonus"),
        amount: Some(1),
        chance: Some(0.5),
    });
    let r = registry(vec![r], HashMap::new());
    let p = plan(Some(&r), 1, item("gear"), 1, &[stack("ore", 1)], &station()).unwrap();
    assert_eq!(p.steps[0].outputs, vec![stack("gear", 1)]);
    assert!(matches!(
        plan(
            Some(&r),
            1,
            item("bonus"),
            1,
            &[stack("ore", 1)],
            &station()
        ),
        Err(Blocker::NoKnownProducer(_))
    ));
}

#[test]
fn single_recipe_with_unknown_duration_can_be_planned() {
    let mut r = recipe("table", item("wood"), item("chest"));
    r.time_ticks = None;
    let r = registry(vec![r], HashMap::new());
    assert!(
        plan(
            Some(&r),
            1,
            item("chest"),
            1,
            &[stack("wood", 1)],
            &station()
        )
        .is_ok()
    );
}

#[test]
#[ignore]
fn planner_deep_chain_benchmark() {
    let recipes = (0..22)
        .map(|i| {
            recipe(
                &format!("r{i:02}"),
                item(&format!("i{i}")),
                item(&format!("i{}", i + 1)),
            )
        })
        .collect();
    let r = registry(recipes, HashMap::new());
    let machines = two_furnaces();
    let start = std::time::Instant::now();
    for _ in 0..100 {
        assert_eq!(
            plan(Some(&r), 1, item("i22"), 1, &[stack("i0", 1)], &machines)
                .unwrap()
                .steps
                .len(),
            22
        );
    }
    let average = start.elapsed() / 100;
    eprintln!("22-step average: {average:?}");
    assert!(average < std::time::Duration::from_millis(1));
}
