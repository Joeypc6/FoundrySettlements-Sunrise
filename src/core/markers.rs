use super::camp::Camp;
use super::{Line, Pos};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapMarker {
    pub id: String,
    pub pos: Pos,
    pub dimension: String,
    pub label: Line,
    pub colour: u32,
    pub hours_left: u32,
}

pub fn markers(_camp: &Camp) -> Vec<MapMarker> {
    Vec::new()
}
