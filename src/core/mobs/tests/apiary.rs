use super::super::{apiary, guano};
use crate::core::camp::{Camp, Workplace, ZoneKind, decode, encode};
use crate::core::jobs::{Action, Detail, Job, JobKey};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Loose, Pos, Reason, Vec3, Work, World};
use std::collections::BTreeMap;

const CHEST: Pos = [1, 64, 0];
const HIVE: Pos = [3, 64, 0];

#[derive(Default)]
struct Farm {
    now: u64,
    blocks: BTreeMap<Pos, (&'static str, bool)>,
    honey: &'static str,
    stock: Counts,
    bats: Vec<(u128, Vec3)>,
    loose: u32,
    dropped: Vec<Pos>,
    cargo: Counts,
    bees: Vec<Creature>,
    resting_bees: Vec<u64>,
    fed: Vec<u64>,
    refuse_use: bool,
    unloaded: bool,
    full: bool,
    spilled: u32,
}

impl World for Farm {
    fn time(&self) -> u64 {
        self.now
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.unloaded {
            return BlockView::Unloaded;
        }
        self.blocks.get(&p).map_or(BlockView::Air, |&(id, mature)| BlockView::Block { id: id.into(), mature })
    }
    fn property(&self, _: Pos, _: &str) -> Option<String> {
        Some(self.honey.into())
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        (p == CHEST).then(|| self.stock.clone())
    }
    fn cargo(&self, _: ColonistId) -> Counts {
        self.cargo.clone()
    }
    fn consume(&mut self, _: ColonistId, item: &str) -> Result<(), Reason> {
        let n = self.cargo.get_mut(item).filter(|n| **n > 0).ok_or_else(|| Reason::WaitingFor(item.into()))?;
        *n -= 1;
        Ok(())
    }
    fn give(&mut self, _: ColonistId, item: &str, _: Option<&str>) -> Result<(), Reason> {
        if self.full {
            self.spilled += 1;
            return Ok(());
        }
        *self.cargo.entry(item.into()).or_default() += 1;
        Ok(())
    }
    fn restore_block(&mut self, _: Pos, _: &str, props: &[(String, String)]) -> bool {
        assert_eq!(props, [("honey_level".to_owned(), "0".to_owned())]);
        self.honey = "0";
        true
    }
    fn creatures(&self, _: Pos, _: i32) -> Vec<Creature> {
        self.bees.clone()
    }
    fn ready_to_breed(&self, handle: u64) -> bool {
        !self.resting_bees.contains(&handle)
    }
    fn interact(&mut self, c: ColonistId, target: u64, item: &str) -> Result<(), Reason> {
        self.consume(c, item)?;
        self.fed.push(target);
        Ok(())
    }
    fn items(&self, around: Pos, _: i32) -> Vec<Loose> {
        let pos = [around[0] as f64, around[1] as f64, around[2] as f64];
        vec![Loose { handle: 1, item: crate::core::mobs::GUANO.into(), count: self.loose, pos }]
    }
    fn bats_in_claim(&self, _: &crate::core::claims::Claim) -> Vec<(u128, Vec3)> {
        self.bats.clone()
    }
    fn drop_item(&mut self, p: Pos, _: &str) -> bool {
        self.dropped.push(p);
        true
    }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> {
        Ok(0)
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
    fn apply_bone_meal(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> {
        if self.refuse_use { Err(Reason::Refused("no".into())) } else { Ok(()) }
    }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

fn camp() -> Camp {
    let mut camp = Camp::new(1, "Bees", [0, 64, 0]);
    camp.rt.stockpiles.push(CHEST);
    camp
}

fn beekeeper(camp: &mut Camp) {
    camp.workplaces.push(Workplace { id: 7, work: Work::Ranch, tier: 1, origin: [0, 64, 0], rot: 0, station: [0, 64, 0], upgrading: None, style: None, building: "beekeeper".into() });
}

fn harvests(camp: &mut Camp, w: &Farm) -> Vec<Job> {
    let mut board = Vec::new();
    apiary::plan(camp, w, &mut board);
    board.retain(|j| matches!(j.detail, Detail::HiveHarvest { .. }));
    board
}

#[test]
fn harvest_is_planned_only_for_a_full_hive() {
    let mut camp = camp();
    beekeeper(&mut camp);
    let mut w = Farm { honey: "4", ..Farm::default() };
    w.blocks.insert(HIVE, ("minecraft:beehive", false));
    assert!(harvests(&mut camp, &w).is_empty());
    w.honey = "5";
    w.stock.insert("minecraft:glass_bottle".into(), 1);
    let jobs = harvests(&mut camp, &w);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].detail, Detail::HiveHarvest { tool: "minecraft:glass_bottle".into() });
}

#[test]
fn missing_hive_is_reported_once() {
    let mut camp = camp();
    beekeeper(&mut camp);
    let w = Farm::default();
    harvests(&mut camp, &w);
    harvests(&mut camp, &w);
    assert_eq!(camp.rt.notices.len(), 1);
}

#[test]
fn bat_leaves_guano_below_after_a_day_up_to_the_cap() {
    let mut camp = camp();
    let mut w = Farm { bats: vec![(9, [2.5, 66.1, 2.5])], ..Farm::default() };
    w.blocks.insert([2, 67, 2], ("minecraft:stone", false));
    w.blocks.insert([2, 63, 2], ("minecraft:stone", false));
    guano::tick(&mut camp, &mut w, 0);
    guano::tick(&mut camp, &mut w, 23_999);
    assert!(w.dropped.is_empty());
    w.loose = 8;
    guano::tick(&mut camp, &mut w, 24_200);
    assert!(w.dropped.is_empty());
    w.loose = 7;
    guano::tick(&mut camp, &mut w, 24_400);
    assert_eq!(w.dropped, vec![[2, 64, 2]]);
}

#[test]
fn farmers_fertilise_a_growing_crop_with_guano() {
    let mut camp = camp();
    camp.add_zone(ZoneKind::Farm, [4, 64, 4], [5, 64, 4]).unwrap();
    let mut w = Farm::default();
    w.blocks.insert([4, 64, 4], ("minecraft:wheat", true));
    w.stock.insert("minecraft:bone_meal".into(), 5);
    w.blocks.insert([5, 64, 4], ("minecraft:wheat", false));
    let mut board = Vec::new();
    guano::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
    w.stock.insert(crate::core::mobs::GUANO.into(), 1);
    guano::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].at, [5, 64, 4]);
}

#[test]
fn saves_without_roosts_still_load() {
    let camp = camp();
    let text = encode(&camp);
    assert!(!text.contains("roosts"));
    assert!(decode(&text).unwrap().roosts.is_empty());
}

#[test]
fn hive_limit_follows_hut_level() {
    for level in 0..=8 {
        assert_eq!(apiary::max_hives(level), usize::from(level.min(6)));
    }
}

#[test]
fn guano_drop_respects_rule_and_nearby_cap() {
    assert!(guano::may_drop(0, true));
    assert!(guano::may_drop(7, true));
    assert!(!guano::may_drop(8, true));
    assert!(!guano::may_drop(9, true));
    assert!(!guano::may_drop(0, false));
}

#[test]
fn guano_clock_waits_a_full_day() {
    assert!(!guano::due(24_999, 1_000));
    assert!(guano::due(25_000, 1_000));
    assert!(!guano::due(999, 1_000));
}

#[test]
fn harvest_mode_selects_only_available_allowed_tools() {
    use apiary::HarvestMode;
    assert_eq!(HarvestMode::Comb.tool(true, true), Some("minecraft:shears"));
    assert_eq!(HarvestMode::Comb.tool(false, true), None);
    assert_eq!(HarvestMode::Honey.tool(true, true), Some("minecraft:glass_bottle"));
    assert_eq!(HarvestMode::Honey.tool(true, false), None);
    assert_eq!(HarvestMode::Both.tool(false, true), Some("minecraft:glass_bottle"));
    assert_eq!(HarvestMode::Both.tool(false, false), None);
}

#[test]
fn armadillo_data_defines_brushing() {
    use crate::core::animals::data::{self, ProductType};
    let map: serde_json::Value = serde_json::from_str(include_str!("../../../../data/foundry_settlements/data_maps/entity_type/animal.json")).unwrap();
    let def = data::decode(&map["values"]["minecraft:armadillo"]).unwrap();
    assert!(def.pen());
    assert_eq!(def.herd.as_deref(), Some("shepherd"));
    let product = &def.products()[0];
    assert_eq!(product.kind, ProductType::Interact);
    assert_eq!(product.tool.as_deref(), Some("minecraft:brush"));
    assert_eq!(product.result, "minecraft:armadillo_scute");
    assert_eq!(product.count, 1);
    assert_eq!(product.interval, 12_000);
}

const POPPY: &str = "minecraft:poppy";

fn bee(handle: u64, x: f64) -> Creature {
    Creature { handle, kind: "minecraft:bee".into(), pos: [x, 64.0, 0.5], can_breed: true, ..Creature::default() }
}

fn worker() -> Camp {
    let mut camp = camp();
    camp.enlist(1, "Ada", 0);
    beekeeper(&mut camp);
    camp
}

fn outside(camp: &Camp) -> Pos {
    let claim = crate::core::claims::Claim::of(camp);
    (1..400).map(|x| [x, 64, 0]).find(|p| !claim.holds(*p)).unwrap()
}

fn breedings(camp: &mut Camp, w: &Farm) -> Vec<Job> {
    let mut board = Vec::new();
    apiary::plan(camp, w, &mut board);
    board.retain(|j| matches!(j.detail, Detail::Breed { .. }));
    board
}

#[test]
fn hives_and_bees_outside_the_claim_are_left_alone() {
    let mut camp = worker();
    camp.radius = 0;
    let far = outside(&camp);
    camp.workplaces[0].station = [far[0] - 1, 64, 0];
    let mut w = Farm { honey: "5", ..Farm::default() };
    w.blocks.insert(far, ("minecraft:beehive", false));
    assert!(harvests(&mut camp, &w).is_empty());
    w.blocks.insert([far[0] - 1, 64, 0], ("minecraft:beehive", false));
    w.stock.insert(POPPY.into(), 2);
    w.bees = vec![bee(1, f64::from(far[0]) + 0.5), bee(2, f64::from(far[0]) + 1.5)];
    camp.rt.apiary_scan_at = None;
    assert!(breedings(&mut camp, &w).is_empty());
    assert_eq!(camp.rt.apiary_hives[&7], [[far[0] - 1, 64, 0]]);
    let harvest = Action::HiveHarvest { pos: far, tool: "minecraft:glass_bottle".into() };
    w.cargo.insert("minecraft:glass_bottle".into(), 1);
    assert_eq!(apiary::act(&mut camp, 0, &mut w, &harvest, 0), Ok(true));
    assert_eq!(w.honey, "5");
}

#[test]
fn only_nearby_ready_bees_are_paired() {
    let mut camp = worker();
    let mut w = Farm { bees: vec![bee(1, 0.5), bee(2, 9.5)], ..Farm::default() };
    w.blocks.insert(HIVE, ("minecraft:beehive", false));
    w.stock.insert(POPPY.into(), 2);
    assert!(breedings(&mut camp, &w).is_empty());
    w.bees = vec![bee(1, 0.5), bee(2, 2.0)];
    w.resting_bees = vec![2];
    assert!(breedings(&mut camp, &w).is_empty());
    w.resting_bees.clear();
    assert_eq!(breedings(&mut camp, &w)[0].detail, Detail::Breed { food: POPPY.into(), pair: [1, 2] });
}

#[test]
fn flowers_are_used_only_when_both_bees_can_be_fed() {
    let mut camp = worker();
    let mut w = Farm { bees: vec![bee(1, 0.5), bee(2, 12.5)], ..Farm::default() };
    w.cargo.insert(POPPY.into(), 2);
    let feed = Action::BreedBees { pair: [1, 2], food: POPPY.into() };
    assert!(apiary::act(&mut camp, 0, &mut w, &feed, 0).is_err());
    w.bees[1] = bee(2, 1.5);
    w.resting_bees = vec![2];
    assert!(apiary::act(&mut camp, 0, &mut w, &feed, 0).is_err());
    assert!(w.fed.is_empty());
    assert_eq!(w.cargo[POPPY], 2);
    w.resting_bees.clear();
    assert_eq!(apiary::act(&mut camp, 0, &mut w, &feed, 0), Ok(true));
    assert_eq!(w.fed, [1, 2]);
    assert_eq!(w.cargo[POPPY], 0);
}

#[test]
fn harvest_empties_the_hive_for_one_bottle() {
    let mut camp = worker();
    let mut w = Farm { honey: "5", ..Farm::default() };
    w.blocks.insert(HIVE, ("minecraft:beehive", false));
    w.cargo.insert("minecraft:glass_bottle".into(), 2);
    let harvest = Action::HiveHarvest { pos: HIVE, tool: "minecraft:glass_bottle".into() };
    assert_eq!(apiary::act(&mut camp, 0, &mut w, &harvest, 0), Ok(true));
    assert_eq!(w.honey, "0");
    assert_eq!(w.cargo["minecraft:glass_bottle"], 1);
    assert_eq!(w.cargo["minecraft:honey_bottle"], 1);
}

#[test]
fn harvest_without_a_bottle_leaves_the_honey() {
    let mut camp = worker();
    let mut w = Farm { honey: "5", ..Farm::default() };
    w.blocks.insert(HIVE, ("minecraft:beehive", false));
    let harvest = Action::HiveHarvest { pos: HIVE, tool: "minecraft:glass_bottle".into() };
    assert!(apiary::act(&mut camp, 0, &mut w, &harvest, 0).is_err());
    assert_eq!(w.honey, "5");
}

#[test]
fn fertilising_uses_exactly_one_guano() {
    let camp = camp();
    let mut w = Farm { refuse_use: true, full: true, ..Farm::default() };
    w.blocks.insert([4, 64, 4], ("minecraft:wheat", false));
    w.cargo.insert(crate::core::mobs::GUANO.into(), 3);
    assert!(guano::fertilise(&camp, &mut w, ColonistId(1), [4, 64, 4]).is_err());
    assert_eq!(w.cargo[crate::core::mobs::GUANO], 3);
    w.refuse_use = false;
    assert_eq!(guano::fertilise(&camp, &mut w, ColonistId(1), [4, 64, 4]), Ok(true));
    assert_eq!(w.cargo[crate::core::mobs::GUANO], 2);
    assert_eq!(w.spilled, 0);
    assert!(!w.cargo.contains_key("minecraft:bone_meal"));
}

#[test]
fn soil_only_zones_are_fertilised_and_the_rule_stops_it() {
    let mut camp = camp();
    camp.add_zone(ZoneKind::Farm, [4, 63, 4], [4, 63, 4]).unwrap();
    let mut w = Farm::default();
    w.blocks.insert([4, 64, 4], ("minecraft:wheat", false));
    w.stock.insert(crate::core::mobs::GUANO.into(), 1);
    camp.rt.mob_rules.bat_guano = false;
    let mut board = Vec::new();
    guano::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
    camp.rt.mob_rules.bat_guano = true;
    guano::plan(&camp, &w, &mut board);
    assert_eq!(board[0].at, [4, 64, 4]);
}

#[test]
fn unloaded_surroundings_are_not_reported_as_no_beehive() {
    let mut camp = worker();
    let w = Farm { unloaded: true, ..Farm::default() };
    harvests(&mut camp, &w);
    assert!(camp.rt.notices.is_empty());
}

#[test]
fn a_second_bee_out_of_reach_costs_no_flower() {
    let mut camp = worker();
    let mut w = Farm { bees: vec![bee(1, 2.5), bee(2, 4.5)], ..Farm::default() };
    w.cargo.insert(POPPY.into(), 2);
    let feed = Action::BreedBees { pair: [1, 2], food: POPPY.into() };
    let xp = camp.colonists[0].xp.0;
    assert!(apiary::act(&mut camp, 0, &mut w, &feed, 0).is_err());
    assert!(w.fed.is_empty());
    assert_eq!(w.cargo[POPPY], 2);
    assert_eq!(camp.colonists[0].xp.0, xp);
}

#[test]
fn a_refused_crop_does_not_block_its_zone() {
    let mut camp = camp();
    camp.add_zone(ZoneKind::Farm, [4, 64, 4], [5, 64, 4]).unwrap();
    let mut w = Farm::default();
    w.blocks.insert([4, 64, 4], ("minecraft:wheat", false));
    w.blocks.insert([5, 64, 4], ("minecraft:wheat", false));
    w.stock.insert(crate::core::mobs::GUANO.into(), 1);
    camp.rt.backoff.insert(JobKey::Plant { pos: [4, 64, 4] }, (600, Reason::Refused("no".into())));
    let mut board = Vec::new();
    guano::plan(&camp, &w, &mut board);
    assert_eq!(board[0].at, [5, 64, 4]);
}

#[test]
fn crops_outside_the_claim_are_not_fertilised() {
    let mut camp = camp();
    camp.radius = 0;
    let far = outside(&camp);
    let mut w = Farm::default();
    w.blocks.insert(far, ("minecraft:wheat", false));
    w.cargo.insert(crate::core::mobs::GUANO.into(), 1);
    assert_eq!(guano::fertilise(&camp, &mut w, ColonistId(1), far), Ok(true));
    assert_eq!(w.cargo[crate::core::mobs::GUANO], 1);
}
