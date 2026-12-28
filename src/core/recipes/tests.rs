use super::*;

#[test]
fn unknowns_remain_distinct_from_known_empty_and_zero() {
    assert_ne!(
        Metadata::Unknown,
        Metadata::Exact {
            components: None,
            damage: None
        }
    );
    let input = Input {
        ingredient: Ingredient::ItemTag("forge:ingots/iron".into()),
        amount: None,
        consumption: Consumption::Unknown,
    };
    let known = Input {
        amount: Some(0),
        consumption: Consumption::Reusable,
        ..input.clone()
    };
    assert_ne!(input, known);
    let output = Output {
        ingredient: Ingredient::Unknown,
        amount: None,
        chance: None,
    };
    assert_ne!(
        output,
        Output {
            chance: Some(0.0),
            ..output.clone()
        }
    );
}

#[test]
fn graph_preserves_alternatives_metadata_and_generation() {
    let metadata = Metadata::Exact {
        components: Some(Nbt::Compound(vec![])),
        damage: Some(0),
    };
    let ingredient = Ingredient::AnyOf(vec![
        Ingredient::Item {
            id: "test:tool".into(),
            metadata: metadata.clone(),
        },
        Ingredient::FluidTag("test:coolants".into()),
    ]);
    let graph = RecipeGraph {
        generation: 7,
        recipes: vec![Recipe {
            id: "test:make".into(),
            kind: "test:machine".into(),
            inputs: Some(vec![Input {
                ingredient: ingredient.clone(),
                amount: Some(1),
                consumption: Consumption::Reusable,
            }]),
            outputs: None,
            station: None,
            time_ticks: Some(0),
            energy: None,
        }],
        diagnostics: vec![Diagnostic {
            recipe_id: Some("test:make".into()),
            kind: Some("test:machine".into()),
            serializer: None,
            reason: "dynamic output".into(),
        }],
    };
    assert_eq!(
        graph.clone().recipes[0].inputs.as_ref().unwrap()[0].ingredient,
        ingredient
    );
    assert_ne!(
        graph,
        RecipeGraph {
            generation: 8,
            ..graph.clone()
        }
    );
    assert_ne!(
        graph.recipes[0],
        Recipe {
            outputs: Some(vec![]),
            ..graph.recipes[0].clone()
        }
    );
    assert_ne!(
        Recipe {
            inputs: None,
            ..graph.recipes[0].clone()
        },
        Recipe {
            inputs: Some(vec![]),
            ..graph.recipes[0].clone()
        }
    );
    assert_ne!(
        metadata,
        Metadata::Exact {
            components: None,
            damage: Some(0)
        }
    );
    assert_ne!(
        metadata,
        Metadata::Exact {
            components: Some(Nbt::Compound(vec![])),
            damage: None
        }
    );
}

fn graph(generation: u64) -> RecipeGraph {
    RecipeGraph {
        generation,
        recipes: vec![],
        diagnostics: vec![],
    }
}

fn snapshot(generation: u64) -> TagSnapshot {
    TagSnapshot::new(
        generation,
        HashMap::from([
            (
                "test:metals".into(),
                TagMembership::Members(vec!["test:iron".into()]),
            ),
            ("test:empty".into(), TagMembership::Members(vec![])),
            ("test:missing".into(), TagMembership::Missing),
            ("test:unavailable".into(), TagMembership::Unavailable),
        ]),
        HashMap::from([(
            "test:coolants".into(),
            TagMembership::Members(vec!["test:water".into()]),
        )]),
    )
}

#[test]
fn identities_and_metadata_preserve_constraints() {
    let id_only = Metadata::IdOnly;
    let exact_empty = Metadata::Exact {
        components: None,
        damage: None,
    };
    assert_ne!(id_only, exact_empty);
    assert_ne!(id_only, Metadata::Unknown);
    assert_ne!(exact_empty, Metadata::Unknown);
    assert_ne!(
        exact_empty,
        Metadata::Exact {
            components: None,
            damage: Some(0)
        }
    );
    let item = Ingredient::Item {
        id: "test:machine".into(),
        metadata: id_only.clone(),
    };
    let fluid = Ingredient::Fluid {
        id: "test:machine".into(),
        metadata: id_only,
    };
    assert_ne!(item, fluid);
    let recipe = Recipe {
        id: "test:recipe".into(),
        kind: "test:kind".into(),
        inputs: None,
        outputs: None,
        station: Some(BlockId("test:machine".into())),
        time_ticks: None,
        energy: None,
    };
    assert_ne!(recipe.station, Some(BlockId("test:other".into())));
    assert_ne!(recipe.station, None);
}

#[test]
fn tag_resolution_uses_current_generation_and_distinct_states() {
    let mut registry = RecipeRegistry::new(graph(1), snapshot(1)).unwrap();
    assert_eq!(
        registry.resolve_item_tag(1, "test:metals"),
        Ok(&TagMembership::Members(vec!["test:iron".into()]))
    );
    assert_eq!(
        registry.resolve_item_tag(1, "test:empty"),
        Ok(&TagMembership::Members(vec![]))
    );
    assert_eq!(
        registry.resolve_item_tag(1, "test:missing"),
        Ok(&TagMembership::Missing)
    );
    assert_eq!(
        registry.resolve_item_tag(1, "test:unavailable"),
        Ok(&TagMembership::Unavailable)
    );
    assert_eq!(
        registry.resolve_item_tag(1, "test:uncaptured"),
        Ok(&TagMembership::Unavailable)
    );
    assert_eq!(
        registry.resolve_fluid_tag(1, "test:coolants"),
        Ok(&TagMembership::Members(vec!["test:water".into()]))
    );
    assert_eq!(
        registry.resolve_item_tag(1, "test:coolants"),
        Ok(&TagMembership::Unavailable)
    );
    let retained = registry.graph().clone();
    assert_eq!(
        registry.publish(graph(2), snapshot(1)),
        Err(GenerationError::Mismatch)
    );
    assert_eq!(
        registry.publish(graph(1), snapshot(1)),
        Err(GenerationError::NonIncreasing)
    );
    registry.publish(graph(2), snapshot(2)).unwrap();
    assert_eq!(
        registry.resolve_item_tag(retained.generation, "test:metals"),
        Err(GenerationError::Mismatch)
    );
    assert_eq!(
        registry.resolve_item_tag(2, "test:missing"),
        Ok(&TagMembership::Missing)
    );
}

#[test]
fn a_new_graph_is_indexed_afresh() {
    let made = |generation: u64, output: &str| {
        let mut graph = graph(generation);
        graph.recipes.push(Recipe {
            id: "test:make".into(),
            kind: "test:machine".into(),
            inputs: None,
            outputs: Some(vec![Output {
                ingredient: Ingredient::Item { id: output.into(), metadata: Metadata::IdOnly },
                amount: Some(1),
                chance: Some(1.0),
            }]),
            station: None,
            time_ticks: None,
            energy: None,
        });
        graph
    };
    let mut registry = RecipeRegistry::new(made(1, "test:old"), snapshot(1)).unwrap();
    assert_eq!(registry.makers("test:old"), [0]);
    registry.publish(made(2, "test:new"), snapshot(2)).unwrap();
    assert_eq!(registry.makers("test:new"), [0]);
    assert!(registry.makers("test:old").is_empty());
}

#[test]
fn debit_is_gross_and_unknowns_block_proof() {
    let registry = RecipeRegistry::new(graph(1), snapshot(1)).unwrap();
    let input = Input {
        ingredient: Ingredient::Item {
            id: "test:iron".into(),
            metadata: Metadata::IdOnly,
        },
        amount: Some(3),
        consumption: Consumption::Consumed,
    };
    assert_eq!(registry.checked_debit(1, &input), Ok(Debit::Gross(3)));
    assert_eq!(
        registry.checked_debit(
            1,
            &Input {
                consumption: Consumption::Reusable,
                ..input.clone()
            }
        ),
        Ok(Debit::Reusable(3))
    );
    assert_eq!(
        registry.checked_debit(
            1,
            &Input {
                consumption: Consumption::Unknown,
                ..input.clone()
            }
        ),
        Ok(Debit::Unknown)
    );
    assert_eq!(
        registry.checked_debit(
            1,
            &Input {
                amount: None,
                ..input.clone()
            }
        ),
        Ok(Debit::Unknown)
    );
    for ingredient in [
        Ingredient::Unknown,
        Ingredient::Item {
            id: "test:iron".into(),
            metadata: Metadata::Unknown,
        },
        Ingredient::ItemTag("test:missing".into()),
        Ingredient::ItemTag("test:unavailable".into()),
        Ingredient::FluidTag("test:uncaptured".into()),
        Ingredient::AnyOf(vec![input.ingredient.clone(), Ingredient::Unknown]),
    ] {
        assert_eq!(
            registry.checked_debit(
                1,
                &Input {
                    ingredient,
                    ..input.clone()
                }
            ),
            Ok(Debit::Unknown)
        );
    }
    assert_eq!(
        registry.checked_debit(
            1,
            &Input {
                ingredient: Ingredient::ItemTag("test:metals".into()),
                ..input.clone()
            }
        ),
        Ok(Debit::Gross(3))
    );
    assert_eq!(
        registry.checked_debit(0, &input),
        Err(GenerationError::Mismatch)
    );
}
