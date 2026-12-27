//! The fabrication bench (BN1): the camp's orders for prosthetics, bionics and advanced medicine, and the
//! smith's job that makes one at a bench from stockpile materials.
//!
//! The orders are the camp's, not one bench's: any bench in the camp's reach works them, so a bench
//! that is broken or moved loses nothing. An order is worked when its research is done, a smith is
//! skilled enough and the stockpile holds the materials; the others wait without blocking it.

use super::bionics::{self, Def};
use super::body::{ADVANCED_MEDICINE, HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
use super::revival;
use super::tonics::{BRIMLEAF, CALMING_HERB};
use super::camp::{Camp, STORE_RETRY, TaskKind, block_of};
use super::mobs::constructs;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::{Counts, Face, Line, Pos, Reason, Recipe, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Different items on order at once.
pub const MAX_BILLS: usize = 15;
/// Pieces one order holds at most.
pub const MAX_COUNT: u32 = 16;
/// Bench ticks of one second of a recipe's work.
pub const TICKS_PER_SEC: u32 = 20;

/// The research node that unlocks advanced medicine.
pub const ADVANCED_MEDICINE_RESEARCH: &str = "foundry/advanced_medicine";

/// What the bench can make: a body part (`bionics::DEFS`) or a medicine.
#[derive(Clone, Copy, Debug)]
pub struct Product {
    pub id: &'static str,
    pub ingredients: &'static [(&'static str, u32)],
    pub work_secs: u32,
    pub skill: u32,
    /// Empty: no research needed.
    pub research: &'static str,
    /// An optional mod's block that must be installed.
    pub requires: Option<&'static str>,
    pub craftable: bool,
    /// A second recipe for an item: orders go by `id`, the bench hands out this.
    pub makes: Option<&'static str>,
    /// Pieces of its item one run gives.
    pub count: u32,
    /// What else comes out: the parts of a dismantled husk.
    pub also: &'static [(&'static str, u32)],
}

impl Product {
    /// The item the bench hands out.
    pub fn item(&self) -> &'static str {
        self.makes.unwrap_or(self.id)
    }

    /// Whether it takes its `id` apart instead of making something.
    pub fn dismantles(&self) -> bool {
        !self.also.is_empty()
    }

    /// The item that stands for it in a list.
    pub fn shown(&self) -> &'static str {
        if self.dismantles() { self.id } else { self.item() }
    }
}

impl From<&Def> for Product {
    fn from(d: &Def) -> Product {
        Product { id: d.id, ingredients: d.ingredients, work_secs: d.work_secs, skill: d.skill, research: d.research, requires: None, craftable: d.is_craftable(), makes: None, count: 1, also: &[] }
    }
}

const MEDICINES: [Product; 2] = [Product {
    id: ADVANCED_MEDICINE,
    ingredients: &[(INDUSTRIAL_MEDICINE, 2), ("foundry_settlements:plasteel", 1)],
    work_secs: 240,
    skill: 8,
    research: ADVANCED_MEDICINE_RESEARCH,
    requires: None,
    craftable: true,
    makes: None,
    count: 1,
    also: &[],
}, super::alchemy::MEDICINE];

/// Industrial medicine without Blood Magic, and revival serum (only with its rule on).
const LATE: [Product; 2] = [
    Product {
        id: INDUSTRIAL_MEDICINE,
        ingredients: &[(HERBAL_MEDICINE, 1), ("foundry_settlements:cloth_bolt", 1), ("minecraft:glowstone_dust", 1)],
        work_secs: 60,
        skill: 4,
        research: "foundry/medicine",
        requires: None,
        craftable: true,
        makes: None,
        count: 1,
        also: &[],
    },
    Product {
        id: revival::SERUM_ITEM,
        ingredients: revival::SYNTHESIS_INGREDIENTS,
        work_secs: revival::SYNTHESIS_WORK_SECS,
        skill: revival::SYNTHESIS_SKILL,
        research: revival::RESEARCH,
        requires: None,
        craftable: true,
        makes: None,
        count: 1,
        also: &[],
    },
];

pub const SILVER_TILE: &str = "foundry_settlements:silver_tile";
pub const SILVER_CHAIR: &str = "foundry_settlements:silver_chair";
pub const SILVER_DINING_TABLE: &str = "foundry_settlements:silver_dining_table";

/// Building pieces and furniture too costly for a crafting grid.
const BUILDING: [Product; 3] = [
    silver(SILVER_TILE, &[(super::silver::SILVER, 70)], 40),
    silver(SILVER_CHAIR, &[(super::silver::SILVER, 40)], 40),
    silver(SILVER_DINING_TABLE, &[(super::silver::SILVER, 30)], 30),
];

const fn silver(id: &'static str, ingredients: &'static [(&'static str, u32)], work_secs: u32) -> Product {
    Product { id, ingredients, work_secs, skill: 0, research: "", requires: None, craftable: true, makes: None, count: 1, also: &[] }
}

/// MECHS: shock charges, and the constructs' husks taken apart.
const CLOCKWORK: [Product; 6] = [
    Product {
        id: constructs::SHOCK_CHARGE,
        ingredients: &[("minecraft:copper_ingot", 2), ("minecraft:redstone", 4), ("minecraft:gunpowder", 1), ("minecraft:iron_ingot", 1)],
        work_secs: 30,
        skill: 3,
        research: "foundry/metallurgy",
        requires: None,
        craftable: true,
        makes: None,
        count: 2,
        also: &[],
    },
    Product {
        id: "foundry_settlements:clockwork_shock_charge",
        ingredients: &[(constructs::COMPONENT, 1), ("minecraft:copper_ingot", 2), ("minecraft:redstone", 2)],
        work_secs: 30,
        skill: 3,
        research: "foundry/metallurgy",
        requires: None,
        craftable: true,
        makes: Some(constructs::SHOCK_CHARGE),
        count: 6,
        also: &[],
    },
    husk("foundry_settlements:blade_stalker_husk", &[("foundry_settlements:blade_stalker_husk", 1)], 30, 3, &[("minecraft:redstone", 2)]),
    husk("foundry_settlements:arc_marksman_husk", &[("foundry_settlements:arc_marksman_husk", 1)], 30, 3, &[(constructs::COMPONENT, 1)]),
    husk("foundry_settlements:siege_bombard_husk", &[("foundry_settlements:siege_bombard_husk", 1)], 45, 5, &[(constructs::COMPONENT, 1), ("minecraft:redstone", 4)]),
    husk("foundry_settlements:dreadnought_golem_husk", &[("foundry_settlements:dreadnought_golem_husk", 1)], 90, 10, &[(constructs::COMPONENT, 3), ("minecraft:redstone", 4)]),
];

const fn husk(id: &'static str, itself: &'static [(&'static str, u32)], work_secs: u32, steel: u32, also: &'static [(&'static str, u32)]) -> Product {
    Product { id, ingredients: itself, work_secs, skill: 0, research: "", requires: None, craftable: true, makes: Some("foundry_settlements:steel"), count: steel, also }
}

/// DRUGS1: the draughts that need more than a kitchen.
const TONICS: [Product; 4] = [
    tonic("foundry_settlements:glimmer_dust", &[(BRIMLEAF, 6), ("minecraft:redstone", 2)], 40, 4, "foundry/medicine"),
    tonic("foundry_settlements:spark_tonic", &[(BRIMLEAF, 2), ("minecraft:glowstone_dust", 2), ("minecraft:sugar", 2)], 40, 4, "foundry/medicine"),
    tonic("foundry_settlements:vigor_draught", &[("foundry_settlements:glimmer_dust", 1), ("foundry_settlements:spark_tonic", 1), (HERBAL_MEDICINE, 1)], 60, 6, ADVANCED_MEDICINE_RESEARCH),
    tonic("foundry_settlements:feverbane", &[(CALMING_HERB, 3), (HERBAL_MEDICINE, 1), ("minecraft:glowstone_dust", 1)], 40, 4, "foundry/medicine"),
];

const fn tonic(id: &'static str, ingredients: &'static [(&'static str, u32)], work_secs: u32, skill: u32, research: &'static str) -> Product {
    Product { id, ingredients, work_secs, skill, research, requires: None, craftable: true, makes: None, count: 1, also: &[] }
}

/// GEAR: the combat devices a smith can make.
const DEVICES: [Product; 2] = [
    Product {
        id: "foundry_settlements:ward_belt",
        ingredients: &[("foundry_settlements:plasteel", 2), ("minecraft:amethyst_shard", 4), ("minecraft:redstone", 8), ("minecraft:leather", 2)],
        work_secs: 180,
        skill: 5,
        research: "foundry/metallurgy",
        requires: None,
        craftable: true,
        makes: None,
        count: 1,
        also: &[],
    },
    Product {
        id: "foundry_settlements:smoke_satchel",
        ingredients: &[("minecraft:leather", 1), ("minecraft:gunpowder", 2), ("minecraft:charcoal", 2)],
        work_secs: 40,
        skill: 2,
        research: "",
        requires: None,
        craftable: true,
        makes: None,
        count: 1,
        also: &[],
    },
];

/// Every product; `Click::Fabricate` indexes this order (body parts first, so only append).
pub fn products() -> impl Iterator<Item = Product> {
    bionics::DEFS.iter().map(Product::from).chain(MEDICINES).chain(BUILDING).chain(LATE).chain(TONICS).chain(DEVICES).chain(CLOCKWORK)
}

/// The product behind an item id.
pub fn product(id: &str) -> Option<Product> {
    products().find(|p| p.id == id)
}

/// A product by its id or its short name (`advanced_medicine`).
pub fn find(name: &str) -> Option<Product> {
    let name = name.to_ascii_lowercase();
    products().find(|p| p.id == name || super::short(p.id) == name)
}

/// One item on order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bill {
    pub id: u32,
    pub item: String,
    /// Pieces still to make.
    pub left: u32,
}

/// The camp's fabrication orders.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Orders {
    pub bills: Vec<Bill>,
    pub next: u32,
}

impl Orders {
    pub fn is_empty(&self) -> bool {
        self.bills.is_empty()
    }

    /// Pieces of `item` on order.
    pub fn queued(&self, item: &str) -> u32 {
        self.bills.iter().filter(|b| b.item == item).map(|b| b.left).sum()
    }

    /// Pieces on order altogether.
    pub fn total(&self) -> u32 {
        self.bills.iter().map(|b| b.left).sum()
    }
}

/// Why an order was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not something the bench makes.
    Unknown,
    /// The research node (id) is not done.
    NeedsResearch(&'static str),
    /// The order is at its limit.
    Full,
    /// A relic part: nobody can make it.
    NotCraftable,
    /// The brew's optional mod is not installed.
    NeedsBloodMagic,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Refusal::Unknown => line!("fabrication.foundry_settlements.unknown", "The fabrication bench doesn't make that."),
            Refusal::NeedsResearch(id) => needs_research(id),
            Refusal::NotCraftable => line!("fabrication.foundry_settlements.not_craftable", "Nobody can make that; traders sometimes sell it."),
            Refusal::NeedsBloodMagic => line!("fabrication.foundry_settlements.needs_blood_magic", "Needs the Blood Magic mod for blank slates"),
            Refusal::Full => line!("fabrication.foundry_settlements.full", "That order is full (%s pieces).", MAX_COUNT),
        }
    }
}

fn needs_research(id: &str) -> Line {
    line!("screen.foundry_settlements.needs_topic", "Needs the %s research first", super::research_text::node_by_id(id))
}

/// The recipe a definition is crafted with.
pub fn recipe(def: &Product) -> Recipe {
    Recipe { inputs: def.ingredients.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(), output: def.item().to_owned(), count: def.count, execution: None }
}

/// Hands the worker what else `runs` runs give; it goes to storage with the rest of the cargo.
pub(super) fn hand_parts(w: &mut dyn World, worker: super::ColonistId, def: &Product, runs: u32) {
    for (item, n) in def.also {
        for _ in 0..n * runs {
            if let Err(why) = w.give(worker, item, None) {
                log::warn!("foundry: a dismantled {} gave no {item}: {why:?}", def.id);
            }
        }
    }
}

/// The first material `stock` is short of for one piece.
pub fn missing(def: &Product, stock: &Counts) -> Option<&'static str> {
    def.ingredients.iter().find(|(i, n)| stock.get(*i).copied().unwrap_or(0) < *n).map(|(i, _)| *i)
}

impl Camp {
    /// Whether the camp's research allows the recipe.
    pub fn may_fabricate(&self, def: impl Into<Product>) -> Result<(), Refusal> {
        let def = def.into();
        if !def.craftable || def.id == revival::SERUM_ITEM && !self.rt.rules.revival_serum_craftable {
            return Err(Refusal::NotCraftable);
        }
        if def.requires.is_some_and(|block| !self.rt.mods.iter().any(|m| m == block)) {
            return Err(Refusal::NeedsBloodMagic);
        }
        if def.research.is_empty() || self.research.has(def.research) { Ok(()) } else { Err(Refusal::NeedsResearch(def.research)) }
    }

    /// Puts `count` more of `item` (an id or short name) on order; answers how many are on order now.
    pub fn order_part(&mut self, item: &str, count: u32) -> Result<u32, Refusal> {
        let def = find(item).ok_or(Refusal::Unknown)?;
        self.may_fabricate(def)?;
        let count = count.max(1);
        if let Some(b) = self.fabrication.bills.iter_mut().find(|b| b.item == def.id) {
            if b.left >= MAX_COUNT {
                return Err(Refusal::Full);
            }
            b.left = b.left.saturating_add(count).min(MAX_COUNT);
            return Ok(b.left);
        }
        if self.fabrication.bills.len() >= MAX_BILLS {
            return Err(Refusal::Full);
        }
        self.fabrication.next += 1;
        let left = count.min(MAX_COUNT);
        self.fabrication.bills.push(Bill { id: self.fabrication.next, item: def.id.to_owned(), left });
        Ok(left)
    }

    /// Takes `count` of `item` off the order; answers how many are still on order.
    pub fn unorder_part(&mut self, item: &str, count: u32) -> u32 {
        let Some(def) = find(item) else { return 0 };
        if let Some(b) = self.fabrication.bills.iter_mut().find(|b| b.item == def.id) {
            b.left = b.left.saturating_sub(count);
        }
        self.fabrication.bills.retain(|b| b.left > 0);
        self.fabrication.queued(def.id)
    }

    /// The highest Smith skill among the colonists who do smithing.
    pub fn best_fabricator(&self) -> Option<u32> {
        self.colonists
            .iter()
            .filter(|c| c.prisoner.is_none() && (c.hired == Some(Work::Smith) || c.priorities.get(Work::Smith).is_some()))
            .map(|c| c.skill(Work::Smith))
            .max()
    }

    /// The cell colonist `i` works at `bench` from; none free (or reached): there is no room.
    pub(crate) fn stand_at_bench(&self, w: &dyn World, i: usize, bench: Pos) -> Result<Pos, Reason> {
        let id = self.colonists[i].id;
        let from = w.colonist_pos(id).map_or(bench, block_of);
        super::work::bench_spot(w, bench, from, &|p| self.rt.no_path.contains_key(&(id, p))).ok_or(Reason::NoBenchRoom)
    }

    /// Whether no side of the bench can be worked from.
    pub(crate) fn bench_walled(&self, w: &dyn World, bench: Pos) -> bool {
        self.rt.bench_unreachable.contains_key(&bench) || super::work::bench_spot(w, bench, bench, &|_| false).is_none()
    }

    /// Set when every fabrication bench the camp has lacks room to work at it.
    pub fn bench_room_gap(&self) -> Option<Line> {
        let none_free = !self.rt.benches.is_empty() && self.rt.benches.iter().all(|b| self.rt.walled_benches.contains(b));
        none_free.then(|| Reason::NoBenchRoom.line())
    }

    /// A walk to the work cell failed: the task goes on from another side of the bench, cargo and all.
    /// `false`: no side is left (the bench is left alone for a while).
    pub(crate) fn try_other_side(&mut self, i: usize, w: &dyn World, spot: Pos, now: u64) -> bool {
        let id = self.colonists[i].id;
        let Some(bench) = self.colonists[i].task.as_ref().and_then(|t| t.bench) else { return false };
        self.rt.no_path.insert((id, spot), now + STORE_RETRY);
        let Ok(next) = self.stand_at_bench(w, i, bench) else {
            self.rt.bench_unreachable.insert(bench, now + STORE_RETRY);
            return false;
        };
        if let Some(task) = self.colonists[i].task.as_mut() {
            for s in task.stages.iter_mut().filter(|s| s.at == spot && s.action.at_bench()) {
                s.at = next;
            }
            task.best = f64::INFINITY;
            task.since = now;
        }
        true
    }

    /// Why nothing happens to an order of `def` just now, with what `stock` holds (`None`: it can be made).
    pub fn fabrication_gap(&self, def: impl Into<Product>, stock: &Counts) -> Option<Line> {
        let def = def.into();
        if let Err(e) = self.may_fabricate(def) {
            return Some(e.line());
        }
        if self.rt.benches.is_empty() {
            return Some(line!("fabrication.foundry_settlements.no_bench", "No bench near the town hall"));
        }
        if let Some(line) = self.bench_room_gap() {
            return Some(line);
        }
        if self.best_fabricator().is_none_or(|s| s < def.skill) {
            return Some(line!("fabrication.foundry_settlements.no_smith", "Needs a smith with skill %s", def.skill));
        }
        missing(&def, stock).map(|i| Reason::WaitingFor(i.to_owned()).line())
    }

    /// Jade over a fabrication bench: the pieces on order and what is being made there.
    pub fn bench_jade(&self, pos: Pos) -> Vec<Line> {
        if !self.rt.benches.contains(&pos) {
            return Vec::new();
        }
        let mut lines = vec![line!("fabrication.foundry_settlements.on_order", "Pieces on order: %s", self.fabrication.total())];
        if self.rt.walled_benches.contains(&pos) {
            lines.push(Reason::NoBenchRoom.line());
        }
        let worker = self.rt.claims.get(&JobKey::Fabricate { bench: pos }).and_then(|c| self.colonists.iter().find(|x| x.id == *c));
        if let Some(c) = worker {
            lines.push(line!("fabrication.foundry_settlements.worked_by", "%s is working here", c.name.clone()));
        }
        lines
    }

    /// Pieces of order `bill` colonists are making right now.
    fn being_made(&self, bill: u32) -> u32 {
        let n = self
            .colonists
            .iter()
            .filter_map(|c| c.task.as_ref())
            .filter(|t| t.stages.iter().any(|s| matches!(s.action, Action::Fabricate { bill: b, .. } if b == bill)))
            .count();
        n as u32
    }

    /// One job per free bench, each for a piece that can be made now.
    pub(crate) fn plan_fabricate(&mut self, w: &dyn World, stock: &Counts, board: &mut Vec<Job>) {
        let now = w.time();
        self.rt.bench_unreachable.retain(|_, until| *until > now);
        self.rt.walled_benches = self.rt.benches.iter().copied().filter(|b| self.bench_walled(w, *b)).collect();
        if self.rt.benches.is_empty() || self.fabrication.is_empty() {
            return;
        }
        let Some(skill) = self.best_fabricator() else { return };
        // The materials the pieces already planned in this pass will take.
        let mut left_over = stock.clone();
        let mut pieces: Vec<(u32, Product)> = Vec::new();
        for b in &self.fabrication.bills {
            let Some(def) = product(&b.item) else { continue };
            if self.may_fabricate(def).is_err() || skill < def.skill {
                continue;
            }
            for _ in self.being_made(b.id)..b.left {
                if pieces.len() >= self.rt.benches.len() || missing(&def, &left_over).is_some() {
                    break;
                }
                for (item, n) in def.ingredients {
                    if let Some(have) = left_over.get_mut(*item) {
                        *have = have.saturating_sub(*n);
                    }
                }
                pieces.push((b.id, def));
            }
        }
        // A bench without room, or lately failed at, must not take the piece another one can make.
        let free = self.rt.benches.iter().filter(|p| {
            let key = JobKey::Fabricate { bench: **p };
            !self.rt.walled_benches.contains(p) && !self.colonists.iter().any(|c| c.task.as_ref().is_some_and(|t| t.bench == Some(**p))) && !self.rt.claims.contains_key(&key) && !self.rt.backoff.contains_key(&key)
        });
        for (&bench, (bill, def)) in free.zip(pieces) {
            board.push(Job { key: JobKey::Fabricate { bench }, at: bench, urgent: false, detail: Detail::Fabricate { bill, item: def.id.to_owned() } });
        }
    }

    /// Stages: fetch the materials, work at the bench, store the piece.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stage_fabricate(
        &mut self,
        i: usize,
        bill: u32,
        bench: Pos,
        w: &dyn World,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        let withdrawn = || Reason::Refused("order withdrawn".into());
        let def = self.fabrication.bills.iter().find(|b| b.id == bill).and_then(|b| product(&b.item)).ok_or_else(withdrawn)?;
        // Before anything is fetched: with no room there is nothing to carry back and forth.
        let spot = self.stand_at_bench(w, i, bench)?;
        for (item, n) in def.ingredients {
            self.fetch(w, item, *n, bench, cargo, stages, reserved)?;
        }
        let dest = self.product_store(w, self.colonists[i].id, def.item(), bench).ok_or(Reason::NoStorageSpace)?;
        let made = recipe(&def);
        let ticks = w.material_data().work_ticks(&made.inputs, def.work_secs * TICKS_PER_SEC);
        stages.push(Stage::timed(spot, Action::Fabricate { bill, recipe: made }, self.workstation_ticks(bench, ticks)));
        stages.push(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: def.item().to_owned(), count: def.count }));
        Ok(())
    }

    /// The work at the bench is done: the materials become the piece and the order counts it off. The
    /// order withdrawn or the research lost meanwhile: nothing is used up.
    pub(crate) fn do_fabricate(&mut self, i: usize, w: &mut dyn World, bill: u32, recipe: &Recipe) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        let open = self.fabrication.bills.iter().find(|b| b.id == bill && b.left > 0).and_then(|b| product(&b.item)).filter(|d| d.item() == recipe.output);
        let Some(def) = open.filter(|d| self.may_fabricate(*d).is_ok()) else { return Err(Reason::Refused("order withdrawn".into())) };
        if !matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Fabricate { .. }))) {
            return Err(Reason::Refused("order withdrawn".into()));
        }
        let cargo = w.cargo(id);
        if let Some((item, _)) = recipe.inputs.iter().find(|(item, n)| cargo.get(item).copied().unwrap_or(0) < *n) {
            return Err(Reason::WaitingFor(item.clone()));
        }
        w.craft(id, recipe)?;
        hand_parts(w, id, &def, 1);
        self.unorder_part(def.id, 1);
        Ok(true)
    }
}
