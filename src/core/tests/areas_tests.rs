//! #854: allowed areas, the panic switch and the home area.

use super::*;
use crate::core::areas::{self, AREA_BOXES, AreaClick, Cells, Cuboid, HOME_BOXES, MAX_AREAS, Target, tool_box};
use crate::core::damage::Cause as Damage;
use crate::core::filth::Kind;
use crate::core::fire::{BeatTarget, Cause};
use crate::core::jobs::Action;
use crate::core::permissions::{Action as Right, Rank};
use crate::core::screens::{Click, Screen};
use crate::core::body::{Damage as Hurt, HERBAL_MEDICINE, Kind as Limb, Side};
use crate::core::recreation::Activity;
use crate::core::ui::build;

const YARD: (Pos, Pos) = ([-20, 60, -20], [-10, 70, -10]);
const IN_YARD: Pos = [-15, 64, -15];

fn painted(camp: &mut Camp, name: &str, (a, b): (Pos, Pos)) -> u32 {
    let id = camp.area_add(Some(name)).unwrap();
    camp.area_paint(Target::Area(id), a, b, false).unwrap();
    id
}

fn inside(m: &Mock, camp: &Camp, i: usize, (a, b): (Pos, Pos)) -> bool {
    Cuboid::new(a, b).contains(block_of(m.pos[&camp.colonists[i].id]))
}

fn dirt(camp: &mut Camp, m: &mut Mock, p: Pos) {
    m.set_filth(p, Some((Kind::Dirt, 1))).unwrap();
    camp.filth.insert(p);
}

fn cleaner(camp: &mut Camp, i: usize) {
    for work in Work::ALL {
        camp.colonists[i].priorities.set(work, 0);
    }
    camp.colonists[i].priorities.set(Work::Clean, 1);
}

#[test]
fn cells_paint_erase_and_invert_without_overlap() {
    let whole = Cuboid(-8, 0, -8, 7, 15, 7);
    let mut cells = Cells::default().with(Cuboid(0, 0, 0, 3, 3, 3)).with(Cuboid(2, 2, 2, 5, 5, 5)).without(Cuboid(1, 1, 1, 2, 2, 2));
    let want = |p: Pos| {
        let first = p.iter().all(|v| (0..=3).contains(v)) || p.iter().all(|v| (2..=5).contains(v));
        first && !p.iter().all(|v| (1..=2).contains(v))
    };
    for flipped in [false, true] {
        let mut volume = 0;
        for x in -8..8 {
            for y in 0..16 {
                for z in -8..8 {
                    let p = [x, y, z];
                    assert_eq!(cells.contains(p), want(p) != flipped, "{p:?} {flipped}");
                    assert!(cells.boxes().iter().filter(|b| b.contains(p)).count() <= 1, "{p:?} is stored once");
                    volume += i64::from(cells.contains(p));
                }
            }
        }
        assert_eq!(cells.volume(), volume);
        cells = cells.inverted(whole);
    }
    let row = (0..10).fold(Cells::default(), |cells, x| cells.with(Cuboid(x, 0, 0, x, 0, 0)));
    assert_eq!(row.boxes(), [Cuboid(0, 0, 0, 9, 0, 0)], "touching boxes become one");
    assert_eq!(tool_box([3, 64, 1], [1, 65, 4]), Cuboid(1, 63, 1, 3, 69, 4));
}

#[test]
fn areas_are_capped_in_number_shape_and_land() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let first = painted(&mut camp, "Yard", YARD);
    for bad in ["yard", "Home", "Unrestricted", " ", &"x".repeat(200)] {
        assert!(camp.area_add(Some(bad)).is_err(), "{bad:?}");
    }
    while camp.areas.list.len() < MAX_AREAS {
        camp.area_add(None).unwrap();
    }
    assert!(camp.area_add(None).is_err() && camp.area_copy(first).is_err());
    assert!(camp.area_paint(Target::Area(first), [0, 64, 0], [5000, 64, 0], false).is_err(), "past the claim");
    let dot = |k: i32| [(k % 10) * 2, 64, (k / 10) * 2];
    let fill = |camp: &mut Camp, target| (0..400).take_while(|&k| camp.area_paint(target, dot(k), dot(k), false).is_ok()).count();
    camp.areas.list[1].cells = Default::default();
    let second = camp.areas.list[1].id;
    assert_eq!(fill(&mut camp, Target::Area(second)), AREA_BOXES);
    let before = camp.areas.get(second).unwrap().clone();
    assert!(camp.area_paint(Target::Area(second), dot(300), dot(300), false).is_err());
    assert_eq!(camp.areas.get(second).unwrap(), &before, "a refused edit changes nothing");
    assert!(serde_json::to_string(&before).unwrap().len() < 4096);
    assert_eq!(fill(&mut camp, Target::Home), HOME_BOXES);
}

#[test]
fn an_area_is_copied_inverted_renamed_and_deleted() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let yard = painted(&mut camp, "Yard", YARD);
    let copy = camp.area_copy(yard).unwrap();
    camp.area_invert(copy).unwrap();
    let (a, b) = (camp.areas.get(yard).unwrap(), camp.areas.get(copy).unwrap());
    assert!(a.contains(IN_YARD) && !b.contains(IN_YARD) && b.contains(CENTER) && !b.contains([5000, 64, 0]));
    camp.area_rename(copy, "  Fields ").unwrap();
    assert!(camp.area_rename(copy, "yard").is_err());
    camp.area_rename(copy, "FIELDS").unwrap();
    assert_eq!(camp.areas.by_name("fields").unwrap().name, "FIELDS");
    let who = camp.colonists[0].id;
    camp.area_assign(who, Some(copy)).unwrap();
    camp.area_safe(Some(copy)).unwrap();
    camp.area_panic(true).unwrap();
    camp.area_delete(copy).unwrap();
    assert!(camp.colonists[0].area.is_none() && camp.areas.safe.is_none() && !camp.areas.panic);
    let blank = camp.area_add(None).unwrap();
    assert!(camp.area_assign(who, Some(blank)).is_err(), "an unpainted area holds nobody");
    assert!(camp.area_safe(Some(blank)).is_err() && camp.area_panic(true).is_err());
}

#[test]
fn work_is_taken_only_inside_the_area() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    cleaner(&mut camp, 0);
    let (near, far) = ([3, 64, 0], [-15, 64, -12]);
    camp.area_paint(Target::Home, YARD.0, YARD.1, false).unwrap();
    dirt(&mut camp, &mut m, near);
    dirt(&mut camp, &mut m, far);
    let yard = painted(&mut camp, "Yard", YARD);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [-15.0, 64.0, -15.0]);
    camp.area_assign(id, Some(yard)).unwrap();
    for _ in 0..1500 {
        camp.tick(&mut m);
        m.advance();
        assert!(inside(&m, &camp, 0, YARD), "{:?}", m.pos[&id]);
    }
    assert!(m.filth_at(far).is_none(), "the job inside is done: {}", camp.colonists[0].status);
    assert!(m.filth_at(near).is_some(), "the one outside waits");
    camp.area_assign(id, None).unwrap();
    assert!(run(&mut camp, &mut m, 1500, |_, m| m.filth_at(near).is_none()), "unrestricted again: {}", camp.colonists[0].status);
}

#[test]
fn a_colonist_outside_walks_back_in_and_a_new_area_ends_its_task() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    cleaner(&mut camp, 0);
    dirt(&mut camp, &mut m, [6, 64, 6]);
    assert!(run(&mut camp, &mut m, 400, |c, _| matches!(c.colonists[0].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Tidy { .. })))));
    let yard = painted(&mut camp, "Yard", YARD);
    let id = camp.colonists[0].id;
    camp.area_assign(id, Some(yard)).unwrap();
    assert!(run(&mut camp, &mut m, 400, |c, m| inside(m, c, 0, YARD)), "{}", camp.colonists[0].status);
    assert!(m.filth_at([6, 64, 6]).is_some());
}

#[test]
fn the_panic_switch_moves_everyone_but_the_guards_and_wakes_sleepers() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    camp.colonists[1].hired = Some(Work::Guard);
    let safe = painted(&mut camp, "Safe Inside", YARD);
    camp.area_safe(Some(safe)).unwrap();
    let other = painted(&mut camp, "Field", ([4, 60, 4], [12, 70, 12]));
    let sleeper = camp.colonists[2].id;
    camp.area_assign(sleeper, Some(other)).unwrap();
    let bed = [8, 64, 8];
    ordinary_bed(&mut m, bed);
    camp.colonists[2].bed = Some(bed);
    camp.colonists[2].rest = 5.0;
    m.night = true;
    assert!(run(&mut camp, &mut m, 600, |c, _| c.colonists[2].asleep), "{}", camp.colonists[2].status);
    camp.area_panic(true).unwrap();
    assert!(areas::of(&camp, &camp.colonists[1]).is_none(), "a guard is free");
    assert_eq!(areas::of(&camp, &camp.colonists[2]).unwrap().id, safe);
    assert!(run(&mut camp, &mut m, 600, |c, m| inside(m, c, 0, YARD) && inside(m, c, 2, YARD)), "{} / {}", camp.colonists[0].status, camp.colonists[2].status);
    assert_eq!(camp.colonists[2].bed, Some(bed), "the bed stays theirs");
    assert!(!areas::anywhere(&camp, &JobKey::Rescue { patient: sleeper.0 }));
    camp.area_panic(false).unwrap();
    assert_eq!(areas::of(&camp, &camp.colonists[2]).unwrap().id, other);
    assert!(areas::of(&camp, &camp.colonists[0]).is_none() && areas::anywhere(&camp, &JobKey::Rescue { patient: sleeper.0 }));
}

#[test]
fn a_crowd_sent_to_the_safe_area_spreads_over_its_cells() {
    let mut m = Mock::default();
    let mut camp = camp_with(6, &mut m);
    for c in &camp.colonists {
        m.pos.insert(c.id, [0.5, 64.0, 0.5]);
    }
    let safe = painted(&mut camp, "Safe Inside", YARD);
    camp.area_safe(Some(safe)).unwrap();
    camp.area_panic(true).unwrap();
    camp.tick(&mut m);
    let spots: std::collections::BTreeSet<Pos> = camp.colonists.iter().filter_map(|c| c.task.as_ref()?.stages.front().map(|s| s.at)).collect();
    assert_eq!(spots.len(), 6, "{spots:?}");
    assert!(run(&mut camp, &mut m, 600, |c, m| (0..6).all(|i| inside(m, c, i, YARD))));
}

#[test]
fn the_drafted_travellers_and_the_downed_are_free_of_their_area() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let yard = painted(&mut camp, "Yard", YARD);
    let id = camp.colonists[0].id;
    camp.area_assign(id, Some(yard)).unwrap();
    let bound = |camp: &Camp| areas::of(camp, &camp.colonists[0]).is_some();
    assert!(bound(&camp));
    camp.colonists[0].drafted = true;
    assert!(!bound(&camp) && !crate::core::infest::forbids(&camp, &camp.colonists[0], CENTER));
    camp.colonists[0].drafted = false;
    camp.colonists[0].on_caravan = Some(1);
    assert!(!bound(&camp));
    camp.colonists[0].on_caravan = None;
    camp.rt.downed.push(id);
    assert!(!bound(&camp));
    camp.rt.downed.clear();
    assert!(bound(&camp) && crate::core::infest::forbids(&camp, &camp.colonists[0], CENTER));
}

#[test]
fn only_the_starving_leave_their_area_for_food() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 5);
    let yard = painted(&mut camp, "Yard", YARD);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [-15.0, 64.0, -15.0]);
    camp.area_assign(id, Some(yard)).unwrap();
    camp.colonists[0].hunger = camp::STARVING + 5.0;
    assert!(camp.food_source(0, &m, 0).is_none(), "hungry only: it stays");
    camp.colonists[0].hunger = camp::STARVING - 5.0;
    assert!(camp.food_source(0, &m, 0).is_some());
    assert!(run(&mut camp, &mut m, 1500, |_, m| m.eaten > 0), "{}", camp.colonists[0].status);
    assert!(run(&mut camp, &mut m, 1500, |c, m| inside(m, c, 0, YARD)), "and goes back in: {}", camp.colonists[0].status);
}

#[test]
fn an_area_nobody_can_stand_in_starves_nobody() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    add(m.containers.get_mut(&STOCK).unwrap(), "minecraft:bread", 5);
    let sky = painted(&mut camp, "Sky", ([-20, 100, -20], [-10, 105, -10]));
    camp.area_safe(Some(sky)).unwrap();
    camp.area_panic(true).unwrap();
    camp.colonists[0].hunger = camp::STARVING + 0.1;
    assert!(run(&mut camp, &mut m, 6000, |_, m| m.eaten > 0), "{}", camp.colonists[0].status);
}

#[test]
fn an_area_in_use_is_never_left_empty_and_the_safe_area_has_blocks() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let yard = painted(&mut camp, "Yard", YARD);
    let field = painted(&mut camp, "Field", ([4, 60, 4], [12, 70, 12]));
    let blank = camp.area_add(None).unwrap();
    let who = camp.colonists[0].id;
    camp.area_assign(who, Some(yard)).unwrap();
    camp.area_safe(Some(field)).unwrap();
    camp.area_panic(true).unwrap();
    for (id, (a, b)) in [(yard, YARD), (field, ([4, 60, 4], [12, 70, 12]))] {
        assert_eq!(camp.area_paint(Target::Area(id), a, b, true).unwrap_err().key, "error.foundry_settlements.area_in_use");
        assert!(!camp.areas.get(id).unwrap().cells.0.is_empty());
    }
    assert_eq!(camp.area_safe(Some(blank)).unwrap_err().key, "error.foundry_settlements.area_empty");
    assert!(camp.areas.panic && camp.areas.safe == Some(field), "the panic goes on");
    camp.area_invert(blank).unwrap();
    camp.herd.push(crate::core::animals::HerdAnimal { uuid: 9, area: Some(blank), ..Default::default() });
    assert!(camp.area_invert(blank).is_err(), "an animal keeps to it");
    camp.herd.clear();
    camp.area_invert(blank).unwrap();
    assert!(camp.areas.get(blank).unwrap().cells.0.is_empty(), "one nobody uses may be emptied");
    // A save whose safe area holds nothing: everyone keeps to their own.
    camp.areas.safe = Some(blank);
    assert_eq!(areas::of(&camp, &camp.colonists[0]).unwrap().id, yard);
}

#[test]
fn painting_what_is_painted_changes_nothing() {
    let cells = Cells::default().with(Cuboid(0, 0, 0, 3, 3, 3)).with(Cuboid(4, 0, 0, 7, 3, 1));
    assert_eq!(cells.with(Cuboid(1, 1, 0, 6, 2, 1)), cells, "covered by two boxes");
    assert_ne!(cells.with(Cuboid(1, 1, 0, 6, 2, 2)), cells);
}

#[test]
fn the_home_area_is_worked_out_only_when_something_changed() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let same = |camp: &Camp, old: &std::sync::Arc<areas::HomeArea>| std::sync::Arc::ptr_eq(&camp.home_area(), old);
    let first = camp.home_area();
    assert!(same(&camp, &first));
    let order = camp.add_order(Blueprint::named("workshop").unwrap(), [40, 64, 0], 0, None).unwrap();
    assert!(!same(&camp, &first));
    let built = camp.home_area();
    camp.finish_order(order, 0);
    assert!(camp.home_area().contains([40, 64, 0]));
    let zone = camp.add_zone(ZoneKind::Farm, [40, 64, 40], [44, 64, 44]).unwrap();
    assert!(!same(&camp, &built) && camp.home_area().contains([40, 64, 40]));
    camp.zones.retain(|z| z.id != zone);
    assert!(!camp.home_area().contains([40, 64, 40]));
    let before = camp.home_area();
    camp.area_paint(Target::Home, CENTER, CENTER, true).unwrap();
    assert!(!same(&camp, &before) && !camp.home_area().contains(CENTER));
    camp.orders.clear();
    assert!(!camp.home_area().contains([40, 64, 0]));
}

#[test]
fn the_wounded_tend_themselves_outside_their_area() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp.colonists[0].set_skill(Work::Doctor, 8);
    let arm = camp.colonists[0].body.find(Limb::Arm, Side::Left).unwrap();
    camp.colonists[0].body.hurt(arm, 3.0, Hurt::Cut);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    add(m.cargo.entry(id).or_default(), HERBAL_MEDICINE, 2);
    let yard = painted(&mut camp, "Yard", YARD);
    camp.area_assign(id, Some(yard)).unwrap();
    assert!(run(&mut camp, &mut m, 100, |c, _| c.tends_self(0)), "{}", camp.colonists[0].status);
    let mut left = 0;
    while !camp.colonists[0].body.needing_tend().is_empty() {
        assert!(!inside(&m, &camp, 0, YARD) && left < 1000, "{}", camp.colonists[0].status);
        camp.tick(&mut m);
        m.advance();
        left += 1;
    }
    assert!(run(&mut camp, &mut m, 600, |c, m| inside(m, c, 0, YARD)), "then it goes back in");
}

#[test]
fn a_patient_stays_in_bed_and_a_borrowed_bed_is_not_claimed() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let hospital = [3, 64, 3];
    for p in [[3, 64, 2], hospital] {
        block(&mut m, p, crate::core::beds::HOSPITAL_BED);
        m.props.insert((p, "part".into()), if p == hospital { "head" } else { "foot" }.into());
        m.props.insert((p, "facing".into()), "south".into());
    }
    let (own, inner) = ([6, 64, 3], [-15, 64, -15]);
    ordinary_bed(&mut m, own);
    ordinary_bed(&mut m, inner);
    camp.scan(&m);
    camp.settle_in_bed(0, hospital, 0);
    camp.colonists[0].sick = true;
    camp.colonists[1].bed = Some(own);
    let yard = painted(&mut camp, "Yard", YARD);
    camp.area_safe(Some(yard)).unwrap();
    camp.area_panic(true).unwrap();
    crate::core::infest::tick(&mut camp, &mut m, 0);
    assert!(camp.colonists[0].asleep && camp.colonists[0].task.is_some(), "the patient is left in bed");
    assert!(matches!(camp.plan_sickbed(0, 0).unwrap().stages[0].action, Action::Sleep { bed } if bed == hospital));
    for panic in [true, false] {
        camp.areas.panic = panic;
        camp.colonists[1].area = (!panic).then_some(yard);
        assert!(matches!(camp.plan_sleep(1, 0).unwrap().stages[0].action, Action::Sleep { bed } if bed == inner), "panic {panic}");
        assert_eq!(camp.colonists[1].bed, Some(own), "its own bed stays its own");
    }
    camp.colonists[1].area = None;
    assert!(matches!(camp.plan_sleep(1, 0).unwrap().stages[0].action, Action::Sleep { bed } if bed == own));
}

#[test]
fn play_is_looked_for_only_inside_the_area() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.beds = vec![[5, 64, 5], [-5, 64, 5], IN_YARD, [5, 64, -5]];
    let id = camp.colonists[0].id;
    m.pos.insert(id, [-15.0, 64.0, -15.0]);
    let yard = painted(&mut camp, "Yard", YARD);
    camp.area_assign(id, Some(yard)).unwrap();
    for time in 0..50 {
        m.time = time;
        let options = camp.play_options(0, &m);
        assert!(options.iter().any(|o| o.activity == Activity::Walk), "a walk is left");
        assert!(options.iter().flat_map(|o| std::iter::once(&o.spot).chain(&o.more)).all(|p| Cuboid::new(YARD.0, YARD.1).contains(*p)));
    }
}

#[test]
fn a_blaze_across_the_edge_of_the_home_area_is_an_inferno_and_only_home_is_fought_for() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    camp.rt.blaze.settings.spread = false;
    // Home ends at x -8 here.
    for x in -11..=-8 {
        for z in -2..=1 {
            m.blocks.insert([x, 64, z], BlockView::Block { id: "minecraft:bookshelf".into(), mature: false });
            assert!(camp.ignite_at(&mut m, [x, 64, z], 1.0, Cause::Debug));
        }
    }
    camp.fire_targets(&m);
    assert_eq!(camp.rt.fight.inferno.len(), 16);
    let at: Vec<Pos> = camp.rt.fight.targets.iter().map(|t| t.at).collect();
    assert!(at.contains(&[-8, 64, -2]) && at.contains(&[-8, 64, 1]) && at.iter().all(|p| p[0] == -8), "{at:?}");
    // Wholly outside, it is nobody's inferno.
    camp.area_paint(Target::Home, [-8, 64, -2], [-8, 64, 1], true).unwrap();
    camp.fire_targets(&m);
    assert!(camp.rt.fight.inferno.is_empty() && camp.rt.fight.targets.is_empty());
}

#[test]
fn areas_survive_a_save_and_an_old_save_is_unrestricted_with_a_home() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let old = serde_json::to_value(&camp).unwrap();
    assert!(old.get("areas").is_none() && old["colonists"][0].get("area").is_none(), "nothing is written while unused");
    let back: Camp = serde_json::from_value(old).unwrap();
    assert!(back.areas.is_default() && back.areas.home.auto && back.colonists.iter().all(|c| c.area.is_none()));
    assert!(back.home_area().contains(CENTER) && back.home_area().contains([11, 64, 11]) && !back.home_area().contains([40, 64, 40]));
    let row: crate::core::animals::HerdAnimal = serde_json::from_str(r#"{"uuid":1,"kind":"minecraft:cow"}"#).unwrap();
    assert!(row.area.is_none());

    let yard = painted(&mut camp, "Yard", YARD);
    camp.area_assign(camp.colonists[1].id, Some(yard)).unwrap();
    camp.herd.push(crate::core::animals::HerdAnimal { uuid: 9, area: Some(yard), ..Default::default() });
    camp.area_safe(Some(yard)).unwrap();
    camp.area_panic(true).unwrap();
    camp.area_paint(Target::Home, CENTER, CENTER, true).unwrap();
    camp.home_auto(false).unwrap();
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.areas, camp.areas);
    assert_eq!((back.colonists[1].area, back.herd[0].area), (Some(yard), Some(yard)));
}

#[test]
fn the_home_area_grows_with_buildings_and_crops_and_an_erased_cell_stays_out() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let house = [40, 64, 0];
    assert!(!camp.home_area().contains(house));
    let order = camp.add_order(Blueprint::named("workshop").unwrap(), house, 0, None).unwrap();
    assert!(camp.home_area().contains(house), "a building site is home");
    camp.finish_order(order, 0);
    let (min, max) = camp.orders[0].bounds();
    assert!(camp.home_area().contains([max[0] + 4, max[1], max[2]]) && !camp.home_area().contains([max[0] + 5, max[1], max[2]]));
    camp.add_zone(ZoneKind::Farm, [40, 64, 40], [44, 64, 44]).unwrap();
    assert!(camp.home_area().contains([48, 64, 40]) && !camp.home_area().contains([49, 64, 40]));
    camp.area_paint(Target::Home, min, min, true).unwrap();
    assert!(!camp.home_area().contains(min) && camp.home_area().contains(max));
    camp.home_auto(false).unwrap();
    assert!(!camp.home_area().contains(min) && camp.home_area().contains(max), "what it covered stays");
    camp.add_zone(ZoneKind::Farm, [-44, 64, 40], [-40, 64, 44]).unwrap();
    assert!(!camp.home_area().contains([-42, 64, 42]), "and it no longer grows");
    camp.area_paint(Target::Home, min, min, false).unwrap();
    assert!(camp.home_area().contains(min));
}

#[test]
fn cleaning_repair_and_firefighting_keep_to_the_home_area() {
    let mut m = Mock::default();
    m.raid.on = true;
    let mut camp = camp_with(1, &mut m);
    camp.rt.damage.settings.delay = 0;
    camp.rt.blaze.settings.spread = false;
    let at = [40, 64, 0];
    let part = blueprint::Part { at: [0, 0, 0], block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into(), facing: None, props: Default::default() };
    let hut = Blueprint { name: "residence_1".into(), parts: vec![part], style: None, graves: Vec::new(), volume: None };
    let order = camp.add_order(hut, at, 0, None).unwrap();
    m.blocks.insert(at, BlockView::Block { id: "minecraft:oak_planks".into(), mature: false });
    camp.finish_order(order, 0);
    let (spot, fire) = ([42, 64, 0], [42, 64, 2]);
    dirt(&mut camp, &mut m, spot);
    m.blocks.insert(fire, BlockView::Block { id: "minecraft:bookshelf".into(), mature: false });
    assert!(camp.ignite_at(&mut m, fire, 0.5, Cause::Debug));
    let scan = |camp: &mut Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_chores(m, &mut board);
        camp.fire_targets(m);
        (board.iter().any(|j| j.at == spot), camp.rt.fight.targets.iter().any(|t| matches!(t.what, BeatTarget::Fire(p) if p == fire)))
    };
    assert_eq!(scan(&mut camp, &m), (true, true));
    camp.area_paint(Target::Home, [30, 60, -10], [50, 70, 10], true).unwrap();
    assert_eq!(scan(&mut camp, &m), (false, false), "erased: nobody cleans or fights there");
    camp.fires.fires.clear();
    assert!(camp.damage(&mut m, at, Damage::Other));
    m.blocks.insert(at, BlockView::Air);
    for _ in 0..200 {
        camp.tick(&mut m);
        m.advance();
    }
    assert!(!camp.orders.iter().any(|o| o.ghosts), "no repair of its own accord");
    camp.area_paint(Target::Home, [30, 60, -10], [50, 70, 10], false).unwrap();
    assert!(run(&mut camp, &mut m, 400, |c, _| c.orders.iter().any(|o| o.ghosts)), "home again: it is repaired");
}

#[test]
fn the_windows_show_areas_and_changes_need_the_right() {
    let mut camp = Camp::new(7, "Test", CENTER);
    let who = camp.recruit(100, "Ada", 0).unwrap();
    let yard = painted(&mut camp, "Yard", YARD);
    camp.permissions.set_rank(5, Rank::Officer);
    camp.permissions.set_rank(6, Rank::Member);
    camp.permissions.set_rank(8, Rank::Friend);
    let press = Click::Area(AreaClick::Colonist { id: who });
    let need = crate::core::screens::click_needs(&press).unwrap();
    assert_eq!(need, Right::ManageAreas);
    assert!(camp.can(7, need) && camp.can(5, need) && !camp.can(6, need) && !camp.can(8, need) && !camp.can(9, need));
    for screen in [Screen::Areas, Screen::Area(yard)] {
        assert!(crate::core::ui::build::view(&camp, screen, 7, &Default::default(), 0).is_some(), "{screen:?}");
    }
    assert!(crate::core::ui::build::view(&camp, Screen::Area(9999), 7, &Default::default(), 0).is_none());
    assert_eq!(camp.click_area(&AreaClick::Colonist { id: who }, false), Ok(None));
    assert_eq!(camp.colonists[0].area, Some(yard));
    camp.click_area(&AreaClick::Colonist { id: who }, true).unwrap();
    assert_eq!(camp.colonists[0].area, None);
    assert!(camp.click_area(&AreaClick::Panic, false).is_err(), "no safe area yet");
    camp.click_area(&AreaClick::Safe { id: yard }, false).unwrap();
    camp.click_area(&AreaClick::Panic, false).unwrap();
    assert!(camp.areas.panic, "one press");
    let Ok(Some(Screen::Area(added))) = camp.click_area(&AreaClick::Add, false) else { panic!("a new area opens") };
    assert_eq!(camp.click_area(&AreaClick::Delete { id: added }, false), Ok(Some(Screen::Areas)));
    for (screen, wanted) in [(Screen::Orders, Click::Open(Screen::Areas)), (Screen::Areas, press), (Screen::Areas, Click::Area(AreaClick::Panic))] {
        let (_, targets) = build::view(&camp, screen, 7, &Default::default(), 0).unwrap();
        assert!(targets.clicks().any(|c| *c == wanted), "{screen:?}: {wanted:?}");
    }
}
