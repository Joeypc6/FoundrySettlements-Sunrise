//! #678: colonists craft a missing block from stock once the player allows that item.
//! One question per item type per save; answers (yes or no) are remembered until revoked.

use super::{Counts, Recipe};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest chain of recipes (log, planks, stairs is three).
pub const MAX_DEPTH: usize = 4;
/// Recipes tried per item while searching.
const MAX_CANDIDATES: usize = 8;
/// Crafts one job makes.
pub const MAX_TIMES: u32 = 8;

/// Where a recipe is worked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Station {
    Hand,
    Table,
    Stonecutter,
    Furnace,
}

/// A recipe and the station it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub recipe: Recipe,
    pub station: Station,
}

impl Candidate {
    /// Takes a storage block apart: one item into nine.
    pub fn unpacks(&self) -> bool {
        matches!(self.recipe.inputs.as_slice(), [(_, 1)]) && self.recipe.count >= 9
    }
}

/// Most variants of one recipe that are tried.
pub const MAX_VARIANTS: usize = 64;
/// Up to this many, every mix of materials is a variant.
const MAX_MIXES: usize = 16;

/// The item for each ingredient slot in every way worth trying, from the (sorted) items each slot takes. Of large
/// tags, slots that take the same items get the same one: twelve kinds of planks give twelve chests, not 12^8.
pub fn variants(slots: &[Vec<String>]) -> Vec<Vec<String>> {
    if slots.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    let ways = |of: &[&Vec<String>]| of.iter().fold(1usize, |n, items| n.saturating_mul(items.len()));
    let mixed = ways(&slots.iter().collect::<Vec<_>>()) <= MAX_MIXES;
    let mut kinds: Vec<&Vec<String>> = Vec::new();
    let mut kind_of = Vec::new();
    for items in slots {
        let known = kinds.iter().position(|k| *k == items).filter(|_| !mixed);
        kind_of.push(known.unwrap_or(kinds.len()));
        if known.is_none() {
            kinds.push(items);
        }
    }
    let picks: Vec<Vec<&String>> = if ways(&kinds) <= MAX_VARIANTS {
        kinds.iter().fold(vec![Vec::new()], |all, items| {
            all.iter().flat_map(|v: &Vec<&String>| items.iter().map(move |item| v.iter().copied().chain([item]).collect())).collect()
        })
    } else {
        // Side by side: the tags of a wood's parts sort alike, so oak planks meet the oak slab.
        let longest = kinds.iter().map(|k| k.len()).max().unwrap_or(0).min(MAX_VARIANTS);
        (0..longest).map(|n| kinds.iter().map(|k| &k[n % k.len()]).collect()).collect()
    };
    picks.iter().map(|pick| kind_of.iter().map(|k| pick[*k].clone()).collect()).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    Allowed,
    Refused,
}

/// The colony's saved answers and the stock it never uses up.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftRules {
    #[serde(default)]
    pub answers: BTreeMap<String, Answer>,
    #[serde(default)]
    pub keep: BTreeMap<String, u32>,
}

impl CraftRules {
    pub fn answer(&self, item: &str) -> Option<Answer> {
        self.answers.get(item).copied()
    }

    pub fn set(&mut self, item: &str, answer: Answer) {
        self.answers.insert(item.to_owned(), answer);
    }

    /// Takes the answer back: the colony asks again the next time it needs the item.
    pub fn revoke(&mut self, item: &str) -> bool {
        self.answers.remove(item).is_some()
    }

    pub fn set_keep(&mut self, item: &str, count: u32) {
        if count == 0 {
            self.keep.remove(item);
        } else {
            self.keep.insert(item.to_owned(), count);
        }
    }

    /// Stock that crafting may use: what is in stock less the kept amount.
    pub fn spare(&self, item: &str, stock: u32) -> u32 {
        stock.saturating_sub(self.keep.get(item).copied().unwrap_or(0))
    }
}

/// One recipe run `times` over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub candidate: Candidate,
    pub times: u32,
}

/// The cheapest way to make an item from stock: steps in the order they are done, and the stock they use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub uses: Counts,
}

#[derive(Clone)]
struct State {
    stock: Counts,
    uses: Counts,
    steps: Vec<Step>,
    cost: u32,
}

fn make(item: &str, need: u32, depth: usize, path: &mut Vec<String>, state: &mut State, cands: &mut dyn FnMut(&str) -> Vec<Candidate>) -> bool {
    let have = state.stock.get(item).copied().unwrap_or(0);
    let taken = have.min(need);
    if taken > 0 {
        *state.stock.get_mut(item).expect("counted above") -= taken;
        *state.uses.entry(item.to_owned()).or_default() += taken;
        state.cost += taken;
    }
    let rest = need - taken;
    if rest == 0 {
        return true;
    }
    if depth >= MAX_DEPTH || path.iter().any(|p| p == item) {
        return false;
    }
    path.push(item.to_owned());
    let mut best: Option<State> = None;
    let mut all = cands(item);
    all.retain(|c| c.recipe.output == item && c.recipe.count > 0);
    // What the stock allows at once comes first, so the wood at hand is not cut off by the limit.
    all.sort_by_cached_key(|c| c.recipe.inputs.iter().any(|(i, n)| state.stock.get(i).copied().unwrap_or(0) < *n));
    for cand in all.into_iter().take(MAX_CANDIDATES) {
        let times = rest.div_ceil(cand.recipe.count);
        let mut trial = state.clone();
        if cand.recipe.inputs.iter().all(|(i, n)| make(i, n * times, depth + 1, path, &mut trial, cands)) {
            trial.cost += times;
            let surplus = times * cand.recipe.count - rest;
            if surplus > 0 {
                *trial.stock.entry(item.to_owned()).or_default() += surplus;
            }
            trial.steps.push(Step { candidate: cand, times });
            if best.as_ref().is_none_or(|b| (trial.cost, trial.steps.len()) < (b.cost, b.steps.len())) {
                best = Some(trial);
            }
        }
    }
    path.pop();
    match best {
        Some(b) => {
            *state = b;
            true
        }
        None => false,
    }
}

/// The cheapest recipe chain that makes `count` of `item` from `stock` (already free of reserved and
/// kept stock). `None`: no chain, a loop only, or not enough stock.
pub fn solve(item: &str, count: u32, stock: &Counts, cands: &mut dyn FnMut(&str) -> Vec<Candidate>) -> Option<Plan> {
    let mut stock = stock.clone();
    stock.remove(item);
    let mut state = State { stock, uses: Counts::new(), steps: Vec::new(), cost: 0 };
    make(item, count, 0, &mut Vec::new(), &mut state, cands).then_some(Plan { steps: state.steps, uses: state.uses })
}

impl Plan {
    /// The first step whose inputs are all in stock now, and how many times (up to a trip's worth) it can run.
    pub fn runnable(&self, stock: &Counts) -> Option<(&Step, u32)> {
        self.steps.iter().find_map(|s| {
            let can = s.candidate.recipe.inputs.iter().map(|(i, n)| stock.get(i).copied().unwrap_or(0) / (*n).max(1)).min().unwrap_or(0);
            let times = can.min(s.times).min(MAX_TIMES);
            (times > 0).then_some((s, times))
        })
    }

    pub fn stations(&self) -> Vec<Station> {
        let mut out: Vec<Station> = Vec::new();
        for s in &self.steps {
            if !out.contains(&s.candidate.station) {
                out.push(s.candidate.station);
            }
        }
        out
    }
}

/// "oak_planks" as "Oak Planks".
pub fn title(item: &str) -> String {
    super::modules::item_name(item).split(' ').map(|w| {
        let mut c = w.chars();
        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    }).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(inputs: &[(&str, u32)], output: &str, count: u32, station: Station) -> Candidate {
        Candidate { recipe: Recipe { inputs: inputs.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect(), output: output.to_owned(), count, execution: None }, station }
    }

    fn book() -> Vec<Candidate> {
        vec![
            cand(&[("log", 1)], "planks", 4, Station::Hand),
            cand(&[("planks", 6)], "stairs", 4, Station::Table),
            cand(&[("planks", 2)], "stick", 4, Station::Hand),
            cand(&[("cobble", 1)], "stone", 1, Station::Furnace),
            cand(&[("stone", 1)], "cobble", 1, Station::Hand),
            cand(&[("planks", 1), ("stick", 1)], "fence", 3, Station::Table),
        ]
    }

    fn stock(items: &[(&str, u32)]) -> Counts {
        items.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect()
    }

    fn run(item: &str, n: u32, s: &Counts) -> Option<Plan> {
        solve(item, n, s, &mut |o| book().into_iter().filter(|c| c.recipe.output == o).collect())
    }

    #[test]
    fn one_step() {
        let p = run("stairs", 4, &stock(&[("planks", 6)])).unwrap();
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.steps[0].times, 1);
        assert_eq!(p.uses, stock(&[("planks", 6)]));
        assert_eq!(p.stations(), vec![Station::Table]);
    }

    #[test]
    fn three_steps_log_planks_stairs_in_order() {
        let p = run("stairs", 12, &stock(&[("log", 5)])).unwrap();
        let outs: Vec<&str> = p.steps.iter().map(|s| s.candidate.recipe.output.as_str()).collect();
        assert_eq!(outs, ["planks", "stairs"]);
        assert_eq!(p.steps[0].times, 5);
        assert_eq!(p.uses, stock(&[("log", 5)]));
        let deep = run("fence", 3, &stock(&[("log", 1)])).unwrap();
        let outs: Vec<&str> = deep.steps.iter().map(|s| s.candidate.recipe.output.as_str()).collect();
        assert_eq!(outs, ["planks", "stick", "fence"]);
    }

    #[test]
    fn furnace_step_counts() {
        let p = run("stone", 3, &stock(&[("cobble", 3)])).unwrap();
        assert_eq!(p.stations(), vec![Station::Furnace]);
    }

    #[test]
    fn stonecutter_step_counts() {
        let mut cands = book();
        cands.push(cand(&[("stone", 1)], "stone_bricks", 1, Station::Stonecutter));
        let p = solve("stone_bricks", 3, &stock(&[("stone", 3)]), &mut |o| {
            cands.iter().filter(|c| c.recipe.output == o).cloned().collect()
        })
        .unwrap();
        assert_eq!(p.stations(), vec![Station::Stonecutter]);
        assert_eq!(p.uses, stock(&[("stone", 3)]));
    }

    #[test]
    fn a_loop_between_recipes_is_never_taken() {
        assert!(run("stone", 1, &stock(&[])).is_none());
        assert!(run("cobble", 1, &stock(&[])).is_none());
    }

    #[test]
    fn not_enough_stock_fails() {
        assert!(run("stairs", 12, &stock(&[("log", 1)])).is_none());
        assert!(run("stairs", 4, &stock(&[])).is_none());
    }

    #[test]
    fn the_cheapest_recipe_from_stock_wins() {
        let mut cands = book();
        cands.push(cand(&[("gold", 1)], "stairs", 4, Station::Table));
        let s = stock(&[("planks", 6), ("gold", 1)]);
        let p = solve("stairs", 4, &s, &mut |o| cands.iter().filter(|c| c.recipe.output == o).cloned().collect()).unwrap();
        assert_eq!(p.uses, stock(&[("gold", 1)]));
    }

    #[test]
    fn kept_and_reserved_stock_is_not_used() {
        let mut rules = CraftRules::default();
        rules.set_keep("log", 16);
        assert_eq!(rules.spare("log", 18), 2);
        assert_eq!(rules.spare("log", 10), 0);
        let free = stock(&[("log", rules.spare("log", 16))]);
        assert!(run("stairs", 4, &free).is_none());
        rules.set_keep("log", 0);
        assert_eq!(rules.spare("log", 16), 16);
    }

    #[test]
    fn each_permission_is_remembered_and_revoked() {
        let mut r = CraftRules::default();
        assert_eq!(r.answer("stairs"), None);
        r.set("stairs", Answer::Allowed);
        r.set("fence", Answer::Refused);
        assert_eq!(r.answer("stairs"), Some(Answer::Allowed));
        assert_eq!(r.answer("fence"), Some(Answer::Refused));
        r.set("fence", Answer::Allowed);
        assert_eq!(r.answer("fence"), Some(Answer::Allowed));
        assert!(r.revoke("stairs"));
        assert!(!r.revoke("stairs"));
        assert_eq!(r.answer("stairs"), None);
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<CraftRules>(&json).unwrap(), r);
        assert_eq!(serde_json::from_str::<CraftRules>("{}").unwrap(), CraftRules::default());
    }

    #[test]
    fn runnable_picks_the_first_step_that_has_its_inputs() {
        let p = run("stairs", 12, &stock(&[("log", 5)])).unwrap();
        let (s, times) = p.runnable(&stock(&[("log", 5)])).unwrap();
        assert_eq!((s.candidate.recipe.output.as_str(), times), ("planks", 5));
        let (s, times) = p.runnable(&stock(&[("planks", 20)])).unwrap();
        assert_eq!((s.candidate.recipe.output.as_str(), times), ("stairs", 3));
        assert!(p.runnable(&stock(&[])).is_none());
    }

    fn tag(of: &str, n: usize) -> Vec<String> {
        (0..n).map(|k| format!("wood_{k:02}_{of}")).collect()
    }

    #[test]
    fn a_tag_in_many_slots_gives_one_variant_an_item() {
        let (planks, slabs) = (tag("planks", 12), tag("slab", 12));
        // Sticks, a crafting table, a chest.
        for n in [2, 4, 8] {
            let all = variants(&vec![planks.clone(); n]);
            assert_eq!(all.len(), 12, "{n}");
            assert!(all.iter().zip(&planks).all(|(v, p)| v.len() == n && v.iter().all(|i| i == p)));
        }
        // A furnace of three stones; charcoal from forty logs.
        assert_eq!(variants(&vec![tag("stone", 3); 8]).len(), 3);
        assert_eq!(variants(&[tag("log", 40)]).len(), 40);
        // A bed: planks beside plain wool.
        let bed = variants(&[vec!["wool".into()], planks[..].to_vec(), planks.clone()]);
        assert!(bed.len() == 12 && bed.iter().all(|v| v[0] == "wool" && v[1] == v[2]));
        // A barrel: each wood with its own slab.
        let barrel = variants(&[planks.clone(), slabs.clone(), planks.clone()]);
        assert_eq!(barrel.len(), 12);
        assert!((0..12).all(|k| barrel[k] == [planks[k].clone(), slabs[k].clone(), planks[k].clone()]));
    }

    #[test]
    fn small_tags_still_mix_and_nothing_makes_nothing() {
        assert_eq!(variants(&vec![tag("coal", 2); 3]).len(), 8);
        assert_eq!(variants(&[]), [Vec::<String>::new()]);
        assert!(variants(&[tag("coal", 2), Vec::new()]).is_empty());
        assert_eq!(variants(&[tag("any", 500)]).len(), MAX_VARIANTS);
    }

    #[test]
    fn the_wood_in_stock_is_found_past_the_candidate_limit() {
        let mut cands = |item: &str| if item == "stick" { tag("planks", 12).iter().map(|p| cand(&[(p, 2)], "stick", 4, Station::Hand)).collect() } else { Vec::new() };
        let plan = solve("stick", 4, &stock(&[("wood_11_planks", 2)]), &mut cands).unwrap();
        assert_eq!(plan.uses, stock(&[("wood_11_planks", 2)]));
    }

    #[test]
    fn titles_read_well() {
        assert_eq!(title("minecraft:oak_stairs"), "Oak Stairs");
    }
}
