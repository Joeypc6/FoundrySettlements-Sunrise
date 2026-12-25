//! #217: body plans and per-entity health scales from `data/<ns>/foundry_health/` (specs/HEALTH-DATA.md).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};

use super::body::{Body, DAMAGE_SCALE, Kind, LOAD_FOR_ZERO, NS, Rng, Side, height_weight};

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

    pub fn root_hp(&self) -> f32 {
        self.part("torso")
            .map(|p| p.hp)
            .or_else(|| self.parts.iter().filter(|p| p.parent.is_none()).map(|p| p.hp).max_by(f32::total_cmp))
            .unwrap_or(40.0)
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
    let vital = |k: Kind| matches!(k, Kind::Head | Kind::Brain | Kind::Torso | Kind::Neck | Kind::Heart | Kind::Lung | Kind::Liver | Kind::Kidney);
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
    /// The plan of the first [`PLAN_TAGS`] tag the type is in.
    pub tagged: Option<&'static str>,
}

/// Entity type tags that name the plan of a type with no health entry: a mod's type tells only its template's size.
pub const PLAN_TAGS: [(&str, &str); 8] = [
    ("foundry:body/humanoid", HUMANOID),
    ("foundry:body/undead_humanoid", UNDEAD_HUMANOID),
    ("foundry:body/quadruped", QUADRUPED),
    ("foundry:body/bird", BIRD),
    ("foundry:body/insect", INSECT),
    ("foundry:body/fish", FISH),
    ("foundry:body/slime", SLIME),
    ("foundry:body/golem", GOLEM),
];

pub fn guess_plan(o: &Observed) -> &'static str {
    if let Some(plan) = o.tagged {
        return plan;
    }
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

    pub fn stage_size_factor(&self, stage: Stage) -> f32 {
        self.entry.factors(stage).1
    }

    pub fn corpse_hp(&self, stage: Stage) -> f32 {
        let factor = self.entry.factors(stage).0;
        let hp = match self.entry.corpse_hp {
            Some(explicit) => explicit * factor,
            None => self.plan.root_hp() * 2.5 * self.health_scale(stage),
        };
        hp.max(1.0)
    }

    pub fn is_mechanical(&self) -> bool {
        self.entry.body == GOLEM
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

pub const CORPSE_HP_PER_ROOT: f32 = 2.5;
pub const MARK_CUT: u8 = 1;
pub const MARK_BURN: u8 = 2;
pub const MARK_FROST: u8 = 4;
pub const MARK_DEEP_CUT: u8 = MARK_CUT << 3;
pub const MARK_DEEP_BURN: u8 = MARK_BURN << 3;
pub const MARK_SCAR: u8 = 64;
/// The scar came from a burn, not a cut.
pub const MARK_SCAR_BURN: u8 = 128;
const MARK_LIVE: u8 = MARK_CUT | MARK_BURN | MARK_FROST;
const MARK_HEALED: u8 = MARK_SCAR | MARK_SCAR_BURN;
/// How many separate cuts one part remembers.
pub const MAX_PART_CUTS: u8 = 3;
/// A blow of this many body hit points leaves a severe mark.
pub const DEEP_MARK_HP: f32 = 5.0;
pub const BLOOD_LOSS_DOWN: f32 = 0.60;
pub const BLOOD_LOSS_DEAD: f32 = 1.0;
pub const PAIN_DOWN: f32 = 0.80;
const DAY_TICKS_F: f32 = 24_000.0;
const CLOT_PER_DAY: f32 = 0.25;
const BLOOD_RECOVERY_PER_DAY: f32 = 0.30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyPartState {
    pub name: String,
    pub max_hp: f32,
    #[serde(default)]
    pub damage: f32,
    #[serde(default)]
    pub missing: bool,
    #[serde(default)]
    pub bleed: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    pub coverage: f32,
    #[serde(default)]
    pub inside: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vital: Option<String>,
    #[serde(default, skip_serializing_if = "no_marks")]
    pub marks: u8,
    /// Separate cuts open on the part, at most [`MAX_PART_CUTS`]; 0 with [`MARK_CUT`] is one, from an older save.
    #[serde(default, skip_serializing_if = "no_marks")]
    pub cuts: u8,
    /// A bandage is on the part; a new blow tears it off.
    #[serde(default, skip_serializing_if = "not_dressed")]
    pub dressed: bool,
}

fn not_dressed(dressed: &bool) -> bool {
    !*dressed
}

fn no_marks(marks: &u8) -> bool {
    *marks == 0
}

impl BodyPartState {
    pub fn hp(&self) -> f32 {
        if self.missing { 0.0 } else { (self.max_hp - self.damage).max(0.0) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HitOutcome {
    pub part: String,
    pub damage: f32,
    pub destroyed: Vec<String>,
    pub vital_killed: bool,
    pub downed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreatureBody {
    pub plan_id: String,
    pub health_scale: f32,
    pub bleeds: bool,
    pub parts: Vec<BodyPartState>,
    #[serde(default)]
    pub blood_loss: f32,
}

impl CreatureBody {
    pub fn from_creature(creature: &Creature<'_>, stage: Stage) -> CreatureBody {
        Self::from_plan(&creature.entry.body, creature.plan, creature.health_scale(stage))
    }

    pub fn from_plan(plan_id: &str, plan: &Plan, health_scale: f32) -> CreatureBody {
        let scale = if positive(health_scale) { health_scale } else { 1.0 };
        let mut idx = BTreeMap::new();
        let mut parts = Vec::with_capacity(plan.parts.len());
        for (i, p) in plan.parts.iter().enumerate() {
            idx.insert(p.name.as_str(), i);
            parts.push(BodyPartState {
                name: p.name.clone(),
                max_hp: (p.hp * scale).max(1.0),
                damage: 0.0,
                missing: false,
                bleed: 0.0,
                parent: p.parent.as_deref().and_then(|name| idx.get(name).copied()),
                coverage: p.coverage,
                inside: p.inside,
                vital: p.vital.clone(),
                marks: 0,
                cuts: 0,
                dressed: false,
            });
        }
        CreatureBody { plan_id: plan_id.to_owned(), health_scale: scale, bleeds: plan.bleeds, parts, blood_loss: 0.0 }
    }

    pub fn hit(&mut self, vanilla_damage: f32, sharp: bool, seed: u64) -> Option<HitOutcome> {
        let damage = vanilla_damage * DAMAGE_SCALE;
        self.hit_raw(damage, sharp, seed)
    }

    pub fn hit_part(&mut self, part: &str, vanilla_damage: f32, sharp: bool, seed: u64) -> Option<HitOutcome> {
        let damage = vanilla_damage * DAMAGE_SCALE;
        self.hit_part_raw(part, damage, sharp, seed)
    }

    pub fn hit_raw(&mut self, damage: f32, sharp: bool, seed: u64) -> Option<HitOutcome> {
        if !(damage > 0.0) || !damage.is_finite() {
            return None;
        }
        let mut rng = Rng::new(seed);
        let idx = self.pick_part(&mut rng, None)?;
        Some(self.apply_damage(idx, damage, sharp))
    }

    pub fn hit_part_raw(&mut self, part: &str, damage: f32, sharp: bool, seed: u64) -> Option<HitOutcome> {
        if !(damage > 0.0) || !damage.is_finite() {
            return None;
        }
        let mut rng = Rng::new(seed);
        let idx = self.resolve_part(part).or_else(|| self.pick_part(&mut rng, None))?;
        Some(self.apply_damage(idx, damage, sharp))
    }

    /// A hit of which `spread` carries on to the struck part's parent as blunt force.
    pub fn hit_spread(&mut self, part: Option<&str>, vanilla_damage: f32, sharp: bool, spread: f32, seed: u64) -> Option<HitOutcome> {
        self.hit_spread_at(part, vanilla_damage, sharp, spread, None, seed)
    }

    /// [`CreatureBody::hit_spread`] with the attacker's height weighing the parts an unaimed blow finds.
    pub fn hit_spread_at(&mut self, part: Option<&str>, vanilla_damage: f32, sharp: bool, spread: f32, height: Option<f32>, seed: u64) -> Option<HitOutcome> {
        let damage = vanilla_damage * DAMAGE_SCALE;
        if !(damage > 0.0) || !damage.is_finite() {
            return None;
        }
        let mut rng = Rng::new(seed);
        let idx = part.and_then(|p| self.resolve_part(p)).or_else(|| self.pick_part(&mut rng, height))?;
        let parent = self.parts[idx].parent.filter(|&p| !self.parts[p].missing);
        let carried = parent.map_or(0.0, |p| (damage * spread).min(self.parts[p].max_hp - self.parts[p].damage));
        let carried = if carried < DAMAGE_SCALE { 0.0 } else { carried };
        let mut outcome = self.apply_damage(idx, damage - carried, sharp);
        if let Some(p) = parent.filter(|_| carried > 0.0 && !self.parts[idx].missing) {
            let second = self.apply_damage(p, carried, false);
            outcome.destroyed.extend(second.destroyed);
            outcome.vital_killed = second.vital_killed;
            outcome.downed = second.downed;
        }
        Some(outcome)
    }

    fn resolve_part(&self, part: &str) -> Option<usize> {
        let mut cur = self.parts.iter().position(|p| p.name == part)?;
        while self.parts[cur].missing {
            cur = self.parts[cur].parent?;
        }
        Some(cur)
    }

    fn apply_damage(&mut self, idx: usize, damage: f32, sharp: bool) -> HitOutcome {
        let part_name = self.parts[idx].name.clone();
        self.parts[idx].damage = (self.parts[idx].damage + damage).min(self.parts[idx].max_hp);
        self.parts[idx].dressed = false;
        let mut destroyed = Vec::new();
        if self.parts[idx].damage >= self.parts[idx].max_hp - 1e-4 {
            self.destroy_part(idx, &mut destroyed);
            if self.bleeds && sharp {
                if let Some(parent) = self.parts[idx].parent {
                    if !self.parts[parent].missing {
                        self.parts[parent].bleed = (self.parts[parent].bleed + 0.35).min(2.0);
                        self.parts[parent].dressed = false;
                    }
                }
            }
        } else if self.bleeds && sharp {
            let rate = (damage / self.parts[idx].max_hp).clamp(0.05, 1.0) * 0.4;
            self.parts[idx].bleed = (self.parts[idx].bleed + rate).min(2.0);
        }
        let vital_killed = self.is_dead();
        let downed = !vital_killed && self.is_downed();
        HitOutcome { part: part_name, damage, destroyed, vital_killed, downed }
    }

    /// Records a wound for the mob visuals on the outer part holding `part`; true when something changed.
    pub fn mark(&mut self, kind: u8, deep: bool, part: &str) -> bool {
        let Some(mut idx) = self.parts.iter().position(|p| p.name == part) else { return false };
        while self.parts[idx].inside {
            let Some(parent) = self.parts[idx].parent else { break };
            idx = parent;
        }
        let kind = kind & MARK_LIVE;
        let part = &mut self.parts[idx];
        let marks = part.marks | kind | if deep { kind << 3 } else { 0 };
        let open = if part.marks & MARK_CUT != 0 { part.cuts.max(1) } else { 0 };
        let cuts = if kind & MARK_CUT != 0 { (open + 1).min(MAX_PART_CUTS) } else { open };
        if part.missing || (marks == part.marks && cuts == open) {
            return false;
        }
        part.marks = marks;
        part.cuts = cuts;
        part.dressed = false;
        true
    }

    /// Closes the marks of unharmed parts once the mob is at full health; a deep one may scar.
    pub fn close_wounds(&mut self, full_health: bool, seed: u64) -> bool {
        if !full_health {
            return false;
        }
        let mut changed = false;
        for (i, p) in self.parts.iter_mut().enumerate() {
            if p.marks & !MARK_HEALED == 0 || p.damage > 1e-4 || p.bleed > 0.0 {
                continue;
            }
            let chance = if p.marks & MARK_DEEP_BURN != 0 {
                super::burns::burn_scar_chance(super::burns::BURN_SCAR_MIN_HP + DEEP_MARK_HP, None)
            } else if p.marks & MARK_DEEP_CUT != 0 {
                super::body::scar_chance(2.0 * DEEP_MARK_HP)
            } else {
                0.0
            };
            if Rng::new(seed ^ i as u64).f32() < chance && p.marks & MARK_SCAR == 0 {
                p.marks |= MARK_SCAR | if p.marks & MARK_DEEP_BURN != 0 { MARK_SCAR_BURN } else { 0 };
            }
            p.marks &= MARK_HEALED;
            p.cuts = 0;
            p.dressed = false;
            changed = true;
        }
        changed
    }

    fn pick_part(&self, rng: &mut Rng, height: Option<f32>) -> Option<usize> {
        let outer: Vec<usize> = self.parts.iter().enumerate().filter(|(_, p)| !p.missing && !p.inside).map(|(i, _)| i).collect();
        let pool = if outer.is_empty() {
            self.parts.iter().enumerate().filter(|(_, p)| !p.missing).map(|(i, _)| i).collect::<Vec<_>>()
        } else {
            outer
        };
        if pool.is_empty() {
            return None;
        }
        let weight = |i: usize| self.parts[i].coverage * height_weight(region(&self.parts[i].name), height);
        let total: f32 = pool.iter().map(|&i| weight(i)).sum();
        let mut roll = rng.f32() * total;
        let mut chosen = pool[0];
        for &i in &pool {
            roll -= weight(i);
            if roll <= 0.0 {
                chosen = i;
                break;
            }
        }
        let inside_children: Vec<usize> = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.missing && p.inside && p.parent == Some(chosen))
            .map(|(i, _)| i)
            .collect();
        if !inside_children.is_empty() {
            let in_total: f32 = inside_children.iter().map(|&i| self.parts[i].coverage).sum();
            let mut in_roll = rng.f32();
            if in_roll < in_total.min(0.5) {
                in_roll *= in_total / in_total.min(0.5);
                for &i in &inside_children {
                    in_roll -= self.parts[i].coverage;
                    if in_roll <= 0.0 {
                        return Some(i);
                    }
                }
            }
        }
        Some(chosen)
    }

    fn destroy_part(&mut self, root: usize, destroyed: &mut Vec<String>) {
        if self.parts[root].missing {
            return;
        }
        self.parts[root].missing = true;
        self.parts[root].damage = self.parts[root].max_hp;
        self.parts[root].bleed = 0.0;
        destroyed.push(self.parts[root].name.clone());
        let children: Vec<usize> = self.parts.iter().enumerate().filter(|(_, p)| p.parent == Some(root) && !p.missing).map(|(i, _)| i).collect();
        for c in children {
            self.destroy_part(c, destroyed);
        }
    }

    pub fn bleed_rate(&self) -> f32 {
        if !self.bleeds {
            return 0.0;
        }
        self.parts.iter().filter(|p| !p.missing).map(|p| p.bleed).sum()
    }

    pub fn tick_bleeding(&mut self, dt_ticks: u64) -> (bool, bool) {
        if dt_ticks == 0 || !self.bleeds {
            return (self.is_downed(), self.is_dead());
        }
        let days = dt_ticks as f32 / DAY_TICKS_F;
        let rate = self.bleed_rate();
        if rate > 0.0 {
            self.blood_loss = (self.blood_loss + rate * days).min(BLOOD_LOSS_DEAD);
            for p in &mut self.parts {
                if p.bleed > 0.0 {
                    p.bleed = (p.bleed - CLOT_PER_DAY * days).max(0.0);
                }
            }
        } else if self.blood_loss > 0.0 {
            self.blood_loss = (self.blood_loss - BLOOD_RECOVERY_PER_DAY * days).max(0.0);
        }
        let dead = self.is_dead();
        let downed = !dead && self.is_downed();
        (downed, dead)
    }

    pub fn heal(&mut self, vanilla_amount: f32) {
        if !(vanilla_amount > 0.0) || !vanilla_amount.is_finite() {
            return;
        }
        let mut left = vanilla_amount * DAMAGE_SCALE;
        for p in &mut self.parts {
            if left <= 0.0 {
                break;
            }
            if !p.missing && p.damage > 0.0 {
                let take = p.damage.min(left);
                p.damage -= take;
                p.bleed = (p.bleed - take / p.max_hp).max(0.0);
                left -= take;
            }
        }
        self.blood_loss = (self.blood_loss - vanilla_amount * 0.03).max(0.0);
    }

    /// Whether there is a wound a tending would help.
    pub fn needs_tend(&self) -> bool {
        self.parts.iter().any(|p| !p.missing && (p.damage > 1e-4 || p.bleed > 0.0))
    }

    /// Dresses the wounds with a treatment of quality `q`: bleeding slows and some health returns.
    pub fn tend(&mut self, q: f32) {
        for p in &mut self.parts {
            p.dressed |= !p.missing && (p.damage > 1e-4 || p.bleed > 0.0);
            p.bleed *= (1.0 - q).clamp(0.0, 1.0);
        }
        self.heal(4.0 * q);
    }

    /// The bleeding that still drips: what no bandage covers.
    pub fn drip_rate(&self) -> f32 {
        if !self.bleeds {
            return 0.0;
        }
        self.parts.iter().filter(|p| !p.missing && !p.dressed).map(|p| p.bleed).sum()
    }

    pub fn pain(&self) -> f32 {
        let total: f32 = self.parts.iter().map(|p| p.damage).sum();
        let scale = (LOAD_FOR_ZERO * self.health_scale).max(1.0);
        (total / scale).clamp(0.0, 1.0)
    }

    pub fn is_dead(&self) -> bool {
        if self.bleeds && self.blood_loss >= BLOOD_LOSS_DEAD {
            return true;
        }
        let mut groups: BTreeMap<&str, bool> = BTreeMap::new();
        for p in &self.parts {
            if let Some(group) = p.vital.as_deref() {
                let alive = groups.entry(group).or_insert(false);
                if !p.missing {
                    *alive = true;
                }
            }
        }
        groups.values().any(|&alive| !alive)
    }

    pub fn is_downed(&self) -> bool {
        if self.bleeds && self.blood_loss >= BLOOD_LOSS_DOWN {
            return true;
        }
        if self.pain() >= PAIN_DOWN {
            return true;
        }
        let mut has_locomotion = false;
        let mut any_intact = false;
        for p in &self.parts {
            if is_locomotion_part(&p.name) {
                has_locomotion = true;
                if !p.missing {
                    any_intact = true;
                }
            }
        }
        has_locomotion && !any_intact
    }

    pub fn is_unhurt(&self) -> bool {
        self.blood_loss <= 1e-4 && self.parts.iter().all(|p| !p.missing && p.damage <= 1e-4)
    }

    pub fn health_fraction(&self) -> f32 {
        let max: f32 = self.parts.iter().map(|p| p.max_hp).sum();
        if !(max > 0.0) {
            return 0.0;
        }
        let cur: f32 = self.parts.iter().map(BodyPartState::hp).sum();
        (cur / max).clamp(0.0, 1.0)
    }

    pub fn missing_fraction(&self) -> f32 {
        let max: f32 = self.parts.iter().map(|p| p.max_hp).sum();
        if !(max > 0.0) {
            return 0.0;
        }
        let missing: f32 = self.parts.iter().filter(|p| p.missing).map(|p| p.max_hp).sum();
        (missing / max).clamp(0.0, 1.0)
    }

    pub fn missing_count(&self) -> usize {
        self.parts.iter().filter(|p| p.missing).count()
    }

    pub fn damaged_parts(&self) -> Vec<(&str, f32, f32, bool)> {
        let mut out: Vec<(&str, f32, f32, bool)> = self
            .parts
            .iter()
            .filter(|p| p.missing || p.damage > 0.01)
            .map(|p| (p.name.as_str(), p.hp(), p.max_hp, p.missing))
            .collect();
        out.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| (a.1 / a.2).total_cmp(&(b.1 / b.2))));
        out
    }
}

/// The colonist part kind a creature part stands in for, by how high it sits.
fn region(name: &str) -> Kind {
    if name.contains("leg") || name.contains("foot") {
        Kind::Leg
    } else if matches!(name, "head" | "neck" | "beak" | "jaw" | "nose") || name.ends_with("_ear") || name.ends_with("_eye") || name.ends_with("_antenna") {
        Kind::Head
    } else {
        Kind::Torso
    }
}

fn is_locomotion_part(name: &str) -> bool {
    name.contains("leg") || name.contains("foot") || name.contains("fin") || name.contains("wing")
}
