//! Decoders for mod recipe JSON whose typed server fields stay empty.

use serde_json::Value;

use super::{BlockId, Consumption, Ingredient, Input, Metadata, Output};

#[cfg(test)]
#[path = "mod_decode_tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub station: Option<BlockId>,
    pub time_ticks: Option<u64>,
    pub energy: Option<u64>,
    pub diagnostics: Vec<String>, // reasons; caller wraps in Diagnostic with recipe id/kind
}

/// Some(..) only for kinds this module knows; None = not a known mod kind (caller keeps its generic path).
pub fn decode(kind: &str, json: &Value) -> Option<Decoded> {
    let mut decoded = match kind {
        "ae2:inscriber" => inscriber(json),
        "ae2:charger" => charger(json),
        "ae2:transform" => transform(json),
        "ae2:entropy" => entropy(json),
        "ae2:matter_cannon" => empty(None).note("ammo table, not a recipe"),
        "advanced_ae:reaction" => reaction(json),
        _ => return None,
    };
    let unread = decoded
        .inputs
        .iter()
        .any(|i| i.ingredient == Ingredient::Unknown)
        || decoded
            .outputs
            .iter()
            .any(|o| o.ingredient == Ingredient::Unknown);
    if unread {
        decoded = decoded.note("missing or unreadable ingredient or result fields");
    }
    Some(decoded)
}

impl Decoded {
    fn note(mut self, reason: impl Into<String>) -> Self {
        self.diagnostics.push(reason.into());
        self
    }
}

fn empty(station: Option<&str>) -> Decoded {
    Decoded {
        inputs: Vec::new(),
        outputs: Vec::new(),
        station: station.map(|id| BlockId(id.to_owned())),
        time_ticks: None,
        energy: None,
        diagnostics: Vec::new(),
    }
}

// One unit per slot: ae2-sunrise src/inscriber.rs takes `count() - 1` from each used slot.
fn inscriber(json: &Value) -> Decoded {
    let mut decoded = empty(Some("ae2:inscriber")).note("time and energy are set in code");
    let mode = json.get("mode").and_then(Value::as_str);
    let (middle, press) = match mode {
        Some("press") => (Consumption::Consumed, Consumption::Consumed),
        Some("inscribe") => (Consumption::Consumed, Consumption::Reusable),
        _ => {
            decoded = decoded.note("unknown inscriber mode");
            (Consumption::Unknown, Consumption::Unknown)
        }
    };
    let slots = json.get("ingredients");
    for (name, consumption) in [("top", press), ("middle", middle), ("bottom", press)] {
        let slot = slots.and_then(|s| s.get(name));
        if slot.is_some() || name == "middle" {
            decoded
                .inputs
                .push(input(item_ingredient(slot), Some(1), consumption));
        }
    }
    decoded.outputs.push(item_result(json.get("result")));
    decoded
}

// One item in, one out: ae2-sunrise src/world.rs:343-350.
fn charger(json: &Value) -> Decoded {
    let mut decoded = empty(Some("ae2:charger")).note("time and energy are set in code");
    let ingredient = item_ingredient(json.get("ingredient"));
    decoded
        .inputs
        .push(input(ingredient, Some(1), Consumption::Consumed));
    decoded.outputs.push(item_result(json.get("result")));
    decoded
}

// One item per listed ingredient: ae2-sunrise src/world.rs:517-538.
fn transform(json: &Value) -> Decoded {
    let mut decoded = empty(None);
    match json.get("ingredients").and_then(Value::as_array) {
        Some(list) => decoded.inputs.extend(
            list.iter()
                .map(|v| input(item_ingredient(Some(v)), Some(1), Consumption::Consumed)),
        ),
        None => decoded
            .inputs
            .push(input(Ingredient::Unknown, None, Consumption::Consumed)),
    }
    decoded.outputs.push(item_result(json.get("result")));
    let circumstance = json.get("circumstance");
    let field = |name| {
        circumstance
            .and_then(|c| c.get(name))
            .and_then(Value::as_str)
    };
    let reason = match (field("type"), field("tag")) {
        (Some("fluid"), Some(tag)) => format!("made in-world in a fluid tagged {tag}"),
        (Some("explosion"), _) => "made in-world by an explosion".to_owned(),
        _ => "made in-world under an unread circumstance".to_owned(),
    };
    decoded.note(reason)
}

// Block states become item ids (every shipped block input is also an item); the diagnostic marks them as in-world.
fn entropy(json: &Value) -> Decoded {
    let mode = json
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let mut decoded = empty(None).note(format!(
        "in-world {mode} by using ae2:entropy_manipulator (1600 AE, set in code); block ids stand for placed blocks"
    ));
    let (ingredient, amount) = world_state(json.get("input"));
    decoded
        .inputs
        .push(input(ingredient, amount, Consumption::Consumed));
    let output = json.get("output");
    let drops = output
        .and_then(|o| o.get("drops"))
        .and_then(Value::as_array);
    let state = output.filter(|o| o.get("block").is_some() || o.get("fluid").is_some());
    if state.is_some() || drops.is_none() {
        let (ingredient, amount) = world_state(state);
        // Turning into air makes nothing.
        if !matches!(&ingredient, Ingredient::Item { id, .. } if id == "minecraft:air") {
            decoded.outputs.push(made(ingredient, amount));
        }
    }
    // One item per drop entry: ae2-sunrise src/world.rs:620-624.
    decoded.outputs.extend(
        drops
            .into_iter()
            .flatten()
            .map(|d| made(item_ingredient(Some(d)), Some(1))),
    );
    decoded
}

// Shape: ae2-sunrise src/addons/advanced_ae/recipes/mod.rs `parse`.
fn reaction(json: &Value) -> Decoded {
    let mut decoded = empty(Some("advanced_ae:reaction_chamber")).note("energy in AE, not FE");
    match json.get("input_items").and_then(Value::as_array) {
        Some(list) => decoded.inputs.extend(list.iter().map(|entry| {
            let amount = entry.get("amount").and_then(Value::as_u64);
            let ingredient = item_ingredient(entry.get("ingredient"));
            input(ingredient, amount, Consumption::Consumed)
        })),
        None => decoded
            .inputs
            .push(input(Ingredient::Unknown, None, Consumption::Consumed)),
    }
    let fluid = json.get("fluid").and_then(|f| f.get("fluidStack"));
    decoded.inputs.push(input(
        fluid_ingredient(fluid.and_then(|f| f.get("FluidName"))),
        fluid.and_then(|f| f.get("Amount")).and_then(Value::as_u64),
        Consumption::Consumed,
    ));
    let output = json.get("output");
    let id = output.and_then(|o| o.get("id"));
    let ingredient = match output.and_then(|o| o.get("#c")).and_then(Value::as_str) {
        Some("ae2:i") => item_ingredient(id),
        Some("ae2:f") => fluid_ingredient(id),
        _ => Ingredient::Unknown,
    };
    let amount = output.and_then(|o| o.get("#")).and_then(Value::as_u64);
    decoded.outputs.push(made(ingredient, amount));
    decoded.energy = json.get("energy").and_then(Value::as_u64);
    decoded
}

fn input(ingredient: Ingredient, amount: Option<u64>, consumption: Consumption) -> Input {
    Input {
        ingredient,
        amount,
        consumption,
    }
}

fn made(ingredient: Ingredient, amount: Option<u64>) -> Output {
    Output {
        ingredient,
        amount,
        chance: Some(1.0),
    }
}

// A missing count is 1: ae2-sunrise src/inscriber.rs:71 and src/world.rs:397.
fn item_result(result: Option<&Value>) -> Output {
    let ingredient = item_ingredient(result.and_then(|r| r.get("id")));
    let amount = match result.and_then(|r| r.get("count")) {
        Some(count) => count.as_u64(),
        None => result.map(|_| 1),
    };
    made(ingredient, amount)
}

/// A block or fluid in the world; a placed block counts as one, a fluid carries no amount.
fn world_state(state: Option<&Value>) -> (Ingredient, Option<u64>) {
    let id = |name| state.and_then(|s| s.get(name)).and_then(|v| v.get("id"));
    match (id("block"), id("fluid")) {
        (Some(block), None) => (item_ingredient(Some(block)), Some(1)),
        (None, Some(fluid)) => (fluid_ingredient(Some(fluid)), None),
        _ => (Ingredient::Unknown, None),
    }
}

fn namespaced(id: &str) -> Option<String> {
    let (namespace, path) = id.split_once(':')?;
    (!namespace.is_empty() && !path.is_empty()).then(|| id.to_owned())
}

fn item_ingredient(value: Option<&Value>) -> Ingredient {
    ingredient(value, "item", &Ingredient::ItemTag, &|id| {
        Ingredient::Item {
            id,
            metadata: Metadata::IdOnly,
        }
    })
}

fn fluid_ingredient(value: Option<&Value>) -> Ingredient {
    ingredient(value, "fluid", &Ingredient::FluidTag, &|id| {
        Ingredient::Fluid {
            id,
            metadata: Metadata::IdOnly,
        }
    })
}

/// "#tag", "ns:id", {"tag"}, {key} or a list of those; anything else is Unknown.
fn ingredient(
    value: Option<&Value>,
    key: &str,
    tag: &dyn Fn(String) -> Ingredient,
    exact: &dyn Fn(String) -> Ingredient,
) -> Ingredient {
    let parsed = match value {
        Some(Value::String(s)) => match s.strip_prefix('#') {
            Some(name) => namespaced(name).map(tag),
            None => namespaced(s).map(exact),
        },
        Some(Value::Object(object)) => match (object.get(key), object.get("tag")) {
            (Some(Value::String(id)), None) => namespaced(id).map(exact),
            (None, Some(Value::String(name))) => namespaced(name).map(tag),
            _ => None,
        },
        Some(Value::Array(list)) if !list.is_empty() => Some(Ingredient::AnyOf(
            list.iter()
                .map(|v| ingredient(Some(v), key, tag, exact))
                .collect(),
        )),
        _ => None,
    };
    parsed.unwrap_or(Ingredient::Unknown)
}
