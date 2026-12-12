//! Server recipe snapshots, replaced after a successful data reload.

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};

use crate::core::recipes::{
    Consumption, Diagnostic, Ingredient as GraphIngredient, Input, Metadata, Nbt, Output,
    Recipe as GraphRecipe, RecipeGraph,
};
use mod_api::*;
use mod_api::item::crafting::Shape;

#[derive(Default)]
struct Snapshot {
    generation: u64,
    pending: bool,
    graph: Option<Arc<RecipeGraph>>,
}

impl Snapshot {
    fn reset(&mut self) {
        self.generation = self.generation.checked_add(1).expect("recipe generation exhausted");
        self.pending = false;
        self.graph = None;
    }

    fn invalidate(&mut self) {
        self.generation = self.generation.checked_add(1).expect("recipe generation exhausted");
        self.pending = true;
        self.graph = None;
    }

    fn publish(&mut self, graph: RecipeGraph) {
        if self.pending && self.generation == graph.generation {
            self.graph = Some(Arc::new(graph));
            self.pending = false;
        }
    }
}

static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot {
    generation: 0,
    pending: false,
    graph: None,
});

pub fn invalidate() {
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state.invalidate();
}

/// None means no current generation has been published or a reload awaits capture.
pub fn snapshot() -> Option<Arc<RecipeGraph>> {
    SNAPSHOT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .graph
        .clone()
}

pub fn reset() {
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state.reset();
}

#[cfg(test)]
pub(super) fn publish_for_test() -> u64 {
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    let generation = state.generation;
    state.publish(RecipeGraph { generation, recipes: Vec::new(), diagnostics: Vec::new() });
    generation
}

pub fn refresh(host: &dyn ServerHost) {
    let generation = {
        let state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
        if !state.pending {
            return;
        }
        state.generation
    };
    let mut kinds = Vec::new();
    if host
        .visit_registry_entries("minecraft:recipe_type", &mut |id| {
            kinds.push(id.to_owned());
            ControlFlow::Continue(())
        })
        .is_err()
    {
        return;
    }
    kinds.sort();
    kinds.dedup();
    let mut graph = RecipeGraph {
        generation,
        recipes: Vec::new(),
        diagnostics: vec![Diagnostic {
            recipe_id: None,
            kind: None,
            serializer: None,
            reason: "The server API omits recipes it cannot represent without exposing their IDs or reasons.".into(),
        }],
    };
    for kind in kinds {
        for recipe in host.recipes_of_type(&kind).iter() {
            graph
                .recipes
                .push(extract(host, recipe, &mut graph.diagnostics));
        }
    }
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state.publish(graph);
}

fn ingredient(host: &dyn Host, value: &mod_api::Ingredient) -> GraphIngredient {
    if value.custom.is_some() || value.rule.is_some() {
        return GraphIngredient::Unknown;
    }
    if let Some((shape, children)) = &value.children {
        let mut parts: Vec<_> = children.iter().map(|child| ingredient(host, child)).collect();
        return match shape {
            Shape::Compound => GraphIngredient::AnyOf(parts),
            Shape::Intersection => GraphIngredient::AllOf(parts),
            Shape::Difference if parts.len() == 2 => {
                let excluded = parts.pop().unwrap();
                let base = parts.pop().unwrap();
                GraphIngredient::Difference { base: Box::new(base), excluded: Box::new(excluded) }
            }
            Shape::CustomDisplay if parts.len() == 1 => parts.pop().unwrap(),
            _ => GraphIngredient::Unknown,
        };
    }
    let Ok(keys) = value.item_keys(host) else {
        return GraphIngredient::Unknown;
    };
    let Some(items) = keys
        .iter()
        .map(|key| {
            key.id(host).map(|id| GraphIngredient::Item {
                id: id.to_owned(),
                metadata: Metadata::Unknown,
            })
        })
        .collect::<Option<Vec<_>>>()
    else {
        return GraphIngredient::Unknown;
    };
    GraphIngredient::AnyOf(items)
}

fn has_unknown(value: &GraphIngredient) -> bool {
    match value {
        GraphIngredient::Unknown => true,
        GraphIngredient::AnyOf(items) | GraphIngredient::AllOf(items) => items.iter().any(has_unknown),
        GraphIngredient::Difference { base, excluded } => has_unknown(base) || has_unknown(excluded),
        _ => false,
    }
}

fn source_tag_identity_lost(source: &serde_json::Value, inputs: &[Input]) -> bool {
    fn source_tags(value: &serde_json::Value, tags: &mut std::collections::BTreeMap<String, usize>) {
        match value {
            serde_json::Value::String(value) => {
                if let Some(tag) = value.strip_prefix('#') {
                    *tags.entry(tag.to_owned()).or_default() += 1;
                }
            }
            serde_json::Value::Array(values) => values.iter().for_each(|value| source_tags(value, tags)),
            serde_json::Value::Object(values) => values.values().for_each(|value| source_tags(value, tags)),
            _ => {}
        }
    }
    fn retained_tags(value: &GraphIngredient, tags: &mut std::collections::BTreeMap<String, usize>) {
        match value {
            GraphIngredient::ItemTag(tag) => { *tags.entry(tag.clone()).or_default() += 1; }
            GraphIngredient::AnyOf(values) | GraphIngredient::AllOf(values) => values.iter().for_each(|value| retained_tags(value, tags)),
            GraphIngredient::Difference { base, excluded } => {
                retained_tags(base, tags);
                retained_tags(excluded, tags);
            }
            _ => {}
        }
    }
    let mut original = std::collections::BTreeMap::new();
    for field in ["key", "ingredients", "ingredient", "template", "base", "addition"] {
        if let Some(value) = source.get(field) {
            source_tags(value, &mut original);
        }
    }
    let mut retained = std::collections::BTreeMap::new();
    for input in inputs {
        retained_tags(&input.ingredient, &mut retained);
    }
    original.iter().any(|(tag, count)| retained.get(tag).copied().unwrap_or(0) < *count)
}

fn ingredient_with_source(host: &dyn Host, value: &mod_api::Ingredient, source: &serde_json::Value) -> GraphIngredient {
    if value.custom.is_none() && value.rule.is_none() {
        if let Some(tag) = source.as_str().and_then(|s| s.strip_prefix('#')) {
            return GraphIngredient::ItemTag(tag.to_owned());
        }
        if value.children.is_none() {
            if let Some(tags) = source.as_array().and_then(|items| {
                items.iter().map(|item| item.as_str()?.strip_prefix('#').map(|tag| GraphIngredient::ItemTag(tag.to_owned()))).collect::<Option<Vec<_>>>()
            }) {
                return GraphIngredient::AnyOf(tags);
            }
        }
        if let Some((shape, children)) = &value.children {
            let sources: Option<Vec<&serde_json::Value>> = match shape {
                Shape::Compound | Shape::Intersection => source.get("children").or_else(|| source.get("ingredients")).and_then(|v| v.as_array()).map(|v| v.iter().collect()),
                Shape::Difference => source.get("base").zip(source.get("subtracted")).map(|(a, b)| vec![a, b]),
                Shape::CustomDisplay => source.get("base").map(|v| vec![v]),
            };
            if let Some(sources) = sources.filter(|s| s.len() == children.len()) {
                let mut parts: Vec<_> = children.iter().zip(sources).map(|(child, source)| ingredient_with_source(host, child, source)).collect();
                return match shape {
                    Shape::Compound => GraphIngredient::AnyOf(parts),
                    Shape::Intersection => GraphIngredient::AllOf(parts),
                    Shape::Difference if parts.len() == 2 => {
                        let excluded = parts.pop().unwrap();
                        let base = parts.pop().unwrap();
                        GraphIngredient::Difference { base: Box::new(base), excluded: Box::new(excluded) }
                    }
                    Shape::CustomDisplay if parts.len() == 1 => parts.pop().unwrap(),
                    _ => GraphIngredient::Unknown,
                };
            }
        }
    }
    ingredient(host, value)
}

fn station(serializer: Option<&str>, kind: &str) -> Option<GraphIngredient> {
    let id = match (serializer, kind) {
        (_, "powah:energizing") => "powah:energizing_orb",
        (Some("minecraft:crafting_shaped" | "minecraft:crafting_shapeless"), _) => "minecraft:crafting_table",
        (Some("minecraft:smelting"), _) => "minecraft:furnace",
        (Some("minecraft:blasting"), _) => "minecraft:blast_furnace",
        (Some("minecraft:smoking"), _) => "minecraft:smoker",
        (Some("minecraft:campfire_cooking"), _) => "minecraft:campfire",
        (Some("minecraft:stonecutting"), _) => "minecraft:stonecutter",
        (Some("minecraft:smithing_transform" | "minecraft:smithing_trim"), _) => "minecraft:smithing_table",
        _ => return None,
    };
    Some(GraphIngredient::Item { id: id.into(), metadata: Metadata::Unknown })
}

fn powah_input(ingredient: GraphIngredient) -> Input {
    Input { ingredient, amount: None, consumption: Consumption::Consumed }
}

fn input(host: &dyn Host, value: &mod_api::Ingredient) -> Input {
    Input {
        ingredient: ingredient(host, value),
        amount: Some(1),
        consumption: Consumption::Unknown,
    }
}

fn compound_nbt(value: &Compound) -> Nbt {
    let mut entries: Vec<_> = value
        .iter()
        .map(|(key, value)| (key.0.clone(), convert_nbt(value)))
        .collect();
    entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Nbt::Compound(entries)
}

fn convert_nbt(value: &Tag) -> Nbt {
    match value {
        Tag::End => Nbt::End,
        Tag::Byte(v) => Nbt::Byte(*v),
        Tag::Short(v) => Nbt::Short(*v),
        Tag::Int(v) => Nbt::Int(*v),
        Tag::Long(v) => Nbt::Long(*v),
        Tag::Float(v) => Nbt::Float(*v),
        Tag::Double(v) => Nbt::Double(*v),
        Tag::ByteArray(v) => Nbt::ByteArray(v.clone()),
        Tag::String(v) => Nbt::String(v.0.clone()),
        Tag::List(v) => Nbt::List(v.iter().map(convert_nbt).collect()),
        Tag::Compound(v) => compound_nbt(v),
        Tag::IntArray(v) => Nbt::IntArray(v.clone()),
        Tag::LongArray(v) => Nbt::LongArray(v.clone()),
    }
}

fn output(host: &dyn Host, value: &ItemStack) -> Output {
    let ingredient = value
        .item()
        .id(host)
        .map_or(GraphIngredient::Unknown, |id| GraphIngredient::Item {
            id: id.to_owned(),
            metadata: Metadata::Known {
                components: value
                    .components()
                    .map(|components| compound_nbt(components.as_nbt())),
                damage: value.damage_component(),
            },
        });
    Output {
        ingredient,
        amount: Some(value.count() as u64),
        chance: Some(1.0),
    }
}

fn extract(
    host: &dyn Host,
    recipe: &mod_api::Recipe,
    diagnostics: &mut Vec<Diagnostic>,
) -> GraphRecipe {
    let serializer = recipe
        .json
        .get("type")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let mut result = GraphRecipe {
        id: recipe.id.clone(),
        kind: recipe.kind.clone(),
        inputs: None,
        outputs: None,
        station: station(serializer.as_deref(), &recipe.kind),
        time_ticks: recipe.cooking_time.map(u64::from),
        energy: None,
    };
    let plain = matches!(
        serializer.as_deref(),
        Some(
            "minecraft:crafting_shaped"
                | "minecraft:crafting_shapeless"
                | "minecraft:smelting"
                | "minecraft:blasting"
                | "minecraft:smoking"
                | "minecraft:campfire_cooking"
        )
    );
    if recipe.kind == "powah:energizing" {
        if let Some(values) = recipe.json.get("ingredients").and_then(|v| v.as_array()) {
            result.inputs = Some(
                values
                    .iter()
                    .map(|value| {
                        let ingredient = host
                            .recipe_ingredient(&value.to_string())
                            .ok()
                            .flatten()
                            .map_or(GraphIngredient::Unknown, |parsed| ingredient_with_source(host, &parsed, value));
                        powah_input(ingredient)
                    })
                    .collect(),
            );
        }
        if let Some(value) = recipe.json.get("result") {
            result.outputs = host
                .recipe_result(&value.to_string())
                .ok()
                .flatten()
                .map(|value| vec![output(host, &value)]);
        }
        result.energy = Some(
            recipe
                .json
                .get("energy")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .max(1) as u64,
        );
    } else if plain && recipe.rule.is_none() {
        result.inputs = Some(recipe.ingredients.iter().map(|v| input(host, v)).collect());
        result.outputs = Some(recipe.results.iter().map(|v| output(host, v)).collect());
    } else if let Some(RecipeRule::Stonecutting {
        input: source,
        result: product,
    }) = &recipe.rule
    {
        result.inputs = Some(vec![input(host, source)]);
        result.outputs = Some(vec![output(host, product)]);
    } else if let Some(RecipeRule::SmithingTransform {
        template,
        base,
        addition,
        ..
    }) = &recipe.rule
    {
        result.inputs = Some(
            template
                .iter()
                .chain(std::iter::once(base))
                .chain(addition.iter())
                .map(|v| input(host, v))
                .collect(),
        );
    } else if let Some(RecipeRule::SmithingTrim {
        template,
        base,
        addition,
        ..
    }) = &recipe.rule
    {
        result.inputs = Some(
            [template, base, addition]
                .into_iter()
                .map(|v| input(host, v))
                .collect(),
        );
    }
    if result.inputs.is_none() || result.outputs.is_none() {
        diagnostics.push(Diagnostic { recipe_id: Some(recipe.id.clone()), kind: Some(recipe.kind.clone()), serializer,
            reason: "Recipe has dynamic or mod-defined semantics unavailable as fixed inputs and outputs.".into() });
    }
    if result.inputs.as_ref().is_some_and(|items| {
        items
            .iter()
            .any(|item| has_unknown(&item.ingredient))
    }) {
        diagnostics.push(Diagnostic {
            recipe_id: Some(recipe.id.clone()),
            kind: Some(recipe.kind.clone()),
            serializer: recipe
                .json
                .get("type")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            reason: "An ingredient has a predicate or identity the API cannot enumerate exactly."
                .into(),
        });
    }
    if result.outputs.as_ref().is_some_and(|items| items.iter().any(|item| has_unknown(&item.ingredient))) {
        diagnostics.push(Diagnostic {
            recipe_id: Some(recipe.id.clone()),
            kind: Some(recipe.kind.clone()),
            serializer: recipe.json.get("type").and_then(|v| v.as_str()).map(str::to_owned),
            reason: "An output item identity is unavailable from the SDK.".into(),
        });
    }
    if result.inputs.as_ref().is_some_and(|items| source_tag_identity_lost(&recipe.json, items)) {
        diagnostics.push(Diagnostic {
            recipe_id: Some(recipe.id.clone()),
            kind: Some(recipe.kind.clone()),
            serializer: recipe.json.get("type").and_then(|v| v.as_str()).map(str::to_owned),
            reason: "An ingredient tag in the available recipe JSON was expanded without retaining its tag identity.".into(),
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_nbt_preserves_values_and_sorts_utf16_keys() {
        let nested = Compound::from([
            (
                JavaString(vec![0xe000]),
                Tag::String(JavaString(vec![0xd800, 0x61])),
            ),
            (
                JavaString(vec![0xd800]),
                Tag::List(vec![
                    Tag::End,
                    Tag::Byte(-1),
                    Tag::Short(-2),
                    Tag::Int(-3),
                    Tag::Long(-4),
                    Tag::Float(0x7fc0_0001),
                    Tag::Double(0x8000_0000_0000_0000),
                    Tag::ByteArray(vec![0, 255]),
                    Tag::IntArray(vec![i32::MIN, i32::MAX]),
                    Tag::LongArray(vec![i64::MIN, i64::MAX]),
                ]),
            ),
        ]);
        let components = Components::from(Compound::from([(
            JavaString::from("nested"),
            Tag::Compound(nested),
        )]));
        assert_eq!(
            compound_nbt(components.as_nbt()),
            Nbt::Compound(vec![(
                "nested".encode_utf16().collect(),
                Nbt::Compound(vec![
                    (
                        vec![0xd800],
                        Nbt::List(vec![
                            Nbt::End,
                            Nbt::Byte(-1),
                            Nbt::Short(-2),
                            Nbt::Int(-3),
                            Nbt::Long(-4),
                            Nbt::Float(0x7fc0_0001),
                            Nbt::Double(0x8000_0000_0000_0000),
                            Nbt::ByteArray(vec![0, 255]),
                            Nbt::IntArray(vec![i32::MIN, i32::MAX]),
                            Nbt::LongArray(vec![i64::MIN, i64::MAX]),
                        ])
                    ),
                    (vec![0xe000], Nbt::String(vec![0xd800, 0x61])),
                ]),
            )])
        );
    }

    #[test]
    fn compound_order_is_independent_of_sdk_insertion_history() {
        let first = Compound::from([
            (JavaString::from("BB"), Tag::Int(1)),
            (JavaString::from("Aa"), Tag::Int(2)),
        ]);
        let second = Compound::from([
            (JavaString::from("Aa"), Tag::Int(2)),
            (JavaString::from("BB"), Tag::Int(1)),
        ]);
        assert_eq!(compound_nbt(&first), compound_nbt(&second));
        assert_ne!(
            convert_nbt(&Tag::Float(0x7fc0_0001)),
            convert_nbt(&Tag::Float(0x7fc0_0002))
        );
        assert_ne!(convert_nbt(&Tag::Byte(1)), convert_nbt(&Tag::Int(1)));
    }

    fn graph(generation: u64) -> RecipeGraph {
        RecipeGraph {
            generation,
            recipes: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn reload_invalidates_and_rejects_stale_publication() {
        let mut state = Snapshot::default();
        state.invalidate();
        state.publish(graph(1));
        assert_eq!(state.graph.as_ref().unwrap().generation, 1);
        state.invalidate();
        assert!(state.graph.is_none());
        state.publish(graph(1));
        assert!(state.graph.is_none());
        state.publish(graph(2));
        assert_eq!(state.graph.as_ref().unwrap().generation, 2);
        assert!(!state.pending);
    }

    #[test]
    fn reset_rejects_inflight_capture_even_after_another_invalidation() {
        let mut state = Snapshot::default();
        state.invalidate();
        let old = state.generation;
        state.reset();
        state.invalidate();
        state.publish(graph(old));
        assert!(state.graph.is_none());
        assert!(state.pending);
        let current = state.generation;
        state.publish(graph(current));
        assert!(state.graph.is_some());
    }

    #[test]
    fn powah_consumes_a_whole_stack_of_unknown_size() {
        let input = powah_input(GraphIngredient::ItemTag("c:ores/iron".into()));
        assert_eq!(input.amount, None);
        assert_eq!(input.consumption, Consumption::Consumed);
    }

    #[test]
    fn parsed_shapes_and_source_tags_survive_without_a_backend() {
        let host = mod_api::testing::FakeHost::new();
        let mut outer = mod_api::Ingredient::of(vec![]);
        outer.children = Some((Shape::Difference, vec![mod_api::Ingredient::of(vec![]), mod_api::Ingredient::of(vec![])]));
        let source = serde_json::json!({"type":"neoforge:difference", "base":"#c:ores", "subtracted":"#c:ores/gold"});
        assert_eq!(ingredient_with_source(&host, &outer, &source), GraphIngredient::Difference {
            base: Box::new(GraphIngredient::ItemTag("c:ores".into())),
            excluded: Box::new(GraphIngredient::ItemTag("c:ores/gold".into())),
        });
        let mut restricted = mod_api::Ingredient::of(vec![]);
        restricted.rule = Some(Box::new(mod_api::item::crafting::IngredientRule::Components {
            patch: Compound::default(),
            removed: Vec::new(),
            strict: false,
        }));
        let mut intersection = mod_api::Ingredient::of(vec![]);
        intersection.children = Some((Shape::Intersection, vec![restricted]));
        assert_eq!(ingredient(&host, &intersection), GraphIngredient::AllOf(vec![GraphIngredient::Unknown]));
    }

    #[test]
    fn tag_loss_diagnostic_only_flags_source_tags_missing_from_inputs() {
        let tagged = serde_json::json!({"ingredients": ["#c:ores", "minecraft:iron_ingot"]});
        let item = Input { ingredient: GraphIngredient::Item { id: "minecraft:iron_ingot".into(), metadata: Metadata::Unknown }, amount: Some(1), consumption: Consumption::Unknown };
        let tag = powah_input(GraphIngredient::ItemTag("c:ores".into()));
        assert!(!source_tag_identity_lost(&tagged, &[tag, item.clone()]));
        assert!(source_tag_identity_lost(&tagged, &[item.clone()]));
        assert!(!source_tag_identity_lost(&serde_json::json!({"ingredient":"minecraft:iron_ingot"}), &[item]));
        assert!(!source_tag_identity_lost(&serde_json::json!({"result":"#c:not_an_input"}), &[]));
        let repeated = serde_json::json!({"ingredients": ["#c:ores", ["#c:ores", "minecraft:iron_ingot"]]});
        let retained = powah_input(GraphIngredient::ItemTag("c:ores".into()));
        let flattened = powah_input(GraphIngredient::AnyOf(vec![GraphIngredient::Item { id: "minecraft:iron_ingot".into(), metadata: Metadata::Unknown }]));
        assert!(source_tag_identity_lost(&repeated, &[retained.clone(), flattened]));
        assert!(!source_tag_identity_lost(&repeated, &[retained.clone(), retained]));
    }

    #[test]
    fn station_counts_distinguish_supported_recipes() {
        let examples = [(Some("minecraft:smelting"), "minecraft:smelting"), (Some("minecraft:smelting"), "minecraft:smelting"), (Some("minecraft:blasting"), "minecraft:blasting"), (None, "powah:energizing"), (None, "example:unknown")];
        let mut counts = std::collections::BTreeMap::new();
        for (serializer, kind) in examples {
            let key = station(serializer, kind).map_or_else(|| "unspecified".to_owned(), |s| format!("{s:?}"));
            *counts.entry(key).or_insert(0) += 1;
        }
        assert_eq!(counts.values().sum::<usize>(), 5);
        assert_eq!(counts.get("unspecified"), Some(&1));
        assert_eq!(counts.values().filter(|&&count| count == 2).count(), 1);
        assert_eq!(counts.len(), 4);
    }
}
