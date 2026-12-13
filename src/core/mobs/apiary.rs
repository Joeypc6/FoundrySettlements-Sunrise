use crate::core::camp::{Camp, Colonist, block_of};
use crate::core::claims::Claim;
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{BlockView, Counts, Creature, Line, Pos, Reason, ToolKind, Vec3, Work, World, manhattan, modules};
use crate::line;

const SCAN_RADIUS: i32 = 16;
const SCAN_HEIGHT: i32 = 4;
const SCAN_EVERY: u64 = 600;
const HARVEST_TICKS: u32 = 20;
const XP_HARVEST: u32 = 5;
const PAIR_RANGE: f64 = 2.0;
const FEED_REACH: f64 = 3.5;
const FEED_TICKS: u32 = 10;
const FULL_HONEY: &str = "5";
const BEE: &str = "minecraft:bee";
const SHEARS: &str = "minecraft:shears";
const BOTTLE: &str = "minecraft:glass_bottle";
const FLOWERS: [&str; 11] = [
    "minecraft:dandelion", "minecraft:poppy", "minecraft:cornflower", "minecraft:blue_orchid", "minecraft:allium",
    "minecraft:azure_bluet", "minecraft:oxeye_daisy", "minecraft:lily_of_the_valley", "minecraft:red_tulip",
    "minecraft:orange_tulip", "minecraft:white_tulip",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HarvestMode {
    #[default]
    Both,
    Comb,
    Honey,
}

impl HarvestMode {
    pub fn parse(s: &str) -> HarvestMode {
        match s {
            "comb" => HarvestMode::Comb,
            "honey" => HarvestMode::Honey,
            _ => HarvestMode::Both,
        }
    }

    pub fn tool(self, has_shears: bool, has_bottle: bool) -> Option<&'static str> {
        match self {
            HarvestMode::Comb if has_shears => Some("minecraft:shears"),
            HarvestMode::Honey if has_bottle => Some("minecraft:glass_bottle"),
            HarvestMode::Both if has_shears => Some("minecraft:shears"),
            HarvestMode::Both if has_bottle => Some("minecraft:glass_bottle"),
            _ => None,
        }
    }
}

fn is_hive(w: &dyn World, p: Pos) -> bool {
    matches!(w.block(p), BlockView::Block { id, .. } if id == "minecraft:beehive" || id == "minecraft:bee_nest")
}

/// The claimed hives near `station`, and whether every claimed cell looked at was loaded.
fn scan(w: &dyn World, claim: &Claim, station: Pos, cap: usize) -> (Vec<Pos>, bool) {
    let mut found = Vec::new();
    let mut loaded = true;
    for dy in -SCAN_HEIGHT..=SCAN_HEIGHT {
        for dx in -SCAN_RADIUS..=SCAN_RADIUS {
            for dz in -SCAN_RADIUS..=SCAN_RADIUS {
                let p = [station[0] + dx, station[1] + dy, station[2] + dz];
                if !claim.holds(p) {
                    continue;
                }
                loaded &= w.block(p) != BlockView::Unloaded;
                if is_hive(w, p) {
                    found.push(p);
                }
            }
        }
    }
    found.sort_by_key(|p| (manhattan(*p, station), *p));
    found.truncate(cap);
    (found, loaded)
}

fn owns(camp: &Camp, item: &str, w: &dyn World) -> bool {
    camp.stock(w, item) > 0 || camp.colonists.iter().any(|c| w.cargo(c.id).contains_key(item))
}

pub(crate) fn plan(camp: &mut Camp, w: &dyn World, board: &mut Vec<Job>) {
    let huts: Vec<(u32, Pos, u8)> = camp
        .workplaces
        .iter()
        .filter(|p| p.building_id() == "beekeeper" && modules::enabled(camp, p.id))
        .map(|p| (p.id, p.station, p.tier))
        .collect();
    if huts.is_empty() {
        return;
    }
    let now = w.time();
    let claim = Claim::of(camp);
    let new_hut = huts.iter().any(|(id, ..)| !camp.rt.apiary_hives.contains_key(id));
    if new_hut || camp.rt.apiary_scan_at.is_none_or(|t| now >= t + SCAN_EVERY || now < t) {
        camp.rt.apiary_scan_at = Some(now);
        camp.rt.apiary_hives.clear();
        camp.rt.apiary_scanned.clear();
        for &(id, station, tier) in &huts {
            let (hives, loaded) = scan(w, &claim, station, max_hives(tier));
            camp.rt.apiary_hives.insert(id, hives);
            if loaded {
                camp.rt.apiary_scanned.insert(id);
            }
        }
    }
    let known_empty = huts.iter().all(|(id, ..)| {
        camp.rt.apiary_scanned.contains(id) && camp.rt.apiary_hives.get(id).into_iter().flatten().all(|p| w.block(*p) != BlockView::Unloaded)
    });
    let mut any_hive = false;
    let mut taken = Vec::new();
    for (id, station, _) in huts {
        let hives: Vec<Pos> = camp.rt.apiary_hives.get(&id).into_iter().flatten().copied().filter(|p| claim.holds(*p) && is_hive(w, *p)).collect();
        any_hive |= !hives.is_empty();
        let mode = HarvestMode::parse(modules::get(camp, id, "harvest"));
        for &pos in &hives {
            if taken.contains(&pos) || w.property(pos, "honey_level").as_deref() != Some(FULL_HONEY) {
                continue;
            }
            taken.push(pos);
            let fallback = if mode == HarvestMode::Honey { BOTTLE } else { SHEARS };
            let tool = mode.tool(owns(camp, SHEARS, w), owns(camp, BOTTLE, w)).unwrap_or(fallback);
            board.push(Job { key: JobKey::HiveHarvest { pos }, at: pos, urgent: false, detail: Detail::HiveHarvest { tool: tool.to_owned() } });
        }
        if modules::get(camp, id, "breed") != "off" && !hives.is_empty() {
            plan_breeding(camp, w, board, &claim, id, station, hives.len());
        }
    }
    if any_hive {
        camp.rt.apiary_no_hive_notified = false;
    } else if known_empty && !camp.rt.apiary_no_hive_notified {
        camp.rt.notices.push(line!("message.foundry_settlements.mobs_apiary_no_hive", "No beehive"));
        camp.rt.apiary_no_hive_notified = true;
    }
}

fn bees_near(w: &dyn World, claim: &Claim, around: Pos) -> Vec<Creature> {
    w.creatures(around, SCAN_RADIUS).into_iter().filter(|c| c.kind == BEE && claim.holds(block_of(c.pos))).collect()
}

fn may_feed(w: &dyn World, bee: &Creature) -> bool {
    bee.can_breed && !bee.baby && !bee.downed && !bee.corpse && w.ready_to_breed(bee.handle)
}

fn within(a: Vec3, b: Vec3, range: f64) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() <= range * range
}

fn plan_breeding(camp: &Camp, w: &dyn World, board: &mut Vec<Job>, claim: &Claim, hut: u32, station: Pos, hives: usize) {
    let bees = bees_near(w, claim, station);
    if bees.len() >= hives * 3 {
        return;
    }
    let Some(food) = FLOWERS.iter().find(|f| camp.stock(w, f) >= 2) else { return };
    let ready: Vec<_> = bees.iter().filter(|b| may_feed(w, b)).collect();
    let pair = ready.iter().enumerate().find_map(|(n, a)| ready[n + 1..].iter().find(|b| within(a.pos, b.pos, PAIR_RANGE)).map(|b| (*a, *b)));
    let Some((a, b)) = pair else { return };
    board.push(Job {
        key: JobKey::Breed { zone: hut, kind: BEE.to_owned() },
        at: block_of(std::array::from_fn(|i| (a.pos[i] + b.pos[i]) / 2.0)),
        urgent: false,
        detail: Detail::Breed { food: (*food).to_owned(), pair: [a.handle, b.handle] },
    });
}

pub(crate) fn feed_stage(at: Pos, food: &str, pair: [u64; 2]) -> Stage {
    Stage::timed(at, Action::BreedBees { pair, food: food.to_owned() }, FEED_TICKS)
}

/// Feeds both bees in one go, so no flower is used unless the two can breed.
fn feed(camp: &mut Camp, i: usize, w: &mut dyn World, pair: [u64; 2], food: &str) -> Result<bool, Reason> {
    let id = camp.colonists[i].id;
    if w.cargo(id).get(food).copied().unwrap_or(0) < 2 {
        return Err(Reason::WaitingFor(food.to_owned()));
    }
    let missed = || Reason::Refused("bees out of reach".into());
    let here = w.colonist_pos(id).ok_or(Reason::Unloaded)?;
    let bees = bees_near(w, &Claim::of(camp), block_of(here));
    let found = pair.map(|handle| bees.iter().find(|b| b.handle == handle && may_feed(w, b)));
    let [Some(a), Some(b)] = found else { return Err(missed()) };
    if !within(a.pos, b.pos, PAIR_RANGE) || !within(here, a.pos, FEED_REACH) || !within(here, b.pos, FEED_REACH) {
        return Err(missed());
    }
    for handle in pair {
        w.interact(id, handle, food)?;
    }
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let (JobKey::HiveHarvest { pos }, Detail::HiveHarvest { tool }) = (&job.key, &job.detail) else {
        return Err(Reason::Refused("not a hive harvest".into()));
    };
    if tool == SHEARS {
        camp.fetch_tool(i, w, ToolKind::Shears, cargo, stages, reserved)?;
    } else {
        camp.fetch(w, tool, 1, job.at, cargo, stages, reserved)?;
    }
    stages.push(Stage::timed(*pos, Action::HiveHarvest { pos: *pos, tool: tool.clone() }, HARVEST_TICKS));
    Ok(())
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    match action {
        Action::BreedBees { pair, food } => feed(camp, i, w, *pair, food),
        Action::HiveHarvest { pos, tool } => harvest(camp, i, w, *pos, tool, now),
        _ => Ok(true),
    }
}

fn harvest(camp: &mut Camp, i: usize, w: &mut dyn World, pos: Pos, tool: &str, now: u64) -> Result<bool, Reason> {
    if !Claim::of(camp).holds(pos) || w.property(pos, "honey_level").as_deref() != Some(FULL_HONEY) {
        return Ok(true);
    }
    let id = camp.colonists[i].id;
    let Some(block) = w.block_id(pos) else {
        return Err(Reason::Unloaded);
    };
    // The tool is paid for first, so emptying the hive can't lose the honey.
    let shears = tool == SHEARS;
    if shears {
        w.wear_tool(id, SHEARS, 1)?;
    } else {
        w.consume(id, BOTTLE)?;
    }
    // Writing the state directly harvests without angering the bees.
    if !w.restore_block(pos, &block, &[("honey_level".to_owned(), "0".to_owned())]) {
        if !shears {
            w.give(id, BOTTLE, None)?;
        }
        return Err(Reason::Refused("hive could not be emptied".into()));
    }
    if shears {
        for _ in 0..3 {
            w.give(id, "minecraft:honeycomb", None)?;
        }
    } else {
        w.give(id, "minecraft:honey_bottle", None)?;
    }
    camp.gain(i, Work::Ranch, XP_HARVEST, now);
    Ok(true)
}

pub(crate) fn permitted(camp: &Camp, _c: &Colonist, job: &Job) -> bool {
    let JobKey::HiveHarvest { pos } = job.key else { return false };
    camp.rt.apiary_hives.iter().any(|(id, hives)| modules::enabled(camp, *id) && hives.contains(&pos))
}

pub(crate) fn describe(_job: &Job) -> Line {
    line!("job.foundry_settlements.hive_harvest", "Harvest a beehive")
}

pub fn max_hives(level: u8) -> usize {
    usize::from(level).min(6)
}
