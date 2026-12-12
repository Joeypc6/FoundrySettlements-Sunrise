use super::super::{apiary, guano};
use crate::core::camp::{Camp, Workplace, ZoneKind, decode, encode};
use crate::core::jobs::{Detail, Job};
use crate::core::{BlockView, ColonistId, Counts, Face, Loose, Pos, Reason, Vec3, Work, World};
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
}

impl World for Farm {
    fn time(&self) -> u64 {
        self.now
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> {
        None
    }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        self.blocks.get(&p).map_or(BlockView::Air, |&(id, mature)| BlockView::Block { id: id.into(), mature })
    }
    fn property(&self, _: Pos, _: &str) -> Option<String> {
        Some(self.honey.into())
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        (p == CHEST).then(|| self.stock.clone())
    }
    fn cargo(&self, _: ColonistId) -> Counts {
        Counts::new()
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
