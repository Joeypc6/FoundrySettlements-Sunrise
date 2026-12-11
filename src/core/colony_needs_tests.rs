//! Building requests (#684): each need, the request it raises, the answers and the promises.

use super::camp::{Camp, Workplace};
use super::colonist_requests::book::Outcome;
use super::colonist_requests::def::Registry;
use super::colonist_requests::run;
use super::colony_needs::{measure, suggest_spot, BACKLOG, FULL_STORES, LASTS};
use super::jobs::{Detail, Job, JobKey};
use super::{blueprint, BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, Work, World};

const OWNER: u128 = 0xA11CE;

/// A flat stone floor at y 63 and open air above; `Flat(false)` has no ground at all.
struct Flat(bool);

impl World for Flat {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.0 && p[1] < 64 {
            BlockView::Block { id: "minecraft:stone".into(), mature: false }
        } else {
            BlockView::Air
        }
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

fn camp() -> Camp {
    let mut camp = Camp::new(OWNER, "Test", [0, 64, 0]);
    for (i, name) in ["Ada", "Bram", "Cora", "Dov"].iter().enumerate() {
        camp.recruit(100 + i as u128, name, 0);
    }
    camp.research.grant_huts("blacksmith");
    camp
}

fn hut(camp: &mut Camp, id: u32, work: Work, tier: u8) {
    camp.workplaces.push(Workplace { id, work, tier, origin: [40 * id as i32, 64, 40], rot: 0, station: [40 * id as i32, 64, 40], upgrading: None, style: None, building: String::new() });
}

fn staff(camp: &mut Camp, colonist: usize, id: u32, work: Work) {
    camp.colonists[colonist].workplace = Some(id);
    camp.colonists[colonist].hired = Some(work);
}

fn jobs(camp: &mut Camp, n: usize) {
    for i in 0..n {
        camp.rt.board.push(Job { key: JobKey::Make { item: format!("item{i}") }, at: [0, 64, 0], urgent: false, detail: Detail::Till });
    }
}

fn names(camp: &Camp) -> Vec<&'static str> {
    measure(camp).into_iter().map(|(n, _)| n).collect()
}

fn open(camp: &mut Camp, reg: &Registry, kind: &str, now: u64) -> u32 {
    run::fire(camp, reg, kind, now).unwrap()
}

#[test]
fn a_backlog_counts_only_at_a_staffed_workshop_and_goes_away_when_taken() {
    let mut camp = camp();
    jobs(&mut camp, BACKLOG);
    assert!(!names(&camp).contains(&"backlog_craft"), "no workshop, no backlog to speak of");
    hut(&mut camp, 1, Work::Craft, 1);
    assert!(!names(&camp).contains(&"backlog_craft"), "a hut without a worker");
    staff(&mut camp, 1, 1, Work::Craft);
    assert!(names(&camp).contains(&"backlog_craft"));
    assert_eq!(measure(&camp).iter().find(|(n, _)| *n == "backlog_craft").unwrap().1, Some(camp.colonists[1].id), "the craftsman asks");
    for job in camp.rt.board.clone() {
        camp.rt.claims.insert(job.key, camp.colonists[1].id);
    }
    assert!(!names(&camp).contains(&"backlog_craft"), "claimed jobs are no backlog");
}

#[test]
fn the_forge_and_the_tailor_have_their_own_backlog() {
    let mut camp = camp();
    hut(&mut camp, 1, Work::Smith, 1);
    staff(&mut camp, 0, 1, Work::Smith);
    hut(&mut camp, 2, Work::Tailor, 1);
    staff(&mut camp, 1, 2, Work::Tailor);
    for i in 0..BACKLOG {
        camp.rt.board.push(Job { key: JobKey::RepairGolem { golem: i as u64 }, at: [0, 64, 0], urgent: false, detail: Detail::Till });
        camp.rt.board.push(Job { key: JobKey::Sew { item: format!("s{i}") }, at: [0, 64, 0], urgent: false, detail: Detail::Till });
    }
    let found = names(&camp);
    assert!(found.contains(&"backlog_smith") && found.contains(&"backlog_tailor"), "{found:?}");
}

#[test]
fn colonists_without_a_bed_are_a_need_until_there_are_beds() {
    let mut camp = camp();
    assert!(names(&camp).contains(&"no_beds"));
    camp.rt.home_beds = vec![[1, 64, 0], [2, 64, 0], [3, 64, 0], [4, 64, 0]];
    assert!(!names(&camp).contains(&"no_beds"));
    camp.colonists.truncate(1);
    camp.rt.home_beds.clear();
    assert!(!names(&camp).contains(&"no_beds"), "one colonist alone does not ask");
}

#[test]
fn patients_without_a_hospital_bed_are_a_need() {
    let mut camp = camp();
    assert!(!names(&camp).contains(&"no_hospital"));
    camp.colonists[2].sick = true;
    assert!(names(&camp).contains(&"no_hospital"));
    camp.rt.beds.push([5, 64, 5]);
    camp.rt.doctor_beds.push([5, 64, 5]);
    assert!(!names(&camp).contains(&"no_hospital"), "a doctor's bed takes the patient");
}

#[test]
fn full_stores_need_several_places_that_refused_a_delivery() {
    let mut camp = camp();
    for i in 0..FULL_STORES - 1 {
        camp.rt.no_room.insert(([i as i32, 64, 0], "minecraft:stone".into()), 0);
    }
    assert!(!names(&camp).contains(&"full_store"));
    camp.rt.no_room.insert(([9, 64, 0], "minecraft:dirt".into()), 0);
    assert!(names(&camp).contains(&"full_store"));
    camp.rt.no_room.insert(([9, 64, 0], "minecraft:stone".into()), 0);
    assert_eq!(camp.rt.no_room.len(), FULL_STORES + 1);
    assert!(names(&camp).contains(&"full_store"), "the same store twice still counts once");
}

#[test]
fn a_need_raises_its_request_only_after_a_day_and_ends_it_when_gone() {
    let reg = Registry::shipped();
    let mut camp = camp();
    camp.rt.home_beds.clear();
    camp.plan_needs(0);
    run::tick(&mut camp, &reg, 1_000);
    assert!(!camp.asks.is_open("foundry_settlements:more_beds"), "the need is new");
    camp.rt.needs_next = 0;
    camp.plan_needs(LASTS);
    run::tick(&mut camp, &reg, LASTS + 10);
    assert!(camp.asks.is_open("foundry_settlements:more_beds"), "a need that lasted a day");
    camp.rt.home_beds = vec![[1, 64, 0], [2, 64, 0], [3, 64, 0], [4, 64, 0]];
    camp.rt.needs_next = 0;
    camp.plan_needs(LASTS + 500);
    run::tick(&mut camp, &reg, LASTS + 510);
    assert!(!camp.asks.is_open("foundry_settlements:more_beds"), "the beds came, so the request ends by itself");
    assert!(camp.needs.is_empty());
}

#[test]
fn no_duplicate_request_while_one_is_open_and_none_during_the_cooldown() {
    let reg = Registry::shipped();
    let mut camp = camp();
    open(&mut camp, &reg, "more_beds", 0);
    assert!(run::fire(&mut camp, &reg, "more_beds", 1).is_err(), "already open");
    camp.rt.asks.signals.clear();
    run::raise_signal(&mut camp, "no_beds", None, "", 10);
    camp.rt.asks.next_check = 0;
    run::tick(&mut camp, &reg, 11);
    assert_eq!(camp.asks.open.iter().filter(|r| r.kind.ends_with("more_beds")).count(), 1);
}

#[test]
fn accepting_a_bed_request_opens_the_build_tool_and_the_promise_ends_with_new_beds() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = open(&mut camp, &reg, "more_beds", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    assert_eq!(camp.rt.asks.build_spot, Some((OWNER, "block:foundry_settlements:single_bed".into())));
    assert_eq!(camp.asks.promises.len(), 1);
    run::tick(&mut camp, &reg, 20);
    assert_eq!(camp.asks.promises.len(), 1, "no new beds yet");
    camp.rt.home_beds = vec![[1, 64, 0], [2, 64, 0]];
    camp.rt.asks.next_check = u64::MAX;
    run::tick(&mut camp, &reg, 30);
    assert!(camp.asks.promises.is_empty());
    assert_eq!(camp.asks.latest("foundry_settlements:more_beds").map(|e| e.result), Some(Outcome::Kept));
}

#[test]
fn a_bigger_store_is_kept_when_a_chest_stands_and_a_hospital_when_the_hut_does() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = open(&mut camp, &reg, "bigger_store", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    assert_eq!(camp.rt.asks.build_spot.as_ref().map(|b| b.1.as_str()), Some("block:minecraft:chest"));
    camp.rt.stockpiles.push([7, 64, 7]);
    run::tick(&mut camp, &reg, 20);
    assert_eq!(camp.asks.latest("foundry_settlements:bigger_store").map(|e| e.result), Some(Outcome::Kept));

    let id = open(&mut camp, &reg, "hospital_bed", 30);
    run::answer(&mut camp, &reg, OWNER, id, "build", 40).unwrap();
    assert!(camp.asks.urgent.contains("doctor"));
    hut(&mut camp, 3, Work::Doctor, 1);
    run::tick(&mut camp, &reg, 50);
    assert_eq!(camp.asks.latest("foundry_settlements:hospital_bed").map(|e| e.result), Some(Outcome::Kept));
    assert!(!camp.asks.urgent.contains("doctor"), "the order stops going first with the promise");
}

#[test]
fn another_forge_counts_as_kept_only_when_it_has_a_worker() {
    let reg = Registry::shipped();
    let mut camp = camp();
    hut(&mut camp, 1, Work::Smith, 1);
    staff(&mut camp, 0, 1, Work::Smith);
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    assert_eq!(camp.rt.asks.build_spot.as_ref().map(|b| b.1.as_str()), Some("hut:smith"));
    assert_eq!(camp.rt.asks.suggest, vec![(OWNER, Work::Smith)], "a place is suggested");
    hut(&mut camp, 2, Work::Smith, 1);
    run::tick(&mut camp, &reg, 20);
    assert_eq!(camp.asks.promises.len(), 1, "built, but nobody works there");
    staff(&mut camp, 1, 2, Work::Smith);
    run::tick(&mut camp, &reg, 30);
    assert_eq!(camp.asks.latest("foundry_settlements:second_forge").map(|e| e.result), Some(Outcome::Kept));
}

#[test]
fn a_promise_about_a_forge_runs_out_unkept() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    run::tick(&mut camp, &reg, 10 + 6 * super::thoughts::DAY);
    assert_eq!(camp.asks.latest("foundry_settlements:second_forge").map(|e| e.result), Some(Outcome::Broken));
}

#[test]
fn upgrade_and_hire_are_offered_only_when_they_can_be_done() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = open(&mut camp, &reg, "second_forge", 0);
    let def = reg.get("second_forge").unwrap();
    let offered = |camp: &Camp, answer: &str| run::offered(camp, def.answer(answer).unwrap(), 0);
    assert!(!offered(&camp, "upgrade") && !offered(&camp, "hire"), "no forge and no hut with room");
    assert!(run::answer(&mut camp, &reg, OWNER, id, "upgrade", 1).is_err(), "the server refuses an answer that is not offered");
    hut(&mut camp, 1, Work::Smith, 1);
    assert!(offered(&camp, "upgrade") && offered(&camp, "hire"));
    camp.workplaces[0].tier = blueprint::MAX_TIER;
    assert!(!offered(&camp, "upgrade"), "the highest level already");
}

#[test]
fn upgrading_the_forge_instead_orders_the_next_level_and_keeps_the_promise_at_that_level() {
    let reg = Registry::shipped();
    let mut camp = camp();
    hut(&mut camp, 1, Work::Smith, 1);
    staff(&mut camp, 0, 1, Work::Smith);
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "upgrade", 10).unwrap();
    assert_eq!(camp.rt.asks.upgrades, vec![1]);
    assert!(camp.rt.asks.build_spot.is_none(), "no new building");
    camp.workplaces[0].tier = 2;
    run::tick(&mut camp, &reg, 20);
    assert_eq!(camp.asks.latest("foundry_settlements:second_forge").map(|e| e.result), Some(Outcome::Kept));
}

#[test]
fn hiring_a_second_smith_puts_a_free_colonist_at_the_forge() {
    let reg = Registry::shipped();
    let mut camp = camp();
    hut(&mut camp, 1, Work::Smith, 2);
    staff(&mut camp, 0, 1, Work::Smith);
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "hire", 10).unwrap();
    assert_eq!(camp.colonists.iter().filter(|c| c.hired == Some(Work::Smith)).count(), 2);
    run::tick(&mut camp, &reg, 20);
    assert_eq!(camp.asks.latest("foundry_settlements:second_forge").map(|e| e.result), Some(Outcome::Kept));
}

#[test]
fn promised_orders_go_first() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let order = camp.add_order(blueprint::hut(Work::Smith, 1), [10, 64, 10], 0, None).unwrap();
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    run::tick(&mut camp, &reg, 20);
    let o = camp.orders.iter().find(|o| o.id == order).unwrap();
    assert!(o.urgent);
}

#[test]
fn the_suggested_place_is_free_clear_of_other_plots_and_reachable() {
    let mut camp = camp();
    camp.hall = Some([0, 64, 0]);
    let w = Flat(true);
    let first = suggest_spot(&camp, &w, Work::Smith).expect("a place on open ground");
    let plot = |at: Pos| {
        let bp = blueprint::hut(Work::Smith, 1);
        let levels: Vec<_> = (2..=blueprint::MAX_TIER).map(|t| blueprint::hut(Work::Smith, t)).collect();
        super::placement::footprint(&bp, at, 0, &levels)
    };
    camp.add_order(blueprint::hut(Work::Smith, 1), first, 0, None).unwrap();
    let second = suggest_spot(&camp, &w, Work::Smith).expect("another place");
    assert!(!super::camp::overlaps(plot(second), camp.orders[0].plot()), "no overlap with the plot of the first order");
    assert_ne!(first, second);
}

#[test]
fn nowhere_to_stand_means_no_suggestion() {
    assert!(suggest_spot(&camp(), &Flat(false), Work::Smith).is_none());
}

#[test]
fn the_upgrade_goes_to_the_highest_hut_so_the_tier_promise_can_be_kept() {
    let reg = Registry::shipped();
    let mut camp = camp();
    hut(&mut camp, 1, Work::Smith, 1);
    hut(&mut camp, 2, Work::Smith, 2);
    staff(&mut camp, 0, 1, Work::Smith);
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "upgrade", 10).unwrap();
    assert_eq!(camp.rt.asks.upgrades, vec![2], "the tier-2 forge is the one that reaches tier 3");
}

#[test]
fn urgent_is_only_kept_while_a_promise_runs_and_orders_are_released() {
    let reg = Registry::shipped();
    let mut camp = camp();
    camp.add_order(blueprint::hut(Work::Smith, 1), [10, 64, 10], 0, None).unwrap();
    let asker = camp.colonists[0].id;
    let id = open(&mut camp, &reg, "second_forge", 0);
    camp.colonists.retain(|c| c.id != asker);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    assert!(camp.asks.urgent.is_empty(), "no promise, nothing urgent");

    let mut camp = self::camp();
    let order = camp.add_order(blueprint::hut(Work::Smith, 1), [10, 64, 10], 0, None).unwrap();
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    run::tick(&mut camp, &reg, 20);
    assert!(camp.orders.iter().find(|o| o.id == order).unwrap().urgent);
    run::tick(&mut camp, &reg, 10 * super::traders::DAY);
    assert!(camp.asks.urgent.is_empty());
    assert!(!camp.orders.iter().find(|o| o.id == order).unwrap().urgent, "the boost ends with the promise");
}

#[test]
fn hospital_beds_are_not_home_beds() {
    let mut camp = camp();
    camp.rt.home_beds = vec![[1, 64, 1], [2, 64, 1], [3, 64, 1], [4, 64, 1]];
    camp.rt.beds = vec![[1, 64, 1], [2, 64, 1]];
    camp.rt.doctor_beds = vec![[1, 64, 1], [2, 64, 1]];
    assert_eq!(super::colonist_requests::measure::beds(&camp), 2);
    assert!(measure(&camp).iter().any(|(n, _)| *n == "no_beds"), "four adults, two real beds");
}

#[test]
fn nothing_is_offered_when_the_highest_hut_cannot_be_upgraded() {
    let mut camp = camp();
    hut(&mut camp, 1, Work::Smith, blueprint::MAX_TIER);
    hut(&mut camp, 2, Work::Smith, 2);
    assert_eq!(super::colonist_requests::measure::upgradable(&camp, Work::Smith.building()), None);
}

#[test]
fn the_release_leaves_a_players_own_urgent_orders_alone() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let own = camp.add_order(blueprint::hut(Work::Smith, 1), [10, 64, 10], 0, None).unwrap();
    camp.orders.iter_mut().find(|o| o.id == own).unwrap().urgent = true;
    let other = camp.add_order(blueprint::hut(Work::Smith, 1), [60, 64, 10], 0, None).unwrap();
    let id = open(&mut camp, &reg, "second_forge", 0);
    run::answer(&mut camp, &reg, OWNER, id, "build", 10).unwrap();
    run::tick(&mut camp, &reg, 20);
    assert!(camp.orders.iter().find(|o| o.id == other).unwrap().urgent);
    run::tick(&mut camp, &reg, 10 * super::traders::DAY);
    assert!(camp.orders.iter().find(|o| o.id == own).unwrap().urgent, "the player's own flag stays");
    assert!(!camp.orders.iter().find(|o| o.id == other).unwrap().urgent);
}
