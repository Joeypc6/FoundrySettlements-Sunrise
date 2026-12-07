//! VILLAGES V2/V5: infected colonists (turning, roaming as zombie villagers, or cured awaiting hire).

use super::camp::{Camp, Colonist};
use super::{ColonistId, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Turning,
    Zombie(u128),
    Cured(u128),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Infected {
    pub colonist: Colonist,
    pub stage: Stage,
    pub dimension: String,
    pub pos: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear_key: Option<u128>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Restored {
    pub id: ColonistId,
    pub uuid: u128,
    pub name: String,
    pub dimension: String,
    pub pos: Vec3,
    pub gear_key: Option<u128>,
}

// V5: moves `id` off the camp's roster (with `raid_lost`) into `camp.infected` at `Stage::Turning`.
pub fn turn(_camp: &mut Camp, _id: ColonistId, _dimension: &str, _pos: Vec3, _gear_key: Option<u128>) -> bool {
    false
}

// V5: takes `camp.infected[index]` back onto `camp.colonists` so ordinary death runs (zombie death or peaceful).
pub fn restore(_camp: &mut Camp, _index: usize) -> Option<Restored> {
    None
}

// V5: cures a `Stage::Zombie(zombie_uuid)` record into `Stage::Cured(guest_uuid)` and adds a `Role::Cured` guest.
pub fn cured(_camp: &mut Camp, _zombie_uuid: u128, _guest_uuid: u128, _now: u64) -> bool {
    false
}

// V5: hires a `Role::Cured` guest by restoring its stored `Colonist` under `guest_uuid` (keeps record at camp cap).
pub fn hire(_camp: &mut Camp, _guest_uuid: u128, _now: u64) -> Option<ColonistId> {
    None
}

// V5: a `Role::Cured` guest died; removes the guest without a guest message and restores its `Colonist` for ordinary death.
pub fn guest_died(_camp: &mut Camp, _guest_uuid: u128) -> Option<Restored> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Work;
    use crate::core::camp::{decode, decode_all, encode, encode_all};
    use crate::core::events::{Guest, Role};

    #[test]
    fn infected_stages_bitten_and_new_roles_survive_a_save_round_trip() {
        let mut camp = Camp::new(0xA11CE, "Oakvale", [10, 64, -20]);
        let alive = camp.enlist(0x1111, "Ada", 100);
        camp.colonists[0].bitten = Some(500);

        let id1 = camp.enlist(0x2222, "Bram", 100);
        let c1 = camp.colonists.pop().unwrap();
        assert_eq!(c1.id, id1);
        let id2 = camp.enlist(0x3333, "Cora", 100);
        let c2 = camp.colonists.pop().unwrap();
        assert_eq!(c2.id, id2);
        let id3 = camp.enlist(0x4444, "Dain", 100);
        let c3 = camp.colonists.pop().unwrap();
        assert_eq!(c3.id, id3);

        camp.infected = vec![
            Infected { colonist: c1, stage: Stage::Turning, dimension: "minecraft:overworld".into(), pos: [1.5, 64.0, 2.5], gear_key: None },
            Infected { colonist: c2, stage: Stage::Zombie(0x9999), dimension: "minecraft:overworld".into(), pos: [3.5, 65.0, -4.5], gear_key: Some(0xABCD) },
            Infected { colonist: c3, stage: Stage::Cured(0x8888), dimension: "minecraft:the_nether".into(), pos: [0.0, 70.0, 0.0], gear_key: Some(0xEF01) },
        ];
        camp.trade.guests.push(Guest { uuid: 0x7777, name: "Elin".into(), role: Role::Settler { skill: Work::Smith, level: 4 }, ..Guest::default() });
        camp.trade.guests.push(Guest { uuid: 0x8888, name: "Dain".into(), role: Role::Cured, ..Guest::default() });

        let loaded = decode_all(&encode_all(&[camp.clone()])).unwrap();
        assert_eq!(loaded.len(), 1);
        let got = &loaded[0];
        assert_eq!(got.colonists.len(), 1);
        assert_eq!(got.colonists[0].id, alive);
        assert_eq!(got.colonists[0].bitten, Some(500));
        assert_eq!(got.infected.len(), camp.infected.len());
        for (a, b) in got.infected.iter().zip(&camp.infected) {
            assert_eq!((a.colonist.id, a.colonist.uuid, &a.colonist.name, a.colonist.xp, &a.colonist.traits, &a.colonist.bonds, a.colonist.bitten), (b.colonist.id, b.colonist.uuid, &b.colonist.name, b.colonist.xp, &b.colonist.traits, &b.colonist.bonds, b.colonist.bitten));
            assert_eq!((a.stage, &a.dimension, a.pos, a.gear_key), (b.stage, &b.dimension, b.pos, b.gear_key));
        }
        assert_eq!(decode_all(&encode_all(&loaded)).unwrap()[0].infected, got.infected);
        assert_eq!(got.trade.guests, camp.trade.guests);
    }

    #[test]
    fn old_saves_without_infected_or_bitten_still_load() {
        let mut camp = Camp::new(0xB0B, "Oldtown", [0, 64, 0]);
        camp.enlist(0x5555, "Finn", 50);
        let raw = encode(&camp);
        // Fresh camps with no infection omit both fields on save as well.
        assert!(!raw.contains("\"infected\""), "empty infected omitted: {raw}");
        assert!(!raw.contains("\"bitten\""), "unset bitten omitted: {raw}");

        let mut val: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let obj = val.as_object_mut().unwrap();
        obj.remove("infected");
        for col in obj.get_mut("colonists").unwrap().as_array_mut().unwrap() {
            col.as_object_mut().unwrap().remove("bitten");
        }
        let legacy_json = serde_json::to_string(&val).unwrap();
        let loaded = decode(&legacy_json).expect("pre-V2 camp JSON must load");
        assert!(loaded.infected.is_empty());
        assert_eq!(loaded.colonists.len(), 1);
        assert_eq!(loaded.colonists[0].bitten, None);
    }
}
