use super::camp::Camp;
use super::kidnap::Reveal;
use super::World;
use serde::{Deserialize, Serialize};

pub const QUEST_CAP: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestKind {
    Rescue,
    Stranger,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrangerCaptive {
    pub seed: u64,
    pub faction: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptiveQuest {
    pub kind: QuestKind,
    pub record: Option<u32>,
    pub stranger: Option<StrangerCaptive>,
    pub reveal: Option<Reveal>,
    pub until: u64,
}

pub fn pass(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}
