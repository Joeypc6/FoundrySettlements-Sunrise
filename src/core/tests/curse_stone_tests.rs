use super::*;
use crate::core::events::EventState;
use crate::core::{ColonistId, Counts, Face, Reason, Vec3};
use std::collections::BTreeMap;

#[derive(Default)]
struct StoneWorld {
    set: BTreeMap<Pos, String>,
    unloaded: bool,
}

impl World for StoneWorld {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.unloaded {
            BlockView::Unloaded
        } else if let Some(id) = self.set.get(&p) {
            BlockView::Block {
                id: id.clone(),
                mature: false,
            }
        } else if p[1] < 64 {
            BlockView::Block {
                id: "minecraft:grass_block".into(),
                mature: false,
            }
        } else {
            BlockView::Air
        }
    }
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        self.set.insert(at, id.to_owned());
        true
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
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
}

fn cursed(w: &mut StoneWorld) -> Camp {
    let mut camp = Camp::new(1, "T", [0, 64, 0]);
    for i in 0..3 {
        camp.recruit(10 + i, "Col", 0);
    }
    camp.fire_event_by_id(w, 100, "curse_stone", None).unwrap();
    camp
}

#[test]
fn stone_is_built_far_away_marked_and_only_one_at_a_time() {
    let mut w = StoneWorld::default();
    let mut camp = cursed(&mut w);
    let curse = camp.trade.events.curse.clone().unwrap();
    assert!(curse.placed);
    let d = f64::from(curse.at[0]).hypot(f64::from(curse.at[2]));
    assert!((95.0..=161.0).contains(&d), "{d}");
    assert_eq!(w.set.get(&curse.core()).map(String::as_str), Some(STONE));
    assert!(
        camp.trade
            .events
            .markers
            .iter()
            .any(|m| m.id == MARKER_ID && m.pos == curse.at)
    );
    assert!(
        camp.fire_event_by_id(&mut w, 101, "curse_stone", None)
            .is_err()
    );
}

#[test]
fn unloaded_site_is_built_later_and_is_not_read_as_broken() {
    let mut w = StoneWorld {
        unloaded: true,
        ..Default::default()
    };
    let mut camp = cursed(&mut w);
    assert!(!camp.trade.events.curse.as_ref().unwrap().placed);
    w.unloaded = false;
    camp.curse_stone_step(&mut w, 200);
    assert!(camp.trade.events.curse.as_ref().unwrap().placed);
    w.unloaded = true;
    camp.curse_stone_step(&mut w, 300);
    assert!(camp.trade.events.curse.is_some());
}

#[test]
fn curse_lasts_until_the_stone_is_broken() {
    let mut w = StoneWorld::default();
    let mut camp = cursed(&mut w);
    camp.curse_stone_step(&mut w, 100 + 100 * DAY);
    let core = camp.trade.events.curse.as_ref().unwrap().core();
    assert!(camp.trade.events.markers.iter().any(|m| m.id == MARKER_ID));
    w.set.remove(&core);
    camp.curse_stone_step(&mut w, 101 + 100 * DAY);
    assert!(camp.trade.events.curse.is_none());
    assert!(camp.trade.events.markers.iter().all(|m| m.id != MARKER_ID));
}

#[test]
fn sleeplessness_drains_rest() {
    let mut w = StoneWorld::default();
    let mut camp = cursed(&mut w);
    camp.trade.events.curse.as_mut().unwrap().kind = CurseKind::Sleeplessness;
    let before = camp.colonists[0].rest;
    camp.curse_stone_step(&mut w, 1_100);
    assert!((before - camp.colonists[0].rest - TIRE_PER_TICK * 1_000.0).abs() < 0.001);
}

#[test]
fn curse_survives_a_save_and_old_saves_load() {
    let mut w = StoneWorld::default();
    let camp = cursed(&mut w);
    let loaded: EventState =
        serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.curse, camp.trade.events.curse);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.curse.is_none());
}
