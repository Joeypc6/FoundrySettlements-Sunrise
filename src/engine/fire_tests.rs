//! FIRE-F2: the hooks' decisions and queue, and the engine's small helpers. What the camps do with an entry is in
//! `core/tests/fire_tests.rs` (it needs the block world there).

use super::*;
use crate::core::fire::RIM;

/// A colony one chunk each way around the origin: chunks -1..=1, so blocks -16..=31, and the rim.
fn areas() -> Vec<Footprint> {
    vec![Footprint::claim([0, 64, 0], 1)]
}

const INSIDE: Pos = [0, 64, 0];
const ON_THE_RIM: Pos = [31 + RIM, 64, 0];
const OUTSIDE: Pos = [32 + RIM, 64, 0];

#[test]
fn the_claim_and_its_rim_are_managed_and_nothing_past_it() {
    let areas = areas();
    assert!(managed(&areas, INSIDE));
    assert!(managed(&areas, ON_THE_RIM));
    assert!(!managed(&areas, OUTSIDE));
    assert!(!managed(&[], INSIDE));
}

#[test]
fn an_ignition_is_queued_only_on_managed_ground_with_its_cause() {
    let (areas, mut queue) = (areas(), Vec::new());
    on_ignite(&areas, &mut queue, OUTSIDE, "lava");
    assert!(queue.is_empty());
    on_ignite(&areas, &mut queue, INSIDE, "lava");
    on_ignite(&areas, &mut queue, ON_THE_RIM, "lightning");
    on_ignite(&areas, &mut queue, [1, 64, 0], "flint_and_steel");
    let asks: Vec<Ask> = queue.iter().map(|e| e.ask).collect();
    assert_eq!(asks, [Ask::Adopt(Cause::Lava), Ask::Adopt(Cause::Lightning), Ask::Adopt(Cause::Adopted)]);
}

#[test]
fn only_fire_spread_is_cancelled_in_or_into_managed_ground() {
    let (areas, mut queue) = (areas(), Vec::new());
    assert!(!on_spread(&areas, &mut queue, "fluid", INSIDE, INSIDE), "water and lava flow as ever");
    assert!(!on_spread(&areas, &mut queue, "fire", OUTSIDE, [OUTSIDE[0] + 1, 64, 0]), "outside is vanilla's");
    assert!(queue.is_empty());
    // From inside (even outwards): cancelled, and the fire it came from is adopted.
    assert!(on_spread(&areas, &mut queue, "fire", ON_THE_RIM, OUTSIDE));
    assert_eq!(queue, [Entry { at: ON_THE_RIM, ask: Ask::Adopt(Cause::Adopted) }]);
    // From outside into the colony: cancelled, a spark where it was going.
    queue.clear();
    assert!(on_spread(&areas, &mut queue, "fire", OUTSIDE, ON_THE_RIM));
    assert_eq!(queue, [Entry { at: ON_THE_RIM, ask: Ask::Spark }]);
}

#[test]
fn the_queue_holds_one_entry_a_position_and_two_hundred_and_fifty_six_in_all() {
    let mut queue = Vec::new();
    push(&mut queue, INSIDE, Ask::Spark);
    push(&mut queue, INSIDE, Ask::Adopt(Cause::Lava));
    assert_eq!(queue.len(), 1);
    for x in 0..QUEUE_CAP as i32 * 2 {
        push(&mut queue, [x, 70, 0], Ask::Spark);
    }
    assert_eq!(queue.len(), QUEUE_CAP);
}

#[test]
fn the_nearer_heart_gets_an_entry_where_rims_overlap() {
    let areas = vec![Footprint::claim([0, 64, 0], 1), Footprint::claim([64, 64, 0], 1)];
    let at = [44, 64, 0];
    assert!(areas[0].contains(at) || areas[1].contains(at));
    let split = assign(&areas, vec![Entry { at: [60, 64, 0], ask: Ask::Spark }, Entry { at: [-5, 64, 0], ask: Ask::Spark }, Entry { at: [500, 64, 0], ask: Ask::Spark }]);
    assert_eq!(split.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1], "the one on nobody's land is dropped");
    assert_eq!(split[1][0].at, [60, 64, 0]);
}

#[test]
fn fire_advances_only_near_a_player_as_the_game_rule_says() {
    let at = [0, 64, 0];
    let player = |d: f64| std::iter::once([d, 64.0, 0.0]);
    assert!(near(128, at, player(127.9)));
    assert!(!near(128, at, player(128.0)));
    assert!(!near(128, at, std::iter::empty()));
    assert!(near(-1, at, std::iter::empty()), "-1: everywhere");
    assert!(!near(0, at, player(0.0)), "0: never");
}

#[test]
fn a_burnt_bed_door_or_tall_plant_takes_its_other_half() {
    let p = [5, 64, 5];
    assert_eq!(other_half(p, Some("lower"), None, Some("north")), Some([5, 65, 5]));
    assert_eq!(other_half(p, Some("upper"), None, None), Some([5, 63, 5]));
    assert_eq!(other_half(p, None, Some("foot"), Some("north")), Some([5, 64, 4]));
    assert_eq!(other_half(p, None, Some("head"), Some("north")), Some([5, 64, 6]));
    assert_eq!(other_half(p, None, Some("foot"), Some("east")), Some([6, 64, 5]));
    // Stairs and slabs say "top" and "bottom": one block.
    assert_eq!(other_half(p, Some("top"), None, Some("north")), None);
    assert_eq!(other_half(p, None, None, None), None);
}

#[test]
fn foundry_answers_vanilla_for_its_flammable_wooden_blocks_only() {
    for (name, (ignite, burn)) in OWN_ODDS {
        assert!(matches!(materials::foundry(name), Some(Some(_))), "{name} never burns for Foundry");
        assert!(ignite > 0 && burn > 0, "{name}");
        let states = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/foundry_settlements/blockstates/{name}.json"));
        assert!(states.is_file(), "{name} is no block of ours");
    }
    for never in ["town_hall", "hut_build", "fireplace", "filth"] {
        assert!(!OWN_ODDS.iter().any(|o| o.0 == never), "{never}");
    }
}

#[test]
fn a_players_water_and_bell_are_queued_beside_a_fire_entry_at_one_position() {
    let (areas, mut queue) = (areas(), Vec::new());
    on_ignite(&areas, &mut queue, INSIDE, "lava");
    on_water(&areas, &mut queue, INSIDE);
    on_water(&areas, &mut queue, INSIDE);
    on_water(&areas, &mut queue, OUTSIDE);
    on_bell(&areas, &mut queue, ON_THE_RIM, false);
    assert_eq!(queue.len(), 2, "redstone rings nobody up, and outside is vanilla's");
    on_bell(&areas, &mut queue, ON_THE_RIM, true);
    assert_eq!(queue.iter().map(|e| e.ask).collect::<Vec<_>>(), [Ask::Adopt(Cause::Lava), Ask::Water, Ask::Bell]);
}

#[test]
fn only_a_punch_on_a_shown_flame_is_taken() {
    let (areas, mut queue) = (areas(), Vec::new());
    let shown_at = [5, 70, 5];
    let mut camp = Camp::new(1, "T", INSIDE);
    camp.fires.fires.push(fire::Fire { at: [5, 69, 5], block: "minecraft:oak_planks".into(), size: 1.0, hp: 90.0, flam: 1.0, cause: Cause::Debug, next: 0, visual: Some(shown_at), incident: 1 });
    shown(std::slice::from_ref(&camp));
    assert!(!on_punch(&areas, &mut queue, [5, 69, 5]), "the burning block itself is dug as ever");
    assert!(on_punch(&areas, &mut queue, shown_at));
    assert_eq!(queue, [Entry { at: shown_at, ask: Ask::Punch }]);
    shown(&[]);
    assert!(!on_punch(&areas, &mut queue, shown_at));
}

#[test]
fn primed_tnt_summon_spec_centers_block_and_sets_default_fuse() {
    assert_eq!(materials::TNT_ID, "minecraft:tnt");
    assert_eq!(primed_tnt_pos([3, 64, -7]), [3.5, 64.0, -6.5]);
    let nbt = primed_tnt_nbt();
    assert_eq!(nbt.get(&JavaString::from("fuse")), Some(&Tag::Short(80)));
}
