use crate::core::events::EventState;
use crate::core::river_flood::{
    FLOOD_RADIUS, FloodCell, FloodEffect, FloodProbe, MAX_FLOOD_CELLS, plan_flood,
};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::BTreeMap;

/// Flat ground at y 63 with a river along x = 0 whose surface is y 63.
#[derive(Default)]
struct River {
    blocks: BTreeMap<Pos, FloodProbe>,
    unloaded: bool,
}

impl World for River {
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn event_flood_river(&self, _center: Pos, _radius: i32) -> Option<Pos> {
        Some([0, 63, 0])
    }
    fn event_flood_probe(&self, p: Pos) -> FloodProbe {
        if let Some(b) = self.blocks.get(&p) {
            return b.clone();
        }
        match p {
            [0, 63, _] => FloodProbe::Water,
            [_, y, _] if y <= 63 => FloodProbe::Solid,
            _ => FloodProbe::Air,
        }
    }
    fn event_flood_fill(&mut self, p: Pos) -> bool {
        self.blocks.insert(p, FloodProbe::Water);
        true
    }
    fn event_flood_drain(&mut self, p: Pos, plant: Option<&str>) -> bool {
        if self.unloaded {
            return false;
        }
        match (self.event_flood_probe(p), plant) {
            (FloodProbe::Water | FloodProbe::Air, Some(id)) => {
                self.blocks.insert(p, FloodProbe::Plant(id.to_owned()));
            }
            (FloodProbe::Water, None) => {
                self.blocks.remove(&p);
            }
            _ => {}
        }
        true
    }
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
    fn block(&self, _p: Pos) -> BlockView {
        BlockView::Air
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::default()
    }
    fn take(
        &mut self,
        _c: ColonistId,
        _from: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(
        &mut self,
        _c: ColonistId,
        _to: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(
        &mut self,
        _c: ColonistId,
        _pos: Pos,
        _item: &str,
        _yaw: Option<f32>,
        _props: &[(String, String)],
    ) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
}

#[test]
fn water_rises_one_block_within_bounds() {
    let (wet, _) = plan_flood(&River::default(), [0, 63, 0], &[]);
    assert!(!wet.is_empty() && wet.len() <= MAX_FLOOD_CELLS);
    assert!(wet.iter().all(|c| c.pos[1] == 64
        && c.pos[0].abs() <= FLOOD_RADIUS
        && c.pos[2].abs() <= FLOOD_RADIUS));
}

#[test]
fn player_blocks_are_neither_filled_nor_within_spill_reach() {
    let mut w = River::default();
    w.blocks.insert([5, 64, 0], FloodProbe::Keep);
    let (wet, rim) = plan_flood(&w, [0, 63, 0], &[]);
    assert!(
        wet.iter()
            .chain(&rim)
            .all(|c| (c.pos[0] - 5).abs() + c.pos[2].abs() >= 7)
    );
}

#[test]
fn fields_and_huts_stay_out_of_spill_reach() {
    use crate::core::Work;
    use crate::core::camp::{Workplace, Zone, ZoneKind};
    let mut camp = super::events_framework_tests::test_camp(2);
    camp.zones
        .push(Zone::new(1, ZoneKind::Farm, [8, 63, -12], [10, 63, -10]));
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Farm,
        tier: 1,
        origin: [12, 64, 12],
        rot: 0,
        station: [12, 64, 12],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    let mut w = River::default();
    assert!(camp.start_river_flood(&mut w, 0, 10));
    let cells = &camp.trade.events.floods[0].cells;
    assert!(!cells.is_empty());
    for c in cells {
        let [x, _, z] = c.pos;
        // The zone is padded one block, the hut four; water runs seven.
        let field = (7 - x).max(x - 11).max(0) + (-13 - z).max(z + 9).max(0);
        let hut = (8 - x).max(x - 16).max(0) + (8 - z).max(z - 16).max(0);
        assert!(field >= 7 && hut >= 7, "{:?}", c.pos);
    }
}

#[test]
fn plants_are_put_back_and_player_changes_stay() {
    let mut camp = super::events_framework_tests::test_camp(2);
    let mut w = River::default();
    w.blocks.insert(
        [3, 64, 3],
        FloodProbe::Plant("minecraft:short_grass".into()),
    );
    assert!(camp.start_river_flood(&mut w, 100, 24_000));
    assert_eq!(w.event_flood_probe([3, 64, 3]), FloodProbe::Water);
    assert!(!camp.start_river_flood(&mut w, 100, 24_000));
    w.blocks.insert([2, 64, 2], FloodProbe::Solid);
    camp.river_flood_step(&mut w, 100 + 23_999);
    assert_eq!(w.event_flood_probe([1, 64, 1]), FloodProbe::Water);
    camp.river_flood_step(&mut w, 100 + 24_000);
    assert!(camp.trade.events.floods.is_empty());
    assert_eq!(w.event_flood_probe([1, 64, 1]), FloodProbe::Air);
    assert_eq!(w.event_flood_probe([2, 64, 2]), FloodProbe::Solid);
    assert_eq!(
        w.event_flood_probe([3, 64, 3]),
        FloodProbe::Plant("minecraft:short_grass".into())
    );
}

#[test]
fn a_saved_flood_restores_after_a_restart_once_loaded() {
    let mut camp = super::events_framework_tests::test_camp(2);
    let mut w = River::default();
    assert!(camp.start_river_flood(&mut w, 0, 10));
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    camp.trade.events = serde_json::from_str(&saved).unwrap();
    w.unloaded = true;
    camp.river_flood_step(&mut w, 20);
    assert_eq!(camp.trade.events.floods.len(), 1);
    w.unloaded = false;
    camp.river_flood_step(&mut w, 40);
    assert!(camp.trade.events.floods.is_empty());
    assert_eq!(w.event_flood_probe([1, 64, 1]), FloodProbe::Air);
}

#[test]
fn old_saves_load_without_floods() {
    let mut saved = serde_json::to_value(EventState::default()).unwrap();
    saved.as_object_mut().unwrap().remove("floods");
    let old: EventState = serde_json::from_value(saved).unwrap();
    assert_eq!(old.floods, Vec::<FloodEffect>::new());
    let _: FloodCell = serde_json::from_str(r#"{"pos":[0,64,0]}"#).unwrap();
}
