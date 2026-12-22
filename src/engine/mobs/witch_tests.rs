//! The witch's restock and provocation against a journaled stand-in for her attachment.

use super::*;
use crate::core::mobs::seller::{Held, SellerData, SellerDef};
use crate::core::traders::{EMERALD, SILVER, Offer};
use crate::core::Line;
use mod_api::prelude::EntitiesHost;
use mod_api::testing::FakeHost;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const EYE: &str = "minecraft:spider_eye";

type Mobs = Arc<Mutex<HashMap<u32, Compound>>>;

struct Journal(Mobs);

impl SnapshotJournal for Journal {
    type Snapshot = HashMap<u32, Compound>;

    fn create_snapshot(&self) -> Self::Snapshot {
        self.0.lock().unwrap().clone()
    }

    fn revert_to_snapshot(&self, saved: Self::Snapshot) {
        *self.0.lock().unwrap() = saved;
    }
}

struct TestTill {
    mobs: Mobs,
    journal: Arc<Journal>,
    fail_write: Cell<bool>,
}

impl Till for TestTill {
    fn check(&self, _host: &mut dyn ServerHost, _player: u128, _mob: u128) -> Result<EntityRef, Line> {
        unreachable!("no window is opened here")
    }

    fn def(&self, _host: &mut dyn ServerHost, _kind: &str) -> Option<SellerDef> {
        Some(SellerDef {
            currency: SILVER.into(),
            buys: vec![EYE.into()],
            stock: vec![Offer { item: EYE.into(), lot: 4, left: 4 }],
            purse: [600, 1500],
            ..Default::default()
        })
    }

    fn read(&self, _host: &mut dyn ServerHost, mob: EntityRef) -> Stored {
        match self.mobs.lock().unwrap().get(&mob.id().get()) {
            None => Stored::Absent,
            Some(saved) => seller::from_saved(saved).map_or(Stored::Bad, Stored::Data),
        }
    }

    fn write(&self, host: &mut dyn ServerHost, tx: &TransactionContext, mob: EntityRef, data: &SellerData) -> Result<(), ()> {
        self.journal.update_snapshots(host, tx).map_err(|_| ())?;
        self.mobs.lock().unwrap().insert(mob.id().get(), seller::to_saved(data).ok_or(())?);
        if self.fail_write.get() { Err(()) } else { Ok(()) }
    }

    fn slots(&self, _host: &mut dyn ServerHost, _player: u128) -> Option<Vec<Option<Held>>> {
        None
    }

    fn set_slot(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _player: u128, _slot: u32, _stack: Option<(&str, u32)>) -> Result<(), ()> {
        Err(())
    }

    fn max_stack(&self, _host: &dyn ServerHost, _item: &str) -> Option<u32> {
        Some(64)
    }

    fn tell(&self, _host: &mut dyn ServerHost, _player: u128, _line: &Line) {}
}

struct Rig {
    host: FakeHost,
    till: TestTill,
    witch: EntityRef,
    uuid: u128,
}

fn rig(uuid: u128) -> Rig {
    let mut host = FakeHost::new();
    let id = uuid as u32;
    host.join(uuid, id);
    let witch = host.entity(id).unwrap();
    let mobs: Mobs = Arc::default();
    let till = TestTill { journal: Arc::new(Journal(mobs.clone())), mobs, fail_write: Cell::new(false) };
    Rig { host, till, witch, uuid }
}

impl Rig {
    fn serve(&mut self, now: u64) -> Result<bool, Line> {
        serve(&self.till, &mut self.host, &mut State::default(), self.witch, self.uuid, now)
    }

    fn data(&mut self) -> SellerData {
        match self.till.read(&mut self.host, self.witch) {
            Stored::Data(data) => data,
            other => panic!("no data: {other:?}"),
        }
    }

    fn put(&mut self, data: &SellerData) {
        self.till.mobs.lock().unwrap().insert(self.witch.id().get(), seller::to_saved(data).unwrap());
    }
}

#[test]
fn she_rolls_once_and_again_only_after_three_days() {
    let mut r = rig(39_100);
    assert_eq!(r.serve(100), Ok(true));
    let first = r.data();
    assert_eq!(first.rolled_day, rules::stamp(0));
    assert_eq!((first.stock.clone(), first.purse), rules::roll(&[Offer { item: EYE.into(), lot: 4, left: 4 }], [600, 1500], r.uuid, 0));

    let sold = SellerData { stock: Vec::new(), ..first };
    r.put(&sold);
    assert_eq!(r.serve(2 * DAY), Ok(true));
    assert_eq!(r.data(), sold, "no refill inside the period");
    assert_eq!(r.serve(3 * DAY), Ok(true));
    let next = r.data();
    assert_eq!((next.rolled_day, next.stock.len(), next.rev), (rules::stamp(3), 1, sold.rev + 1));
}

#[test]
fn a_witch_saved_without_buys_takes_them_and_keeps_her_closed_time() {
    let mut r = rig(39_200);
    let old = SellerData { kind: rules::KIND.into(), currency: EMERALD.into(), purse: 70, closed_until: 5, ..Default::default() };
    r.put(&old);
    assert_eq!(r.serve(10), Ok(true));
    let now = r.data();
    assert_eq!((now.buys, now.closed_until, now.stock.len()), (vec![EYE.to_owned()], 5, 1));
    assert_eq!(now.currency, SILVER);
}

#[test]
fn an_emerald_wallet_converts_to_silver_once() {
    let mut r = rig(39_250);
    let old = SellerData { kind: rules::KIND.into(), currency: EMERALD.into(), purse: 70, rolled_day: rules::stamp(0), ..Default::default() };
    r.put(&old);
    assert_eq!(r.serve(10), Ok(true));
    let converted = r.data();
    assert_eq!((converted.currency.as_str(), converted.purse, converted.rev), (SILVER, 700, old.rev + 1));
    assert_eq!(r.serve(20), Ok(true));
    assert_eq!(r.data(), converted);
}

#[test]
fn a_hurt_witch_refuses_for_a_day() {
    let mut r = rig(39_300);
    assert!(shut(&r.till, &mut r.host, r.witch, r.uuid, 1000));
    let why = r.serve(1000 + rules::PROVOKE_TICKS - 1).unwrap_err();
    assert_eq!(why.key, "message.foundry_settlements.mobs_witch_refused");
    assert_eq!(r.serve(1000 + rules::PROVOKE_TICKS), Ok(true));
}

#[test]
fn a_failed_write_leaves_her_as_she_was() {
    let mut r = rig(39_400);
    assert_eq!(r.serve(100), Ok(true));
    let before = r.data();
    r.till.fail_write.set(true);
    assert!(!shut(&r.till, &mut r.host, r.witch, r.uuid, 200));
    assert_eq!(r.data(), before);
    assert_eq!(r.serve(9 * DAY), Ok(false), "a failed restock opens nothing");
    assert_eq!(r.data(), before);
}

#[test]
fn players_and_colonists_are_people() {
    let (colonist, skeleton) = (Some(1), Some(2));
    assert!(by_person(Some(Holder::Player(1)), None, colonist));
    assert!(by_person(Some(Holder::Entity(2)), colonist, colonist), "a colonist's own arrow");
    assert!(!by_person(Some(Holder::Entity(2)), skeleton, colonist));
    assert!(!by_person::<u32>(Some(Holder::Entity(2)), None, None));
    assert!(!by_person(None, None, colonist));
}
