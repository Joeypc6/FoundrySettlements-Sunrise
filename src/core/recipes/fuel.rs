//! #706: what colonists burn, and the fuel a craft order holds for its furnace steps.

use std::collections::BTreeMap;

use super::jobs::{CraftError, CraftStep, StepKind};
use super::machines::{MachineRow, Machines};
use super::run::MachineBatch;
use crate::core::animals::volatile_oil::{self, VOLATILE_OIL};
use crate::core::camp::Camp;
use crate::core::work::is_log;
use crate::core::{Counts, Pos, World};

pub(crate) const EMPTY_BUCKET: &str = "minecraft:bucket";
pub(crate) const LAVA_BUCKET: &str = "minecraft:lava_bucket";
/// The most of one item a fuel slot takes.
const SLOT: u64 = 64;

/// The burn times of the game's own fuels, for a world that cannot be asked.
pub fn vanilla_burn_ticks(item: &str) -> Option<u32> {
    let path = item.strip_prefix("minecraft:").unwrap_or("");
    Some(match path {
        "coal" | "charcoal" => 1600,
        "coal_block" => 16000,
        "lava_bucket" => 20000,
        "blaze_rod" => 2400,
        "dried_kelp_block" => 4000,
        "crimson_planks" | "warped_planks" => return None,
        _ if is_log(item) || path.ends_with("_planks") => 300,
        _ if item == VOLATILE_OIL => volatile_oil::burn_ticks(),
        _ => return None,
    })
}

/// Which fuel is burnt first; `None` for what the colony does not burn.
fn rank(item: &str, burn: u32) -> Option<u8> {
    Some(match item {
        "minecraft:coal" => 0,
        "minecraft:charcoal" => 1,
        _ if is_log(item) => 2,
        _ if item.ends_with("_planks") => 3,
        VOLATILE_OIL => 4,
        "minecraft:blaze_rod" => 6,
        "minecraft:dried_kelp_block" => 7,
        "minecraft:coal_block" => 8,
        LAVA_BUCKET => 9,
        // A mod's own fuel burns at least as long as coal; wooden goods burn far shorter.
        _ if !item.starts_with("minecraft:") && burn >= 1600 => 5,
        _ => return None,
    })
}

pub(crate) fn burns(w: &dyn World, item: &str) -> Option<u32> {
    w.burn_ticks(item)
        .filter(|&burn| burn > 0 && rank(item, burn).is_some())
}

/// The fuels among `items`, in the order they are burnt, each with its burn time.
fn fuels<'a>(w: &dyn World, items: impl Iterator<Item = &'a String>) -> Vec<(String, u32)> {
    let mut out: Vec<(u8, String, u32)> = items
        .filter_map(|item| {
            burns(w, item).and_then(|burn| Some((rank(item, burn)?, item.clone(), burn)))
        })
        .collect();
    out.sort();
    out.dedup();
    out.into_iter()
        .map(|(_, item, burn)| (item, burn))
        .collect()
}

/// The first fuel `have` holds enough of for the whole batch, and how many of it.
fn pick(
    row: &MachineRow,
    batch: &MachineBatch,
    fuels: &[(String, u32)],
    have: impl Fn(&str) -> u32,
) -> Option<(String, u32)> {
    // A fuel the batch also makes would be taken back out of the furnace as its result.
    let made = |item: &String| batch.outputs.iter().any(|(output, _)| output == item);
    fuels
        .iter()
        .filter(|(item, _)| !made(item))
        .find_map(|(item, burn)| {
            let n = batch.fuel_needed(row, *burn);
            let n = u32::try_from(n).ok().filter(|_| n <= SLOT)?;
            (have(item) >= n).then(|| (item.clone(), n))
        })
}

/// Chooses and holds the fuel of every furnace step: from `stock` less what the plan holds, then from
/// what can be gathered.
pub(super) fn plan_fuel(
    w: &dyn World,
    steps: &mut [CraftStep],
    held: &mut BTreeMap<String, u32>,
    wants: &mut BTreeMap<String, u32>,
    stock: &Counts,
    found: &BTreeMap<String, u32>,
) -> Result<(), CraftError> {
    let table = &w.machines();
    let fuels = fuels(w, stock.keys().chain(found.keys()));
    let of = |map: &BTreeMap<String, u32>, item: &str| map.get(item).copied().unwrap_or(0);
    for step in steps {
        let StepKind::Machine { batch, .. } = &mut step.kind else {
            continue;
        };
        let Some(row) = batch.planned_row(table).filter(|r| r.fuel.is_some()) else {
            continue;
        };
        let stored = |item: &str| {
            stock
                .get(item)
                .copied()
                .unwrap_or(0)
                .saturating_sub(of(held, item).saturating_sub(of(wants, item)))
        };
        let to_be_had = |item: &str| {
            stored(item).saturating_add(of(found, item).saturating_sub(of(wants, item)))
        };
        let Some((fuel, n)) =
            pick(row, batch, &fuels, &stored).or_else(|| pick(row, batch, &fuels, &to_be_had))
        else {
            let coal = u32::try_from(batch.fuel_needed(row, 1600)).unwrap_or(u32::MAX);
            return Err(CraftError::Missing(vec![(
                "minecraft:coal".to_owned(),
                coal,
            )]));
        };
        let gathered = n.saturating_sub(stored(&fuel));
        *held.entry(fuel.clone()).or_default() += n;
        if gathered > 0 {
            *wants.entry(fuel.clone()).or_default() += gathered;
        }
        match step.inputs.iter_mut().find(|(item, _)| *item == fuel) {
            Some(input) => input.1 += n,
            None => step.inputs.push((fuel.clone(), n)),
        }
        batch.fuel = Some((fuel, n));
    }
    Ok(())
}

impl Camp {
    /// What to fetch to fire `batch` in a machine of `row`: the fuel planned for it, else the first the
    /// stores have enough of.
    pub(crate) fn fuel_for(&self, w: &dyn World, row: &MachineRow, batch: &MachineBatch) -> Option<(String, u32)> {
        if let Some((fuel, n)) = &batch.fuel
            && u64::from(*n) >= batch.fuel_needed(row, burns(w, fuel).unwrap_or(0))
            && self.stock(w, fuel) >= *n
        {
            return Some((fuel.clone(), *n));
        }
        let stock = self.craft_stock(w);
        pick(row, batch, &fuels(w, stock.keys()), |item| {
            stock.get(item).copied().unwrap_or(0)
        })
    }

    /// The fuel lying in the machine at `at`, an old bucket included.
    pub(crate) fn fuel_inside(
        w: &dyn World,
        at: Pos,
        batch: &MachineBatch,
    ) -> Option<(String, u32)> {
        if let Some(slots) = w.furnace_slots(at) {
            return slots.fuel;
        }
        let table = w.machines();
        let slot = w.block(at).id().and_then(|id| table.row(id))?.fuel?;
        w.slot_contents(at, &[slot])?.into_iter().find(|(item, _)| {
            (burns(w, item).is_some() || item == EMPTY_BUCKET)
                && !batch.inputs.iter().any(|(i, _)| i == item)
        })
    }
}
