use super::camp::Camp;
use super::{ColonistId, Line, World};
use crate::line;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sleeper {
    pub faction: u8,
    pub due: u64,
}

pub fn pass(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn trigger_betrayal(camp: &mut Camp, _w: &mut dyn World, id: ColonistId, _now: u64) -> Result<Line, Line> {
    let Some(i) = camp.index(id) else {
        return Err(line!("error.foundry_settlements.captive_no_sleeper", "That colonist is not a returned sleeper."));
    };
    if camp.colonists[i].sleeper.is_none() {
        return Err(line!("error.foundry_settlements.captive_no_sleeper", "That colonist is not a returned sleeper."));
    }
    Err(line!("error.foundry_settlements.captive_not_ready", "This captivity action is not enabled yet."))
}
