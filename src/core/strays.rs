//! VILLAGES V2/V4: strays (converted villagers and traders outside any camp) and their adoption.

use super::camp::{Camp, block_of};
use super::claims::Claim;
use super::events::{Guest, Role};
use super::{Work, World, dist2};
use crate::line;
use serde::{Deserialize, Serialize};

pub const OVERWORLD: &str = "minecraft:overworld";
pub const TRADER_ADOPT_RANGE: f64 = 128.0;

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
    /// A player gave the name (a name tag): it stays even when a colony already has it.
    #[serde(default)]
    pub named: bool,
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

pub fn adopt(strays: &mut Vec<Stray>, camps: &mut [Camp], w: &mut dyn World, now: u64) -> usize {
    if strays.is_empty() || camps.is_empty() {
        return 0;
    }
    let range2 = TRADER_ADOPT_RANGE * TRADER_ADOPT_RANGE;
    let mut adopted = 0;
    let mut kept = Vec::with_capacity(strays.len());
    for stray in std::mem::take(strays) {
        if stray.dimension != OVERWORLD {
            kept.push(stray);
            continue;
        }
        let Some(pos) = w.guest_pos(stray.uuid) else {
            kept.push(stray);
            continue;
        };
        let at = block_of(pos);
        match stray.what {
            StrayKind::Settler { skill, level } => {
                let target = camps
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| Claim::of(c).holds(at))
                    .min_by(|(_, a), (_, b)| dist2(pos, a.center).total_cmp(&dist2(pos, b.center)))
                    .map(|(i, _)| i);
                if let Some(ci) = target {
                    let camp = &mut camps[ci];
                    // It was named before any colony was known: a picked name gives way to one already taken here.
                    let name = if !stray.named && camp.name_taken(&stray.name) {
                        let free = super::traders::pick_name(camp, stray.uuid as u64);
                        camp.rt.trade.renames.push((stray.uuid, free.clone()));
                        free
                    } else {
                        stray.name
                    };
                    camp.trade.guests.push(Guest {
                        uuid: stray.uuid,
                        name: name.clone(),
                        role: Role::Settler { skill, level },
                        arrived: now,
                        leaves: u64::MAX,
                        caravan: false,
                        edge: at,
                        ..Guest::default()
                    });
                    camp.rt.jail.notes.push(line!(
                        "message.foundry_settlements.settler_arrived",
                        "%s has settled at %s and would join you: /foundry hire.",
                        name,
                        camp.name.clone()
                    ));
                    adopted += 1;
                } else {
                    kept.push(stray);
                }
            }
            StrayKind::Trader => {
                let target = camps
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.colonists.iter().any(|col| col.prisoner.is_none()) && dist2(pos, c.center) <= range2)
                    .min_by(|(_, a), (_, b)| dist2(pos, a.center).total_cmp(&dist2(pos, b.center)))
                    .map(|(i, _)| i);
                if let Some(ci) = target {
                    camps[ci].adopt_trader(w, now, stray.uuid, stray.name, at);
                    adopted += 1;
                } else {
                    kept.push(stray);
                }
            }
        }
    }
    *strays = kept;
    adopted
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
                named: false,
            },
            Stray {
                uuid: 0xdead_beef_0000_0000_0000_0000_cafe_babe,
                name: "Rowan".into(),
                what: StrayKind::Trader,
                dimension: "minecraft:the_nether".into(),
                named: false,
            },
        ];
        assert_eq!(decode(&encode(&list)), Ok(list));
        assert_eq!(decode("[]"), Ok(Vec::new()));
        assert!(decode("not json").is_err());
    }

    #[test]
    fn removing_a_stray_by_uuid_succeeds_once() {
        let mut list = vec![
            Stray { uuid: 1, name: "A".into(), what: StrayKind::Trader, dimension: "minecraft:overworld".into(), named: false },
            Stray { uuid: 2, name: "B".into(), what: StrayKind::Settler { skill: Work::Farm, level: 2 }, dimension: "minecraft:overworld".into(), named: false },
        ];
        assert!(remove(&mut list, 1));
        assert!(!remove(&mut list, 1));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].uuid, 2);
    }
}
