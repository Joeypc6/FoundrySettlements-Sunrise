//! `mobs_tests::golems`.

use super::super::golems::{
    self, CARVED_PUMPKIN, IRON_BLOCK, IRON_GOLEM, IRON_INGOT, REPAIR_AMOUNT, RESEARCH, SNOW_BLOCK, SNOW_GOLEM,
    can_order, needs_repair,
};
use super::super::{GolemKind, GolemOrder, MobClick};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::jade_view::{MobFacts, mob_lines};
use crate::core::jobs::{Action, Job, JobKey, Stage};
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Live, Screen, apply};
use crate::core::ui::build;
use crate::core::ui::ids::{Act, Id};
use crate::core::ui::paper::Row;
use crate::core::ui::view::Body;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, Work, World};
use std::collections::BTreeMap;

#[derive(Default)]
struct GolemWorld {
    stock: BTreeMap<Pos, Counts>,
    golems: Vec<(u64, String, Vec3, f32, f32)>,
    built: Vec<(GolemKind, Pos)>,
    repaired: Vec<(u64, f32)>,
}

impl World for GolemWorld {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, _: Pos) -> BlockView {
        BlockView::Air
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.stock.get(&p).cloned()
    }
    fn cargo(&self, _: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, n: u32) -> Result<u32, Reason> {
        Ok(n)
    }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, n: u32) -> Result<u32, Reason> {
        Ok(n)
    }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn colony_golems(&self, _: u32, _: &Claim) -> Vec<(u64, String, Vec3, f32, f32)> {
        self.golems.clone()
    }
    fn build_golem(&mut self, _: ColonistId, _: u32, _: &Claim, kind: GolemKind, pos: Pos) -> Result<(), Reason> {
        self.built.push((kind, pos));
        Ok(())
    }
    fn repair_golem(&mut self, _: ColonistId, target: u64, amount: f32) -> Result<(), Reason> {
        self.repaired.push((target, amount));
        Ok(())
    }
}

fn researched_camp() -> Camp {
    let mut camp = Camp::new(7, "Foundry", [0, 64, 0]);
    camp.colony_id = 1;
    camp.research.grant(RESEARCH);
    camp
}

#[test]
fn order_gating_checks_research_cap_and_claim() {
    let mut camp = Camp::new(7, "Foundry", [0, 64, 0]);
    camp.colony_id = 1;
    assert!(!can_order(&camp, GolemKind::Iron, 0));
    assert_eq!(golems::order(&mut camp, GolemKind::Iron, [2, 64, 2], 0), None);

    camp.research.grant(RESEARCH);
    assert!(can_order(&camp, GolemKind::Iron, 0));
    assert!(can_order(&camp, GolemKind::Snow, 3));
    assert!(!can_order(&camp, GolemKind::Iron, 4));
    assert_eq!(golems::order(&mut camp, GolemKind::Iron, [500, 64, 500], 0), None);

    let first = golems::order(&mut camp, GolemKind::Iron, [2, 64, 2], 3).expect("order within cap");
    assert_eq!(first, 1);
    assert!(!can_order(&camp, GolemKind::Iron, 3));
    assert!(golems::cancel(&mut camp, first));
    assert!(can_order(&camp, GolemKind::Iron, 3));
}

#[test]
fn materials_and_repair_threshold_match_spec() {
    assert_eq!(golems::materials(GolemKind::Iron), &[(IRON_BLOCK, 4), (CARVED_PUMPKIN, 1)]);
    assert_eq!(golems::materials(GolemKind::Snow), &[(SNOW_BLOCK, 2), (CARVED_PUMPKIN, 1)]);
    assert!(needs_repair(74.9, 100.0));
    assert!(needs_repair(40.0, 100.0));
    assert!(!needs_repair(75.0, 100.0));
    assert!(!needs_repair(100.0, 100.0));
    assert!(!needs_repair(0.0, 100.0));
    assert!(!needs_repair(f32::NAN, 100.0));
}

#[test]
fn pumpkin_note_matches_within_two_ticks_and_three_blocks() {
    assert!(golems::is_pumpkin_head(CARVED_PUMPKIN));
    assert!(golems::pumpkin_matches([10, 66, 10], 100, [10.5, 64.0, 10.5], 100));
    assert!(golems::pumpkin_matches([10, 66, 10], 98, [10.5, 64.0, 10.5], 100));
    assert!(!golems::pumpkin_matches([10, 66, 10], 97, [10.5, 64.0, 10.5], 100));
    assert!(!golems::pumpkin_matches([10, 66, 10], 101, [10.5, 64.0, 10.5], 100));
    assert!(!golems::pumpkin_matches([10, 66, 10], 100, [14.0, 64.0, 10.5], 100));
}

#[test]
fn build_golem_job_plans_stages_fetches_and_completes_order() {
    let mut camp = researched_camp();
    camp.enlist(1, "Ada", 0);
    let chest = [1, 64, 0];
    camp.rt.stockpiles.push(chest);
    let mut w = GolemWorld::default();
    w.stock.insert(chest, [(IRON_BLOCK.into(), 4), (CARVED_PUMPKIN.into(), 1)].into_iter().collect());

    let id = golems::order(&mut camp, GolemKind::Iron, [3, 64, 3], 0).unwrap();
    let mut board = Vec::new();
    golems::plan(&camp, &w, &mut board);
    let job = board
        .iter()
        .find(|j| matches!(j.key, JobKey::BuildGolem { order } if order == id))
        .expect("build golem job planned")
        .clone();
    assert_eq!(job.key.work(), Work::Build);
    assert!(golems::permitted(&camp, &camp.colonists[0], &job));

    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    golems::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).expect("staged");
    assert!(reserved.iter().any(|(_, item, n)| item == IRON_BLOCK && *n == 4));
    assert!(reserved.iter().any(|(_, item, n)| item == CARVED_PUMPKIN && *n == 1));
    let build_stage = stages.last().expect("build stage");
    assert!(matches!(build_stage.action, Action::BuildGolem { order, kind: GolemKind::Iron, pos: [3, 64, 3] } if order == id));

    let done = golems::act(&mut camp, 0, &mut w, &build_stage.action, 10).expect("built");
    assert!(done);
    assert_eq!(w.built, vec![(GolemKind::Iron, [3, 64, 3])]);
    assert!(camp.golem_orders.iter().all(|o| o.done));
}

#[test]
fn repair_golem_job_targets_hurt_iron_golem_and_chases_movement() {
    let mut camp = researched_camp();
    camp.enlist(1, "Ben", 0);
    let chest = [1, 64, 0];
    camp.rt.stockpiles.push(chest);
    let mut w = GolemWorld::default();
    w.stock.insert(chest, [(IRON_INGOT.into(), 2)].into_iter().collect());
    w.golems.push((11, IRON_GOLEM.into(), [4.5, 64.0, 4.5], 60.0, 100.0));
    w.golems.push((12, IRON_GOLEM.into(), [5.5, 64.0, 5.5], 80.0, 100.0));
    w.golems.push((13, SNOW_GOLEM.into(), [6.5, 64.0, 6.5], 1.0, 4.0));

    let mut board = Vec::new();
    golems::plan(&camp, &w, &mut board);
    let repairs: Vec<&Job> = board.iter().filter(|j| matches!(j.key, JobKey::RepairGolem { .. })).collect();
    assert_eq!(repairs.len(), 1);
    assert_eq!(repairs[0].key, JobKey::RepairGolem { golem: 11 });
    assert_eq!(repairs[0].key.work(), Work::Smith);

    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    golems::stage(&mut camp, 0, repairs[0], &w, &Counts::new(), &mut stages, &mut reserved).expect("staged");
    assert!(reserved.iter().any(|(_, item, n)| item == IRON_INGOT && *n == 1));
    let repair_stage = stages.last().unwrap().clone();
    assert_eq!(repair_stage.action, Action::RepairGolem { target: 11 });

    camp.colonists[0].task = Some(crate::core::camp::Task::new(
        crate::core::camp::TaskKind::Job(JobKey::RepairGolem { golem: 11 }),
        vec![Stage::new([4, 64, 4], Action::RepairGolem { target: 11 })],
        Vec::new(),
        0,
    ));
    w.golems[0].2 = [8.5, 64.0, 2.5];
    golems::tick(&mut camp, &mut w, 20);
    assert_eq!(camp.colonists[0].task.as_ref().unwrap().stages.front().unwrap().at, [8, 64, 2]);

    let done = golems::act(&mut camp, 0, &mut w, &repair_stage.action, 20).expect("repaired");
    assert!(done);
    assert_eq!(w.repaired, vec![(11, REPAIR_AMOUNT)]);
}

#[test]
fn golems_page_navigation_permissions_and_clicks_work() {
    let mut camp = Camp::new(7, "Foundry", [0, 64, 0]);
    camp.colony_id = 1;
    let (_, animals_targets) = build::view(&camp, Screen::Animals(0), camp.owner, &Live::default(), 0).expect("animals tab");
    assert!(animals_targets.offers(&Click::Open(Screen::Golems)));

    let live = Live { viewer_pos: Some([2, 64, 2]), ..Default::default() };
    assert!(build::view(&camp, Screen::Golems, 99, &live, 0).is_none());

    camp.permissions.set_rank(99, Rank::Friend);
    let (friend_view, _) = build::view(&camp, Screen::Golems, 99, &live, 0).expect("friend sees page");
    let Body::Letter(paper) = friend_view.body else { panic!("paper") };
    assert!(paper.rows.iter().all(|r| match r {
        Row::Choice { icon, options, .. } if !icon.is_empty() => options.iter().all(|o| !o.enabled && o.tip.is_some()),
        _ => true,
    }));

    camp.research.grant(RESEARCH);
    let (owner_view, targets) = build::view(&camp, Screen::Golems, camp.owner, &live, 0).expect("owner page");
    assert_eq!(build::resolve(&targets, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Animals(0))));
    let Body::Letter(paper) = owner_view.body else { panic!("paper") };
    let icons: Vec<&str> = paper.rows.iter().filter_map(|r| match r { Row::Choice { icon, .. } if !icon.is_empty() => Some(icon.as_str()), _ => None }).collect();
    assert_eq!(icons, [golems::IRON_ICON, golems::SNOW_ICON]);
    let order_click = Click::Mob(MobClick::OrderGolem { kind: GolemKind::Iron, pos: [2, 64, 2] });
    assert!(crate::core::ui::paper_tests::control(&paper.rows, &targets, &order_click).expect("order button").on);

    assert_eq!(apply(&mut camp, Screen::Golems, &order_click, false), Some(Screen::Golems));
    assert_eq!(camp.golem_orders.len(), 1);
    let cancel_click = Click::Mob(MobClick::CancelGolem { id: camp.golem_orders[0].id });
    assert_eq!(apply(&mut camp, Screen::Golems, &cancel_click, false), Some(Screen::Golems));
    assert!(camp.golem_orders.is_empty());
}

#[test]
fn colony_golem_jade_line_and_save_roundtrip() {
    let lines = mob_lines(MobFacts { colony_golem: true, ..Default::default() });
    assert!(lines.iter().any(|l| l.key == "message.foundry_settlements.mobs_jade_colony_golem"));

    let order = GolemOrder { id: 3, kind: GolemKind::Iron, pos: [4, 65, -2], done: false };
    let json = serde_json::to_string(&order).unwrap();
    let decoded: GolemOrder = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, order);
}

#[test]
fn snow_golem_post_tag_and_leash() {
    assert_eq!(golems::parse_post_tag(&golems::post_tag([-3, 64, 7])), Some([-3, 64, 7]));
    assert_eq!(golems::parse_post_tag("foundry.post:1,2"), None);
    assert_eq!(golems::parse_post_tag("foundry.post:1,2,3,4"), None);
    assert_eq!(golems::parse_post_tag("foundry.tamed"), None);
    assert!(!golems::off_post([2, 64, 2], [3.0, 64.0, 2.5]));
    assert!(golems::off_post([2, 64, 2], [4.0, 64.0, 2.5]));
}

#[test]
fn snow_damage_rule_blocks_only_melting() {
    assert!(golems::melt_blocked("minecraft:on_fire", false, false));
    assert!(!golems::melt_blocked("minecraft:on_fire", true, false));
    assert!(!golems::melt_blocked("minecraft:on_fire", false, true));
    assert!(!golems::melt_blocked("minecraft:mob_attack", false, false));
    assert!(golems::is_snowball_damage("minecraft:thrown"));
    assert!(!golems::is_snowball_damage("minecraft:arrow"));
}

#[test]
fn allay_hauls_for_the_colony_without_training() {
    use crate::core::animals::{AnimalData, Owner, trained};
    let colony = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    assert!(trained::can_haul_as(&colony, true));
    assert!(!trained::can_haul_as(&colony, false));
    let player = AnimalData { owner: Some(Owner::Player(9)), ..Default::default() };
    assert!(!trained::can_haul_as(&player, true));
    assert!(!trained::can_haul_as(&AnimalData::default(), true));
}

#[test]
fn a_tamed_allay_carries_one_item_to_the_nearest_stockpile() {
    use crate::core::animals::trained::{self, HaulPhase, HaulStep};
    use crate::core::animals::data::AnimalDef;
    use crate::core::animals::{AnimalData, Owner};

    let json = include_str!("../../../../data/foundry_settlements/data_maps/entity_type/animal.json");
    let map: serde_json::Value = serde_json::from_str(json).unwrap();
    let inherent = serde_json::from_value::<AnimalDef>(map["values"]["minecraft:allay"].clone()).unwrap().hauls();
    let colony = AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() };
    assert!(trained::can_haul_as(&colony, inherent));

    let item = [20.0, 64.0, 0.0];
    let stock = trained::pick_stockpile(item, &[[-30, 64, 0], [2, 64, 0]]).unwrap();
    assert_eq!(stock, [2, 64, 0]);
    let step = |phase, at, to| trained::haul_step(phase, 100, 100, trained::dist_sq_3(at, to), true);
    let chest = [2.5, 64.0, 0.5];
    assert_eq!(step(HaulPhase::Seeking, [5.0, 64.0, 0.0], item), HaulStep::MoveToItem);
    assert_eq!(step(HaulPhase::Seeking, [19.0, 64.0, 0.0], item), HaulStep::PickUp);
    assert_eq!(step(HaulPhase::Delivering, item, chest), HaulStep::MoveToStockpile);
    assert_eq!(step(HaulPhase::Delivering, [3.0, 64.0, 0.5], chest), HaulStep::Deposit);
}
