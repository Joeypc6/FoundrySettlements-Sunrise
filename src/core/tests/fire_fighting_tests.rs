//! FIRE-F4: firefighting (FIRE.md section 13, the F4 list).

use super::*;
use crate::core::camp::Task;
use crate::core::fire::{Attached, BeatTarget, Cause, MAX_SIZE};
use crate::core::fire_fighting::{self as fight, Alarm, BLOW, BUCKET, WATER_BUCKET, infernos, score, slots};
use crate::core::jobs::{Action, Stage};

/// A bookshelf burns by its id alone (flam 1.0), with no block tags.
const SHELF: &str = "minecraft:bookshelf";
const FIRE_AT: Pos = [4, 64, 3];

fn put(m: &mut Mock, p: Pos, id: &str) {
    m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
}

fn calm(camp: &mut Camp) {
    camp.rt.blaze.settings.spread = false;
}

/// A record on a bookshelf at `p` that stands still (no passes), so only fighting changes it.
fn light(camp: &mut Camp, m: &mut Mock, p: Pos, size: f32) {
    put(m, p, SHELF);
    assert!(camp.ignite_at(m, p, size, Cause::Debug), "{p:?}");
    camp.fires.fires.iter_mut().find(|f| f.at == p).unwrap().next = u64::MAX;
}

fn size(camp: &Camp, p: Pos) -> Option<f32> {
    camp.fires.at(p).map(|f| f.size)
}

fn on_fire_duty(camp: &Camp, i: usize) -> bool {
    matches!(camp.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if fight::is_fire_work(k))
}

/// A long task that is no fire work: walk to a far post, then to another.
fn busy(camp: &mut Camp, i: usize) {
    let stages = vec![Stage::new([-12, 64, 0], Action::Watch), Stage::new([-14, 64, 0], Action::Watch)];
    camp.colonists[i].task = Some(Task::new(TaskKind::Deposit, stages, vec![], 0));
}

#[test]
fn the_score_weighs_what_burns_by_size_and_distance() {
    assert_eq!(score(10.0, 0.2, 0.0), 2.0);
    assert_eq!(score(4.0, 1.0, 0.0), 4.0);
    assert_eq!(score(4.0, 1.0, 16.0), 2.0);
    assert!(score(6.0, 1.0, 32.0) < score(4.0, 1.0, 4.0), "a nearer hut before a farther bedroom");
    assert_eq!((slots(0.99), slots(1.0), slots(MAX_SIZE)), (1, 2, 2));
}

#[test]
fn only_the_home_area_is_fought_for_and_goods_and_buildings_count_more() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    calm(&mut camp);
    let (wild, near, shelf) = ([-20, 64, -20], [14, 64, 10], [-7, 64, -7]);
    for (p, id) in [(wild, "minecraft:short_grass"), (near, "minecraft:short_grass"), (shelf, SHELF), (STOCK, "minecraft:chest")] {
        put(&mut m, p, id);
        assert!(camp.ignite_at(&mut m, p, 0.5, Cause::Debug), "{id}");
    }
    camp.plan(&m);
    camp.fire_targets(&m);
    let weight = |p: Pos| camp.rt.fight.targets.iter().find(|t| t.at == p).map(|t| t.weight);
    assert_eq!(weight(wild), None, "grass past the home area burns");
    assert_eq!(weight(near), Some(1.0));
    assert_eq!(weight(shelf), Some(2.0));
    assert_eq!(weight(STOCK), Some(4.0), "a stockpile container");
    // Inside a building: 4, whatever it is made of.
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    calm(&mut camp);
    let mut house = Blueprint::named("workshop").unwrap();
    house.name = "residence_1".into();
    camp.add_order(house, [-20, 64, -20], 0, None).unwrap();
    let inside = camp.orders[0].part_pos(0);
    light(&mut camp, &mut m, inside, 0.5);
    camp.colonists.clear();
    camp.fire_targets(&m);
    assert_eq!(camp.rt.fight.targets[0].weight, 4.0);
}

#[test]
fn a_cave_fire_far_under_the_camp_calls_nobody() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    let (cave, cellar) = ([3, 55, 3], [3, 56, 3]);
    light(&mut camp, &mut m, cave, MAX_SIZE);
    camp.plan(&m);
    camp.rt.fight.notes.clear();
    camp.fight_tick(&mut m, 1);
    assert!(camp.rt.fight.targets.is_empty() && camp.rt.fight.notes.is_empty(), "no target, no alarm");
    assert!(size(&camp, cave).is_some(), "it still burns and stays on record");
    // One block higher it counts, and only that one.
    light(&mut camp, &mut m, cellar, 1.0);
    camp.fire_targets(&m);
    assert_eq!(camp.rt.fight.targets.iter().map(|t| t.at).collect::<Vec<_>>(), [cellar]);
    camp.fight_tick(&mut m, 2);
    assert_eq!(camp.rt.fight.notes.len(), 1, "now the camp is told");
    // By a store down there the deep one counts too.
    camp.rt.stockpiles.push(cave);
    camp.fire_targets(&m);
    assert_eq!(camp.rt.fight.targets.len(), 2);
}

#[test]
fn a_blow_takes_32_hundredths_and_three_put_a_full_fire_out() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    light(&mut camp, &mut m, FIRE_AT, 1.0);
    assert!(!camp.beat(&mut m, BeatTarget::Fire(FIRE_AT), BLOW));
    assert!((size(&camp, FIRE_AT).unwrap() - 0.68).abs() < 1e-5);
    assert!(!camp.beat(&mut m, BeatTarget::Fire(FIRE_AT), BLOW));
    assert!(camp.beat(&mut m, BeatTarget::Fire(FIRE_AT), BLOW), "0.04 left: out");
    assert_eq!(size(&camp, FIRE_AT), None);
}

/// The ticks between a lone fighter's blows.
fn blow_gaps(hired: bool) -> Vec<u64> {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    if hired {
        camp.colonists[0].hired = Some(Work::Firefight);
    }
    light(&mut camp, &mut m, FIRE_AT, 0.99);
    let (mut last, mut seen, mut at) = (0.99_f32, Vec::new(), None);
    for _ in 0..200 {
        camp.tick(&mut m);
        let now = size(&camp, FIRE_AT).unwrap_or(0.0);
        if now < last {
            if let Some(then) = at {
                seen.push(m.time - then);
            }
            at = Some(m.time);
            last = now;
        }
        m.advance();
    }
    assert_eq!(size(&camp, FIRE_AT), None, "{}", camp.colonists[0].status);
    seen
}

#[test]
fn a_blow_lands_every_second_and_a_firefighter_hut_is_quicker() {
    assert_eq!(blow_gaps(false), vec![20, 20]);
    assert_eq!(blow_gaps(true), vec![14, 14]);
}

#[test]
fn a_bucket_takes_one_off_its_fire_and_half_off_those_next_to_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let (beside, far) = ([5, 64, 3], [7, 64, 3]);
    light(&mut camp, &mut m, FIRE_AT, MAX_SIZE);
    light(&mut camp, &mut m, beside, 1.0);
    light(&mut camp, &mut m, far, 1.0);
    let id = camp.colonists[0].id;
    assert_eq!(camp.do_splash(0, &mut m, FIRE_AT), Err(Reason::WaitingFor(WATER_BUCKET.into())), "no water, no throw");
    add(m.cargo.entry(id).or_default(), WATER_BUCKET, 1);
    assert_eq!(camp.do_splash(0, &mut m, FIRE_AT), Ok(true));
    assert_eq!(size(&camp, FIRE_AT), Some(0.75));
    assert_eq!(size(&camp, beside), Some(0.5));
    assert_eq!(size(&camp, far), Some(1.0));
    assert_eq!(m.cargo[&id].get(BUCKET), Some(&1));
    assert_eq!(m.cargo[&id].get(WATER_BUCKET), None);
    assert_eq!(camp.rt.fight.splashes, vec![FIRE_AT]);
}

#[test]
fn rejected_bucket_replacement_preserves_cargo_and_fire() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let water = [-6, 64, -6];
    put(&mut m, water, "minecraft:water");
    light(&mut camp, &mut m, FIRE_AT, 1.0);
    m.refuse_cargo_replacement = true;
    add(m.cargo.entry(id).or_default(), BUCKET, 1);
    let before = m.cargo(id);
    assert!(camp.do_fill(0, &mut m, water).is_err());
    assert_eq!(m.cargo(id), before);
    m.cargo.insert(id, Counts::from([(WATER_BUCKET.into(), 1)]));
    let before = m.cargo(id);
    assert!(camp.do_splash(0, &mut m, FIRE_AT).is_err());
    assert_eq!(m.cargo(id), before);
    assert_eq!(size(&camp, FIRE_AT), Some(1.0));
    assert!(camp.rt.fight.splashes.is_empty());
}

#[test]
fn a_big_fire_gets_a_bucket_from_stock_or_filled_at_water_and_filled_again() {
    // A full one in stock.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    stock(&mut m, WATER_BUCKET, 1);
    light(&mut camp, &mut m, FIRE_AT, 1.2);
    let thrown = run(&mut camp, &mut m, 400, |c, _| !c.rt.fight.splashes.is_empty());
    assert!(thrown, "{}", camp.colonists[0].status);
    assert!((size(&camp, FIRE_AT).unwrap() - 0.2).abs() < 1e-5);
    // An empty one in stock and water near: filled, thrown, filled again.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    stock(&mut m, BUCKET, 1);
    put(&mut m, [-6, 64, -6], "minecraft:water");
    light(&mut camp, &mut m, FIRE_AT, 1.2);
    let id = camp.colonists[0].id;
    let refilled = run(&mut camp, &mut m, 600, |c, m| !c.rt.fight.splashes.is_empty() && m.cargo(id).contains_key(WATER_BUCKET));
    assert!(refilled, "{} {:?}", camp.colonists[0].status, m.cargo(id));
    // A small fire is beaten, bucket or no bucket.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    stock(&mut m, WATER_BUCKET, 1);
    light(&mut camp, &mut m, FIRE_AT, 0.9);
    assert!(run(&mut camp, &mut m, 400, |c, _| c.fires.fires.is_empty()));
    assert!(camp.rt.fight.splashes.is_empty());
    assert_eq!(in_stock(&m, WATER_BUCKET), 1);
}

#[test]
fn a_firefighter_huts_worker_takes_a_bucket_along_and_keeps_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].hired = Some(Work::Firefight);
    stock(&mut m, WATER_BUCKET, 1);
    let id = camp.colonists[0].id;
    assert!(run(&mut camp, &mut m, 400, |_, m| m.cargo(id).contains_key(WATER_BUCKET)));
    run(&mut camp, &mut m, 400, |_, _| false);
    assert!(m.cargo(id).contains_key(WATER_BUCKET), "not put back as unused cargo");
    assert!(crate::core::camp::keeps(BUCKET, Some(Work::Firefight), false));
    assert!(!crate::core::camp::keeps(BUCKET, None, false));
}

#[test]
fn only_a_free_colonist_with_the_column_on_who_is_no_pyromaniac_fights() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    assert!(camp.can_fight(0), "firefighting is on by default");
    camp.colonists[0].priorities.set(Work::Firefight, 0);
    assert!(!camp.can_fight(0));
    camp.colonists[0].hired = Some(Work::Firefight);
    assert!(camp.can_fight(0), "the hut's own work");
    camp.colonists[0].traits = vec![Trait::Pyromaniac];
    assert!(!camp.can_fight(0));
    camp.colonists[0].traits.clear();
    camp.rt.downed.push(camp.colonists[0].id);
    assert!(!camp.can_fight(0));
    camp.rt.downed.clear();
    camp.colonists[0].prisoner = Some(crate::core::prison::Prisoner { id: 1, kind: crate::core::prison::Kind::Raider, resistance: 1.0, order: crate::core::prison::Order::Recruit, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 100.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    assert!(!camp.can_fight(0));
    camp.colonists[0].prisoner = None;
    camp.colonists[0].burning = Some(Attached { size: 0.2, next: 0 });
    assert!(!camp.can_fight(0));
    camp.colonists[0].burning = None;
    camp.colonists[0].sick = true;
    assert!(!camp.can_fight(0));
}

#[test]
fn nobody_stands_in_a_fire_or_on_a_burning_floor() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let floor = [3, 63, 3];
    light(&mut camp, &mut m, FIRE_AT, 0.5);
    light(&mut camp, &mut m, floor, 0.5);
    assert!(camp.burning_cell([3, 64, 3]), "standing on it");
    assert!(camp.burning_cell(FIRE_AT), "in it");
    assert!(!camp.burning_cell([0, 64, 0]));
    // A flame block is never stood in, and neither is the cell under it.
    camp.fires.fires[0].visual = Some([5, 65, 3]);
    assert!(camp.burning_cell([5, 64, 3]));
    let spot = camp.fight_spot(&m, FIRE_AT, 0, fight::REACH_UP, false).expect("a spot");
    assert!(!camp.burning_cell(spot), "{spot:?}");
    assert!((spot[0] - FIRE_AT[0]).abs() <= 3 && (spot[2] - FIRE_AT[2]).abs() <= 3);
    // Four up is in reach; five needs a bucket.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    light(&mut camp, &mut m, [4, 68, 3], 0.5);
    light(&mut camp, &mut m, [14, 69, 3], 0.5);
    assert!(camp.fight_spot(&m, [4, 68, 3], 0, fight::REACH_UP, false).is_some());
    assert!(camp.fight_spot(&m, [14, 69, 3], 0, fight::REACH_UP, false).is_none());
    assert!(camp.fight_spot(&m, [14, 69, 3], 0, fight::BUCKET_UP, false).is_some());
}

#[test]
fn of_an_inferno_only_the_edges_are_fought() {
    // A 4 x 4 sheet at full size: 16 in all.
    let sheet: Vec<(Pos, f32)> = (0..4).flat_map(|x| (0..4).map(move |z| ([x, 64, z], 1.0))).collect();
    let found = infernos(&sheet).concat();
    assert_eq!(found.len(), 16);
    let edges: Vec<Pos> = found.iter().filter(|f| f.1).map(|f| f.0).collect();
    assert_eq!(edges.len(), 4, "the corners: {edges:?}");
    assert!(edges.contains(&[0, 64, 0]) && edges.contains(&[3, 64, 3]));
    // Under 15 in total it is only a fire; a gap of three splits it.
    assert!(infernos(&sheet[..14]).is_empty());
    let apart: Vec<(Pos, f32)> = (0..16).map(|k| ([k * 3, 64, 0], 1.0)).collect();
    assert!(infernos(&apart).is_empty());
    // In the camp: the middle is no target, and the colony is told to pull back.
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    calm(&mut camp);
    for &(p, size) in &sheet {
        light(&mut camp, &mut m, [p[0] - 8, 64, p[2] - 8], size);
    }
    camp.tick(&mut m);
    assert_eq!(camp.rt.fight.targets.len(), 4);
    assert!(camp.rt.fight.notes.contains(&Alarm::Inferno));
    // No spot with three fires within two blocks of it.
    let mut m2 = Mock::default();
    let mut one = camp_with(1, &mut m2);
    for &(p, size) in &sheet {
        light(&mut one, &mut m2, [p[0] - 8, 64, p[2] - 8], size);
    }
    let corner = [-8, 64, -8];
    let spot = one.fight_spot(&m2, corner, 0, fight::REACH_UP, true).expect("a spot off the edge");
    let near = one.fires.fires.iter().filter(|f| (0..3).all(|k| (f.at[k] - spot[k]).abs() <= 2)).count();
    assert!(near < 3, "{spot:?}: {near}");
}

#[test]
fn a_fighter_with_twenty_points_of_burns_stops_for_this_incident() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    camp.area_paint(crate::core::areas::Target::Home, [30, 64, 3], [30, 64, 3], false).unwrap();
    light(&mut camp, &mut m, [30, 64, 3], 0.9);
    assert!(run(&mut camp, &mut m, 5, |c, _| on_fire_duty(c, 0)), "{}", camp.colonists[0].status);
    let id = camp.colonists[0].id;
    camp.fires.burns.insert(id.0, 19.5);
    camp.tick(&mut m);
    assert!(on_fire_duty(&camp, 0));
    camp.fires.burns.insert(id.0, 20.0);
    camp.tick(&mut m);
    assert!(!on_fire_duty(&camp, 0));
    assert_eq!(camp.colonists[0].status.key, "status.foundry_settlements.fire_pulled_back");
    run(&mut camp, &mut m, 100, |_, _| false);
    assert!(!on_fire_duty(&camp, 0), "not sent back");
    // The next incident starts afresh.
    camp.beat(&mut m, BeatTarget::Fire([30, 64, 3]), MAX_SIZE);
    run(&mut camp, &mut m, 5, |_, _| false);
    assert!(camp.fires.incidents.is_empty() && camp.rt.fight.quit.is_empty());
}

#[test]
fn the_bells_ring_every_five_seconds_and_the_chat_speaks_every_thirty() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    calm(&mut camp);
    let bell = [3, 64, -3];
    put(&mut m, bell, "minecraft:bell");
    camp.area_paint(crate::core::areas::Target::Home, [20, 64, 0], [20, 64, 0], false).unwrap();
    light(&mut camp, &mut m, [20, 64, 0], 0.5);
    let (mut rings, mut told) = (Vec::new(), Vec::new());
    for _ in 0..=600 {
        camp.tick(&mut m);
        let ring = std::mem::take(&mut camp.rt.fight.ring);
        if !ring.is_empty() {
            assert_eq!(ring, vec![bell]);
            rings.push(m.time);
        }
        for note in std::mem::take(&mut camp.rt.fight.notes) {
            told.push((m.time, note));
        }
        m.advance();
    }
    assert_eq!(rings, vec![0, 100, 200, 300, 400, 500, 600]);
    assert_eq!(told.iter().map(|t| t.0).collect::<Vec<_>>(), vec![0, 600]);
    let Alarm::Fire { building, direction } = &told[0].1 else { panic!("{told:?}") };
    assert_eq!(building, &None, "no building near");
    assert_eq!(direction.to_english(), "east");
    // Out: the bells fall silent.
    camp.beat(&mut m, BeatTarget::Fire([20, 64, 0]), MAX_SIZE);
    run(&mut camp, &mut m, 300, |_, _| false);
    assert!(camp.rt.fight.ring.is_empty() && camp.rt.fight.notes.is_empty());
}

#[test]
fn priority_one_drops_its_work_at_once_and_three_finishes_its_stage() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    light(&mut camp, &mut m, FIRE_AT, 0.9);
    busy(&mut camp, 0);
    camp.tick(&mut m);
    assert!(on_fire_duty(&camp, 0), "{}", camp.colonists[0].status);

    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    camp.colonists[0].priorities.set(Work::Firefight, 3);
    light(&mut camp, &mut m, FIRE_AT, 0.9);
    busy(&mut camp, 0);
    camp.tick(&mut m);
    assert!(!on_fire_duty(&camp, 0), "its stage first");
    assert!(run(&mut camp, &mut m, 100, |c, _| on_fire_duty(c, 0)), "{}", camp.colonists[0].status);
    assert!(m.pos[&camp.colonists[0].id][0] > -13.0, "never walked to the second post");
}

#[test]
fn a_bell_rung_by_hand_calls_priorities_three_and_four() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    camp.colonists[0].priorities.set(Work::Firefight, 4);
    camp.bell_rung();
    assert!(!camp.rt.fight.called, "no fire, no call");
    light(&mut camp, &mut m, FIRE_AT, 0.9);
    busy(&mut camp, 0);
    camp.tick(&mut m);
    assert!(!on_fire_duty(&camp, 0));
    camp.bell_rung();
    m.advance();
    camp.tick(&mut m);
    assert!(on_fire_duty(&camp, 0), "{}", camp.colonists[0].status);
}

#[test]
fn sleepers_within_48_blocks_get_up_for_it() {
    for (x, woken) in [(30, true), (55, false)] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        calm(&mut camp);
        m.night = true;
        camp.colonists[0].asleep = true;
        camp.colonists[0].task = Some(Task::new(TaskKind::Sleep, vec![Stage::new([0, 64, 0], Action::Sleep { bed: [0, 64, 0] })], vec![], 0));
        camp.area_paint(crate::core::areas::Target::Home, [x, 64, 0], [x, 64, 0], false).unwrap();
        light(&mut camp, &mut m, [x, 64, 0], 0.9);
        camp.tick(&mut m);
        assert_eq!(on_fire_duty(&camp, 0), woken, "{x}: {}", camp.colonists[0].status);
        assert_eq!(camp.colonists[0].asleep, !woken);
        if woken {
            m.advance();
            camp.tick(&mut m);
            assert!(on_fire_duty(&camp, 0), "and doesn't go back to bed: {}", camp.colonists[0].status);
        }
    }
}

#[test]
fn a_sleeper_beside_a_fire_wakes_and_no_bed_there_is_used() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    calm(&mut camp);
    m.night = true;
    camp.colonists[0].priorities.set(Work::Firefight, 0);
    let bed = [0, 64, 0];
    for (p, part) in [(bed, "head"), ([0, 64, -1], "foot")] {
        put(&mut m, p, "foundry_settlements:single_bed");
        m.props.insert((p, "part".into()), part.into());
        m.props.insert((p, "facing".into()), "south".into());
    }
    camp.colonists[0].bed = Some(bed);
    camp.plan(&m);
    camp.colonists[0].asleep = true;
    camp.colonists[0].task = Some(Task::new(TaskKind::Sleep, vec![Stage::new(bed, Action::Sleep { bed })], vec![], 0));
    light(&mut camp, &mut m, [0, 64, 2], 0.5);
    camp.tick(&mut m);
    assert!(!camp.colonists[0].asleep);
    assert!(camp.colonists[0].task.as_ref().is_none_or(|t| t.kind != TaskKind::Sleep));
    assert!(camp.plan_sleep(0, 1).is_none());
}

#[test]
fn a_colonist_beats_the_flames_off_another() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let burning = camp.colonists[1].id;
    camp.colonists[1].burning = Some(Attached { size: 0.5, next: 0 });
    m.pos.insert(burning, [8.5, 64.0, 0.5]);
    let out = run(&mut camp, &mut m, 200, |c, _| c.colonists[1].burning.is_none());
    assert!(out, "{} / {}", camp.colonists[0].status, camp.colonists[1].status);
    assert!(camp.colonists[0].xp.0[Work::Firefight.index()] > 0);
}

#[test]
fn a_fire_put_out_stays_out() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    calm(&mut camp);
    // Two flames beside one shelf: one is its picture, the other would be adopted once the first is gone.
    let (shelf, one, two) = ([4, 64, 3], [5, 64, 3], [3, 64, 3]);
    put(&mut m, shelf, SHELF);
    put(&mut m, one, "minecraft:fire");
    put(&mut m, two, "minecraft:fire");
    run(&mut camp, &mut m, 5, |_, _| false);
    assert_eq!(camp.fires.fires.len(), 1);
    assert!(camp.beat(&mut m, BeatTarget::Fire(shelf), MAX_SIZE));
    run(&mut camp, &mut m, 500, |_, _| false);
    assert!(camp.fires.fires.is_empty(), "{:?}", camp.fires.fires);
    assert_eq!((m.block(one), m.block(two)), (BlockView::Air, BlockView::Air));
    assert_eq!(m.block(shelf).id(), Some(SHELF), "the block stays");
}

#[test]
fn a_players_punch_is_a_blow_and_poured_water_puts_it_out_at_once() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    light(&mut camp, &mut m, FIRE_AT, 0.5);
    let flame = [4, 65, 3];
    camp.fires.fires[0].visual = Some(flame);
    assert!(camp.punch_fire(&mut m, flame));
    assert!((size(&camp, FIRE_AT).unwrap() - 0.18).abs() < 1e-5);
    assert!(!camp.punch_fire(&mut m, [9, 64, 9]));
    assert!(!camp.water_fire(&mut m, flame), "an empty bucket's click pours nothing");
    put(&mut m, flame, "minecraft:water");
    assert!(camp.water_fire(&mut m, flame));
    assert!(camp.fires.fires.is_empty());
}
