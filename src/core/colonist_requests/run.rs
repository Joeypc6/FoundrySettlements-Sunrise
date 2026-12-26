//! Raising requests for real reasons, answering them, keeping and breaking promises.

use super::book::{LogEntry, OpenRequest, Outcome, Promise, RequestBook, Target, GAP, MAX_OPEN};
use super::def::{AnswerDef, AnswerKind, Asker, Condition, Effect, Registry, RequestDef, Who};
use super::direction;
use crate::core::camp::Camp;
use crate::core::permissions::Action;
use crate::core::recreation::roll;
use crate::core::thoughts::{DEFAULT_MULT, ThoughtDef};
use crate::core::traders::DAY;
use crate::core::ColonistId;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A signal older than this (3 minutes) no longer counts as a reason.
pub const SIGNAL_TTL: u64 = 3_600;
/// Ticks between looks for a new request (10 seconds).
pub const CHECK_EVERY: u64 = 200;

pub const KEPT: ThoughtDef = ThoughtDef {
    key: "request_kept",
    lang: "thought.foundry_settlements.request_kept",
    en: "A promise was kept",
    raw: 6,
    span: 3 * DAY,
    stack_limit: 2,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

pub const BROKEN: ThoughtDef = ThoughtDef {
    key: "request_broken",
    lang: "thought.foundry_settlements.request_broken",
    en: "A promise was broken",
    raw: -6,
    span: 3 * DAY,
    stack_limit: 2,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// The cost of a refusal: small, short and never stacking.
pub const REFUSED: ThoughtDef = ThoughtDef {
    key: "request_refused",
    lang: "thought.foundry_settlements.request_refused",
    en: "A request was refused",
    raw: -2,
    span: DAY,
    stack_limit: 1,
    stack_mult: DEFAULT_MULT,
    nullified_by: &[],
};

/// A reason some other planner of the colony saw (a build short of logs, a missing mine).
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub name: String,
    pub who: Option<ColonistId>,
    /// A lang key for the request's second `%s`; may be empty.
    pub detail: String,
    /// What the reason is about (a food's item id); may be empty.
    pub subject: String,
    pub craft: Option<super::super::craft_orders::CraftAsk>,
    pub at: u64,
}

/// What the request system keeps outside the save.
#[derive(Clone, Debug, Default)]
pub struct RequestRt {
    pub signals: Vec<Signal>,
    pub next_check: u64,
    /// Requests raised since the engine last told the managers.
    pub notices: Vec<u32>,
    /// The player whose answer asked for the mine-zone tool.
    pub mine_spot: Option<u128>,
    /// The player whose answer asked for the build tool, and the build menu entry.
    pub build_spot: Option<(u128, String)>,
    /// Huts whose upgrade an answer asked for; the engine orders them with the styled blueprints.
    pub upgrades: Vec<u32>,
    /// A player who opened the build tool for a hut of this work wants a place suggested.
    pub suggest: Vec<(u128, crate::core::Work)>,
    /// Answers that could not do what they promised, for the player who gave them.
    pub failed: Vec<(u128, crate::core::Line)>,
    /// The loaded kinds with a craft question for each of these items, and the kinds it was made from.
    kinds: Option<(BTreeSet<String>, Arc<Registry>, Arc<Registry>)>,
}

/// The items `camp`'s signals, requests and answers name a craft question for.
fn craft_items(camp: &Camp) -> BTreeSet<String> {
    let signals = camp.rt.asks.signals.iter().map(|s| s.name.as_str());
    let kinds = camp.asks.open.iter().map(|r| r.kind.as_str()).chain(camp.asks.log.iter().map(|r| r.kind.as_str()));
    signals.chain(kinds).filter_map(super::def::craft_item).collect()
}

/// The `loaded` kinds and `camp`'s own craft questions. Made anew only when either changed.
pub fn kinds_of(camp: &Camp, loaded: &Arc<Registry>) -> Arc<Registry> {
    let items = craft_items(camp);
    if items.is_empty() {
        return Arc::clone(loaded);
    }
    if let Some((_, _, made)) = camp.rt.asks.kinds.as_ref().filter(|(of, from, _)| *of == items && Arc::ptr_eq(from, loaded)) {
        return Arc::clone(made);
    }
    let mut all = Registry::clone(loaded);
    for item in &items {
        all.add_craft_item(item);
    }
    Arc::new(all)
}

/// [`kinds_of`], kept for the next look.
pub fn keep_kinds(camp: &mut Camp, loaded: &Arc<Registry>) -> Arc<Registry> {
    let made = kinds_of(camp, loaded);
    if !Arc::ptr_eq(&made, loaded) && !camp.rt.asks.kinds.as_ref().is_some_and(|k| Arc::ptr_eq(&k.2, &made)) {
        camp.rt.asks.kinds = Some((craft_items(camp), Arc::clone(loaded), Arc::clone(&made)));
    }
    made
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestError {
    UnknownKind,
    NotAllowed,
    NoSuchOpen,
    NoSuchAnswer,
    NoAsker,
    AlreadyOpen,
    NothingToChange,
    NotAFood,
}

/// Records why a colony wants something; the same name replaces the last signal.
pub fn raise_signal(camp: &mut Camp, name: &str, who: Option<ColonistId>, detail: &str, now: u64) {
    raise_signal_for(camp, name, who, detail, "", now);
}

/// Like [`raise_signal`], for a reason about one thing (`subject`, such as a food's item id).
pub fn raise_signal_for(camp: &mut Camp, name: &str, who: Option<ColonistId>, detail: &str, subject: &str, now: u64) {
    let rt = &mut camp.rt.asks;
    rt.signals.retain(|s| s.name != name);
    rt.signals.push(Signal { name: name.to_owned(), who, detail: detail.to_owned(), subject: subject.to_owned(), craft: None, at: now });
}

fn fresh_signal<'a>(camp: &'a Camp, name: &str, now: u64) -> Option<&'a Signal> {
    camp.rt.asks.signals.iter().find(|s| s.name == name && now.saturating_sub(s.at) <= SIGNAL_TTL)
}

use super::measure::{adults, buildings};

pub fn holds(camp: &Camp, condition: &Condition, now: u64) -> bool {
    match condition {
        Condition::Signal { name } => fresh_signal(camp, name, now).is_some(),
        Condition::ColonistsAtLeast { n } => adults(camp) >= *n,
        Condition::BuildingBelow { building, count } => buildings(camp, building) < *count,
        Condition::All { of } => of.iter().all(|c| holds(camp, c, now)),
        Condition::Seen { event, within_days } => direction::seen_within(camp, event, *within_days, now),
        Condition::WealthAtLeast { n } => camp.colony_wealth() >= *n as f32,
        Condition::Skilled { work, level } => direction::skilled(camp, work, *level),
        Condition::TraitAmong { traits } => direction::trait_among(camp, traits),
        Condition::NoDirection { rest_days } => direction::free_to_ask(camp, *rest_days, now),
        Condition::CanHire { work } => super::measure::hire_candidate(camp, work).is_some(),
        Condition::CanUpgrade { building } => super::measure::upgradable(camp, building).is_some(),
    }
}

fn first_signal(condition: &Condition) -> Option<&str> {
    match condition {
        Condition::Signal { name } => Some(name),
        Condition::All { of } => of.iter().find_map(first_signal),
        _ => None,
    }
}

/// The colonist who asks: a hired one of the topic's works first, else anyone if the kind allows it.
pub fn pick_asker(camp: &Camp, asker: &Asker, preferred: Option<ColonistId>) -> Option<(ColonistId, String)> {
    let adult = |c: &&crate::core::camp::Colonist| c.prisoner.is_none() && c.child_until.is_none();
    let works: Vec<_> = asker.works.iter().filter_map(|w| crate::core::Work::parse(w)).collect();
    let by_work = camp.colonists.iter().filter(adult).find(|c| c.hired.is_some_and(|w| works.contains(&w)));
    let preferred = preferred.and_then(|id| camp.colonists.iter().filter(adult).find(|c| c.id == id));
    let any = || asker.fallback_any.then(|| camp.colonists.iter().find(adult)).flatten();
    by_work.or(preferred).or_else(any).map(|c| (c.id, c.name.clone()))
}

/// Raids and fires are no time for wishes.
fn quiet(camp: &Camp) -> bool {
    camp.raids.active.is_none() && camp.fires.fires.is_empty()
}

fn off_cooldown(book: &RequestBook, def: &RequestDef, now: u64) -> bool {
    let wait = u64::from(def.file.cooldown_days) * DAY;
    book.last.get(&def.id).is_none_or(|t| now.saturating_sub(*t) >= wait)
}

/// The kinds that could be asked now: condition true, off cooldown, not refused for good, an asker at hand.
pub fn eligible<'a>(camp: &Camp, reg: &'a Registry, now: u64) -> Vec<&'a RequestDef> {
    reg.all()
        .filter(|d| d.file.weight > 0.0)
        .filter(|d| !camp.asks.is_open(&d.id) && !camp.asks.never.contains(&d.id))
        .filter(|d| !camp.asks.promises.iter().any(|p| p.kind == d.id))
        .filter(|d| off_cooldown(&camp.asks, d, now))
        .filter(|d| holds(camp, &d.file.condition, now))
        .filter(|d| pick_asker(camp, &d.file.asker, None).is_some())
        .collect()
}

fn raise(camp: &mut Camp, def: &RequestDef, now: u64) -> Option<u32> {
    let signal = first_signal(&def.file.condition).and_then(|n| fresh_signal(camp, n, now)).cloned();
    let (asker, name) = pick_asker(camp, &def.file.asker, signal.as_ref().and_then(|s| s.who))?;
    let id = camp.asks.next();
    camp.asks.open.push(OpenRequest { id, kind: def.id.clone(), asker, name, detail: signal.as_ref().map(|s| s.detail.clone()).unwrap_or_default(), subject: signal.as_ref().map(|s| s.subject.clone()).unwrap_or_default(), craft: signal.and_then(|s| s.craft), raised: now });
    camp.asks.last.insert(def.id.clone(), now);
    camp.asks.last_any = Some(now);
    camp.rt.asks.notices.push(id);
    Some(id)
}

/// Forces one request out for tests: no condition, pause or limit, but never twice at once.
pub fn fire(camp: &mut Camp, reg: &Registry, id: &str, now: u64) -> Result<u32, RequestError> {
    let def = reg.get(id).ok_or(RequestError::UnknownKind)?;
    if camp.asks.is_open(&def.id) {
        return Err(RequestError::AlreadyOpen);
    }
    raise(camp, def, now).ok_or(RequestError::NoAsker)
}

fn mood(camp: &mut Camp, thought: &str, who: Who, asker: Option<ColonistId>, now: u64) {
    let Some(def) = crate::core::thoughts::find(thought) else { return };
    for c in camp.colonists.iter_mut().filter(|c| c.prisoner.is_none()) {
        if who == Who::All || Some(c.id) == asker {
            c.thoughts.add(def, now, &c.traits);
        }
    }
}

fn apply(camp: &mut Camp, effects: &[Effect], asker: Option<ColonistId>, subject: &str, player: Option<u128>, now: u64) -> Vec<String> {
    let mut prioritized = Vec::new();
    use crate::core::{mine_ask, wood_permission as wood};
    for effect in effects {
        match effect {
            Effect::Mood { thought, who } => mood(camp, thought, *who, asker, now),
            Effect::SetWood { scope, answer } => {
                if let (Some(scope), Some(answer)) = (wood::Scope::parse(scope), wood::Answer::parse(answer)) {
                    camp.wood.set(scope, answer, now);
                }
            }
            Effect::SetMine { answer } => {
                if let Some(answer) = mine_ask::Answer::parse(answer) {
                    camp.mining.set(answer, now);
                }
            }
            Effect::MineSpot {} => camp.rt.asks.mine_spot = player,
            Effect::SetDirection { direction, lost } => {
                direction::start(camp, direction, lost, now);
            }
            Effect::IgnoreWay { direction } => direction::ignore(camp, direction, now),
            Effect::ForbidFood {} if !subject.is_empty() => camp.diet.forbid(subject),
            Effect::AllowFood {} if !subject.is_empty() => camp.diet.allow(subject),
            Effect::ForbidFood {} | Effect::AllowFood {} => {}
            Effect::OpenBuild { entry } => {
                camp.rt.asks.build_spot = player.map(|p| (p, entry.clone()));
                let work = entry.strip_prefix("hut:").and_then(crate::core::Work::parse);
                camp.rt.asks.suggest.extend(player.zip(work));
            }
            Effect::Prioritize { building } => {
                prioritized.push(building.clone());
            }
            Effect::Hire { work } => {
                if let (Some(id), Some(work)) = (super::measure::hire_candidate(camp, work), crate::core::Work::parse(work)) {
                    if let Err(line) = camp.hire(id, work) {
                        camp.rt.asks.failed.extend(player.map(|p| (p, line)));
                    }
                } else {
                    camp.rt.asks.failed.extend(player.map(|p| (p, crate::line!("message.foundry_settlements.ask_hire_failed", "Nobody could be hired for that job."))));
                }
            }
            Effect::Upgrade { building } => {
                if let Some(wp) = super::measure::upgradable(camp, building) {
                    camp.rt.asks.upgrades.push(wp);
                } else {
                    camp.rt.asks.failed.extend(player.map(|p| (p, crate::line!("message.foundry_settlements.ask_upgrade_failed", "No hut can be upgraded right now."))));
                }
            }
            Effect::SetCraft { answer } => {
                match answer.as_str() {
                    "allow" if !subject.is_empty() => camp.answer_craft(subject, Some(crate::core::craft_permission::Answer::Allowed)),
                    "deny" if !subject.is_empty() => camp.answer_craft(subject, Some(crate::core::craft_permission::Answer::Refused)),
                    "revoke" if !subject.is_empty() => camp.answer_craft(subject, None),
                    _ => {}
                }
                if !subject.is_empty() {
                    let kind = super::def::craft_kind(subject);
                    camp.rt.asks.signals.retain(|signal| signal.name != kind);
                }
            }
        }
    }
    prioritized
}

pub(super) fn may_answer(camp: &Camp, player: u128) -> bool {
    camp.admits(player) && camp.can(player, Action::ManageHuts)
}

/// Carries out `answer`: its effects, the kind's refusal state and, for an accept with a promise, the promise.
#[allow(clippy::too_many_arguments)]
fn settle(camp: &mut Camp, def: &RequestDef, answer: &AnswerDef, request: u32, asker: (ColonistId, String), what: (String, String), player: u128, now: u64) {
    let (detail, subject) = what;
    let (asker_id, name) = asker;
    let present = camp.colonists.iter().any(|c| c.id == asker_id).then_some(asker_id);
    if answer.kind == AnswerKind::Never {
        camp.asks.never.insert(def.id.clone());
    } else {
        camp.asks.never.remove(&def.id);
    }
    let target = answer.promise.as_ref().map(|p| Target::of(&p.goal, camp));
    let prioritized = apply(camp, &answer.effects, present, &subject, Some(player), now);
    let mut result = Outcome::Answered;
    if let (Some(promise), Some(target), Some(_)) = (&answer.promise, target, present) {
        camp.asks.urgent.extend(prioritized);
        camp.asks.promises.push(Promise { request, kind: def.id.clone(), answer: answer.id.clone(), asker: asker_id, name: name.clone(), subject: subject.clone(), target, made: now, due: now + u64::from(promise.days) * DAY });
        result = Outcome::Pending;
    }
    camp.asks.push_log(LogEntry { request, kind: def.id.clone(), asker: asker_id, name, detail, subject, answer: answer.id.clone(), at: now, result });
}

/// Whether an answer is on offer now (an alternative that needs a way to do it shows only when there is one).
pub fn offered(camp: &Camp, answer: &AnswerDef, now: u64) -> bool {
    answer.when.as_ref().is_none_or(|c| holds(camp, c, now))
}

/// Orders of a building stop going first once no running promise is about it.
fn release_urgent(camp: &mut Camp, target: &Target) {
    let Some(building) = target.building() else { return };
    if !camp.asks.promises.iter().any(|p| p.target.building() == Some(building)) {
        camp.asks.urgent.remove(building);
        let boosted = std::mem::take(&mut camp.asks.boosted);
        for order in camp.orders.iter_mut().filter(|o| boosted.contains(&o.id) && o.blueprint.name.rsplit_once("_hut_").is_some_and(|(b, _)| b == building)) {
            order.urgent = false;
        }
        camp.asks.boosted = boosted.into_iter().filter(|id| camp.orders.iter().any(|o| o.id == *id && o.urgent)).collect();
    }
}

fn boost_orders(camp: &mut Camp) {
    if camp.asks.urgent.is_empty() {
        return;
    }
    let urgent = camp.asks.urgent.clone();
    for order in camp.orders.iter_mut().filter(|o| !o.done && !o.ghosts) {
        let building = order.blueprint.name.rsplit_once("_hut_").map(|(b, _)| b);
        if building.is_some_and(|b| urgent.contains(b)) && !order.urgent {
            order.urgent = true;
            camp.asks.boosted.insert(order.id);
        }
    }
}

/// A player answers an open request.
pub fn answer(camp: &mut Camp, reg: &Registry, player: u128, request: u32, answer_id: &str, now: u64) -> Result<(), RequestError> {
    if !may_answer(camp, player) {
        return Err(RequestError::NotAllowed);
    }
    let at = camp.asks.open.iter().position(|r| r.id == request).ok_or(RequestError::NoSuchOpen)?;
    let def = reg.get(&camp.asks.open[at].kind).ok_or(RequestError::UnknownKind)?;
    let answer = def.answer(answer_id).filter(|a| offered(camp, a, now)).ok_or(RequestError::NoSuchAnswer)?;
    let open = camp.asks.open.remove(at);
    settle(camp, def, answer, open.id, (open.asker, open.name), (open.detail, open.subject), player, now);
    Ok(())
}

/// A player takes back an earlier answer of `kind` and gives another; a running promise of the old one ends.
pub fn change(camp: &mut Camp, reg: &Registry, player: u128, kind: &str, answer_id: &str, now: u64) -> Result<(), RequestError> {
    if !may_answer(camp, player) {
        return Err(RequestError::NotAllowed);
    }
    let def = reg.get(kind).ok_or(RequestError::UnknownKind)?;
    let answer = def.answer(answer_id).filter(|a| offered(camp, a, now)).ok_or(RequestError::NoSuchAnswer)?;
    if direction::is_direction_kind(def) {
        return Err(RequestError::NothingToChange);
    }
    let last = camp.asks.latest(&def.id).cloned().ok_or(RequestError::NothingToChange)?;
    if let Some(at) = camp.asks.promises.iter().position(|p| p.kind == def.id) {
        let old = camp.asks.promises.remove(at);
        camp.asks.set_result(old.request, Outcome::Voided);
        release_urgent(camp, &old.target);
    }
    let request = camp.asks.next();
    settle(camp, def, answer, request, (last.asker, last.name), (last.detail, last.subject), player, now);
    Ok(())
}

/// A player allows or forbids one food for the colony.
pub fn toggle_food(camp: &mut Camp, player: u128, item: &str) -> Result<bool, RequestError> {
    if !may_answer(camp, player) {
        return Err(RequestError::NotAllowed);
    }
    if !crate::core::food::FOODS.iter().any(|f| f.id == item && f.colonist_edible) {
        return Err(RequestError::NotAFood);
    }
    Ok(camp.diet.toggle(item))
}

fn goal_met(camp: &Camp, target: &Target) -> bool {
    match target {
        Target::Buildings { building, count } => buildings(camp, building) >= *count,
        Target::Colonists { n } => adults(camp) >= *n,
        Target::Staffed { building, count } => super::measure::staffed(camp, building) >= *count,
        Target::Tier { building, tier } => super::measure::tier(camp, building) >= *tier,
        Target::Workers { work, count } => super::measure::workers(camp, work) >= *count,
        Target::Beds { count } => super::measure::beds(camp) >= *count,
        Target::Storage { count } => super::measure::storage(camp) >= *count,
    }
}

fn settle_promises(camp: &mut Camp, reg: &Registry, now: u64) {
    let mut done = Vec::new();
    for (at, p) in camp.asks.promises.iter().enumerate() {
        let gone = !camp.colonists.iter().any(|c| c.id == p.asker);
        let outcome = if gone { Outcome::Voided } else if goal_met(camp, &p.target) { Outcome::Kept } else if now >= p.due { Outcome::Broken } else { continue };
        done.push((at, outcome));
    }
    for (at, outcome) in done.into_iter().rev() {
        let p = camp.asks.promises.remove(at);
        camp.asks.set_result(p.request, outcome);
        release_urgent(camp, &p.target);
        let promise = reg.get(&p.kind).and_then(|d| d.answer(&p.answer)).and_then(|a| a.promise.as_ref());
        let effects = match (outcome, promise) {
            (Outcome::Kept, Some(pr)) => &pr.kept,
            (Outcome::Broken, Some(pr)) => &pr.broken,
            _ => continue,
        };
        apply(camp, effects, Some(p.asker), &p.subject, None, now);
    }
}

/// One pass: old signals go, promises are judged, open requests of people who left are dropped, and a new request
/// may come when the colony is quiet and the pause is over.
pub fn tick(camp: &mut Camp, reg: &Registry, now: u64) {
    camp.rt.asks.signals.retain(|s| now.saturating_sub(s.at) <= SIGNAL_TTL);
    settle_promises(camp, reg, now);
    direction::step(camp, now);
    if camp.asks.direction.is_some() {
        camp.asks.open.retain(|r| reg.get(&r.kind).is_none_or(|d| !direction::is_direction_kind(d)));
    }
    let present: Vec<ColonistId> = camp.colonists.iter().map(|c| c.id).collect();
    camp.asks.open.retain(|r| present.contains(&r.asker));
    boost_orders(camp);
    let ended: Vec<u32> = camp.asks.open.iter().filter(|r| reg.get(&r.kind).is_some_and(|d| d.file.ends_when_gone && !holds(camp, &d.file.condition, now))).map(|r| r.id).collect();
    camp.asks.open.retain(|r| !ended.contains(&r.id));
    if now < camp.rt.asks.next_check {
        return;
    }
    camp.rt.asks.next_check = now + CHECK_EVERY;
    let paused = camp.asks.last_any.is_some_and(|t| now.saturating_sub(t) < GAP);
    if camp.asks.open.len() >= MAX_OPEN || paused || !quiet(camp) {
        return;
    }
    let pool = eligible(camp, reg, now);
    let weight = |d: &RequestDef| d.file.weight * direction::request_scale(camp, d);
    let total: f64 = pool.iter().map(|d| weight(d)).sum();
    if pool.is_empty() || total <= 0.0 {
        return;
    }
    let mut target = (roll(now ^ camp.owner as u64) % 1_000_000) as f64 / 1_000_000.0 * total;
    let pick = pool.iter().find(|d| {
        target -= weight(d);
        target < 0.0
    });
    if let Some(def) = pick.or(pool.last()) {
        raise(camp, def, now);
    }
}

