use super::*;

const KILN: &str =
    r#"[{"block": "test:kiln", "recipe": "test:firing", "input": [0], "output": [1]}]"#;

#[test]
fn the_shipped_rows_load_and_name_their_stations() {
    let shipped = Machines::builtin();
    assert_eq!(
        shipped.station("minecraft:smelting"),
        Some("minecraft:furnace")
    );
    assert!(shipped.runs("minecraft:furnace", "ironfurnaces:netherite_furnace"));
    assert!(!shipped.runs("minecraft:furnace", "minecraft:blast_furnace"));
    assert_eq!(
        shipped.row("powah:energizing_orb").unwrap().slots(),
        [0, 1, 2, 3, 4, 5, 6]
    );
}

#[test]
fn a_later_row_replaces_its_block_and_a_bad_file_adds_nothing() {
    let mut table = Machines::default();
    table.insert_json(KILN).unwrap();
    table.insert_json(&KILN.replace("[1]", "[2]")).unwrap();
    assert_eq!(table.row("test:kiln").unwrap().output, [2]);
    let no_output = r#"[{"block": "test:oven", "recipe": "test:firing", "input": [0], "output": [1]},
        {"block": "test:kiln", "recipe": "test:firing", "input": [0]}]"#;
    assert!(table.insert_json(no_output).is_err());
    assert!(table.row("test:oven").is_none());
    assert!(table.insert_json(&KILN.replace("input", "imput")).is_err());
}

#[test]
fn a_row_cannot_take_over_what_is_made_by_hand() {
    let mut table = Machines::default();
    for recipe in ["minecraft:crafting", "minecraft:stonecutting", "minecraft:smithing", "minecraft:brewing"] {
        assert!(table.insert_json(&KILN.replace("test:firing", recipe)).is_err(), "{recipe}");
    }
    assert!(table.row("test:kiln").is_none());
}
