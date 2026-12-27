//! The tutorial: chapters of steps from `data/<ns>/foundry_tutorial/*.json`, the typed conditions that tick them, and
//! each player's progress (format in `specs/TUTORIAL.md`).

use super::camp::{Camp, ZoneKind};
use super::colonist_requests::measure;
use super::{Counts, Work};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const FOLDER: &str = "foundry_tutorial";

/// Something a player did that leaves no trace in the colony.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    OpenColony,
    OpenBuild,
    OpenHut,
    OpenColonist,
    RotatePreview,
    ChangePriority,
    ViewResearch,
    Trade,
    ViewFactions,
}

/// One thing to remember about a player.
#[derive(Clone, Copy, Debug)]
pub enum Deed<'a> {
    Did(Action),
    /// A window tab, by its registry id.
    Tab(&'a str),
    Guide(&'a str),
}

impl Deed<'_> {
    fn key(self) -> String {
        match self {
            Deed::Did(action) => format!("did:{action:?}"),
            Deed::Tab(id) => format!("tab:{id}"),
            Deed::Guide(page) => format!("guide:{page}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    TownHall {},
    Colonists {
        n: u32,
    },
    Buildings {
        building: String,
        n: u32,
    },
    /// Some hut (of `building`, when given) stands at this level.
    BuildingLevel {
        #[serde(default)]
        building: Option<String>,
        level: u8,
    },
    /// Colonists hired (for `work`, when given).
    Workers {
        #[serde(default)]
        work: Option<String>,
        n: u32,
    },
    Beds {
        n: u32,
    },
    Zones {
        kind: String,
        n: u32,
    },
    /// The stockpiles hold `n` of these items together.
    Stock {
        items: Vec<String>,
        n: u32,
    },
    /// The stockpiles hold `n` items colonists eat.
    Meals {
        n: u32,
    },
    /// Build orders of this kind: `build`, `upgrade`, `repair` or `remove`.
    Orders {
        kind: String,
        n: u32,
    },
    Researching {},
    Researched {
        n: u32,
    },
    Topic {
        id: String,
    },
    Machines {
        n: u32,
    },
    PowerGeneration {
        eu: u32,
    },
    PowerDemand {
        eu: u32,
    },
    Armed {
        n: u32,
    },
    Armoured {
        n: u32,
    },
    Drafted {
        n: u32,
    },
    Raids {
        n: u32,
    },
    Prisoners {
        n: u32,
    },
    Animals {
        n: u32,
    },
    /// Beds kept for the sick.
    HospitalBeds {
        n: u32,
    },
    /// Game tables and rings colonists relax at.
    Venues {
        n: u32,
    },
    /// Lecterns the colony studies at.
    Desks {
        n: u32,
    },
    /// Machines that have power now: a placed one with no cable to it does not count.
    PoweredMachines {
        n: u32,
    },
    /// The colonists' average mood.
    Mood {
        at_least: i32,
    },
    Did {
        action: Action,
    },
    Opened {
        tab: String,
    },
    ReadGuide {
        page: String,
    },
    /// The player presses Done on the step.
    Confirmed {},
    All {
        of: Vec<Condition>,
    },
    Any {
        of: Vec<Condition>,
    },
}

/// What a step's conditions have to read outside the camp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    pub stock: bool,
    pub gear: bool,
}

impl Condition {
    fn needs(&self, needs: &mut Needs) {
        match self {
            Condition::Stock { .. } | Condition::Meals { .. } => needs.stock = true,
            Condition::Armed { .. } | Condition::Armoured { .. } => needs.gear = true,
            Condition::All { of } | Condition::Any { of } => of.iter().for_each(|c| c.needs(needs)),
            _ => {}
        }
    }

    pub fn asks_confirmation(&self) -> bool {
        match self {
            Condition::Confirmed {} => true,
            Condition::All { of } | Condition::Any { of } => {
                of.iter().any(Condition::asks_confirmation)
            }
            _ => false,
        }
    }

    fn check(&self) -> Result<(), String> {
        match self {
            Condition::Workers {
                work: Some(work), ..
            } if Work::parse(work).is_none() => Err(format!("unknown work {work}")),
            Condition::Zones { kind, .. } if ZoneKind::parse(kind).is_none() => {
                Err(format!("unknown zone kind {kind}"))
            }
            Condition::Orders { kind, .. }
                if !["build", "upgrade", "repair", "remove"].contains(&kind.as_str()) =>
            {
                Err(format!("unknown order kind {kind}"))
            }
            Condition::Stock { items, .. } if items.is_empty() => {
                Err("stock names no item".to_owned())
            }
            Condition::Topic { id } if super::research_tree::tree().node(id).is_none() => {
                Err(format!("unknown topic {id}"))
            }
            Condition::Opened { tab } if super::ui::registry::by_str(tab).is_none() => {
                Err(format!("unknown tab {tab}"))
            }
            Condition::All { of } | Condition::Any { of } => {
                if of.is_empty() {
                    return Err("empty all/any".to_owned());
                }
                of.iter().try_for_each(Condition::check)
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub title_key: String,
    pub text_key: String,
    #[serde(default)]
    pub guide: Option<String>,
    #[serde(default)]
    pub requires_mod: Option<String>,
    pub done_when: Condition,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChapterFile {
    order: u32,
    title_key: String,
    #[serde(default)]
    requires_mod: Option<String>,
    steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub id: String,
    pub order: u32,
    pub title_key: String,
    pub requires_mod: Option<String>,
    pub steps: Vec<Step>,
}

/// The installed ones among the mods the chapters ask for.
pub type Mods = BTreeSet<String>;

/// One step of one chapter; `key` names it in [`Progress`].
#[derive(Clone, Debug)]
pub struct Entry<'a> {
    pub chapter: &'a Chapter,
    pub step: &'a Step,
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    /// In reading order.
    pub chapters: Vec<Chapter>,
}

fn parse(id: &str, json: &str) -> Result<Chapter, String> {
    let file: ChapterFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if file.steps.is_empty() {
        return Err("no steps".to_owned());
    }
    let mut seen = BTreeSet::new();
    for step in &file.steps {
        if step.id.is_empty() || !seen.insert(step.id.as_str()) {
            return Err(format!("step id \"{}\" is empty or repeated", step.id));
        }
        step.done_when
            .check()
            .map_err(|e| format!("step {}: {e}", step.id))?;
    }
    Ok(Chapter {
        id: id.to_owned(),
        order: file.order,
        title_key: file.title_key,
        requires_mod: file.requires_mod,
        steps: file.steps,
    })
}

impl Book {
    /// Reads (chapter id, JSON) pairs; a bad file is left out and named in the second value.
    pub fn load(mut files: Vec<(String, String)>) -> (Book, Vec<String>) {
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let (mut chapters, mut errors) = (Vec::new(), Vec::new());
        for (id, json) in files {
            match parse(&id, &json) {
                Ok(chapter) => chapters.push(chapter),
                Err(error) => errors.push(format!("{id}: {error}")),
            }
        }
        chapters.sort_by(|a: &Chapter, b: &Chapter| (a.order, &a.id).cmp(&(b.order, &b.id)));
        (Book { chapters }, errors)
    }

    pub fn required_mods(&self) -> BTreeSet<&str> {
        self.chapters
            .iter()
            .flat_map(|c| {
                c.requires_mod
                    .iter()
                    .chain(c.steps.iter().filter_map(|s| s.requires_mod.as_ref()))
            })
            .map(String::as_str)
            .collect()
    }

    /// Every step the installed mods allow, in reading order.
    pub fn steps(&self, mods: &Mods) -> Vec<Entry<'_>> {
        let has = |m: &Option<String>| m.as_ref().is_none_or(|m| mods.contains(m));
        self.chapters
            .iter()
            .filter(|c| has(&c.requires_mod))
            .flat_map(|chapter| {
                chapter
                    .steps
                    .iter()
                    .filter(move |s| has(&s.requires_mod))
                    .map(move |step| Entry {
                        chapter,
                        step,
                        key: format!("{}/{}", chapter.id, step.id),
                    })
            })
            .collect()
    }

    /// The chapters that have at least one step to show, each with its steps.
    pub fn visible(&self, mods: &Mods) -> Vec<(&Chapter, Vec<Entry<'_>>)> {
        let mut out: Vec<(&Chapter, Vec<Entry<'_>>)> = Vec::new();
        for entry in self.steps(mods) {
            match out.last_mut() {
                Some((chapter, steps)) if chapter.id == entry.chapter.id => steps.push(entry),
                _ => out.push((entry.chapter, vec![entry])),
            }
        }
        out
    }
}

/// One player's place in the tutorial, saved in `world.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub done: BTreeSet<String>,
    pub skipped: BTreeSet<String>,
    pub deeds: BTreeSet<String>,
    /// The step the player turned to; `None`: the first open one.
    pub focus: Option<String>,
    /// Left the tutorial: nothing is checked until they resume.
    pub stopped: bool,
    /// Has opened the tutorial, so hears when a step is done.
    pub following: bool,
    /// Was told that the tutorial exists.
    pub hinted: bool,
}

impl Progress {
    pub fn is_open(&self, key: &str) -> bool {
        !self.done.contains(key) && !self.skipped.contains(key)
    }

    /// Whether this is new.
    pub fn note(&mut self, deed: Deed) -> bool {
        self.deeds.insert(deed.key())
    }

    fn did(&self, deed: Deed) -> bool {
        self.deeds.contains(&deed.key())
    }

    /// Index in `steps` of the step to show; `None` when there is none left.
    pub fn shown(&self, steps: &[Entry]) -> Option<usize> {
        self.focus
            .as_ref()
            .and_then(|key| steps.iter().position(|e| &e.key == key))
            .or_else(|| steps.iter().position(|e| self.is_open(&e.key)))
    }

    /// The next open step from `from` on, wrapping round.
    fn next_open(&self, steps: &[Entry], from: usize) -> Option<String> {
        (0..steps.len())
            .map(|i| &steps[(from + i) % steps.len()])
            .find(|e| self.is_open(&e.key))
            .map(|e| e.key.clone())
    }

    /// Skips the shown step, or moves past it when it is already ticked.
    pub fn skip(&mut self, steps: &[Entry]) {
        let Some(at) = self.shown(steps) else { return };
        let key = &steps[at].key;
        self.focus = if self.is_open(key) {
            self.skipped.insert(key.clone());
            self.next_open(steps, at + 1)
        } else {
            steps.get(at + 1).map(|e| e.key.clone())
        };
    }

    /// Skips every open step of the shown step's chapter.
    pub fn skip_chapter(&mut self, steps: &[Entry]) {
        let Some(at) = self.shown(steps) else { return };
        let chapter = &steps[at].chapter.id;
        let mut after = at + 1;
        for (i, entry) in steps
            .iter()
            .enumerate()
            .filter(|(_, e)| &e.chapter.id == chapter)
        {
            if self.is_open(&entry.key) {
                self.skipped.insert(entry.key.clone());
            }
            after = after.max(i + 1);
        }
        self.focus = self.next_open(steps, after);
    }

    pub fn back(&mut self, steps: &[Entry]) {
        let at = self.shown(steps).unwrap_or(steps.len());
        if let Some(previous) = at.checked_sub(1).and_then(|i| steps.get(i)) {
            self.focus = Some(previous.key.clone());
        }
    }

    pub fn open_chapter(&mut self, steps: &[Entry], chapter: &str) {
        let mut of = steps.iter().filter(|e| e.chapter.id == chapter);
        let first = of.clone().next();
        if let Some(entry) = of.find(|e| self.is_open(&e.key)).or(first) {
            self.focus = Some(entry.key.clone());
        }
    }

    /// Records the Done button of the shown step.
    pub fn confirm(&mut self, steps: &[Entry]) {
        let Some(at) = self.shown(steps) else { return };
        if steps[at].step.done_when.asks_confirmation() {
            self.deeds.insert(format!("ok:{}", steps[at].key));
        }
    }

    pub fn resume(&mut self) {
        self.stopped = false;
        self.following = true;
        self.focus = None;
    }

    pub fn restart(&mut self) {
        *self = Progress {
            following: true,
            hinted: true,
            ..Default::default()
        };
    }

    /// Whether anything is left to check; a stopped or finished tutorial costs nothing.
    pub fn active(&self, steps: &[Entry]) -> bool {
        !self.stopped && steps.iter().any(|e| self.is_open(&e.key))
    }

    /// What the unticked steps have to read.
    pub fn needs(&self, steps: &[Entry]) -> Needs {
        let mut needs = Needs::default();
        for entry in steps.iter().filter(|e| !self.done.contains(&e.key)) {
            entry.step.done_when.needs(&mut needs);
        }
        needs
    }

    /// Ticks every step that holds now, skipped ones too; true when one was newly ticked.
    pub fn evaluate(&mut self, steps: &[Entry], facts: &Facts) -> bool {
        if !self.active(steps) {
            return false;
        }
        let ticked: Vec<usize> = (0..steps.len())
            .filter(|&i| {
                !self.done.contains(&steps[i].key)
                    && facts.met(&steps[i].step.done_when, &steps[i].key, self)
            })
            .collect();
        for &i in &ticked {
            self.skipped.remove(&steps[i].key);
            self.done.insert(steps[i].key.clone());
        }
        // A step the player was waiting on moves on; one they turned back to stays.
        if let Some(at) = self
            .focus
            .as_ref()
            .and_then(|key| ticked.iter().copied().find(|&i| &steps[i].key == key))
        {
            self.focus = self.next_open(steps, at + 1);
        }
        !ticked.is_empty()
    }
}

/// The colony as the conditions see it.
#[derive(Default)]
pub struct Facts<'a> {
    pub camp: Option<&'a Camp>,
    pub stock: Counts,
    /// Colonists holding a weapon.
    pub armed: u32,
    /// Colonists wearing a piece of armour.
    pub armoured: u32,
}

impl Facts<'_> {
    pub fn met(&self, condition: &Condition, key: &str, progress: &Progress) -> bool {
        match condition {
            Condition::Did { action } => progress.did(Deed::Did(*action)),
            Condition::Opened { tab } => progress.did(Deed::Tab(tab)),
            Condition::ReadGuide { page } => progress.did(Deed::Guide(page)),
            Condition::Confirmed {} => progress.deeds.contains(&format!("ok:{key}")),
            Condition::All { of } => of.iter().all(|c| self.met(c, key, progress)),
            Condition::Any { of } => of.iter().any(|c| self.met(c, key, progress)),
            _ => self.camp.is_some_and(|camp| self.colony(camp, condition)),
        }
    }

    fn colony(&self, camp: &Camp, condition: &Condition) -> bool {
        let free = || camp.colonists.iter().filter(|c| c.prisoner.is_none());
        let enough = |have: usize, n: u32| have >= n as usize;
        match condition {
            Condition::TownHall {} => camp.hall.is_some(),
            Condition::Colonists { n } => enough(free().count(), *n),
            Condition::Buildings { building, n } => measure::buildings(camp, building) >= *n,
            Condition::BuildingLevel { building, level } => camp.workplaces.iter().any(|w| {
                building.as_deref().is_none_or(|b| w.building_id() == b) && w.tier >= *level
            }),
            Condition::Workers {
                work: Some(work),
                n,
            } => measure::workers(camp, work) >= *n,
            Condition::Workers { work: None, n } => {
                enough(free().filter(|c| c.hired.is_some()).count(), *n)
            }
            Condition::Beds { n } => measure::beds(camp) >= *n,
            Condition::Zones { kind, n } => ZoneKind::parse(kind).is_some_and(|kind| {
                enough(camp.zones.iter().filter(|z| z.kind == kind).count(), *n)
            }),
            Condition::Stock { items, n } => {
                items
                    .iter()
                    .map(|i| self.stock.get(i).copied().unwrap_or(0))
                    .fold(0u32, u32::saturating_add)
                    >= *n
            }
            Condition::Meals { n } => {
                let rebalance = camp.rt.rules.food_rebalance;
                self.stock
                    .iter()
                    .filter(|(item, _)| super::food::colonist_nutrition(item, rebalance).is_some())
                    .map(|(_, n)| *n)
                    .fold(0u32, u32::saturating_add)
                    >= *n
            }
            Condition::Orders { kind, n } => enough(
                camp.orders.iter().filter(|o| o.kind.key() == kind).count(),
                *n,
            ),
            Condition::Researching {} => {
                !(camp.research.active.is_empty()
                    && camp.research.queue.is_empty()
                    && camp.research.done.is_empty())
            }
            Condition::Researched { n } => enough(camp.research.done.len(), *n),
            Condition::Topic { id } => camp.research.done.contains(id),
            Condition::Machines { n } => enough(camp.machines.len(), *n),
            Condition::PowerGeneration { eu } => camp.rt.power.generation_eu >= *eu,
            Condition::PowerDemand { eu } => camp.rt.power.demand_eu >= *eu,
            Condition::Armed { n } => self.armed >= *n,
            Condition::Armoured { n } => self.armoured >= *n,
            Condition::Drafted { n } => enough(free().filter(|c| c.drafted).count(), *n),
            Condition::Raids { n } => enough(camp.raids.history.len(), *n),
            Condition::Prisoners { n } => enough(
                camp.colonists
                    .iter()
                    .filter(|c| c.prisoner.is_some())
                    .count(),
                *n,
            ),
            Condition::Animals { n } => enough(camp.herd.len(), *n),
            Condition::HospitalBeds { n } => enough(camp.hospital_beds().len(), *n),
            Condition::Venues { n } => enough(camp.rt.grounds.venues.len(), *n),
            Condition::Desks { n } => enough(camp.rt.desks.len(), *n),
            Condition::PoweredMachines { n } => camp.rt.power.powered >= *n,
            Condition::Mood { at_least } => {
                let (sum, count) = free().fold((0i64, 0i64), |(sum, count), c| {
                    (sum + i64::from(c.mood), count + 1)
                });
                count > 0 && sum >= i64::from(*at_least) * count
            }
            Condition::Did { .. }
            | Condition::Opened { .. }
            | Condition::ReadGuide { .. }
            | Condition::Confirmed {}
            | Condition::All { .. }
            | Condition::Any { .. } => false,
        }
    }
}

#[cfg(test)]
#[path = "tests/tutorial_tests.rs"]
pub(crate) mod tutorial_tests;
