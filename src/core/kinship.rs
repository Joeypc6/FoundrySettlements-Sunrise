use super::camp::Camp;
use super::ColonistId;
use serde::{Deserialize, Serialize};

pub const KIN_CAP: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TieKind {
    Lover,
    ParentOf,
    Sibling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tie {
    pub a: ColonistId,
    pub b: ColonistId,
    pub kind: TieKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Lover,
    Parent,
    Child,
    Sibling,
}

pub fn relation(ties: &[Tie], from: ColonistId, to: ColonistId) -> Option<Relation> {
    if from == to {
        return None;
    }
    for t in ties {
        match t.kind {
            TieKind::Lover if (t.a == from && t.b == to) || (t.b == from && t.a == to) => return Some(Relation::Lover),
            TieKind::ParentOf if t.a == from && t.b == to => return Some(Relation::Child),
            TieKind::ParentOf if t.b == from && t.a == to => return Some(Relation::Parent),
            TieKind::Sibling if (t.a == from && t.b == to) || (t.b == from && t.a == to) => return Some(Relation::Sibling),
            _ => {}
        }
    }
    None
}

pub fn has_live_tie(camp: &Camp, target: ColonistId) -> bool {
    camp.colonists.iter().any(|c| c.prisoner.is_none() && relation(&camp.kin, c.id, target).is_some())
}

pub fn on_join(_camp: &mut Camp, _joined: ColonistId, _seed: u64) {}

pub fn daily_pass(_camp: &mut Camp, _now: u64, _seed: u64) {}

pub fn on_death(camp: &mut Camp, dead: ColonistId) {
    camp.kin.retain(|t| !(t.kind == TieKind::Lover && (t.a == dead || t.b == dead)));
}
