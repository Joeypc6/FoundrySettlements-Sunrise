//! VILLAGES V2/V4: strays (converted villagers and traders outside any camp) and their adoption.

use super::camp::Camp;
use super::{Work, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrayKind {
    Settler { skill: Work, level: u32 },
    Trader,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stray {
    pub uuid: u128,
    pub name: String,
    pub what: StrayKind,
    pub dimension: String,
}

pub fn encode(strays: &[Stray]) -> String {
    serde_json::to_string(strays).expect("strays always serialize")
}

pub fn decode(text: &str) -> Result<Vec<Stray>, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

pub fn remove(strays: &mut Vec<Stray>, uuid: u128) -> bool {
    let before = strays.len();
    strays.retain(|s| s.uuid != uuid);
    strays.len() != before
}

// V4 fills adoption: loaded overworld settlers join claims as Role::Settler, traders start or join caravans.
pub fn adopt(_strays: &mut Vec<Stray>, _camps: &mut [Camp], _w: &mut dyn World, _now: u64) -> usize {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strays_survive_a_save_round_trip() {
        let list = vec![
            Stray {
                uuid: 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
                name: "Bob".into(),
                what: StrayKind::Settler { skill: Work::Research, level: 6 },
                dimension: "minecraft:overworld".into(),
            },
            Stray {
                uuid: 0xdead_beef_0000_0000_0000_0000_cafe_babe,
                name: "Rowan".into(),
                what: StrayKind::Trader,
                dimension: "minecraft:the_nether".into(),
            },
        ];
        assert_eq!(decode(&encode(&list)), Ok(list));
        assert_eq!(decode("[]"), Ok(Vec::new()));
        assert!(decode("not json").is_err());
    }

    #[test]
    fn removing_a_stray_by_uuid_succeeds_once() {
        let mut list = vec![
            Stray { uuid: 1, name: "A".into(), what: StrayKind::Trader, dimension: "minecraft:overworld".into() },
            Stray { uuid: 2, name: "B".into(), what: StrayKind::Settler { skill: Work::Farm, level: 2 }, dimension: "minecraft:overworld".into() },
        ];
        assert!(remove(&mut list, 1));
        assert!(!remove(&mut list, 1));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].uuid, 2);
    }
}
