//! FILTH (FL3): what filth does: the room's labels, the kitchen's poisoning, the live room update, infection
//! and tending, mood, outdoor beauty and rubble underfoot.

use super::*;
use crate::core::beauty::{self, cleanliness_label};
use crate::core::body::{Body, Damage, HurtCtx, Kind as Part, Medicine, Rng, Side, TendCtx};
use crate::core::filth::{Kind, Walker, rubble_slow};
use crate::core::rooms::{Room, pasted_bounds};
use crate::core::{infection, poison, room_mood, surgery};

const FLOOR_Y: i32 = 63;
const ORIGIN: Pos = [20, FLOOR_Y, 20];

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

/// A plank hut with `w` x `d` floor cells inside, noted with the camp; returns its first floor cell.
fn hut(m: &mut Mock, camp: &mut Camp, w: i32, d: i32) -> Pos {
    let mut offsets = Vec::new();
    for x in 0..w + 2 {
        for z in 0..d + 2 {
            for y in 0..4 {
                if x == 0 || x == w + 1 || z == 0 || z == d + 1 || y == 0 || y == 3 {
                    offsets.push([x, y, z]);
                }
            }
        }
    }
    for o in &offsets {
        m.blocks.insert([ORIGIN[0] + o[0], ORIGIN[1] + o[1], ORIGIN[2] + o[2]], solid("minecraft:oak_planks"));
    }
    camp.note_pasted(pasted_bounds(&offsets, ORIGIN, 0), m.time);
    [ORIGIN[0] + 1, FLOOR_Y + 1, ORIGIN[2] + 1]
}

/// A kitchen of `w` x `d` floor cells (one of them the smoker's), scanned.
fn kitchen(w: i32, d: i32) -> (Mock, Camp, Pos) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(0, &mut m);
    let first = hut(&mut m, &mut camp, w, d);
    m.blocks.insert([first[0] + w - 1, first[1], first[2] + d - 1], solid("minecraft:smoker"));
    camp.rescan_rooms(&m);
    (m, camp, first)
}

fn room(camp: &Camp, at: Pos) -> Room {
    camp.rt.rooms.room_at(at).expect("a room").clone()
}

#[test]
fn the_labels_are_references() {
    for (c, name) in [(0.6, "Sterile"), (0.4, "Sterile"), (0.39, "Clean"), (0.0, "Clean"), (-0.05, "Clean"), (-0.06, "Slightly dirty"), (-0.4, "Slightly dirty"), (-0.41, "Dirty"), (-1.1, "Dirty"), (-1.11, "Very dirty"), (-15.0, "Very dirty")] {
        assert_eq!(cleanliness_label(c), name, "{c}");
    }
}

#[test]
fn a_single_blood_stain_leaves_a_kitchen_dirty_not_very_dirty_and_safe_to_cook_in() {
    let (mut m, mut camp, at) = kitchen(3, 4);
    assert_eq!(room(&camp, at).floor, 12);
    assert_eq!(cleanliness_label(room(&camp, at).stats.cleanliness), "Clean");
    assert!(camp.add_filth(&mut m, at, Kind::Blood, 5), "a thick one counts once");
    let r = room(&camp, at);
    assert!((r.stats.cleanliness - (-10.0 / 12.0)).abs() < 1e-4, "{}", r.stats.cleanliness);
    assert_eq!(cleanliness_label(r.stats.cleanliness), "Dirty");
    assert_eq!(poison::p_kitchen(Some(r.stats.cleanliness)), 0.0);
    // The cook hut's 3 x 3 is small enough that one stain is just past the colony sim's -1.1, still safe.
    let (mut m, mut camp, at) = kitchen(3, 3);
    camp.add_filth(&mut m, at, Kind::Blood, 1);
    let c = room(&camp, at).stats.cleanliness;
    assert!((c - (-10.0 / 9.0)).abs() < 1e-4, "{c}");
    assert_eq!((cleanliness_label(c), poison::p_kitchen(Some(c))), ("Very dirty", 0.0));
}

#[test]
fn the_kitchen_curve_starts_at_minus_two_and_tops_out_at_minus_five() {
    for (c, p) in [(0.6, 0.0), (0.0, 0.0), (-1.0, 0.0), (-2.0, 0.0), (-3.5, 0.025), (-5.0, 0.05), (-10.0, 0.05)] {
        assert!((poison::p_kitchen(Some(c)) - p).abs() < 1e-6, "{c}: {}", poison::p_kitchen(Some(c)));
    }
    assert_eq!(poison::p_kitchen(None), poison::P_OUTDOORS);
}

#[test]
fn a_vomit_filled_kitchen_poisons_one_batch_in_twenty() {
    let (mut m, mut camp, at) = kitchen(3, 3);
    assert_eq!(poison::p_kitchen(Some(room(&camp, at).stats.cleanliness)), 0.0);
    camp.fill_filth(&mut m, at, Kind::Vomit).unwrap();
    let c = room(&camp, at).stats.cleanliness;
    assert_eq!((cleanliness_label(c), poison::p_kitchen(Some(c))), ("Very dirty", 0.05));
}

#[test]
fn floors_and_cobwebs_have_references_cleanliness() {
    for (id, c) in [("foundry_settlements:sterile_tile", 0.6), ("minecraft:iron_block", 0.2), ("minecraft:gold_block", 0.2), ("minecraft:waxed_cut_copper", 0.2), ("minecraft:smooth_quartz", 0.2), ("minecraft:oak_planks", 0.0), ("minecraft:copper_ore", 0.0), ("minecraft:raw_copper_block", 0.0), ("minecraft:farmland", -1.0), ("minecraft:gravel", -1.0), ("minecraft:mud", -2.0)] {
        assert_eq!(beauty::floor_cleanliness(id), c, "{id}");
    }
    assert_eq!(beauty::cleanliness_of("minecraft:cobweb"), -5.0);
}

#[test]
fn the_live_update_matches_a_full_rescan() {
    let (mut m, mut camp, at) = kitchen(3, 4);
    let same = |camp: &mut Camp, m: &Mock, step: &str| {
        let live = room(camp, at);
        camp.rescan_rooms(m);
        let full = room(camp, at);
        assert_eq!(live.filth, full.filth, "{step}");
        for (a, b) in [(live.stats.cleanliness, full.stats.cleanliness), (live.stats.beauty, full.stats.beauty), (live.stats.impressiveness, full.stats.impressiveness), (live.stats.wealth, full.stats.wealth), (live.stats.space, full.stats.space)] {
            assert!((a - b).abs() < 1e-3, "{step}: {a} vs {b}");
        }
    };
    let clean = room(&camp, at).stats;
    camp.add_filth(&mut m, at, Kind::Dirt, 1);
    assert!(room(&camp, at).stats.cleanliness < clean.cleanliness, "at once, no scan");
    same(&mut camp, &m, "new");
    camp.add_filth(&mut m, at, Kind::Dirt, 2);
    same(&mut camp, &m, "thicker");
    camp.add_filth(&mut m, at, Kind::Vomit, 1);
    same(&mut camp, &m, "a worse kind takes the cell");
    camp.add_filth(&mut m, [at[0] + 1, at[1], at[2]], Kind::Rubble, 4);
    same(&mut camp, &m, "second cell");
    assert!(camp.clear_filth(&mut m, at));
    same(&mut camp, &m, "cleared");
    assert!(camp.clear_filth(&mut m, [at[0] + 1, at[1], at[2]]));
    assert!((room(&camp, at).stats.cleanliness - clean.cleanliness).abs() < 1e-4);
    assert_eq!(room(&camp, at).filth, 0);
}

#[test]
fn filth_makes_a_bedroom_worse_to_sleep_in() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(0, &mut m);
    let at = hut(&mut m, &mut camp, 4, 4);
    let bed = [at[0] + 3, at[1], at[2] + 2];
    m.blocks.insert(bed, solid("minecraft:red_bed"));
    m.blocks.insert([bed[0], bed[1], bed[2] + 1], solid("minecraft:red_bed"));
    // Fine walls and floor: impressive enough that the dirt can take a band away.
    for b in m.blocks.values_mut().filter(|b| **b == solid("minecraft:oak_planks")) {
        *b = solid("minecraft:gold_block");
    }
    camp.rescan_rooms(&m);
    let night = |camp: &Camp| room_mood::sleep_thought(&camp.rt.rooms, Some(bed), 0).expect("a thought").1;
    let clean = night(&camp);
    camp.fill_filth(&mut m, at, Kind::Vomit).unwrap();
    let dirty = night(&camp);
    assert!(dirty.impressiveness < clean.impressiveness, "{} {}", dirty.impressiveness, clean.impressiveness);
    assert!(dirty.raw < clean.raw, "{} {}", dirty.raw, clean.raw);
}

#[test]
fn filth_outdoors_is_less_ugly() {
    let id = Kind::Blood.id();
    assert_eq!((beauty::beauty_of(id, None), beauty::outdoor_beauty_of(id)), (-30.0, -9.0));
    assert_eq!(beauty::outdoor_beauty_of("minecraft:poppy"), beauty::beauty_of("minecraft:poppy", None));
    let mut m = Mock::default();
    let camp = camp_with(0, &mut m);
    let at = [10, 64, 10];
    let before = room_mood::perceived_beauty(&camp.rt.rooms, &m, at);
    m.blocks.insert(at, solid(id));
    let after = room_mood::perceived_beauty(&camp.rt.rooms, &m, at);
    let seen = (-8..=8).flat_map(|x: i32| (-8..=8).map(move |z: i32| x * x + z * z)).filter(|d| *d <= room_mood::SIGHT_SQ).count() as f32;
    assert!((before - after - 9.0 / seen).abs() < 1e-5, "{before} {after}");
}

#[test]
fn the_infection_factor_runs_through_its_three_points() {
    for (c, f) in [(-9.0, 1.0), (-5.0, 1.0), (-2.5, 0.75), (0.0, 0.5), (0.3, 0.41), (0.6, 0.32), (2.0, 0.32)] {
        assert!((surgery::infect_room(Some(c)) - f).abs() < 1e-6, "{c}: {}", surgery::infect_room(Some(c)));
    }
    assert_eq!(surgery::infect_room(None), 1.0);
}

fn cut() -> (Body, usize) {
    let mut b = Body::new();
    let torso = b.find(Part::Torso, Side::Center).unwrap();
    b.hurt_ctx(torso, 12.0, Damage::Cut, HurtCtx::default());
    (b, torso)
}

fn tend(b: &mut Body, torso: usize, room_factor: Option<f32>) -> Option<f32> {
    b.tend(&mut Rng::new(3), torso, 0, 5, Medicine::Medicine, TendCtx { room_factor, ..Default::default() })
}

#[test]
fn the_tending_room_counts_once() {
    let (mut b, torso) = cut();
    let base = b.parts[torso].injuries[0].infect_p;
    let q = tend(&mut b, torso, Some(0.5)).unwrap();
    let inj = &b.parts[torso].injuries[0];
    assert_eq!(inj.tend_room, Some(0.5));
    assert!((infection::roll_p(inj) - infection::tended_p(base, Some(q)) * 0.5).abs() < 1e-6);
    // A later visit, here for the infection, keeps the first room.
    b.parts[torso].injuries[0].infection = Some(crate::core::body::Infection { severity: 0.1, immunity: 0.0, tended_q: None, tended_left: 0.0 });
    assert!(tend(&mut b, torso, Some(1.0)).is_some());
    assert_eq!(b.parts[torso].injuries[0].tend_room, Some(0.5));
}

#[test]
fn a_surgical_cut_never_counts_the_tending_room() {
    let mut rng = Rng::new(1);
    let mut b = Body::new();
    let torso = b.find(Part::Torso, Side::Center).unwrap();
    b.hurt_ctx(torso, 12.0, Damage::Cut, HurtCtx::surgery(&mut rng, 0.32));
    tend(&mut b, torso, Some(0.32)).unwrap();
    assert_eq!(b.parts[torso].injuries[0].tend_room, Some(1.0));
    // The removal cut's check is the same.
    let (mut b, torso) = cut();
    assert!(b.add_infection_check(&mut rng, torso, 0, 0.15, 0.32));
    tend(&mut b, torso, Some(0.32)).unwrap();
    assert_eq!(b.parts[torso].injuries[0].tend_room, Some(1.0));
}

#[test]
fn a_wound_from_an_old_save_tends_as_before() {
    let (b, torso) = cut();
    let mut value = serde_json::to_value(&b.parts[torso].injuries[0]).unwrap();
    assert!(value.as_object_mut().unwrap().get("tend_room").is_none(), "nothing saved while unset");
    let inj: crate::core::body::Injury = serde_json::from_value(value).unwrap();
    assert_eq!(inj.tend_room, None);
    assert_eq!(infection::roll_p(&inj), infection::tended_p(inj.infect_p, inj.tended));
}

#[test]
fn the_patients_room_sets_the_factor() {
    let mut m = Mock::default();
    m.time = 1_000_000;
    let mut camp = camp_with(1, &mut m);
    assert_eq!(camp.tend_room_factor(&m, 0), Some(1.0), "outdoors");
    let at = hut(&mut m, &mut camp, 3, 3);
    camp.rescan_rooms(&m);
    m.pos.insert(camp.colonists[0].id, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5]);
    assert_eq!(camp.tend_room_factor(&m, 0), Some(0.5), "a clean room");
    camp.fill_filth(&mut m, at, Kind::Vomit).unwrap();
    assert_eq!(camp.tend_room_factor(&m, 0), Some(1.0), "a filthy one does not help");
    m.pos.remove(&camp.colonists[0].id);
    assert_eq!(camp.tend_room_factor(&m, 0), None);
}

#[test]
fn rubble_slows_by_kind_and_level_and_the_rule_spares_players_only() {
    let on = Walker::Player { slowed: true };
    let off = Walker::Player { slowed: false };
    for kind in Kind::ALL {
        let rubble = matches!(kind, Kind::Rubble | Kind::RockRubble);
        for level in 1..=kind.def().max {
            let want = if !rubble { 0.0 } else if level <= 2 { -0.15 } else { -0.3 };
            assert_eq!(rubble_slow(Walker::Colonist, Some((kind, level))), want, "{} {level}", kind.key());
            assert_eq!(rubble_slow(on, Some((kind, level))), want);
            assert_eq!(rubble_slow(off, Some((kind, level))), 0.0);
        }
    }
    assert_eq!(rubble_slow(Walker::Colonist, None), 0.0);
}
