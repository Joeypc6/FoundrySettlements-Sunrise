//! Operations in a hospital bed (BP2): take a part out, put a natural part or a prosthetic in.
//!
//! The success chance, the doctor's skill gates, the medicine an operation uses and the mood it costs
//! follow the colony sim's Surgery and Organ harvest pages (`specs/BP2-operations.md`). The code was moved
//! out of `body.rs` (which re-exports it as `body::surgery`).

use super::body::{Blow, Body, Condition, Damage, Death, HurtCtx, Kind, Medicine, PartItem, ROT_DAYS, Rng, Side, State};
use super::infection::{self, Place};
use super::bionics;
use serde::{Deserialize, Serialize};

/// Most open bills one colonist keeps.
pub const MAX_BILLS: usize = 5;

/// The success chance never goes above this (the colony sim's 98 % cap).
pub const CHANCE_CAP: f32 = 0.98;

/// The bed the patient lies in. A hospital bed helps; an operation needs some bed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bed {
    /// Nowhere to lie: refused ([`Refusal::NoBed`]).
    None,
    Bed,
    Hospital,
}

/// The conditions of one operation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// The doctor's Medicine skill, 0 to 10.
    pub skill: u32,
    /// The doctor's manipulation and sight capacities (each counts up to 1.0).
    pub manipulation: f32,
    pub sight: f32,
    pub bed: Bed,
    /// The room's cleanliness (-5 filthy .. +0.6 sterile); `None` outdoors.
    pub cleanliness: Option<f32>,
    /// Light on the table, 0 (dark) to 1.
    pub light: f32,
    pub medicine: Medicine,
}

impl Setting {
    /// A skilled doctor with whole hands and eyes in a lit, sterile hospital bed with medicine.
    pub fn good(skill: u32) -> Setting {
        Setting { skill, manipulation: 1.0, sight: 1.0, bed: Bed::Hospital, cleanliness: Some(STERILE), light: 1.0, medicine: Medicine::Medicine }
    }
}

/// Who lies on the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Patient {
    /// A colonist (consents; lethal removals are refused).
    Colonist,
    /// A prisoner: removals may kill; colonists mind.
    Prisoner,
    /// A stranger's body, dead this many days.
    Corpse { age_days: f32 },
    /// A colonist's body, dead this many days.
    DeadColonist { age_days: f32 },
}

/// What is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Remove(Kind),
    InstallNatural(Condition),
    InstallProsthetic(bionics::Tier),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoSuchPart,
    AlreadyMissing,
    NotRemovable,
    /// It would kill a colonist.
    Lethal,
    WrongSlot,
    SlotOccupied,
    ParentMissing,
    Rotten,
    UnknownItem,
    /// The patient has no bed to lie in.
    NoBed,
}

/// The mood the operation costs (the colony sim's organ harvest thoughts).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoodHit {
    /// What the patient feels, per organ ("my organ harvested", raw the colony sim points).
    pub patient: f32,
    /// What every colonist who knows feels ("knows organ harvested").
    pub colonists: f32,
    /// How long it lasts, in days.
    pub days: f32,
}

/// What came of an operation.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub success: bool,
    /// A removal's part (a natural one carries its health, a prosthetic comes out whole).
    pub item: Option<PartItem>,
    /// An install's old part, when a prosthetic replaced a living one or another prosthetic.
    pub replaced: Option<PartItem>,
    /// The installed item was used up by a failed install.
    pub consumed: bool,
    pub hits: Vec<Blow>,
    pub mood: MoodHit,
    pub died: Option<Death>,
    /// The removal took an infected wound with it (the part's or one of what hangs off it).
    pub cured_infection: bool,
    /// The chance the surgical cut this operation left (or the botch's wound) gets infected: the colony sim's
    /// base chance times the room, the doctor's skill and the medicine. 0 when the cut is on a prosthetic.
    pub infect_chance: f32,
}

// ------------------------------------------------------------------------------------- the bills

/// A part of a body that stays valid across saves: resolved with `Body::find`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PartRef {
    pub kind: Kind,
    pub side: Side,
    pub index: u8,
}

impl PartRef {
    /// The part's index in `body` (`None` if the body has no such part).
    pub fn resolve(&self, body: &Body) -> Option<usize> {
        body.parts.iter().position(|p| p.kind == self.kind && p.side == self.side && p.index == self.index)
    }

    /// The reference to part `idx` of `body`.
    pub fn of(body: &Body, idx: usize) -> Option<PartRef> {
        body.parts.get(idx).map(|p| PartRef { kind: p.kind, side: p.side, index: p.index })
    }
}

/// What a bill asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OpKind {
    /// Take the part out (a colonist's own medical removal, or a prisoner's).
    Remove,
    /// Take the part out of a living prisoner (organ harvest).
    Harvest,
    /// Put an item in.
    Install,
}

/// One order on a patient's Operations page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpBill {
    pub id: u32,
    pub part: PartRef,
    pub op: OpKind,
    /// The item an Install bill names (a natural part or a prosthetic).
    #[serde(default)]
    pub item: Option<String>,
}

/// The doctor skill an operation needs (the colony sim: wooden 3, implants 5; removal 0). Foundry's choice:
/// a simple prosthetic 4 and a natural part 5.
pub fn required_skill(op: OpKind, item: Option<&str>) -> u32 {
    if op != OpKind::Install {
        return 0;
    }
    let Some(item) = item else { return 5 };
    match bionics::tier_of(item) {
        Some(bionics::Tier::Wooden) => 3,
        Some(bionics::Tier::Simple) => 4,
        Some(bionics::Tier::Bionic) | Some(bionics::Tier::Advanced) | Some(bionics::Tier::Relic) => 5,
        None => 5,
    }
}

/// Medicine items an install uses up (herbal or better): 2 for a relic part (the colony sim), 1 for every
/// other install and every removal.
pub fn install_medicine(item: &str) -> u32 {
    if bionics::def(item).is_some_and(|d| d.tier == bionics::Tier::Relic) { 2 } else { 1 }
}

/// Medicine items an operation uses.
pub fn medicine_needed(op: OpKind, item: Option<&str>) -> u32 {
    match op {
        OpKind::Install => install_medicine(item.unwrap_or("")),
        OpKind::Remove | OpKind::Harvest => 1,
    }
}

/// Seconds of surgery (the colony sim removal 33 s, relic install 42 s; natural installs 45 s; a
/// prosthetic takes a sixth of its bench time, 30 to 80 s: Foundry's choice).
pub fn work_secs(op: OpKind, item: Option<&str>) -> u32 {
    match op {
        OpKind::Remove | OpKind::Harvest => 30,
        OpKind::Install => match item.and_then(bionics::def) {
            // The colony sim's 2500 ticks; it has no bench time to derive from.
            Some(def) if def.tier == bionics::Tier::Relic => 42,
            Some(def) => (def.work_secs / 6).clamp(30, 80),
            None => 45,
        },
    }
}

// ---------------------------------------------------------------------------------- the numbers

/// Health of the hairline cut an install leaves around the slot (it carries the infection roll and
/// needs tending, but takes no measurable health).
pub const INSTALL_CUT_HP: f32 = 0.01;

/// The cleanliness of a sterile room (the colony sim's best).
pub const STERILE: f32 = 0.6;
/// The cleanliness of the dirtiest floor the factor spans.
pub const FILTHY: f32 = -5.0;
/// What an operation outdoors is worth (0.6 for the dirt, x 0.85 for no roof).
pub const OUTDOORS_FACTOR: f32 = 0.6 * 0.85;

/// The colony sim's skill factor: 10 % at skill 0, 60 % at 5, 90 % at 10.
pub fn skill_factor(skill: u32) -> f32 {
    let s = skill.min(10) as f32;
    if s <= 5.0 { 0.10 + 0.10 * s } else { 0.60 + 0.06 * (s - 5.0) }
}

pub fn bed_factor(bed: Bed) -> f32 {
    match bed {
        Bed::Hospital => 1.15,
        Bed::Bed => 1.0,
        Bed::None => 0.0,
    }
}

/// The room's cleanliness: 0.6 at -5 up to 1.018 at +0.6 (the ends are the wiki's, between them it is a
/// straight line: Foundry's choice); outdoors 0.51.
pub fn clean_factor(cleanliness: Option<f32>) -> f32 {
    match cleanliness {
        None => OUTDOORS_FACTOR,
        Some(c) => {
            let t = (c.clamp(FILTHY, STERILE) - FILTHY) / (STERILE - FILTHY);
            0.6 + 0.418 * t
        }
    }
}

pub fn light_factor(light: f32) -> f32 {
    0.75 + 0.25 * light.clamp(0.0, 1.0)
}

/// What the medicine is worth to the operation.
pub fn potency(m: Medicine) -> f32 {
    m.potency()
}

fn op_factor(op: Op) -> f32 {
    match op {
        Op::Remove(_) => 1.2,
        Op::InstallNatural(Condition::Rotten) => 0.0,
        Op::InstallNatural(_) | Op::InstallProsthetic(_) => 1.0,
    }
}

/// The chance an operation succeeds (0 to 0.98, the colony sim's cap).
pub fn success_chance(set: &Setting, op: Op) -> f32 {
    let p = skill_factor(set.skill)
        * set.manipulation.clamp(0.0, 1.0)
        * set.sight.clamp(0.0, 1.0)
        * bed_factor(set.bed)
        * clean_factor(set.cleanliness)
        * light_factor(set.light)
        * potency(set.medicine)
        * op_factor(op);
    p.clamp(0.0, CHANCE_CAP)
}

// --------------------------------------------------------------------------------------- mood

/// The mood cost of taking a part from someone (the colony sim "Organ harvest").
pub fn mood_cost(patient: Patient) -> MoodHit {
    match patient {
        // A colonist's own medical removal is consensual; a stranger's body is nobody's.
        Patient::Colonist | Patient::Corpse { .. } => MoodHit::default(),
        Patient::Prisoner => MoodHit { patient: -30.0, colonists: -5.0, days: 7.5 },
        Patient::DeadColonist { .. } => MoodHit { patient: 0.0, colonists: -5.0, days: 7.5 },
    }
}

// ------------------------------------------------------------------------------------- the code

/// FILTH-FL3: a room's share of an infection's base chance, straight lines through 1.0 at -5, 0.5 at 0 and
/// 0.32 at +0.6 (the colony sim's 50 % and 32 %; the dirty end is Foundry's choice); outdoors 1.0. Surgery and
/// tending both read it.
pub fn infect_room(cleanliness: Option<f32>) -> f32 {
    let Some(c) = cleanliness else { return infection::cleanliness_factor(Place::Outdoors) };
    let (room, sterile) = (infection::cleanliness_factor(Place::Indoors), infection::cleanliness_factor(Place::Sterile));
    if c < 0.0 {
        room + (1.0 - room) * (c.max(FILTHY) / FILTHY)
    } else {
        room + (sterile - room) * (c.min(STERILE) / STERILE)
    }
}

/// The room's term of a tend quality: 10 points per point of cleanliness, at worst -20; outdoors 0.
pub fn tend_room_quality(cleanliness: Option<f32>) -> f32 {
    cleanliness.map_or(0.0, |c| (c * 0.1).clamp(-0.2, STERILE * 0.1))
}

/// [`infect_room`] of where the operation takes place.
pub fn room_infect_factor(set: &Setting) -> f32 {
    infect_room(set.cleanliness)
}

/// What the doctor's skill does to the chance a cut festers: 1.5 at skill 0, 1.0 at 5, 0.5 at 10.
pub fn infect_skill_factor(skill: u32) -> f32 {
    1.5 - 0.1 * skill.min(10) as f32
}

/// What the medicine does to it: none is worst (1.5), advanced medicine best (0.4).
pub fn infect_medicine_factor(m: Medicine) -> f32 {
    match m {
        Medicine::None => 1.5,
        Medicine::Herbal => 1.0,
        Medicine::Medicine => 0.7,
        Medicine::Advanced => 0.4,
    }
}

/// The factor a surgical cut's base chance is multiplied by (BP2: room, skill and medicine together).
pub fn infect_factor(set: &Setting) -> f32 {
    room_infect_factor(set) * infect_skill_factor(set.skill) * infect_medicine_factor(set.medicine)
}

/// The chance a surgical cut on living flesh gets infected under `set`.
pub fn infect_chance(set: &Setting) -> f32 {
    (infection::base_chance(Damage::Cut) * infect_factor(set)).clamp(0.0, 1.0)
}

/// A botched operation: the part (or what carries it) is hurt, rarely badly. The cut may infect.
fn botch(body: &mut Body, rng: &mut Rng, part: usize, set: &Setting, hits: &mut Vec<Blow>) {
    let max = body.parts[part].max_hp;
    let ctx = HurtCtx::surgery(rng, infect_factor(set));
    hits.push(body.hurt_ctx(part, max * 0.3, Damage::Cut, ctx));
    if rng.chance(0.1) {
        hits.push(body.damage(rng, 25.0, Damage::Cut));
    }
}

fn is_living(patient: Patient) -> bool {
    matches!(patient, Patient::Colonist | Patient::Prisoner)
}

/// How long a body has been dead (0 for the living).
pub fn corpse_age(patient: Patient) -> f32 {
    match patient {
        Patient::Corpse { age_days } | Patient::DeadColonist { age_days } => age_days,
        _ => 0.0,
    }
}

/// A body's age from the day it died (`died_day`) and today: a body item stores the day, not the age.
pub fn corpse_age_days(died_day: f32, today: f32) -> f32 {
    (today - died_day).max(0.0)
}

/// Every part that hangs off `idx`, however deep.
fn descendants(body: &Body, idx: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![idx];
    while let Some(i) = stack.pop() {
        for c in body.children(i) {
            out.push(c);
            stack.push(c);
        }
    }
    out
}

/// Whether taking `part` out of `body` would kill a living colonist.
pub fn would_kill(body: &Body, part: usize) -> bool {
    let mut probe = body.clone();
    probe.destroy_for_surgery(part);
    probe.is_dead()
}

/// Takes the natural part (or the prosthetic) at `part` out. A living colonist may not lose what
/// would kill them; a prisoner may (and dies); a body gives parts while fresh, with no failure.
pub fn remove(body: &mut Body, rng: &mut Rng, part: usize, set: &Setting, patient: Patient) -> Result<Report, Refusal> {
    let p = body.parts.get(part).ok_or(Refusal::NoSuchPart)?;
    if matches!(p.state, State::Missing) {
        return Err(Refusal::AlreadyMissing);
    }
    if body.is_covered(part) {
        return Err(Refusal::SlotOccupied);
    }
    let kind = p.kind;
    let natural = matches!(p.state, State::Natural);
    if natural && !kind.is_removable() {
        return Err(Refusal::NotRemovable);
    }
    if is_living(patient) && set.bed == Bed::None {
        return Err(Refusal::NoBed);
    }
    if !is_living(patient) && corpse_age(patient) >= ROT_DAYS {
        return Err(Refusal::Rotten);
    }
    if patient == Patient::Colonist && would_kill(body, part) {
        return Err(Refusal::Lethal);
    }
    let chance = if is_living(patient) { success_chance(set, Op::Remove(kind)) } else { 1.0 };
    let mood = mood_cost(patient);
    let mut report = Report { success: false, item: None, replaced: None, consumed: false, hits: Vec::new(), mood, died: None, cured_infection: false, infect_chance: 0.0 };
    if !rng.chance(chance) {
        report.mood = MoodHit::default();
        botch(body, rng, part, set, &mut report.hits);
        report.infect_chance = if matches!(body.parts[part].state, State::Natural) { infect_chance(set) } else { 0.0 };
        report.died = body.death();
        return Ok(report);
    }
    let hp = body.eff_hp(part);
    let item = match &body.parts[part].state {
        State::Natural => PartItem::natural(kind, hp),
        State::Fitted { item, .. } => Some(PartItem::artificial(item, hp)),
        State::Missing => None,
    };
    // The cut takes its injuries with it, an infection too.
    report.cured_infection = std::iter::once(part).chain(descendants(body, part)).any(|g| body.parts[g].injuries.iter().any(|i| i.infection.is_some()));
    let parent = body.parts[part].parent;
    let wounds = parent.map_or(0, |p| body.parts[p].injuries.len());
    body.destroy_for_surgery(part);
    // A new stump wound is a surgery cut: it may infect (never on a prosthetic: it feels and festers nothing).
    if let Some(p) = parent {
        let now = body.parts[p].injuries.len();
        if now > wounds {
            let base = if natural { infection::base_chance(Damage::Cut) } else { 0.0 };
            body.add_infection_check(rng, p, now - 1, base, infect_factor(set));
            report.infect_chance = (base * infect_factor(set)).clamp(0.0, 1.0);
        }
    }
    report.success = true;
    report.item = item.map(|mut i| {
        i.age_days = corpse_age(patient);
        i
    });
    report.died = body.death();
    Ok(report)
}

/// Puts a natural part or a prosthetic in at `part`. Natural parts go in a missing slot of the
/// same kind; prosthetics also over a living part (which comes out as an item) or another
/// prosthetic. A failed install uses the item up.
pub fn install(body: &mut Body, rng: &mut Rng, part: usize, item: &PartItem, set: &Setting) -> Result<Report, Refusal> {
    let p = body.parts.get(part).ok_or(Refusal::NoSuchPart)?;
    let slot = item.slot().ok_or(Refusal::UnknownItem)?;
    if p.kind != slot {
        return Err(Refusal::WrongSlot);
    }
    if let Some(parent) = p.parent {
        if body.is_missing(parent) {
            return Err(Refusal::ParentMissing);
        }
        if body.is_covered(part) {
            return Err(Refusal::SlotOccupied);
        }
    }
    if set.bed == Bed::None {
        return Err(Refusal::NoBed);
    }
    let natural_item = item.is_natural();
    let op = if natural_item {
        if item.condition() == Condition::Rotten {
            return Err(Refusal::Rotten);
        }
        if !matches!(p.state, State::Missing) {
            return Err(Refusal::SlotOccupied);
        }
        Op::InstallNatural(item.condition())
    } else {
        let tier = bionics::tier_of(&item.item).ok_or(Refusal::UnknownItem)?;
        Op::InstallProsthetic(tier)
    };
    let mut report = Report { success: false, item: None, replaced: None, consumed: false, hits: Vec::new(), mood: MoodHit::default(), died: None, cured_infection: false, infect_chance: 0.0 };
    if !rng.chance(success_chance(set, op)) {
        report.consumed = true;
        botch(body, rng, part, set, &mut report.hits);
        report.infect_chance = if matches!(body.parts[part].state, State::Natural) { infect_chance(set) } else { 0.0 };
        report.died = body.death();
        return Ok(report);
    }
    // What stood there comes out.
    let old_hp = body.eff_hp(part);
    let old = match &body.parts[part].state {
        State::Natural => PartItem::natural(body.parts[part].kind, old_hp),
        State::Fitted { item, .. } => Some(PartItem::artificial(item, old_hp)),
        State::Missing => None,
    };
    report.replaced = old;
    let max = body.parts[part].max_hp;
    let all: Vec<usize> = descendants(body, part);
    if natural_item {
        // The part and what hangs off it come back, wounded as the item was.
        body.parts[part].state = State::Natural;
        for g in all {
            body.parts[g].state = State::Natural;
            body.parts[g].injuries.clear();
            body.parts[g].scar = 0.0;
            body.parts[g].scar_marks = 0;
        }
    } else {
        let efficiency = bionics::efficiency_of(&item.item).ok_or(Refusal::UnknownItem)?;
        body.parts[part].state = State::Fitted { item: item.item.clone(), efficiency };
        for g in all {
            body.parts[g].state = State::Missing;
            body.parts[g].injuries.clear();
        }
    }
    body.parts[part].injuries.clear();
    body.parts[part].scar = 0.0;
    body.parts[part].scar_marks = 0;
    body.close_stump(part);
    body.drop_partless_conditions();
    if item.hp < 1.0 {
        // A part that was hurt comes back hurt (a blunt, bloodless wound of what it lacked).
        body.hurt(part, (1.0 - item.hp) * max, Damage::Blunt);
    }
    // The cut that let the part in: a small wound on the flesh around the slot (the parent, or the part
    // itself when it hangs off nothing). It may fester, the more so with a poor doctor, a dirty room or no
    // medicine; on a prosthetic ancestor it never does (`hurt_ctx` gives a fitted part no chance).
    let site = body.parts[part].parent.unwrap_or(part);
    if matches!(body.parts[site].state, State::Natural) {
        let before = body.parts[site].injuries.len();
        let ctx = HurtCtx::surgery(rng, infect_factor(set));
        body.hurt_ctx(site, INSTALL_CUT_HP, Damage::Cut, ctx);
        if let Some(cut) = body.parts[site].injuries.get(before) {
            report.infect_chance = cut.infect_p;
        }
    }
    report.success = true;
    report.died = body.death();
    Ok(report)
}
