//! Work spots (B4): the spot per turn, placement rejections and the blocked/free check (a child of `tests`, so it shares its mock).

use super::*;
use crate::core::blueprint::{Blueprint, Part};
use crate::core::claims::Claim;
use crate::core::placement::{self, CellState, PlacementError};
use crate::core::work_spot::{self, spot_of, spots_of};

const SMOKER: &str = "minecraft:smoker";

fn station_bp(block: &str) -> Blueprint {
    placement::block_blueprint(block, block)
}

fn ground(p: Pos) -> CellState {
    if p[1] < 64 { CellState::Solid { id: "minecraft:stone".into(), container: false } } else { CellState::Air }
}

#[test]
fn the_spot_is_in_front_and_turns_with_the_building() {
    let at = [10, 64, 10];
    assert_eq!(spot_of(at, 0), [10, 64, 9]);
    assert_eq!(spot_of(at, 1), [11, 64, 10]);
    assert_eq!(spot_of(at, 2), [10, 64, 11]);
    assert_eq!(spot_of(at, 3), [9, 64, 10]);
    assert_eq!(spots_of(&station_bp(SMOKER), at, 1), vec![(at, [11, 64, 10])]);
    assert!(spots_of(&station_bp("minecraft:oak_planks"), at, 0).is_empty());
}

#[test]
fn a_station_is_rejected_when_its_spot_is_blocked_taken_or_off_land() {
    let camp = Camp::new(7, "Test", CENTER);
    let claim = Claim::of(&camp);
    let bp = station_bp(SMOKER);
    let origin = [10, 64, 10];
    let plot = placement::footprint(&bp, origin, 0, &[]);
    assert_eq!(placement::validate(&camp, &claim, &bp, origin, 0, plot, ground), Ok(()));
    let walled = |p: Pos| if p == [10, 64, 9] { CellState::Solid { id: "minecraft:stone".into(), container: false } } else { ground(p) };
    assert_eq!(placement::validate(&camp, &claim, &bp, origin, 0, plot, walled), Err(PlacementError::WorkSpotBlocked([10, 64, 9])));
    // Turned so the spot is free again.
    assert_eq!(placement::validate(&camp, &claim, &bp, origin, 1, placement::footprint(&bp, origin, 1, &[]), walled), Ok(()));
    // A second station may not stand where the first one's spot is.
    let mut camp = camp;
    camp.place_order(bp.clone(), [10, 64, 10], 0, None, &[], None).unwrap();
    let on_spot = [10, 64, 9];
    let plot = placement::footprint(&bp, on_spot, 0, &[]);
    assert!(placement::validate(&camp, &claim, &bp, on_spot, 0, plot, ground).is_err());
    // Another station's own spot on the same cell is refused too.
    let facing = [10, 64, 8];
    let plot = placement::footprint(&bp, facing, 2, &[]);
    assert_eq!(placement::validate(&camp, &claim, &bp, facing, 2, plot, ground), Err(PlacementError::WorkSpotBlocked([10, 64, 9])));
    // Off the colony's land.
    let far = [200, 64, 200];
    let plot = placement::footprint(&bp, far, 0, &[]);
    assert!(matches!(placement::validate(&camp, &claim, &bp, far, 0, plot, ground), Err(PlacementError::OutsideLand { .. })));
}

#[test]
fn a_blocked_spot_pauses_the_station_and_a_cleared_one_resumes_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let at = [10, 64, 30];
    let mut bp = station_bp(SMOKER);
    bp.parts[0] = Part { at: [0, 0, 0], block: SMOKER.into(), item: SMOKER.into(), facing: None, props: Vec::new() };
    camp.place_order(bp, at, 0, None, &[], None).unwrap();
    m.blocks.insert(at, BlockView::Block { id: SMOKER.into(), mature: false });
    assert_eq!(camp.work_spot_of(at), Some([10, 64, 29]));
    assert!(!camp.work_spot_blocked(&m, at));
    block(&mut m, [10, 64, 29], "minecraft:stone");
    assert!(camp.work_spot_blocked(&m, at));
    assert_eq!(camp.blocked_stations(&m), vec![at]);
    assert_eq!(Reason::WorkSpotBlocked.line().to_english(), "Work spot blocked");
    m.blocks.remove(&[10, 64, 29]);
    assert!(!camp.work_spot_blocked(&m, at));
    assert!(!camp.work_spot_blocked(&m, [1, 64, 1]), "a block no order built has no spot");
    assert!(work_spot::is_station(SMOKER));
}

#[test]
fn only_placed_stations_get_a_work_area_once() {
    let mut camp = Camp::new(7, "Test", CENTER);
    camp.place_order(station_bp(SMOKER), [10, 64, 10], 0, None, &[], None).unwrap();
    let candidates = camp.spot_candidates();
    assert_eq!(candidates, vec![([10, 64, 10], [10, 64, 9])]);
    assert!(work_spot::placed_areas(&candidates, |_| None).is_empty());
    assert!(work_spot::placed_areas(&candidates, |_| Some("minecraft:stone".into())).is_empty());
    let areas = work_spot::placed_areas(&candidates, |_| Some(SMOKER.into()));
    assert_eq!(areas, vec![work_spot::WorkArea { spot: [10, 64, 9], station: SMOKER.into() }]);
}

#[test]
fn hand_placed_stations_get_the_spot_their_front_faces() {
    let at = [10, 64, 10];
    assert_eq!(work_spot::hand_spot(at, Some("north")), (at, [10, 64, 9]));
    assert_eq!(work_spot::hand_spot(at, Some("east")), (at, [11, 64, 10]));
    assert_eq!(work_spot::hand_spot(at, None), (at, [10, 65, 10]), "no front: the top of the station");
    assert_eq!(work_spot::hand_spot(at, Some("up")), (at, [10, 65, 10]));
}

#[test]
fn only_stations_no_order_built_count_as_hand_placed() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let (built, smoker, bench) = ([10, 64, 10], [20, 64, 20], [12, 64, 12]);
    camp.place_order(station_bp(SMOKER), built, 0, None, &[], None).unwrap();
    camp.rt.stations = vec![built, smoker];
    camp.rt.benches = vec![bench];
    camp.rt.production = vec![(smoker, SMOKER.into())];
    assert_eq!(camp.hand_stations(), vec![bench, smoker]);
}
