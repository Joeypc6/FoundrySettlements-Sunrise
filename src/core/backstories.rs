//! PASSION2 (#869): who a colonist was before the settlement. A childhood and an adulthood from `foundry_backstories`
//! rows give starting skills and, now and then, work they will never do.
//!
//! Work a past rules out is held at priority 0 and never hired for ([`Colonist::settle_story`]), so whatever hands out
//! work by priority or job leaves it alone without asking about the past.

use super::camp::{Camp, Colonist};
use super::jobs::JobKey;
use super::people::{self, Trait};
use super::{Line, Work, traits};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock, RwLock};

pub const FOLDER: &str = "foundry_backstories";
/// The past of those born in a settlement, given and never drawn.
pub const COLONY_CHILD: &str = "foundry_settlements:colony_child";
pub const COLONY_GROWN: &str = "foundry_settlements:colony_grown";
const MAX_SKILLS: usize = 6;
const MAX_INCAPABLE: usize = 3;
const MAX_BONUS: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Childhood,
    Adulthood,
}

/// A kind of work a past can rule out for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkIncapability {
    Violence,
    Firefighting,
    PlainLabor,
    Caring,
    Social,
    Intellectual,
    Artistic,
    Animals,
    Cooking,
    PlantWork,
    Mining,
}

impl WorkIncapability {
    pub const ALL: [WorkIncapability; 11] = [
        Self::Violence,
        Self::Firefighting,
        Self::PlainLabor,
        Self::Caring,
        Self::Social,
        Self::Intellectual,
        Self::Artistic,
        Self::Animals,
        Self::Cooking,
        Self::PlantWork,
        Self::Mining,
    ];

    pub const fn works(self) -> &'static [Work] {
        match self {
            Self::Violence => &[Work::Guard, Work::Hunt],
            Self::Firefighting => &[Work::Firefight],
            Self::PlainLabor => &[Work::Haul, Work::Clean],
            Self::Caring => &[Work::Doctor],
            Self::Social => &[Work::Warden],
            Self::Intellectual => &[Work::Research],
            Self::Artistic => &[Work::Art],
            Self::Animals => &[Work::Ranch],
            Self::Cooking => &[Work::Cook],
            Self::PlantWork => &[Work::Farm, Work::Lumber],
            Self::Mining => &[Work::Mine],
        }
    }

    pub fn line(self) -> Line {
        match self {
            Self::Violence => line!("incapable.foundry_settlements.violence", "violence"),
            Self::Firefighting => line!("incapable.foundry_settlements.firefighting", "firefighting"),
            Self::PlainLabor => line!("incapable.foundry_settlements.plain_labor", "plain labor"),
            Self::Caring => line!("incapable.foundry_settlements.caring", "caring"),
            Self::Social => line!("incapable.foundry_settlements.social", "social work"),
            Self::Intellectual => line!("incapable.foundry_settlements.intellectual", "intellectual work"),
            Self::Artistic => line!("incapable.foundry_settlements.artistic", "art"),
            Self::Animals => line!("incapable.foundry_settlements.animals", "animal work"),
            Self::Cooking => line!("incapable.foundry_settlements.cooking", "cooking"),
            Self::PlantWork => line!("incapable.foundry_settlements.plant_work", "plant work"),
            Self::Mining => line!("incapable.foundry_settlements.mining", "mining"),
        }
    }
}

fn bits(works: impl IntoIterator<Item = Work>) -> u32 {
    works.into_iter().fold(0, |b, w| b | 1 << w.index())
}

/// One data file. A `weight` of 0 is never drawn.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    stage: Stage,
    title: String,
    description: String,
    #[serde(default = "one")]
    weight: u32,
    #[serde(default)]
    skills: BTreeMap<String, i32>,
    #[serde(default)]
    incapable: BTreeSet<WorkIncapability>,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    pub stage: Stage,
    pub weight: u32,
    pub title: Line,
    pub description: Line,
    /// Levels above (or below) the first one starts with.
    pub skills: Vec<(Work, i32)>,
    pub incapable: BTreeSet<WorkIncapability>,
}

impl Story {
    /// The work it rules out, one bit per `Work::ALL` index.
    pub fn disabled(&self) -> u32 {
        bits(self.incapable.iter().flat_map(|i| i.works().iter().copied()))
    }

    /// The description, then the skills it gives.
    pub fn tip(&self) -> Line {
        let given: Vec<Line> = self.skills.iter().map(|(w, n)| Line::joined(vec![w.title_line(), super::line::signed(&format!("{n:+}"))], " ")).collect();
        let mut parts = vec![self.description.clone()];
        if !given.is_empty() {
            parts.push(Line::joined(given, ", "));
        }
        Line::joined(parts, "\n")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Registry(BTreeMap<String, Story>);

macro_rules! shipped_rows {
    ($($name:literal),+ $(,)?) => {
        [$((
            concat!("foundry_settlements:", $name),
            include_str!(concat!("../../data/foundry_settlements/foundry_backstories/", $name, ".json")),
        )),+]
    };
}

static SHIPPED: LazyLock<Registry> = LazyLock::new(Registry::load_shipped);

impl Registry {
    pub fn shipped() -> Self {
        SHIPPED.clone()
    }

    /// Runs once a process, so the leaked keys are bounded.
    fn load_shipped() -> Self {
        let mut registry = Self::default();
        for (id, json) in shipped_rows![
            "colony_child",
            "farm_child",
            "miners_child",
            "smiths_helper",
            "temple_novice",
            "street_urchin",
            "bookish_child",
            "sickly_child",
            "hunters_child",
            "tavern_child",
            "sheltered_noble",
            "forest_foundling",
            "builders_child",
            "fire_orphan",
            "colony_grown",
            "farmhand",
            "prospector",
            "village_smith",
            "militia_guard",
            "field_medic",
            "pacifist_healer",
            "scholar",
            "carpenter",
            "innkeeper",
            "herder",
            "machinist",
            "painter",
            "mercenary",
            "hermit",
            "tailor",
            "town_clerk",
        ] {
            let mut story = Self::parse(id, json).expect("shipped backstory");
            let name = id.replace([':', '/'], ".");
            story.title.key = format!("backstory.{name}").leak();
            story.description.key = format!("backstory_desc.{name}").leak();
            registry.0.insert(id.to_owned(), story);
        }
        registry
    }

    /// Adds or replaces a story; a bad one is refused and leaves what was there. Its texts show as written, except
    /// those a shipped story has too: they keep their translations.
    pub fn insert_json(&mut self, id: &str, json: &str) -> Result<(), String> {
        let mut story = Self::parse(id, json)?;
        if let Some(ours) = SHIPPED.get(id) {
            for (text, known) in [(&mut story.title, &ours.title), (&mut story.description, &ours.description)] {
                if text.en == known.en {
                    text.key = known.key;
                }
            }
        }
        self.0.insert(id.to_owned(), story);
        Ok(())
    }

    fn parse(id: &str, json: &str) -> Result<Story, String> {
        let file: File = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if file.title.trim().is_empty() {
            return Err(format!("no title: {id}"));
        }
        if file.skills.len() > MAX_SKILLS || file.incapable.len() > MAX_INCAPABLE {
            return Err(format!("at most {MAX_SKILLS} skills and {MAX_INCAPABLE} incapabilities: {id}"));
        }
        let mut skills = Vec::new();
        for (name, bonus) in &file.skills {
            let work = Work::parse(name).ok_or_else(|| format!("unknown skill '{name}': {id}"))?;
            if *bonus == 0 || bonus.abs() > MAX_BONUS {
                return Err(format!("the bonus of '{name}' must be 1 to {MAX_BONUS} either way: {id}"));
            }
            skills.push((work, *bonus));
        }
        let story = Story {
            stage: file.stage,
            weight: file.weight,
            title: Line::lit(file.title),
            description: Line::lit(file.description),
            skills,
            incapable: file.incapable,
        };
        if let Some((work, _)) = story.skills.iter().find(|(w, _)| story.disabled() & bits([*w]) != 0) {
            return Err(format!("gives and rules out '{}': {id}", work.name()));
        }
        Ok(story)
    }

    pub fn get(&self, id: &str) -> Option<&Story> {
        self.0.get(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// One story of `stage` by weight, among those that rule out none of the `keep` work.
    fn draw(&self, stage: Stage, keep: u32, roll: u64) -> Option<String> {
        let fits = || self.0.iter().filter(move |(_, s)| s.stage == stage && s.disabled() & keep == 0);
        let total: u64 = fits().map(|(_, s)| u64::from(s.weight)).sum();
        let mut left = roll.checked_rem(total)?;
        fits()
            .find(|(_, s)| match left.checked_sub(u64::from(s.weight)) {
                Some(rest) => {
                    left = rest;
                    false
                }
                None => true,
            })
            .map(|(id, _)| id.clone())
    }
}

static LIVE: LazyLock<RwLock<Arc<Registry>>> = LazyLock::new(|| RwLock::new(Arc::new(Registry::shipped())));

/// The stories in force: the shipped ones and what data packs add or replace.
pub fn live() -> Arc<Registry> {
    Arc::clone(&LIVE.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn publish(registry: Registry) {
    *LIVE.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(registry);
}

/// A person's past, by story id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backstory {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub childhood: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adulthood: Option<String>,
}

impl Backstory {
    /// The past of the person with this entity UUID, always the same one. It never rules out the skill they are
    /// taken in for (`offered`), work they have a passion for, or fighting for someone who never runs from it.
    pub fn of(uuid: u128, offered: Option<Work>) -> Backstory {
        let passions = super::passions::Passions::roll(uuid);
        let fighter = traits::stands_ground(&Trait::pick(uuid)).then_some(Work::Guard);
        Self::draw(uuid, bits(passions.levels.keys().copied().chain(offered).chain(fighter)))
    }

    /// The past given to someone saved before backstories: it rules nothing out.
    fn of_old_save(uuid: u128, child: bool) -> Backstory {
        if child { Self::of_newborn() } else { Self::draw(uuid, u32::MAX) }
    }

    pub fn of_newborn() -> Backstory {
        Backstory { childhood: Some(COLONY_CHILD.to_owned()), adulthood: None }
    }

    fn draw(uuid: u128, keep: u32) -> Backstory {
        let mut rng = super::body::Rng::new((uuid as u64 ^ (uuid >> 64) as u64) ^ 0x6A09_E667_F3BC_C909);
        let registry = live();
        Backstory { childhood: registry.draw(Stage::Childhood, keep, rng.next_u64()), adulthood: registry.draw(Stage::Adulthood, keep, rng.next_u64()) }
    }

    pub fn stories<'a>(&'a self, registry: &'a Registry) -> impl Iterator<Item = &'a Story> {
        self.childhood.iter().chain(&self.adulthood).filter_map(|id| registry.get(id))
    }

    /// The skill level it starts a person at.
    pub fn level(&self, registry: &Registry, work: Work) -> u32 {
        let bonus: i32 = self.stories(registry).flat_map(|s| &s.skills).filter(|(w, _)| *w == work).map(|(_, n)| n).sum();
        (1 + bonus).clamp(1, people::MAX_LEVEL as i32) as u32
    }

    /// "Past: Farm Child, Mercenary"
    pub fn line(&self) -> Option<Line> {
        let titles: Vec<Line> = self.stories(&live()).map(|s| s.title.clone()).collect();
        (!titles.is_empty()).then(|| line!("message.foundry_settlements.story_past", "Past: %s", Line::joined(titles, ", ")))
    }

    /// "Incapable of: violence"
    pub fn incapable_line(&self) -> Option<Line> {
        let registry = live();
        let all: BTreeSet<WorkIncapability> = self.stories(&registry).flat_map(|s| s.incapable.iter().copied()).collect();
        (!all.is_empty()).then(|| line!("message.foundry_settlements.story_incapable", "Incapable of: %s", Line::joined(all.into_iter().map(WorkIncapability::line).collect(), ", ")))
    }
}

impl Colonist {
    /// Whether their past rules this work out.
    pub fn incapable(&self, work: Work) -> bool {
        self.disabled_work & bits([work]) != 0
    }

    pub fn incapable_of_violence(&self) -> bool {
        self.incapable(Work::Guard)
    }

    /// Whether their past rules this job out. Everyone packs for and joins their own caravan; a rescue is care, not hauling.
    pub fn rules_out(&self, key: &JobKey) -> bool {
        match key {
            JobKey::PackCaravan { .. } => false,
            JobKey::Rescue { .. } => self.incapable(Work::Doctor),
            _ => self.incapable(key.work()),
        }
    }

    /// Why they can't take this work: "X will never work as Guard: Pacifist Healer".
    pub fn refusal(&self, work: Work) -> Option<Line> {
        Some(line!("error.foundry_settlements.story_refuses", "%s will never work as %s: %s", self.name.clone(), work.title_line(), self.ruled_out_by(work)?))
    }

    /// The stories of their past that rule this work out, by title.
    pub fn ruled_out_by(&self, work: Work) -> Option<Line> {
        if !self.incapable(work) {
            return None;
        }
        let registry = live();
        let titles = self.backstory.stories(&registry).filter(|s| s.disabled() & bits([work]) != 0).map(|s| s.title.clone()).collect();
        Some(Line::joined(titles, ", "))
    }

    /// Starts them with this past: its skills, and the everyday work it leaves them.
    pub(crate) fn begin_with(&mut self, story: Backstory) {
        let registry = live();
        for work in Work::ALL {
            self.xp.0[work.index()] = people::xp_for(story.level(&registry, work));
        }
        self.priorities = super::Priorities::starting();
        self.backstory = story;
        self.settle_story();
    }

    /// Takes in a newcomer for the skill they offer, which comes first for them from now on.
    pub(crate) fn begin_offering(&mut self, skill: Work, level: u32) {
        self.begin_as(self.uuid, skill, level);
    }

    /// Makes them the person the card of the guest with this UUID showed.
    pub(crate) fn begin_as_guest(&mut self, guest: u128, offers: Option<(Work, u32)>) {
        let Some((skill, level)) = offers else { return };
        self.traits = Trait::pick(guest);
        self.passions = super::passions::Passions::roll(guest);
        self.begin_as(guest, skill, level);
    }

    fn begin_as(&mut self, uuid: u128, skill: Work, level: u32) {
        self.begin_with(Backstory::of(uuid, Some(skill)));
        self.xp.0[skill.index()] = people::xp_for(level);
        self.priorities.set(skill, 1);
    }

    /// Reads from the stories in force what they never do and takes them off it. Runs on loading and on every social
    /// pass, so a data pack's change reaches everyone.
    pub(crate) fn settle_story(&mut self) {
        self.disabled_work = self.backstory.stories(&live()).fold(0, |b, s| b | s.disabled());
        if self.disabled_work == 0 {
            return;
        }
        for work in Work::ALL {
            if self.incapable(work) {
                self.priorities.set(work, 0);
            }
        }
        if self.hired.is_some_and(|w| self.incapable(w)) {
            self.hired = None;
            self.workplace = None;
        }
    }

    pub(crate) fn migrate_story(&mut self) {
        if self.backstory == Backstory::default() {
            self.backstory = Backstory::of_old_save(self.uuid, self.child_until.is_some());
        }
        self.settle_story();
    }

    /// A person without bonuses or work ruled out, as tests that are not about the past need them.
    #[cfg(test)]
    pub(crate) fn plain_story(&mut self) {
        self.begin_with(Backstory { childhood: Some(COLONY_CHILD.to_owned()), adulthood: Some(COLONY_GROWN.to_owned()) });
        self.body.conditions.clear();
    }
}

impl Camp {
    /// Applies the stories in force to everyone here; who can no longer fight leaves the draft.
    pub(crate) fn settle_stories(&mut self) {
        for i in 0..self.colonists.len() {
            self.colonists[i].settle_story();
            if self.colonists[i].incapable_of_violence() {
                self.undraft(i);
            }
        }
    }

    /// Everyone the save holds as a colonist: at home, held elsewhere, turned, or dead with their body kept.
    pub(crate) fn everyone_mut(&mut self) -> impl Iterator<Item = &mut Colonist> {
        self.colonists
            .iter_mut()
            .chain(self.kidnapped.iter_mut().map(|r| &mut r.colonist))
            .chain(self.infected.iter_mut().map(|r| &mut r.colonist))
            .chain(self.corpses.iter_mut().filter_map(|c| c.snapshot.as_mut()).map(|s| &mut *s.colonist))
    }
}

#[cfg(test)]
#[path = "backstories_tests.rs"]
mod tests;
