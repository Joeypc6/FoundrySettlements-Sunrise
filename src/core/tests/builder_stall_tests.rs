//! PC runs 106, 107 and 1424: the medievaloak residence order stalled with the builder on "Storing
//! cargo". A replay of that order as the tester sets it up. The causes: a store trip that failed (no
//! path to the chest, or a full chest) was planned again at once and no build job was ever taken; the
//! builder went to store after every single block; and a staging spot without a chest got deliveries.

use super::*;

const RESIDENCE1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json");
const ORIGIN: Pos = [0, 100, 30];
const CHEST_A: Pos = [8, 100, 40];
const CHEST_B: Pos = [8, 100, 42];
/// The tester passes this as the order's staging spot; no chest stands there.
const STAGING: Pos = [-12, 100, 40];
/// The longest "Storing cargo" may last: two walks that give up (one per chest), and the passes between.
const STORING_MOST: u64 = 2 * STUCK_TICKS + 4 * DISPATCH_EVERY;

struct Site {
    camp: Camp,
    m: Mock,
    id: ColonistId,
    order: u32,
}

/// The PC test's flat site (dirt y 98, grass y 99), its camp, stockpile zone, two chests (the bill in the
/// first), one builder and the residence order.
fn site(stockpile: bool) -> Site {
    let bp = Blueprint::from_import("residence_1", "medievaloak", RESIDENCE1).unwrap();
    let mut m = Mock::default();
    m.time = 1_000_000;
    for x in -30..=30 {
        for z in -2..=50 {
            for y in 90..99 {
                m.blocks.insert([x, y, z], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
            }
            m.blocks.insert([x, 99, z], BlockView::Block { id: "minecraft:grass_block".into(), mature: false });
        }
    }
    let mut camp = Camp::new(7, "Ashford", [0, 100, 22]);
    let id = camp.recruit(100, "Ada", 0).unwrap();
    camp.colonists[0].traits.clear();
    camp.colonists[0].priorities.set(Work::Build, 1);
    m.pos.insert(id, [0.5, 100.0, 23.5]);
    if stockpile {
        let mut bill = Counts::new();
        for part in &bp.parts {
            *bill.entry(part.item.clone()).or_default() += 1;
        }
        for chest in [CHEST_A, CHEST_B] {
            m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
        }
        m.containers.insert(CHEST_A, bill);
        m.containers.insert(CHEST_B, Counts::new());
        camp.add_zone(ZoneKind::Stockpile, [7, 100, 39], [9, 100, 43]).unwrap();
    }
    let order = camp.add_order(bp, ORIGIN, 0, Some(STAGING)).unwrap();
    Site { camp, m, id, order }
}

impl Site {
    /// Digs the site out, for tests about what happens after.
    fn dug(mut self) -> Site {
        let o = self.camp.orders.iter().find(|o| o.id == self.order).unwrap().clone();
        for p in self.camp.survey(&o, &self.m).dig {
            self.m.blocks.insert(p, BlockView::Air);
        }
        self
    }

    /// Blueprint parts standing as the blueprint has them.
    fn standing(&self) -> usize {
        let o = self.camp.orders.iter().find(|o| o.id == self.order).unwrap();
        (0..o.blueprint.parts.len()).filter(|&i| self.m.block(o.part_pos(i)).id() == Some(o.blueprint.parts[i].block.as_str())).count()
    }
}

/// What a replay saw.
#[derive(Debug)]
struct Seen {
    /// Blocks placed (parts standing now that did not at the start).
    placed: usize,
    cleared: usize,
    /// The longest unbroken run of ticks on "Storing cargo" (a failed trip's "No Path" or "No Storage
    /// Space" does not end the run: the same trip started again).
    longest_storing: u64,
    /// Store trips started.
    trips: usize,
    /// Blocks placed plus cleared at the end of each 1000 ticks.
    progress: Vec<usize>,
    /// Whether a chest was ever remembered as out of reach.
    out_of_reach: bool,
}

fn replay(s: &mut Site, ticks: u64) -> Seen {
    let start = s.standing();
    let (mut run, mut longest, mut trips, mut storing) = (0u64, 0u64, 0usize, false);
    let mut progress = Vec::new();
    let mut out_of_reach = false;
    for t in 1..=ticks {
        s.camp.tick(&mut s.m);
        out_of_reach |= s.camp.rt.no_path.keys().any(|(c, p)| *c == s.id && (*p == CHEST_A || *p == CHEST_B));
        let c = &s.camp.colonists[0];
        match c.status.to_english().as_str() {
            "Storing cargo" => run += 1,
            "No Path" | "No Storage Space" if run > 0 => run += 1,
            _ => run = 0,
        }
        longest = longest.max(run);
        let deposit = c.task.as_ref().is_some_and(|t| t.kind == TaskKind::Deposit);
        trips += usize::from(deposit && !storing);
        storing = deposit;
        if t % 1000 == 0 {
            progress.push(s.standing().saturating_sub(start) + s.m.broken.len());
        }
        s.m.advance();
    }
    let seen = Seen { placed: s.standing().saturating_sub(start), cleared: s.m.broken.len(), longest_storing: longest, trips, progress, out_of_reach };
    println!("{seen:?}");
    seen
}

/// Every 1000 ticks added work.
fn steady(seen: &Seen) -> bool {
    seen.progress.windows(2).all(|w| w[1] > w[0]) && seen.progress.first().is_some_and(|n| *n > 0)
}

#[test]
fn the_residence_replay_places_past_sixty_blocks_without_a_storing_loop() {
    let mut s = site(true);
    let seen = replay(&mut s, 9000);
    assert!(seen.placed > 60, "{seen:?}");
    assert!(steady(&seen), "{seen:?}");
    assert!(seen.longest_storing <= STORING_MOST, "{seen:?}");
}

#[test]
fn the_residence_replay_without_any_stockpile_still_works() {
    let mut s = site(false);
    let seen = replay(&mut s, 5000);
    // Nothing in stock: the ground is cleared, and the cleared dirt goes back where the plan wants dirt.
    assert!(seen.cleared > 60, "{seen:?}");
    assert!(seen.trips == 0 && seen.longest_storing == 0, "{seen:?}");
    assert!(seen.progress[1] > seen.progress[0], "{seen:?}");
}

#[test]
fn a_stockpile_with_no_path_to_it_does_not_stop_the_builder() {
    let mut s = site(true);
    // The site stays off the box sealing the chests, or digging it out would open them.
    s.camp.orders[0].origin = [0, 100, 24];
    s.m.unreachable = vec![CHEST_A, CHEST_B];
    // Sealed in: no open spot to reach them from, so the stuck handler can't help either.
    for x in 4..=12 {
        for z in 36..=46 {
            for y in 100..=103 {
                if [x, y, z] != CHEST_A && [x, y, z] != CHEST_B {
                    s.m.blocks.insert([x, y, z], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
                }
            }
        }
    }
    let seen = replay(&mut s, 5000);
    assert!(seen.cleared > 60, "{seen:?}");
    assert!(seen.longest_storing <= STORING_MOST, "{seen:?}");
    assert!(seen.out_of_reach, "the chest is remembered as out of reach");
}

#[test]
fn a_full_chest_sends_the_cargo_to_the_next_one() {
    let mut s = site(true);
    s.m.full = vec![CHEST_A];
    // Enough carried that the builder goes to store before anything else.
    s.m.cargo.entry(s.id).or_default().insert("minecraft:flint".into(), BUILDER_LOAD + 1);
    let seen = replay(&mut s, 2000);
    assert_eq!(s.m.containers[&CHEST_B].get("minecraft:flint"), Some(&(BUILDER_LOAD + 1)), "{seen:?}");
    assert!(seen.longest_storing <= STORING_MOST, "{seen:?}");
    assert!(seen.cleared > 30, "the build goes on: {seen:?}");
}

#[test]
fn a_builder_does_not_walk_to_the_store_after_every_block() {
    let mut s = site(true);
    let seen = replay(&mut s, 1500);
    assert!(seen.cleared > 30, "{seen:?}");
    assert!(seen.trips <= 1 + seen.cleared / 20, "{seen:?}");
}

#[test]
fn with_no_stockpile_a_loaded_builder_drops_into_the_staging_chest() {
    let mut s = site(false);
    s.m.blocks.insert(STAGING, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    s.m.containers.insert(STAGING, Counts::new());
    s.m.cargo.entry(s.id).or_default().insert("minecraft:flint".into(), BUILDER_LOAD + 1);
    s.camp.colonists[0].last_work = Some(Work::Build);
    let seen = replay(&mut s, 600);
    assert_eq!(s.m.containers[&STAGING].get("minecraft:flint"), Some(&(BUILDER_LOAD + 1)), "{seen:?}");
}

#[test]
fn deliveries_are_planned_only_to_a_staging_spot_that_holds_items() {
    let mut s = site(true);
    let deliveries = |s: &Site| s.camp.rt.board.iter().filter(|j| matches!(j.key, JobKey::Deliver { .. })).count();
    s.camp.tick(&mut s.m);
    assert_eq!(deliveries(&s), 0, "no chest at the staging spot");
    s.m.containers.insert(STAGING, Counts::new());
    s.camp.rt.last_plan = None;
    s.camp.tick(&mut s.m);
    assert!(deliveries(&s) > 0);
}

/// Run 1482's ground, from its saved world: `terrain1482.txt` is x -18..=22, z 10..=50, y 92..=99. Under
/// y 98 it is the natural terrain (the flat site is a two-block plate over a drop), y 98 and 99 are as the
/// run ended (the footprint dug, 21 parts standing).
const TERRAIN: &str = include_str!("fixtures/terrain1482.txt");

fn run_1482_ground(m: &mut Mock, as_it_ended: bool) {
    let rows: Vec<&[u8]> = TERRAIN.lines().map(str::as_bytes).collect();
    for (i, row) in rows.iter().enumerate() {
        let (y, z) = (92 + (i / 41) as i32, 10 + (i % 41) as i32);
        for (j, b) in row.iter().enumerate() {
            let p = [j as i32 - 18, y, z];
            if y >= 98 && !as_it_ended {
                continue;
            }
            let id = match b {
                b'.' => {
                    m.blocks.remove(&p);
                    continue;
                }
                b'g' => "minecraft:grass_block",
                b'L' => "minecraft:oak_log",
                b'P' => "minecraft:oak_planks",
                b'c' => "minecraft:cobblestone",
                _ => "minecraft:dirt",
            };
            m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
        }
    }
}

/// The run-1482 site: the plate over the real terrain, bedrock under it, a staging chest, villager walking.
fn site_1482(as_it_ended: bool) -> Site {
    let mut s = site(true);
    s.m.blocks.retain(|p, _| p[1] > 97);
    for x in -30..=30 {
        for z in -2..=50 {
            s.m.blocks.insert([x, 91, z], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
            // Outside the exported box the ground is solid.
            if !(-18..=22).contains(&x) || !(10..=50).contains(&z) {
                for y in 92..98 {
                    s.m.blocks.insert([x, y, z], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
                }
            }
        }
    }
    run_1482_ground(&mut s.m, as_it_ended);
    for chest in [CHEST_A, CHEST_B, STAGING] {
        s.m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    }
    s.m.containers.insert(STAGING, Counts::new());
    s.m.solid_walk = true;
    s
}

/// Ten minutes of play, as the PC run, stopping once `enough` parts stand.
fn play(s: &mut Site, enough: usize) -> (usize, u64) {
    let mut t = 0;
    while t < 12_000 && s.standing() < enough {
        s.camp.tick(&mut s.m);
        s.m.advance();
        t += 1;
    }
    println!("standing {} after {t} ticks; builder at {:?}, cargo {:?}", s.standing(), s.m.pos[&s.id], s.m.cargo(s.id));
    (s.standing(), t)
}

#[test]
fn the_run_1482_site_gets_past_a_hundred_blocks() {
    let mut s = site_1482(false);
    let (standing, _) = play(&mut s, 120);
    assert!(standing >= 120, "{standing}");
}

#[test]
fn from_where_run_1482_stopped_the_builder_climbs_out_and_goes_on() {
    let mut s = site_1482(true);
    // Where the run left Ada: under the plate, carrying what it carried.
    s.m.pos.insert(s.id, [5.69, 96.0, 22.42]);
    let cargo = s.m.cargo.entry(s.id).or_default();
    for (item, n) in [("minecraft:dirt", 121), ("minecraft:oak_log", 6), ("minecraft:oak_planks", 4), ("minecraft:cobblestone", 5)] {
        cargo.insert(item.into(), n);
    }
    let start = s.standing();
    let (standing, _) = play(&mut s, start + 100);
    assert!(standing >= start + 100, "{start} -> {standing}");
}

#[test]
fn a_colonist_that_cannot_walk_out_of_a_shaft_is_moved_to_its_work() {
    let mut s = site(true);
    s.m.solid_walk = true;
    // A one-cell shaft four deep: no step out of it.
    for y in 96..100 {
        s.m.blocks.remove(&[0, y, 23]);
    }
    s.m.pos.insert(s.id, [0.5, 96.0, 23.5]);
    for _ in 0..800 {
        s.camp.tick(&mut s.m);
        s.m.advance();
    }
    // Out of the shaft: at the site's dug floor (y 98) or above.
    assert!(s.m.pos[&s.id][1] >= 98.0, "still down at {:?}", s.m.pos[&s.id]);
    assert!(!s.m.placed.is_empty());
}

#[test]
fn a_builder_does_not_break_the_floor_under_its_own_feet() {
    let s = site(false);
    let spot = s.camp.break_spot(&s.m, [0, 99, 23], 0, 0);
    assert_ne!(spot, [0, 100, 23], "beside the block, not on it");
    assert!(spot[1] == 100, "{spot:?}");
}

#[test]
fn parts_that_just_failed_do_not_hold_the_placing_window() {
    let mut s = site(true).dug();
    let places = |s: &Site| s.camp.rt.board.iter().filter(|j| matches!(j.key, JobKey::Place { .. }) && !s.camp.rt.backoff.contains_key(&j.key)).map(|j| j.key.clone()).collect::<Vec<_>>();
    s.camp.tick(&mut s.m);
    let first = places(&s);
    assert_eq!(first.len(), PLACE_WINDOW);
    for key in &first {
        s.camp.rt.backoff.insert(key.clone(), (s.m.time + BACKOFF_TICKS, Reason::NoPath));
    }
    s.camp.rt.last_plan = None;
    s.camp.tick(&mut s.m);
    let next = places(&s);
    assert_eq!(next.len(), PLACE_WINDOW);
    assert!(next.iter().all(|k| !first.contains(k)));
    assert!(first.iter().all(|k| s.camp.rt.board.iter().any(|j| j.key == *k)), "the failed ones stay listed");
}

/// Hired at a level 5 builder hut, with skill 10.
fn make_master(s: &mut Site) {
    s.camp.workplaces.push(Workplace { id: 1, work: Work::Build, tier: 5, origin: [-20, 100, 20], rot: 0, station: [-20, 100, 20], upgrading: None, style: None, building: String::new() });
    s.camp.hire_at(s.id, 1).unwrap();
    s.camp.colonists[0].set_skill(Work::Build, 10);
}

/// The whole residence on run 1482's ground with the PC's timing: 5 ticks a block on foot, 5 ticks before
/// a walk gets going. `master`: see [`make_master`]. Returns the ticks taken.
fn residence_at_the_pc_pace(master: bool) -> u64 {
    let mut s = site_1482(false);
    s.m.pace = 5;
    s.m.path_delay = 5;
    if master {
        make_master(&mut s);
    }
    let (mut t, mut idle, mut walking, mut storing, mut fetching) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let done = |s: &Site| s.camp.orders.iter().find(|o| o.id == s.order).is_none_or(|o| o.done);
    while t < 48_000 && !done(&s) {
        let before = s.m.pos[&s.id];
        s.camp.tick(&mut s.m);
        s.m.advance();
        t += 1;
        let c = &s.camp.colonists[0];
        match c.task.as_ref() {
            None => idle += 1,
            Some(task) if task.kind == TaskKind::Deposit => storing += 1,
            Some(task) if matches!(task.stages.front().map(|st| &st.action), Some(crate::core::jobs::Action::Take { .. })) => fetching += 1,
            Some(_) => walking += u64::from(s.m.pos[&s.id] != before),
        }
        if t % 2400 == 0 {
            println!("t {t}: standing {} cleared {} idle {idle} walk {walking} fetch {fetching} store {storing} status {}", s.standing(), s.m.broken.len(), c.status.to_english());
        }
    }
    println!("master {master}: done {} after {t} ticks: standing {} cleared {} idle {idle} walk {walking} fetch {fetching} store {storing} moved {} skill {}", done(&s), s.standing(), s.m.broken.len(), s.m.placed.len(), s.camp.colonists[0].skill(Work::Build));
    for f in &s.camp.rt.fails {
        println!("{f}");
    }
    assert!(done(&s), "{t} ticks, {} standing", s.standing());
    assert!(idle < t / 20, "{idle} of {t} ticks with nothing to do");
    t
}

/// A new colony's builder (no hut yet, skill 1) takes 10 to 15 minutes over the residence.
#[test]
fn a_new_builder_takes_ten_to_fifteen_minutes_over_the_residence() {
    let t = residence_at_the_pc_pace(false);
    assert!((12_000..=18_000).contains(&t), "{t} ticks");
}

#[test]
fn a_master_builder_at_a_level_five_hut_builds_the_residence_fast() {
    let t = residence_at_the_pc_pace(true);
    assert!(t <= 7_500, "{t} ticks");
}

#[test]
fn builder_ticks_fall_with_hut_level_and_skill() {
    use crate::core::construction::{builder_ticks, BUILDER_BASE_PLACE_TICKS as BASE};
    assert_eq!(builder_ticks(BASE, 1, 1), BASE);
    assert_eq!(builder_ticks(BASE, 5, 10), BASE / 5);
    assert!(builder_ticks(BASE, 2, 1) < BASE && builder_ticks(BASE, 1, 2) < BASE);
    assert_eq!(builder_ticks(BASE, 0, 0), BASE, "out of range clamps");
}

#[test]
fn a_builder_sets_the_next_blocks_from_where_it_stands() {
    let mut s = site(true);
    // A master's short work time, so the count shows the walking and waiting.
    make_master(&mut s);
    for _ in 0..400 {
        s.camp.tick(&mut s.m);
        s.m.advance();
    }
    // 20 seconds: walking up to each block and waiting for work after it managed under 15.
    assert!(s.m.broken.len() >= 25, "{} cleared", s.m.broken.len());
}

#[test]
fn a_builder_takes_loads_and_keeps_what_the_order_still_needs() {
    let mut s = site(true).dug();
    let mut most = 0;
    for _ in 0..3000 {
        s.camp.tick(&mut s.m);
        s.m.advance();
        most = most.max(s.m.cargo(s.id).get("minecraft:oak_log").copied().unwrap_or(0));
    }
    assert!(most > 32, "at most {most} logs carried");
    assert!(s.m.containers[&CHEST_A].get("minecraft:oak_log").is_none_or(|n| *n < 116), "none taken");
    assert!(s.m.containers[&CHEST_B].get("minecraft:oak_log").is_none(), "needed logs put back");
}

#[test]
fn a_builder_does_not_haul_to_the_staging_chest_of_its_own_order() {
    let mut s = site(true);
    s.m.blocks.insert(STAGING, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    s.m.containers.insert(STAGING, Counts::new());
    for _ in 0..3000 {
        s.camp.tick(&mut s.m);
        s.m.advance();
    }
    assert!(s.m.containers[&STAGING].is_empty(), "{:?}", s.m.containers[&STAGING]);
}

const DOCTOR1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/doctor1.json");

/// Every part of the order standing, with the other half of its beds and doors.
fn paste(m: &mut Mock, o: &BuildOrder) {
    for (i, part) in o.blueprint.parts.iter().enumerate() {
        let at = o.part_pos(i);
        let block = BlockView::Block { id: part.block.clone(), mature: false };
        if let Some((half, ..)) = crate::core::blueprint::second_half(&part.block, at, part.facing.map(|f| (f + o.rot) % 4)) {
            m.blocks.insert(half, block.clone());
        }
        m.blocks.insert(at, block);
    }
}

/// PC run 1525: the doctor's hut stood complete (`debug complete`), its report still listing clears of
/// the ground planned before it went up.
#[test]
fn a_completed_order_leaves_no_clears_behind() {
    let mut s = site(true);
    for _ in 0..100 {
        s.camp.tick(&mut s.m);
        s.m.advance();
    }
    let mine = |s: &Site| s.camp.rt.board.iter().filter(|j| matches!(&j.key, JobKey::Clear { order, .. } | JobKey::Place { order, .. } if *order == s.order)).count();
    assert!(mine(&s) > 0 && s.camp.colonists[0].task.is_some(), "at work before");
    let o = s.camp.orders[0].clone();
    paste(&mut s.m, &o);
    assert!(s.camp.finish_order(s.order, s.m.time));
    assert_eq!(mine(&s), 0);
    assert!(s.camp.colonists[0].task.is_none());
    assert_eq!(s.camp.order_report(s.order, &s.m).len(), 1);
    let broken = s.m.broken.len();
    for _ in 0..600 {
        s.camp.tick(&mut s.m);
        s.m.advance();
    }
    assert_eq!(s.m.broken.len(), broken, "nothing of the finished building is broken");
}

/// An upgrade clears what the new building doesn't have: a bed's head is not such a block.
#[test]
fn an_upgrade_with_every_block_placed_completes_and_the_hut_is_built() {
    let bp = Blueprint::from_import("doctor_hut_1", "medievaloak", DOCTOR1).unwrap();
    assert!(bp.parts.iter().any(|p| p.block.ends_with("_bed")), "the doctor's hut has a bed");
    for turned in [true, false] {
        let mut bp = bp.clone();
        if !turned {
            bp.parts.iter_mut().for_each(|p| p.facing = None);
        }
        let mut m = Mock::default();
        let mut camp = Camp::new(7, "Ashford", [0, 100, 22]);
        camp.research.grant("civilian/stamina");
        let order = camp.add_order(bp, [0, 100, 30], 0, None).unwrap();
        camp.orders[0].clear = true;
        let o = camp.orders[0].clone();
        paste(&mut m, &o);
        for p in camp.survey(&o, &m).fill {
            m.blocks.insert(p, BlockView::Block { id: crate::core::site::FILL_BLOCK.into(), mature: false });
        }
        camp.plan(&m);
        assert!(camp.orders.iter().find(|o| o.id == order).unwrap().done, "{:?}", camp.order_report(order, &m));
        assert!(camp.workplaces.iter().any(|w| w.origin == [0, 100, 30]), "the hut counts as built");
    }
}

// PC next112: the end of the residence stalled on "placing ... gave Passed". Builders now set what a
// click can't place, as MineColonies' builders set every block.

const COBBLE: &str = "minecraft:cobblestone";
const AT: Pos = [3, 100, 3];

/// A builder at the origin carrying four of `item`, on a one-block floor under `AT`.
fn builder(item: &str) -> (Mock, ColonistId) {
    let (mut m, c) = (Mock::default(), ColonistId(1));
    m.pos.insert(c, [1.5, 100.0, 3.5]);
    m.cargo.entry(c).or_default().insert(item.into(), 4);
    m.blocks.insert([AT[0], 99, AT[2]], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
    (m, c)
}

fn put(m: &mut Mock, c: ColonistId, pos: Pos, item: &str, block: &str, props: &[(&str, &str)]) -> Result<(), Reason> {
    let props: Vec<(String, String)> = props.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    crate::core::construction::put_block(m, c, true, &crate::core::construction::Placing { pos, item, block, yaw: None, props: &props })
}

fn held(m: &Mock, c: ColonistId, item: &str) -> u32 {
    m.cargo(c).get(item).copied().unwrap_or(0)
}

#[test]
fn a_plain_block_in_reach_is_clicked_in() {
    let (mut m, c) = builder(COBBLE);
    put(&mut m, c, AT, COBBLE, COBBLE, &[]).unwrap();
    assert_eq!(m.block(AT).id(), Some(COBBLE));
    assert!(m.direct.is_empty());
    assert_eq!((held(&m, c, COBBLE), m.announced.clone()), (3, vec![AT]));
}

#[test]
fn a_click_the_game_passes_is_set_in_place_from_the_load() {
    // Nothing beside the cell to click, and a supported cell far past a player's reach.
    let (mut m, c) = builder(COBBLE);
    let (floating, far) = ([3, 104, 3], [3, 108, 3]);
    m.blocks.insert([3, 107, 3], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
    assert_eq!(m.place(c, floating, COBBLE, None, &[]), Err(Reason::Refused("Passed".into())));
    assert_eq!(m.place(c, far, COBBLE, None, &[]), Err(Reason::NoPath));
    put(&mut m, c, floating, COBBLE, COBBLE, &[]).unwrap();
    put(&mut m, c, far, COBBLE, COBBLE, &[]).unwrap();
    assert_eq!((m.block(floating).id(), m.block(far).id()), (Some(COBBLE), Some(COBBLE)));
    assert_eq!(held(&m, c, COBBLE), 2);
    assert_eq!(m.announced, vec![floating, far]);
}

#[test]
fn shaped_blocks_are_set_in_the_blueprints_exact_state() {
    let shaped: [(&str, &str, &[(&str, &str)]); 6] = [
        ("minecraft:oak_stairs", "minecraft:oak_stairs", &[("facing", "east"), ("half", "top"), ("shape", "outer_left")]),
        ("minecraft:oak_slab", "minecraft:oak_slab", &[("type", "top")]),
        ("minecraft:spruce_door", "minecraft:spruce_door", &[]),
        ("minecraft:spruce_trapdoor", "minecraft:spruce_trapdoor", &[("half", "top")]),
        ("minecraft:oak_fence", "minecraft:oak_fence", &[]),
        ("minecraft:torch", "minecraft:wall_torch", &[("facing", "north")]),
    ];
    for (item, block, props) in shaped {
        // A support under the cell: a click would go through, but may turn the block wrong.
        let (mut m, c) = builder(item);
        put(&mut m, c, AT, item, block, props).unwrap();
        assert_eq!(m.direct, vec![(AT, block.to_owned())], "{block}");
        assert_eq!(m.block(AT).id(), Some(block));
        assert_eq!((held(&m, c, item), m.announced.clone()), (3, vec![AT]), "{block}");
        for (k, v) in props {
            assert_eq!(m.props.get(&(AT, (*k).to_owned())).map(String::as_str), Some(*v), "{block} {k}");
        }
    }
}

#[test]
fn protected_land_refuses_clicked_and_set_blocks() {
    for item in [COBBLE, "minecraft:oak_stairs"] {
        let (mut m, c) = builder(item);
        m.protected.push(AT);
        assert_eq!(put(&mut m, c, AT, item, item, &[]), Err(Reason::Protected), "{item}");
        assert_eq!(m.block(AT), BlockView::Air);
        assert_eq!(held(&m, c, item), 4);
        assert!(m.announced.is_empty());
    }
}

#[test]
fn a_block_still_in_the_cell_is_cleared_first() {
    let stairs = "minecraft:oak_stairs";
    let (mut m, c) = builder(stairs);
    m.blocks.insert(AT, BlockView::Block { id: "minecraft:stone".into(), mature: false });
    put(&mut m, c, AT, stairs, stairs, &[]).unwrap();
    assert_eq!((m.broken.clone(), m.block(AT).id()), (vec![AT], Some(stairs)));
    // A chest is never broken to make room.
    let (mut m, c) = builder(stairs);
    m.blocks.insert(AT, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    m.containers.insert(AT, Counts::new());
    assert!(matches!(put(&mut m, c, AT, stairs, stairs, &[]), Err(Reason::Refused(_))));
    assert_eq!((m.block(AT).id(), held(&m, c, stairs)), (Some("minecraft:chest"), 4));
}

