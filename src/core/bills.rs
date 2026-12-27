//! #849: production bills, one list for the cook, smith, tailor, fabrication and craft benches.
//!
//! A bill says what to make, how often ([`BillMode`]), who may make it, from what, and where the product goes.
//! Bills of one bench are worked top to bottom. A "until you have N" bill is judged by [`BillStock`], a count
//! taken every few seconds on the settlement's own tick; no chest is read for it in between.
//! The older order lists (sewing, fabrication, furnace, smithing, armour) keep working beside this one: they go
//! first and the materials they wait for are not touched.

use super::camp::{Camp, Colonist, PLAN_EVERY};
use super::craft_permission::{Candidate, Station};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::{ColonistId, Counts, Face, Line, Pos, Reason, Recipe, RecipeExecution, Work, World, manhattan};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Bills one settlement holds at most.
pub const MAX_BILLS: usize = 60;
/// The highest count or target of a bill.
pub const MAX_COUNT: u32 = 9_999;
/// Crafts one trip to the bench makes.
pub const MAX_RUNS: u32 = 8;
/// Ticks between two counts of the stock.
pub const STOCK_EVERY: u64 = 100;
/// The widest ingredient radius that can be set.
pub const MAX_RADIUS: u32 = 64;
/// Ticks after which the recipes of an item are read again.
const RECIPES_FOR: u64 = 1_200;
/// Bills whose recipes one pass reads only to show their ingredients.
const RECIPES_PER_PASS: usize = 4;
/// Ticks an item cooks or smelts at a bill's station (a smoker's speed).
const FURNACE_TICKS: u32 = 100;
const HAND_TICKS: u32 = 10;
/// Items one piece of coal or charcoal cooks.
const PER_COAL: u32 = 8;

/// The kind of bench a bill belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bench {
    Cook,
    Smith,
    Tailor,
    Fabrication,
    #[default]
    Craft,
}

impl Bench {
    pub const ALL: [Bench; 5] = [Bench::Cook, Bench::Smith, Bench::Tailor, Bench::Fabrication, Bench::Craft];

    pub fn work(self) -> Work {
        match self {
            Bench::Cook => Work::Cook,
            Bench::Smith | Bench::Fabrication => Work::Smith,
            Bench::Tailor => Work::Tailor,
            Bench::Craft => Work::Craft,
        }
    }

    /// The bench whose bills a hut of `work` shows.
    pub fn of_work(work: Work) -> Option<Bench> {
        [Bench::Cook, Bench::Smith, Bench::Tailor, Bench::Craft].into_iter().find(|b| b.work() == work)
    }

    pub fn name(self) -> &'static str {
        match self {
            Bench::Cook => "cook",
            Bench::Smith => "smith",
            Bench::Tailor => "tailor",
            Bench::Fabrication => "fabrication",
            Bench::Craft => "craft",
        }
    }

    pub fn parse(s: &str) -> Option<Bench> {
        Bench::ALL.into_iter().find(|b| b.name().eq_ignore_ascii_case(s))
    }

    pub fn line(self) -> Line {
        match self {
            Bench::Cook => line!("bill.foundry_settlements.bench_cook", "Kitchen"),
            Bench::Smith => line!("bill.foundry_settlements.bench_smith", "Smithy"),
            Bench::Tailor => line!("bill.foundry_settlements.bench_tailor", "Tailor bench"),
            Bench::Fabrication => line!("bill.foundry_settlements.bench_fabrication", "Fabrication bench"),
            Bench::Craft => line!("bill.foundry_settlements.bench_craft", "Crafting bench"),
        }
    }

    /// What the window offers; the command takes any item the bench has a recipe for.
    pub fn catalog(self) -> Vec<&'static str> {
        match self {
            Bench::Cook => super::COOKABLE.iter().map(|(_, cooked)| *cooked).chain(COOK).collect(),
            Bench::Smith => SMITH.to_vec(),
            Bench::Tailor => super::garments::tailor_recipes().iter().map(|r| r.output.as_str()).collect(),
            Bench::Fabrication => super::fabrication::products().filter(|p| p.craftable).map(|p| p.id).collect(),
            Bench::Craft => CRAFT.to_vec(),
        }
    }
}

const COOK: [&str; 10] = ["foundry_settlements:hearth_mash", "foundry_settlements:brimleaf_tea", "foundry_settlements:haze_roll", "minecraft:bread", "minecraft:cooked_rabbit", "minecraft:dried_kelp", "minecraft:mushroom_stew", "minecraft:pumpkin_pie", "minecraft:cookie", "minecraft:sugar"];
const SMITH: [&str; 20] = [
    "minecraft:iron_ingot", "minecraft:gold_ingot", "minecraft:copper_ingot", "minecraft:charcoal", "minecraft:glass", "minecraft:brick", "minecraft:smooth_stone",
    "minecraft:iron_pickaxe", "minecraft:iron_axe", "minecraft:iron_shovel", "minecraft:iron_hoe", "minecraft:iron_sword", "minecraft:shears", "minecraft:bucket",
    "minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:iron_leggings", "minecraft:iron_boots", "minecraft:shield", "minecraft:iron_bars",
];
const CRAFT: [&str; 18] = [
    "minecraft:oak_planks", "minecraft:stick", "minecraft:torch", "minecraft:ladder", "minecraft:chest", "minecraft:barrel", "minecraft:crafting_table", "minecraft:furnace", "minecraft:paper",
    "minecraft:book", "minecraft:arrow", "minecraft:bow", "minecraft:fishing_rod", "minecraft:lantern", "minecraft:stone_bricks", "minecraft:bricks", "minecraft:oak_door", "minecraft:white_bed",
];

/// How often a bill is worked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillMode {
    /// This many crafts more; a finished bill stays at 0.
    DoXTimes(u32),
    /// Until the settlement holds `target`. With `pause_when_satisfied` it then rests until the stock is down to `unpause_at`.
    DoUntilCount {
        #[serde(default)]
        target: u32,
        #[serde(default)]
        pause_when_satisfied: bool,
        #[serde(default)]
        unpause_at: u32,
        #[serde(default)]
        is_paused: bool,
    },
    DoForever,
}

impl Default for BillMode {
    fn default() -> Self {
        BillMode::DoXTimes(1)
    }
}

/// Where the product goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    #[default]
    TakeToBestStockpile,
    /// Left at the bench for the haulers.
    DropOnFloor,
}

/// Which ingredients a bill may use up. Entries are item ids or `#namespace:tag`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngredientFilter {
    /// Empty: everything not denied.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub allow: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub deny: BTreeSet<String>,
    /// Blocks from the bench ingredients are fetched from; `None`: any stockpile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<u32>,
}

impl IngredientFilter {
    fn lists(set: &BTreeSet<String>, item: &str, in_tag: &dyn Fn(&str, &str) -> bool) -> bool {
        set.contains(item) || set.iter().filter_map(|e| e.strip_prefix('#')).any(|tag| in_tag(item, tag))
    }

    pub fn denies(&self, item: &str, in_tag: &dyn Fn(&str, &str) -> bool) -> bool {
        Self::lists(&self.deny, item, in_tag)
    }

    /// A denied item is never allowed, whatever the allow list says.
    pub fn allows(&self, item: &str, in_tag: &dyn Fn(&str, &str) -> bool) -> bool {
        !self.denies(item, in_tag) && (self.allow.is_empty() || Self::lists(&self.allow, item, in_tag))
    }

    pub fn reaches(&self, bench: Pos, from: Pos) -> bool {
        self.radius.is_none_or(|r| manhattan(bench, from) <= r)
    }
}

fn top_skill() -> u8 {
    super::people::MAX_LEVEL as u8
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionBill {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub bench: Bench,
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub mode: BillMode,
    #[serde(default)]
    pub min_skill: u8,
    #[serde(default = "top_skill")]
    pub max_skill: u8,
    #[serde(default)]
    pub assigned_worker: Option<ColonistId>,
    #[serde(default)]
    pub allowed_ingredients: IngredientFilter,
    #[serde(default)]
    pub output_mode: OutputMode,
    #[serde(default)]
    pub suspended: bool,
}

impl ProductionBill {
    pub fn new(id: u32, bench: Bench, item: &str, mode: BillMode) -> Self {
        ProductionBill {
            id,
            bench,
            item: item.to_owned(),
            mode,
            min_skill: 0,
            max_skill: top_skill(),
            assigned_worker: None,
            allowed_ingredients: IngredientFilter::default(),
            output_mode: OutputMode::default(),
            suspended: false,
        }
    }

    /// Moves the pause of a "until you have N" bill along with `stock`.
    pub fn observe(&mut self, stock: u32) {
        if let BillMode::DoUntilCount { target, pause_when_satisfied, unpause_at, is_paused } = &mut self.mode {
            if !*pause_when_satisfied {
                *is_paused = false;
            } else if stock >= *target {
                *is_paused = true;
            } else if stock <= (*unpause_at).min(target.saturating_sub(1)) {
                *is_paused = false;
            }
        }
    }

    /// Crafts still wanted with `stock` pieces held, at `per` pieces a craft.
    pub fn runs_wanted(&self, stock: u32, per: u32) -> u32 {
        match self.mode {
            _ if self.suspended => 0,
            BillMode::DoXTimes(n) => n,
            BillMode::DoUntilCount { is_paused: true, .. } => 0,
            BillMode::DoUntilCount { target, .. } => target.saturating_sub(stock).div_ceil(per.max(1)),
            BillMode::DoForever => u32::MAX,
        }
    }

    /// The item the bill hands out (a second recipe for an item is ordered by its own id).
    pub fn output(&self) -> &str {
        match self.bench {
            Bench::Fabrication => super::fabrication::product(&self.item).map_or(self.item.as_str(), |p| p.item()),
            _ => &self.item,
        }
    }

    pub fn counts_stock(&self) -> bool {
        matches!(self.mode, BillMode::DoUntilCount { .. })
    }

    pub fn skill_fits(&self, skill: u32) -> bool {
        (u32::from(self.min_skill)..=u32::from(self.max_skill)).contains(&skill)
    }

    /// Whether this colonist, at this skill, may work the bill.
    pub fn takes(&self, who: ColonistId, skill: u32) -> bool {
        self.skill_fits(skill) && self.assigned_worker.is_none_or(|w| w == who)
    }
}

/// The settlement's bills, highest priority first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillBook {
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub list: Vec<ProductionBill>,
}

impl BillBook {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&ProductionBill> {
        self.list.iter().find(|b| b.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut ProductionBill> {
        self.list.iter_mut().find(|b| b.id == id)
    }

    pub fn of(&self, bench: Bench) -> impl Iterator<Item = &ProductionBill> {
        self.list.iter().filter(move |b| b.bench == bench)
    }

    /// Swaps the bill with the one above or below it at the same bench; `false` at the end of the list.
    pub fn shift(&mut self, id: u32, up: bool) -> bool {
        let Some(at) = self.list.iter().position(|b| b.id == id) else { return false };
        let same = |b: &ProductionBill| b.bench == self.list[at].bench;
        let to = if up { self.list[..at].iter().rposition(same) } else { self.list[at + 1..].iter().position(same).map(|k| at + 1 + k) };
        let Some(to) = to else { return false };
        self.list.swap(at, to);
        true
    }
}

/// How much of each counted item the settlement held at `at`; an item that was not counted has no entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillStock {
    pub at: u64,
    pub counts: Counts,
    /// The bills changed since: count again on the next pass.
    pub stale: bool,
}

/// The recipes of the bills' items, and when each was read.
pub type BillRecipes = HashMap<(Bench, String), (u64, Arc<Vec<Candidate>>)>;

/// What the bills for an item mean for the work nobody ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    /// The settlement has what the player asked for.
    Satisfied,
    /// A bill makes it.
    Worked,
}

/// Why a bill is not being worked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    NoRecipe,
    /// The research (or a mod) is missing.
    Locked(Line),
    NoStation,
    NoWorker,
    Waiting(Reason),
}

impl Hold {
    fn line(&self) -> Line {
        match self {
            Hold::NoRecipe => line!("bill.foundry_settlements.no_recipe", "No recipe with the allowed ingredients"),
            Hold::Locked(why) => why.clone(),
            Hold::NoStation => line!("bill.foundry_settlements.no_station", "No free station for it"),
            Hold::NoWorker => line!("bill.foundry_settlements.no_worker", "No colonist who may work on it"),
            Hold::Waiting(why) => why.line(),
        }
    }
}

/// Why a bill was not added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoRecipe,
    Full,
}

/// Why an ingredient rule was not set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleRefusal {
    NoBill,
    NoRule,
    /// The game has no such item or tag.
    Unknown,
}

/// A press in the bills window. `right` (the "-" button) steps down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BillClick {
    Add { bench: Bench, item: String },
    Mode { id: u32 },
    Count { id: u32 },
    Pause { id: u32 },
    Unpause { id: u32 },
    MinSkill { id: u32 },
    MaxSkill { id: u32 },
    Worker { id: u32 },
    Ingredient { id: u32, item: String },
    Radius { id: u32 },
    Output { id: u32 },
    Suspend { id: u32 },
    Move { id: u32, up: bool },
    Delete { id: u32 },
}

/// The next value of a count: by 1 below 10, by 5 below 50, by 10 below 200, else by 50.
fn step(v: u32, down: bool) -> u32 {
    let by = match if down { v.saturating_sub(1) } else { v } {
        0..=9 => 1,
        10..=49 => 5,
        50..=199 => 10,
        _ => 50,
    };
    if down { v.saturating_sub(by) } else { v.saturating_add(by).min(MAX_COUNT) }
}

/// One craft planned for a bill.
#[derive(Clone, Debug, PartialEq)]
pub struct BillWork {
    pub recipe: Recipe,
    pub runs: u32,
    /// What feeds the fire for all the runs.
    pub fuel: Option<(String, u32)>,
    pub ticks: u32,
    /// Worked from beside the bench.
    pub beside: bool,
}

impl BillWork {
    pub fn takes(&self) -> Counts {
        let mut all = Counts::new();
        for (item, n) in &self.recipe.inputs {
            *all.entry(item.clone()).or_default() += n * self.runs;
        }
        if let Some((item, n)) = &self.fuel {
            *all.entry(item.clone()).or_default() += n;
        }
        all
    }
}

/// What bills may take this pass.
struct Materials {
    places: Vec<(Pos, Counts)>,
    /// What every place together may give: less than they hold when older orders wait for some of it.
    free: Counts,
}

impl Materials {
    fn have(&self, filter: &IngredientFilter, bench: Pos, item: &str) -> u32 {
        let near: u32 = self.places.iter().filter(|(p, _)| filter.reaches(bench, *p)).filter_map(|(_, c)| c.get(item)).sum();
        near.min(self.free.get(item).copied().unwrap_or(0))
    }

    fn spend(&mut self, item: &str, n: u32) {
        if let Some(have) = self.free.get_mut(item) {
            *have = have.saturating_sub(n);
        }
    }
}

fn fuel_for(fuel: &str, runs: u32) -> u32 {
    if matches!(fuel, "minecraft:coal" | "minecraft:charcoal") { runs.div_ceil(PER_COAL) } else { runs }
}

impl Camp {
    pub fn order_production(&mut self, w: &dyn World, bench: Bench, item: &str, mode: BillMode) -> Result<u32, Refusal> {
        if self.bill_recipes(w, bench, item).is_empty() {
            return Err(Refusal::NoRecipe);
        }
        self.push_bill(bench, item, mode)
    }

    fn push_bill(&mut self, bench: Bench, item: &str, mode: BillMode) -> Result<u32, Refusal> {
        if self.bills.list.len() >= MAX_BILLS {
            return Err(Refusal::Full);
        }
        self.bills.next += 1;
        self.bills.list.push(ProductionBill::new(self.bills.next, bench, item, mode));
        self.bills_changed();
        Ok(self.bills.next)
    }

    pub fn withdraw_production(&mut self, id: u32) -> Option<ProductionBill> {
        let at = self.bills.list.iter().position(|b| b.id == id)?;
        self.rt.bill_holds.remove(&id);
        Some(self.bills.list.remove(at))
    }

    /// The stock is counted and the board planned anew: an edited bill may count another item. The last count
    /// stands until then, or for as long as a chest cannot be read.
    pub(crate) fn bills_changed(&mut self) {
        if let Some(stock) = &mut self.rt.bill_stock {
            stock.stale = true;
        }
        self.rt.replan = true;
    }

    /// Applies a press; the bill whose page stays open (`None`: the list).
    pub fn click_bill(&mut self, click: &BillClick, right: bool) -> Option<u32> {
        let id = match click {
            BillClick::Add { bench, item } => {
                return if bench.catalog().contains(&item.as_str()) { self.push_bill(*bench, item, BillMode::default()).ok() } else { None };
            }
            BillClick::Delete { id } => {
                self.withdraw_production(*id);
                return None;
            }
            BillClick::Move { id, up } => {
                self.bills.shift(*id, *up);
                self.rt.replan = true;
                return Some(*id);
            }
            BillClick::Worker { id } => {
                self.step_worker(*id, right);
                *id
            }
            BillClick::Mode { id } | BillClick::Count { id } | BillClick::Pause { id } | BillClick::Unpause { id } | BillClick::MinSkill { id } | BillClick::MaxSkill { id }
            | BillClick::Ingredient { id, .. } | BillClick::Radius { id } | BillClick::Output { id } | BillClick::Suspend { id } => *id,
        };
        let bill = self.bills.get_mut(id)?;
        match click {
            BillClick::Mode { .. } => bill.mode = next_mode(bill.mode, right),
            BillClick::Count { .. } => match &mut bill.mode {
                BillMode::DoXTimes(n) => *n = step(*n, right),
                BillMode::DoUntilCount { target, unpause_at, is_paused, .. } => {
                    *target = step(*target, right).max(1);
                    *unpause_at = (*unpause_at).min(*target - 1);
                    *is_paused = false;
                }
                BillMode::DoForever => {}
            },
            BillClick::Pause { .. } => {
                if let BillMode::DoUntilCount { pause_when_satisfied, is_paused, .. } = &mut bill.mode {
                    *pause_when_satisfied = !*pause_when_satisfied;
                    *is_paused = false;
                }
            }
            BillClick::Unpause { .. } => {
                if let BillMode::DoUntilCount { target, unpause_at, is_paused, .. } = &mut bill.mode {
                    *unpause_at = step(*unpause_at, right).min(target.saturating_sub(1));
                    *is_paused = false;
                }
            }
            BillClick::MinSkill { .. } => bill.min_skill = if right { bill.min_skill.saturating_sub(1) } else { (bill.min_skill + 1).min(bill.max_skill) },
            BillClick::MaxSkill { .. } => bill.max_skill = if right { bill.max_skill.saturating_sub(1).max(bill.min_skill).max(1) } else { bill.max_skill.saturating_add(1).min(top_skill()) },
            BillClick::Ingredient { item, .. } => {
                let filter = &mut bill.allowed_ingredients;
                if !filter.deny.remove(item) {
                    filter.deny.insert(item.clone());
                }
            }
            BillClick::Radius { .. } => {
                let steps = [None, Some(8), Some(16), Some(24), Some(32), Some(48), Some(MAX_RADIUS)];
                let at = steps.iter().position(|s| *s == bill.allowed_ingredients.radius).unwrap_or(0);
                bill.allowed_ingredients.radius = steps[(at + if right { steps.len() - 1 } else { 1 }) % steps.len()];
            }
            BillClick::Output { .. } => {
                bill.output_mode = match bill.output_mode {
                    OutputMode::TakeToBestStockpile => OutputMode::DropOnFloor,
                    OutputMode::DropOnFloor => OutputMode::TakeToBestStockpile,
                }
            }
            BillClick::Suspend { .. } => bill.suspended = !bill.suspended,
            BillClick::Add { .. } | BillClick::Delete { .. } | BillClick::Move { .. } | BillClick::Worker { .. } => {}
        }
        self.bills_changed();
        Some(id)
    }

    /// Applies `rule` (allow, deny, allow_tag, deny_tag or clear) for the item or tag `what`.
    pub fn set_bill_ingredient(&mut self, w: &dyn World, id: u32, rule: &str, what: &str) -> Result<(), RuleRefusal> {
        let filter = &mut self.bills.get_mut(id).ok_or(RuleRefusal::NoBill)?.allowed_ingredients;
        let (item, tag) = (what.to_owned(), format!("#{what}"));
        let (set, entry, real) = match rule {
            "allow" => (&mut filter.allow, item, w.installed(what)),
            "deny" => (&mut filter.deny, item, w.installed(what)),
            "allow_tag" => (&mut filter.allow, tag, w.item_tag_exists(what)),
            "deny_tag" => (&mut filter.deny, tag, w.item_tag_exists(what)),
            "clear" => {
                for set in [&mut filter.allow, &mut filter.deny] {
                    set.retain(|x| *x != item && *x != tag);
                }
                self.bills_changed();
                return Ok(());
            }
            _ => return Err(RuleRefusal::NoRule),
        };
        if !real {
            return Err(RuleRefusal::Unknown);
        }
        set.insert(entry);
        self.bills_changed();
        Ok(())
    }

    /// Anyone, then each colonist in turn.
    fn step_worker(&mut self, id: u32, back: bool) {
        let Some(work) = self.bills.get(id).map(|b| b.bench.work()) else { return };
        let mut all = vec![None];
        all.extend(self.colonists.iter().filter(|c| c.prisoner.is_none() && !c.incapable(work)).map(|c| Some(c.id)));
        if let Some(bill) = self.bills.get_mut(id) {
            let at = all.iter().position(|w| *w == bill.assigned_worker).unwrap_or(0);
            bill.assigned_worker = all[(at + if back { all.len() - 1 } else { 1 }) % all.len()];
        }
    }

    /// What the bill is doing, for the window and the command.
    pub fn bill_state(&self, bill: &ProductionBill) -> Line {
        if bill.suspended {
            return line!("bill.foundry_settlements.suspended", "Suspended");
        }
        let key = JobKey::Bill { bill: bill.id, work: bill.bench.work() };
        if let Some(c) = self.rt.claims.get(&key).and_then(|c| self.colonists.iter().find(|x| x.id == *c)) {
            return line!("bill.foundry_settlements.worked_by", "%s is working on it", c.name.clone());
        }
        let held = self.bill_stock_of(bill.output());
        match bill.mode {
            BillMode::DoXTimes(0) => return line!("bill.foundry_settlements.done", "Done"),
            BillMode::DoUntilCount { is_paused: true, unpause_at, .. } => return line!("bill.foundry_settlements.paused", "Paused until %s are left", unpause_at),
            BillMode::DoUntilCount { target, .. } if held.is_some_and(|n| n >= target) => return line!("bill.foundry_settlements.enough", "Enough in stock"),
            _ => {}
        }
        if let Some(hold) = self.rt.bill_holds.get(&bill.id) {
            return hold.line();
        }
        self.rt.backoff.get(&key).map_or_else(|| line!("bill.foundry_settlements.ready", "Ready to be worked on"), |(_, why)| why.line())
    }

    /// Pieces of `item` at the last count; `None` when it was not counted.
    pub fn bill_stock_of(&self, item: &str) -> Option<u32> {
        self.rt.bill_stock.as_ref().and_then(|s| s.counts.get(item).copied())
    }

    /// The ingredients the known recipes of a bill use, and the items it was told not to use.
    pub fn bill_ingredients(&self, bill: &ProductionBill) -> BTreeSet<String> {
        let known = self.rt.bill_recipes.get(&(bill.bench, bill.item.clone()));
        let used = known.into_iter().flat_map(|(_, all)| all.iter()).flat_map(|c| c.recipe.inputs.iter().map(|(i, _)| i));
        used.chain(bill.allowed_ingredients.deny.iter().filter(|x| !x.starts_with('#'))).cloned().collect()
    }

    fn bill_recipes(&mut self, w: &dyn World, bench: Bench, item: &str) -> Arc<Vec<Candidate>> {
        let entry = self.rt.bill_recipes.entry((bench, item.to_owned()));
        entry.or_insert_with(|| (w.time(), Arc::new(recipes_of(w, bench, item)))).1.clone()
    }

    /// Reads the recipes a paused or finished bill's page lists, and renews the oldest outdated ones, a few a pass.
    fn refresh_bill_recipes(&mut self, w: &dyn World, now: u64) {
        let bills = &self.bills;
        self.rt.bill_recipes.retain(|(bench, item), _| bills.list.iter().any(|b| b.bench == *bench && b.item == *item));
        let outdated = self.rt.bill_recipes.iter().filter(|(_, (at, _))| now < *at || now - at >= RECIPES_FOR);
        if let Some(key) = outdated.min_by_key(|(key, (at, _))| (*at, *key)).map(|(key, _)| key.clone()) {
            self.rt.bill_recipes.remove(&key);
            self.bill_recipes(w, key.0, &key.1);
        }
        let unread = self.bills.list.iter().map(|b| (b.bench, b.item.clone())).filter(|key| !self.rt.bill_recipes.contains_key(key));
        for (bench, item) in unread.take(RECIPES_PER_PASS).collect::<Vec<_>>() {
            self.bill_recipes(w, bench, &item);
        }
    }

    /// Whether the player's bills look after `item`, so that nobody makes it unasked. A bill nobody can work does not.
    pub(crate) fn bill_standing(&self, item: &str) -> Option<Standing> {
        self.bills.list.iter().filter(|b| b.output() == item).filter_map(|b| self.standing_of(b)).max()
    }

    fn standing_of(&self, bill: &ProductionBill) -> Option<Standing> {
        if bill.suspended || bill.mode == BillMode::DoXTimes(0) {
            return None;
        }
        if let BillMode::DoUntilCount { target, is_paused, .. } = bill.mode {
            // Not counted yet: nobody works it, so it holds nothing back either.
            let counted = self.bill_stock_of(bill.output());
            if is_paused || counted? >= target {
                return Some(Standing::Satisfied);
            }
        }
        let key = JobKey::Bill { bill: bill.id, work: bill.bench.work() };
        if self.rt.claims.contains_key(&key) {
            return Some(Standing::Worked);
        }
        // A taken station or a full store passes; the other reasons may last.
        let held = self.rt.bill_holds.get(&bill.id).is_some_and(|h| !matches!(h, Hold::NoStation | Hold::Waiting(Reason::NoStorageSpace)));
        (!held && !self.rt.backoff.contains_key(&key) && self.bill_staffed(bill).is_ok()).then_some(Standing::Worked)
    }

    /// Counts what the "until you have N" bills ask for, once in [`STOCK_EVERY`] ticks on this settlement's tick.
    fn count_bill_stock(&mut self, w: &dyn World, now: u64) {
        let wanted: BTreeSet<String> = self.bills.list.iter().filter(|b| b.counts_stock()).map(|b| b.output().to_owned()).collect();
        if wanted.is_empty() {
            self.rt.bill_stock = None;
            return;
        }
        if self.rt.bill_stock.as_ref().is_some_and(|s| !s.stale && (s.at..s.at + STOCK_EVERY).contains(&now)) {
            return;
        }
        let mut counts: Counts = wanted.into_iter().map(|item| (item, 0)).collect();
        let mut add = |item: &str, n: u32| {
            if let Some(have) = counts.get_mut(item) {
                *have = have.saturating_add(n);
            }
        };
        for &p in &self.rt.stockpiles {
            // An unloaded chest is not an empty one: the last count stands until it can be read.
            let Some(inside) = w.container(p) else { return };
            inside.iter().for_each(|(item, n)| add(item, *n));
        }
        self.rt.net.items.iter().for_each(|(item, n)| add(item, *n));
        self.collectable(w).iter().for_each(|l| add(&l.item, l.count));
        // Whoever carries it and why: a product without a place to go stays with its maker.
        for c in &self.colonists {
            w.cargo(c.id).iter().for_each(|(item, n)| add(item, *n));
        }
        let at = super::scheduler::mark(now, STOCK_EVERY, self.rt.stagger, super::scheduler::Pass::Bills);
        self.rt.bill_stock = Some(BillStock { at, counts, stale: false });
    }

    fn bill_materials(&self, w: &dyn World) -> Materials {
        let mut places = Vec::new();
        let mut free = Counts::new();
        let mut network = false;
        for p in self.stock_places() {
            if self.is_terminal(p) && std::mem::replace(&mut network, true) || w.is_colony_storage(p) && !self.may_use_colony_chest(w, p) {
                continue;
            }
            let mut here = self.contents(w, p).unwrap_or_default();
            for (item, n) in &mut here {
                *n = self.unreserved_at(p, item, None, || *n);
                *free.entry(item.clone()).or_default() += *n;
            }
            places.push((p, here));
        }
        for (item, n) in free.iter_mut() {
            let seeds = if self.keeps_seed(item) { super::crops::SEED_RESERVE } else { 0 };
            *n = self.crafting.spare(item, *n).min(n.saturating_sub(seeds));
        }
        let mut all = Materials { places, free };
        self.spend_for_orders(&mut all);
        all
    }

    /// Takes off what the older order lists still need.
    fn spend_for_orders(&self, all: &mut Materials) {
        for o in &self.furnace_orders {
            all.spend(&o.item, self.ordered_left(&o.item).unwrap_or(0));
        }
        for o in &self.smithy.orders {
            all.spend(&o.item, o.left);
            if o.upgrade {
                all.spend(super::smith_orders::NETHERITE, o.left);
                all.spend(super::smith_orders::TEMPLATE, o.left);
            } else if let Some(material) = super::smith_orders::repair_material(&o.item) {
                all.spend(&material, o.left.saturating_mul(super::smith_orders::MAX_UNITS));
            }
        }
        for o in &self.armour_orders.orders {
            let known = || self.rt.craft_cache.get(&o.item).into_iter().flatten().filter(|c| c.station != Station::Furnace).map(|c| &c.recipe);
            let stocked = |r: &&Recipe| r.inputs.iter().all(|(i, n)| all.free.get(i).is_some_and(|have| have >= n));
            if let Some(r) = known().find(stocked).or_else(|| known().next()) {
                r.inputs.iter().for_each(|(item, n)| all.spend(item, n.saturating_mul(o.left)));
            }
        }
        for o in &self.sewing.orders {
            if let Some(r) = super::garments::tailor_recipes().iter().find(|r| r.output == o.item) {
                r.inputs.iter().for_each(|(item, n)| all.spend(item, n.saturating_mul(o.left)));
            }
        }
        for b in &self.fabrication.bills {
            if let Some(def) = super::fabrication::product(&b.item) {
                def.ingredients.iter().for_each(|(item, n)| all.spend(item, n.saturating_mul(b.left)));
            }
        }
    }

    /// Whether the bill's research is done and somebody may work it; the least skill it takes.
    fn bill_staffed(&self, bill: &ProductionBill) -> Result<u32, Hold> {
        let mut least = 0;
        if bill.bench == Bench::Fabrication {
            let def = super::fabrication::product(&bill.item).ok_or(Hold::NoRecipe)?;
            self.may_fabricate(def).map_err(|e| Hold::Locked(e.line()))?;
            least = def.skill;
        } else if bill.bench == Bench::Smith && !self.research.has("Metallurgy") {
            return Err(Hold::Locked(line!("screen.foundry_settlements.needs_topic", "Needs the %s research first", "Metallurgy")));
        }
        if self.bill_has_worker(bill, least) { Ok(least) } else { Err(Hold::NoWorker) }
    }

    /// The nearest stockpile to `at` that takes another `item`.
    pub(crate) fn bill_stockpile(&self, w: &dyn World, item: &str, at: Pos) -> Option<Pos> {
        let mut all = self.rt.stockpiles.clone();
        all.retain(|p| self.accepts(*p, item) && self.reachable(*p) && (!w.is_colony_storage(*p) || self.may_use_colony_chest(w, *p)) && !self.rt.no_room.contains_key(&(*p, item.to_owned())));
        all.sort_by_key(|p| manhattan(*p, at));
        all.into_iter().find(|p| w.has_room(*p, item))
    }

    /// Whether the product has somewhere to go before anyone makes it.
    fn bill_may_store(&self, w: &dyn World, item: &str, at: Pos) -> bool {
        self.rt.net.ready.iter().any(|t| self.accepts(*t, item) && !self.rt.no_room.contains_key(&(*t, item.to_owned()))) || self.bill_stockpile(w, item, at).is_some()
    }

    /// Whether anyone in the settlement does this work and meets the bill's terms.
    fn bill_has_worker(&self, bill: &ProductionBill, least: u32) -> bool {
        let work = bill.bench.work();
        self.colonists.iter().any(|c| c.prisoner.is_none() && !c.incapable(work) && self.effective_priority(c, work).is_some() && c.skill(work) >= least && bill.takes(c.id, c.skill(work)))
    }

    /// A job for every bill that wants work and can start, the first bill of a bench first. They go behind the
    /// orders of the older lists and ahead of the sewing nobody asked for.
    pub(crate) fn plan_bills(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        self.rt.bill_holds.clear();
        if self.bills.is_empty() {
            return;
        }
        let now = w.time();
        self.refresh_bill_recipes(w, now);
        if self.rt.stockpiles.is_empty() && self.rt.net.ready.is_empty() {
            return;
        }
        self.count_bill_stock(w, now);
        let counted = self.rt.bill_stock.as_ref().map(|s| s.counts.clone());
        for b in &mut self.bills.list {
            if let Some(n) = counted.as_ref().and_then(|c| c.get(b.output())) {
                b.observe(*n);
            }
        }
        let uncounted = self.bills.list.iter().filter(|b| b.counts_stock() && self.bill_stock_of(b.output()).is_none());
        self.rt.bill_holds = uncounted.map(|b| (b.id, Hold::Waiting(Reason::Unloaded))).collect();
        let open: Vec<ProductionBill> = self
            .bills
            .list
            .iter()
            .filter(|b| !b.counts_stock() || self.bill_stock_of(b.output()).is_some())
            .filter(|b| b.runs_wanted(self.bill_stock_of(b.output()).unwrap_or(0), 1) > 0)
            .filter(|b| !self.rt.claims.contains_key(&JobKey::Bill { bill: b.id, work: b.bench.work() }))
            .cloned()
            .collect();
        if open.is_empty() {
            return;
        }
        let mut stock = self.bill_materials(w);
        // Benches somebody works at, or is about to.
        let tasks = || self.colonists.iter().filter_map(|c| c.task.as_ref());
        let mut taken: HashSet<Pos> = tasks().filter_map(|t| t.bench).collect();
        taken.extend(tasks().flat_map(|t| &t.stages).filter(|s| matches!(s.action, Action::BillCraft { .. })).map(|s| s.at));
        taken.extend(board.iter().filter(|j| matches!(j.key, JobKey::Fabricate { .. })).map(|j| j.at));
        let unasked = |j: &Job| matches!(j.key, JobKey::Sew { .. });
        let mut at = board.iter().position(unasked).unwrap_or(board.len());
        for bill in open {
            match self.plan_bill(w, &bill, &stock, &taken) {
                Ok((spot, work)) => {
                    work.takes().iter().for_each(|(item, n)| stock.spend(item, *n));
                    taken.insert(spot);
                    board.insert(at, Job { key: JobKey::Bill { bill: bill.id, work: bill.bench.work() }, at: spot, urgent: false, detail: Detail::Bill { work } });
                    at += 1;
                }
                Err(hold) => {
                    self.rt.bill_holds.insert(bill.id, hold);
                }
            }
        }
    }

    fn plan_bill(&mut self, w: &dyn World, bill: &ProductionBill, stock: &Materials, taken: &HashSet<Pos>) -> Result<(Pos, BillWork), Hold> {
        self.bill_staffed(bill)?;
        let in_tag = |item: &str, tag: &str| w.item_in_tag(item, tag);
        let filter = &bill.allowed_ingredients;
        let held = self.bill_stock_of(bill.output()).unwrap_or(0);
        // The nearest thing to a start, for the window: a missing material beats a missing station.
        let mut why = Hold::NoRecipe;
        let mut fewest = usize::MAX;
        let mut spots: Vec<(Station, Option<Pos>)> = Vec::new();
        for Candidate { recipe, station } in self.bill_recipes(w, bill.bench, &bill.item).iter() {
            let station = *station;
            if recipe.count == 0 || !recipe.inputs.iter().all(|(i, _)| filter.allows(i, &in_tag)) {
                continue;
            }
            let known = spots.iter().find(|(s, _)| *s == station).map(|(_, spot)| *spot);
            let spot = known.unwrap_or_else(|| {
                let spot = self.bill_station(w, bill.bench, station, taken);
                spots.push((station, spot));
                spot
            });
            let Some(spot) = spot else {
                if why == Hold::NoRecipe {
                    why = Hold::NoStation;
                }
                continue;
            };
            let size = w.max_stack(&recipe.output).max(1);
            let mut runs = bill.runs_wanted(held, recipe.count).min(MAX_RUNS).min((size / recipe.count).max(1));
            if bill.bench == Bench::Fabrication {
                runs = runs.min(1);
            }
            let mut short: Vec<&str> = Vec::new();
            for (item, n) in &recipe.inputs {
                let can = stock.have(filter, spot, item) / (*n).max(1);
                if can == 0 {
                    short.push(item);
                }
                runs = runs.min(can);
            }
            let mut fuel = None;
            if station == Station::Furnace && short.is_empty() {
                fuel = super::FUELS.iter().filter(|f| !filter.denies(f, &in_tag)).find_map(|f| {
                    // The fuel may be an ingredient too (logs to charcoal).
                    let used = |runs: u32| recipe.inputs.iter().filter(|(i, _)| i.as_str() == *f).map(|(_, n)| n * runs).sum::<u32>() + fuel_for(f, runs);
                    let fit = (1..=runs).rev().find(|r| stock.have(filter, spot, f) >= used(*r))?;
                    Some((fit, ((*f).to_owned(), fuel_for(f, fit))))
                });
                match &fuel {
                    Some((fit, _)) => runs = *fit,
                    None => short.push(super::FUELS[0]),
                }
            }
            if let Some(item) = short.first() {
                // Of many woods, name the one the settlement has the rest for.
                if short.len() < fewest {
                    fewest = short.len();
                    why = Hold::Waiting(Reason::WaitingFor((*item).to_owned()));
                }
                continue;
            }
            if bill.output_mode == OutputMode::TakeToBestStockpile && !self.bill_may_store(w, &recipe.output, spot) {
                return Err(Hold::Waiting(Reason::NoStorageSpace));
            }
            let mut recipe = recipe.clone();
            if let Some(RecipeExecution::Stonecutting(cut)) = &mut recipe.execution {
                cut.station = Some(spot);
            }
            let each = match (bill.bench, station) {
                (Bench::Fabrication, _) => super::fabrication::product(&bill.item).map_or(HAND_TICKS, |d| d.work_secs * super::fabrication::TICKS_PER_SEC),
                (_, Station::Furnace) => FURNACE_TICKS,
                _ => HAND_TICKS,
            };
            let each = if station == Station::Furnace { each } else { w.material_data().work_ticks(&recipe.inputs, each) };
            let ticks = self.workstation_ticks(spot, each * runs);
            let beside = matches!(bill.bench, Bench::Tailor | Bench::Fabrication) && matches!(station, Station::Hand);
            return Ok((spot, BillWork { recipe, runs, fuel: fuel.map(|(_, f)| f), ticks, beside }));
        }
        Err(why)
    }

    fn bill_station(&self, w: &dyn World, bench: Bench, station: Station, taken: &HashSet<Pos>) -> Option<Pos> {
        let open = |p: &Pos| !self.work_spot_blocked(w, *p);
        // One nobody works at, else any.
        let pick = |all: Vec<Pos>| all.iter().find(|p| !taken.contains(*p) && open(p)).or_else(|| all.iter().find(|p| open(p))).copied();
        match (bench, station) {
            (Bench::Fabrication, _) => self.rt.benches.iter().copied().find(|b| !taken.contains(b) && !self.bench_walled(w, *b)),
            (Bench::Tailor, Station::Hand) => {
                let huts = self.workplaces.iter().filter(|p| p.work == Work::Tailor).map(|p| p.station);
                huts.chain(self.rt.tables.iter().copied()).chain(self.rt.stockpiles.first().copied()).find(|p| !taken.contains(p) && !self.bench_walled(w, *p))
            }
            (_, Station::Hand) => self.bench(bench.work()).filter(open),
            (_, Station::Table) => pick(self.rt.tables.clone()),
            (_, Station::Stonecutter) => self.block_station_at(w, "minecraft:stonecutter", &mut None).filter(open),
            (Bench::Cook, Station::Furnace) => pick(self.rt.stations.clone()),
            (Bench::Smith, Station::Furnace) => pick(self.rt.smelters.iter().copied().filter(|p| w.block(*p).id() != Some(super::power_machines::ELECTRIC_FURNACE)).collect()),
            // Raw blocks and glass, not ore: a blast furnace won't do.
            (_, Station::Furnace) => pick(self.rt.smelters.iter().copied().filter(|p| w.block(*p).id() == Some("minecraft:furnace")).collect()),
        }
    }

    /// Whether colonist `c` may do the bill job `j`: skill, assignment and research.
    pub(crate) fn may_work_bill(&self, c: &Colonist, id: u32) -> bool {
        let Some(bill) = self.bills.get(id).filter(|b| !b.suspended) else { return false };
        let skill = c.skill(bill.bench.work());
        !c.incapable(bill.bench.work()) && bill.takes(c.id, skill) && (bill.bench != Bench::Fabrication || super::fabrication::product(&bill.item).is_some_and(|d| self.may_fabricate(d).is_ok() && skill >= d.skill))
    }

    /// The first bill of each bench with an `open` job colonist `c` may work; the board keeps the player's order.
    pub(crate) fn first_bills(&self, c: &Colonist, open: impl Fn(&Job) -> bool) -> BTreeMap<Bench, u32> {
        let mut first = BTreeMap::new();
        for j in &self.rt.board {
            let JobKey::Bill { bill, .. } = j.key else { continue };
            let Some(bench) = self.bills.get(bill).map(|b| b.bench) else { continue };
            if !first.contains_key(&bench) && self.may_work_bill(c, bill) && open(j) {
                first.insert(bench, bill);
            }
        }
        first
    }

    /// Stages: fetch the ingredients, work at the station, bring the product away.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stage_bill(&self, i: usize, id: u32, at: Pos, work: &BillWork, w: &dyn World, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        let bill = self.bills.get(id).filter(|b| !b.suspended).ok_or_else(withdrawn)?;
        if !work.beside && self.work_spot_blocked(w, at) {
            return Err(Reason::WorkSpotBlocked);
        }
        let spot = if work.beside { self.stand_at_bench(w, i, at)? } else { at };
        for (item, n) in work.takes() {
            self.fetch_for_bill(w, &bill.allowed_ingredients, &item, n, at, cargo, stages, reserved)?;
        }
        stages.push(Stage::timed(spot, Action::BillCraft { bill: id, recipe: work.recipe.clone(), runs: work.runs, fuel: work.fuel.clone() }, work.ticks));
        let (item, count) = (work.recipe.output.clone(), work.recipe.count * work.runs);
        stages.push(match bill.output_mode {
            OutputMode::DropOnFloor => Stage::new(spot, Action::BillDrop { item, count }),
            OutputMode::TakeToBestStockpile => {
                let dest = self.mash_barrel(w, &item, at).or_else(|| self.net_store(self.colonists[i].id, &item)).or_else(|| self.bill_stockpile(w, &item, at)).ok_or(Reason::NoStorageSpace)?;
                Stage::new(dest, Action::Put { to: dest, face: Face::Up, item, count })
            }
        });
        Ok(())
    }

    /// Like `fetch`, from as many places as it takes and only within the bill's radius.
    #[allow(clippy::too_many_arguments)]
    fn fetch_for_bill(&self, w: &dyn World, filter: &IngredientFilter, item: &str, n: u32, bench: Pos, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        let mut need = n.saturating_sub(cargo.get(item).copied().unwrap_or(0));
        let mut from: Vec<Pos> = self.rt.stockpiles.iter().copied().chain(self.source_terminals()).collect();
        from.retain(|p| filter.reaches(bench, *p) && self.takeable(*p, item) && (!w.is_colony_storage(*p) || self.may_use_colony_chest(w, *p)));
        from.sort_by_key(|p| (!self.is_terminal(*p), manhattan(*p, bench)));
        for p in from {
            if need == 0 {
                break;
            }
            let promised: u32 = reserved.iter().filter(|r| self.pool(r.0) == self.pool(p) && r.1 == item).map(|r| r.2).sum();
            let got = self.available(w, p, item).saturating_sub(promised).min(need);
            if got > 0 {
                stages.push(self.supply_take_stage(w, p, item.to_owned(), got));
                reserved.push((p, item.to_owned(), got));
                need -= got;
            }
        }
        if need == 0 { Ok(()) } else { Err(Reason::WaitingFor(item.to_owned())) }
    }

    /// The work is done: the ingredients become the product and the bill counts it. A bill withdrawn, suspended or
    /// used up meanwhile leaves the ingredients as they are.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn do_bill(&mut self, i: usize, w: &mut dyn World, id: u32, recipe: &Recipe, runs: u32, fuel: Option<&(String, u32)>, now: u64) -> Result<bool, Reason> {
        if !self.may_work_bill(&self.colonists[i], id) {
            return Err(withdrawn());
        }
        let bill = self.bills.get(id).ok_or_else(withdrawn)?;
        let runs = match bill.mode {
            BillMode::DoXTimes(0) => return Err(withdrawn()),
            BillMode::DoXTimes(n) => runs.min(n),
            _ => runs,
        };
        let who = self.colonists[i].id;
        let mut made = 0;
        if recipe.execution.is_none() {
            // Worked as one batch: the fire's fuel goes in with it.
            let all = BillWork { recipe: recipe.clone(), runs, fuel: fuel.map(|(f, _)| (f.clone(), fuel_for(f, runs))), ticks: 0, beside: false };
            w.craft(who, &Recipe { inputs: all.takes().into_iter().collect(), output: recipe.output.clone(), count: recipe.count * runs, execution: None })?;
            made = runs;
        } else {
            while made < runs {
                match w.craft(who, recipe) {
                    Ok(()) => made += 1,
                    Err(why) if made == 0 => return Err(why),
                    Err(_) => break,
                }
            }
        }
        if let Some(def) = self.bills.get(id).filter(|b| b.bench == Bench::Fabrication).and_then(|b| super::fabrication::product(&b.item)) {
            super::fabrication::hand_parts(w, who, &def, made);
        }
        self.note_made(i, w, &recipe.output);
        for _ in 0..recipe.count * made {
            self.garment_crafted(i, w, &recipe.output, now);
            self.device_crafted(i, w, &recipe.output, now);
        }
        self.tool_made(&recipe.output);
        if let Some(BillMode::DoXTimes(n)) = self.bills.get_mut(id).map(|b| &mut b.mode) {
            *n = n.saturating_sub(made);
        }
        // Counted now, so a bill does not overshoot before the next count.
        if let Some(have) = self.rt.bill_stock.as_mut().and_then(|s| s.counts.get_mut(&recipe.output)) {
            *have = have.saturating_add(recipe.count * made);
        }
        Ok(true)
    }
}

fn withdrawn() -> Reason {
    Reason::Refused("order withdrawn".into())
}

fn next_mode(mode: BillMode, back: bool) -> BillMode {
    let until = |n: u32| BillMode::DoUntilCount { target: n.max(1), pause_when_satisfied: false, unpause_at: n.max(1) / 2, is_paused: false };
    match (mode, back) {
        (BillMode::DoXTimes(n), false) => until(n),
        (BillMode::DoXTimes(_), true) => BillMode::DoForever,
        (BillMode::DoUntilCount { .. }, false) => BillMode::DoForever,
        (BillMode::DoUntilCount { target, .. }, true) => BillMode::DoXTimes(target),
        (BillMode::DoForever, false) => BillMode::default(),
        (BillMode::DoForever, true) => until(10),
    }
}

fn recipes_of(w: &dyn World, bench: Bench, item: &str) -> Vec<Candidate> {
    if bench == Bench::Fabrication {
        return super::fabrication::product(item).filter(|p| p.craftable).map(|p| Candidate { recipe: super::fabrication::recipe(&p), station: Station::Hand }).into_iter().collect();
    }
    let mut all: Vec<Candidate> = Vec::new();
    if bench == Bench::Tailor {
        all.extend(super::garments::tailor_recipes().iter().filter(|r| r.output == item).map(|r| Candidate { recipe: r.clone(), station: Station::Hand }));
    }
    all.extend(w.recipes_making(item).into_iter().filter(|c| bench != Bench::Tailor || c.station != Station::Furnace));
    if bench == Bench::Cook && !all.iter().any(|c| c.station == Station::Furnace) {
        all.extend(super::COOKABLE.iter().filter(|(_, cooked)| *cooked == item).map(|(raw, cooked)| Candidate {
            recipe: Recipe { inputs: vec![((*raw).to_owned(), 1)], output: (*cooked).to_owned(), count: 1, execution: None },
            station: Station::Furnace,
        }));
    }
    // Taking a storage block apart, or losing a bottle, comes after the plain ways.
    all.sort_by_cached_key(|c| (c.unpacks(), c.recipe.execution.is_none() && c.recipe.inputs.iter().any(|(i, _)| w.leaves_container(i))));
    all
}

pub type BillHolds = BTreeMap<u32, Hold>;

const _: () = assert!(STOCK_EVERY > PLAN_EVERY);
