//! #347: what each colonist keeps in its pack (per work type and per colonist) and restocking to match.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::body::{ADVANCED_MEDICINE, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
use super::camp::{Camp, Task, TaskKind, block_of};
use super::food::PACK_MEALS;
use super::medicine_pack::{DOCTOR_PACK, TRAVEL_PACK, is_pack_medicine};
use super::{ColonistId, Counts, Slot, ToolKind, Work, World, gear_rank};

pub const TORCH: &str = "minecraft:torch";
const TORCH_STACK: u32 = 64;
const MAX_MEALS: u8 = 8;
const MAX_MEDICINE: u8 = 5;
const MAX_TORCH_STACKS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loadout {
    pub meals: u8,
    pub medicine: u8,
    pub torch_stacks: u8,
    /// Fetch the work tool when it has none.
    pub tool: bool,
}

impl Loadout {
    pub fn built_in(work: Option<Work>) -> Loadout {
        Loadout {
            meals: PACK_MEALS as u8,
            medicine: if work == Some(Work::Doctor) {
                DOCTOR_PACK
            } else {
                TRAVEL_PACK
            } as u8,
            torch_stacks: if work == Some(Work::Mine) { 2 } else { 0 },
            tool: work.and_then(work_tool).is_some(),
        }
    }
}

/// The player's rules; anything not listed follows the built-in default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loadouts {
    /// For colonists with no work type.
    #[serde(default)]
    pub general: Option<Loadout>,
    #[serde(default)]
    pub work: BTreeMap<Work, Loadout>,
    /// By colonist id.
    #[serde(default)]
    pub own: BTreeMap<u32, Loadout>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadoutAct {
    Meals,
    Medicine,
    Torches,
    Tool,
    /// Makes this colonist's rule the default of its work type.
    SaveDefault,
    /// Drops the colonist's own rule.
    Reset,
    /// Puts the work type's default back to the built-in one.
    ResetDefault,
}

pub fn work_tool(work: Work) -> Option<ToolKind> {
    match work {
        Work::Mine => Some(ToolKind::Pickaxe),
        Work::Lumber => Some(ToolKind::Axe),
        Work::Farm => Some(ToolKind::Hoe),
        Work::Ranch => Some(ToolKind::Shears),
        Work::Fish => Some(ToolKind::Rod),
        _ => None,
    }
}

fn step(value: u8, max: u8, back: bool) -> u8 {
    let n = u16::from(max) + 1;
    ((u16::from(value) + if back { n - 1 } else { 1 }) % n) as u8
}

impl Camp {
    pub fn loadout_work(&self, i: usize) -> Option<Work> {
        if self.pack_doctor(i) {
            Some(Work::Doctor)
        } else {
            self.colonists[i].hired
        }
    }

    pub fn default_loadout(&self, work: Option<Work>) -> Loadout {
        let saved = match work {
            Some(work) => self.loadouts.work.get(&work).copied(),
            None => self.loadouts.general,
        };
        saved.unwrap_or_else(|| Loadout::built_in(work))
    }

    pub fn loadout_of(&self, i: usize) -> Loadout {
        self.loadouts
            .own
            .get(&self.colonists[i].id.0)
            .copied()
            .unwrap_or_else(|| self.default_loadout(self.loadout_work(i)))
    }

    fn explicit_loadout(&self, i: usize) -> bool {
        let saved = match self.loadout_work(i) {
            Some(work) => self.loadouts.work.contains_key(&work),
            None => self.loadouts.general.is_some(),
        };
        saved || self.loadouts.own.contains_key(&self.colonists[i].id.0)
    }

    pub fn edit_loadout(&mut self, id: ColonistId, act: LoadoutAct, back: bool) -> bool {
        let Some(i) = self.index(id) else {
            return false;
        };
        let work = self.loadout_work(i);
        let mut rule = self.loadout_of(i);
        match act {
            LoadoutAct::Meals => rule.meals = step(rule.meals, MAX_MEALS, back),
            LoadoutAct::Medicine => rule.medicine = step(rule.medicine, MAX_MEDICINE, back),
            LoadoutAct::Torches => {
                rule.torch_stacks = step(rule.torch_stacks, MAX_TORCH_STACKS, back)
            }
            LoadoutAct::Tool => rule.tool = !rule.tool,
            LoadoutAct::SaveDefault => {
                match work {
                    Some(work) => {
                        self.loadouts.work.insert(work, rule);
                    }
                    None => self.loadouts.general = Some(rule),
                }
                self.loadouts.own.remove(&id.0);
                return true;
            }
            LoadoutAct::Reset => {
                self.loadouts.own.remove(&id.0);
                return true;
            }
            LoadoutAct::ResetDefault => {
                match work {
                    Some(work) => {
                        self.loadouts.work.remove(&work);
                    }
                    None => self.loadouts.general = None,
                }
                return true;
            }
        }
        self.loadouts.own.insert(id.0, rule);
        true
    }

    /// Takes everything the loadout keeps out of what `i` would put away.
    pub(crate) fn keep_loadout(&self, i: usize, w: &dyn World, cargo: &mut Counts) {
        let rule = self.loadout_of(i);
        super::pack_food::keep_pack(cargo, u32::from(rule.meals));
        self.keep_pack_medicine(i, cargo);
        self.keep_tonics(i, w, cargo);
        if let Some(n) = cargo.get_mut(TORCH) {
            *n = n.saturating_sub(u32::from(rule.torch_stacks) * TORCH_STACK);
        }
        cargo.retain(|_, n| *n > 0);
    }

    /// A task that fetches what colonist `i`'s pack lacks of its tool, medicine or torches.
    pub(crate) fn plan_loadout_restock(
        &mut self,
        i: usize,
        w: &dyn World,
        now: u64,
    ) -> Option<Task> {
        let c = &self.colonists[i];
        if c.prisoner.is_some() || c.child_until.is_some() {
            return None;
        }
        let id = c.id;
        if w.cargo_free_slots(id) == 0 {
            return None;
        }
        let rule = self.loadout_of(i);
        let cargo = w.cargo(id);
        let here = w.colonist_pos(id).map(block_of)?;
        let mut wanted: Vec<(Box<dyn Fn(&str) -> Option<u32>>, u32)> = Vec::new();
        if let Some(kind) = c.hired.and_then(work_tool).filter(|_| rule.tool) {
            let held = w
                .equipment(id)
                .get(&Slot::MainHand)
                .is_some_and(|h| kind.matches(h));
            if !held && !cargo.keys().any(|k| kind.matches(k)) {
                wanted.push((
                    Box::new(move |k: &str| kind.matches(k).then(|| gear_rank(k))),
                    1,
                ));
            }
        }
        // Without a rule of the player's, only doctors carry medicine at home.
        if self.pack_doctor(i) || self.explicit_loadout(i) {
            let carried: u32 = cargo
                .iter()
                .filter(|(k, _)| is_pack_medicine(k))
                .map(|(_, n)| *n)
                .sum();
            let short = u32::from(rule.medicine).saturating_sub(carried);
            if short > 0 {
                let rank = |k: &str| {
                    [ADVANCED_MEDICINE, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE]
                        .iter()
                        .position(|m| *m == k)
                        .map(|p| p as u32)
                };
                wanted.push((Box::new(rank), short));
            }
        }
        // Only when a whole stack is missing, so one placed torch does not send it back.
        let torches = cargo.get(TORCH).copied().unwrap_or(0);
        if torches + TORCH_STACK <= u32::from(rule.torch_stacks) * TORCH_STACK {
            wanted.push((Box::new(|k: &str| (k == TORCH).then_some(0)), TORCH_STACK));
        }
        for (rank, want) in wanted {
            let from = self.supply_containers(w);
            let Some((src, item, _)) = self.source_ranked_in(w, from, here, |_, k| rank(k)) else {
                continue;
            };
            let count = self.available(w, src, &item).min(want);
            let stage = self.supply_take_stage(w, src, item.clone(), count);
            self.reserve(src, &item, count);
            let task = Task::new(TaskKind::Gear, vec![stage], vec![(src, item, count)], now);
            return super::infest::hive_free(self, i, task);
        }
        None
    }
}
