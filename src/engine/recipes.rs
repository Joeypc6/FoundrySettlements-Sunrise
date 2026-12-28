//! Server recipe snapshots, replaced after a successful data reload.

use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};

use crate::core::recipes::{
    BlockId, Consumption, Debit, Diagnostic, GenerationError, Ingredient as GraphIngredient, Input,
    Metadata, Nbt, Output, Recipe as GraphRecipe, RecipeGraph, RecipeRegistry, TagMembership,
    TagSnapshot,
};
use mod_api::item::crafting::Shape;
use mod_api::*;

#[derive(Default)]
struct Snapshot {
    generation: u64,
    pending: bool,
    graph: Option<Arc<RecipeGraph>>,
    registry: Option<Arc<RecipeRegistry>>,
}

impl Snapshot {
    fn reset(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("recipe generation exhausted");
        self.pending = false;
        self.graph = None;
        self.registry = None;
    }

    fn invalidate(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("recipe generation exhausted");
        self.pending = true;
        self.graph = None;
        self.registry = None;
    }

    fn publish(&mut self, graph: RecipeGraph, tags: TagSnapshot) -> Option<Arc<RecipeGraph>> {
        if self.pending && self.generation == graph.generation {
            if let Ok(mut registry) = RecipeRegistry::new(graph.clone(), tags) {
                registry.set_machines(super::machine_data::live());
                self.graph = Some(Arc::new(graph));
                self.registry = Some(Arc::new(registry));
                self.pending = false;
                return self.graph.clone();
            }
        }
        None
    }
}

const LOGGED_DIAGNOSTICS: usize = 200;

fn log_graph(graph: &RecipeGraph) {
    ::log::info!(
        "foundry recipes: generation {} published: {} recipes, {} diagnostics",
        graph.generation,
        graph.recipes.len(),
        graph.diagnostics.len()
    );
    for diagnostic in graph.diagnostics.iter().take(LOGGED_DIAGNOSTICS) {
        ::log::info!(
            "foundry recipes: diagnostic id={} kind={} serializer={}: {}",
            diagnostic.recipe_id.as_deref().unwrap_or("-"),
            diagnostic.kind.as_deref().unwrap_or("-"),
            diagnostic.serializer.as_deref().unwrap_or("-"),
            diagnostic.reason
        );
    }
    let more = graph.diagnostics.len().saturating_sub(LOGGED_DIAGNOSTICS);
    if more > 0 {
        ::log::info!("foundry recipes: ... and {more} more diagnostics");
    }
}

static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot {
    generation: 0,
    pending: false,
    graph: None,
    registry: None,
});

pub fn invalidate() {
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state.invalidate();
}

pub fn resolve_item_tag(generation: u64, id: &str) -> Result<TagMembership, GenerationError> {
    let state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state
        .registry
        .as_ref()
        .ok_or(GenerationError::Mismatch)?
        .resolve_item_tag(generation, id)
        .cloned()
}

pub fn resolve_fluid_tag(generation: u64, id: &str) -> Result<TagMembership, GenerationError> {
    let state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state
        .registry
        .as_ref()
        .ok_or(GenerationError::Mismatch)?
        .resolve_fluid_tag(generation, id)
        .cloned()
}

pub fn checked_debit(generation: u64, input: &Input) -> Result<Debit, GenerationError> {
    let state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state
        .registry
        .as_ref()
        .ok_or(GenerationError::Mismatch)?
        .checked_debit(generation, input)
}

/// None means no current generation has been published or a reload awaits capture.
pub fn snapshot() -> Option<Arc<RecipeGraph>> {
    SNAPSHOT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .graph
        .clone()
}

/// The current recipes with their tags; `None` while a capture is pending.
pub fn registry() -> Option<Arc<RecipeRegistry>> {
    SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner()).registry.clone()
}

pub fn reset() {
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    state.reset();
}

#[cfg(test)]
pub(super) fn publish_for_test() -> u64 {
    let mut state = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    let generation = state.generation;
    state.publish(
        RecipeGraph {
            generation,
            recipes: Vec::new(),
            diagnostics: Vec::new(),
        },
        TagSnapshot::new(generation, HashMap::new(), HashMap::new()),
    );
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
    let mut graph = capture(host, generation, kinds, &|kind| host.recipes_of_type(kind));
    let files = host.list_resources(PackType::ServerData, "recipe", ".json");
    let omitted = omissions(files.iter().map(|id| id.as_str()), &graph.recipes);
    // Omitted ids go right after the generic note so the log cap never hides them.
    graph.diagnostics.splice(1..1, omitted);
    let tags = capture_tags(host, &graph);
    let published = SNAPSHOT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .publish(graph, tags);
    if let Some(graph) = published {
        log_graph(&graph);
    }
}

fn capture(
    host: &dyn Host,
    generation: u64,
    mut kinds: Vec<String>,
    list: &dyn Fn(&str) -> Arc<[mod_api::Recipe]>,
) -> RecipeGraph {
    kinds.sort();
    kinds.dedup();
    let mut graph = RecipeGraph {
        generation,
        recipes: Vec::new(),
        diagnostics: vec![Diagnostic {
            recipe_id: None,
            kind: None,
            serializer: None,
            reason: "Recipes the server API does not list are reported by file id only; it gives no reason.".into(),
        }],
    };
    for kind in kinds {
        for recipe in list(&kind).iter() {
            graph
                .recipes
                .push(extract(host, recipe, &mut graph.diagnostics));
        }
    }
    graph
}

fn omissions<'a>(files: impl Iterator<Item = &'a str>, recipes: &[GraphRecipe]) -> Vec<Diagnostic> {
    let listed: HashSet<&str> = recipes.iter().map(|recipe| recipe.id.as_str()).collect();
    files
        .filter_map(|file| {
            let (namespace, path) = file.split_once(':')?;
            let path = path.strip_prefix("recipe/")?.strip_suffix(".json")?;
            let id = format!("{namespace}:{path}");
            (!listed.contains(id.as_str())).then(|| Diagnostic {
                recipe_id: Some(id),
                kind: None,
                serializer: None,
                reason: "not listed by the server API: rejected, filtered or condition-disabled; reason unavailable".into(),
            })
        })
        .collect()
}

fn capture_tags(host: &dyn Host, graph: &RecipeGraph) -> TagSnapshot {
    fn collect(value: &GraphIngredient, items: &mut HashSet<String>, fluids: &mut HashSet<String>) {
        match value {
            GraphIngredient::ItemTag(id) => {
                items.insert(id.clone());
            }
            GraphIngredient::FluidTag(id) => {
                fluids.insert(id.clone());
            }
            GraphIngredient::AnyOf(parts) | GraphIngredient::AllOf(parts) => {
                for part in parts {
                    collect(part, items, fluids);
                }
            }
            GraphIngredient::Difference { base, excluded } => {
                collect(base, items, fluids);
                collect(excluded, items, fluids);
            }
            _ => {}
        }
    }
    fn capture(
        host: &dyn Host,
        registry: &str,
        mut names: HashSet<String>,
    ) -> HashMap<String, TagMembership> {
        let registry = Identifier::parse(registry).expect("constant registry identifier");
        if let Some(known) = host.tags().registry_tag_names(&registry) {
            names.extend(known.into_iter().map(|id| id.as_str().to_owned()));
        }
        names
            .into_iter()
            .map(|name| {
                let membership = match Identifier::parse(&name) {
                    Ok(id) => match host.tags().registry_tag(&registry, &id) {
                        TagMembers::Missing => TagMembership::Missing,
                        TagMembers::Members(values) => TagMembership::Members(
                            values
                                .into_iter()
                                .map(|id| id.as_str().to_owned())
                                .collect(),
                        ),
                        _ => TagMembership::Unavailable,
                    },
                    Err(_) => TagMembership::Unavailable,
                };
                (name, membership)
            })
            .collect()
    }
    let (mut items, mut fluids) = (HashSet::new(), HashSet::new());
    for recipe in &graph.recipes {
        for input in recipe.inputs.iter().flatten() {
            collect(&input.ingredient, &mut items, &mut fluids);
        }
        for output in recipe.outputs.iter().flatten() {
            collect(&output.ingredient, &mut items, &mut fluids);
        }
    }
    TagSnapshot::new(
        graph.generation,
        capture(host, "minecraft:item", items),
        capture(host, "minecraft:fluid", fluids),
    )
}

type Enumerate = dyn Fn(
    &dyn Host,
    &mod_api::Ingredient,
) -> Result<Arc<[ItemKey]>, mod_api::item::crafting::IngredientKeysError>;

fn ingredient(host: &dyn Host, value: &mod_api::Ingredient) -> GraphIngredient {
    ingredient_using(host, value, &|host, value| value.item_keys(host))
}

fn ingredient_using(
    host: &dyn Host,
    value: &mod_api::Ingredient,
    enumerate: &Enumerate,
) -> GraphIngredient {
    if value.custom.is_some() || value.rule.is_some() {
        return GraphIngredient::Unknown;
    }
    if let Some((shape, children)) = &value.children {
        let mut parts: Vec<_> = children
            .iter()
            .map(|child| ingredient_using(host, child, enumerate))
            .collect();
        return match shape {
            Shape::Compound => GraphIngredient::AnyOf(parts),
            Shape::Intersection => GraphIngredient::AllOf(parts),
            Shape::Difference if parts.len() == 2 => {
                let excluded = parts.pop().unwrap();
                let base = parts.pop().unwrap();
                GraphIngredient::Difference {
                    base: Box::new(base),
                    excluded: Box::new(excluded),
                }
            }
            Shape::CustomDisplay if parts.len() == 1 => parts.pop().unwrap(),
            _ => GraphIngredient::Unknown,
        };
    }
    let Ok(keys) = enumerate(host, value) else {
        return GraphIngredient::Unknown;
    };
    let Some(items) = keys
        .iter()
        .map(|key| {
            key.id(host).map(|id| GraphIngredient::Item {
                id: id.to_owned(),
                metadata: Metadata::IdOnly,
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
        GraphIngredient::AnyOf(items) | GraphIngredient::AllOf(items) => {
            items.iter().any(has_unknown)
        }
        GraphIngredient::Difference { base, excluded } => {
            has_unknown(base) || has_unknown(excluded)
        }
        _ => false,
    }
}

fn source_tag_identity_lost(source: &serde_json::Value, inputs: &[Input]) -> bool {
    fn source_tags(
        value: &serde_json::Value,
        tags: &mut std::collections::BTreeMap<String, usize>,
    ) {
        match value {
            serde_json::Value::String(value) => {
                if let Some(tag) = value.strip_prefix('#') {
                    *tags.entry(tag.to_owned()).or_default() += 1;
                }
            }
            serde_json::Value::Array(values) => {
                values.iter().for_each(|value| source_tags(value, tags))
            }
            serde_json::Value::Object(values) => {
                if let Some(tag) = values.get("tag").and_then(|value| value.as_str()) {
                    *tags
                        .entry(tag.trim_start_matches('#').to_owned())
                        .or_default() += 1;
                }
                values
                    .iter()
                    .filter(|(key, _)| key.as_str() != "tag")
                    .for_each(|(_, value)| source_tags(value, tags));
            }
            _ => {}
        }
    }
    fn retained_tags(
        value: &GraphIngredient,
        tags: &mut std::collections::BTreeMap<String, usize>,
    ) {
        match value {
            GraphIngredient::ItemTag(tag) => {
                *tags.entry(tag.clone()).or_default() += 1;
            }
            GraphIngredient::AnyOf(values) | GraphIngredient::AllOf(values) => {
                values.iter().for_each(|value| retained_tags(value, tags))
            }
            GraphIngredient::Difference { base, excluded } => {
                retained_tags(base, tags);
                retained_tags(excluded, tags);
            }
            _ => {}
        }
    }
    let mut original = std::collections::BTreeMap::new();
    for field in [
        "key",
        "input",
        "material",
        "ingredients",
        "ingredient",
        "template",
        "base",
        "addition",
    ] {
        if let Some(value) = source.get(field) {
            source_tags(value, &mut original);
        }
    }
    let mut retained = std::collections::BTreeMap::new();
    for input in inputs {
        retained_tags(&input.ingredient, &mut retained);
    }
    original
        .iter()
        .any(|(tag, count)| retained.get(tag).copied().unwrap_or(0) < *count)
}

fn source_tag(source: &serde_json::Value) -> Option<&str> {
    if let Some(value) = source.as_str() {
        return value.strip_prefix('#').filter(|tag| !tag.is_empty());
    }
    let object = source.as_object()?;
    if object.len() != 1 {
        return None;
    }
    object
        .get("tag")?
        .as_str()
        .map(|tag| tag.strip_prefix('#').unwrap_or(tag))
        .filter(|tag| !tag.is_empty())
}

fn vanilla_sources<'a>(
    serializer: &str,
    source: &'a serde_json::Value,
    count: usize,
) -> Option<Vec<&'a serde_json::Value>> {
    let sources = match serializer {
        "minecraft:crafting_shaped" => {
            let pattern = source.get("pattern")?.as_array()?;
            let key = source.get("key")?.as_object()?;
            let rows: Vec<&str> = pattern
                .iter()
                .map(|row| row.as_str())
                .collect::<Option<_>>()?;
            let width = rows.first()?.len();
            if width == 0 || rows.iter().any(|row| !row.is_ascii() || row.len() != width) {
                return None;
            }
            let mut values = Vec::new();
            for cell in rows.iter().flat_map(|row| row.bytes()) {
                if cell != b' ' {
                    values.push(key.get(&(cell as char).to_string())?);
                }
            }
            values
        }
        "minecraft:crafting_shapeless" => source.get("ingredients")?.as_array()?.iter().collect(),
        "minecraft:smelting"
        | "minecraft:blasting"
        | "minecraft:smoking"
        | "minecraft:campfire_cooking"
        | "minecraft:stonecutting" => vec![source.get("ingredient")?],
        _ => return None,
    };
    (sources.len() == count).then_some(sources)
}

fn ingredient_with_source_using(
    host: &dyn Host,
    value: &mod_api::Ingredient,
    source: &serde_json::Value,
    enumerate: &Enumerate,
) -> GraphIngredient {
    if value.custom.is_none() && value.rule.is_none() {
        if value.children.is_none() && enumerate(host, value).is_ok() {
            if let Some(tag) = source_tag(source) {
                return GraphIngredient::ItemTag(tag.to_owned());
            }
            if value.children.is_none() {
                if let Some(tags) = source.as_array().and_then(|items| {
                    items
                        .iter()
                        .map(|item| {
                            source_tag(item).map(|tag| GraphIngredient::ItemTag(tag.to_owned()))
                        })
                        .collect::<Option<Vec<_>>>()
                }) {
                    return GraphIngredient::AnyOf(tags);
                }
            }
        }
        if let Some((shape, children)) = &value.children {
            let sources: Option<Vec<&serde_json::Value>> = match shape {
                Shape::Compound | Shape::Intersection => source
                    .get("children")
                    .or_else(|| source.get("ingredients"))
                    .and_then(|v| v.as_array())
                    .map(|v| v.iter().collect()),
                Shape::Difference => source
                    .get("base")
                    .zip(source.get("subtracted"))
                    .map(|(a, b)| vec![a, b]),
                Shape::CustomDisplay => source.get("base").map(|v| vec![v]),
            };
            if let Some(sources) = sources.filter(|s| s.len() == children.len()) {
                let mut parts: Vec<_> = children
                    .iter()
                    .zip(sources)
                    .map(|(child, source)| {
                        ingredient_with_source_using(host, child, source, enumerate)
                    })
                    .collect();
                return match shape {
                    Shape::Compound => GraphIngredient::AnyOf(parts),
                    Shape::Intersection => GraphIngredient::AllOf(parts),
                    Shape::Difference if parts.len() == 2 => {
                        let excluded = parts.pop().unwrap();
                        let base = parts.pop().unwrap();
                        GraphIngredient::Difference {
                            base: Box::new(base),
                            excluded: Box::new(excluded),
                        }
                    }
                    Shape::CustomDisplay if parts.len() == 1 => parts.pop().unwrap(),
                    _ => GraphIngredient::Unknown,
                };
            }
        }
    }
    ingredient_using(host, value, enumerate)
}

pub(crate) fn station(serializer: Option<&str>, kind: &str) -> Option<BlockId> {
    let id = match (kind, serializer) {
        ("powah:energizing", _) => "powah:energizing_orb",
        ("minecraft:crafting", _)
        | (_, Some("minecraft:crafting_shaped" | "minecraft:crafting_shapeless")) => {
            "minecraft:crafting_table"
        }
        ("minecraft:smelting", _) | (_, Some("minecraft:smelting")) => "minecraft:furnace",
        ("minecraft:blasting", _) | (_, Some("minecraft:blasting")) => "minecraft:blast_furnace",
        ("minecraft:smoking", _) | (_, Some("minecraft:smoking")) => "minecraft:smoker",
        ("minecraft:campfire_cooking", _) | (_, Some("minecraft:campfire_cooking")) => {
            "minecraft:campfire"
        }
        ("minecraft:stonecutting", _) | (_, Some("minecraft:stonecutting")) => {
            "minecraft:stonecutter"
        }
        ("minecraft:smithing", _)
        | (_, Some("minecraft:smithing_transform" | "minecraft:smithing_trim")) => {
            "minecraft:smithing_table"
        }
        ("minecraft:brewing", _) => "minecraft:brewing_stand",
        _ => return None,
    };
    Some(BlockId(id.into()))
}

pub(crate) fn powah_input(ingredient: GraphIngredient) -> Input {
    Input {
        ingredient,
        amount: Some(1),
        consumption: Consumption::Consumed,
    }
}

fn vanilla_consumption(serializer: Option<&str>, kind: &str) -> bool {
    matches!(
        (serializer, kind),
        (
            Some("minecraft:crafting_shaped" | "minecraft:crafting_shapeless"),
            "minecraft:crafting"
        ) | (Some("minecraft:smelting"), "minecraft:smelting")
            | (Some("minecraft:blasting"), "minecraft:blasting")
            | (Some("minecraft:smoking"), "minecraft:smoking")
            | (
                Some("minecraft:campfire_cooking"),
                "minecraft:campfire_cooking"
            )
            | (Some("minecraft:stonecutting"), "minecraft:stonecutting")
    )
}

fn input(host: &dyn Host, value: &mod_api::Ingredient, consumption: Consumption) -> Input {
    Input {
        ingredient: ingredient(host, value),
        amount: Some(1),
        consumption,
    }
}

fn sourced_input(
    host: &dyn Host,
    value: &mod_api::Ingredient,
    source: &serde_json::Value,
) -> Input {
    sourced_input_using(host, value, source, &|host, value| value.item_keys(host))
}

fn sourced_input_using(
    host: &dyn Host,
    value: &mod_api::Ingredient,
    source: &serde_json::Value,
    enumerate: &Enumerate,
) -> Input {
    let mut result = Input {
        ingredient: ingredient_with_source_using(host, value, source, enumerate),
        amount: Some(1),
        consumption: Consumption::Consumed,
    };
    let wrapper = serde_json::Value::Object(
        std::iter::once(("ingredient".to_owned(), source.clone())).collect(),
    );
    if source_tag_identity_lost(&wrapper, std::slice::from_ref(&result)) {
        result.ingredient = GraphIngredient::Unknown;
    }
    result
}

fn smithing_inputs(
    host: &dyn Host,
    source: &serde_json::Value,
    slots: [(&str, Option<&mod_api::Ingredient>); 3],
    consumption: Consumption,
    enumerate: &Enumerate,
) -> Vec<Input> {
    slots
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)))
        .map(|(name, value)| {
            let ingredient = match source.get(name) {
                Some(source) => sourced_input_using(host, value, source, enumerate).ingredient,
                None => ingredient_using(host, value, enumerate),
            };
            Input {
                ingredient,
                amount: Some(1),
                consumption,
            }
        })
        .collect()
}

/// `slots` are template, base and addition.
fn smithing_transform(
    host: &dyn Host,
    source: &serde_json::Value,
    slots: [Option<&mod_api::Ingredient>; 3],
    product: Output,
    enumerate: &Enumerate,
) -> (Vec<Input>, Vec<Output>) {
    let [template, base, addition] = slots;
    let inputs = smithing_inputs(
        host,
        source,
        [
            ("template", template),
            ("base", base),
            ("addition", addition),
        ],
        Consumption::Consumed,
        enumerate,
    );
    (inputs, vec![product])
}

/// Output of a recipe template; `None` keeps the input's item, which is not fixed.
fn template_output(item: Option<&str>, amount: Option<u64>) -> Output {
    Output {
        ingredient: item.map_or(GraphIngredient::Unknown, |id| GraphIngredient::Item {
            id: id.to_owned(),
            metadata: Metadata::IdOnly,
        }),
        amount,
        chance: Some(1.0),
    }
}

fn strings(value: &serde_json::Value) -> Option<Vec<&str>> {
    match value {
        serde_json::Value::String(value) => Some(vec![value.as_str()]),
        serde_json::Value::Array(values) => values.iter().map(|value| value.as_str()).collect(),
        _ => None,
    }
    .filter(|values: &Vec<&str>| !values.is_empty())
}

fn potion_metadata(potion: &str) -> Metadata {
    let text = |value: &str| value.encode_utf16().collect::<Vec<u16>>();
    Metadata::Exact {
        components: Some(Nbt::Compound(vec![(
            text("minecraft:potion_contents"),
            Nbt::Compound(vec![(text("potion"), Nbt::String(text(potion)))]),
        )])),
        damage: None,
    }
}

fn brewing_ingredient(value: &serde_json::Value) -> GraphIngredient {
    let Some(items) = value.get("item").and_then(strings) else {
        return GraphIngredient::Unknown;
    };
    let potions = match value.get("potion_contents") {
        None => None,
        Some(contents) => match contents.get("potions") {
            None => None,
            Some(potions) => match strings(potions) {
                Some(potions) => Some(potions),
                None => return GraphIngredient::Unknown,
            },
        },
    };
    let mut choices = Vec::new();
    for item in items {
        match (item.strip_prefix('#'), &potions) {
            (Some(tag), None) => choices.push(GraphIngredient::ItemTag(tag.to_owned())),
            (Some(_), Some(_)) => choices.push(GraphIngredient::Unknown),
            (None, None) => choices.push(GraphIngredient::Item {
                id: item.to_owned(),
                metadata: Metadata::IdOnly,
            }),
            (None, Some(potions)) => {
                choices.extend(potions.iter().map(|potion| GraphIngredient::Item {
                    id: item.to_owned(),
                    metadata: potion_metadata(potion),
                }))
            }
        }
    }
    if choices.len() == 1 {
        choices.remove(0)
    } else {
        GraphIngredient::AnyOf(choices)
    }
}

fn brewing_output(value: &serde_json::Value) -> Option<Output> {
    let id = value.get("id")?.as_str()?;
    let metadata = match value.get("components") {
        None => Metadata::Exact {
            components: None,
            damage: None,
        },
        Some(components) => components
            .as_object()
            .filter(|components| components.len() == 1)
            .and_then(|components| components.get("minecraft:potion_contents")?.as_object())
            .filter(|contents| contents.len() == 1)
            .and_then(|contents| contents.get("potion")?.as_str())
            .map_or(Metadata::Unknown, potion_metadata),
    };
    Some(Output {
        ingredient: GraphIngredient::Item {
            id: id.to_owned(),
            metadata,
        },
        amount: Some(value.get("count").and_then(|v| v.as_u64()).unwrap_or(1)),
        chance: Some(1.0),
    })
}

/// The remainder of every item an ingredient accepts, `None` for an item without one.
type Remainders = dyn Fn(&dyn Host, &mod_api::Ingredient) -> Vec<Option<Output>>;

fn data_remainders(host: &dyn Host, value: &mod_api::Ingredient) -> Vec<Option<Output>> {
    let Ok(keys) = value.item_keys(host) else {
        return Vec::new();
    };
    keys.iter()
        .map(|key| {
            host.item_crafting_remainder(&ItemStack::of(*key))
                .map(|stack| output(host, &stack))
        })
        .collect()
}

const REMAINDER_NOTE: &str = "Crafting remainder outputs are item data; the crafting_remainder hook may change them at runtime.";

fn add_remainders(
    host: &dyn Host,
    slots: &[(&mod_api::Ingredient, Option<u64>)],
    remainders: &Remainders,
    outputs: &mut Vec<Output>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut added = false;
    for (ingredient, amount) in slots {
        let mut candidates = remainders(host, ingredient).into_iter();
        let Some(first) = candidates.next() else {
            continue;
        };
        let rest = if candidates.all(|other| other == first) {
            first.map(|mut rest| {
                rest.amount = rest.amount.zip(*amount).map(|(each, slots)| each * slots);
                rest
            })
        } else {
            Some(Output {
                ingredient: GraphIngredient::Unknown,
                amount: None,
                chance: None,
            })
        };
        if let Some(rest) = rest {
            outputs.push(rest);
            added = true;
        }
    }
    if added && !diagnostics.iter().any(|d| d.reason == REMAINDER_NOTE) {
        diagnostics.push(Diagnostic {
            recipe_id: None,
            kind: None,
            serializer: None,
            reason: REMAINDER_NOTE.into(),
        });
    }
}

type ParseIngredient = dyn Fn(&dyn Host, &str) -> Option<mod_api::Ingredient>;

fn add_reagent_remainder(
    host: &dyn Host,
    reagent: Option<&serde_json::Value>,
    parse: &ParseIngredient,
    remainders: &Remainders,
    outputs: &mut Vec<Output>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(parsed) = reagent
        .and_then(|reagent| reagent.get("item"))
        .and_then(|item| parse(host, &item.to_string()))
    else {
        return;
    };
    add_remainders(host, &[(&parsed, Some(1))], remainders, outputs, diagnostics);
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
            metadata: Metadata::Exact {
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

/// The host's JSON is `mod_api::serde_json::Value`; the pure core decoder uses this crate's own
/// `serde_json`. In the packaged mod build those are different crates, so convert through text.
/// Only recipe kinds the vanilla and Powah branches did not handle reach this.
/// `::serde_json` is the crate's own; plain `serde_json` here is `mod_api`'s, via `use mod_api::*`.
fn core_json(value: &mod_api::serde_json::Value) -> Option<::serde_json::Value> {
    ::serde_json::from_str(&value.to_string()).ok()
}

fn extract(
    host: &dyn Host,
    recipe: &mod_api::Recipe,
    diagnostics: &mut Vec<Diagnostic>,
) -> GraphRecipe {
    extract_using(
        host,
        recipe,
        &|host, json| host.recipe_ingredient(json).ok().flatten(),
        diagnostics,
    )
}

fn extract_using(
    host: &dyn Host,
    recipe: &mod_api::Recipe,
    parse: &ParseIngredient,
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
    let plain = vanilla_consumption(serializer.as_deref(), &recipe.kind)
        && serializer.as_deref() != Some("minecraft:stonecutting");
    let mut mod_decoded = false;
    if recipe.kind == "powah:energizing" {
        if let Some(values) = recipe.json.get("ingredients").and_then(|v| v.as_array()) {
            result.inputs = Some(
                values
                    .iter()
                    .map(|value| {
                        parse(host, &value.to_string())
                            .map_or_else(
                                || powah_input(GraphIngredient::Unknown),
                                |parsed| sourced_input(host, &parsed, value),
                            )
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
        result.energy = recipe.json.get("energy").and_then(|v| v.as_u64());
    } else if recipe.kind == "minecraft:brewing" {
        // One reagent brews up to three bottles; this row is the single-bottle brew.
        result.inputs = ["input", "reagent"]
            .into_iter()
            .map(|field| {
                recipe.json.get(field).map(|value| Input {
                    ingredient: brewing_ingredient(value),
                    amount: Some(1),
                    consumption: Consumption::Consumed,
                })
            })
            .collect();
        result.outputs = recipe
            .json
            .get("output")
            .and_then(brewing_output)
            .map(|output| vec![output]);
        if let Some(outputs) = &mut result.outputs {
            add_reagent_remainder(
                host,
                recipe.json.get("reagent"),
                parse,
                &data_remainders,
                outputs,
                diagnostics,
            );
        }
    } else if plain && recipe.rule.is_none() {
        let sources = vanilla_sources(
            serializer.as_deref().unwrap_or_default(),
            &recipe.json,
            recipe.ingredients.len(),
        );
        result.inputs = Some(match sources {
            Some(sources) => recipe
                .ingredients
                .iter()
                .zip(sources)
                .map(|(value, source)| sourced_input(host, value, source))
                .collect(),
            None => recipe
                .ingredients
                .iter()
                .map(|v| input(host, v, Consumption::Consumed))
                .collect(),
        });
        let mut outputs: Vec<_> = recipe.results.iter().map(|v| output(host, v)).collect();
        if recipe.kind == "minecraft:crafting" {
            let slots: Vec<_> = recipe.ingredients.iter().map(|v| (v, Some(1))).collect();
            add_remainders(host, &slots, &data_remainders, &mut outputs, diagnostics);
        }
        result.outputs = Some(outputs);
    } else if let Some(RecipeRule::Stonecutting {
        input: source,
        result: product,
    }) = &recipe.rule
        && vanilla_consumption(serializer.as_deref(), &recipe.kind)
    {
        result.inputs = Some(vec![
            match vanilla_sources("minecraft:stonecutting", &recipe.json, 1) {
                Some(sources) => sourced_input(host, source, sources[0]),
                None => input(host, source, Consumption::Consumed),
            },
        ]);
        result.outputs = Some(vec![output(host, product)]);
    } else if let Some(RecipeRule::Transmute {
        input: source,
        material,
        min,
        max,
        add_count,
        result: product,
    }) = &recipe.rule
    {
        let materials = (min == max).then_some(*min as u64);
        let slot = |field: &str, value: &mod_api::Ingredient| match recipe.json.get(field) {
            Some(source) => sourced_input(host, value, source),
            None => input(host, value, Consumption::Consumed),
        };
        let mut material_input = slot("material", material);
        material_input.amount = materials;
        result.inputs = Some(vec![slot("input", source), material_input]);
        let count = u64::from(product.count);
        let amount = if *add_count {
            materials.map(|materials| count + materials)
        } else {
            Some(count)
        };
        let mut outputs = vec![template_output(product.item.as_deref(), amount)];
        add_remainders(
            host,
            &[(source, Some(1)), (material, materials)],
            &data_remainders,
            &mut outputs,
            diagnostics,
        );
        result.outputs = Some(outputs);
    } else if let Some(RecipeRule::SmithingTransform {
        template,
        base,
        addition,
        result: product,
    }) = &recipe.rule
    {
        let (inputs, outputs) = smithing_transform(
            host,
            &recipe.json,
            [template.as_ref(), Some(base), addition.as_ref()],
            template_output(product.item.as_deref(), Some(u64::from(product.count))),
            &|host, value| value.item_keys(host),
        );
        result.inputs = Some(inputs);
        result.outputs = Some(outputs);
    } else if let Some(RecipeRule::SmithingTrim {
        template,
        base,
        addition,
        ..
    }) = &recipe.rule
    {
        result.inputs = Some(smithing_inputs(
            host,
            &recipe.json,
            [
                ("template", Some(template)),
                ("base", Some(base)),
                ("addition", Some(addition)),
            ],
            Consumption::Consumed,
            &|host, value| value.item_keys(host),
        ));
    } else if let Some(decoded) = core_json(&recipe.json)
        .and_then(|json| crate::core::recipes::mod_decode::decode(&recipe.kind, &json))
    {
        mod_decoded = true;
        result.inputs = Some(decoded.inputs);
        result.outputs = Some(decoded.outputs);
        result.station = decoded.station.or(result.station);
        result.time_ticks = decoded.time_ticks.or(result.time_ticks);
        result.energy = decoded.energy;
        diagnostics.extend(decoded.diagnostics.into_iter().map(|reason| Diagnostic {
            recipe_id: Some(recipe.id.clone()),
            kind: Some(recipe.kind.clone()),
            serializer: serializer.clone(),
            reason,
        }));
    }
    // #706: machine rows. A row's block stands for its recipe type where no known block does.
    let table = super::machine_data::live();
    if let Some(block) = table.station(&recipe.kind) {
        if result.station.as_ref().is_none_or(|s| table.row(&s.0).is_none()) {
            result.station = Some(BlockId(block.to_owned()));
        }
        if result.inputs.is_none()
            && let Some(decoded) = core_json(&recipe.json).and_then(|json| crate::core::recipes::mod_decode::generic(&json))
        {
            mod_decoded = true;
            result.inputs = Some(decoded.inputs);
            result.outputs = Some(decoded.outputs);
            result.time_ticks = decoded.time_ticks.or(result.time_ticks);
            result.energy = decoded.energy;
        }
    }
    if recipe.kind == "powah:energizing" {
        diagnostics.push(Diagnostic {
            recipe_id: Some(recipe.id.clone()),
            kind: Some(recipe.kind.clone()),
            serializer: serializer.clone(),
            reason: "Powah energizing time depends on the rods around the orb.".into(),
        });
    }
    if result.inputs.is_none() || result.outputs.is_none() {
        diagnostics.push(Diagnostic { recipe_id: Some(recipe.id.clone()), kind: Some(recipe.kind.clone()), serializer,
            reason: "Recipe has dynamic or mod-defined semantics unavailable as fixed inputs and outputs.".into() });
    }
    if result
        .inputs
        .as_ref()
        .is_some_and(|items| items.iter().any(|item| has_unknown(&item.ingredient)))
    {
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
    if result
        .outputs
        .as_ref()
        .is_some_and(|items| items.iter().any(|item| has_unknown(&item.ingredient)))
    {
        diagnostics.push(Diagnostic {
            recipe_id: Some(recipe.id.clone()),
            kind: Some(recipe.kind.clone()),
            serializer: recipe
                .json
                .get("type")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            reason: "An output item identity is unavailable from the SDK.".into(),
        });
    }
    // A mod decoder reads tags from its own fields.
    let tag_lost = !mod_decoded
        && result
            .inputs
            .as_ref()
            .is_some_and(|items| source_tag_identity_lost(&recipe.json, items));
    if tag_lost {
        if let Some(inputs) = &mut result.inputs {
            for input in inputs {
                input.ingredient = GraphIngredient::Unknown;
            }
        }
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
#[path = "../core/recipes/vanilla_26_3_extraction_tests.rs"]
mod vanilla_26_3_extraction_tests;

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

    fn tags(generation: u64) -> TagSnapshot {
        TagSnapshot::new(generation, HashMap::new(), HashMap::new())
    }

    #[test]
    fn reload_invalidates_and_rejects_stale_publication() {
        let mut state = Snapshot::default();
        state.invalidate();
        state.publish(graph(1), tags(1));
        assert_eq!(state.graph.as_ref().unwrap().generation, 1);
        state.invalidate();
        assert!(state.graph.is_none());
        assert!(state.registry.is_none());
        state.publish(graph(1), tags(1));
        assert!(state.graph.is_none());
        state.publish(graph(2), tags(2));
        assert_eq!(state.graph.as_ref().unwrap().generation, 2);
        assert!(!state.pending);
    }

    #[test]
    fn mismatched_tag_generation_cannot_publish() {
        let mut state = Snapshot::default();
        state.invalidate();
        state.publish(graph(1), tags(2));
        assert!(state.pending);
        assert!(state.registry.is_none());
        assert!(state.graph.is_none());
    }

    #[test]
    fn gross_debit_requires_a_verified_serializer_and_kind() {
        assert!(vanilla_consumption(
            Some("minecraft:crafting_shaped"),
            "minecraft:crafting"
        ));
        assert!(vanilla_consumption(
            Some("minecraft:stonecutting"),
            "minecraft:stonecutting"
        ));
        assert!(!vanilla_consumption(
            Some("minecraft:smelting"),
            "example:custom"
        ));
        assert!(!vanilla_consumption(
            Some("minecraft:smithing_transform"),
            "minecraft:smithing"
        ));
    }

    #[test]
    fn vanilla_source_slots_preserve_pattern_order_and_repeated_tags() {
        let source = serde_json::json!({
            "pattern": ["A B", " BA"],
            "key": {"A": {"tag": "c:ingots/iron"}, "B": "#c:gems"}
        });
        let slots = vanilla_sources("minecraft:crafting_shaped", &source, 4).unwrap();
        assert_eq!(
            slots
                .iter()
                .map(|value| source_tag(value))
                .collect::<Vec<_>>(),
            vec![
                Some("c:ingots/iron"),
                Some("c:gems"),
                Some("c:gems"),
                Some("c:ingots/iron")
            ]
        );
        assert!(vanilla_sources("minecraft:crafting_shaped", &source, 3).is_none());
        let unknown_symbol = serde_json::json!({"pattern": ["AB"], "key": {"A": "#c:ingots"}});
        assert!(vanilla_sources("minecraft:crafting_shaped", &unknown_symbol, 2).is_none());
        let uneven = serde_json::json!({"pattern": ["A", "AA"], "key": {"A": "#c:ingots"}});
        assert!(vanilla_sources("minecraft:crafting_shaped", &uneven, 3).is_none());
    }

    #[test]
    fn shapeless_and_cooking_sources_preserve_each_occurrence() {
        let source = serde_json::json!({"ingredients": ["#c:ores", {"tag": "c:gems"}, "#c:ores"]});
        let slots = vanilla_sources("minecraft:crafting_shapeless", &source, 3).unwrap();
        assert_eq!(
            slots
                .iter()
                .map(|value| source_tag(value))
                .collect::<Vec<_>>(),
            vec![Some("c:ores"), Some("c:gems"), Some("c:ores")]
        );
        assert!(vanilla_sources("minecraft:crafting_shapeless", &source, 2).is_none());
        let cooking = serde_json::json!({"ingredient": {"tag": "c:raw_materials/iron"}});
        let slots = vanilla_sources("minecraft:smelting", &cooking, 1).unwrap();
        assert_eq!(source_tag(slots[0]), Some("c:raw_materials/iron"));
        assert!(vanilla_sources("minecraft:smelting", &cooking, 2).is_none());
        assert_eq!(
            source_tag(&serde_json::json!({"tag": "c:ores", "components": {}})),
            None
        );
    }

    #[test]
    fn source_tags_without_enumeration_remain_unknown() {
        let host = mod_api::testing::FakeHost::new();
        let value = mod_api::Ingredient::of(vec![]);
        let source = serde_json::json!({"tag": "c:ores"});
        let unavailable = |_: &dyn Host, _: &mod_api::Ingredient| {
            Err(mod_api::item::crafting::IngredientKeysError::UnknownItem)
        };
        assert_eq!(
            ingredient_with_source_using(&host, &value, &source, &unavailable),
            GraphIngredient::Unknown
        );
    }

    #[test]
    fn reset_rejects_inflight_capture_even_after_another_invalidation() {
        let mut state = Snapshot::default();
        state.invalidate();
        let old = state.generation;
        state.reset();
        state.invalidate();
        state.publish(graph(old), tags(old));
        assert!(state.graph.is_none());
        assert!(state.pending);
        let current = state.generation;
        state.publish(graph(current), tags(current));
        assert!(state.graph.is_some());
    }

    #[test]
    fn a_recipe_type_only_a_machine_row_names_gets_its_block_and_fields() {
        let mut table = (**crate::core::recipes::machines::Machines::builtin()).clone();
        table.insert_json(r#"[{"block": "test:kiln", "recipe": "test:firing", "input": [0], "output": [1]}]"#).unwrap();
        crate::engine::machine_data::publish(table);
        let json = serde_json::json!({"type": "test:firing", "ingredient": "test:clay", "result": "test:brick"});
        let recipe = mod_api::Recipe::new("test:brick", "test:firing", Arc::new(json));
        let extracted = extract_using(&mod_api::testing::FakeHost::new(), &recipe, &|_, _| None, &mut Vec::new());
        assert_eq!(extracted.station, Some(BlockId("test:kiln".into())));
        assert_eq!((extracted.inputs.map(|i| i.len()), extracted.outputs.map(|o| o.len())), (Some(1), Some(1)));
    }

    #[test]
    fn the_pack_energized_steel_file_reads_as_an_orb_recipe() {
        let text = include_str!("../../tests/fixtures/pack_recipes/powah/energizing/energized_steel.json");
        let mut json: serde_json::Value = serde_json::from_str(text).unwrap();
        // The fake host has no items to make the result of.
        json.as_object_mut().unwrap().remove("result");
        let recipe = mod_api::Recipe::new("powah:energizing/energized_steel", "powah:energizing", Arc::new(json));
        let extracted = extract_using(&mod_api::testing::FakeHost::new(), &recipe, &|_, _| None, &mut Vec::new());
        assert_eq!(extracted.station, Some(BlockId("powah:energizing_orb".into())));
        assert_eq!(extracted.inputs.map(|inputs| inputs.len()), Some(2));
        assert_eq!(extracted.energy, Some(10_000));
    }

    #[test]
    fn powah_takes_one_item_per_listed_ingredient() {
        let json = serde_json::json!({
            "type": "powah:energizing",
            "ingredients": ["#c:gems/emerald", "#c:gems/emerald"],
            "energy": 1000
        });
        let recipe = mod_api::Recipe::new("powah:energizing/x", "powah:energizing", Arc::new(json));
        let mut diagnostics = Vec::new();
        let extracted = extract_using(
            &mod_api::testing::FakeHost::new(),
            &recipe,
            // The fake host can't list an ingredient's items, so none is parsed.
            &|_, _| None,
            &mut diagnostics,
        );
        let inputs = extracted.inputs.unwrap();
        assert_eq!(inputs.len(), 2);
        assert!(inputs.iter().all(|input| input.amount == Some(1)));
        assert_eq!(extracted.energy, Some(1000));
        assert_eq!(extracted.time_ticks, None);
        let input = powah_input(GraphIngredient::ItemTag("c:ores/iron".into()));
        assert_eq!(input.amount, Some(1));
        assert_eq!(input.consumption, Consumption::Consumed);
    }

    #[test]
    fn parsed_shapes_and_source_tags_survive_without_a_backend() {
        let host = mod_api::testing::FakeHost::new();
        let mut outer = mod_api::Ingredient::of(vec![]);
        outer.children = Some((
            Shape::Difference,
            vec![
                mod_api::Ingredient::of(vec![]),
                mod_api::Ingredient::of(vec![]),
            ],
        ));
        let source = serde_json::json!({"type":"neoforge:difference", "base":"#c:ores", "subtracted":"#c:ores/gold"});
        let unavailable = |_: &dyn Host, _: &mod_api::Ingredient| {
            Err(mod_api::item::crafting::IngredientKeysError::UnknownItem)
        };
        assert_eq!(
            ingredient_with_source_using(&host, &outer, &source, &unavailable),
            GraphIngredient::Difference {
                base: Box::new(GraphIngredient::Unknown),
                excluded: Box::new(GraphIngredient::Unknown),
            }
        );
        let mut restricted = mod_api::Ingredient::of(vec![]);
        restricted.rule = Some(Box::new(
            mod_api::item::crafting::IngredientRule::Components {
                patch: Compound::default(),
                removed: Vec::new(),
                strict: false,
            },
        ));
        let mut intersection = mod_api::Ingredient::of(vec![]);
        intersection.children = Some((Shape::Intersection, vec![restricted]));
        assert_eq!(
            ingredient(&host, &intersection),
            GraphIngredient::AllOf(vec![GraphIngredient::Unknown])
        );
    }

    #[test]
    fn tag_loss_diagnostic_only_flags_source_tags_missing_from_inputs() {
        let tagged = serde_json::json!({"ingredients": ["#c:ores", "minecraft:iron_ingot"]});
        let item = Input {
            ingredient: GraphIngredient::Item {
                id: "minecraft:iron_ingot".into(),
                metadata: Metadata::Unknown,
            },
            amount: Some(1),
            consumption: Consumption::Unknown,
        };
        let tag = powah_input(GraphIngredient::ItemTag("c:ores".into()));
        assert!(!source_tag_identity_lost(&tagged, &[tag, item.clone()]));
        assert!(source_tag_identity_lost(&tagged, &[item.clone()]));
        assert!(!source_tag_identity_lost(
            &serde_json::json!({"ingredient":"minecraft:iron_ingot"}),
            &[item]
        ));
        assert!(!source_tag_identity_lost(
            &serde_json::json!({"result":"#c:not_an_input"}),
            &[]
        ));
        let repeated =
            serde_json::json!({"ingredients": ["#c:ores", ["#c:ores", "minecraft:iron_ingot"]]});
        let retained = powah_input(GraphIngredient::ItemTag("c:ores".into()));
        let flattened = powah_input(GraphIngredient::AnyOf(vec![GraphIngredient::Item {
            id: "minecraft:iron_ingot".into(),
            metadata: Metadata::Unknown,
        }]));
        assert!(source_tag_identity_lost(
            &repeated,
            &[retained.clone(), flattened]
        ));
        assert!(!source_tag_identity_lost(
            &repeated,
            &[retained.clone(), retained]
        ));
    }

    #[test]
    fn station_counts_distinguish_supported_recipes() {
        let examples = [
            (Some("minecraft:smelting"), "minecraft:smelting"),
            (Some("minecraft:smelting"), "minecraft:smelting"),
            (Some("minecraft:blasting"), "minecraft:blasting"),
            (None, "powah:energizing"),
            (None, "example:unknown"),
        ];
        let mut counts = std::collections::BTreeMap::new();
        for (serializer, kind) in examples {
            let key = station(serializer, kind)
                .map_or_else(|| "unspecified".to_owned(), |s| format!("{s:?}"));
            *counts.entry(key).or_insert(0) += 1;
        }
        assert_eq!(counts.values().sum::<usize>(), 5);
        assert_eq!(counts.get("unspecified"), Some(&1));
        assert_eq!(counts.values().filter(|&&count| count == 2).count(), 1);
        assert_eq!(counts.len(), 4);
    }

    fn cooking(id: &str, ticks: u32) -> mod_api::Recipe {
        let json = serde_json::json!({"type": "minecraft:smelting"});
        let mut recipe = mod_api::Recipe::new(id, "minecraft:smelting", Arc::new(json));
        recipe.cooking_time = Some(ticks);
        recipe
    }

    fn captured(generation: u64, recipes: Vec<mod_api::Recipe>) -> RecipeGraph {
        let host = mod_api::testing::FakeHost::new();
        let recipes: Arc<[mod_api::Recipe]> = recipes.into();
        capture(
            &host,
            generation,
            vec!["minecraft:smelting".into()],
            &|_| recipes.clone(),
        )
    }

    #[test]
    fn reload_replaces_an_overridden_recipe() {
        let mut state = Snapshot::default();
        state.invalidate();
        state.publish(captured(1, vec![cooking("test:x", 200)]), tags(1));
        state.invalidate();
        assert!(state.graph.is_none());
        state.publish(captured(2, vec![cooking("test:x", 100)]), tags(2));
        let graph = state.graph.as_ref().unwrap();
        assert_eq!(graph.generation, 2);
        assert_eq!(graph.recipes.len(), 1);
        assert_eq!(graph.recipes[0].time_ticks, Some(100));
    }

    #[test]
    fn reload_drops_a_removed_recipe() {
        let mut state = Snapshot::default();
        state.invalidate();
        let first = captured(1, vec![cooking("test:x", 200), cooking("test:y", 200)]);
        state.publish(first, tags(1));
        state.invalidate();
        state.publish(captured(2, vec![cooking("test:y", 200)]), tags(2));
        let graph = state.graph.as_ref().unwrap();
        assert!(graph.recipes.iter().all(|recipe| recipe.id != "test:x"));
        let debit = Input {
            ingredient: GraphIngredient::Unknown,
            amount: Some(1),
            consumption: Consumption::Consumed,
        };
        assert_eq!(
            state.registry.as_ref().unwrap().checked_debit(1, &debit),
            Err(GenerationError::Mismatch)
        );
    }

    #[test]
    fn capture_reads_only_the_server_listing() {
        let host = mod_api::testing::FakeHost::new();
        let asked = Mutex::new(Vec::new());
        let kinds = ["b:kind", "a:kind", "b:kind"].map(str::to_owned).to_vec();
        let graph = capture(&host, 1, kinds, &|kind| {
            asked.lock().unwrap().push(kind.to_owned());
            vec![cooking(&format!("{kind}_recipe"), 1)].into()
        });
        assert_eq!(*asked.lock().unwrap(), ["a:kind", "b:kind"]);
        let ids: Vec<_> = graph.recipes.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a:kind_recipe", "b:kind_recipe"]);
        let missing = omissions(
            ["a:recipe/kind_recipe.json", "a:recipe/sub/gone.json"].into_iter(),
            &graph.recipes,
        );
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].recipe_id.as_deref(), Some("a:sub/gone"));
    }

    #[test]
    fn recipe_source_has_no_client_surface() {
        let _: fn(&dyn ServerHost) = refresh;
        let source = include_str!("recipes.rs");
        let production = source.split("mod tests {").next().unwrap();
        for name in ["ClientHost", "RecipeView", "recipes_received"] {
            assert!(!production.contains(name), "{name}");
        }
    }

    #[test]
    fn repeated_tag_loss_marks_inputs_and_diagnoses() {
        let json = serde_json::json!({
            "type": "test:custom", "ingredients": ["#c:ores", "#c:ores"]
        });
        let mut recipe = mod_api::Recipe::new("test:x", "minecraft:stonecutting", Arc::new(json));
        let mut flattened = mod_api::Ingredient::of(vec![]);
        flattened.children = Some((Shape::Compound, vec![]));
        recipe.rule = Some(RecipeRule::SmithingTrim {
            template: flattened.clone(),
            base: flattened.clone(),
            addition: flattened,
            pattern: RecipeTrimPattern::Reference("test:p".into()),
        });
        let mut diagnostics = Vec::new();
        let extracted = extract(
            &mod_api::testing::FakeHost::new(),
            &recipe,
            &mut diagnostics,
        );
        let inputs = extracted.inputs.unwrap();
        assert!(
            inputs
                .iter()
                .all(|i| i.ingredient == GraphIngredient::Unknown)
        );
        let tagged: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.reason.starts_with("An ingredient tag"))
            .collect();
        assert_eq!(tagged.len(), 1);
        assert_eq!(tagged[0].recipe_id.as_deref(), Some("test:x"));
    }

    #[test]
    fn smithing_transform_keeps_tags_and_result() {
        let host = mod_api::testing::FakeHost::new();
        let source =
            serde_json::json!({"template": "#t", "base": "#c:swords", "addition": "#c:ingots"});
        let value = mod_api::Ingredient::of(vec![]);
        let empty = |_: &dyn Host, _: &mod_api::Ingredient| Ok(Arc::<[ItemKey]>::from([]));
        let (inputs, outputs) = smithing_transform(
            &host,
            &source,
            [Some(&value), Some(&value), Some(&value)],
            template_output(Some("minecraft:netherite_sword"), Some(1)),
            &empty,
        );
        assert_eq!(
            inputs.iter().map(|i| &i.ingredient).collect::<Vec<_>>(),
            [
                &GraphIngredient::ItemTag("t".into()),
                &GraphIngredient::ItemTag("c:swords".into()),
                &GraphIngredient::ItemTag("c:ingots".into())
            ]
        );
        assert!(
            inputs
                .iter()
                .all(|i| i.consumption == Consumption::Consumed)
        );
        assert_eq!(outputs.len(), 1);
        assert_eq!(
            outputs[0].ingredient,
            GraphIngredient::Item {
                id: "minecraft:netherite_sword".into(),
                metadata: Metadata::IdOnly,
            }
        );
    }

    #[test]
    fn brewing_recipe_has_stand_inputs_and_output() {
        let json: serde_json::Value = serde_json::from_str(include_str!(
            "../core/recipes/fixtures/vanilla_26_3/brewing_potion_water_nether_wart.json"
        ))
        .unwrap();
        let recipe = mod_api::Recipe::new(
            "minecraft:brewing/potion_water_nether_wart",
            "minecraft:brewing",
            Arc::new(json),
        );
        let mut diagnostics = Vec::new();
        let extracted = extract_using(
            &mod_api::testing::FakeHost::new(),
            &recipe,
            &|_, _| None,
            &mut diagnostics,
        );
        assert_eq!(
            extracted.station,
            Some(BlockId("minecraft:brewing_stand".into()))
        );
        let inputs = extracted.inputs.unwrap();
        assert_eq!(
            inputs[0].ingredient,
            GraphIngredient::Item {
                id: "minecraft:potion".into(),
                metadata: potion_metadata("minecraft:water"),
            }
        );
        assert_eq!(
            inputs[1].ingredient,
            GraphIngredient::Item {
                id: "minecraft:nether_wart".into(),
                metadata: Metadata::IdOnly,
            }
        );
        assert_eq!(
            extracted.outputs.unwrap()[0].ingredient,
            GraphIngredient::Item {
                id: "minecraft:potion".into(),
                metadata: potion_metadata("minecraft:awkward"),
            }
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn special_crafting_is_on_the_crafting_table() {
        assert_eq!(
            station(Some("minecraft:crafting_transmute"), "minecraft:crafting"),
            Some(BlockId("minecraft:crafting_table".into()))
        );
    }

    #[test]
    fn crafting_remainders_are_outputs_noted_once() {
        let host = mod_api::testing::FakeHost::new();
        let value = mod_api::Ingredient::of(vec![]);
        let bucket = template_output(Some("minecraft:bucket"), Some(1));
        let remainder = bucket.clone();
        let remainders = move |_: &dyn Host, _: &mod_api::Ingredient| vec![Some(remainder.clone())];
        let (mut outputs, mut diagnostics) = (Vec::new(), Vec::new());
        for _ in 0..2 {
            add_remainders(
                &host,
                &[(&value, Some(1))],
                &remainders,
                &mut outputs,
                &mut diagnostics,
            );
        }
        assert_eq!(outputs, [bucket.clone(), bucket]);
        assert_eq!(diagnostics.len(), 1);
    }

    #[test]
    fn brewing_reagent_returns_its_container() {
        let host = mod_api::testing::FakeHost::new();
        let bottle = template_output(Some("minecraft:glass_bottle"), Some(1));
        let remainder = bottle.clone();
        let remainders = move |_: &dyn Host, _: &mod_api::Ingredient| vec![Some(remainder.clone())];
        let parse = |_: &dyn Host, json: &str| {
            (json == "\"minecraft:dragon_breath\"").then(|| mod_api::Ingredient::of(vec![]))
        };
        let reagent = serde_json::json!({"item": "minecraft:dragon_breath"});
        let (mut outputs, mut diagnostics) = (Vec::new(), Vec::new());
        add_reagent_remainder(
            &host,
            Some(&reagent),
            &parse,
            &remainders,
            &mut outputs,
            &mut diagnostics,
        );
        assert_eq!(outputs, [bottle]);
        assert_eq!(diagnostics.len(), 1);
    }

    #[test]
    fn mod_recipe_kinds_go_through_the_mod_decoder() {
        let json = serde_json::json!({
            "type": "ae2:charger",
            "ingredient": "ae2:certus_quartz_crystal",
            "result": {"id": "ae2:charged_certus_quartz_crystal"}
        });
        let recipe = mod_api::Recipe::new("ae2:charger/test", "ae2:charger", Arc::new(json));
        let mut diagnostics = Vec::new();
        let extracted = extract(
            &mod_api::testing::FakeHost::new(),
            &recipe,
            &mut diagnostics,
        );
        assert_eq!(extracted.station, Some(BlockId("ae2:charger".into())));
        assert_eq!(extracted.inputs.map(|inputs| inputs.len()), Some(1));
        assert_eq!(extracted.outputs.map(|outputs| outputs.len()), Some(1));
    }
}
