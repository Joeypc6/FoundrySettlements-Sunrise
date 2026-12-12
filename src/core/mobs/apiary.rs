use crate::core::camp::{Camp, Colonist, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{BlockView, Counts, Line, Pos, Reason, ToolKind, Work, World, manhattan, modules};
use crate::line;

const SCAN_RADIUS: i32 = 16;
const SCAN_HEIGHT: i32 = 4;
const SCAN_EVERY: u64 = 600;
const HARVEST_TICKS: u32 = 20;
const XP_HARVEST: u32 = 5;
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

fn scan(w: &dyn World, station: Pos, cap: usize) -> Vec<Pos> {
    let mut found = Vec::new();
    for dy in -SCAN_HEIGHT..=SCAN_HEIGHT {
        for dx in -SCAN_RADIUS..=SCAN_RADIUS {
            for dz in -SCAN_RADIUS..=SCAN_RADIUS {
                let p = [station[0] + dx, station[1] + dy, station[2] + dz];
                if is_hive(w, p) {
                    found.push(p);
                }
            }
        }
    }
    found.sort_by_key(|p| (manhattan(*p, station), *p));
    found.truncate(cap);
    found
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
    if camp.rt.apiary_scan_at.is_none_or(|t| now >= t + SCAN_EVERY || now < t) {
        camp.rt.apiary_scan_at = Some(now);
        camp.rt.apiary_hives = huts.iter().map(|&(id, station, tier)| (id, scan(w, station, max_hives(tier)))).collect();
    }
    let mut any_hive = false;
    let mut taken = Vec::new();
    for (id, station, _) in huts {
        let hives: Vec<Pos> = camp.rt.apiary_hives.get(&id).into_iter().flatten().copied().filter(|p| is_hive(w, *p)).collect();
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
            plan_breeding(camp, w, board, id, station, hives.len());
        }
    }
    if !any_hive && !camp.rt.apiary_no_hive_notified {
        camp.rt.notices.push(line!("message.foundry_settlements.mobs_apiary_no_hive", "No beehive"));
    }
    camp.rt.apiary_no_hive_notified = !any_hive;
}

fn plan_breeding(camp: &Camp, w: &dyn World, board: &mut Vec<Job>, hut: u32, station: Pos, hives: usize) {
    let bees: Vec<_> = w.creatures(station, SCAN_RADIUS).into_iter().filter(|c| c.kind == BEE).collect();
    if bees.len() >= hives * 3 {
        return;
    }
    let ready: Vec<_> = bees.iter().filter(|b| b.can_breed && !b.baby).take(2).collect();
    let Some(food) = FLOWERS.iter().find(|f| camp.stock(w, f) >= 2) else { return };
    let [a, b] = ready[..] else { return };
    board.push(Job {
        key: JobKey::Breed { zone: hut, kind: BEE.to_owned() },
        at: block_of(a.pos),
        urgent: false,
        detail: Detail::Breed { food: (*food).to_owned(), pair: [a.handle, b.handle] },
    });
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
    let Action::HiveHarvest { pos, tool } = action else {
        return Ok(true);
    };
    if w.property(*pos, "honey_level").as_deref() != Some(FULL_HONEY) {
        return Ok(true);
    }
    let id = camp.colonists[i].id;
    if w.cargo(id).get(tool).copied().unwrap_or(0) == 0 && !w.equipment(id).values().any(|item| item == tool) {
        return Err(Reason::WaitingFor(tool.clone()));
    }
    let Some(block) = w.block_id(*pos) else {
        return Err(Reason::Unloaded);
    };
    // Writing the state directly harvests without angering the bees.
    if !w.restore_block(*pos, &block, &[("honey_level".to_owned(), "0".to_owned())]) {
        return Err(Reason::Refused("hive could not be emptied".into()));
    }
    if tool == SHEARS {
        w.wear_tool(id, SHEARS, 1)?;
        for _ in 0..3 {
            w.give(id, "minecraft:honeycomb", None)?;
        }
    } else {
        w.consume(id, BOTTLE)?;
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
