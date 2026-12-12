use super::*;

#[test]
fn unknowns_remain_distinct_from_known_empty_and_zero() {
    assert_ne!(
        Metadata::Unknown,
        Metadata::Known {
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
    let metadata = Metadata::Known {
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
        Metadata::Known {
            components: None,
            damage: Some(0)
        }
    );
    assert_ne!(
        metadata,
        Metadata::Known {
            components: Some(Nbt::Compound(vec![])),
            damage: None
        }
    );
}
