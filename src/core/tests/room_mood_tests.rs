//! RM2: room impressiveness mood, sleeping thoughts and the beauty need.

use super::*;
use crate::core::beauty;
use crate::core::room_mood::{self as rmood, RoomMood, Slept, impressiveness_mood, sleep_thought};
use crate::core::rooms::{Hint, Role, Room, RoomBook, Stats};
use std::collections::HashSet;

fn room(role: Role, beds: &[Pos], impressiveness: f32, beauty: f32, min: Pos, max: Pos) -> Room {
    let mut cells = HashSet::new();
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                cells.insert([x, y, z]);
            }
        }
    }
    Room {
        building: 1,
        role,
        cells: cells.into(),
        floor: 9,
        doors: vec![],
        beds: beds.to_vec(),
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Stats { impressiveness, beauty, ..Default::default() },
        hint: Hint::default(),
        min,
        max,
        t_c: None,
        thermal: Default::default(),
    }
}

fn book(rooms: Vec<Room>) -> RoomBook {
    let mut b = RoomBook::default();
    b.rooms = rooms;
    b.scans = 1;
    b
}

#[test]
fn the_impressiveness_table_has_every_row() {
    // (impressiveness, bedroom value, other rooms' value)
    let rows = [
        (-50.0, -2, 0),
        (19.9, -2, 0),
        (20.0, 0, 0),
        (29.9, 0, 0),
        (30.0, 1, 0),
        (39.9, 1, 0),
        (40.0, 2, 2),
        (49.9, 2, 2),
        (50.0, 3, 3),
        (64.9, 3, 3),
        (65.0, 4, 4),
        (84.9, 4, 4),
        (85.0, 5, 5),
        (119.9, 5, 5),
        (120.0, 6, 6),
        (169.9, 6, 6),
        (170.0, 7, 7),
        (239.9, 7, 7),
        (240.0, 8, 8),
        (900.0, 8, 8),
    ];
    for (i, bed, other) in rows {
        assert_eq!(impressiveness_mood(i, true), bed, "bedroom {i}");
        assert_eq!(impressiveness_mood(i, false), other, "other {i}");
    }
}

#[test]
fn sleeping_thoughts_follow_the_room() {
    let bed = [2, 64, 2];
    let own = book(vec![room(Role::Bedroom, &[bed, [2, 64, 3]], 45.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    let (k, t) = sleep_thought(&own, Some(bed), 100).unwrap();
    assert_eq!((k, t.raw), (Slept::Own, 2));
    assert_eq!(t.until, 100 + rmood::SLEPT_FOR);
    // An awful bedroom is -2, a mediocre one +1.
    let awful = book(vec![room(Role::Bedroom, &[bed, [2, 64, 3]], 10.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    assert_eq!(sleep_thought(&awful, Some(bed), 0).unwrap().1.raw, -2);
    let meh = book(vec![room(Role::Bedroom, &[bed, [2, 64, 3]], 35.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    assert_eq!(sleep_thought(&meh, Some(bed), 0).unwrap().1.raw, 1);
    // A shared bedroom (two beds) takes one off its table row.
    let shared = book(vec![room(Role::Bedroom, &[bed, [2, 64, 3], [4, 64, 2], [4, 64, 3]], 45.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    assert_eq!(sleep_thought(&shared, Some(bed), 0).map(|(k, t)| (k, t.raw)), Some((Slept::Shared, 1)));
    // Barracks: -1 whatever its impressiveness.
    let bar = book(vec![room(Role::Barracks, &[bed, [2, 64, 3], [4, 64, 2], [4, 64, 3]], 300.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    assert_eq!(sleep_thought(&bar, Some(bed), 0).map(|(k, t)| (k, t.raw)), Some((Slept::Barracks, -1)));
    // A hospital bed: no thought.
    let hosp = book(vec![room(Role::Hospital, &[bed, [2, 64, 3]], 90.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    assert!(sleep_thought(&hosp, Some(bed), 0).is_none());
    // A bed in no room: outside. No bed at all: the ground.
    assert_eq!(sleep_thought(&book(vec![]), Some(bed), 0).map(|(k, t)| (k, t.raw)), Some((Slept::Outside, -3)));
    assert_eq!(sleep_thought(&book(vec![]), None, 0).map(|(k, t)| (k, t.raw)), Some((Slept::Ground, -4)));
    // Rooms never scanned: no judgement of a bed yet.
    assert!(sleep_thought(&RoomBook::default(), Some(bed), 0).is_none());
}

#[test]
fn thoughts_expire_and_double_into_foundry_mood() {
    let mut rm = RoomMood::default();
    rm.slept = Some((Slept::Own, rmood::Thought { raw: 3, until: 100, impressiveness: 55.0 }));
    rm.dined = Some(rmood::Thought { raw: 5, until: 50, impressiveness: 90.0 });
    rm.relaxed = Some(rmood::Thought { raw: 8, until: 200, impressiveness: 300.0 });
    // The need is neutral at 50: no beauty thought.
    assert_eq!(rm.total(10), (3 + 5 + 8) * 2);
    assert_eq!(rm.total(60), (3 + 8) * 2);
    assert_eq!(rm.total(150), 8 * 2);
    assert_eq!(rm.total(250), 0);
    assert_eq!(rm.thoughts(10).len(), 3);
    assert!(rm.thoughts(10)[0].0.to_english().contains("somewhat impressive") || rm.thoughts(10)[0].0.to_english().contains("slightly impressive"));
    // The beauty thought joins (need 90 = +10 raw, need 0 = -15 raw).
    rm.beauty_need = 90.0;
    assert_eq!(rm.total(250), 20);
    rm.beauty_need = 0.0;
    assert_eq!(rm.total(250), -30);
}

#[test]
fn an_old_save_loads_with_a_neutral_need() {
    let rm: RoomMood = serde_json::from_str("{\"beauty_need\":70.0}").unwrap();
    assert_eq!(rm.beauty_need, 70.0);
    let d: RoomMood = Default::default();
    assert_eq!(d.beauty_need, 50.0);
    assert_eq!(d.total(0), 0);
    // A whole colonist without the field (a save from before RM2) loads.
    let m = &mut Mock::default();
    let camp = camp_with(1, m);
    let mut v = serde_json::to_value(&camp.colonists[0]).unwrap();
    v.as_object_mut().unwrap().remove("room_mood");
    let c: Colonist = serde_json::from_value(v).unwrap();
    assert_eq!(c.room_mood.beauty_need, 50.0);
}

#[test]
fn the_beauty_need_rises_in_a_pretty_room_and_falls_in_filth() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [2.5, 64.0, 2.5]);
    camp.rt.rooms = book(vec![room(Role::Room, &[], 100.0, 6.0, [0, 64, 0], [5, 66, 5])]);
    for t in 1..=100u64 {
        camp.room_mood_pass(&m, t * 200);
    }
    assert_eq!(camp.colonists[0].room_mood.beauty_need, 100.0);
    assert_eq!(camp.colonists[0].room_mood.mood, 30);
    camp.rt.rooms = book(vec![room(Role::Room, &[], 100.0, -5.0, [0, 64, 0], [5, 66, 5])]);
    for t in 101..=400u64 {
        camp.room_mood_pass(&m, t * 200);
    }
    assert_eq!(camp.colonists[0].room_mood.beauty_need, 0.0);
    assert_eq!(camp.colonists[0].room_mood.mood, -30);
    // The mood page lists it with the same value.
    assert_eq!(camp.colonists[0].mood_lines(400 * 200).iter().map(|(_, v)| *v).collect::<Vec<_>>(), vec![-30]);
}

#[test]
fn outdoors_the_beauty_comes_from_the_blocks_around() {
    let m = &mut Mock::default();
    let plain = rmood::perceived_beauty(&RoomBook::default(), m, [0, 64, 0]);
    // Plain ground (dirt) is a little ugly, never pretty.
    assert!((-2.0..=0.0).contains(&plain), "{plain}");
    // Flowers on the ground around the colonist make it pretty; vomit makes it ugly.
    for dx in -8..=8 {
        for dz in -8..=8 {
            block(m, [dx, 64, dz], "minecraft:blue_orchid");
        }
    }
    let flowers = rmood::perceived_beauty(&RoomBook::default(), m, [0, 64, 0]);
    assert!(flowers > 2.5, "{flowers}");
    for dx in -8..=8 {
        for dz in -8..=8 {
            block(m, [dx, 64, dz], "foundry_settlements:vomit");
        }
    }
    // FILTH-FL3: outdoors filth counts its outdoor value (-12 for vomit).
    let sick = rmood::perceived_beauty(&RoomBook::default(), m, [0, 64, 0]);
    assert!((-15.0..-10.0).contains(&sick), "{sick}");
    assert!(beauty::mood_for_beauty(flowers) > 0);
}

#[test]
fn a_meal_in_a_dining_room_and_play_in_a_rec_room_give_their_thoughts() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    camp.rt.rooms = book(vec![
        room(Role::Dining, &[], 130.0, 0.0, [0, 64, 0], [5, 66, 5]),
        room(Role::Rec, &[], 45.0, 0.0, [20, 64, 0], [25, 66, 5]),
    ]);
    m.pos.insert(id, [2.5, 64.0, 2.5]);
    camp.colonists[0].hunger = 40.0;
    camp.room_mood_pass(&m, 200);
    assert!(camp.colonists[0].room_mood.dined.is_none());
    camp.colonists[0].hunger = 80.0;
    camp.room_mood_pass(&m, 400);
    let d = camp.colonists[0].room_mood.dined.unwrap();
    assert_eq!(d.raw, 6, "extremely impressive");
    assert_eq!(camp.colonists[0].room_mood.mood, 12);
    // Eating in the open: nothing.
    m.pos.insert(id, [50.5, 64.0, 50.5]);
    camp.colonists[0].room_mood.dined = None;
    camp.colonists[0].hunger = 20.0;
    camp.room_mood_pass(&m, 600);
    camp.colonists[0].hunger = 60.0;
    camp.room_mood_pass(&m, 800);
    assert!(camp.colonists[0].room_mood.dined.is_none());
    // Play in the rec room: the meter rises there.
    m.pos.insert(id, [22.5, 64.0, 2.5]);
    camp.colonists[0].recreation.level = 20.0;
    camp.room_mood_pass(&m, 1000);
    assert!(camp.colonists[0].room_mood.relaxed.is_none());
    camp.colonists[0].recreation.level = 60.0;
    camp.room_mood_pass(&m, 1200);
    assert_eq!(camp.colonists[0].room_mood.relaxed.unwrap().raw, 2, "decent");
}

#[test]
fn sleep_sets_the_thought_and_the_social_pass_uses_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let bed = [2, 64, 2];
    camp.colonists[0].bed = Some(bed);
    camp.colonists[0].asleep = true;
    m.pos.insert(id, [2.5, 64.0, 2.5]);
    camp.rt.rooms = book(vec![room(Role::Bedroom, &[bed, [2, 64, 3]], 90.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    camp.room_mood_pass(&m, 200);
    assert_eq!(camp.colonists[0].room_mood.slept.unwrap().0, Slept::Own);
    assert_eq!(camp.colonists[0].room_mood.mood, 10);
    // Asleep the need holds.
    assert_eq!(camp.colonists[0].room_mood.beauty_need, 50.0);
}

#[test]
fn bed_comfort_changes_sleep_mood_without_repeating_room_bonus() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let bed = [2, 64, 2];
    camp.colonists[0].bed = Some(bed);
    camp.colonists[0].asleep = true;
    m.pos.insert(id, [2.5, 64.0, 2.5]);
    camp.rt.rooms = book(vec![room(Role::Bedroom, &[bed, [2, 64, 3]], 90.0, 0.0, [0, 64, 0], [5, 66, 5])]);
    block(&mut m, bed, "foundry_settlements:single_bed");
    camp.room_mood_pass(&m, 200);
    assert_eq!(camp.colonists[0].room_mood.slept.unwrap().1.raw, 5);
    block(&mut m, bed, "foundry_settlements:sleeping_spot");
    camp.room_mood_pass(&m, 400);
    assert_eq!(camp.colonists[0].room_mood.slept.unwrap().1.raw, 2);
    block(&mut m, bed, "minecraft:red_bed");
    camp.room_mood_pass(&m, 600);
    assert_eq!(camp.colonists[0].room_mood.slept.unwrap().1.raw, 5);
}
