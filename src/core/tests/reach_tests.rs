//! #670 and #674: fights only against monsters a colonist can reach, lost chases end, and jobs and stores are taken only when a stand spot can be walked to.

use super::*;
use crate::core::pathing::{Cell, Probe, Traversal};
use crate::core::reach::{self, Verdict};

const START: Vec3 = [0.5, 64.0, 0.5];
const CHEST: Pos = [10, 64, 0];
const WALL: i32 = 6;

fn stone(m: &mut Mock, p: Pos) {
    m.blocks.insert(p, BlockView::Block { id: "minecraft:stone".into(), mature: false });
}

fn world() -> Mock {
    let mut m = Mock::default();
    m.walk_grid = true;
    m
}

/// A closed ring of wall four blocks high around `at`, `WALL` blocks out.
fn walled(m: &mut Mock, at: Pos) {
    for x in -WALL..=WALL {
        for z in -WALL..=WALL {
            if x.abs() == WALL || z.abs() == WALL {
                for y in 64..68 {
                    stone(m, [at[0] + x, y, at[2] + z]);
                }
            }
        }
    }
}

fn verdict_of(m: &Mock, target: Pos) -> Verdict {
    let read = reach::reader(m);
    let mut probe = Probe::new(&read);
    reach::verdict(&mut probe, START, target, reach::WORK, Traversal::default())
}

#[test]
fn road_cable_two_under_the_surface_is_worked_from_above() {
    let mut m = world();
    let mut camp = camp_with(1, &mut m);
    let buried = [3, 62, 0];
    camp.rt.road.route = vec![buried];
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    let cable = |pos: Pos| crate::core::jobs::Job {
        key: JobKey::Cable { pos }, at: pos, urgent: false,
        detail: crate::core::jobs::Detail::Cable { item: "ae2:cable".into(), block: "ae2:cable".into(), yaw: None, props: Vec::new(), tool: None },
    };
    assert!(camp.reach_job(0, &m, 2, &mut probe, &cable(buried)));
    assert!(!camp.reach_job(0, &m, 2, &mut probe, &cable([5, 62, 0])), "only cable on the route is worked through the floor");
}

#[test]
fn a_prepaid_pickup_cannot_be_spent_again_by_ordinary_probes() {
    use crate::core::jobs::{Detail, Job};
    let mut m = world();
    let mut camp = camp_with(2, &mut m);
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    let cost = 2 * pathing::MAX_VISITED;
    let job = |handle| Job {
        key: JobKey::Collect { handle }, at: [2,64,0], urgent: false,
        detail: Detail::Collect { item: "minecraft:dirt".into() },
    };
    for handle in 1..=7 {
        m.loose.push(Loose { handle, item: "minecraft:dirt".into(), count: 1, pos: [2.5,64.,0.5] });
    }
    camp.rt.reach.begin(1);
    for handle in 1..=6 { camp.stage_job(0, &job(handle), &m, 1).unwrap(); }
    assert_eq!(camp.rt.reach.charged(), reach::BUDGET);
    assert!(matches!(camp.stage_job(1, &job(7), &m, 1), Err(Reason::NoPath)));
    assert!(camp.rt.reach.route_waits(camp.colonists[1].id));
    camp.rt.reach.begin(2);
    assert_eq!(camp.rt.reach.charged(), cost);
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    let mut expected = cost;
    let mut skipped = 0;
    for x in 1..=8 {
        let before = probe.reads();
        assert!(camp.reach_check(0, &m, 2, &mut probe, [x,64,1]));
        if expected + cost + 5 < reach::BUDGET {
            expected += cost + 5 + probe.reads() - before;
        } else {
            skipped += 1;
            assert_eq!(probe.reads(), before);
        }
        assert_eq!(camp.rt.reach.charged(), expected);
        assert!(expected <= reach::BUDGET);
    }
    assert!(skipped > 0 && expected > reach::BUDGET - cost);
    // The prepaid probe still runs even though another fresh one cannot.
    camp.stage_job(1, &job(7), &m, 2).unwrap();
    assert_eq!(camp.rt.reach.charged(), expected);
    camp.stage_job(1, &job(7), &m, 2).unwrap();
    assert_eq!(camp.rt.reach.charged(), expected);
    assert!(matches!(camp.stage_job(0, &job(1), &m, 2), Err(Reason::NoPath)));
    assert_eq!(camp.rt.reach.charged(), expected);
    camp.rt.reach.begin(3);
    camp.stage_job(0, &job(1), &m, 3).unwrap();
    assert_eq!(camp.rt.reach.charged(), cost);
    println!("prepaid={cost}, combined={expected}, limit={}, ordinary skipped={skipped}", reach::BUDGET);
}

#[test]
fn ordinary_reach_scans_stop_at_the_remaining_cell_allowance_without_caching_unknowns() {
    let m = world();
    let calls = std::cell::Cell::new(0);
    let read = |p| {
        calls.set(calls.get() + 1);
        m.walk_cell(p).unwrap()
    };
    let mut probe = Probe::new(&read);
    let check = |p: &mut Probe| reach::verdict(p, START, [1,64,0], reach::WORK, Traversal::default());
    assert_eq!(probe.with_read_budget(3, check), None);
    assert_eq!((calls.get(), probe.reads()), (3,3));
    assert_eq!(probe.with_read_budget(0, check), None);
    assert_eq!((calls.get(), probe.reads()), (3,3));
    assert_eq!(check(&mut probe), Verdict::Reachable);
    assert_eq!(calls.get(), probe.reads());
}

#[test]
fn open_ground_is_reachable() {
    assert_eq!(verdict_of(&world(), CHEST), Verdict::Reachable);
}

#[test]
fn a_chest_behind_a_wall_is_unreachable() {
    let mut m = world();
    walled(&mut m, CHEST);
    assert_eq!(verdict_of(&m, CHEST), Verdict::Unreachable("walled off"));
}

#[test]
fn a_target_becomes_reachable_after_a_block_is_removed() {
    let mut m = world();
    walled(&mut m, CHEST);
    assert!(matches!(verdict_of(&m, CHEST), Verdict::Unreachable(_)));
    for y in 64..68 {
        m.blocks.remove(&[CHEST[0] - WALL, y, CHEST[2]]);
    }
    assert_eq!(verdict_of(&m, CHEST), Verdict::Reachable);
}

#[test]
fn a_site_on_a_cliff_needs_a_way_up() {
    let mut m = world();
    for x in 20..=30 {
        for z in -8..=8 {
            for y in 64..76 {
                stone(&mut m, [x, y, z]);
            }
        }
    }
    let site = [25, 75, 0];
    assert_eq!(verdict_of(&m, site), Verdict::Unreachable("walled off"));
    // Steps rise one block each, from the ground up to the top of the cliff.
    for k in 1..=11 {
        for y in 64..64 + k {
            stone(&mut m, [8 + k, y, 1]);
        }
    }
    assert_eq!(verdict_of(&m, site), Verdict::Reachable);
}

#[test]
fn a_target_with_nothing_to_stand_on_in_reach_is_unreachable() {
    let m = world();
    assert!(matches!(verdict_of(&m, [10, 90, 0]), Verdict::Unreachable("nothing to stand on within reach")));
}

fn two_chests() -> (Camp, Mock, Pos, Pos) {
    let mut m = world();
    let mut camp = camp_with(1, &mut m);
    m.pos.insert(camp.colonists[0].id, START);
    let (shut, open) = (CHEST, [0, 64, 10]);
    walled(&mut m, shut);
    camp.rt.stockpiles = vec![shut, open];
    (camp, m, shut, open)
}

#[test]
fn the_second_chest_is_used_when_the_nearest_cannot_be_reached() {
    let (mut camp, m, shut, open) = two_chests();
    let id = camp.colonists[0].id;
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    camp.rt.acting = Some(id);
    camp.prime_stores(0, &m, m.time, &mut probe);
    assert!(!camp.reachable(shut));
    assert!(camp.reachable(open));
}

#[test]
fn an_unreachable_target_is_told_once_and_forgotten_when_blocks_nearby_change() {
    let (mut camp, m, shut, _) = two_chests();
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    let id = camp.colonists[0].id;
    for now in [m.time, m.time + 1, m.time + 2] {
        assert!(!camp.reach_check(0, &m, now, &mut probe, shut));
    }
    assert_eq!(camp.rt.fails.iter().filter(|f| f.contains("nobody can reach")).count(), 1);
    assert!(camp.rt.reach.blocks(id, shut));
    camp.rt.reach.touch([shut[0] - WALL, 65, shut[2]]);
    assert!(!camp.rt.reach.blocks(id, shut));
    camp.rt.reach.touch([shut[0] + 200, 65, shut[2]]);
}

#[test]
fn a_world_without_cells_checks_nothing() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    assert!(camp.reach_check(0, &m, 5, &mut probe, [3, 64, 3]));
    let _ = Cell::AIR;
}

/// `height` air cells stacked from `at`: a closed cave in solid ground.
fn cave(m: &mut Mock, at: Pos, height: i32) {
    for dy in 0..height {
        m.blocks.insert([at[0], at[1] + dy, at[2]], BlockView::Air);
    }
}

/// A trench going down one block per block along x from `top`.
fn stair(m: &mut Mock, top: Pos, steps: i32) {
    for k in 1..=steps {
        cave(m, [top[0] + k, top[1] - k, top[2]], 3);
    }
}

fn guard_camp(m: &mut Mock) -> Camp {
    let mut camp = camp_with(2, m);
    camp.colonists[0].priorities.set(Work::Guard, 1);
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:iron_sword".into());
    camp
}

fn fighting_any(camp: &Camp) -> bool {
    camp.colonists.iter().any(|c| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Defend { .. }))))
}

fn fleeing_any(camp: &Camp) -> bool {
    camp.colonists.iter().any(|c| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Flee)))
}

#[test]
fn a_skeleton_in_a_closed_cave_below_is_ignored() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.walk_grid = true;
    cave(&mut m, [1, 59, 3], 2);
    m.creatures.push(creature(9, "minecraft:skeleton", [1.5, 59.0, 3.5], true));
    let acted = run(&mut camp, &mut m, 400, |c, _| fighting_any(c) || fleeing_any(c));
    assert!(!acted, "nobody fights or flees: {:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert!(camp.rt.reach.harmless.contains(&9));
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Defend { .. })), "no fight on the board");
}

#[test]
fn the_same_cave_with_a_stair_is_fought() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.walk_grid = true;
    cave(&mut m, [1, 59, 3], 2);
    stair(&mut m, [-4, 64, 3], 5);
    m.creatures.push(creature(9, "minecraft:skeleton", [1.5, 59.0, 3.5], true));
    let fought = run(&mut camp, &mut m, 400, |c, _| fighting_any(c));
    assert!(fought, "a way down means a fight");
    assert!(camp.rt.board.is_empty() || !camp.rt.reach.blocked.contains(&9));
}

#[test]
fn a_shooter_that_cannot_be_reached_still_sends_melee_colonists_to_cover() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    camp.colonists[1].priorities.set(Work::Guard, 1);
    m.walk_grid = true;
    cave(&mut m, [2, 60, 3], 2);
    m.creatures.push(creature(9, "minecraft:skeleton", [2.5, 60.0, 3.5], true));
    let victim = camp.colonists[1].id;
    camp.tick(&mut m);
    assert!(!fleeing_any(&camp), "harmless while it hurts nobody");
    camp.attacked(victim, "minecraft:skeleton", None, 2.0, m.time);
    let covered = run(&mut camp, &mut m, 60, |c, _| fleeing_any(c));
    assert!(covered, "{:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert!(!fighting_any(&camp), "no one walks at what it cannot reach");
}

#[test]
fn a_chase_that_loses_its_way_is_given_up() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    let guard = camp.colonists[0].id;
    m.creatures.push(creature(9, "minecraft:zombie", [3.5, 64.0, 3.5], true));
    camp.tick(&mut m);
    assert!(fighting_any(&camp), "the guard sets out");
    m.frozen.extend(camp.colonists.iter().map(|c| c.id));
    let gave_up = run(&mut camp, &mut m, 200, |c, _| !fighting_any(c));
    assert!(gave_up, "the chase ends after a few seconds");
    assert!(camp.chase_ignored(guard, 9), "t={} status={} alive={} threats={:?} fails={:?}", m.time, camp.colonists[0].status.to_english(), m.creatures.len(), camp.rt.threats.iter().map(|t| (t.handle, t.pos)).collect::<Vec<_>>(), camp.rt.fails);
    let again = run(&mut camp, &mut m, 200, |c, _| fighting_any(c));
    assert!(!again, "it stays ignored while it stays put");
}

#[test]
fn the_nearest_colonists_lost_chase_does_not_stop_another_from_fighting() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    camp.colonists[1].priorities.set(Work::Guard, 1);
    let (near, far) = (camp.colonists[1].id, camp.colonists[0].id);
    m.pos.insert(far, [0.5, 64.0, 0.5]);
    m.pos.insert(near, [7.5, 64.0, 0.5]);
    m.creatures.push(creature(9, "scorpions:scorpion", [8.5, 64.0, 0.5], true));
    let now = m.time;
    camp.rt.reach.begin(now);
    camp.watch(&m);
    camp.give_up_chase(1, &mut m, 9, [8.5, 64.0, 0.5], now);
    camp.refresh_reach(&m);
    assert!(camp.chase_ignored(near, 9) && !camp.chase_ignored(far, 9));
    assert!(!camp.rt.reach.blocked.contains(&9), "the guard 8 blocks away can still go");
    assert!(run(&mut camp, &mut m, 100, |c, _| fighting_any(c)), "a fight job is taken");
    let now = m.time;
    camp.give_up_chase(0, &mut m, 9, [8.5, 64.0, 0.5], now);
    camp.refresh_reach(&m);
    assert!(camp.rt.reach.blocked.contains(&9), "with every fighter out of it there is no fight job");
}

/// A 5x5 island of ground in a two-wide ring of deep water (no floor within reach of the surface), `at` its middle.
fn island(m: &mut Mock, at: Pos) {
    for dx in -4..=4i32 {
        for dz in -4..=4i32 {
            if dx.abs().max(dz.abs()) >= 3 {
                for dy in 1..=4 {
                    m.blocks.insert([at[0] + dx, at[1] - dy, at[2] + dz], BlockView::Block { id: "minecraft:water".into(), mature: false });
                }
            }
        }
    }
}

fn engaged_across_water(swim: bool) -> (bool, bool) {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.walk_grid = true;
    island(&mut m, [8, 64, 0]);
    for c in &camp.colonists {
        m.pinned_traversal.insert(c.id, Traversal { swim, climb: false });
    }
    m.creatures.push(creature(9, "minecraft:zombie", [8.5, 64.0, 0.5], true));
    let fought = run(&mut camp, &mut m, 200, |c, _| fighting_any(c));
    (fought, camp.rt.reach.harmless.contains(&9))
}

#[test]
fn a_non_swimmer_does_not_engage_a_monster_across_water_but_a_swimmer_does() {
    assert_eq!(engaged_across_water(false), (false, true));
    assert_eq!(engaged_across_water(true), (true, false));
}

/// A one-part-per-entry order at [8, 64, 8] for one builder who carries what it needs, on open ground.
fn site_order(parts: &[(Pos, &str)]) -> (Camp, Mock, u32) {
    let mut m = world();
    let mut camp = camp_with(1, &mut m);
    camp.colonists[0].priorities.set(Work::Build, 1);
    m.cargo.insert(camp.colonists[0].id, parts.iter().map(|(_, id)| ((*id).to_owned(), 1)).collect());
    let parts = parts.iter().map(|&(at, id)| blueprint::Part { at, block: id.into(), item: id.into(), facing: None, props: Vec::new() }).collect();
    let bp = Blueprint { name: "shed".into(), parts, style: None, graves: Vec::new(), volume: None };
    let order = camp.add_order(bp, [8, 64, 8], 0, None).unwrap();
    (camp, m, order)
}

fn placed_parts(camp: &Camp, order: u32) -> Vec<u32> {
    camp.rt.board.iter().filter_map(|j| match j.key { JobKey::Place { order: id, part } if id == order => Some(part), _ => None }).collect()
}

/// A slab five above the builder's feet (a dug site) is within building reach, though not within a block's.
#[test]
fn a_part_five_above_the_feet_is_built_from_the_ground() {
    let (mut camp, m, order) = site_order(&[([0, 5, 0], "minecraft:cobblestone")]);
    camp.plan(&m);
    assert_eq!(placed_parts(&camp, order), [0]);
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    let job = camp.choose_reachable(0, &m, m.time, &mut probe).expect("the part is taken");
    assert_eq!(job.at, [8, 69, 8]);
}

#[test]
fn a_block_no_builder_can_reach_does_not_hold_back_the_later_stages() {
    let (mut camp, m, order) = site_order(&[([0, 30, 0], "minecraft:cobblestone"), ([2, 0, 0], "minecraft:torch")]);
    camp.plan(&m);
    assert_eq!(placed_parts(&camp, order), [0]);
    let read = reach::reader(&m);
    let mut probe = Probe::new(&read);
    assert!(!camp.reach_check(0, &m, m.time, &mut probe, [8, 94, 8]));
    camp.plan(&m);
    assert_eq!(placed_parts(&camp, order), [1]);
}

/// #668: three monsters sealed in one cave under four colonists, more checks than one tick pays for.
#[test]
fn several_sealed_monsters_below_are_never_walked_at() {
    let mut m = world();
    let mut camp = camp_with(4, &mut m);
    camp.rt.rules.task_queue = true;
    camp.colonists[0].priorities.set(Work::Guard, 1);
    for id in camp.colonists.iter().map(|c| c.id) {
        m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:iron_sword".into());
    }
    for x in 2..=10 {
        for z in 2..=10 {
            cave(&mut m, [x, 59, z], 2);
        }
    }
    for (handle, at) in [(9, [3.5, 59.0, 3.5]), (10, [6.5, 59.0, 8.5]), (11, [9.5, 59.0, 4.5])] {
        m.creatures.push(creature(handle, "minecraft:zombie", at, true));
    }
    let fought = run(&mut camp, &mut m, 600, |c, _| fighting_any(c));
    assert!(!fought, "nobody walks at what is sealed in: t={}", m.time);
    assert!([9, 10, 11].iter().all(|h| camp.rt.reach.harmless.contains(h)), "{:?}", camp.rt.reach.harmless);
    // One that can be walked to is still fought, the budget spent on the others or not.
    m.creatures.push(creature(12, "minecraft:zombie", [14.5, 64.0, 14.5], true));
    assert!(run(&mut camp, &mut m, 60, |c, _| fighting_any(c)), "the one above ground");
    m.creatures.retain(|c| c.handle != 12);
    assert!(run(&mut camp, &mut m, 200, |c, _| !fighting_any(c)));
    // And one let out is found again.
    stair(&mut m, [-4, 64, 6], 5);
    for x in 1..=2 {
        cave(&mut m, [x, 59, 6], 2);
    }
    assert!(run(&mut camp, &mut m, 400, |c, _| fighting_any(c)), "a way down means a fight");
}

#[test]
fn a_given_up_monster_that_wanders_off_is_left_alone_until_it_comes_near() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.creatures.push(creature(9, "minecraft:zombie", [3.5, 64.0, 3.5], true));
    camp.tick(&mut m);
    assert!(fighting_any(&camp), "the guard sets out");
    m.frozen.extend(camp.colonists.iter().map(|c| c.id));
    assert!(run(&mut camp, &mut m, 200, |c, _| !fighting_any(c)), "the chase ends");
    m.creatures[0].pos = [12.5, 64.0, 3.5];
    assert!(!run(&mut camp, &mut m, 200, |c, _| fighting_any(c)), "moving about does not start the chase again");
    let guard = m.pos.get(&camp.colonists[0].id).copied().unwrap_or([0.5, 64.0, 0.5]);
    m.creatures[0].pos = [guard[0] + 2.0, guard[1], guard[2]];
    assert!(run(&mut camp, &mut m, 60, |c, _| fighting_any(c)), "it defends itself when the monster comes near");
}

/// A colonist sealed in a cell of one block at `at`, a scorpion three blocks away on open ground.
fn sealed_beside_a_scorpion(m: &mut Mock, camp: &Camp, i: usize) {
    let at = [0, 64, 10];
    for dx in -1..=1 {
        for dz in -1..=1 {
            for dy in 0..2 {
                if (dx, dz) != (0, 0) {
                    stone(m, [at[0] + dx, at[1] + dy, at[2] + dz]);
                }
            }
        }
    }
    stone(m, [at[0], at[1] + 2, at[2]]);
    let id = camp.colonists[i].id;
    m.pos.insert(id, [0.5, 64.0, 10.5]);
    m.frozen.push(id);
    m.creatures.push(creature(9, "scorpions:scorpion", [3.5, 64.0, 10.5], true));
}

fn defends(camp: &Camp, i: usize) -> bool {
    matches!(camp.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Defend { .. })))
}

fn armed(n: usize, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    camp.rt.rules.task_queue = true;
    for id in camp.colonists.iter().map(|c| c.id) {
        m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:iron_sword".into());
    }
    camp
}

#[test]
fn a_walled_in_colonist_does_not_hold_the_fight_from_the_guard() {
    let mut m = world();
    let mut camp = armed(2, &mut m);
    camp.colonists[0].priorities.set(Work::Guard, 1);
    m.pos.insert(camp.colonists[0].id, [20.5, 64.0, -12.5]);
    sealed_beside_a_scorpion(&mut m, &camp, 1);
    let held = std::cell::Cell::new(false);
    let guarded = run(&mut camp, &mut m, 200, |c, _| {
        held.set(held.get() || defends(c, 1));
        defends(c, 0)
    });
    let held = held.get();
    assert!(guarded && !held, "guard {guarded}, walled {held}: {:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
}

#[test]
fn a_walled_in_colonist_alone_takes_no_fight_from_the_board() {
    let mut m = world();
    let mut camp = armed(1, &mut m);
    sealed_beside_a_scorpion(&mut m, &camp, 0);
    // The escape rule moves a trapped colonist out after 40 ticks.
    let fought = run(&mut camp, &mut m, 40, |c, _| defends(c, 0));
    assert!(!fought, "t={} {}", m.time, camp.colonists[0].status.to_english());
    assert_eq!(m.pos[&camp.colonists[0].id], [0.5, 64.0, 10.5]);
}

#[test]
fn a_colonist_in_the_open_still_defends_itself() {
    let mut m = world();
    let mut camp = armed(1, &mut m);
    m.creatures.push(creature(9, "scorpions:scorpion", [3.5, 64.0, 0.5], true));
    assert!(run(&mut camp, &mut m, 40, |c, _| defends(c, 0)));
}

#[test]
fn a_walled_in_archer_still_shoots() {
    let mut m = world();
    let mut camp = armed(1, &mut m);
    sealed_beside_a_scorpion(&mut m, &camp, 0);
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:bow".into());
    m.cargo.entry(id).or_default().insert("minecraft:arrow".into(), 8);
    assert!(run(&mut camp, &mut m, 40, |_, m| !m.shots.is_empty()), "{}", camp.colonists[0].status.to_english());
}

#[test]
fn a_given_up_monster_that_hurts_someone_is_fought_again() {
    let mut m = Mock::default();
    let mut camp = guard_camp(&mut m);
    m.creatures.push(creature(9, "minecraft:zombie", [3.5, 64.0, 3.5], true));
    camp.tick(&mut m);
    assert!(fighting_any(&camp), "the guard sets out");
    m.frozen.extend(camp.colonists.iter().map(|c| c.id));
    assert!(run(&mut camp, &mut m, 200, |c, _| !fighting_any(c)), "the chase ends");
    m.creatures[0].pos = [12.5, 64.0, 3.5];
    assert!(!run(&mut camp, &mut m, 40, |c, _| fighting_any(c)));
    let victim = ColonistId(999);
    m.pos.insert(victim, [13.5, 64.0, 3.5]);
    camp.note_hit(victim, "minecraft:zombie", m.time);
    assert!(run(&mut camp, &mut m, 40, |c, _| fighting_any(c)), "{}", camp.colonists[0].status.to_english());
}
