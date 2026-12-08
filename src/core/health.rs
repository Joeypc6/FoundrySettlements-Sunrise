//! #217: body plans and per-entity health scales from `data/<ns>/foundry_health/` (specs/HEALTH-DATA.md).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer};

use super::body::{Body, Kind, NS, Side};

pub const FOLDER: &str = "foundry_health";
pub const HUMANOID: &str = "foundry_settlements:humanoid";
pub const UNDEAD_HUMANOID: &str = "foundry_settlements:undead_humanoid";
pub const QUADRUPED: &str = "foundry_settlements:quadruped";
pub const BIRD: &str = "foundry_settlements:bird";
pub const INSECT: &str = "foundry_settlements:insect";
pub const GOLEM: &str = "foundry_settlements:golem";
pub const SLIME: &str = "foundry_settlements:slime";
pub const FISH: &str = "foundry_settlements:fish";

/// A creature with this vanilla max health has health scale 1.
pub const HEALTH_PER_SCALE: f32 = 20.0;
/// The player's box volume: a creature this big has body size 1.
const HUMAN_VOLUME: f32 = 0.6 * 0.6 * 1.8;
const BODY_SIZE_RANGE: (f32, f32) = (0.1, 8.0);

// ------------------------------------------------------------------------------------------- plans

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanPart {
    pub name: String,
    /// Hit points at health scale 1.
    pub hp: f32,
    /// Its share of the parent's surface (of the whole body for a part with no parent).
    pub coverage: f32,
    #[serde(default)]
    pub parent: Option<String>,
    /// Only hit when a blow goes through the parent.
    #[serde(default)]
    pub inside: bool,
    /// A vital group: the creature dies when every part of the group is destroyed.
    #[serde(default)]
    pub vital: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub bleeds: bool,
    pub parts: Vec<PlanPart>,
}

impl Plan {
    pub fn part(&self, name: &str) -> Option<&PlanPart> {
        self.parts.iter().find(|p| p.name == name)
    }

    fn validate(&self) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for p in &self.parts {
            if p.parent.as_ref().is_some_and(|parent| !seen.contains(parent.as_str())) {
                return Err(format!("part {} must come after its parent", p.name));
            }
            if !positive(p.hp) || !positive(p.coverage) || p.coverage > 1.0 {
                return Err(format!("part {} needs hp > 0 and coverage in (0, 1]", p.name));
            }
            if !seen.insert(p.name.as_str()) {
                return Err(format!("part {} is listed twice", p.name));
            }
        }
        if self.parts.iter().all(|p| p.vital.is_none()) {
            return Err("no vital part".to_owned());
        }
        Ok(())
    }
}

/// The BP1 colonist body as a plan.
fn humanoid() -> Plan {
    let body = Body::new();
    let name = |i: usize| {
        let p = &body.parts[i];
        let kind = format!("{:?}", p.kind).to_lowercase();
        let side = match p.side {
            Side::Left => "left_",
            Side::Right => "right_",
            Side::Center => "",
        };
        if matches!(p.kind, Kind::Finger | Kind::Toe) { format!("{side}{kind}_{}", p.index + 1) } else { format!("{side}{kind}") }
    };
    let vital = |k: Kind| matches!(k, Kind::Head | Kind::Brain | Kind::Torso | Kind::Heart | Kind::Lung | Kind::Liver | Kind::Kidney);
    let parts = (0..body.parts.len())
        .map(|i| {
            let p = &body.parts[i];
            PlanPart {
                name: name(i),
                hp: p.max_hp,
                coverage: p.coverage,
                parent: p.parent.map(name),
                inside: p.inside,
                vital: vital(p.kind).then(|| format!("{:?}", p.kind).to_lowercase()),
            }
        })
        .collect();
    Plan { bleeds: true, parts }
}

/// The humanoid body of something already dead: no blood, and only head, brain and torso are vital.
fn undead_humanoid() -> Plan {
    let mut plan = humanoid();
    plan.bleeds = false;
    for p in &mut plan.parts {
        p.vital = p.vital.take().filter(|v| matches!(v.as_str(), "head" | "brain" | "torso"));
    }
    plan
}

// ------------------------------------------------------------------------------------------- entries

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Adult,
    Juvenile,
    Baby,
}

impl Stage {
    pub fn parse(word: &str) -> Option<Stage> {
        match word {
            "adult" => Some(Stage::Adult),
            "juvenile" => Some(Stage::Juvenile),
            "baby" => Some(Stage::Baby),
            _ => None,
        }
    }

    /// The (health scale, body size) factors of an entry that does not list this stage.
    fn default_factors(self) -> (f32, f32) {
        match self {
            Stage::Adult => (1.0, 1.0),
            Stage::Juvenile => (0.6, 0.5),
            Stage::Baby => (0.3, 0.2),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifeStage {
    pub stage: Stage,
    /// Multiplies the entry's health scale.
    pub health_scale: f32,
    /// Multiplies the entry's body size.
    pub body_size: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub entity: String,
    pub body: String,
    pub health_scale: f32,
    pub body_size: f32,
    #[serde(default)]
    pub life_stages: Vec<LifeStage>,
    /// `None` is `"auto"`: derived from the plan and scale.
    #[serde(default, deserialize_with = "corpse_hp")]
    pub corpse_hp: Option<f32>,
}

fn corpse_hp<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Word(String),
        Number(f32),
    }
    match Raw::deserialize(d)? {
        Raw::Word(w) if w == "auto" => Ok(None),
        Raw::Number(n) if positive(n) => Ok(Some(n)),
        _ => Err(serde::de::Error::custom("corpse_hp is \"auto\" or a number above 0")),
    }
}

fn positive(v: f32) -> bool {
    v.is_finite() && v > 0.0
}

impl Entry {
    fn factors(&self, stage: Stage) -> (f32, f32) {
        self.life_stages.iter().find(|s| s.stage == stage).map_or_else(|| stage.default_factors(), |s| (s.health_scale, s.body_size))
    }

    fn validate(&self) -> Result<(), String> {
        let sizes = [self.health_scale, self.body_size].into_iter().chain(self.life_stages.iter().flat_map(|s| [s.health_scale, s.body_size]));
        if !sizes.into_iter().all(positive) {
            return Err("health_scale and body_size must be above 0".to_owned());
        }
        Ok(())
    }
}

// ------------------------------------------------------------------------------------------- fallback

/// What the game says about a type with no entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observed {
    pub max_health: f32,
    pub width: f32,
    pub height: f32,
    pub monster: bool,
    /// The creature and axolotl spawn groups.
    pub animal: bool,
    /// Any water spawn group, or the `#minecraft:aquatic` tag.
    pub aquatic: bool,
    pub ambient: bool,
    /// The `misc` spawn group (golems, villagers).
    pub misc: bool,
    pub undead: bool,
    pub arthropod: bool,
}

pub fn guess_plan(o: &Observed) -> &'static str {
    let tall = o.height >= o.width * 2.0;
    // A slime's registered box is its smallest size; bigger cubes are four-legged beasts.
    let small_cube = o.width < 1.0 && (o.height - o.width).abs() < 0.05;
    if o.arthropod {
        INSECT
    } else if o.undead && tall {
        UNDEAD_HUMANOID
    } else if o.aquatic && !o.undead {
        FISH
    } else if o.ambient || (o.animal && o.width <= 0.5 && o.height > o.width) {
        BIRD
    } else if o.monster && small_cube {
        SLIME
    } else if tall {
        HUMANOID
    } else if o.misc {
        GOLEM
    } else {
        QUADRUPED
    }
}

fn fallback_entry(entity: &str, o: &Observed) -> Entry {
    let body_size = (o.width * o.width * o.height / HUMAN_VOLUME).clamp(BODY_SIZE_RANGE.0, BODY_SIZE_RANGE.1);
    Entry {
        entity: entity.to_owned(),
        body: guess_plan(o).to_owned(),
        health_scale: o.max_health / HEALTH_PER_SCALE,
        body_size,
        life_stages: Vec::new(),
        corpse_hp: None,
    }
}

// ------------------------------------------------------------------------------------------- data

/// One entity type's resolved health: an `Owned` entry is the fallback of an unlisted type.
#[derive(Clone, Debug)]
pub struct Creature<'a> {
    pub entry: Cow<'a, Entry>,
    pub plan: &'a Plan,
}

impl Creature<'_> {
    pub fn is_fallback(&self) -> bool {
        matches!(self.entry, Cow::Owned(_))
    }

    pub fn health_scale(&self, stage: Stage) -> f32 {
        self.entry.health_scale * self.entry.factors(stage).0
    }

    pub fn body_size(&self, stage: Stage) -> f32 {
        self.entry.body_size * self.entry.factors(stage).1
    }

    pub fn part_hp(&self, part: &str, stage: Stage) -> Option<f32> {
        Some(self.plan.part(part)?.hp * self.health_scale(stage))
    }

    /// Per-part hit points with sides and digit numbers folded: `("leg", 4, 45.0)`.
    pub fn part_groups(&self, stage: Stage) -> Vec<(String, usize, f32)> {
        let mut out: Vec<(String, usize, f32)> = Vec::new();
        for p in &self.plan.parts {
            let name = group_name(&p.name);
            let hp = p.hp * self.health_scale(stage);
            match out.iter_mut().find(|g| g.0 == name && g.2 == hp) {
                Some(g) => g.1 += 1,
                None => out.push((name.to_owned(), 1, hp)),
            }
        }
        out
    }
}

fn group_name(part: &str) -> &str {
    let mut name = part.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
    for prefix in ["front_", "rear_", "left_", "right_"] {
        name = name.strip_prefix(prefix).unwrap_or(name);
    }
    name
}

#[derive(Clone, Debug)]
pub struct HealthData {
    plans: BTreeMap<String, Plan>,
    entries: BTreeMap<String, Entry>,
}

impl HealthData {
    /// Only the two plans built from the colonist body.
    pub fn builtin() -> HealthData {
        let plans = BTreeMap::from([(HUMANOID.to_owned(), humanoid()), (UNDEAD_HUMANOID.to_owned(), undead_humanoid())]);
        HealthData { plans, entries: BTreeMap::new() }
    }

    /// Loads `(namespace, path under the folder without ".json", text)` files; returns what was skipped.
    pub fn load<'a>(files: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> (HealthData, Vec<String>) {
        let mut data = HealthData::builtin();
        let mut problems = Vec::new();
        let (mut plans, mut entries): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| f.1.starts_with("body/"));
        for (ns, path, text) in plans.drain(..) {
            let id = format!("{ns}:{}", &path["body/".len()..]);
            if id == HUMANOID || id == UNDEAD_HUMANOID {
                problems.push(format!("{id}: built from the colonist body, it can't be replaced"));
                continue;
            }
            match serde_json::from_str::<Plan>(text).map_err(|e| e.to_string()).and_then(|p| p.validate().map(|()| p)) {
                Ok(plan) => {
                    data.plans.insert(id, plan);
                }
                Err(e) => problems.push(format!("{id}: {e}")),
            }
        }
        // The mod's own entries go first, so any other namespace's entry for the same entity wins.
        entries.sort_by_key(|f| (f.0 != NS, f.0, f.1));
        let mut from_packs = BTreeSet::new();
        for (ns, path, text) in entries {
            let parsed = serde_json::from_str::<Entry>(text).map_err(|e| e.to_string()).and_then(|e| e.validate().map(|()| e));
            match parsed {
                Ok(e) if !data.plans.contains_key(&e.body) => problems.push(format!("{ns}:{path}: unknown body plan {}", e.body)),
                Ok(e) => {
                    if ns != NS && !from_packs.insert(e.entity.clone()) {
                        problems.push(format!("{ns}:{path}: replaces another pack's entry for {}", e.entity));
                    }
                    data.entries.insert(e.entity.clone(), e);
                }
                Err(e) => problems.push(format!("{ns}:{path}: {e}")),
            }
        }
        (data, problems)
    }

    pub fn entry(&self, entity: &str) -> Option<&Entry> {
        self.entries.get(entity)
    }

    pub fn plan(&self, id: &str) -> Option<&Plan> {
        self.plans.get(id)
    }

    /// The entity's listed health, else the fallback from what `observe` reads; `None` for a non-creature.
    pub fn creature(&self, entity: &str, observe: impl FnOnce() -> Option<Observed>) -> Option<Creature<'_>> {
        let entry = match self.entries.get(entity) {
            Some(e) => Cow::Borrowed(e),
            None => Cow::Owned(fallback_entry(entity, &observe().filter(|o| positive(o.max_health))?)),
        };
        let plan = self.plans.get(&entry.body)?;
        Some(Creature { entry, plan })
    }
}
