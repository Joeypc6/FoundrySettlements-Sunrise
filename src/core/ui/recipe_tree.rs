//! #712 "How we make it": the planner's tree (`core::recipes::plan`) for one missing item as paper rows.

use super::paper::{Row, RowButton, Rows, Tone};
use super::registry::SectionDef;
use super::sheet::{NO_TAB, Sheet, goods_tip};
use super::view::{Body, Txt};
use crate::core::camp::{Camp, TaskKind};
use crate::core::craft_permission::Answer;
use crate::core::jobs::JobKey;
use crate::core::modules::{Scope, item_name};
use crate::core::recipes::plan::{Allocation, Blocker, Machine, PartialNode, Plan, Preview, Source, Stack, preview};
use crate::core::recipes::jobs::{CraftJob, Requester};
use crate::core::recipes::{BlockId, Ingredient, Metadata, RecipeRegistry, TagMembership};
use crate::core::screens::{Click, Screen};
use crate::core::{Counts, Pos, Reason, World, work_orders_ui as wo};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

/// The most of one item the window plans or orders.
pub const MAX_AMOUNT: u32 = 1000;
/// The planner runs on the server thread, so it gets half a tick.
const PLAN_BUDGET: Duration = Duration::from_millis(25);
/// How deep the station search follows recipe inputs.
const STATION_DEPTH: usize = 8;
const STATION_IDS: usize = 500;

/// What a tree is about, by stable ids so a redraw never shows another item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeRef {
    Request(u32),
    Missing { order: u32, hash: u64 },
}

/// The built rows of one tree (`Live::make`).
#[derive(Clone, Debug, PartialEq)]
pub struct MakeLive {
    pub item: String,
    pub amount: u32,
    pub rows: Vec<Row>,
    pub offer: Offer,
}

/// What the tree window can do about its item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Nothing,
    /// The plan works: the player may order it.
    Order,
    /// A job already makes it; `cancel` names a player's order.
    Making { cancel: Option<u32> },
}

pub fn hash(item: &str) -> u64 {
    let mut h = DefaultHasher::new();
    item.hash(&mut h);
    h.finish()
}

/// The item and amount `target` still stands for; `None` once it is gone.
pub fn resolve(camp: &Camp, target: RecipeRef) -> Option<(String, u32)> {
    match target {
        RecipeRef::Request(id) => camp.modules.board.list(Scope::Open).into_iter().find(|r| r.id == id).map(|r| (r.item.clone(), r.qty)),
        RecipeRef::Missing { order, hash: wanted } => {
            camp.order_missing(order).iter().find(|(item, _)| hash(item) == wanted).cloned()
        }
    }
}

/// The server's half: the colony's free stock and real stations, planned into rows.
pub fn gather(camp: &Camp, w: &dyn World, registry: Option<&RecipeRegistry>, target: RecipeRef) -> Option<MakeLive> {
    let (item, amount) = resolve(camp, target)?;
    let mut stock = camp.craft_stock(w);
    let job = camp.craft_jobs.iter().find(|j| j.item == item);
    // What the open job holds is still there for this tree.
    for (held, n) in job.iter().flat_map(|j| &j.held) {
        *stock.entry(held.clone()).or_default() += n;
    }
    stock.remove(&item);
    let mut machines = Vec::new();
    for kind in registry.map_or_else(BTreeSet::new, |r| stations_wanted(r, &item)) {
        let at: Option<Pos> = match kind.as_str() {
            "minecraft:crafting_table" => camp.rt.tables.first().copied(),
            "minecraft:furnace" => camp.rt.smelters.first().copied(),
            _ => None,
        }
        .or_else(|| camp.block_station_at(w, &kind, &mut None));
        if let Some(at) = at {
            machines.push(Machine { id: format!("{kind}@{at:?}"), kind: BlockId(kind) });
        }
    }
    let (rows, works) = tree_rows(camp, registry, &item, amount, &stock, &machines);
    let offer = match job {
        Some(job) => Offer::Making { cancel: cancellable(job) },
        None if works => Offer::Order,
        None => Offer::Nothing,
    };
    Some(MakeLive { item, amount, rows, offer })
}

fn ids(registry: &RecipeRegistry, ingredient: &Ingredient, out: &mut BTreeSet<String>) {
    let generation = registry.graph().generation;
    let members = match ingredient {
        Ingredient::Item { id, .. } | Ingredient::Fluid { id, .. } => {
            out.insert(id.clone());
            return;
        }
        Ingredient::ItemTag(tag) => registry.resolve_item_tag(generation, tag),
        Ingredient::FluidTag(tag) => registry.resolve_fluid_tag(generation, tag),
        Ingredient::AnyOf(parts) | Ingredient::AllOf(parts) => {
            parts.iter().for_each(|p| ids(registry, p, out));
            return;
        }
        Ingredient::Difference { base, .. } => return ids(registry, base, out),
        Ingredient::Unknown => return,
    };
    if let Ok(TagMembership::Members(members)) = members {
        out.extend(members.iter().cloned());
    }
}

/// The station kinds of every recipe that can feed `item`, so only those are searched for.
pub fn stations_wanted(registry: &RecipeRegistry, item: &str) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = [item.to_owned()].into();
    let mut frontier = seen.clone();
    let mut stations = BTreeSet::new();
    for _ in 0..STATION_DEPTH {
        let mut next = BTreeSet::new();
        for recipe in &registry.graph().recipes {
            let feeds = recipe.outputs.iter().flatten().any(|o| matches!(&o.ingredient, Ingredient::Item { id, .. } | Ingredient::Fluid { id, .. } if frontier.contains(id)));
            if !feeds {
                continue;
            }
            stations.extend(recipe.station.iter().map(|s| s.0.clone()));
            for input in recipe.inputs.iter().flatten() {
                ids(registry, &input.ingredient, &mut next);
            }
        }
        next.retain(|id| !seen.contains(id));
        if next.is_empty() || seen.len() >= STATION_IDS {
            break;
        }
        seen.extend(next.iter().cloned());
        frontier = next;
    }
    stations
}

fn k(key: &str) -> Txt {
    Txt::key(&format!("ui.foundry_settlements.{key}"))
}

fn fill(key: &str, args: Vec<Txt>) -> Txt {
    Txt::Key { key: format!("ui.foundry_settlements.{key}"), args }
}

/// The icon and name of what an ingredient accepts.
fn shown(registry: &RecipeRegistry, ingredient: &Ingredient) -> (String, Txt) {
    let generation = registry.graph().generation;
    let (tag, members) = match ingredient {
        Ingredient::Item { id, .. } | Ingredient::Fluid { id, .. } => return (id.clone(), Txt::item(id)),
        Ingredient::ItemTag(tag) => (tag, registry.resolve_item_tag(generation, tag)),
        Ingredient::FluidTag(tag) => (tag, registry.resolve_fluid_tag(generation, tag)),
        Ingredient::AnyOf(parts) | Ingredient::AllOf(parts) => {
            return parts.first().map_or_else(|| (String::new(), k("make_unknown")), |p| shown(registry, p));
        }
        Ingredient::Difference { base, .. } => return shown(registry, base),
        Ingredient::Unknown => return (String::new(), k("make_unknown")),
    };
    let icon = match members {
        Ok(TagMembership::Members(m)) => m.first().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    (icon, fill("make_any", vec![Txt::lit(item_name(tag))]))
}

fn amount_text(n: u64) -> Txt {
    Txt::lit(format!("x{n}"))
}

fn worker<'a>(camp: &'a Camp, item: &str) -> Option<&'a str> {
    camp.colonists
        .iter()
        .find(|c| {
            c.task.as_ref().is_some_and(|t| match &t.kind {
                TaskKind::Job(JobKey::Make { item: i } | JobKey::Prepare { item: i } | JobKey::Craft { item: i }) => i == item,
                TaskKind::Job(JobKey::CraftStep { job, step, .. }) => camp.craft_step_makes(*job, *step, item),
                TaskKind::Job(JobKey::MachineRun { run }) => camp.machine_runs.iter().any(|r| r.id == *run && r.batch.outputs.iter().any(|(i, _)| i == item)),
                _ => false,
            })
        })
        .map(|c| c.name.as_str())
}

fn crafter_status(camp: &Camp, item: &str) -> (Txt, Tone) {
    if let Some(name) = worker(camp, item) {
        return (fill("make_worker", vec![Txt::lit(name)]), Tone::Good);
    }
    // A player's order needs no permission.
    if camp.craft_jobs.iter().any(|j| matches!(j.requester, Requester::Player(_)) && j.makes(item)) {
        return (k("make_no_worker"), Tone::Muted);
    }
    match camp.crafting.answer(item) {
        None => (k("make_waiting"), Tone::Bad),
        Some(Answer::Refused) => (k("make_refused"), Tone::Bad),
        Some(Answer::Allowed) => (k("make_no_worker"), Tone::Muted),
    }
}

fn no_power() -> Txt {
    Txt::from(Reason::NoPower.line())
}

fn cancellable(job: &CraftJob) -> Option<u32> {
    matches!(job.requester, Requester::Player(_)).then_some(job.id)
}

fn line(icon: &str, name: Txt, sub: Txt, amount: u64, tone: Tone) -> Row {
    goods_tip(icon, name, sub, amount_text(amount), tone, None)
}

fn plan_rows(camp: &Camp, registry: &RecipeRegistry, plan: &Plan) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut molds: BTreeMap<&str, Vec<&Ingredient>> = BTreeMap::new();
    for (index, step) in plan.steps.iter().enumerate() {
        let station = step.machine.kind.0.as_str();
        rows.push(Row::Header(fill("make_step", vec![Txt::lit((index + 1).to_string()), Txt::item(station)])));
        if camp.station_unpowered(station) {
            rows.push(Row::text(no_power(), Tone::Bad));
        }
        let held: Vec<&Ingredient> = step.allocations.iter().filter(|a| a.reusable).map(|a| &a.stack.ingredient).collect();
        if !held.is_empty() {
            let before = molds.insert(&step.machine.id, held.clone());
            if before.is_some_and(|b| b.len() != held.len() || held.iter().any(|i| !b.contains(i))) {
                rows.push(Row::text(k("make_mold_swap"), Tone::Bad));
            }
        }
        let mut inputs: Vec<(&Allocation, u64)> = Vec::new();
        for a in &step.allocations {
            match inputs.iter_mut().find(|(b, _)| b.stack.ingredient == a.stack.ingredient && b.source == a.source && b.reusable == a.reusable) {
                Some((_, n)) => *n += a.stack.amount,
                None => inputs.push((a, a.stack.amount)),
            }
        }
        for (a, n) in inputs {
            let (icon, name) = shown(registry, &a.stack.ingredient);
            let from = match &a.source {
                Source::Stock(_) => k("make_from_stock"),
                Source::Step(i) => fill("make_from_step", vec![Txt::lit((i + 1).to_string())]),
                Source::Gather(_) => k("make_gathered"),
            };
            let sub = if a.reusable { Txt::Template { en: "%s - %s".into(), args: vec![k("make_mold"), from] } } else { from };
            rows.push(line(&icon, name, sub, n, Tone::Muted));
        }
        for out in &step.outputs {
            let (icon, name) = shown(registry, &out.ingredient);
            let (sub, tone) = crafter_status(camp, &icon);
            rows.push(line(&icon, Txt::Template { en: "→ %s".into(), args: vec![name] }, sub, out.amount, tone));
        }
    }
    if plan.steps.is_empty() {
        rows.push(Row::text(k("make_from_stock"), Tone::Good));
    }
    rows
}

fn blocked_below(node: &PartialNode) -> bool {
    node.children().iter().any(|c| c.blocker().is_some() || blocked_below(c))
}

fn why(registry: &RecipeRegistry, blocker: &Blocker, has_recipe: bool) -> Txt {
    match blocker {
        Blocker::MissingStation(station) => fill("make_no_machine", vec![Txt::item(&station.0)]),
        Blocker::InsufficientStock(_) => k("make_short"),
        Blocker::NoKnownProducer(_) => k("make_no_recipe"),
        Blocker::UnknownSemantics | Blocker::EmptyCandidates if !has_recipe => k("make_no_recipe"),
        Blocker::UnknownSemantics | Blocker::EmptyCandidates => k("make_unread"),
        Blocker::Cycle(i) => fill("make_loop", vec![shown(registry, i).1]),
        Blocker::SearchLimit | Blocker::Overflow => k("make_limit"),
        Blocker::PendingGeneration | Blocker::StaleGeneration { .. } => k("make_loading"),
    }
}

fn partial_rows(camp: &Camp, registry: &RecipeRegistry, node: &PartialNode, depth: usize, rows: &mut Vec<Row>) {
    let (icon, name) = shown(registry, node.requirement());
    let station = node
        .recipe_id()
        .and_then(|id| registry.graph().recipes.iter().find(|r| r.id == id))
        .and_then(|r| r.station.as_ref());
    let (sub, tone) = match node.blocker().filter(|_| !blocked_below(node)) {
        Some(blocker) => (why(registry, blocker, node.recipe_id().is_some()), Tone::Bad),
        None => match station {
            Some(s) if camp.station_unpowered(&s.0) => (no_power(), Tone::Bad),
            Some(s) => (fill("make_made_at", vec![Txt::item(&s.0)]), Tone::Muted),
            None => (k("make_ready"), Tone::Good),
        },
    };
    let title = if depth == 0 { name } else { Txt::Template { en: format!("{}%s", "> ".repeat(depth.min(4))), args: vec![name] } };
    rows.push(line(&icon, title, sub, node.amount(), tone));
    for child in node.children() {
        partial_rows(camp, registry, child, depth + 1, rows);
    }
}

/// The rows for making `amount` of `item` from `stock` at `machines`, and whether that works.
pub fn tree_rows(camp: &Camp, registry: Option<&RecipeRegistry>, item: &str, amount: u32, stock: &Counts, machines: &[Machine]) -> (Vec<Row>, bool) {
    let Some(registry) = registry else { return (vec![Row::text(k("make_loading"), Tone::Muted)], false) };
    let exact = |id: &str| Ingredient::Item { id: id.to_owned(), metadata: Metadata::Exact { components: None, damage: None } };
    let stock: Vec<Stack> = stock.iter().filter(|(_, n)| **n > 0).map(|(id, n)| Stack { ingredient: exact(id), amount: u64::from(*n) }).collect();
    let target = Ingredient::Item { id: item.to_owned(), metadata: Metadata::IdOnly };
    let amount = u64::from(amount.clamp(1, MAX_AMOUNT));
    match preview(Some(registry), registry.graph().generation, target, amount, &stock, &[], machines, PLAN_BUDGET) {
        Preview::Executable(plan) => (plan_rows(camp, registry, &plan), !plan.steps.is_empty()),
        Preview::Blocked(tree) => {
            let mut rows = vec![Row::Header(k("make_blocked"))];
            partial_rows(camp, registry, tree.root(), 0, &mut rows);
            (rows, false)
        }
    }
}

fn item_qty(item: &str, qty: u32) -> Txt {
    Txt::Key { key: "screen.foundry_settlements.req_name".into(), args: vec![Txt::item(item), Txt::lit(qty.to_string())] }
}

fn show_row(b: &mut Rows, item: &str, qty: u32, target: RecipeRef) {
    let button = RowButton { label: k("make_show"), tip: Some(k("make_hint")), right: false, enabled: true, marked: false };
    let row = Row::Goods { icon: item.to_owned(), title: Txt::item(item), sub: Txt::lit(""), value: amount_text(u64::from(qty)), tone: Tone::Muted, buttons: vec![button], tip: None };
    b.act(row, Click::Open(Screen::Recipe(target)));
}

/// One open crafting job: who is on it, and a button to stop a player's order.
fn job_row(b: &mut Rows, job: &CraftJob) {
    let (sub, tone) = if b.camp.craft_job_unpowered(job) {
        (no_power(), Tone::Bad)
    } else {
        match worker(b.camp, &job.item) {
            Some(name) => (fill("make_worker", vec![Txt::lit(name)]), Tone::Good),
            None => (k("make_making"), Tone::Muted),
        }
    };
    let value = amount_text(u64::from(job.count));
    let Some(id) = cancellable(job) else {
        b.push(goods_tip(&job.item, Txt::item(&job.item), sub, value, tone, None));
        return;
    };
    let click = Click::CraftCancel { id };
    let button = RowButton { label: k("wo_cancel_short"), tip: None, right: false, enabled: b.allowed(&click), marked: false };
    let row = Row::Goods { icon: job.item.clone(), title: Txt::item(&job.item), sub, value, tone, buttons: vec![button], tip: None };
    b.act(row, click);
}

/// What is still missing, for one order or for the whole colony.
pub(super) fn list_page(mut b: Rows<'_>, only: Option<u32>) -> Sheet<'_> {
    let camp = b.camp;
    let mut orders: Vec<_> = camp.orders.iter().filter(|o| !o.done && only.is_none_or(|id| o.id == id)).collect();
    orders.sort_by_key(|o| o.id);
    let mut any = false;
    for order in orders {
        let missing = camp.order_missing(order.id);
        if missing.is_empty() {
            continue;
        }
        any = true;
        b.push(Row::Header(Txt::from(wo::title(order))));
        for (item, n) in missing {
            show_row(&mut b, item, *n, RecipeRef::Missing { order: order.id, hash: hash(item) });
        }
    }
    if only.is_none() && !camp.craft_jobs.is_empty() {
        any = true;
        b.push(Row::Header(k("make_jobs")));
        for job in &camp.craft_jobs {
            job_row(&mut b, job);
        }
    }
    let requests = camp.modules.board.list(Scope::Open);
    if only.is_none() && !requests.is_empty() {
        any = true;
        b.push(Row::Header(k("make_list_requests")));
        for r in requests {
            show_row(&mut b, &r.item, r.qty, RecipeRef::Request(r.id));
        }
    }
    if !any {
        b.push(Row::text(k("make_list_none"), Tone::Muted));
    }
    let back = if only.is_some() { Screen::WorkOrders(0) } else { Screen::Orders };
    Sheet { rows: b, title: k("make_list_title"), sub: Txt::lit(""), tab: NO_TAB, row_h: 20, back, body: Body::Bench }
}

/// The tree of one missing item; `None` once it is no longer missing.
pub(super) fn page<'a>(mut b: Rows<'a>, live: Option<&MakeLive>, target: RecipeRef) -> Option<Sheet<'a>> {
    let live = live?;
    match live.offer {
        Offer::Order => b.button(None, k("make_now"), None, Click::CraftOrder { target }, true, false),
        Offer::Making { cancel } => {
            b.push(Row::text(k("make_making"), Tone::Good));
            if let Some(id) = cancel {
                b.button(None, k("wo_cancel_short"), None, Click::CraftCancel { id }, true, false);
            }
        }
        Offer::Nothing => {}
    }
    for row in &live.rows {
        b.push(row.clone());
    }
    let back = match target {
        RecipeRef::Request(_) => Screen::Requests,
        RecipeRef::Missing { order, .. } => Screen::MakeList(Some(order)),
    };
    Some(Sheet { rows: b, title: k("make_title"), sub: item_qty(&live.item, live.amount), tab: NO_TAB, row_h: 20, back, body: Body::Bench })
}

pub const SECTION: SectionDef = SectionDef {
    tab: super::sheet::ORDERS.id,
    order: 890,
    header: None,
    visible: |_| true,
    build: |b, _| b.button(None, k("make_title"), None, Click::Open(Screen::MakeList(None)), true, false),
};

#[cfg(test)]
#[path = "recipe_tree_tests.rs"]
mod tests;
