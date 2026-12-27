//! VILLAGES V2/V5: infected colonists (turning, roaming as zombie villagers, or cured awaiting hire).

use super::camp::{Camp, Colonist, block_of, idle};
use super::events::{Guest, Role};
use super::people::EventKind;
use super::{ColonistId, Vec3};
use crate::line;
use serde::{Deserialize, Serialize};

/// A bite counts toward a death for this many ticks (a day).
pub const BITE_WINDOW: u64 = 24_000;

/// The creatures whose blows mark a colonist as bitten.
const BITERS: [&str; 4] = ["minecraft:zombie", "minecraft:husk", "minecraft:drowned", "minecraft:zombie_villager"];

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

/// A blow that hurt a colonist (`amount` above 0): a zombie's marks it bitten now, anything else clears the mark.
/// A dodge (amount 0) changes nothing.
pub fn bite(c: &mut Colonist, by: &str, amount: f32, now: u64) {
    if amount > 0.0 {
        c.bitten = BITERS.contains(&by).then_some(now);
    }
}

/// Whether the death of `c`'s body (not cold or heat) turns them: bitten within a day, and the roll of
/// `difficulty` (peaceful 0, easy 1, normal 2, hard 3): hard always, normal half the time, easy never.
pub fn roll(c: &mut Colonist, difficulty: u8, now: u64) -> bool {
    let bitten = c.bitten.is_some_and(|b| now.saturating_sub(b) <= BITE_WINDOW);
    if !bitten || c.prisoner.is_some() {
        return false;
    }
    match difficulty {
        3.. => true,
        2 => c.body_rng.chance(0.5),
        _ => false,
    }
}

/// Moves `id` off the camp's roster (as a lost colonist) into `camp.infected` at `Stage::Turning`, with no corpse,
/// memorial or mourning. False for nobody on the roster or a prisoner.
pub fn turn(camp: &mut Camp, id: ColonistId, dimension: &str, pos: Vec3, gear_key: Option<u128>) -> bool {
    let Some(i) = camp.index(id) else { return false };
    if camp.colonists[i].prisoner.is_some() {
        return false;
    }
    camp.raid_lost(id);
    let mut colonist = camp.colonists[i].clone();
    camp.remove(id);
    camp.rt.turning.retain(|t| *t != id);
    camp.rt.body_dead.retain(|d| *d != id);
    // What ended the old body is not what ends the colonist later, cured or as a zombie.
    camp.rt.death_causes.remove(&id);
    camp.rt.downed.retain(|d| *d != id);
    camp.rt.carrying.retain(|(p, c)| *p != id && *c != id);
    camp.rt.crawl.remove(&id);
    camp.rt.last_pos.remove(&id);
    colonist.bitten = None;
    colonist.task = None;
    colonist.duty = None;
    colonist.asleep = false;
    colonist.sick = false;
    colonist.sickbed = None;
    colonist.status = idle();
    let name = colonist.name.clone();
    camp.infected.push(Infected { colonist, stage: Stage::Turning, dimension: dimension.to_owned(), pos, gear_key });
    camp.rt.jail.notes.push(line!("message.foundry_settlements.colonist_infected", "%s was infected.", name));
    true
}

/// Notes that the zombie of the `Turning` record of `colonist_uuid` stands as `zombie_uuid`.
pub fn zombie_spawned(camp: &mut Camp, colonist_uuid: u128, zombie_uuid: u128) -> bool {
    let Some(rec) = camp.infected.iter_mut().find(|r| r.colonist.uuid == colonist_uuid && r.stage == Stage::Turning) else { return false };
    rec.stage = Stage::Zombie(zombie_uuid);
    true
}

/// Takes the `Turning` or `Zombie` record `index` back onto the roster so the ordinary death runs (the zombie was
/// destroyed, or peaceful removed it). `None` for a `Cured` record: that one is [`guest_died`].
pub fn restore(camp: &mut Camp, index: usize) -> Option<Restored> {
    if matches!(camp.infected.get(index)?.stage, Stage::Cured(_)) {
        return None;
    }
    let rec = camp.infected.remove(index);
    let restored = Restored { id: rec.colonist.id, uuid: rec.colonist.uuid, name: rec.colonist.name.clone(), dimension: rec.dimension, pos: rec.pos, gear_key: rec.gear_key };
    camp.rt.jail.notes.push(line!("message.foundry_settlements.colonist_zombie_died", "The zombie that was %s was destroyed.", rec.colonist.name.clone()));
    camp.colonists.push(rec.colonist);
    Some(restored)
}

/// Cures the `Zombie(zombie_uuid)` record into `Cured(guest_uuid)`: the body is whole again (limbs and bionics as they
/// were) and a `Role::Cured` guest waits for a free hire. False when no such record is left (a second cure).
pub fn cured(camp: &mut Camp, zombie_uuid: u128, guest_uuid: u128, now: u64) -> bool {
    let Some(rec) = camp.infected.iter_mut().find(|r| r.stage == Stage::Zombie(zombie_uuid)) else { return false };
    rec.stage = Stage::Cured(guest_uuid);
    rec.colonist.body.revive();
    rec.colonist.bitten = None;
    let name = rec.colonist.name.clone();
    let edge = block_of(rec.pos);
    camp.trade.guests.push(Guest { uuid: guest_uuid, name: name.clone(), role: Role::Cured, arrived: now, leaves: now, edge, ..Guest::default() });
    camp.rt.jail.notes.push(line!("message.foundry_settlements.colonist_cured", "%s was cured and is back.", name));
    true
}

/// Hires the `Cured(guest_uuid)` guest: the stored colonist returns to the roster under the guest's UUID (same id, name,
/// skills, traits, bonds), its gear is queued to be put back on. `None` at the camp cap, with the record and guest kept.
pub fn hire(camp: &mut Camp, guest_uuid: u128, now: u64) -> Option<ColonistId> {
    let index = camp.infected.iter().position(|r| r.stage == Stage::Cured(guest_uuid))?;
    if camp.colonists.iter().filter(|c| c.prisoner.is_none()).count() >= camp.cap() {
        return None;
    }
    let mut rec = camp.infected.remove(index);
    camp.trade.guests.retain(|g| g.uuid != guest_uuid);
    rec.colonist.uuid = guest_uuid;
    rec.colonist.memory.record(now, EventKind::Cured);
    rec.colonist.tonics.renew(now);
    let id = rec.colonist.id;
    if let Some(key) = rec.gear_key {
        camp.rt.restored_gear.push((guest_uuid, key));
    }
    camp.colonists.push(rec.colonist);
    Some(id)
}

/// The `Cured(guest_uuid)` guest died: the guest leaves the list without a guest message and the stored colonist is
/// back on the roster under the guest's UUID, for the ordinary death.
pub fn guest_died(camp: &mut Camp, guest_uuid: u128) -> Option<Restored> {
    let index = camp.infected.iter().position(|r| r.stage == Stage::Cured(guest_uuid))?;
    let mut rec = camp.infected.remove(index);
    camp.trade.guests.retain(|g| g.uuid != guest_uuid);
    rec.colonist.uuid = guest_uuid;
    let restored = Restored { id: rec.colonist.id, uuid: guest_uuid, name: rec.colonist.name.clone(), dimension: rec.dimension, pos: rec.pos, gear_key: rec.gear_key };
    camp.colonists.push(rec.colonist);
    Some(restored)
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
