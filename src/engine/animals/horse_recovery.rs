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

fn decode_valid(data: Option<&Compound>) -> Option<Vec<StoredRecord>> {
    let Some(data) = data else { return Some(Vec::new()) };
    let Tag::ByteArray(bytes) = data.get(&JavaString::from("records"))? else { return None };
    let records: Vec<StoredRecord> = ::serde_json::from_slice(bytes).ok()?;
    for record in &records {
        if record.rider_uuid.parse::<u128>().ok()?.to_string() != record.rider_uuid || record.horse_uuid.parse::<u128>().ok()?.to_string() != record.horse_uuid { return None; }
        if record.dimension.is_empty() { return None; }
    }
    Some(records)
}

fn decode(data: Option<&Compound>) -> Option<Vec<StoredRecord>> {
    let records = decode_valid(data)?;
    for (i, record) in records.iter().enumerate() {
        if records[..i].iter().any(|other| other.dimension == record.dimension && (other.rider_uuid == record.rider_uuid || other.horse_uuid == record.horse_uuid)) { return None; }
    }
    Some(records)
}

fn encode(records: &[StoredRecord]) -> Option<Compound> {
    let mut data = Compound::new();
    data.insert(JavaString::from("records"), Tag::ByteArray(::serde_json::to_vec(records).ok()?));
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

fn load_valid(host: &mut dyn ServerHost) -> Option<Vec<StoredRecord>> {
    let key = SAVED.get()?;
    key.get_existing(host, Holder::Level, |data| decode_valid(data)).ok()?
}

fn records_in_dimension(records: &[StoredRecord], dimension: &str) -> Option<Vec<RecoveryRecord>> {
    records.iter().filter(|r| r.dimension == dimension).map(|r| Some(RecoveryRecord {
        rider_uuid: r.rider_uuid.parse().ok()?, horse_uuid: r.horse_uuid.parse().ok()?, last_good: r.last_good,
    })).collect()
}

pub fn read(host: &mut dyn ServerHost, level: LevelRef) -> Option<Vec<RecoveryRecord>> {
    let dimension = level.dimension().id(&*host)?.to_owned();
    records_in_dimension(&load(host)?, &dimension)
}

pub fn read_for_arbitration(host: &mut dyn ServerHost, level: LevelRef) -> Option<Vec<RecoveryRecord>> {
    let dimension = level.dimension().id(&*host)?.to_owned();
    records_in_dimension(&load_valid(host)?, &dimension)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observation { Mounted, Stale, Unknown }

pub fn arbitrate(records: &[RecoveryRecord], observations: &[Observation]) -> Option<Vec<RecoveryRecord>> {
    if records.len() != observations.len() || observations.contains(&Observation::Unknown) { return None; }
    let mut retained: Vec<RecoveryRecord> = Vec::new();
    for (index, record) in records.iter().enumerate() {
        for (prior, observation) in records[..index].iter().zip(&observations[..index]) {
            if prior.rider_uuid == record.rider_uuid && prior.horse_uuid == record.horse_uuid && (prior != record || *observation != observations[index]) { return None; }
        }
        if observations[index] == Observation::Stale { continue; }
        if retained.iter().any(|r| r.rider_uuid == record.rider_uuid && r.horse_uuid == record.horse_uuid) { continue; }
        if retained.iter().any(|r| r.rider_uuid == record.rider_uuid || r.horse_uuid == record.horse_uuid) { return None; }
        retained.push(record.clone());
    }
    Some(retained)
}

pub fn reconcile(host: &mut dyn ServerHost, level: LevelRef, snapshot: &[RecoveryRecord], observations: &[Observation]) -> bool {
    let Some(retained) = arbitrate(snapshot, observations) else { return false };
    let Some(dimension) = level.dimension().id(&*host).map(str::to_owned) else { return false };
    let Some(mut records) = load_valid(host) else { return false };
    if records_in_dimension(&records, &dimension).as_deref() != Some(snapshot) { return false; }
    if retained == snapshot { return true; }
    records.retain(|r| r.dimension != dimension);
    records.extend(retained.into_iter().map(|r| StoredRecord { dimension: dimension.clone(), rider_uuid: r.rider_uuid.to_string(), horse_uuid: r.horse_uuid.to_string(), last_good: r.last_good }));
    let Some(data) = encode(&records) else { return false };
    SAVED.get().is_some_and(|key| key.set(host, Holder::Level, data).is_ok())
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

fn remove_from_snapshot(records: &mut Vec<StoredRecord>, dimension: &str, snapshot: &[RecoveryRecord], rider_uuid: u128, horse_uuid: u128) -> bool {
    if records_in_dimension(records, dimension).as_deref() != Some(snapshot) { return false; }
    let rider_uuid = rider_uuid.to_string();
    let horse_uuid = horse_uuid.to_string();
    let before = records.len();
    records.retain(|r| r.dimension != dimension || r.rider_uuid != rider_uuid || r.horse_uuid != horse_uuid);
    records.len() != before
}

pub fn abandon_from_snapshot(host: &mut dyn ServerHost, level: LevelRef, snapshot: &[RecoveryRecord], rider_uuid: u128, horse_uuid: u128) -> bool {
    let Some(dimension) = level.dimension().id(&*host).map(str::to_owned) else { return false };
    let Some(mut records) = load_valid(host) else { return false };
    if !remove_from_snapshot(&mut records, &dimension, snapshot, rider_uuid, horse_uuid) { return false; }
    let Some(data) = encode(&records) else { return false };
    SAVED.get().is_some_and(|key| key.set(host, Holder::Level, data).is_ok())
}

fn remove_pair(host: &mut dyn ServerHost, level: LevelRef, rider_uuid: u128, horse_uuid: u128) -> bool {
    let Some(dimension) = level.dimension().id(&*host).map(str::to_owned) else { return false };
    drop_record(host, &dimension, rider_uuid, horse_uuid)
}

fn drop_record(host: &mut dyn ServerHost, dimension: &str, rider_uuid: u128, horse_uuid: u128) -> bool {
    let Some(mut records) = load(host) else { return false };
    // The tick's reconcile drops a ride as soon as its rider is off, so one already gone is done.
    if !remove(&mut records, dimension, rider_uuid, horse_uuid) { return true; }
    let Some(data) = encode(&records) else { return false };
    SAVED.get().is_some_and(|key| key.set(host, Holder::Level, data).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_abandon_rejects_wrong_pair_and_stale_snapshot() {
        let mut records = vec![StoredRecord { dimension: "a".into(), rider_uuid: "1".into(), horse_uuid: "2".into(), last_good: [0; 3] }];
        let snapshot = records_in_dimension(&records, "a").unwrap();
        assert!(!remove_from_snapshot(&mut records, "a", &snapshot, 1, 3));
        assert!(!remove_from_snapshot(&mut records, "a", &[], 1, 2));
        assert_eq!(records_in_dimension(&records, "a"), Some(snapshot));
    }

    #[test]
    fn snapshot_abandon_removes_duplicates_and_preserves_conflicts() {
        let mut records = vec![
            StoredRecord { dimension: "a".into(), rider_uuid: "1".into(), horse_uuid: "2".into(), last_good: [0; 3] },
            StoredRecord { dimension: "a".into(), rider_uuid: "1".into(), horse_uuid: "3".into(), last_good: [1; 3] },
            StoredRecord { dimension: "a".into(), rider_uuid: "1".into(), horse_uuid: "2".into(), last_good: [2; 3] },
            StoredRecord { dimension: "b".into(), rider_uuid: "1".into(), horse_uuid: "2".into(), last_good: [3; 3] },
        ];
        let snapshot = records_in_dimension(&records, "a").unwrap();
        assert!(remove_from_snapshot(&mut records, "a", &snapshot, 1, 2));
        assert_eq!(records_in_dimension(&records, "a"), Some(vec![snapshot[1].clone()]));
        assert_eq!(records_in_dimension(&records, "b").unwrap().len(), 1);
    }

    #[test]
    fn a_ride_the_reconcile_already_dropped_is_finished_and_an_unreadable_one_is_not() {
        let key = mod_api::testing::install_attachment_fixture("foundry_settlements",
            AttachmentDescriptor::new("foundry_settlements:horse_recovery", Compound::new).serialize(CODEC));
        let _ = SAVED.set(key);
        let mut host = mod_api::testing::FakeHost::new();
        let key = SAVED.get().unwrap();
        let mut records = Vec::new();
        assert!(reserve(&mut records, "a", 1, 2, [0, 64, 0]));
        assert!(key.set(&mut host, Holder::Level, encode(&records).unwrap()).is_ok());
        assert!(drop_record(&mut host, "a", 1, 2));
        assert_eq!(load(&mut host).map(|r| r.len()), Some(0));
        assert!(drop_record(&mut host, "a", 1, 2), "the rider is off and nothing is left to drop");
        assert!(key.set(&mut host, Holder::Level, Compound::new()).is_ok());
        assert!(!drop_record(&mut host, "a", 1, 2));
    }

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

    #[test]
    fn arbitration_preserves_mounted_and_rejects_unknown() {
        let mounted = RecoveryRecord { rider_uuid: 1, horse_uuid: 2, last_good: [0; 3] };
        let stale = RecoveryRecord { rider_uuid: 1, horse_uuid: 3, last_good: [1; 3] };
        let records = vec![mounted.clone(), stale.clone(), mounted.clone()];
        assert_eq!(arbitrate(&records, &[Observation::Mounted, Observation::Stale, Observation::Mounted]), Some(vec![mounted.clone()]));
        assert_eq!(arbitrate(&records, &[Observation::Mounted, Observation::Unknown, Observation::Mounted]), None);
        assert_eq!(arbitrate(&records, &[Observation::Mounted, Observation::Mounted, Observation::Mounted]), None);
        assert_eq!(arbitrate(&records, &[Observation::Mounted, Observation::Stale, Observation::Stale]), None);
        assert_eq!(arbitrate(&records, &[Observation::Mounted]), None);
        let different_position = RecoveryRecord { last_good: [9; 3], ..mounted.clone() };
        assert_eq!(arbitrate(&[mounted.clone(), different_position], &[Observation::Mounted, Observation::Mounted]), None);
        assert_eq!(arbitrate(&[mounted.clone()], &[Observation::Mounted]), Some(vec![mounted]));
        assert_eq!(arbitrate(&[stale], &[Observation::Stale]), Some(vec![]));
    }

    #[test]
    fn conflicting_records_are_readable_but_not_strictly_writable() {
        let mut records = Vec::new();
        assert!(reserve(&mut records, "a", 1, 2, [0; 3]));
        records.push(StoredRecord { dimension: "a".into(), rider_uuid: "1".into(), horse_uuid: "3".into(), last_good: [1; 3] });
        let data = encode(&records).unwrap();
        assert_eq!(decode_valid(Some(&data)).unwrap().len(), 2);
        assert!(decode(Some(&data)).is_none());
        records[0].rider_uuid = "01".into();
        assert!(decode_valid(Some(&encode(&records).unwrap())).is_none());
    }
}
