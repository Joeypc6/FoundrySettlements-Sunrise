//! Revival serum: resurrect dead colonists from intact corpses with decay-scaled risks.
//!
//! A rare one-use item (`foundry_settlements:revival_serum`) restores a dead colonist from a fresh
//! or rotting human corpse that kept a [`DeadColonist`] snapshot. Dessicated remains (`rot >= 2.0`)
//! are refused without consuming the serum. Revival heals lethal wounds and regenerates vital
//! organs, sets blood to a safe recovery floor, applies [`RevivalSickness`] (~2.5 game days), and
//! rolls decay-scaled side effects ([`RevivalSideEffect`]) when enabled.

use super::body::Rng;
use super::camp::{Camp, Colonist, idle};
use super::corpses::{BLOCK, Corpse, Stage};
use super::kinship;
use super::people::EventKind;
use super::rules::Rules;
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::{ColonistId, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The revival serum item id (max stack 1, one-use).
pub const SERUM_ITEM: &str = "foundry_settlements:revival_serum";
pub const ADMINISTER_TICKS: u32 = 100;
/// Deep structure chest tables eligible for the rare serum drop.
pub const DEEP_CHEST_LOOT_TABLES: &[&str] = &[
    "minecraft:chests/ancient_city",
    "minecraft:chests/stronghold_corridor",
    "minecraft:chests/stronghold_crossing",
    "minecraft:chests/stronghold_library",
    "minecraft:chests/bastion_treasure",
];
/// Independent rare-drop roll for an eligible deep chest, gated by the serum loot rule.
pub fn roll_deep_chest_serum(table: &str, enabled: bool, rng: &mut Rng) -> bool {
    enabled && DEEP_CHEST_LOOT_TABLES.contains(&table) && rng.chance(1.0 / 512.0)
}
/// End-of-tree research node (child of `foundry/relic`, University level 5).
pub const RESEARCH: &str = "foundry/revival_serum";
/// Duration of revival sickness in game hours (~2.5 game days).
pub const SICKNESS_HOURS: f32 = 60.0;
/// Safe blood recovery floor set upon revival.
pub const RECOVERY_BLOOD: f32 = 0.65;
/// Days for untreated revival psychosis to progress to fatal severity.
pub const PSYCHOSIS_DAYS_TO_FATAL: f32 = 6.0;
/// Late-game ingredients required if `revival_serum_craftable` is enabled.
pub const SYNTHESIS_INGREDIENTS: &[(&str, u32)] = &[
    ("minecraft:nether_star", 1),
    ("minecraft:enchanted_golden_apple", 2),
    ("minecraft:echo_shard", 8),
];
/// Minimum Smith skill when optional synthesis is enabled.
pub const SYNTHESIS_SKILL: u32 = 9;
/// Bench work seconds when optional synthesis is enabled.
pub const SYNTHESIS_WORK_SECS: u32 = 600;

const fn def(
    key: &'static str,
    lang: &'static str,
    en: &'static str,
    raw: i32,
    span: u64,
    stack_limit: u8,
) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span, stack_limit, stack_mult: DEFAULT_MULT, nullified_by: &[] }
}

/// Thought on the revived colonist: glad to be alive again.
pub const BACK_FROM_THE_DEAD: ThoughtDef = def(
    "back_from_the_dead",
    "thought.foundry_settlements.back_from_the_dead",
    "Back from the dead",
    12,
    5 * DAY,
    1,
);

/// Thought on colonists who shared a positive bond with the revived colonist.
pub const REVIVED_LOVED_ONE: ThoughtDef = def(
    "revived_loved_one",
    "thought.foundry_settlements.revived_loved_one",
    "Revived friend",
    10,
    5 * DAY,
    2,
);

/// Every thought def of this module, for `thoughts::KNOWN`.
pub const DEFS: [&ThoughtDef; 2] = [&BACK_FROM_THE_DEAD, &REVIVED_LOVED_ONE];

/// Temporary post-revival condition lasting ~2.5 game days.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevivalSickness {
    pub hours_left: f32,
    #[serde(default = "default_sickness_hours")]
    pub total_hours: f32,
}

fn default_sickness_hours() -> f32 {
    SICKNESS_HOURS
}

impl RevivalSickness {
    pub fn new() -> Self {
        Self { hours_left: SICKNESS_HOURS, total_hours: SICKNESS_HOURS }
    }

    /// Remaining severity in `0.0..=1.0`.
    pub fn severity(&self) -> f32 {
        if self.total_hours <= 0.0 {
            return 0.0;
        }
        (self.hours_left / self.total_hours).clamp(0.0, 1.0)
    }

    /// Additive consciousness penalty (strong enough at 1.0 to leave the colonist initially downed).
    pub fn consciousness_penalty(&self) -> f32 {
        0.75 * self.severity()
    }

    /// Multiplicative moving factor while sick.
    pub fn moving_mult(&self) -> f32 {
        (1.0 - 0.50 * self.severity()).clamp(0.1, 1.0)
    }

    /// Multiplicative manipulation factor while sick.
    pub fn manipulation_mult(&self) -> f32 {
        (1.0 - 0.45 * self.severity()).clamp(0.1, 1.0)
    }

    /// Probability of a nausea/vomit bout over `hours` of sickness.
    pub fn vomit_chance(&self, hours: f32) -> f32 {
        (0.15 * self.severity() * hours.max(0.0)).clamp(0.0, 1.0)
    }

    /// Advances by `hours`; returns `true` while still active.
    pub fn tick(&mut self, hours: f32) -> bool {
        self.hours_left = (self.hours_left - hours.max(0.0)).max(0.0);
        self.hours_left > 0.0
    }
}

impl Default for RevivalSickness {
    fn default() -> Self {
        Self::new()
    }
}

/// Decay-scaled side effects that can occur when reviving a corpse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SideEffectKind {
    /// Degrades eye efficiency and sight capacity.
    Blindness,
    /// Reduces brain/consciousness efficiency and learning rate.
    CognitiveImpairment,
    /// Progresses over several days toward severe mental breaks and death if uncured.
    RevivalPsychosis,
}

impl SideEffectKind {
    /// Display line for the body sheet with severity percentage.
    pub fn sheet_line(self, severity: f32) -> Line {
        let pct = format!("{:.0}", severity.clamp(0.0, 1.0) * 100.0);
        match self {
            SideEffectKind::Blindness => {
                line!("screen.foundry_settlements.revival_blindness_line", "Revival blindness: %s%%", pct)
            }
            SideEffectKind::CognitiveImpairment => {
                line!("screen.foundry_settlements.revival_cognitive_line", "Cognitive impairment: %s%%", pct)
            }
            SideEffectKind::RevivalPsychosis => {
                line!("screen.foundry_settlements.revival_psychosis_line", "Revival psychosis: %s%%", pct)
            }
        }
    }

    /// Short human-readable name for chat notices.
    pub fn name_line(self) -> Line {
        match self {
            SideEffectKind::Blindness => {
                line!("message.foundry_settlements.revival_effect_blindness", "revival blindness")
            }
            SideEffectKind::CognitiveImpairment => {
                line!("message.foundry_settlements.revival_effect_cognitive", "cognitive impairment")
            }
            SideEffectKind::RevivalPsychosis => {
                line!("message.foundry_settlements.revival_effect_psychosis", "revival psychosis")
            }
        }
    }
}

/// One active side effect on a revived colonist's body.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevivalSideEffect {
    pub kind: SideEffectKind,
    /// Severity in `0.0..=1.0`. For `RevivalPsychosis`, reaching `1.0` is fatal.
    pub severity: f32,
}

impl RevivalSideEffect {
    /// Advances time-dependent side effects by `hours`.
    pub fn tick(&mut self, hours: f32) {
        if self.kind == SideEffectKind::RevivalPsychosis && hours > 0.0 {
            let delta = hours / (PSYCHOSIS_DAYS_TO_FATAL * 24.0);
            self.severity = (self.severity + delta).clamp(0.0, 1.0);
        }
    }

    /// Sight multiplier from this effect (`1.0` if unaffected).
    pub fn sight_mult(&self) -> f32 {
        match self.kind {
            SideEffectKind::Blindness => (1.0 - 0.85 * self.severity.clamp(0.0, 1.0)).clamp(0.05, 1.0),
            _ => 1.0,
        }
    }

    /// Brain/consciousness multiplier from this effect (`1.0` if unaffected).
    pub fn consciousness_mult(&self) -> f32 {
        match self.kind {
            SideEffectKind::CognitiveImpairment => (1.0 - 0.35 * self.severity.clamp(0.0, 1.0)).clamp(0.4, 1.0),
            SideEffectKind::RevivalPsychosis => (1.0 - 0.20 * self.severity.clamp(0.0, 1.0)).clamp(0.6, 1.0),
            SideEffectKind::Blindness => 1.0,
        }
    }

    /// Learning / XP multiplier from this effect (`1.0` if unaffected).
    pub fn learning_mult(&self) -> f32 {
        match self.kind {
            SideEffectKind::CognitiveImpairment => (1.0 - 0.40 * self.severity.clamp(0.0, 1.0)).clamp(0.3, 1.0),
            _ => 1.0,
        }
    }
}

impl Camp {
    /// Whether a newcomer may not be called `n`: somebody here has the name (living, captive, guest,
    /// visitor or caravan), or a body that can still be revived does. Every path that names a newcomer
    /// asks this (`revival_tests::no_path_gives_a_newcomer_the_name_of_someone_who_can_be_revived`).
    pub(crate) fn name_taken(&self, n: &str) -> bool {
        self.colonists.iter().any(|c| c.name == n)
            || self.kidnapped.iter().any(|k| k.info.name == n)
            || self.trade.guests.iter().any(|g| g.name == n)
            || self.trade.caravan.as_ref().is_some_and(|c| c.name == n)
            || self.visitor.as_ref().is_some_and(|v| v.name == n)
            || self.name_held_by_the_dead(n)
    }

    /// The first of `names`, from `start` round, that a newcomer may have.
    pub(crate) fn free_name<'a>(&self, names: &[&'a str], start: usize) -> Option<&'a str> {
        (0..names.len()).map(|k| names[(start + k) % names.len()]).find(|n| !self.name_taken(n))
    }

    /// A body that can still be revived keeps its name, wherever it is: lying, buried, bagged or walking.
    fn name_held_by_the_dead(&self, n: &str) -> bool {
        let held = |c: &super::corpses::Corpse| c.name == n && c.snapshot.is_some();
        self.corpses.iter().any(held)
            || self.burials.iter().any(|b| b.name == n && b.body.as_ref().is_some_and(|c| c.snapshot.is_some()))
            || self.bagged.iter().any(|b| held(&b.corpse))
            || self.risen.iter().any(|r| held(&r.corpse))
    }
}

/// Snapshot of a dead colonist kept on their [`Corpse`] until the corpse becomes dessicated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeadColonist {
    pub colonist: Box<Colonist>,
    /// Bond scores other colonists held toward this colonist at death (`(other_id, score)`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peer_bonds: Vec<(u32, i32)>,
    /// Their lover at death (the tie itself ends with the death).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lover: Option<u32>,
}

/// Why a corpse could not be revived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviveError {
    NoCorpse,
    NotHuman,
    NoSnapshot,
    Dessicated,
    Carried,
    CampFull,
}

impl ReviveError {
    pub fn line(self) -> Line {
        match self {
            ReviveError::NoCorpse => {
                line!("message.foundry_settlements.revive_no_corpse", "There is no corpse here to revive.")
            }
            ReviveError::NotHuman => {
                line!("message.foundry_settlements.revive_not_human", "Revival serum only works on human remains.")
            }
            ReviveError::NoSnapshot => {
                line!("message.foundry_settlements.revive_no_snapshot", "These remains cannot be revived.")
            }
            ReviveError::Dessicated => {
                line!("message.foundry_settlements.revive_dessicated", "The corpse is too dessicated to revive.")
            }
            ReviveError::Carried => {
                line!("message.foundry_settlements.revive_carried", "Set the corpse down before using revival serum.")
            }
            ReviveError::CampFull => {
                line!("message.foundry_settlements.revive_camp_full", "The colony has no room for another colonist.")
            }
        }
    }
}

/// Result of a successful revival.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviveOutcome {
    pub id: ColonistId,
    pub name: String,
    pub pos: Pos,
    pub side_effect: Option<SideEffectKind>,
}

/// Why serum synthesis at a bench is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthesisRefusal {
    /// `revival_serum_craftable` rule is false (the default).
    Disabled,
    /// `foundry/revival_serum` research is not completed yet.
    NeedsResearch(&'static str),
}

impl SynthesisRefusal {
    pub fn line(self) -> Line {
        match self {
            SynthesisRefusal::Disabled => {
                line!("message.foundry_settlements.revive_not_craftable", "Revival serum cannot be crafted under current colony rules.")
            }
            SynthesisRefusal::NeedsResearch(_) => {
                line!("message.foundry_settlements.revive_needs_research", "Needs the Revival Serum research first.")
            }
        }
    }
}

/// Base probability of rolling a side effect as a function of corpse `rot` (`0.0..2.0`).
///
/// Strictly monotonic on `[0.0, 2.0)`:
/// - Frozen / very fresh (`0.0..0.15`): ~2% to 3%
/// - Fresh (`0.15..1.0`): smoothly rises from 3% to 25%
/// - Rotting (`1.0..2.0`): sharply rises from 25% to 80%
pub fn side_effect_chance(rot: f32) -> f32 {
    if !rot.is_finite() || rot <= 0.0 {
        return 0.02;
    }
    let r = rot.min(2.0);
    if r < 0.15 {
        0.02 + 0.01 * (r / 0.15)
    } else if r < 1.0 {
        0.03 + 0.22 * ((r - 0.15) / 0.85)
    } else {
        0.25 + 0.55 * (r - 1.0)
    }
}

/// Rolls an optional decay-scaled side effect for a corpse at `rot`.
pub fn roll_side_effect(rot: f32, rng: &mut Rng) -> Option<RevivalSideEffect> {
    let p = side_effect_chance(rot);
    if !rng.chance(p) {
        return None;
    }
    let r = rot.clamp(0.0, 2.0);
    let pick = rng.f32();
    let kind = if r < 1.0 {
        // Fresh: Blindness 45%, CognitiveImpairment 35%, RevivalPsychosis 20%.
        if pick < 0.45 {
            SideEffectKind::Blindness
        } else if pick < 0.80 {
            SideEffectKind::CognitiveImpairment
        } else {
            SideEffectKind::RevivalPsychosis
        }
    } else {
        // Rotting: higher weight toward severe effects (Psychosis 40%, Cognitive 35%, Blindness 25%).
        if pick < 0.25 {
            SideEffectKind::Blindness
        } else if pick < 0.60 {
            SideEffectKind::CognitiveImpairment
        } else {
            SideEffectKind::RevivalPsychosis
        }
    };
    let severity = match kind {
        SideEffectKind::RevivalPsychosis => 0.10 + 0.15 * (r / 2.0),
        SideEffectKind::Blindness | SideEffectKind::CognitiveImpairment => 0.50 + 0.50 * (r / 2.0),
    };
    Some(RevivalSideEffect { kind, severity: severity.clamp(0.05, 1.0) })
}

/// Checks whether a camp may synthesize revival serum (never craftable early; requires config toggle + end-of-tree research).
pub fn can_synthesize(camp: &Camp, rules: &Rules) -> Result<(), SynthesisRefusal> {
    if !rules.revival_serum_craftable {
        return Err(SynthesisRefusal::Disabled);
    }
    if !camp.research.done.contains(RESEARCH) {
        return Err(SynthesisRefusal::NeedsResearch(RESEARCH));
    }
    Ok(())
}

/// Tooltip lines for `foundry_settlements:revival_serum`.
pub fn tooltip_lines(item: &str) -> Vec<Line> {
    if item != SERUM_ITEM {
        return Vec::new();
    }
    vec![
        line!("tooltip.foundry_settlements.revival_serum_use", "Use on an intact colonist corpse to revive them."),
        line!("tooltip.foundry_settlements.revival_serum_risk", "Cannot revive dessicated remains; decayed bodies risk side effects."),
    ]
}

impl Camp {
    pub fn revival_job(&self, corpse_id: u32, marked: bool, available_serum: u32, w: &dyn World) -> Option<super::jobs::JobKey> {
        if !marked || available_serum == 0 || !self.research.done.contains(RESEARCH) {
            return None;
        }
        let (corpse, _) = self.can_revive_corpse(corpse_id).ok()?;
        if !corpse.placed || w.block(corpse.pos).id() != Some(BLOCK) {
            return None;
        }
        Some(super::jobs::JobKey::Revive { corpse: corpse_id })
    }

    pub fn mark_for_revival(&mut self, corpse_id: u32, w: &dyn World) -> bool {
        if self.can_revive_corpse(corpse_id).is_err() || !self.corpses.iter().any(|c| c.id == corpse_id && c.placed && w.block(c.pos).id() == Some(BLOCK)) {
            return false;
        }
        for i in 0..self.colonists.len() {
            if self.colonists[i].task.as_ref().is_some_and(|t| matches!(&t.kind, super::camp::TaskKind::Job(super::jobs::JobKey::Bury { corpse, .. } | super::jobs::JobKey::Undertake { corpse, .. }) if *corpse == corpse_id)) {
                self.abort(i);
            }
        }
        if !self.revival_marks.contains(&corpse_id) {
            self.revival_marks.push(corpse_id);
        }
        self.rt.last_plan = None;
        true
    }

    pub fn unmark_revival(&mut self, corpse_id: u32) {
        self.revival_marks.retain(|id| *id != corpse_id);
        for i in 0..self.colonists.len() {
            if self.colonists[i].task.as_ref().is_some_and(|t| matches!(&t.kind, super::camp::TaskKind::Job(super::jobs::JobKey::Revive { corpse }) if *corpse == corpse_id)) {
                self.abort(i);
            }
        }
        self.rt.board.retain(|j| j.key != super::jobs::JobKey::Revive { corpse: corpse_id });
        self.rt.last_plan = None;
    }

    pub(crate) fn plan_revivals(&mut self, w: &dyn World, board: &mut Vec<super::jobs::Job>) {
        let stale: Vec<u32> = self.revival_marks.iter().copied().filter(|id| !self.corpses.iter().any(|c| c.id == *id && c.human && c.snapshot.is_some() && c.rot < 2.0)).collect();
        for id in stale { self.unmark_revival(id); }
        self.revival_marks.sort_unstable();
        self.revival_marks.dedup();
        board.retain(|j| !matches!(&j.key, super::jobs::JobKey::Bury { corpse, .. } | super::jobs::JobKey::Undertake { corpse, .. } if self.revival_marks.contains(corpse)));
        let stock = self.stock(w, SERUM_ITEM);
        for &id in &self.revival_marks {
            if self.rt.claims.keys().any(|k| matches!(k, super::jobs::JobKey::Bury { corpse, .. } | super::jobs::JobKey::Undertake { corpse, .. } if *corpse == id)) { continue; }
            let Some(key) = self.revival_job(id, true, stock, w) else { continue };
            if board.iter().any(|j| j.key == key) { continue; }
            let pos = self.corpses.iter().find(|c| c.id == id).unwrap().pos;
            board.push(super::jobs::Job { key, at: pos, urgent: false, detail: super::jobs::Detail::Revive });
        }
    }

    /// Checks whether `corpse_id` can be revived right now (without mutating state).
    pub fn can_revive_corpse(&self, corpse_id: u32) -> Result<(&Corpse, &str), ReviveError> {
        let corpse = self.corpses.iter().find(|c| c.id == corpse_id).ok_or(ReviveError::NoCorpse)?;
        if !corpse.human {
            return Err(ReviveError::NotHuman);
        }
        if self.corpse_aloft(corpse) {
            return Err(ReviveError::Carried);
        }
        if corpse.stage() == Stage::Dessicated || corpse.rot >= 2.0 {
            return Err(ReviveError::Dessicated);
        }
        let Some(snap) = corpse.snapshot.as_ref() else {
            return Err(ReviveError::NoSnapshot);
        };
        if self.colonists.iter().filter(|c| c.prisoner.is_none()).count() >= self.cap() {
            return Err(ReviveError::CampFull);
        }
        Ok((corpse, snap.colonist.name.as_str()))
    }

    /// Finds the corpse lying at `pos`, if any.
    pub fn corpse_at(&self, pos: Pos) -> Option<&Corpse> {
        self.corpses.iter().find(|c| c.pos == pos && c.placed)
    }

    /// Consumes a corpse record, removes its marker block, restores the dead colonist with
    /// [`RevivalSickness`] and decay-scaled [`RevivalSideEffect`] roll, updates their memorial,
    /// and applies revival mood thoughts.
    pub fn revive_corpse(
        &mut self,
        corpse_id: u32,
        new_uuid: u128,
        now: u64,
        w: &mut dyn World,
    ) -> Result<ReviveOutcome, ReviveError> {
        let (outcome, placed) = self.revive_corpse_record(corpse_id, new_uuid, now)?;
        if placed && w.block(outcome.pos).id() == Some(BLOCK) {
            let _ = w.clear_block(outcome.pos, BLOCK);
        }
        Ok(outcome)
    }

    /// Pure-state half of [`Self::revive_corpse`]; returns `(outcome, was_placed)` so the engine
    /// can clear the corpse marker block outside the state lock.
    pub fn revive_corpse_record(
        &mut self,
        corpse_id: u32,
        new_uuid: u128,
        now: u64,
    ) -> Result<(ReviveOutcome, bool), ReviveError> {
        self.can_revive_corpse(corpse_id)?;
        let idx = self.corpses.iter().position(|c| c.id == corpse_id).ok_or(ReviveError::NoCorpse)?;
        self.unmark_revival(corpse_id);
        let corpse = self.corpses.remove(idx);
        // Unlooted stacks drop where the body lay.
        if corpse.gear_key != 0 {
            self.rt.removals.push(super::corpses::Corpse { placed: false, apparel: Vec::new(), snapshot: None, ..corpse.clone() });
        }
        let pos = corpse.pos;
        let placed = corpse.placed;
        let rot = corpse.rot;
        let died_at = corpse.died;
        let snap = corpse.snapshot.ok_or(ReviveError::NoSnapshot)?;
        let mut colonist = *snap.colonist;
        let id = colonist.id;
        let name = colonist.name.clone();

        // Restore living state and clear transient work/sleep flags.
        colonist.uuid = new_uuid;
        colonist.task = None;
        colonist.duty = None;
        colonist.asleep = false;
        colonist.sick = false;
        colonist.sickbed = None;
        colonist.bitten = None;
        // Whatever the weather did to them would kill them again at the next pass.
        colonist.ash_sickness = 0.0;
        colonist.exposure = Default::default();
        colonist.status = idle();
        colonist.tonics.renew(now);

        // Heal lethal wounds, restore vital organs, set recovery blood floor, apply sickness and decay roll.
        let side_effects_on = self.rt.rules.revival_side_effects;
        let side_effect = colonist.body.revive_with_serum(rot, side_effects_on, &mut colonist.body_rng);

        // Mood thought on the revived colonist.
        let traits = colonist.traits.clone();
        colonist.thoughts.add_def(&BACK_FROM_THE_DEAD, BACK_FROM_THE_DEAD.raw, now, &traits, None);
        colonist.memory.record(now, EventKind::Welcomed);

        // Restore peer bonds and cheer friends, and the lover whatever their score.
        let mut cheered: BTreeSet<u32> = snap.lover.into_iter().collect();
        for (other_id, score) in snap.peer_bonds {
            if let Some(other) = self.colonists.iter_mut().find(|c| c.id.0 == other_id) {
                other.bonds.colonists.insert(id.0, score);
                if score > 0 {
                    cheered.insert(other_id);
                }
            }
        }
        for other in self.colonists.iter_mut().filter(|c| cheered.contains(&c.id.0)) {
            let o_traits = other.traits.clone();
            other.thoughts.add_def(&REVIVED_LOVED_ONE, REVIVED_LOVED_ONE.raw, now, &o_traits, None);
        }
        // The couple stands again when neither has a new lover.
        if let Some(lover) = snap.lover.map(ColonistId) {
            if self.index(lover).is_some() && !kinship::has_lover(&self.kin, lover) && !kinship::has_lover(&self.kin, id) {
                self.kin.push(kinship::Tie { a: id, b: lover, kind: kinship::TieKind::Lover });
            }
        }
        self.rt.revival_bursts.push(pos);

        // Update memorial entry to note revival.
        if let Some(m) = self.memorials.iter_mut().rev().find(|m| m.name == name && m.died == died_at && m.revived.is_none()) {
            m.revived = Some(now);
        }

        // Clean up any stale corpse tracking.
        self.rt.corpse_seen.retain(|(_, cid), _| *cid != corpse_id);
        self.rt.carried_corpse.remove(&corpse_id);
        // Same id as before the death: still marked dead, the next death would be skipped.
        self.rt.body_dead.retain(|d| *d != id);

        self.colonists.push(colonist);
        // The next body pass reads the revived body: one too weak to stand lies down at once, instead of
        // taking jobs until the next game hour.
        self.rt.downed_seen = false;
        Ok((ReviveOutcome { id, name, pos, side_effect }, placed))
    }
}
