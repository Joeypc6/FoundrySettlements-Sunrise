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
    // Rolled passions scale XP, and with it work speed: pin the neutral 100%.
    camp.colonists[0].passions = crate::core::passions::Passions::interested_all();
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
fn clear_checks_the_actual_worker_positions_even_at_the_planned_spot() {
    for (other,standing) in [(false,[0.5,100.,23.5]),(true,[0.5,100.,23.5]),
        (false,[0.5,99.5,23.5]),(true,[0.5,99.5,23.5]),(false,[1.1,100.,23.5]),(true,[1.1,100.,23.5])] {
        let mut s = site(false);
        s.camp.rt.rules.task_queue = true;
        let under = [0, 99, 23];
        let spot = [1, 100, 23];
        let key = JobKey::Clear { order: s.order, pos: under };
        let stage = jobs::Stage::new(spot, jobs::Action::Break { pos: under, tool: None });
        let tail = JobKey::Clear { order: s.order, pos: [2,99,23] };
        s.camp.colonists[0].queue.push(tail.clone());
        s.camp.rt.claims.insert(tail.clone(), s.id);
        s.m.pos.insert(s.id, standing);
        if standing[1] < 100. {
            s.m.blocks.insert(under, BlockView::Block { id:"minecraft:stone_slab".into(), mature:false });
            s.m.walk_shapes.insert(under, pathing::Cell { solid: Some((0., 0.5)), ..pathing::Cell::AIR });
        }
        let beside = [1.5, 100., 23.5];
        let bram = s.camp.recruit(101, "Bram", s.m.time).unwrap();
        if other {
            s.m.pos.insert(bram, standing);
            s.m.pos.insert(s.id, beside);
        }
        s.camp.rt.claims.insert(key.clone(), s.id);
        s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key.clone()), vec![stage], vec![], s.m.time));
        let pos = s.m.pos[&s.id];
        s.camp.run_stage(0, &mut s.m, pos, 1_000_001);
        assert!(s.m.broken.is_empty());
        if other {
            assert!(!s.camp.rt.claims.contains_key(&key));
            assert_eq!(s.camp.rt.claims.get(&tail), Some(&s.id));
            assert_eq!(s.camp.colonists[0].queue, [tail]);
            assert!(s.camp.retry_later(s.id, &key));
            assert!(!s.camp.retry_later(bram, &key));
        } else {
            assert_eq!(s.m.target.get(&s.id), Some(&spot));
            s.m.pos.insert(s.id, beside);
            s.camp.run_stage(0, &mut s.m, beside, 1_000_002);
            assert_eq!(s.m.broken, [under]);
        }
    }
}

#[test]
fn a_clear_yields_before_dwell_and_rechecks_a_late_arrival() {
    for late in [false, true] {
        let mut s = site(false);
        s.camp.rt.rules.task_queue = true;
        let block = [0, 99, 23];
        let key = JobKey::Clear { order: s.order, pos: block };
        let spot = [1, 100, 23];
        let stage = jobs::Stage::timed(spot, jobs::Action::Break { pos: block, tool: None }, 20);
        let peer = s.camp.recruit(101, "Bram", s.m.time).unwrap();
        let at = [1.5, 100., 23.5];
        s.m.pos.insert(s.id, at);
        s.camp.rt.claims.insert(key.clone(), s.id);
        s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key.clone()), vec![stage], vec![], s.m.time));
        if late {
            s.camp.run_stage(0, &mut s.m, at, 1_000_001);
            let task = s.camp.colonists[0].task.as_mut().unwrap();
            assert!(task.worked > 0);
            task.worked = 2_000;
        }
        s.m.pos.insert(peer, [0.5, 100., 23.5]);
        s.camp.run_stage(0, &mut s.m, at, 1_000_002);
        assert!(s.m.broken.is_empty());
        assert!(s.camp.colonists[0].task.is_none());
        assert!(s.camp.rt.dispatch_now && s.camp.retry_later(s.id, &key));
        assert!(!s.camp.rt.claims.contains_key(&key) && !s.camp.retry_later(peer, &key));
    }
}

#[test]
fn collect_requires_three_blocks_to_the_stack_and_rechecks_a_falling_item() {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let at = [3, 100, 23];
    let key = JobKey::Collect { handle: 11 };
    let stage = jobs::Stage::new(at, jobs::Action::PickUp { handle: 11 });
    s.m.loose.push(Loose { handle: 11, pos: [3.9, 100., 23.5], count: 1, item: "minecraft:dirt".into() });
    s.camp.rt.claims.insert(key.clone(), s.id);
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key.clone()), vec![stage], vec![], s.m.time));
    let pos = s.m.pos[&s.id];
    s.camp.run_stage(0, &mut s.m, pos, 1_000_001);
    assert_eq!(s.m.target.get(&s.id), Some(&at));
    assert_eq!(s.m.loose.len(), 1);
    s.m.loose[0].pos[1] -= 3.;
    s.camp.run_stage(0, &mut s.m, pos, 1_000_002);
    assert!(s.camp.colonists[0].task.is_none());
    assert!(!s.camp.rt.claims.contains_key(&key));
    assert_eq!(s.m.loose.len(), 1);
}

#[test]
fn same_height_drop_with_one_way_approach_is_skipped_for_haul_and_build() {
    let mut m = Mock::default();
    m.walk_grid = true;
    let mut camp = camp_with(1,&mut m);
    camp.rt.rules.task_queue = true;
    let id = camp.colonists[0].id;
    m.pos.insert(id,[0.5,67.,0.5]);
    let store = [-2,67,0];
    camp.rt.stockpiles = vec![store];
    m.containers.insert(store,Counts::new());
    for x in -3..=14 {
        let h = match x { -3..=0 | 8..=14 => 3, 6 => 1, 7 => 2, _ => 0 };
        for y in 64..64+h { m.blocks.insert([x,y,0], BlockView::Block { id:"minecraft:stone".into(),mature:false }); }
    }
    let at = [12,67,0];
    let pos = [12.5,67.,0.5];
    let read = reach::reader(&m);
    assert!(pathing::find(&read,m.pos[&id],at).is_some_and(|p|p.complete));
    assert!(!pathing::find(&read,pos,store).is_some_and(|p|p.complete));
    drop(read);
    m.loose.push(Loose { handle: 42, item:STONE.into(), count:1, pos });
    let mut job = jobs::Job { key: JobKey::Collect { handle:42 }, at, urgent:false, detail:jobs::Detail::Collect {item:STONE.into()} };
    assert!(matches!(camp.stage_job(0,&job,&m,1), Err(Reason::NoPath)));
    for key in [JobKey::Place { order:1,part:0 },JobKey::Deliver { order:1,item:STONE.into(),batch:0 }] {
        job.key = key;
        let mut stages = [jobs::Stage::new(at,jobs::Action::PickUp {handle:42}),jobs::Stage::new(store,jobs::Action::Hold)];
        assert_eq!(camp.pickup_stages(0,&m,&job,&mut stages,1),Err(Reason::NoPath));
    }
    assert!(camp.rt.reserved.is_empty());
}

#[test]
fn collect_reuses_the_last_budgeted_route_and_retries_deferred_work_next_tick() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    camp.colonists[0].priorities.set(Work::Haul,1);
    let at = [7,64,0];
    let job = |handle| jobs::Job { key:JobKey::Collect { handle }, at, urgent:false, detail:jobs::Detail::Collect { item:STONE.into() } };
    for handle in 1..=7 {
        m.loose.push(Loose { handle, item:STONE.into(), count:1, pos:[7.5,64.,0.5] });
    }
    camp.rt.reach.begin(1);
    for h in 1..=5 { camp.stage_job(0,&job(h),&m,1).unwrap(); }
    camp.rt.board = vec![job(6)];
    let read = reach::reader(&m);
    let mut probe = pathing::Probe::new(&read);
    assert!(camp.choose_reachable(0,&m,1,&mut probe).is_some());
    assert!(camp.stage_job(0,&job(6),&m,1).is_ok());
    assert!(matches!(camp.stage_job(0,&job(7),&m,1),Err(Reason::NoPath)));
    assert!(camp.defer_shortage(0,&job(7).key,&Reason::NoPath,1));
    assert!(!camp.retry_later(id,&job(7).key));
    camp.rt.reach.begin(2);
    assert!(camp.stage_job(0,&job(7),&m,2).is_ok());
}

#[test]
fn collect_limits_failed_searches_and_rechecks_changes_without_penalising_deferred_work() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    let pit = [6, 61, 0];
    for y in 61..64 { m.blocks.insert([6,y,0], BlockView::Air); }
    let mut job = |handle, at: Pos| {
        m.loose.push(Loose { handle, item: STONE.into(), count: 1, pos: [f64::from(at[0])+0.5, f64::from(at[1]), 0.5] });
        jobs::Job { key: JobKey::Collect { handle }, at, urgent: false, detail: jobs::Detail::Collect { item: STONE.into() } }
    };
    let blocked = job(26, pit);
    let good = job(27, [5,64,0]);
    camp.rt.reach.begin(1);
    assert!(matches!(camp.stage_job(0, &blocked, &m, 1), Err(Reason::NoPath)));
    assert!(camp.retry_later(id, &blocked.key));
    assert!(matches!(camp.stage_job(0, &good, &m, 1), Err(Reason::NoPath)));
    assert!(!camp.retry_later(id, &good.key));
    assert!(camp.rt.reach.route_waits(id));
    camp.rt.reach.begin(2);
    // Exact repeat is cheap and does not consume the next tick's search.
    assert!(matches!(camp.stage_job(0, &blocked, &m, 2), Err(Reason::NoPath)));
    assert!(camp.stage_job(0, &good, &m, 2).is_ok());
    for x in 7..=8 {
        for y in 61+x-6..64 { m.blocks.insert([x,y,0], BlockView::Air); }
    }
    camp.rt.reach.touch([7,63,0]);
    camp.rt.reach.begin(45);
    assert!(camp.stage_job(0, &blocked, &m, 45).is_ok());
}

#[test]
fn collect_rotates_the_route_budget_after_sustained_uncached_misses() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let first = camp.colonists[0].id;
    let later = camp.colonists[1].id;
    for c in &mut camp.colonists {
        c.priorities = Priorities([0; WORKS]);
        c.priorities.set(Work::Haul, 1);
    }
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    // The first worker is on an isolated perch. Keep escape out of this dispatch
    // test and keep changing the exact positions of its high-priority stacks.
    block(&mut m, [0,68,0], STONE);
    m.pos.insert(first, [0.5,69.,0.5]);
    m.pos.remove(&later);
    camp.rt.escape.next.insert(first, 1000);
    for handle in 1..=64 {
        m.loose.push(Loose { handle, pos: [4.5,69.,0.5], item: STONE.into(), count: 1 });
    }
    let target = JobKey::Collect { handle: 77 };
    let mut assigned = None;
    let mut worker_waits = 0;
    let mut waits = 0;
    let mut repeated = false;
    for tick in 0..80 {
        if tick == 50 {
            m.pos.insert(later, [20.5,64.,0.5]);
            m.loose.push(Loose { handle: 77, pos: [21.5,64.,0.5], item: PLANKS.into(), count: 1 });
        }
        for l in m.loose.iter_mut().filter(|l| l.handle != 77) { l.pos[0] += 0.001; }
        // Feed a sustained board through the real dispatcher across a retry window.
        camp.rt.board = m.loose.iter().map(|l| jobs::Job {
            key: JobKey::Collect { handle: l.handle }, at: block_of(l.pos), urgent: false,
            detail: jobs::Detail::Collect { item: l.item.clone() },
        }).collect();
        camp.rt.last_plan = Some(m.time);
        camp.rt.dispatch_now = true;
        let turn = camp.rt.reach.pickup_waiters().front().copied();
        camp.tick(&mut m);
        if tick > 41 && camp.retry_later(first, &JobKey::Collect {handle: 1}) { repeated = true; }
        if tick >= 41 {
            println!("tick={tick} turn={turn:?} charge={} fifo={:?} deferred={:?} claims={:?}",
                camp.rt.reach.charged(), camp.rt.reach.pickup_waiters(), camp.rt.reach.deferred, camp.rt.claims);
            assert!(camp.rt.reach.charged() <= super::super::reach::BUDGET);
        }
        if tick >= 50 && camp.rt.reach.route_waits(later) { worker_waits += 1; }
        // The tick that collects this stack may also dispatch the worker again.
        // Count only delays to this job and verify it was assigned before pickup.
        if tick >= 50 && camp.rt.reach.deferred.contains(&(later, target.clone())) {
            waits += 1;
        }
        if camp.rt.claims.get(&target) == Some(&later) {
            assert!(matches!(camp.colonists[1].task.as_ref().map(|t| &t.kind),
                Some(TaskKind::Job(key)) if key == &target));
            assigned.get_or_insert(tick);
        }
        if m.cargo(later).get(PLANKS) == Some(&1) {
            let claimed = assigned.expect("the reachable stack was never assigned");
            println!("worker {later:?} deferred {worker_waits} times, handle 77 deferred {waits} times, assigned on tick {claimed}, collected on tick {tick}");
            assert!(repeated, "no second wave of misses");
            assert!((1..=2).contains(&waits), "{waits} deferred dispatches");
            assert!(claimed <= 52, "first assignment on tick {claimed}");
            assert!(tick <= 54, "first actual pickup on tick {tick}");
            assert!(m.loose.iter().all(|l| l.handle != 77));
            assert_eq!(m.loose.len(), 64);
            return;
        }
        m.advance();
    }
    panic!("later worker starved after {waits} deferrals");
}

#[test]
fn collect_from_a_slab_uses_the_same_surface_for_planning_and_pickup() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    let id = camp.colonists[0].id;
    let feet = [5.5, 63.5, 0.5];
    m.pos.insert(id, feet);
    m.walk_shapes.insert([5, 63, 0], pathing::Cell { solid: Some((0., 0.5)), ..pathing::Cell::AIR });
    let pos = [7.1, 61., 0.5];
    for y in 61..64 { m.blocks.insert([7,y,0], BlockView::Air); }
    m.loose.push(Loose { handle: 47, item: STONE.into(), count: 1, pos });
    let job = jobs::Job { key: JobKey::Collect { handle: 47 }, at: [7,61,0], urgent: false, detail: jobs::Detail::Collect { item: STONE.into() } };
    let task = camp.stage_job(0, &job, &m, 1).unwrap();
    assert_eq!(task.stages[0].at, [5,64,0]);
    assert!(dist2(pos, task.stages[0].at) > 9.);
    camp.colonists[0].task = Some(task);
    camp.run_stage(0, &mut m, feet, 2);
    assert!(m.loose.is_empty());
    assert_eq!(m.cargo(id).get(STONE), Some(&1));
}

#[test]
fn collect_finds_a_longer_ledge_when_the_first_pickup_is_a_one_way_drop() {
    let mut m = Mock::default();
    m.walk_grid = true;
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    let store = [-1, 67, 0];
    camp.rt.stockpiles = vec![store];
    m.containers.insert(store, Counts::new());
    let id = camp.colonists[0].id;
    m.pos.insert(id, [0.5, 67., 0.5]);
    // The short walk east drops onto a floor three blocks below the store.
    // A U-shaped ledge instead approaches the stack from the south.
    for x in -1..=7 {
        for z in 0..=5 {
            if x <= 0 || z == 5 || (x == 7 && z >= 1) {
                for y in 64..67 { block(&mut m, [x,y,z], STONE); }
            }
        }
    }
    let pos = [7.5,64.5,0.5];
    let read = reach::reader(&m);
    assert!(pathing::find(&read,m.pos[&id],[7,64,0]).is_some_and(|p| p.complete));
    assert!(!pathing::find(&read,[7.5,64.,0.5],store).is_some_and(|p| p.complete));
    drop(read);
    m.loose.push(Loose { handle: 48, item: STONE.into(), count: 1, pos });
    let job = jobs::Job { key: JobKey::Collect { handle: 48 }, at: [7,64,0], urgent: false, detail: jobs::Detail::Collect { item: STONE.into() } };
    let task = camp.stage_job(0, &job, &m, 1).unwrap();
    assert_eq!(task.stages[0].at, [7,67,1]);
    let feet = [7.5,67.,1.5];
    m.pos.insert(id, feet);
    camp.colonists[0].task = Some(task);
    camp.run_stage(0, &mut m, feet, 2);
    assert!(m.loose.is_empty());
}

#[test]
fn shallow_drop_is_collected_from_a_returnable_rim() {
    let mut m = Mock::default();
    let mut camp = camp_with(1,&mut m);
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    let at = [6,62,0];
    for y in 62..64 { m.blocks.insert([6,y,0],BlockView::Air); }
    m.loose.push(Loose { handle: 45, item:STONE.into(), count:1, pos:[6.5,62.,0.5] });
    let job = jobs::Job { key:JobKey::Collect { handle:45 }, at, urgent:false, detail:jobs::Detail::Collect { item:STONE.into() } };
    let task = camp.stage_job(0,&job,&m,1).unwrap();
    let stand = task.stages[0].at;
    assert_eq!(stand[1],64);
    assert!(dist2(m.loose[0].pos,stand)<=9.);
    m.pos.insert(camp.colonists[0].id,[stand[0] as f64+0.5,64.,stand[2] as f64+0.5]);
    let pos = m.pos[&camp.colonists[0].id];
    camp.colonists[0].task = Some(task);
    camp.run_stage(0,&mut m,pos,2);
    assert!(m.loose.is_empty());
}

#[test]
fn collect_honours_haul_first_unless_the_drop_has_no_return_route() {
    for (enabled, stairs) in [(false, false), (true, false), (true, true)] {
        let mut m = Mock::default();
        m.walk_grid = true;
        let mut camp = camp_with(1, &mut m);
        camp.rt.rules.task_queue = enabled;
        camp.rt.stockpiles = vec![STOCK];
        let c = &mut camp.colonists[0];
        c.priorities.set(Work::Haul, 1);
        c.priorities.set(Work::Build, 3);
        let id = c.id;
        m.pos.insert(id, [0.5,64.,0.5]);
        // A three-block drop that can be entered but not climbed.
        for x in 6..=8 {
            for y in (if stairs {61+x-6} else {61})..64 { m.blocks.insert([x,y,0], BlockView::Air); }
        }
        let collect = JobKey::Collect { handle: 22 };
        m.loose.push(Loose { handle: 22, pos: [6.5,61.,0.5], item:"minecraft:dirt".into(), count:1 });
        let build = material_test_job(1, 0, [1,64,0], "minecraft:cobblestone");
        camp.rt.board = vec![build.clone(), jobs::Job { key: collect.clone(), at:[6,61,0], urgent:false, detail:jobs::Detail::Collect { item:"minecraft:dirt".into() } }];
        let read = reach::reader(&m);
        let mut probe = pathing::Probe::new(&read);
        let chosen = camp.choose_reachable(0,&m,1,&mut probe).unwrap();
        assert_eq!(chosen.key, if enabled && !stairs {build.key} else {collect});
    }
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
    s.camp.rt.rules.task_queue = false;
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
fn material_budget_a_queued_builder_keeps_a_mixed_load_of_needed_items() {
    let mut s = site(true).dug();
    s.camp.rt.rules.task_queue = true;
    let o = s.camp.orders.iter().find(|o| o.id == s.order).unwrap().clone();
    let logs = "minecraft:oak_log";
    let initial = s.m.containers[&CHEST_A][logs];
    let mut previous = initial;
    let mut peak = 0;
    let mut last_pack = Counts::new();
    for _ in 0..3000 {
        s.camp.tick(&mut s.m);
        s.m.advance();
        let stock = s.m.containers[&CHEST_A].get(logs).copied().unwrap_or(0);
        assert!(stock <= previous, "returned logs to their source");
        assert!(!s.m.containers[&CHEST_B].contains_key(logs), "returned logs to the other chest");
        previous = stock;
        let pack = s.m.cargo(s.id);
        if pack == last_pack { continue; }
        let mut need = o.blueprint.bill();
        for (i, part) in o.blueprint.parts.iter().enumerate() {
            if s.m.block(o.part_pos(i)).id().is_some_and(|b| blueprint::same_block(b, &part.block)) {
                *need.get_mut(&part.item).unwrap() -= 1;
            }
        }
        let useful: u32 = pack.iter().map(|(k, &n)| n.min(need.get(k).copied().unwrap_or(0))).sum();
        assert!(useful <= crate::core::trip_load::FULL, "carried {useful} needed items");
        peak = peak.max(useful);
        assert_eq!(stock + pack.get(logs).copied().unwrap_or(0), need[logs], "lost or duplicated logs");
        last_pack = pack;
    }
    assert!(previous < initial, "no logs taken");
    assert!(peak > 32, "at most {peak} needed items carried");
}

#[test]
fn material_budget_a_queued_builder_takes_a_full_stack_for_one_kind() {
    let mut s = material_site(64, 64);
    s.camp.colonists[1].priorities.set(Work::Build, 0);
    let mut peak = 0;
    for _ in 0..6000 {
        s.camp.tick(&mut s.m);
        s.m.advance();
        let held = s.m.cargo(s.id).get(STONE).copied().unwrap_or(0);
        peak = peak.max(held);
        let stored: u32 = s.m.containers.values().map(|bag| bag.get(STONE).copied().unwrap_or(0)).sum();
        assert_eq!(stored + held + s.standing() as u32, 64);
        if s.camp.orders.iter().any(|o| o.id == s.order && o.done) { break; }
    }
    assert_eq!(peak, 64);
    assert_eq!(s.standing(), 64);
    assert!(s.camp.orders.iter().any(|o| o.id == s.order && o.done));
    assert!(s.camp.rt.reserved.is_empty());
    assert_eq!(s.camp.rt.build_supply.reserved_total(STONE), 0);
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



fn material_test_job(order: u32, part: u32, at: Pos, item: &str) -> jobs::Job {
    jobs::Job { key: jobs::JobKey::Place { order, part }, at, urgent: false,
        detail: jobs::Detail::Place { pos: at, item: item.into(), block: item.into(), yaw: None, stand: at, props: vec![] } }
}
const STONE: &str = "minecraft:cobblestone";
const PLANKS: &str = "minecraft:oak_planks";

fn material_grid(stone: usize, planks: usize) -> Blueprint {
    let parts = (0..stone + planks).map(|i| {
        let item = if i < stone { STONE } else { PLANKS };
        blueprint::Part { at: [(i % 8) as i32, 0, (i / 8) as i32], block: item.into(), item: item.into(), facing: None, props: vec![] }
    }).collect();
    Blueprint { name: "grid".into(), parts, style: None, graves: vec![], volume: None }
}

fn material_site(stone: usize, stock: u32) -> Site {
    let mut s = site(true);
    assert!(s.camp.cancel_order(s.order));
    s.camp.rt.rules.task_queue = true;
    let id = s.camp.recruit(101, "Bram", s.m.time).unwrap();
    s.m.pos.insert(id, [1.5, 100.0, 24.5]);
    for c in &mut s.camp.colonists {
        c.traits.clear();
        c.priorities = Priorities([0; WORKS]);
        c.priorities.set(Work::Build, 1);
    }
    s.m.containers.insert(CHEST_A, Counts::from([(STONE.into(), stock)]));
    s.order = s.camp.add_order(material_grid(stone, 0), [0, 100, 25], 0, None).unwrap();
    s.camp.plan(&s.m);
    s
}

fn material_jobs(s: &Site) -> Vec<jobs::Job> {
    s.camp.rt.board.iter().filter(|j| matches!(j.key, JobKey::Place { order, .. } if order == s.order)).cloned().collect()
}

fn material_test_site() -> (Site, jobs::Job, jobs::Job) {
    let mut s = material_site(20, 20);
    let jobs = material_jobs(&s);
    // Only two visible opportunities, even though the plan needs twenty blocks.
    s.camp.rt.board = jobs[..2].to_vec();
    (s, jobs[0].clone(), jobs[1].clone())
}

fn material_test_fetch(s: &mut Site, j: &jobs::Job, i: usize) -> u32 {
    let task = s.camp.stage_job(i, j, &s.m, s.m.time).unwrap();
    let stone = task.reserved.iter().filter(|(_,k,_)| k == STONE).map(|(_,_,n)| *n).sum();
    s.camp.rt.claims.insert(j.key.clone(), s.camp.colonists[i].id);
    s.camp.claim_order(i, &j.key);
    s.camp.colonists[i].task = Some(task);
    stone
}
#[test]
fn material_budget_an_inaccessible_supply_does_not_block_another_worker() {
    let (mut s, job, _) = material_test_site();
    let peer = s.camp.colonists[1].id;
    s.camp.rt.no_path.insert((s.id, CHEST_A), s.m.time + 100);
    s.camp.rt.acting = Some(s.id);
    assert!(matches!(s.camp.stage_job(0, &job, &s.m, s.m.time), Err(Reason::NoPath)));
    assert!(s.camp.defer_shortage(0, &job.key, &Reason::NoPath, s.m.time));
    assert!(s.camp.retry_later(s.id, &job.key));
    assert!(!s.camp.retry_later(peer, &job.key));
    assert!(s.camp.rt.reserved.is_empty());
    s.camp.rt.acting = Some(peer);
    assert!(material_test_fetch(&mut s, &job, 1) > 0);
    assert_eq!(s.camp.rt.claims.get(&job.key), Some(&peer));
}

#[test]
fn material_budget_respects_competing_and_solo_and_reservations() {
    let (mut solo, a, _) = material_test_site();
    solo.camp.colonists[1].priorities.set(Work::Build, 0);
    assert_eq!(material_test_fetch(&mut solo, &a, 0), 20);
    let (mut s, a, b) = material_test_site();
    assert_eq!(material_test_fetch(&mut s, &a, 0), 10);
    let n = material_test_fetch(&mut s, &b, 1);
    assert_eq!(n, 10);
    let reserved = s.camp.rt.reserved.get(&(CHEST_A, "minecraft:cobblestone".into())).copied().unwrap_or(0);
    assert_eq!(reserved, 20);
    s.camp.abort(0);
    assert!(s.camp.rt.replan);
    s.camp.plan(&s.m);
    assert_eq!(s.camp.rt.build_supply.order_reserved(s.order, STONE), 10);
    assert!(s.camp.cancel_order(s.order));
    assert!(s.camp.rt.reserved.is_empty());
    assert!(s.camp.rt.demand.is_empty());
    assert_eq!(s.camp.rt.build_supply.reserved_total(STONE), 0);
}
#[test]
fn material_budget_ignores_busy_unloaded_and_directed_workers() {
    for mode in 0..4 {
        let (mut s, a, _) = material_test_site();
        match mode {
            0 => s.camp.colonists[1].task = Some(Task::new(TaskKind::Eat, vec![], vec![], s.m.time)),
            1 => { s.m.pos.remove(&s.camp.colonists[1].id); },
            2 => s.camp.colonists[1].order = Some(DirectOrder::MoveTo([10,100,10])),
            _ => { for j in &mut s.camp.rt.board { if let jobs::JobKey::Place { order, .. } = &mut j.key { *order += 100; } } },
        }
        assert_eq!(material_test_fetch(&mut s, &a, 0), 20, "mode={mode}");
    }
}
#[test]
fn material_budget_ignores_known_unreachable_workers() {
    let (mut s, a, b) = material_test_site();
    s.m.walk_grid = true;
    s.m.pos.insert(s.camp.colonists[1].id, [15.5,100.0,25.5]);
    for x in -6i32..=6 { for z in -6i32..=6 { if x.abs()==6 || z.abs()==6 { for y in 100..104 {
        s.m.blocks.insert([x,y,25+z], BlockView::Block { id:"minecraft:stone".into(), mature:false });
    } } } }
    {
        let read = super::super::reach::reader(&s.m);
        let mut probe = super::super::pathing::Probe::new(&read);
        assert!(!s.camp.reach_check(1, &s.m, s.m.time, &mut probe, a.at));
        assert!(!s.camp.reach_check(1, &s.m, s.m.time, &mut probe, b.at));
    }
    assert_eq!(material_test_fetch(&mut s, &a, 0), 20);
}


#[test]
fn material_budget_distinct_idle_opportunities_are_not_reused() {
    let (mut s, a, _) = material_test_site();
    let third = s.camp.recruit(102, "Cora", s.m.time).unwrap();
    s.camp.colonists[2].traits.clear();
    s.camp.colonists[2].priorities.set(Work::Build, 1);
    s.m.pos.insert(third, [2.5, 100.0, 24.5]);
    for part in 3..=5 {
        let j = material_test_job(s.order, part, [part as i32,100,25], "minecraft:cobblestone");
        s.camp.rt.claims.insert(j.key.clone(), s.camp.colonists[0].id);
        s.camp.rt.board.push(j);
    }
    // Five visible placements, but only one distinct alternative for two idle workers.
    assert_eq!(material_test_fetch(&mut s, &a, 0), 10);
}
#[test]
fn material_budget_keeps_active_or_queued_same_order_builders() {
    for queued in [false, true] {
        let (mut s, a, b) = material_test_site();
        s.camp.rt.claims.insert(b.key.clone(), s.camp.colonists[1].id);
        if queued { s.camp.colonists[1].queue.push(b.key.clone()); }
        else { s.camp.colonists[1].task = Some(Task::new(TaskKind::Job(b.key.clone()), vec![], vec![], s.m.time)); }
        assert_eq!(material_test_fetch(&mut s, &a, 0), 10, "queued={queued}");
    }
}


#[test]
fn material_budget_waiting_status_is_local_to_the_worker_and_active_order() {
    let mut s = material_site(2, 0);
    let second = s.camp.add_order(material_grid(0, 1), [-14, 100, 15], 0, None).unwrap();
    let first = s.camp.orders.iter_mut().find(|o| o.id == s.order).unwrap();
    first.blueprint.parts[1].block = PLANKS.into();
    first.blueprint.parts[1].item = PLANKS.into();
    s.camp.plan(&s.m);
    let stone = JobKey::Place { order: s.order, part: 0 };
    let plank = JobKey::Place { order: s.order, part: 1 };
    let other = JobKey::Place { order: second, part: 0 };
    let missing = |item: &str| Reason::WaitingFor(item.into());
    let wait = |s: &mut Site, i, key: &JobKey, item: &str| {
        let job = s.camp.rt.board.iter().find(|j| j.key == *key).unwrap().clone();
        let reason = s.camp.stage_job(i, &job, &s.m, s.m.time).unwrap_err();
        assert_eq!(reason, missing(item));
        s.camp.report_failure(i, Some(key), &reason);
        assert!(s.camp.defer_shortage(i, key, &reason, s.m.time));
    };
    wait(&mut s, 0, &stone, STONE);
    wait(&mut s, 0, &plank, PLANKS);
    wait(&mut s, 1, &plank, PLANKS);
    assert_eq!(s.camp.colonists[0].status, missing(STONE).line());
    assert_eq!(s.camp.colonists[1].status, missing(PLANKS).line());
    // The next order has the same missing planks but no stone requirement.
    wait(&mut s, 0, &other, PLANKS);
    assert_eq!(s.camp.colonists[0].status, missing(PLANKS).line());
    assert!(s.camp.cancel_order(s.order));
    assert_eq!(s.camp.colonists[0].status, missing(PLANKS).line());
    assert_eq!(s.camp.colonists[1].status, idle());
    assert!(s.camp.cancel_order(second));
    assert_eq!(s.camp.colonists[0].status, idle());
    assert!(s.camp.rt.material_status.is_empty());
}

#[test]
fn material_budget_waiting_status_clears_only_its_own_line_when_disabled() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.rules.task_queue = true;
    for c in &mut camp.colonists {
        c.priorities = Priorities([0; WORKS]);
        c.priorities.set(Work::Build, 1);
    }
    let order = camp.add_order(material_grid(1, 0), [7,64,0], 0, None).unwrap();
    // One dispatch fails and the next sees the deferred job.
    for _ in 0..2 { camp.tick(&mut m); m.advance(); }
    assert_eq!(camp.rt.material_status.len(), 2);
    assert_eq!(camp.colonists[0].status, Reason::WaitingFor(STONE.into()).line());
    camp.colonists[1].status = Reason::NoFood.line();
    camp.rt.rules.task_queue = false;
    camp.tick(&mut m);
    assert!(camp.rt.material_status.is_empty());
    assert_eq!(camp.colonists[0].status, idle());
    assert_eq!(camp.colonists[1].status, Reason::NoFood.line());
    m.advance();
    add(m.containers.get_mut(&STOCK).unwrap(), STONE, 1);
    assert!(camp.cancel_order(order));
    camp.tick(&mut m);
    assert_ne!(camp.colonists[0].status, Reason::WaitingFor(STONE.into()).line());
    assert_eq!(camp.colonists[1].status, Reason::NoFood.line());
}

#[test]
fn material_budget_waiting_status_survives_a_change_of_visible_stage_until_restock() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp.colonists[0].priorities.set(Work::Build, 1);
    let mut bp = material_grid(2, 0);
    let torch = "minecraft:torch";
    bp.parts[1].block = torch.into();
    bp.parts[1].item = torch.into();
    let pos = [7,64,0];
    block(&mut m, pos, STONE);
    let order = camp.add_order(bp, pos, 0, None).unwrap();
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].status, Reason::WaitingFor(torch.into()).line());
    // Losing a solid part hides the torch from dispatch, but it is still missing.
    m.blocks.remove(&pos);
    m.advance();
    camp.tick(&mut m);
    let demand = &camp.rt.demand[&order];
    assert_eq!(demand.remaining.get(torch), Some(&1));
    assert!(!demand.next.iter().any(|k| k == torch));
    assert_eq!(camp.colonists[0].status, Reason::WaitingFor(torch.into()).line());
    add(m.containers.get_mut(&STOCK).unwrap(), torch, 1);
    m.advance();
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].status, Reason::WaitingFor(STONE.into()).line());
}

#[test]
fn material_budget_waiting_status_does_not_replace_other_activity_on_queue_or_take_failure() {
    let mut s = material_site(1, 0);
    let job = material_jobs(&s).remove(0);
    s.camp.colonists[0].queue.push(job.key.clone());
    s.camp.rt.claims.insert(job.key.clone(), s.id);
    s.camp.colonists[0].status = Reason::NoFood.line();
    assert!(!s.camp.queue_next(0, &s.m, s.m.time));
    assert!(s.camp.awaiting_material(s.id, &job.key, STONE));
    assert!(!s.camp.rt.claims.contains_key(&job.key));
    assert_eq!(s.camp.colonists[0].status, Reason::NoFood.line());
    assert!(s.camp.rt.material_status.is_empty());

    // The chest loses its last item after staging but before the real take.
    let mut s = material_site(1, 1);
    let job = material_jobs(&s).remove(0);
    let task = s.camp.stage_job(0, &job, &s.m, s.m.time).unwrap();
    assert!(!task.reserved.is_empty());
    s.camp.colonists[0].task = Some(task);
    s.camp.colonists[0].status = Reason::NoFood.line();
    s.m.containers.get_mut(&CHEST_A).unwrap().clear();
    let here = [8.5,100.,39.5];
    s.m.pos.insert(s.id, here);
    let now = s.m.time;
    s.camp.run_stage(0, &mut s.m, here, now);
    assert!(s.camp.awaiting_material(s.id, &job.key, STONE));
    assert!(s.camp.colonists[0].task.is_none());
    assert_eq!(s.camp.colonists[0].status, Reason::NoFood.line());
    assert!(s.camp.rt.reserved.is_empty());
    assert!(s.camp.rt.material_status.is_empty());
}

#[test]
fn material_budget_waiting_status_follows_restock_and_cargo_without_blocking_work() {
    let mut s = material_site(2, 0);
    let order = s.camp.orders.iter_mut().find(|o| o.id == s.order).unwrap();
    order.blueprint.parts[1].block = PLANKS.into();
    order.blueprint.parts[1].item = PLANKS.into();
    s.camp.plan(&s.m);
    let stone = JobKey::Place { order: s.order, part: 0 };
    let plank = JobKey::Place { order: s.order, part: 1 };
    for (key, item) in [(&stone, STONE), (&plank, PLANKS)] {
        s.camp.report_failure(0, Some(key), &Reason::WaitingFor(item.into()));
        assert!(s.camp.defer_shortage(0, key, &Reason::WaitingFor(item.into()), s.m.time));
    }
    s.camp.plan(&s.m);
    assert_eq!(s.camp.colonists[0].status, Reason::WaitingFor(STONE.into()).line());
    s.m.cargo.entry(s.id).or_default().insert(STONE.into(), 1);
    s.camp.plan(&s.m);
    assert_eq!(s.camp.colonists[0].status, Reason::WaitingFor(PLANKS.into()).line());
    assert_eq!(s.camp.choose(0, &s.m).unwrap().key, stone);
    s.m.containers.get_mut(&CHEST_A).unwrap().insert(PLANKS.into(), 1);
    s.camp.plan(&s.m);
    assert_eq!(s.camp.colonists[0].status, idle());
    assert!(!s.camp.awaiting_material(s.id, &plank, PLANKS));
    assert!(s.camp.rt.material_status.is_empty());
    assert!(run(&mut s.camp, &mut s.m, 1000, |camp, _| camp.orders.iter().all(|o| o.done)));
    assert!(s.camp.rt.reserved.is_empty());
}

#[test]
fn material_budget_waiting_status_distinguishes_a_peers_pack_from_accessible_stock() {
    let mut s = material_site(1, 0);
    let peer = s.camp.colonists[1].id;
    let spawn = s.m.pos.remove(&peer).unwrap();
    s.camp.tick(&mut s.m);
    let waiting = Reason::WaitingFor(STONE.into()).line();
    assert_eq!(s.camp.colonists[0].status, waiting);
    s.m.advance();
    s.m.pos.insert(peer, spawn);
    s.m.cargo.entry(peer).or_default().insert(STONE.into(), 1);
    s.camp.tick(&mut s.m);
    assert!(matches!(s.camp.colonists[1].task.as_ref().map(|t| &t.kind),
        Some(TaskKind::Job(JobKey::Place { order, .. })) if *order == s.order));
    s.camp.plan(&s.m);
    assert!(s.camp.order_missing(s.order).is_empty());
    assert_eq!(s.camp.rt.demand[&s.order].remaining[STONE], 1);
    assert_eq!(s.camp.colonists[0].status, waiting);
    s.m.advance();
    assert!(run(&mut s.camp, &mut s.m, 1000, |camp, _| camp.orders.iter().all(|o| o.done)));
    assert_eq!(s.standing(), 1);
    assert_ne!(s.camp.colonists[0].status, waiting);
    assert!(s.camp.rt.material_status.is_empty());
    assert!(s.camp.rt.reserved.is_empty());
}

#[test]
fn material_budget_waiting_status_follows_a_peers_reservation_and_worker_access() {
    let mut s = material_site(1, 0);
    let peer = s.camp.colonists[1].id;
    let spawn = s.m.pos.remove(&peer).unwrap();
    s.camp.tick(&mut s.m);
    let waiting = Reason::WaitingFor(STONE.into()).line();
    assert_eq!(s.camp.colonists[0].status, waiting);
    s.m.advance();
    s.m.pos.insert(peer, spawn);
    s.m.containers.get_mut(&CHEST_A).unwrap().insert(STONE.into(), 1);
    let job = material_jobs(&s).remove(0);
    let task = s.camp.stage_job(1, &job, &s.m, s.m.time).unwrap();
    s.camp.rt.claims.insert(job.key.clone(), peer);
    s.camp.colonists[1].task = Some(task);
    s.camp.plan(&s.m);
    assert!(s.camp.order_missing(s.order).is_empty());
    assert_eq!(s.camp.rt.reserved.get(&(CHEST_A, STONE.into())), Some(&1));
    assert_eq!(s.camp.colonists[0].status, waiting);
    s.camp.abort(1);
    assert!(s.camp.rt.reserved.is_empty());
    s.camp.rt.no_path.insert((s.id, CHEST_A), s.m.time + 100);
    s.camp.plan(&s.m);
    assert_eq!(s.camp.colonists[0].status, waiting);
    s.camp.rt.no_path.remove(&(s.id, CHEST_A));
    s.camp.plan(&s.m);
    assert_eq!(s.camp.colonists[0].status, idle());
    assert!(s.camp.rt.material_status.is_empty());
    assert!(run(&mut s.camp, &mut s.m, 1000, |camp, _| camp.orders.iter().all(|o| o.done)));
    assert_eq!(s.standing(), 1);
    assert!(s.camp.rt.reserved.is_empty());
    assert_eq!(s.camp.rt.build_supply.reserved_total(STONE), 0);
}

#[test]
fn a_shortage_does_not_hide_the_seventh_job_or_block_a_carrier() {
    let mut s = material_site(7, 7);
    // First six jobs use stone and the last uses planks. Lose the chest's
    // stone after planning, while another worker carries a single stone.
    let order = s.camp.orders.iter_mut().find(|o|o.id==s.order).unwrap();
    order.blueprint.parts[6].block = PLANKS.into();
    order.blueprint.parts[6].item = PLANKS.into();
    s.m.containers.get_mut(&CHEST_A).unwrap().insert(PLANKS.into(), 1);
    s.camp.plan(&s.m);
    let first = material_jobs(&s);
    assert_eq!(first.len(), PLACE_WINDOW);
    assert!(first.iter().all(|j| matches!(&j.detail,jobs::Detail::Place { item,.. } if item==STONE)));
    s.m.containers.get_mut(&CHEST_A).unwrap().remove(STONE);
    for i in 0..2 {
        let err = s.camp.stage_job(i, &first[0], &s.m, s.m.time).unwrap_err();
        assert_eq!(err, Reason::WaitingFor(STONE.into()));
        assert!(s.camp.defer_shortage(i,&first[0].key,&err,s.m.time));
    }
    s.camp.plan(&s.m);
    let seventh = JobKey::Place { order:s.order, part:6 };
    assert_eq!(s.camp.choose(0,&s.m).unwrap().key,seventh);
    let carrier = s.camp.colonists[1].id;
    s.m.cargo.entry(carrier).or_default().insert(STONE.into(),1);
    let held = s.camp.choose(1,&s.m).unwrap();
    assert!(first.iter().any(|j| j.key==held.key));
    assert!(!s.camp.rt.backoff.contains_key(&held.key));
    s.m.containers.get_mut(&CHEST_A).unwrap().insert(STONE.into(), 5);
    s.camp.plan(&s.m);
    assert!(!s.camp.material_delayed(s.order,STONE));
    assert!(s.camp.stage_job(0,&first[0],&s.m,s.m.time).is_ok());
}

#[test]
fn a_fill_shortage_leaves_the_next_supplied_cell_visible() {
    let mut s = material_site(8, 8);
    let survey = crate::core::site::Survey {
        dig:vec![], fill:(0..7).map(|x| [x,98,25]).collect(), blocked:None, unloaded:false,
    };
    let key = JobKey::Fill { order:s.order, pos:survey.fill[0] };
    let missing = Reason::WaitingFor("minecraft:dirt".into());
    assert!(s.camp.defer_shortage(0,&key,&missing,s.m.time));
    let mut board = Vec::new();
    let order = s.camp.orders.iter().find(|o|o.id==s.order).unwrap();
    assert!(s.camp.plan_fill(order,&survey,1,&[],&mut board));
    assert_eq!(board[0].at,survey.fill[6]);
    assert!(board.iter().any(|j|j.key==key));
    s.camp.rt.rules.task_queue = false;
    board.clear();
    assert!(s.camp.plan_fill(order,&survey,1,&[],&mut board));
    assert_eq!(board.len(),PLACE_WINDOW);
    assert!(!board.iter().any(|j|j.at==survey.fill[6]));
}

#[test]
fn material_budget_unpinned_builders_honour_rank_and_finish_both_orders() {
    let mut s = material_site(4,44);
    let second = s.camp.add_order(material_grid(40,0),[-14,100,15],0,None).unwrap();
    s.camp.set_priority(second,9).unwrap();
    s.camp.plan(&s.m);
    for i in 0..2 {
        assert!(matches!(s.camp.choose(i,&s.m).unwrap().key,JobKey::Place { order,.. } if order==second));
    }
    let mut observed = [false;2];
    for _ in 0..5000 {
        s.camp.tick(&mut s.m);
        for (i,c) in s.camp.colonists.iter().enumerate() {
            if let Some(TaskKind::Job(JobKey::Place {order,..})) = c.task.as_ref().map(|t| &t.kind) {
                if !observed[i] { assert_eq!(*order,second); observed[i] = true; }
            }
        }
        let source = s.m.containers[&CHEST_A].get(STONE).copied().unwrap_or(0);
        let promised = s.camp.rt.reserved.get(&(CHEST_A,STONE.into())).copied().unwrap_or(0)
            + s.camp.rt.build_supply.reserved_at(CHEST_A,STONE);
        assert!(promised <= source);
        let placed: u32 = s.camp.orders.iter().map(|o| (0..o.blueprint.parts.len())
            .filter(|&i| s.m.block(o.part_pos(i)).id()==Some(STONE)).count() as u32).sum();
        let unplaced = s.m.containers.values().chain(s.m.cargo.values()).map(|p|p.get(STONE).copied().unwrap_or(0)).sum::<u32>();
        assert_eq!(placed+unplaced,44);
        if s.camp.orders.iter().all(|o|o.done) { break; }
        s.m.advance();
    }
    assert_eq!(observed,[true,true]);
    assert!(s.camp.orders.iter().all(|o|o.done));
    assert!(s.camp.rt.reserved.is_empty());
    assert!(!s.camp.rt.claims.keys().any(task_queue::queueable));
}

#[test]
fn material_budget_two_orders_run_to_completion_with_tight_and_surplus_stock() {
    for stock in [44, 100] {
        let mut s = material_site(4, stock);
        s.m.containers.get_mut(&CHEST_A).unwrap().insert(PLANKS.into(), 40);
        let second = s.camp.add_order(material_grid(40, 40), [-14,100,15], 0, None).unwrap();
        s.camp.set_priority(s.order, 10).unwrap();
        let orders = [s.order, second];
        for (i, oid) in orders.into_iter().enumerate() {
            let c = &mut s.camp.colonists[i];
            c.workplace = Some(10 + i as u32);
            let o = s.camp.orders.iter_mut().find(|o| o.id == oid).unwrap();
            o.claimed_by = Some(c.id);
            o.claimed_hut = c.workplace;
        }
        s.camp.plan(&s.m);
        let mut started = [false; 2];
        for tick in 0..6000 {
            s.camp.tick(&mut s.m);
            let mut held = HashMap::new();
            for (i,c) in s.camp.colonists.iter().enumerate() {
                let Some(task) = &c.task else { continue };
                if let TaskKind::Job(JobKey::Place { order, .. }) = task.kind {
                    assert_eq!(order, orders[i]);
                    if !task.reserved.is_empty() && !started[i] {
                        started[i] = true;
                        let n: u32 = task.reserved.iter().map(|r| r.2).sum();
                        assert!(n <= crate::core::trip_load::FULL);
                        if i == 0 { assert_eq!(task.reserved, vec![(CHEST_A, STONE.into(), 4)]); }
                    }
                }
                for (p, k, n) in &task.reserved { *held.entry((*p,k.clone())).or_insert(0u32) += n; }
            }
            assert_eq!(held, s.camp.rt.reserved, "tick {tick}");
            for (item, initial) in [(STONE,stock),(PLANKS,40)] {
                let chest = s.m.containers[&CHEST_A].get(item).copied().unwrap_or(0);
                let promised = held.get(&(CHEST_A,item.into())).copied().unwrap_or(0)
                    + s.camp.rt.build_supply.reserved_at(CHEST_A, item);
                assert!(promised <= chest, "overcommitted {item} at tick {tick}");
                let placed: u32 = s.camp.orders.iter().map(|o| (0..o.blueprint.parts.len())
                    .filter(|&i| s.m.block(o.part_pos(i)).id() == Some(item)).count() as u32).sum();
                let accounted: u32 = s.m.cargo.values().chain(s.m.containers.values()).map(|m| m.get(item).copied().unwrap_or(0)).sum();
                let loose: u32 = s.m.loose.iter().filter(|l| l.item == item).map(|l| l.count).sum();
                assert_eq!(initial, placed + accounted + loose, "{item} tick {tick}");
            }
            if s.camp.orders.iter().all(|o| o.done) { break; }
            s.m.advance();
        }
        assert_eq!(started, [true, true]);
        assert!(s.camp.orders.iter().all(|o| o.done));
        assert!(s.camp.rt.reserved.is_empty() && s.camp.rt.demand.is_empty());
        assert!(s.camp.rt.claims.keys().all(|key| !task_queue::queueable(key)));
        for k in [STONE, PLANKS] { assert_eq!(s.camp.rt.build_supply.reserved_total(k), 0); }
    }
}

#[test]
fn material_budget_tops_up_partial_stacks_on_the_same_trip_only_to_demand() {
    let mut s = material_site(4, 4);
    assert!(s.camp.cancel_order(s.order));
    s.camp.colonists[1].priorities.set(Work::Build, 0);
    s.m.containers.get_mut(&CHEST_A).unwrap().insert(PLANKS.into(), 100);
    s.m.cargo.entry(s.id).or_default().insert(PLANKS.into(), 3);
    s.order = s.camp.add_order(material_grid(4, 8), [0, 100, 25], 0, None).unwrap();
    s.camp.plan(&s.m);
    let job = material_jobs(&s).into_iter().find(|j| matches!(&j.detail, jobs::Detail::Place { item, .. } if item == STONE)).unwrap();
    assert_eq!(material_test_fetch(&mut s, &job, 0), 4);
    assert_eq!(s.camp.rt.reserved.get(&(CHEST_A, PLANKS.into())), Some(&5));
    assert_eq!(s.m.cargo(s.id).get(PLANKS), Some(&3));
}

#[test]
fn material_budget_respects_load_and_missing_plan_and_returns_surplus() {
    for (free, load, missing, expected) in [(1,64,false,10),(0,64,false,1),(15,0,true,1)] {
        let (mut s,a,_) = material_test_site();
        s.m.free_slots.insert(s.id, free);
        if missing { s.camp.rt.demand.clear(); }
        if load > 0 { s.m.cargo.entry(s.id).or_default().insert("minecraft:dirt".into(),load); }
        assert_eq!(material_test_fetch(&mut s,&a,0),expected);
        if load > 0 {
            let stage = s.camp.colonists[0].task.as_ref().unwrap().stages.front().unwrap();
            assert!(matches!(&stage.action, jobs::Action::Put { item, count, .. } if item == "minecraft:dirt" && *count == load));
        }
    }
}

#[test]
fn material_budget_surplus_returns_recheck_chest_permissions() {
    for leave_claim in [true, false] {
        let (mut s, job, _) = material_test_site();
        s.m.cargo.entry(s.id).or_default().insert("minecraft:dirt".into(), 10);
        assert!(material_test_fetch(&mut s, &job, 0) > 0);
        let stage = s.camp.colonists[0].task.as_ref().unwrap().stages.front().unwrap();
        assert!(matches!(stage.action, jobs::Action::Put { .. }) && stage.colony_chest);
        if leave_claim { s.camp.center = [1000, 100, 1000]; }
        else { s.camp.colony_chests.toggle_keep_out(CHEST_A); }
        let at = [7.5, 100., 40.5];
        s.m.pos.insert(s.id, at);
        s.camp.run_stage(0, &mut s.m, at, 1_000_001);
        assert!(s.camp.colonists[0].task.is_none());
        assert!(s.camp.rt.reserved.is_empty() && !s.camp.rt.claims.contains_key(&job.key));
        assert_eq!(s.m.cargo(s.id).get("minecraft:dirt"), Some(&10));
        assert_eq!(s.m.containers[&CHEST_A], Counts::from([(STONE.into(), 20)]));
    }
}

#[test]
fn material_budget_charges_only_actual_placements_between_surveys() {
    for external in [false, true] {
        let (mut s, a, _) = material_test_site();
        assert_eq!(s.m.take(s.id,CHEST_A,Face::Up,STONE,1),Ok(1));
        s.camp.plan(&s.m);
        assert_eq!(material_test_fetch(&mut s,&a,0),0);
        s.camp.colonists[0].task.as_mut().unwrap().stages[0].dwell = 0;
        if external {
            s.m.blocks.insert(a.at,BlockView::Block { id:STONE.into(), mature:false });
            s.camp.plan(&s.m);
        }
        let at = s.m.pos[&s.id];
        s.camp.run_stage(0,&mut s.m,at,1_000_001);
        assert_eq!(s.camp.rt.demand[&s.order].remaining[STONE],19);
        assert_eq!(s.camp.rt.build_wanted[STONE],19);
        assert_eq!(s.m.cargo(s.id).get(STONE).copied().unwrap_or(0),u32::from(external));
    }
}

#[test]
fn material_budget_credits_only_the_assigned_builder_and_only_once() {
    let (mut s,a,b) = material_test_site();
    let other = s.camp.colonists[1].id;
    s.camp.claim_order(1, &b.key);
    s.m.cargo.entry(other).or_default().insert(STONE.into(), 17);
    assert_eq!(material_test_fetch(&mut s,&a,0),3);
    s.camp.abort(0);
    let second = s.camp.add_order(material_grid(20,0), [-14,100,15], 0, None).unwrap();
    // A stale claim on A must not count the load that is working on B.
    let key = JobKey::Place { order: second, part: 0 };
    s.camp.colonists[1].task = Some(Task::new(TaskKind::Job(key),vec![],vec![],s.m.time));
    let packs = s.camp.builder_packs(&s.m, s.m.time);
    assert_eq!(packs[&second][STONE],17);
    assert!(!packs.contains_key(&s.order));
    s.camp.colonists[1].priorities.set(Work::Build,0);
    assert!(s.camp.builder_packs(&s.m, s.m.time).is_empty());
}

#[test]
fn material_budget_disabled_queue_preserves_legacy_batching() {
    let (mut s, a, _) = material_test_site();
    s.camp.rt.rules.set("task_queue", "false").unwrap();
    assert_eq!(material_test_fetch(&mut s, &a, 0), 20);
    let (mut enabled, a, _) = material_test_site();
    enabled.camp.rt.rules.set("task_queue", "true").unwrap();
    assert_eq!(material_test_fetch(&mut enabled, &a, 0), 10);
}

#[test]
fn material_budget_ignores_backed_off_or_claimed_idle_opportunities() {
    for backed_off in [false, true] {
        let (mut s, a, b) = material_test_site();
        if backed_off {
            s.camp.rt.backoff.insert(b.key.clone(), (s.m.time + 100, Reason::NoPath));
        } else {
            s.camp.rt.claims.insert(b.key.clone(), s.camp.colonists[0].id);
        }
        assert_eq!(material_test_fetch(&mut s, &a, 0), 20, "backed_off={backed_off}");
    }
}

fn clear_job(order: u32, at: Pos) -> jobs::Job {
    jobs::Job { key: JobKey::Clear { order, pos: at }, at, urgent: false, detail: jobs::Detail::Clear { tool: None } }
}

fn two_builders(queue: bool) -> (Site, ColonistId) {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = queue;
    let bram = s.camp.recruit(101, "Bram", s.m.time).unwrap();
    s.camp.colonists[1].traits.clear();
    s.camp.colonists[1].priorities.set(Work::Build, 1);
    (s, bram)
}

#[test]
fn a_block_under_another_colonist_is_not_dug_for_nothing() {
    let (under, next, third) = ([0, 99, 23], [4, 99, 23], [6, 99, 23]);
    for queue in [true, false] {
        let (mut s, bram) = two_builders(queue);
        s.camp.rt.board = [under, next, third].into_iter().map(|at| clear_job(s.order, at)).collect();
        s.m.pos.insert(s.id, [0.5, 100., 23.5]);
        s.m.pos.insert(bram, [1.5, 100., 23.5]);
        let pick = |s: &Site, i: usize| s.camp.choose(i, &s.m).map(|j| j.at);
        assert_eq!(pick(&s, 0), Some(under), "its own occupant may still dig it, queue {queue}");
        assert_eq!(pick(&s, 1), Some(if queue { next } else { under }), "queue {queue}");
        // Its occupant walks off: the block is open to the others again.
        s.m.pos.insert(s.id, [10.5, 100., 23.5]);
        assert_eq!(pick(&s, 1), Some(under), "queue {queue}");
    }
}

#[test]
fn a_queue_does_not_hold_a_block_someone_stands_on() {
    let (mut s, bram) = two_builders(true);
    let (under, now, next) = ([0, 99, 23], [4, 99, 23], [6, 99, 23]);
    s.camp.rt.board = [under, now, next].into_iter().map(|at| clear_job(s.order, at)).collect();
    s.m.pos.insert(s.id, [0.5, 100., 23.5]);
    s.m.pos.insert(bram, [5.5, 100., 23.5]);
    let key = JobKey::Clear { order: s.order, pos: now };
    s.camp.rt.claims.insert(key.clone(), bram);
    let stage = jobs::Stage::timed([5, 100, 23], jobs::Action::Break { pos: now, tool: None }, 50);
    s.camp.colonists[1].task = Some(Task::new(TaskKind::Job(key), vec![stage], vec![], s.m.time));
    s.camp.queue_fill(1, &s.m);
    let queued: Vec<Pos> = s.camp.colonists[1].queue.iter().filter_map(|k| match k { JobKey::Clear { pos, .. } => Some(*pos), _ => None }).collect();
    assert_eq!(queued, [next]);
    // A queue that was filled before the occupant stepped there lets the block go on the next start.
    s.camp.colonists[1].queue.insert(0, JobKey::Clear { order: s.order, pos: under });
    s.camp.rt.claims.insert(JobKey::Clear { order: s.order, pos: under }, bram);
    s.camp.colonists[1].task = None;
    s.camp.rt.last_plan = Some(s.m.time);
    s.camp.rt.replan = false;
    assert!(s.camp.queue_next(1, &s.m, s.m.time));
    assert_eq!(s.camp.colonists[1].task.as_ref().map(|t| &t.kind), Some(&TaskKind::Job(JobKey::Clear { order: s.order, pos: next })));
    assert!(!s.camp.rt.claims.contains_key(&JobKey::Clear { order: s.order, pos: under }));
}

#[test]
fn builders_hold_off_the_block_a_colleague_stands_on_instead_of_digging_it_for_nothing() {
    let mut s = site(true);
    s.camp.rt.rules.task_queue = true;
    for (n, name) in [(101, "Bram"), (102, "Cora")] {
        let id = s.camp.recruit(n, name, s.m.time).unwrap();
        s.camp.colonists.last_mut().unwrap().traits.clear();
        s.camp.colonists.last_mut().unwrap().priorities.set(Work::Build, 1);
        s.m.pos.insert(id, [0.5 + (n - 100) as f64, 100.0, 23.5]);
    }
    let order = s.camp.orders.iter().find(|o| o.id == s.order).unwrap().clone();
    let held = *s.camp.survey(&order, &s.m).dig.iter().find(|p| p[1] == 99).expect("a floor block");
    // Ada waits on one block of the floor the others are digging.
    s.camp.colonists[0].priorities = Priorities([0; WORKS]);
    s.camp.colonists[0].order = Some(DirectOrder::MoveTo([held[0], 100, held[2]]));
    s.m.pos.insert(s.id, [held[0] as f64 + 0.5, 100., held[2] as f64 + 0.5]);
    for _ in 0..600 {
        s.camp.tick(&mut s.m);
        s.m.advance();
        assert!(s.m.broken.iter().all(|p| *p != held), "dug the block under Ada");
        assert!(s.camp.colonists.iter().all(|c| !matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Clear { pos, .. })) if *pos == held)));
    }
    assert!(s.m.broken.len() > 10, "the others kept digging: {}", s.m.broken.len());
    let occupied: u32 = s.camp.rt.queue_stats.values().map(|q| q.bypass.get(&crate::core::task_queue::Bypass::Occupied).copied().unwrap_or(0)).sum();
    assert_eq!(occupied, 0, "no dig started and then given up");
    // Once Ada leaves, the block is dug like any other.
    s.camp.colonists[0].order = None;
    s.m.pos.insert(s.id, [held[0] as f64 + 6.5, 100., held[2] as f64 + 0.5]);
    s.camp.abort(0);
    for _ in 0..4000 {
        if s.m.broken.contains(&held) { break; }
        s.camp.tick(&mut s.m);
        s.m.advance();
    }
    assert!(s.m.broken.contains(&held));
}

#[test]
fn a_finished_hauling_task_hands_the_builder_its_next_block_in_the_same_tick() {
    for queue in [true, false] {
        let mut s = site(true);
        s.camp.rt.rules.task_queue = queue;
        // Too much to build with: the first task stores it.
        s.m.cargo.entry(s.id).or_default().insert("minecraft:flint".into(), BUILDER_LOAD + 1);
        let (mut idle, mut stored) = (0, false);
        for _ in 0..1200 {
            s.camp.tick(&mut s.m);
            stored |= s.m.containers[&CHEST_B].get("minecraft:flint").is_some() || s.m.containers[&CHEST_A].get("minecraft:flint").is_some();
            idle += u32::from(stored && s.camp.colonists[0].task.is_none());
            s.m.advance();
        }
        assert!(stored, "queue {queue}");
        assert!(queue == (idle == 0), "queue {queue}: {idle} idle ticks after the store trip");
    }
}

fn collect_camp(load: u32, count: u32) -> (Camp, Mock, ColonistId, JobKey) {
    let mut m = Mock::default();
    m.walk_grid = true;
    let mut camp = camp_with(1, &mut m);
    camp.rt.rules.task_queue = true;
    camp.rt.stockpiles = vec![STOCK];
    camp.colonists[0].priorities = Priorities([0; WORKS]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [0.5, 64., 0.5]);
    m.cargo.insert(id, Counts::from([(STONE.into(), load)]));
    m.loose.push(Loose { handle: 61, item: STONE.into(), count, pos: [1.5, 64., 0.5] });
    let mut board = Vec::new();
    camp.plan_collecting(&m, &mut board);
    assert_eq!(board.len(), 1);
    camp.rt.board = board;
    camp.rt.last_plan = Some(m.time);
    camp.rt.replan = false;
    camp.rt.dispatch_now = true;
    (camp, m, id, JobKey::Collect { handle: 61 })
}

#[test]
fn a_stack_that_fits_the_load_is_picked_up_before_the_load_is_stored() {
    let (mut camp, mut m, id, key) = collect_camp(61, 3);
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(&TaskKind::Job(key.clone())));
    assert_eq!(camp.rt.claims.get(&key), Some(&id));
    m.advance();
    camp.tick(&mut m);
    assert_eq!(held(&m, id, STONE), 64);
    assert!(m.loose.is_empty() && !camp.rt.claims.contains_key(&key));
    assert!(m.containers[&STOCK].is_empty(), "stored once, after the pickup");
    // The whole load goes to the stockpile in the end, none of it lost.
    assert!(run(&mut camp, &mut m, 300, |_, m| m.containers[&STOCK].get(STONE) == Some(&64)));
    assert_eq!(held(&m, id, STONE), 0);
    assert!(camp.rt.reserved.is_empty() && camp.rt.claims.is_empty());
}

#[test]
fn a_stack_that_does_not_fit_or_a_mixed_load_is_stored_first() {
    for case in ["off", "too_many", "mixed", "other_item"] {
        let (mut camp, mut m, id, _) = collect_camp(61, if case == "too_many" { 4 } else { 3 });
        match case {
            "off" => camp.rt.rules.task_queue = false,
            "mixed" => { m.cargo.get_mut(&id).unwrap().insert(PLANKS.into(), 1); }
            "other_item" => {
                m.loose[0].item = PLANKS.into();
                camp.rt.board[0].detail = jobs::Detail::Collect { item: PLANKS.into() };
            }
            _ => {}
        }
        camp.tick(&mut m);
        assert_eq!(camp.colonists[0].task.as_ref().map(|t| &t.kind), Some(&TaskKind::Deposit), "{case}");
    }
}

#[test]
fn break_spot_with_task_queue_avoids_supports_worker_edge_cells() {
    let target = [0, 99, 23];
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let spot = s.camp.break_spot(&s.m, target, 0, 0);
    assert_eq!(spot[1], 100);
    assert!((spot[0] - target[0]).abs() >= 2 || (spot[2] - target[2]).abs() >= 2, "{spot:?}");
    s.camp.rt.rules.task_queue = false;
    let legacy = s.camp.break_spot(&s.m, target, 0, 0);
    assert!((legacy[0] - target[0]).abs() <= 1 && (legacy[2] - target[2]).abs() <= 1, "{legacy:?}");
}

#[test]
fn clear_in_way_at_planned_spot_steps_aside_instead_of_timing_out() {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let (under, spot) = ([-2, 99, 31], [-3, 100, 31]);
    let key = JobKey::Clear { order: s.order, pos: under };
    let stage = jobs::Stage::new(spot, jobs::Action::Break { pos: under, tool: None });
    let at = [-2.15, 100., 31.5];
    s.m.pos.insert(s.id, at);
    s.camp.rt.claims.insert(key.clone(), s.id);
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key.clone()), vec![stage], vec![], s.m.time));
    s.camp.run_stage(0, &mut s.m, at, 1_000_001);
    assert_eq!(s.m.target.get(&s.id), Some(&spot));
    for now in 1_000_002..=1_000_020 {
        s.camp.run_stage(0, &mut s.m, at, now);
    }
    let task = s.camp.colonists[0].task.as_ref().expect("still working, not failed");
    let aside = task.stages[0].at;
    assert_ne!(aside, spot);
    assert_eq!(s.m.target.get(&s.id), Some(&aside));
    assert!(s.camp.rt.fails.is_empty());
    let pos = [f64::from(aside[0]) + 0.5, f64::from(aside[1]), f64::from(aside[2]) + 0.5];
    s.m.pos.insert(s.id, pos);
    s.camp.run_stage(0, &mut s.m, pos, 1_000_021);
    assert_eq!(s.m.broken, [under]);
}

fn gap2(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

#[test]
fn pickup_in_way_at_rim_cell_steps_closer_reversibly() {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let spot = [3, 100, 23];
    let key = JobKey::Collect { handle: 11 };
    let loose = [6.4, 100., 23.5];
    s.m.loose.push(Loose { handle: 11, pos: loose, count: 1, item: "minecraft:dirt".into() });
    s.camp.rt.claims.insert(key.clone(), s.id);
    let at = [3.3, 100., 23.5];
    s.m.pos.insert(s.id, at);
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key.clone()), vec![jobs::Stage::new(spot, jobs::Action::PickUp { handle: 11 })], vec![], s.m.time));
    s.camp.run_stage(0, &mut s.m, at, 1_000_001);
    assert_eq!(s.m.target.get(&s.id), Some(&spot));
    assert!(gap2(at, loose) > 9.0);
    for now in 1_000_002..=1_000_020 {
        s.camp.run_stage(0, &mut s.m, at, now);
    }
    let task = s.camp.colonists[0].task.as_ref().expect("still working, not failed");
    let closer = task.stages[0].at;
    assert_ne!(closer, spot);
    let center = [f64::from(closer[0]) + 0.5, f64::from(closer[1]), f64::from(closer[2]) + 0.5];
    assert!(gap2(center, loose) < gap2(at, loose));
    assert_eq!(s.m.target.get(&s.id), Some(&closer));
    assert!(s.camp.rt.fails.is_empty());
    s.m.pos.insert(s.id, center);
    s.camp.run_stage(0, &mut s.m, center, 1_000_021);
    assert!(s.m.loose.is_empty());
}

/// Night falls on a builder a step from the block it lays; its bed is a walk away.
fn builder_at_bedtime(x: f64) -> (Site, Pos) {
    let (mut s, cell, _) = builder_in_the_cell(x);
    super::ordinary_bed(&mut s.m, [3, 100, 12]);
    s.m.night = true;
    (s, cell)
}

fn kind(s: &Site) -> Option<TaskKind> {
    s.camp.colonists[0].task.as_ref().map(|t| t.kind.clone())
}

#[test]
fn a_builder_due_to_bed_lays_the_block_in_reach_first() {
    let (mut s, cell) = builder_at_bedtime(-6.5);
    s.camp.tick(&mut s.m);
    assert!(matches!(kind(&s), Some(TaskKind::Job(_))), "{:?}", kind(&s));
    assert!(run(&mut s.camp, &mut s.m, 100, |_, m| m.blocks.get(&cell).is_some_and(|b| *b != BlockView::Air)), "the block is laid");
    assert!(run(&mut s.camp, &mut s.m, BED_GROUP_TICKS + 40, |c, _| c.colonists[0].task.as_ref().is_some_and(|t| t.kind == TaskKind::Sleep)), "then it goes to bed");
}

#[test]
fn a_builder_due_to_bed_does_not_walk_to_another_block_or_go_on_for_ever() {
    let (mut s, _) = builder_at_bedtime(4.5);
    s.camp.tick(&mut s.m);
    assert_eq!(kind(&s), Some(TaskKind::Sleep), "the block is out of reach");
    let (mut s, _) = builder_at_bedtime(-6.5);
    s.camp.rt.bed_wait.insert(s.id, s.m.time.saturating_sub(BED_GROUP_TICKS));
    s.camp.tick(&mut s.m);
    assert_eq!(kind(&s), Some(TaskKind::Sleep), "past the cap");
    let (mut s, _) = builder_at_bedtime(-6.5);
    s.camp.colonists[0].rest = 5.0;
    s.camp.tick(&mut s.m);
    assert_eq!(kind(&s), Some(TaskKind::Sleep), "exhausted");
}

/// A builder whose body reaches into the cell it is to fill from the side, its planned spot two blocks north.
fn builder_in_the_cell(x: f64) -> (Site, Pos, Vec3) {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let (cell, spot) = ([-8, 101, 23], [-7, 100, 21]);
    let key = JobKey::Place { order: s.order, part: 0 };
    let item = "minecraft:oak_planks".to_owned();
    let action = jobs::Action::Place { pos: cell, item: item.clone(), block: item.clone(), yaw: None, props: Vec::new() };
    let at = [x, 100., 23.5];
    s.m.pos.insert(s.id, at);
    s.m.cargo.insert(s.id, Counts::from([(item, 4)]));
    s.camp.rt.claims.insert(key.clone(), s.id);
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key), vec![jobs::Stage::new(spot, action)], vec![], s.m.time));
    (s, cell, at)
}

/// Ticks until the work starts, the builder walking `speed` blocks a tick toward where it was last sent, and the
/// step-asides used.
fn ticks_to_work(s: &mut Site, mut at: Vec3, speed: f64) -> (u64, u8) {
    let mut asides = 0;
    for tick in 1..=30 {
        let now = s.m.time + tick;
        s.camp.run_stage(0, &mut s.m, at, now);
        match s.camp.colonists[0].task.as_ref() {
            Some(task) if task.worked == 0 => asides = task.step_asides,
            _ => return (tick, asides),
        }
        let goal = s.m.target[&s.id];
        let (dx, dz) = (f64::from(goal[0]) + 0.5 - at[0], f64::from(goal[2]) + 0.5 - at[2]);
        let step = (speed / dx.hypot(dz)).min(1.0);
        at = [at[0] + dx * step, at[1], at[2] + dz * step];
        s.m.pos.insert(s.id, at);
    }
    panic!("the work never started: {:?}", s.camp.colonists[0].task);
}

#[test]
fn a_builder_in_the_cell_it_fills_is_out_within_five_ticks() {
    // Toward its planned spot it would walk two thirds of a block before it is out: it goes aside instead.
    let (mut s, _, at) = builder_in_the_cell(-6.8);
    let (ticks, asides) = ticks_to_work(&mut s, at, 0.12);
    assert!(ticks <= 5, "{ticks}");
    assert_eq!(asides, 1);
}

#[test]
fn a_builder_already_walking_out_of_the_cell_is_left_to_walk() {
    let (mut s, _, at) = builder_in_the_cell(-6.75);
    let (ticks, asides) = ticks_to_work(&mut s, at, 0.12);
    assert!(ticks <= 5, "{ticks}");
    assert_eq!(asides, 0);
}

#[test]
fn a_builder_that_does_not_move_out_of_the_cell_is_sent_aside_after_two_ticks() {
    let (mut s, _, at) = builder_in_the_cell(-6.75);
    let spot = s.camp.colonists[0].task.as_ref().unwrap().stages[0].at;
    let moved = (1..=8).find(|&tick| {
        let now = s.m.time + tick;
        s.camp.run_stage(0, &mut s.m, at, now);
        s.camp.colonists[0].task.as_ref().unwrap().stages[0].at != spot
    });
    assert!(moved.is_some_and(|tick| tick <= 4), "{moved:?}");
    assert!(s.m.repaths.iter().any(|&(c, _)| c == s.id), "the walker keeps its old path to a goal this near");
}

/// Runs the stage for up to `ticks` with the builder held where it is; the tick its job was given up.
fn given_up_after(s: &mut Site, at: Vec3, ticks: u64) -> Option<u64> {
    (1..=ticks).find(|&tick| {
        let now = s.m.time + tick;
        s.camp.run_stage(0, &mut s.m, at, now);
        s.camp.sample_ai(&s.m, now);
        s.camp.colonists[0].task.is_none()
    })
}

fn walls(s: &mut Site, cells: impl IntoIterator<Item = Pos>) {
    for [x, y, z] in cells {
        for dy in 0..2 {
            s.m.blocks.insert([x, y + dy, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
}

#[test]
fn a_builder_on_its_own_block_with_nowhere_to_step_gives_the_job_up_soon() {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let (under, spot) = ([-2, 99, 31], [-3, 100, 31]);
    let key = JobKey::Clear { order: s.order, pos: under };
    let at = [-1.5, 100., 31.5];
    s.m.pos.insert(s.id, at);
    s.camp.rt.claims.insert(key.clone(), s.id);
    let stage = jobs::Stage::new(spot, jobs::Action::Break { pos: under, tool: None });
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key), vec![stage], vec![], s.m.time));
    let others: Vec<Pos> = (-5..=1).flat_map(|x| (28..=34).map(move |z| [x, 100, z])).filter(|&p| p != [-2, 100, 31] && p != spot).collect();
    walls(&mut s, others);
    s.camp.set_ai_counters(true);
    let gave_up = given_up_after(&mut s, at, 100);
    assert!(gave_up.is_some_and(|tick| tick <= 45), "{gave_up:?}");
    let job = JobKey::Clear { order: s.order, pos: under };
    assert!(s.camp.rt.backoff.contains_key(&job), "the job backs off, so it is not taken again at once");
    assert_eq!(s.camp.ai.as_ref().unwrap().counts(s.id).stuck, 1, "a give-up is a stuck");
    assert!(s.camp.rt.fails.last().is_some_and(|f| f.contains("Clear") && f.contains("step asides 0")), "{:?}", s.camp.rt.fails);
}

/// A colonist at its cell's edge, 3.1 from the item; no closer cell to stand in, only a ditch between.
fn at_the_edge_over_a_ditch(loose: Vec3) -> (Site, Vec3) {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    for x in 4..=5 {
        for z in 21..=25 {
            for y in 96..=99 {
                s.m.blocks.insert([x, y, z], BlockView::Air);
            }
        }
    }
    let key = JobKey::Collect { handle: 11 };
    s.m.loose.push(Loose { handle: 11, pos: loose, count: 1, item: "minecraft:dirt".into() });
    s.camp.rt.claims.insert(key.clone(), s.id);
    let at = [3.3, 100., 23.5];
    s.m.pos.insert(s.id, at);
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key), vec![jobs::Stage::new([3, 100, 23], jobs::Action::PickUp { handle: 11 })], vec![], s.m.time));
    s.camp.set_ai_counters(true);
    (s, at)
}

#[test]
fn an_item_in_reach_of_the_cells_middle_is_taken_once_the_step_asides_fail() {
    let (mut s, at) = at_the_edge_over_a_ditch([6.4, 100., 23.5]);
    for tick in 1..=10 {
        s.camp.run_stage(0, &mut s.m, at, 1_000_000 + tick);
    }
    assert_eq!(s.m.loose.len(), 1, "not while a step aside may still do");
    let done = given_up_after(&mut s, at, 80);
    assert!(done.is_some() && s.m.loose.is_empty(), "taken from the edge: {done:?}");
    assert!(s.camp.rt.backoff.is_empty());
    assert_eq!(s.camp.ai.as_ref().unwrap().counts(s.id).stuck, 0);
}

#[test]
fn another_colonists_item_is_not_taken_from_the_edge() {
    let (mut s, at) = at_the_edge_over_a_ditch([6.4, 100., 23.5]);
    s.camp.rt.claims.insert(JobKey::Collect { handle: 11 }, ColonistId(999));
    for tick in 1..=80 {
        s.camp.run_stage(0, &mut s.m, at, 1_000_000 + tick);
    }
    assert_eq!(s.m.loose.len(), 1);
}

#[test]
fn an_item_out_of_reach_of_the_middle_too_is_not_taken() {
    let (mut s, at) = at_the_edge_over_a_ditch([6.7, 100., 23.5]);
    for tick in 1..=80 {
        s.camp.run_stage(0, &mut s.m, at, 1_000_000 + tick);
    }
    assert_eq!(s.m.loose.len(), 1);
}

#[test]
fn no_reach_from_the_edge_through_a_wall_floor_fence_or_shut_door() {
    let (at, item) = ([3.3, 100., 23.5], [6.4, 100., 23.5]);
    let through = |cell: pathing::Cell, p: Pos| pathing::clear_reach(&|q| if q == p { cell } else { pathing::Cell::AIR }, at, item);
    let full = pathing::Cell { solid: Some((0.0, 1.0)), ..pathing::Cell::AIR };
    let fence = pathing::Cell { solid: Some((0.0, 1.5)), ..pathing::Cell::AIR };
    assert!(through(full, [4, 99, 23]), "the ground under the line");
    assert!(!through(full, [4, 100, 23]), "a wall");
    assert!(!through(fence, [4, 99, 23]), "a fence reaching up from below");
    assert!(!through(pathing::Cell::CONTROLLED_IRON_DOOR, [4, 100, 23]), "a shut door");
    let gate = |open| pathing::Cell::of("minecraft:oak_fence_gate", open, &[]);
    assert!(through(gate(true), [4, 100, 23]), "an open gate");
    assert!(!through(gate(false), [4, 100, 23]), "a shut gate");
    assert!(!pathing::clear_reach(&|q| if q[1] == 100 { full } else { pathing::Cell::AIR }, [3.3, 101.0, 23.5], item), "a floor");
}

/// Stopped with a wall between, it still gives the job up.
#[test]
fn a_builder_stopped_just_short_of_an_item_gives_it_up_soon() {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let spot = [3, 100, 23];
    let key = JobKey::Collect { handle: 11 };
    let loose = [6.4, 100., 23.5];
    s.m.loose.push(Loose { handle: 11, pos: loose, count: 1, item: "minecraft:dirt".into() });
    s.camp.rt.claims.insert(key.clone(), s.id);
    // In its cell, 3.1 from the item its spot's middle is within reach of, and no closer cell to stand in.
    let at = [3.3, 100., 23.5];
    s.m.pos.insert(s.id, at);
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key), vec![jobs::Stage::new(spot, jobs::Action::PickUp { handle: 11 })], vec![], s.m.time));
    let others = (4..=5).flat_map(|x| (21..=25).map(move |z| [x, 100, z])).chain([[3, 100, 22], [3, 100, 24]]);
    walls(&mut s, others.collect::<Vec<_>>());
    s.camp.set_ai_counters(true);
    let gave_up = given_up_after(&mut s, at, 80);
    assert!(gave_up.is_some_and(|tick| tick <= 55), "{gave_up:?}");
    assert!(s.camp.rt.backoff.contains_key(&JobKey::Collect { handle: 11 }));
    assert_eq!(s.camp.ai.as_ref().unwrap().counts(s.id).stuck, 1, "a give-up is a stuck");
}

#[test]
fn a_builder_on_the_block_it_breaks_is_off_it_within_five_ticks() {
    let mut s = site(false);
    s.camp.rt.rules.task_queue = true;
    let under = [-2, 99, 31];
    let key = JobKey::Clear { order: s.order, pos: under };
    let at = [-1.8, 100., 31.5];
    s.m.pos.insert(s.id, at);
    s.camp.rt.claims.insert(key.clone(), s.id);
    // Its spot is on the block itself.
    let stage = jobs::Stage::new([-2, 100, 31], jobs::Action::Break { pos: under, tool: None });
    s.camp.colonists[0].task = Some(Task::new(TaskKind::Job(key), vec![stage], vec![], s.m.time));
    let (ticks, asides) = ticks_to_work(&mut s, at, 0.2);
    assert!(ticks <= 6, "{ticks}");
    assert_eq!(asides, 1);
}

#[test]
fn a_builder_pushed_now_and_then_is_not_given_up() {
    let (mut s, _, at) = builder_in_the_cell(-7.4);
    let spot = s.camp.colonists[0].task.as_ref().unwrap().stages[0].at;
    for tick in 1..=150 {
        // A shove of a tenth of a block every thirty ticks, still in the cell.
        let pos = [at[0] + if tick / 30 % 2 == 0 { 0.0 } else { 0.1 }, at[1], at[2]];
        s.m.pos.insert(s.id, pos);
        let now = s.m.time + tick;
        s.camp.run_stage(0, &mut s.m, pos, now);
        assert!(s.camp.colonists[0].task.is_some(), "given up at tick {tick}, spot {spot:?}");
    }
}
