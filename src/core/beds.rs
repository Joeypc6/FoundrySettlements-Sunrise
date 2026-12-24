#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_distinguish_spot_and_bed() {
        let spot = definition("foundry_settlements:sleeping_spot").unwrap();
        let bed = definition("foundry_settlements:single_bed").unwrap();
        assert!(spot.comfort < bed.comfort && spot.rest_speed < bed.rest_speed);
        assert_eq!(spot.size, 1);
        assert_eq!(bed.size, 1);
        assert_eq!((bed.claim_part.as_str(), bed.pose_part.as_str()), ("head", "head"));
        assert!(definition("minecraft:red_bed").is_none());
    }

    #[test]
    fn a_beds_height_is_that_of_its_model() {
        let beds = ["sleeping_spot", "bedroll", "single_bed", "double_bed_left", "double_bed_right", "double_bedroll_left", "double_bedroll_right", "royal_bed_left", "royal_bed_right", "prisoner_cot", "hospital_bed"];
        for bed in beds {
            let model = if bed.ends_with("_left") || bed.ends_with("_right") { format!("{bed}foot") } else { format!("{bed}_foot") };
            let path = format!("{}/assets/foundry_settlements/models/block/{model}.json", env!("CARGO_MANIFEST_DIR"));
            let model: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let at = |e: &serde_json::Value, end: &str, axis: usize| e[end][axis].as_f64().unwrap() as f32;
            // What the legs lie on: the highest thing at the middle of the foot half, under any canopy.
            let top = model["elements"].as_array().unwrap().iter()
                .filter(|e| at(e, "from", 0) <= 8.0 && at(e, "to", 0) >= 8.0 && at(e, "from", 2) <= 6.0 && at(e, "to", 2) >= 6.0)
                .map(|e| at(e, "to", 1)).filter(|top| *top < 16.0).fold(0.0, f32::max);
            assert_eq!(super::top(&format!("foundry_settlements:{bed}")), top, "{bed}");
        }
        assert_eq!(super::top("minecraft:red_bed"), TOP);
    }

    #[test]
    fn both_parts_have_one_claim_and_pose() {
        for (facing, foot, head) in [("north", [4, 3, 5], [4, 3, 4]), ("south", [4, 3, 5], [4, 3, 6]), ("east", [4, 3, 5], [5, 3, 5]), ("west", [4, 3, 5], [3, 3, 5])] {
            assert_eq!(head_pos(foot, "foot", facing), Some(head));
            assert_eq!(head_pos(head, "head", facing), Some(head));
        }
        assert_eq!(head_pos([0, 0, 0], "foot", "unknown"), None);
    }

    #[test]
    fn a_bed_beside_this_one_is_not_this_bed() {
        for (pos, part) in [([5, 204, 23], "head"), ([4, 204, 23], "foot")] {
            let mine = halves(pos, part, "east").unwrap();
            assert_eq!(mine, [[5, 204, 23], [4, 204, 23]]);
            assert!(!mine.contains(&[5, 204, 22]) && !mine.contains(&[4, 204, 22]));
        }
    }
}
use serde::Deserialize;
pub mod geometry;
pub mod preflight;
pub mod double;
use std::sync::OnceLock;
use super::{Pos, World};

#[derive(Debug, Deserialize)]
pub struct Definition {
    pub block: String,
    pub comfort: f32,
    pub rest_speed: f32,
    pub size: u8,
    pub claim_part: String,
    pub pose_part: String,
    /// The same bed built of other materials; each gets its own `<material>_<bed>` row.
    #[serde(default)]
    pub variants: Vec<Variant>,
}

#[derive(Debug, Deserialize)]
pub struct Variant {
    pub material: String,
    pub comfort: f32,
    pub rest_speed: f32,
}

/// The bed the doctor's patients go to first.
pub const HOSPITAL_BED: &str = "foundry_settlements:hospital_bed";
/// A wound tended in a hospital bed takes this share of the room's infection factor.
pub const HOSPITAL_BED_INFECTION: f32 = 0.75;

fn expand(mut beds: Vec<Definition>) -> Vec<Definition> {
    let variants: Vec<Definition> = beds.iter().flat_map(|bed| bed.variants.iter().filter_map(move |v| {
        let (namespace, name) = bed.block.split_once(':')?;
        Some(Definition {
            block: format!("{namespace}:{}_{name}", v.material),
            comfort: v.comfort,
            rest_speed: v.rest_speed,
            size: bed.size,
            claim_part: bed.claim_part.clone(),
            pose_part: bed.pose_part.clone(),
            variants: Vec::new(),
        })
    })).collect();
    beds.extend(variants);
    beds
}

pub fn definition(block: &str) -> Option<&'static Definition> {
    static BEDS: OnceLock<Vec<Definition>> = OnceLock::new();
    BEDS.get_or_init(|| expand(serde_json::from_str(include_str!("../../data/foundry_settlements/beds.json")).expect("valid bed definitions")))
        .iter().find(|bed| bed.block == block)
}

/// How high a vanilla bed is, in pixels.
pub const TOP: f32 = 9.0;

/// How high one lies in a bed, in pixels: the blanket or mattress of its model, below the pillow.
pub fn top(block: &str) -> f32 {
    // A stone or metal frame lies as high as the wood one.
    let name = block.strip_prefix("foundry_settlements:").unwrap_or_default();
    match name.strip_prefix("stone_").or_else(|| name.strip_prefix("metal_")).unwrap_or(name) {
        "sleeping_spot" => 1.0,
        "bedroll" | "double_bedroll_left" | "double_bedroll_right" => 1.5,
        "single_bed" | "double_bed_left" | "double_bed_right" => 6.25,
        "royal_bed_left" | "royal_bed_right" => 7.0,
        "prisoner_cot" => 7.85,
        _ => TOP,
    }
}

pub fn head_pos(pos: Pos, part: &str, facing: &str) -> Option<Pos> {
    if part == "head" { return Some(pos); }
    if part != "foot" { return None; }
    let (dx, dz) = match facing { "north" => (0, -1), "south" => (0, 1), "east" => (1, 0), "west" => (-1, 0), _ => return None };
    Some([pos[0] + dx, pos[1], pos[2] + dz])
}

/// The head and the foot of the bed `pos` is one half of: a neighbour's bed beside it is not this bed.
pub fn halves(pos: Pos, part: &str, facing: &str) -> Option<[Pos; 2]> {
    let head = head_pos(pos, part, facing)?;
    let step = head_pos([0, 0, 0], "foot", facing)?;
    Some([head, [head[0] - step[0], head[1], head[2] - step[2]]])
}

/// The other head of an intact double bed, given one of its heads.
pub fn mate_head(w: &dyn World, head: Pos) -> Option<Pos> {
    double::footprint(w, head)?.into_iter().find(|p| *p != head)
}

pub fn claim_pos(w: &dyn World, pos: Pos) -> Option<Pos> {
    let block = w.block(pos);
    let id = block.id()?;
    let bed = definition(id)?;
    if bed.claim_part != "head" || bed.pose_part != "head" { return None; }
    if bed.size == 2 { double::footprint(w, pos)?; }
    let part = w.property(pos, "part")?;
    let facing = w.property(pos, "facing")?;
    let head = head_pos(pos, &part, &facing)?;
    if w.block(head).id() != Some(id) || w.property(head, "part").as_deref() != Some("head") || w.property(head, "facing").as_deref() != Some(facing.as_str()) { return None; }
    let direction = head_pos([0, 0, 0], "foot", &facing)?;
    let foot = [head[0] - direction[0], head[1], head[2] - direction[2]];
    if w.block(foot).id() != Some(id) || w.property(foot, "part").as_deref() != Some("foot") || w.property(foot, "facing").as_deref() != Some(facing.as_str()) { return None; }
    Some(head)
}
