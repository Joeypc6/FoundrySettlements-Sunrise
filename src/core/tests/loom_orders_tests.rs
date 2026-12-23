use super::*;
use crate::core::jobs::{Detail, Job};

fn flat_floor(m: &mut Mock, min: Pos, max: Pos) {
    for x in min[0]..=max[0] {
        for z in min[2]..=max[2] {
            m.blocks.insert(
                [x, min[1] - 1, z],
                BlockView::Block {
                    id: "minecraft:stone".into(),
                    mature: false,
                },
            );
        }
    }
}

const BANNER: &str = "minecraft:white_banner";
const DYE: &str = "minecraft:red_dye";
const FLOWER_ITEM: &str = "minecraft:flower_banner_pattern";
const LOOM: Pos = [7, 64, 9];

fn world(patterns: &[(&str, Option<&str>)]) -> (Mock, Camp) {
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    for (p, item) in patterns {
        m.patterns.insert((*p).to_owned(), item.map(str::to_owned));
    }
    (m, camp)
}

fn stock_up(m: &mut Mock, items: &[(&str, u32)]) {
    for (i, n) in items {
        *m.containers
            .get_mut(&STOCK)
            .unwrap()
            .entry((*i).to_owned())
            .or_default() += n;
    }
}

fn plan(camp: &mut Camp, m: &Mock) -> Vec<Job> {
    camp.rt.stockpiles = vec![STOCK];
    let mut board = Vec::new();
    camp.plan_loom_orders(m, &mut board);
    board
}

fn place_loom(m: &mut Mock) {
    m.blocks.insert(
        LOOM,
        BlockView::Block {
            id: "minecraft:loom".into(),
            mature: false,
        },
    );
}

#[test]
fn orders_merge_cap_and_withdraw_and_only_take_real_colours() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    assert_eq!(camp.order_banner("minecraft:circle", "red", 3), 3);
    assert_eq!(
        camp.order_banner("minecraft:circle", "red", 99),
        crate::core::loom_orders::MAX_PER_ORDER
    );
    assert_eq!(camp.order_banner("minecraft:circle", "blue", 1), 1);
    assert_eq!(camp.order_banner("minecraft:circle", "plaid", 1), 0);
    assert_eq!(camp.looming.orders.len(), 2);
    assert_eq!(camp.cancel_banner(&[("minecraft:circle", "red")], u32::MAX), Some(0));
    assert_eq!(camp.looming.orders.len(), 1);
}

#[test]
fn cancelling_needs_every_layer_to_match() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.order_banner("minecraft:circle", "red", 2);
    camp.add_banner_layer("minecraft:flower", "blue");
    camp.order_banner("minecraft:circle", "red", 3);
    let layered = [("minecraft:circle", "red"), ("minecraft:flower", "blue")];
    assert_eq!(camp.cancel_banner(&[("minecraft:circle", "red")], u32::MAX), Some(0), "the plain order");
    assert_eq!(camp.looming.orders.len(), 1, "the layered order with the same first layer stays");
    assert_eq!(camp.cancel_banner(&[("minecraft:circle", "red")], 1), None);
    assert_eq!(camp.cancel_banner(&[layered[0], ("minecraft:flower", "red")], 1), None);
    assert_eq!(camp.cancel_banner(&[layered[1], layered[0]], 1), None);
    assert_eq!(camp.cancel_banner(&layered, 1), Some(1));
    assert_eq!(camp.cancel_banner(&layered, u32::MAX), Some(0));
    assert!(camp.looming.orders.is_empty());
}

#[test]
fn a_typed_layer_list_is_read_bottom_first() {
    use crate::core::loom_orders::parse_layers;
    let owned = |p: &str, c: &str| (p.to_owned(), c.to_owned());
    assert_eq!(
        parse_layers("circle red other:star blue"),
        Some(vec![owned("minecraft:circle", "red"), owned("other:star", "blue")])
    );
    assert_eq!(parse_layers("circle"), None);
    assert_eq!(parse_layers("circle plaid"), None);
    assert_eq!(parse_layers(""), None);
}

#[test]
fn loom_orders_save_and_old_saves_have_none() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.order_banner("minecraft:flower", "red", 2);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.looming, camp.looming);
    let mut v = serde_json::to_value(&Camp::new(7, "Test", [0, 64, 0])).unwrap();
    v.as_object_mut().unwrap().remove("looming");
    let old: Camp = serde_json::from_value(v).unwrap();
    assert!(old.looming.orders.is_empty());
}

#[test]
fn a_loom_order_waits_for_a_real_loom_and_a_known_pattern_then_plans_one_step() {
    let (mut m, mut camp) = world(&[("minecraft:circle", None)]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    stock_up(&mut m, &[(BANNER, 2), (DYE, 2)]);
    camp.order_banner("minecraft:circle", "red", 2);
    assert!(plan(&mut camp, &m).is_empty(), "no loom yet");
    place_loom(&mut m);
    let board = plan(&mut camp, &m);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].at, LOOM);
    let Detail::Prepare { recipe, times } = &board[0].detail else {
        panic!("expected a loom step")
    };
    assert_eq!(*times, 1);
    assert_eq!(
        recipe.inputs,
        vec![(BANNER.to_owned(), 1), (DYE.to_owned(), 1)]
    );
    assert!(
        matches!(&recipe.execution, Some(RecipeExecution::Looming(LoomRecipe { pattern_item: None, station: Some(s), .. })) if *s == LOOM)
    );
    camp.order_banner("minecraft:unknown", "red", 1);
    assert_eq!(
        plan(&mut camp, &m).len(),
        1,
        "an unknown pattern is never planned"
    );
    m.blocks.remove(&LOOM);
    assert!(plan(&mut camp, &m).is_empty(), "the loom is gone");
}

#[test]
fn no_job_without_the_dye_the_banner_or_the_pattern_item() {
    let (mut m, mut camp) = world(&[("minecraft:flower", Some(FLOWER_ITEM))]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    place_loom(&mut m);
    camp.order_banner("minecraft:flower", "red", 1);
    stock_up(&mut m, &[(BANNER, 1), (DYE, 1)]);
    assert!(
        plan(&mut camp, &m).is_empty(),
        "the pattern item is missing"
    );
    stock_up(&mut m, &[(FLOWER_ITEM, 1)]);
    assert_eq!(plan(&mut camp, &m).len(), 1);
    m.containers.get_mut(&STOCK).unwrap().remove(DYE);
    assert!(plan(&mut camp, &m).is_empty(), "the dye is missing");
    stock_up(&mut m, &[(DYE, 1)]);
    m.containers.get_mut(&STOCK).unwrap().remove(BANNER);
    assert!(plan(&mut camp, &m).is_empty(), "the banner is missing");
}

#[test]
fn a_tailor_works_the_loom_keeps_the_pattern_item_and_finishes_the_order() {
    let (mut m, mut camp) = world(&[("minecraft:flower", Some(FLOWER_ITEM))]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    place_loom(&mut m);
    stock_up(&mut m, &[(BANNER, 2), (DYE, 2), (FLOWER_ITEM, 1)]);
    camp.order_banner("minecraft:flower", "red", 2);
    let done = run(&mut camp, &mut m, 6000, |c, _| c.looming.orders.is_empty());
    assert!(
        done,
        "left {:?}, stock {:?}, {}",
        camp.looming, m.containers[&STOCK], camp.colonists[0].status
    );
    let finished = run(&mut camp, &mut m, 600, |_, m| {
        in_stock(m, BANNER) == 2 && in_stock(m, FLOWER_ITEM) == 1
    });
    assert!(finished, "stock {:?}", m.containers[&STOCK]);
    assert_eq!(in_stock(&m, DYE), 0, "one dye per banner");
}

#[test]
fn patterned_banners_are_neither_planned_nor_taken() {
    let (mut m, mut camp) = world(&[("minecraft:circle", None)]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    place_loom(&mut m);
    stock_up(&mut m, &[(BANNER, 6), (DYE, 8)]);
    m.patterned_stored.insert((STOCK, BANNER.to_owned()), 6);
    camp.order_banner("minecraft:circle", "red", 1);
    assert!(plan(&mut camp, &m).is_empty(), "only player designs in stock");
    stock_up(&mut m, &[(BANNER, 1)]);
    assert_eq!(plan(&mut camp, &m).len(), 1);
    let done = run(&mut camp, &mut m, 6000, |c, _| c.looming.orders.is_empty());
    assert!(done, "{}", camp.colonists[0].status);
    let stored = run(&mut camp, &mut m, 600, |_, m| in_stock(m, BANNER) == 7);
    assert!(stored, "stock {:?}", m.containers[&STOCK]);
    assert_eq!(m.patterned_stored[&(STOCK, BANNER.to_owned())], 7, "one plain banner was used");
}

#[test]
fn each_banner_of_an_order_gets_one_layer_on_its_own_plain_banner() {
    let (mut m, mut camp) = world(&[("minecraft:circle", None)]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    place_loom(&mut m);
    stock_up(&mut m, &[(BANNER, 3), (DYE, 3)]);
    camp.order_banner("minecraft:circle", "red", 3);
    let done = run(&mut camp, &mut m, 12000, |c, m| {
        c.looming.orders.is_empty() && in_stock(m, BANNER) == 3
    });
    assert!(done, "stock {:?}, {}", m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!(m.patterned_stored[&(STOCK, BANNER.to_owned())], 3);
}

#[test]
fn a_layered_order_uses_one_dye_per_layer_and_returns_each_pattern_item() {
    let (mut m, mut camp) = world(&[("minecraft:flower", Some(FLOWER_ITEM)), ("minecraft:circle", None)]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    place_loom(&mut m);
    stock_up(&mut m, &[(BANNER, 1), (DYE, 3), (FLOWER_ITEM, 1)]);
    assert_eq!(camp.add_banner_layer("minecraft:circle", "red"), None, "no order yet");
    camp.order_banner("minecraft:flower", "red", 1);
    assert_eq!(camp.add_banner_layer("minecraft:circle", "red"), Some(2));
    assert_eq!(camp.add_banner_layer("minecraft:flower", "red"), Some(3));
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.looming, camp.looming);
    let done = run(&mut camp, &mut m, 6000, |c, m| {
        c.looming.orders.is_empty() && in_stock(m, BANNER) == 1 && in_stock(m, FLOWER_ITEM) == 1
    });
    assert!(done, "stock {:?}, {}", m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!(in_stock(&m, DYE), 0);
}

#[test]
fn a_banner_holds_at_most_six_layers() {
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    camp.order_banner("minecraft:circle", "red", 1);
    for n in 2..=crate::core::loom_orders::MAX_LAYERS {
        assert_eq!(camp.add_banner_layer("minecraft:circle", "red"), Some(n));
    }
    assert_eq!(camp.add_banner_layer("minecraft:circle", "red"), None);
    assert_eq!(camp.order_banner("minecraft:circle", "red", 1), 1);
    assert_eq!(camp.looming.orders.len(), 2, "a plain order never merges into a layered one");
}

#[test]
fn a_missed_station_search_is_not_repeated_until_it_expires() {
    use crate::core::craft_orders::STATION_RESCAN_TICKS;
    let (mut m, mut camp) = world(&[("minecraft:circle", None)]);
    flat_floor(&mut m, [0, 64, 0], [20, 64, 20]);
    stock_up(&mut m, &[(BANNER, 1), (DYE, 1)]);
    camp.order_banner("minecraft:circle", "red", 1);
    camp.rt.last_tick = Some(1000);
    assert!(plan(&mut camp, &m).is_empty(), "no loom yet");
    place_loom(&mut m);
    camp.rt.last_tick = Some(1000 + STATION_RESCAN_TICKS - 1);
    assert!(plan(&mut camp, &m).is_empty(), "the miss is remembered, the blocks are not read again");
    camp.rt.last_tick = Some(1000 + STATION_RESCAN_TICKS);
    assert_eq!(plan(&mut camp, &m).len(), 1);
    m.blocks.remove(&LOOM);
    assert!(plan(&mut camp, &m).is_empty(), "a remembered loom is checked again");
}
