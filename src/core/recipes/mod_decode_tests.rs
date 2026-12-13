use serde_json::{Value, json};

use super::super::{Consumption, Ingredient, Metadata};
use super::{Decoded, decode};

fn item(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.to_owned(),
        metadata: Metadata::IdOnly,
    }
}

fn fluid(id: &str) -> Ingredient {
    Ingredient::Fluid {
        id: id.to_owned(),
        metadata: Metadata::IdOnly,
    }
}

fn run(kind: &str, value: Value) -> Decoded {
    decode(kind, &value).expect("known kind")
}

fn inputs(d: &Decoded) -> Vec<(Ingredient, Option<u64>, Consumption)> {
    d.inputs
        .iter()
        .map(|i| (i.ingredient.clone(), i.amount, i.consumption))
        .collect()
}

fn outputs(d: &Decoded) -> Vec<(Ingredient, Option<u64>)> {
    d.outputs
        .iter()
        .map(|o| (o.ingredient.clone(), o.amount))
        .collect()
}

// ae2-sunrise data/ae2/recipe/inscriber/engineering_processor_print.json
#[test]
fn inscriber_inscribe_keeps_the_press() {
    let d = run(
        "ae2:inscriber",
        json!({"type": "ae2:inscriber", "ingredients": {"middle": "#c:diamonds",
            "top": "ae2:engineering_processor_press"}, "mode": "inscribe",
            "result": {"id": "ae2:printed_engineering_processor"}}),
    );
    assert_eq!(
        inputs(&d),
        [
            (
                item("ae2:engineering_processor_press"),
                Some(1),
                Consumption::Reusable
            ),
            (
                Ingredient::ItemTag("c:diamonds".into()),
                Some(1),
                Consumption::Consumed
            ),
        ]
    );
    assert_eq!(
        outputs(&d),
        [(item("ae2:printed_engineering_processor"), Some(1))]
    );
    assert_eq!(d.station.unwrap().0, "ae2:inscriber");
    assert_eq!((d.time_ticks, d.energy), (None, None));
    assert_eq!(d.diagnostics, ["time and energy are set in code"]);
}

// ae2-sunrise data/ae2/recipe/inscriber/logic_processor.json
#[test]
fn inscriber_press_consumes_all_slots() {
    let d = run(
        "ae2:inscriber",
        json!({"type": "ae2:inscriber", "ingredients": {"bottom": "ae2:printed_silicon",
            "middle": "minecraft:redstone", "top": "ae2:printed_logic_processor"},
            "mode": "press", "result": {"id": "ae2:logic_processor"}}),
    );
    assert_eq!(d.inputs.len(), 3);
    assert!(
        d.inputs
            .iter()
            .all(|i| i.consumption == Consumption::Consumed)
    );
}

// ae2-sunrise data/ae2/recipe/charger/charged_certus_quartz_crystal.json
#[test]
fn charger() {
    let d = run(
        "ae2:charger",
        json!({"type": "ae2:charger", "ingredient": "ae2:certus_quartz_crystal",
            "result": {"id": "ae2:charged_certus_quartz_crystal"}}),
    );
    assert_eq!(
        inputs(&d),
        [(
            item("ae2:certus_quartz_crystal"),
            Some(1),
            Consumption::Consumed
        )]
    );
    assert_eq!(
        outputs(&d),
        [(item("ae2:charged_certus_quartz_crystal"), Some(1))]
    );
    assert_eq!(d.station.unwrap().0, "ae2:charger");
}

// ae2-sunrise data/ae2/recipe/transform/certus_quartz_crystals.json
#[test]
fn transform() {
    let d = run(
        "ae2:transform",
        json!({"type": "ae2:transform", "circumstance": {"type": "fluid", "tag": "minecraft:water"},
            "ingredients": ["ae2:charged_certus_quartz_crystal", "ae2:certus_quartz_dust"],
            "result": {"id": "ae2:certus_quartz_crystal", "count": 2}}),
    );
    assert_eq!(d.inputs.len(), 2);
    assert_eq!(outputs(&d), [(item("ae2:certus_quartz_crystal"), Some(2))]);
    assert_eq!(d.station, None);
    assert_eq!(
        d.diagnostics,
        ["made in-world in a fluid tagged minecraft:water"]
    );
}

// ae2-sunrise data/ae2/recipe/entropy/heat/water_air.json and cool/flowing_water_snowball.json
#[test]
fn entropy() {
    let d = run(
        "ae2:entropy",
        json!({"type": "ae2:entropy", "input": {"fluid": {"id": "minecraft:water"}},
            "mode": "heat", "output": {"block": {"id": "minecraft:air"}}}),
    );
    assert_eq!(
        inputs(&d),
        [(fluid("minecraft:water"), None, Consumption::Consumed)]
    );
    assert!(d.outputs.is_empty());
    assert!(d.diagnostics[0].contains("ae2:entropy_manipulator (1600 AE"));

    let d = run(
        "ae2:entropy",
        json!({"type": "ae2:entropy", "input": {"fluid": {"id": "minecraft:flowing_water"}},
            "mode": "cool", "output": {"drops": [{"item": "minecraft:snowball"}]}}),
    );
    assert_eq!(outputs(&d), [(item("minecraft:snowball"), Some(1))]);
}

// ae2-sunrise data/ae2/recipe/matter_cannon/matter_ball.json
#[test]
fn matter_cannon_has_no_output() {
    let d = run(
        "ae2:matter_cannon",
        json!({"type": "ae2:matter_cannon", "ammo": {"item": "ae2:matter_ball"}, "weight": 32.0}),
    );
    assert!(d.inputs.is_empty() && d.outputs.is_empty());
    assert_eq!(d.diagnostics, ["ammo table, not a recipe"]);
}

// ae2-sunrise data/advanced_ae/recipe/reaction/quantum_infusion.json
#[test]
fn reaction_with_a_fluid_output() {
    let d = run(
        "advanced_ae:reaction",
        json!({"type": "advanced_ae:reaction", "energy": 20000,
            "fluid": {"fluidStack": {"Amount": 4000, "FluidName": "minecraft:water"}},
            "input_items": [{"amount": 1, "ingredient": "advanced_ae:quantum_infused_dust"}],
            "output": {"#": 1000, "#c": "ae2:f", "id": "advanced_ae:quantum_infusion_source"}}),
    );
    assert_eq!(
        inputs(&d),
        [
            (
                item("advanced_ae:quantum_infused_dust"),
                Some(1),
                Consumption::Consumed
            ),
            (fluid("minecraft:water"), Some(4000), Consumption::Consumed),
        ]
    );
    assert_eq!(
        outputs(&d),
        [(fluid("advanced_ae:quantum_infusion_source"), Some(1000))]
    );
    assert_eq!(d.energy, Some(20000));
    assert_eq!(d.station.unwrap().0, "advanced_ae:reaction_chamber");
    assert_eq!(d.diagnostics, ["energy in AE, not FE"]);
}

#[test]
fn unknown_kind_is_left_to_the_caller() {
    assert_eq!(decode("minecraft:smelting", &json!({})), None);
}

#[test]
fn malformed_json_gives_unknown_ingredients() {
    for kind in [
        "ae2:inscriber",
        "ae2:charger",
        "ae2:transform",
        "ae2:entropy",
        "advanced_ae:reaction",
    ] {
        for value in [
            Value::Null,
            json!({"ingredient": 7, "ingredients": 7, "result": []}),
        ] {
            let d = run(kind, value);
            assert!(!d.inputs.is_empty(), "{kind}");
            assert!(
                d.inputs.iter().all(|i| i.ingredient == Ingredient::Unknown),
                "{kind}"
            );
        }
    }
}
