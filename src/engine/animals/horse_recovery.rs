use crate::core::Pos;
use mod_api::*;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

static SAVED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
const CODEC: AttachmentCodec<Compound> = AttachmentCodec { encode: |c, _| Ok(Some(c.clone())), decode: |c, _| Ok(c.clone()) };

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryRecord {
    pub rider_uuid: u128,
    pub horse_uuid: u128,
    pub last_good: Pos,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredRecord {
    dimension: String,
    rider_uuid: String,
    horse_uuid: String,
    last_good: Pos,
}

pub(super) fn register(r: &mut dyn Registrar) {
    if let Ok(key) = r.register_attachment_type(AttachmentDescriptor::new("foundry_settlements:horse_recovery", Compound::new).serialize(CODEC)) {
        let _ = SAVED.set(key);
    }
}

fn decode(data: Option<&Compound>) -> Option<Vec<StoredRecord>> {
    let Some(data) = data else { return Some(Vec::new()) };
    let Tag::ByteArray(bytes) = data.get(&JavaString::from("records"))? else { return None };
    let records: Vec<StoredRecord> = serde_json::from_slice(bytes).ok()?;
    for (i, record) in records.iter().enumerate() {
        if record.rider_uuid.parse::<u128>().ok()?.to_string() != record.rider_uuid || record.horse_uuid.parse::<u128>().ok()?.to_string() != record.horse_uuid { return None; }
        if record.dimension.is_empty() || records[..i].iter().any(|other| other.dimension == record.dimension && (other.rider_uuid == record.rider_uuid || other.horse_uuid == record.horse_uuid)) { return None; }
    }
    Some(records)
}

fn encode(records: &[StoredRecord]) -> Option<Compound> {
    let mut data = Compound::new();
    data.insert(JavaString::from("records"), Tag::ByteArray(serde_json::to_vec(records).ok()?));
    Some(data)
}

fn reserve(records: &mut Vec<StoredRecord>, dimension: &str, rider_uuid: u128, horse_uuid: u128, last_good: Pos) -> bool {
    let rider_uuid = rider_uuid.to_string();
    let horse_uuid = horse_uuid.to_string();
    if records.iter().any(|r| r.dimension == dimension && ((r.rider_uuid == rider_uuid && r.horse_uuid != horse_uuid) || (r.horse_uuid == horse_uuid && r.rider_uuid != rider_uuid))) { return false; }
    if let Some(record) = records.iter_mut().find(|r| r.dimension == dimension && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid) {
        record.last_good = last_good;
    } else {
        records.push(StoredRecord { dimension: dimension.to_owned(), rider_uuid, horse_uuid, last_good });
    }
    true
}

fn remove(records: &mut Vec<StoredRecord>, dimension: &str, rider_uuid: u128, horse_uuid: u128) -> bool {
    let rider_uuid = rider_uuid.to_string();
    let horse_uuid = horse_uuid.to_string();
    let Some(index) = records.iter().position(|r| r.dimension == dimension && r.rider_uuid == rider_uuid && r.horse_uuid == horse_uuid) else { return false };
    records.remove(index);
    true
}

fn load(host: &mut dyn ServerHost) -> Option<Vec<StoredRecord>> {
    let key = SAVED.get()?;
    key.get_existing(host, Holder::Level, |data| decode(data)).ok()?
}

pub fn read(host: &mut dyn ServerHost, level: LevelRef) -> Option<Vec<RecoveryRecord>> {
    let dimension = level.dimension().id(&*host)?.to_owned();
    load(host)?.into_iter().filter(|r| r.dimension == dimension).map(|r| Some(RecoveryRecord {
        rider_uuid: r.rider_uuid.parse().ok()?, horse_uuid: r.horse_uuid.parse().ok()?, last_good: r.last_good,
    })).collect()
}

pub fn write(host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128, last_good: Pos) -> bool {
    let Some(dimension) = level.dimension().id(&*host).map(str::to_owned) else { return false };
    let Some(mut records) = load(host) else { return false };
    if !reserve(&mut records, &dimension, rider_uuid, horse_uuid, last_good) { return false; }
    let Some(data) = encode(&records) else { return false };
    SAVED.get().is_some_and(|key| key.set(host, Holder::Level, data).is_ok())
}

pub fn finish(host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
    remove_pair(host, level, rider_uuid, horse_uuid)
}

pub fn abandon(host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
    remove_pair(host, level, rider_uuid, horse_uuid)
}

fn remove_pair(host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
    let Some(dimension) = level.dimension().id(&*host).map(str::to_owned) else { return false };
    let Some(mut records) = load(host) else { return false };
    if !remove(&mut records, &dimension, rider_uuid, horse_uuid) { return false; }
    let Some(data) = encode(&records) else { return false };
    SAVED.get().is_some_and(|key| key.set(host, Holder::Level, data).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_save_and_round_trip() {
        assert!(decode(None).unwrap().is_empty());
        let mut records = Vec::new();
        assert!(reserve(&mut records, "minecraft:overworld", u128::MAX, 7, [-3, 64, 4]));
        let loaded = decode(Some(&encode(&records).unwrap())).unwrap();
        assert_eq!(loaded[0].rider_uuid.parse::<u128>().unwrap(), u128::MAX);
        assert_eq!(loaded[0].last_good, [-3, 64, 4]);
        assert!(decode(Some(&Compound::new())).is_none());
    }

    #[test]
    fn conflicting_reservations_and_stale_finish() {
        let mut records = Vec::new();
        assert!(reserve(&mut records, "a", 1, 2, [0; 3]));
        assert!(!reserve(&mut records, "a", 1, 3, [1; 3]));
        assert!(!reserve(&mut records, "a", 4, 2, [1; 3]));
        assert!(reserve(&mut records, "b", 1, 3, [1; 3]));
        assert!(!remove(&mut records, "a", 1, 3));
        assert_eq!(records.len(), 2);
        assert!(remove(&mut records, "a", 1, 2));
        assert_eq!(records.len(), 1);
    }
}
