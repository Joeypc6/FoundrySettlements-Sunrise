use serde_json::{Value, json};

use super::super::{Consumption, Ingredient, Metadata};
use super::{Decoded, decode, generic};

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
    assert_eq!((d.time_ticks, d.energy), (Some(117), Some(2020)));
    assert_eq!(d.diagnostics, ["time and AE are without speed cards"]);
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
    assert_eq!((d.time_ticks, d.energy), (Some(50), Some(1600)));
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
    assert_eq!((d.time_ticks, d.energy), (Some(100), Some(20000)));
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
        "bloodmagic:altar",
        "bloodmagic:alchemytable",
        "bloodmagic:arc",
        "bloodmagic:array",
        "sunnyevolution:fusion_crafting",
        "ironfurnaces:generator_blasting",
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

// BloodMagic-Sunrise data/bloodmagic/recipe/weak_activation_crystal.json
#[test]
fn altar_time_is_cost_over_rate() {
    let d = run(
        "bloodmagic:altar",
        json!({"type": "bloodmagic:altar", "input": "bloodmagic:lavacrystal",
            "output": {"id": "bloodmagic:activationcrystalweak"}, "upgradeLevel": 2,
            "altarSyphon": 10001, "consumptionRate": 20, "drainRate": 10}),
    );
    assert_eq!(
        inputs(&d),
        [(item("bloodmagic:lavacrystal"), Some(1), Consumption::Consumed)]
    );
    assert_eq!(
        outputs(&d),
        [(item("bloodmagic:activationcrystalweak"), Some(1))]
    );
    assert_eq!(d.station.unwrap().0, "bloodmagic:altar");
    assert_eq!((d.time_ticks, d.energy), (Some(501), None));
}

#[test]
fn alchemy_table_keeps_the_sigil_and_leaves_component_results_unknown() {
    let d = run(
        "bloodmagic:alchemytable",
        json!({"type": "bloodmagic:alchemytable",
            "input": ["bloodmagic:watersigil", "#c:ingots/copper"],
            "output": {"id": "minecraft:potion", "count": 3, "components": {}},
            "syphon": 2000, "ticks": 100, "upgradeLevel": 4}),
    );
    assert_eq!(
        inputs(&d),
        [
            (item("bloodmagic:watersigil"), Some(1), Consumption::Reusable),
            (
                Ingredient::ItemTag("c:ingots/copper".into()),
                Some(1),
                Consumption::Consumed
            ),
        ]
    );
    assert_eq!(d.outputs[0].amount, Some(3));
    assert_eq!(
        d.outputs[0].ingredient,
        Ingredient::Item {
            id: "minecraft:potion".into(),
            metadata: Metadata::Unknown
        }
    );
    assert_eq!(d.time_ticks, Some(100));
}

// BloodMagic-Sunrise data/bloodmagic/recipe/arc/weakbloodshard_tau.json
#[test]
fn reaction_chamber_keeps_the_tool_and_reads_chances_and_fluids() {
    let d = run(
        "bloodmagic:arc",
        json!({"type": "bloodmagic:arc", "input": "bloodmagic:strong_tau", "inputsize": 2,
            "tool": "#bloodmagic:arc/reverter", "inputFluid": {"fluid": "minecraft:water", "amount": 500},
            "output": {"id": "bloodmagic:weakbloodshard"},
            "addedoutput": [{"output": {"id": "bloodmagic:weakbloodshard"},
                "chance": 0.2, "mainchance": 0.0}]}),
    );
    assert_eq!(
        inputs(&d),
        [
            (item("bloodmagic:strong_tau"), Some(2), Consumption::Consumed),
            (
                Ingredient::ItemTag("bloodmagic:arc/reverter".into()),
                Some(1),
                Consumption::Reusable
            ),
            (fluid("minecraft:water"), Some(500), Consumption::Consumed),
        ]
    );
    let chances: Vec<_> = d.outputs.iter().map(|o| o.chance).collect();
    assert_eq!(chances, [Some(1.0), Some(0.2)]);
    assert_eq!(d.time_ticks, Some(200));
}

#[test]
fn alchemy_array_and_soulforge_slots_and_times() {
    let array = |texture: &str| {
        run(
            "bloodmagic:array",
            json!({"texture": texture, "baseinput": "bloodmagic:reagentwater",
                "addedinput": "bloodmagic:blankslate", "output": {"id": "bloodmagic:watersigil"}}),
        )
    };
    let plain = array("bloodmagic:textures/models/alchemyarrays/watersigil.png");
    assert_eq!((plain.inputs.len(), plain.time_ticks), (2, Some(200)));
    let binding = array("bloodmagic:textures/models/alchemyarrays/bindingarray.png");
    assert_eq!(binding.time_ticks, Some(300));

    let forge = run(
        "bloodmagic:soulforge",
        json!({"input0": "bloodmagic:vengefulcrystal", "input1": "minecraft:sand",
            "output": {"id": "bloodmagic:vengefuldemoncrystal"}, "minimumDrain": 1200.0, "drain": 100.0}),
    );
    assert_eq!((forge.inputs.len(), forge.time_ticks), (2, Some(100)));
    assert_eq!(forge.station.unwrap().0, "bloodmagic:soulforge");
}

#[test]
fn flask_recipes_take_the_flask_and_their_catalysts() {
    let d = run(
        "bloodmagic:flask_potionflasktransform",
        json!({"input": ["bloodmagic:simplecatalyst", "minecraft:gunpowder"],
            "output": {"id": "bloodmagic:alchemy_flask_throwable"}, "syphon": 1000, "ticks": 200}),
    );
    assert_eq!(d.inputs.len(), 3);
    assert!(matches!(&d.inputs[2].ingredient, Ingredient::AnyOf(flasks) if flasks.len() == 3));
    assert_eq!(d.outputs.len(), 1);
    assert_eq!(d.time_ticks, Some(200));

    let d = run(
        "bloodmagic:flask_potioncycle",
        json!({"input": ["bloodmagic:cyclingcatalyst"], "ticks": 50, "syphon": 500}),
    );
    assert_eq!((d.inputs.len(), d.outputs.len()), (2, 0));
}

// SunnyEvolution-Sunrise data/sunnyevolution/recipe/tools/radiant_sword.json
#[test]
fn fusion_reads_catalyst_kept_ingredients_energy_and_tier_time() {
    let d = run(
        "sunnyevolution:fusion_crafting",
        json!({"result": {"id": "sunnyevolution:radiant_sword", "count": 1},
            "catalyst": {"ingredient": "sunnyevolution:corona_sword", "count": 1},
            "ingredients": [{"ingredient": "#c:ingots/netherite"},
                {"ingredient": "sunnyevolution:corona_core", "consume": false}],
            "tier": "radiant", "energy": 32000000}),
    );
    assert_eq!(
        inputs(&d),
        [
            (item("sunnyevolution:corona_sword"), Some(1), Consumption::Consumed),
            (
                Ingredient::ItemTag("c:ingots/netherite".into()),
                Some(1),
                Consumption::Consumed
            ),
            (item("sunnyevolution:corona_core"), Some(1), Consumption::Reusable),
        ]
    );
    assert_eq!((d.time_ticks, d.energy), (Some(140), Some(32_000_000)));
    assert_eq!(d.station.unwrap().0, "sunnyevolution:fusion_core");
}

#[test]
fn generator_fuel_and_living_downgrade_make_no_item() {
    let d = run(
        "ironfurnaces:generator_blasting",
        json!({"energy": 10000, "ingredient": "#c:dusts/redstone"}),
    );
    assert_eq!((d.inputs.len(), d.outputs.len(), d.energy), (1, 0, None));
    assert!(d.diagnostics[0].contains("10000 FE"));
    let d = run(
        "bloodmagic:livingdowngrade",
        json!({"input": "minecraft:water_bucket", "resource": "bloodmagic:swim_decrease"}),
    );
    assert_eq!((d.inputs.len(), d.outputs.len()), (1, 0));
}

#[test]
fn a_machine_rows_recipe_is_read_by_the_common_field_names() {
    let d = generic(&json!({"ingredients": ["test:clay", {"ingredient": "#test:sand", "count": 2}],
        "results": [{"id": "test:brick", "count": 3}, {"item": "test:ash", "chance": 0.5}], "time": 40, "energy": 9}))
    .unwrap();
    assert_eq!(
        inputs(&d),
        [
            (item("test:clay"), Some(1), Consumption::Consumed),
            (Ingredient::ItemTag("test:sand".into()), Some(2), Consumption::Consumed),
        ]
    );
    assert_eq!(outputs(&d), [(item("test:brick"), Some(3)), (item("test:ash"), Some(1))]);
    assert_eq!((d.outputs[1].chance, d.time_ticks, d.energy), (Some(0.5), Some(40), Some(9)));
    // `ingredient` is one slot: a list there is a choice.
    let d = generic(&json!({"ingredient": ["test:clay", "test:mud"], "result": "test:brick"})).unwrap();
    assert_eq!(inputs(&d).len(), 1);
    assert_eq!(outputs(&d), [(item("test:brick"), Some(1))]);
    let d = generic(&json!({})).unwrap();
    assert_eq!((&d.inputs[0].ingredient, &d.outputs[0].ingredient), (&Ingredient::Unknown, &Ingredient::Unknown));
}

#[test]
fn a_recipe_that_needs_a_fluid_or_a_catalyst_is_left_unread() {
    for json in [
        json!({"ingredients": ["test:clay"], "fluid_input": {"fluid": "minecraft:water"}, "result": "test:brick"}),
        json!({"ingredients": ["test:clay"], "catalyst": {"item": "test:seed"}, "result": "test:brick"}),
        json!({"inputs": [{"item": "test:clay"}, {"fluidTag": "c:water"}], "result": "test:brick"}),
    ] {
        assert_eq!(generic(&json), None, "{json}");
    }
}
