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
        "bloodmagic:altar" => altar(json),
        "bloodmagic:alchemytable" => alchemy_table(json),
        "bloodmagic:arc" => arc(json),
        "bloodmagic:array" => array(json),
        "bloodmagic:soulforge" => soulforge(json),
        "bloodmagic:flask_potioneffect"
        | "bloodmagic:flask_potionlength"
        | "bloodmagic:flask_potionpotency"
        | "bloodmagic:flask_potiontransform"
        | "bloodmagic:flask_potionfill"
        | "bloodmagic:flask_potioncycle"
        | "bloodmagic:flask_potionflasktransform" => flask(json),
        "bloodmagic:livingdowngrade" => living_downgrade(json),
        "sunnyevolution:fusion_crafting" => fusion(json),
        "ironfurnaces:generator_blasting" => generator(json),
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

/// A field for something colonists cannot put into a machine, anywhere in the recipe.
fn needs_more_than_items(json: &Value) -> bool {
    match json {
        Value::Object(fields) => fields.iter().any(|(key, value)| {
            let key = key.to_ascii_lowercase();
            key.contains("fluid") || key.contains("catalyst") || needs_more_than_items(value)
        }),
        Value::Array(list) => list.iter().any(needs_more_than_items),
        _ => false,
    }
}

/// A recipe type only a machine row names, read by the common field names; one item where no count is said.
/// `None`: it names a fluid or a catalyst, so its items alone would never make the machine produce.
pub fn generic(json: &Value) -> Option<Decoded> {
    if needs_more_than_items(json) {
        return None;
    }
    let mut decoded = empty(None);
    let find = |names: [&str; 2]| names.iter().find_map(|&name| json.get(name));
    let amount = |v: &Value| v.get("count").map_or(Some(1), Value::as_u64);
    let taken = |v: &Value| input(item_ingredient(Some(v.get("ingredient").unwrap_or(v))), amount(v), Consumption::Consumed);
    // `ingredient` is one slot (a list there is a choice); `ingredients` is one entry a slot.
    match find(["ingredients", "inputs"]) {
        Some(Value::Array(list)) => decoded.inputs.extend(list.iter().map(taken)),
        other => decoded.inputs.push(other.or_else(|| find(["ingredient", "input"])).map_or_else(
            || input(Ingredient::Unknown, None, Consumption::Consumed),
            taken,
        )),
    }
    let given = |v: &Value| {
        let id = if v.is_string() { Some(v) } else { v.get("id").or_else(|| v.get("item")) };
        let mut output = made(item_ingredient(id), amount(v));
        output.chance = v.get("chance").map_or(Some(1.0), Value::as_f64);
        output
    };
    match find(["results", "outputs"]).or_else(|| find(["result", "output"])) {
        Some(Value::Array(list)) => decoded.outputs.extend(list.iter().map(given)),
        Some(one) => decoded.outputs.push(given(one)),
        None => decoded.outputs.push(made(Ingredient::Unknown, None)),
    }
    decoded.time_ticks = find(["time", "processing_time"]).or_else(|| find(["cooking_time", "cookingtime"])).and_then(Value::as_u64);
    decoded.energy = json.get("energy").and_then(Value::as_u64);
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
    let mut decoded = empty(Some("ae2:inscriber")).note("time and AE are without speed cards");
    // ae2-sunrise src/inscriber.rs: 101 ticks of 20 AE, then 16 for the press.
    decoded.time_ticks = Some(117);
    decoded.energy = Some(2020);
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
    let mut decoded = empty(Some("ae2:charger"))
        .note("a full charger has a 1 in 5 chance every 10 ticks; time is the average");
    // ae2-sunrise src/world.rs `charger_tick`: CHARGER_MAX AE a crystal.
    decoded.time_ticks = Some(50);
    decoded.energy = Some(1600);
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
    // ae2-sunrise addons/advanced_ae/reaction/logic.rs: 200 progress, 2 a tick without cards.
    decoded.time_ticks = Some(100);
    decoded
}

// Shape and behaviour: BloodMagic-Sunrise src/{altar.rs,altar_block.rs}. Time is per item with no runes.
fn altar(json: &Value) -> Decoded {
    let mut decoded = empty(Some("bloodmagic:altar"));
    decoded.inputs.push(one(json.get("input")));
    decoded.outputs.push(item_result(json.get("output")));
    let need = json.get("altarSyphon").and_then(Value::as_u64);
    let rate = json.get("consumptionRate").and_then(Value::as_u64);
    decoded.time_ticks = need
        .zip(rate.filter(|rate| *rate > 0))
        .map(|(need, rate)| need.div_ceil(rate));
    let tier = number(json, "upgradeLevel");
    decoded.note(format!(
        "costs {} LP, altar tier index {tier}; runes change the time",
        need.unwrap_or(0)
    ))
}

// Slot use: BloodMagic-Sunrise src/table.rs `consume_inputs`; the two sigils are its KEPT_INPUTS.
fn alchemy_table(json: &Value) -> Decoded {
    let mut decoded = empty(Some("bloodmagic:alchemytable"));
    decoded.inputs = list(json, "input");
    for input in &mut decoded.inputs {
        if matches!(&input.ingredient, Ingredient::Item { id, .. }
            if id == "bloodmagic:watersigil" || id == "bloodmagic:lavasigil")
        {
            input.consumption = Consumption::Reusable;
        }
    }
    decoded.outputs.push(item_result(json.get("output")));
    decoded.time_ticks = json.get("ticks").and_then(Value::as_u64);
    let note = format!(
        "costs {} LP, orb tier {}; containers and worn tools come back, decided in code",
        number(json, "syphon"),
        number(json, "upgradeLevel")
    );
    decoded.note(note)
}

// BloodMagic-Sunrise src/arc.rs: a plain tool works at speed 1 and takes 200 ticks.
fn arc(json: &Value) -> Decoded {
    let mut decoded = empty(Some("bloodmagic:alchemicalreactionchamber"));
    let size = json.get("inputsize").and_then(Value::as_u64).unwrap_or(1);
    decoded.inputs.push(input(
        item_ingredient(json.get("input")),
        Some(size.max(1)),
        Consumption::Consumed,
    ));
    decoded.inputs.push(input(
        item_ingredient(json.get("tool")),
        Some(1),
        Consumption::Reusable,
    ));
    let tank = |name| {
        json.get(name).map(|fluid| {
            (
                fluid_ingredient(fluid.get("fluid")),
                fluid.get("amount").and_then(Value::as_u64),
            )
        })
    };
    if let Some((ingredient, amount)) = tank("inputFluid") {
        decoded
            .inputs
            .push(input(ingredient, amount, Consumption::Consumed));
    }
    decoded.outputs.push(item_result(json.get("output")));
    let added = json.get("addedoutput").and_then(Value::as_array);
    for extra in added.into_iter().flatten() {
        let chance = |name| extra.get(name).and_then(Value::as_f64).unwrap_or(0.0);
        let mut output = item_result(extra.get("output"));
        output.chance = Some((chance("mainchance") + chance("chance")).min(1.0));
        decoded.outputs.push(output);
    }
    if let Some((ingredient, amount)) = tank("outputFluid") {
        decoded.outputs.push(made(ingredient, amount));
    }
    decoded.time_ticks = Some(200);
    decoded.note("the tool loses durability; better tools change speed and extra chances")
}

// BloodMagic-Sunrise src/array.rs CRAFTING_TICKS and BINDING_TICKS.
fn array(json: &Value) -> Decoded {
    let mut decoded = empty(Some("bloodmagic:alchemyarray"));
    decoded.inputs.push(one(json.get("baseinput")));
    decoded.inputs.push(one(json.get("addedinput")));
    let binding = json
        .get("texture")
        .and_then(Value::as_str)
        .is_some_and(|t| t.ends_with("/bindingarray.png"));
    decoded.time_ticks = Some(if binding { 300 } else { 200 });
    // The day and night arrays make nothing.
    if json.get("output").is_some() {
        decoded.outputs.push(item_result(json.get("output")));
    }
    decoded.note("drawn on the ground with arcane ashes")
}

// BloodMagic-Sunrise src/forge.rs: four optional slots, 100 ticks.
fn soulforge(json: &Value) -> Decoded {
    let mut decoded = empty(Some("bloodmagic:soulforge"));
    decoded.inputs = ["input0", "input1", "input2", "input3"]
        .into_iter()
        .filter_map(|name| json.get(name))
        .map(|value| one(Some(value)))
        .collect();
    decoded.outputs.push(item_result(json.get("output")));
    decoded.time_ticks = Some(100);
    let note = format!(
        "needs {} demon will and drains {}",
        json.get("minimumDrain").and_then(Value::as_f64).unwrap_or(0.0),
        json.get("drain").and_then(Value::as_f64).unwrap_or(0.0)
    );
    decoded.note(note)
}

// BloodMagic-Sunrise src/flask.rs: the flask in the table is changed, its contents worked out in code.
fn flask(json: &Value) -> Decoded {
    let mut decoded = empty(Some("bloodmagic:alchemytable"));
    decoded.inputs = list(json, "input");
    let flasks = [
        "bloodmagic:alchemy_flask",
        "bloodmagic:alchemy_flask_throwable",
        "bloodmagic:alchemy_flask_lingering",
    ];
    let any = flasks.map(|id| Ingredient::Item {
        id: id.to_owned(),
        metadata: Metadata::IdOnly,
    });
    decoded.inputs.push(input(
        Ingredient::AnyOf(any.to_vec()),
        Some(1),
        Consumption::Consumed,
    ));
    if json.get("output").is_some() {
        let mut output = item_result(json.get("output"));
        if let Ingredient::Item { metadata, .. } = &mut output.ingredient {
            *metadata = Metadata::Unknown;
        }
        decoded.outputs.push(output);
    }
    decoded.time_ticks = json.get("ticks").and_then(Value::as_u64);
    let note = format!(
        "changes the flask's effects in code; costs {} LP",
        number(json, "syphon")
    );
    decoded.note(note)
}

fn living_downgrade(json: &Value) -> Decoded {
    let mut decoded = empty(None);
    decoded.inputs.push(one(json.get("input")));
    decoded.note("a living armour downgrade, not a crafted item")
}

// SunnyEvolution-Sunrise src/game/fusion.rs; ticks are the default `fusion_craft_ticks` of the recipe's tier.
fn fusion(json: &Value) -> Decoded {
    let mut decoded = empty(Some("sunnyevolution:fusion_core"));
    let catalyst = json.get("catalyst");
    let count = match catalyst.and_then(|c| c.get("count")) {
        Some(count) => count.as_u64(),
        None => Some(1),
    };
    decoded.inputs.push(input(
        item_ingredient(catalyst.and_then(|c| c.get("ingredient"))),
        count,
        Consumption::Consumed,
    ));
    match json.get("ingredients").and_then(Value::as_array) {
        Some(list) => decoded.inputs.extend(list.iter().map(|entry| {
            let kept = entry.get("consume").and_then(Value::as_bool) == Some(false);
            let consumption = if kept {
                Consumption::Reusable
            } else {
                Consumption::Consumed
            };
            input(
                item_ingredient(entry.get("ingredient")),
                Some(1),
                consumption,
            )
        })),
        None => decoded
            .inputs
            .push(input(Ingredient::Unknown, None, Consumption::Consumed)),
    }
    decoded.outputs.push(item_result(json.get("result")));
    decoded.energy = json.get("energy").and_then(Value::as_u64);
    decoded.time_ticks = match json.get("tier").and_then(Value::as_str) {
        Some("solarium") => Some(300),
        Some("corona") => Some(220),
        Some("radiant") => Some(140),
        Some("eclipse") => Some(60),
        _ => None,
    };
    decoded.note("higher tier injectors and the config change the time")
}

// ironfurnaces-sunrise src/recipes.rs: the item burns into energy, so there is no product and no cost.
fn generator(json: &Value) -> Decoded {
    let mut decoded = empty(None);
    decoded.inputs.push(one(json.get("ingredient")));
    let note = format!(
        "an Iron Furnaces generator burns this into {} FE; time depends on the furnace",
        number(json, "energy")
    );
    decoded.note(note)
}

fn one(value: Option<&Value>) -> Input {
    input(item_ingredient(value), Some(1), Consumption::Consumed)
}

fn list(json: &Value, name: &str) -> Vec<Input> {
    match json.get(name).and_then(Value::as_array) {
        Some(list) => list.iter().map(|value| one(Some(value))).collect(),
        None => vec![input(Ingredient::Unknown, None, Consumption::Consumed)],
    }
}

fn number(json: &Value, name: &str) -> u64 {
    json.get(name).and_then(Value::as_u64).unwrap_or(0)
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
pub(crate) fn item_result(result: Option<&Value>) -> Output {
    let ingredient = item_ingredient(result.and_then(|r| r.get("id")));
    let amount = match result.and_then(|r| r.get("count")) {
        Some(count) => count.as_u64(),
        None => result.map(|_| 1),
    };
    let mut output = made(ingredient, amount);
    if result.is_some_and(|r| r.get("components").is_some())
        && let Ingredient::Item { metadata, .. } = &mut output.ingredient
    {
        *metadata = Metadata::Unknown;
    }
    output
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

pub(crate) fn item_ingredient(value: Option<&Value>) -> Ingredient {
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
