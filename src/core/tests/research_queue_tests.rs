use super::*;
use crate::core::research_queue::{add, remove, run};
use crate::core::research_tree as rt;

fn camp() -> (Camp, Mock) {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    (camp, m)
}

#[test]
fn prerequisites_are_queued_in_order_without_duplicates() {
    let (mut camp, _) = camp();
    add(&mut camp, "foundry/prosthetics").unwrap();
    assert_eq!(
        camp.research.queue,
        [
            "foundry/masonry",
            "foundry/metallurgy",
            "foundry/prosthetics"
        ]
    );
    add(&mut camp, "foundry/metallurgy").unwrap();
    add(&mut camp, "foundry/golemcraft").unwrap();
    assert_eq!(
        camp.research.queue,
        [
            "foundry/masonry",
            "foundry/metallurgy",
            "foundry/prosthetics",
            "foundry/golemcraft"
        ]
    );
}

#[test]
fn removing_a_topic_takes_what_needed_it() {
    let (mut camp, _) = camp();
    add(&mut camp, "foundry/prosthetics").unwrap();
    add(&mut camp, "foundry/husbandry").unwrap();
    remove(&mut camp, "foundry/metallurgy");
    assert_eq!(
        camp.research.queue,
        ["foundry/masonry", "foundry/husbandry"]
    );
}

#[test]
fn costs_are_taken_only_at_the_start_and_a_short_stock_waits() {
    let (mut camp, mut m) = camp();
    stock(&mut m, "minecraft:stone_bricks", 31);
    add(&mut camp, "foundry/metallurgy").unwrap();
    assert_eq!(in_stock(&m, "minecraft:stone_bricks"), 31);
    run(&mut camp, &mut m, 1);
    assert!(camp.research.active.is_empty());
    assert!(camp.research.queue_wait.is_some());
    assert_eq!(in_stock(&m, "minecraft:stone_bricks"), 31);

    stock(&mut m, "minecraft:stone_bricks", 9);
    run(&mut camp, &mut m, 2);
    assert_eq!(camp.research.active[0].id, "foundry/masonry");
    assert_eq!(camp.research.queue, ["foundry/metallurgy"]);
    assert_eq!(camp.research.queue_wait, None);
    assert_eq!(in_stock(&m, "minecraft:stone_bricks"), 8);

    stock(&mut m, "minecraft:iron_ingot", 16);
    run(&mut camp, &mut m, 3);
    assert_eq!(in_stock(&m, "minecraft:iron_ingot"), 16);
    rt::complete(&mut camp, "foundry/masonry");
    run(&mut camp, &mut m, 4);
    assert_eq!(camp.research.active[0].id, "foundry/metallurgy");
    assert!(camp.research.queue.is_empty());
    assert_eq!(in_stock(&m, "minecraft:iron_ingot"), 0);
}

#[test]
fn the_queue_is_saved_and_old_saves_load_without_one() {
    let old: rt::Research = serde_json::from_str("{}").unwrap();
    assert!(old.queue.is_empty());
    let (mut camp, _) = camp();
    add(&mut camp, "foundry/metallurgy").unwrap();
    let saved = serde_json::to_string(&camp.research).unwrap();
    assert_eq!(
        serde_json::from_str::<rt::Research>(&saved).unwrap().queue,
        camp.research.queue
    );
}

#[test]
fn a_friend_may_not_queue_or_start_and_an_officer_may_but_not_an_impossible_topic() {
    use crate::core::permissions::Rank;
    let (mut camp, mut m) = camp();
    camp.permissions.set_rank(5, Rank::Friend);
    camp.permissions.set_rank(6, Rank::Officer);
    assert!(camp.admits(5));
    stock(&mut m, "minecraft:stone_bricks", 32);
    let start = rt::Request::Start("foundry/masonry".into());
    let queue = rt::Request::Queue("foundry/metallurgy".into());
    for request in [&start, &queue] {
        assert!(rt::ask(&mut camp, &mut m, 5, request, 1).is_err());
    }
    assert!(camp.research.active.is_empty() && camp.research.queue.is_empty());
    assert_eq!(in_stock(&m, "minecraft:stone_bricks"), 32);

    rt::ask(&mut camp, &mut m, 6, &start, 1).unwrap();
    rt::ask(&mut camp, &mut m, 6, &queue, 1).unwrap();
    assert_eq!(camp.research.active[0].id, "foundry/masonry");
    assert_eq!(camp.research.queue, ["foundry/metallurgy"]);

    for rejected in [
        rt::Request::Queue("no_such_topic".into()),
        rt::Request::Queue("foundry/masonry".into()),
        rt::Request::Start("no_such_topic".into()),
        rt::Request::Start("foundry/prosthetics".into()),
    ] {
        assert!(rt::ask(&mut camp, &mut m, 6, &rejected, 2).is_err(), "{rejected:?}");
    }
    assert_eq!(camp.research.queue, ["foundry/metallurgy"]);
}
