//! Hunger, troughs and feed jobs (spec 5A). N1.

use super::data::AnimalDef;
use super::{AnimalData, Settings};
use crate::core::camp::Camp;
use crate::core::jobs::{Action, Job, Stage};
use crate::core::{Counts, Pos, Reason, World};
use serde::{Deserialize, Serialize};

/// The feed ledger of the colony's troughs (`Camp::troughs`): cell, item, count.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Troughs {
    pub rows: Vec<(Pos, String, u32)>,
}

impl Troughs {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Adds feed; how many fitted. Filled by N1.
    pub fn fill(&mut self, _pos: Pos, _item: &str, _count: u32) -> u32 {
        0
    }

    /// Eats one `item` there. Filled by N1.
    pub fn eat(&mut self, _pos: Pos, _item: &str) -> bool {
        false
    }

    /// The trough broke: what it held. Filled by N1.
    pub fn remove(&mut self, _pos: Pos) -> Vec<(String, u32)> {
        Vec::new()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hunger {
    #[default]
    Fed,
    Hungry,
    Urgent,
    Starving,
}

/// The stage of an animal's food. Filled by N1.
pub fn hunger_stage(_data: &AnimalData, _def: &AnimalDef, _baby: bool) -> Hunger {
    Hunger::Fed
}

/// Advances food and malnutrition by `dt` ticks. Filled by N1.
pub fn advance(_data: &mut AnimalData, _def: &AnimalDef, _baby: bool, _dt: u64, _rules: &Settings) {}

/// Filled by N1.
pub(crate) fn plan(_camp: &Camp, _w: &dyn World, _board: &mut Vec<Job>) {}

/// Filled by N1.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    _camp: &mut Camp,
    _i: usize,
    _job: &Job,
    _w: &dyn World,
    _cargo: &Counts,
    _stages: &mut Vec<Stage>,
    _reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    Err(Reason::Refused("unknown job".into()))
}

/// Filled by N1.
pub(crate) fn act(_camp: &mut Camp, _i: usize, _w: &mut dyn World, _action: &Action, _now: u64) -> Result<bool, Reason> {
    Ok(true)
}
