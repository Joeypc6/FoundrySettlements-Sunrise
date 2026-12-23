use crate::core::camp::{Zone, ZoneKind};
use crate::core::events::EventState;
use crate::core::lava_flow::{
    MAX_SOURCES, MOLTEN_TICKS, STEP_TICKS, WARNING_TICKS, plan_flow, volcanic_biome,
};
use crate::core::river_flood::FloodProbe;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::BTreeMap;

/// Flat ground at y 63.
#[derive(Default)]
struct Land {
    blocks: BTreeMap<Pos, FloodProbe>,
    lava: Vec<Pos>,
    cooled: Vec<Pos>,
    unloaded: bool,
}

impl World for Land {
    fn event_lava_reach(&self, _p: Pos) -> Option<u8> {
        Some(3)
    }
    fn event_flood_probe(&self, p: Pos) -> FloodProbe {
        if self.cooled.contains(&p) {
            return FloodProbe::Solid;
        }
        if self.lava.contains(&p) {
            return FloodProbe::Keep;
        }
        if let Some(b) = self.blocks.get(&p) {
            return b.clone();
        }
        if p[1] <= 63 {
            FloodProbe::Solid
        } else {
            FloodProbe::Air
        }
    }
    fn event_lava_pour(&mut self, p: Pos) -> bool {
        self.lava.push(p);
        true
    }
    fn event_lava_cool(&mut self, p: Pos) -> bool {
        if self.unloaded {
            return false;
        }
        self.cooled.push(p);
        true
    }
    fn block(&self, p: Pos) -> BlockView {
        if self.lava.contains(&p) && !self.cooled.contains(&p) {
            return BlockView::Block {
                id: "minecraft:lava".into(),
                mature: false,
            };
        }
        match self.event_flood_probe(p) {
            FloodProbe::Solid => BlockView::Block {
                id: "minecraft:stone".into(),
                mature: false,
            },
            _ => BlockView::Air,
        }
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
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
fn only_volcanic_and_nether_biomes_count() {
    for id in [
        "minecraft:basalt_deltas",
        "minecraft:crimson_forest",
        "example:volcanic_peaks",
    ] {
        assert!(volcanic_biome(id), "{id}");
    }
    for id in ["minecraft:plains", "minecraft:river", "netherlands:meadow"] {
        assert!(!volcanic_biome(id), "{id}");
    }
}

#[test]
fn the_plan_is_capped_and_keeps_clear_of_builds_water_and_drops() {
    let camp = super::events_framework_tests::test_camp(2);
    let c = camp.center;
    let vent = [c[0] + 24, 64, c[2]];
    let mut w = Land::default();
    assert_eq!(plan_flow(&camp, &w, vent, 3).len(), MAX_SOURCES);
    for bad in [FloodProbe::Keep, FloodProbe::Water] {
        w.blocks.insert(vent, bad);
        assert!(plan_flow(&camp, &w, vent, 3).is_empty());
    }
    w.blocks.clear();
    w.blocks.insert([vent[0] + 1, 63, vent[2]], FloodProbe::Air);
    assert!(plan_flow(&camp, &w, vent, 3).is_empty());
    w.blocks.clear();
    let mut near = camp.clone();
    near.zones.push(Zone::new(1, ZoneKind::Farm, vent, vent));
    assert!(plan_flow(&near, &w, vent, 3).is_empty());
}

#[test]
fn it_warns_pours_slowly_cools_and_survives_a_save() {
    let mut camp = super::events_framework_tests::test_camp(2);
    let mut w = Land::default();
    assert!(camp.start_lava_flow(&mut w, 0, 7, None));
    assert!(!camp.start_lava_flow(&mut w, 0, 7, None));
    camp.lava_flow_step(&mut w, WARNING_TICKS - 1);
    assert!(w.lava.is_empty());
    let mut now = WARNING_TICKS;
    camp.lava_flow_step(&mut w, now);
    assert_eq!(w.lava.len(), 1);
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    camp.trade.events = serde_json::from_str(&saved).unwrap();
    while camp.trade.events.lava[0].cool_at.is_none() {
        now += STEP_TICKS;
        camp.lava_flow_step(&mut w, now);
    }
    assert!(w.lava.len() <= MAX_SOURCES);
    w.unloaded = true;
    camp.lava_flow_step(&mut w, now + MOLTEN_TICKS);
    assert_eq!(camp.trade.events.lava.len(), 1);
    w.unloaded = false;
    camp.lava_flow_step(&mut w, now + MOLTEN_TICKS);
    assert!(camp.trade.events.lava.is_empty());
    assert_eq!(w.cooled, w.lava);
}

#[test]
fn a_hole_dug_while_it_runs_cools_the_sources_that_reach_it() {
    let mut camp = super::events_framework_tests::test_camp(2);
    let mut w = Land::default();
    assert!(camp.start_lava_flow(&mut w, 0, 7, None));
    let plan = camp.trade.events.lava[0].cells.clone();
    let mut now = WARNING_TICKS;
    for _ in 0..3 {
        camp.lava_flow_step(&mut w, now);
        now += STEP_TICKS;
    }
    assert_eq!(w.lava.len(), 3);
    let reaches = |a: Pos, b: Pos| (a[0] - b[0]).abs() + (a[2] - b[2]).abs() <= 3;
    let near = w.lava[0];
    // Beside the vent, under a cell the flow has not poured yet.
    let hole = [near[0], near[1] - 1, near[2] + 1];
    assert!(!w.lava.contains(&[hole[0], near[1], hole[2]]));
    w.blocks.insert(hole, FloodProbe::Air);
    let fed: Vec<Pos> = w.lava.iter().copied().filter(|&p| reaches(p, hole)).collect();
    camp.lava_flow_step(&mut w, now);
    assert!(fed.iter().all(|p| w.cooled.contains(p)));
    for _ in 0..MAX_SOURCES {
        now += STEP_TICKS;
        camp.lava_flow_step(&mut w, now);
    }
    // Nothing that can reach the hole was poured afterwards.
    assert!(w.lava[3..].iter().all(|&p| !reaches(p, hole)));
    assert!(w.lava.iter().all(|p| plan.contains(p)));
}

#[test]
fn a_saved_flow_without_a_reach_watches_the_widest_one() {
    let old: crate::core::lava_flow::LavaFlow =
        serde_json::from_str(r#"{"next":1,"cells":[[0,64,0]],"placed":0}"#).unwrap();
    assert_eq!(old.reach, 7);
}

#[test]
fn old_saves_load_without_lava() {
    let mut saved = serde_json::to_value(EventState::default()).unwrap();
    saved.as_object_mut().unwrap().remove("lava");
    let loaded: EventState = serde_json::from_value(saved).unwrap();
    assert!(loaded.lava.is_empty());
}
