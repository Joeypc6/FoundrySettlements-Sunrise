use super::camp::Camp;
use super::{Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub const RUINS_CAP: usize = 4;
pub const RUINS_BLOCKS_CAP: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedBlock {
    pub pos: Pos,
    pub block: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruins {
    pub origin: Pos,
    pub blocks: Vec<SavedBlock>,
}

pub fn pass(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn reveal_now(_camp: &mut Camp, _record_id: u32, _world_seed: u64) -> Result<Pos, Line> {
    Err(line!("error.foundry_settlements.captive_not_ready", "This captivity action is not enabled yet."))
}
