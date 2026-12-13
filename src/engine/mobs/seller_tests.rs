//! The trade flow on a journaled stand-in for the mob attachment and the player inventories, inside
//! `FakeHost`'s real transaction.

use super::*;
use crate::core::mobs::seller::plain_count;
use crate::core::traders::{EMERALD, Offer};
use crate::engine::screens::closed_core;
use crate::engine::state::{Deferred, QUEUE_TEST_LOCK, take_deferred};
use crate::line;
use mod_api::prelude::EntitiesHost;
use mod_api::testing::FakeHost;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const IRON: &str = "minecraft:iron_ingot";

#[derive(Default)]
struct Store {
    /// Saved attachment per mob entity id.
    mobs: HashMap<u32, Compound>,
    slots: HashMap<u128, Vec<Option<Held>>>,
}

struct Journal(Arc<Mutex<Store>>);

impl SnapshotJournal for Journal {
    type Snapshot = (HashMap<u32, Compound>, HashMap<u128, Vec<Option<Held>>>);

    fn create_snapshot(&self) -> Self::Snapshot {
        let store = self.0.lock().unwrap();
        (store.mobs.clone(), store.slots.clone())
    }

    fn revert_to_snapshot(&self, (mobs, slots): Self::Snapshot) {
        let mut store = self.0.lock().unwrap();
        store.mobs = mobs;
        store.slots = slots;
    }
}

struct TestTill {
    store: Arc<Mutex<Store>>,
    journal: Arc<Journal>,
    /// Mob UUID to entity id.
    entities: HashMap<u128, u32>,
    gone: Mutex<HashSet<u128>>,
    def: Option<SellerDef>,
    fail_slot_write: Cell<Option<usize>>,
    fail_data_write: Cell<bool>,
    slot_writes: Cell<usize>,
    data_writes: Cell<usize>,
    told: Mutex<Vec<(u128, Line)>>,
}

impl TestTill {
    fn enlist(&self, host: &mut dyn ServerHost, tx: &TransactionContext) -> Result<(), ()> {
        self.journal.update_snapshots(host, tx).map_err(|_| ())
    }

    fn data(&self, mob: u128) -> SellerData {
        from_saved(&self.store.lock().unwrap().mobs[&self.entities[&mob]]).unwrap()
    }

    fn put(&self, mob: u128, data: &SellerData) {
        self.store.lock().unwrap().mobs.insert(self.entities[&mob], to_saved(data).unwrap());
    }

    fn count(&self, player: u128, item: &str) -> u32 {
        plain_count(&self.store.lock().unwrap().slots[&player], item)
    }

    fn inventory(&self, player: u128, stacks: &[(&str, u32)]) {
        let mut slots: Vec<Option<Held>> = stacks.iter().map(|&(item, count)| Some(Held { item: item.into(), count, plain: true })).collect();
        slots.resize(trade::SLOTS as usize, None);
        self.store.lock().unwrap().slots.insert(player, slots);
    }
}

impl Till for TestTill {
    fn check(&self, host: &mut dyn ServerHost, _player: u128, mob: u128) -> Result<EntityRef, Line> {
        if self.gone.lock().unwrap().contains(&mob) {
            return Err(gone());
        }
        self.entities.get(&mob).and_then(|&id| host.entity(id)).ok_or_else(gone)
    }

    fn def(&self, _host: &mut dyn ServerHost, _kind: &str) -> Option<SellerDef> {
        self.def.clone()
    }

    fn read(&self, _host: &mut dyn ServerHost, mob: EntityRef) -> Stored {
        match self.store.lock().unwrap().mobs.get(&mob.id()) {
            None => Stored::Absent,
            Some(saved) => from_saved(saved).map_or(Stored::Bad, Stored::Data),
        }
    }

    fn write(&self, host: &mut dyn ServerHost, tx: &TransactionContext, mob: EntityRef, data: &SellerData) -> Result<(), ()> {
        self.enlist(host, tx)?;
        if self.fail_data_write.get() {
            return Err(());
        }
        self.data_writes.set(self.data_writes.get() + 1);
        self.store.lock().unwrap().mobs.insert(mob.id(), to_saved(data).ok_or(())?);
        Ok(())
    }

    fn slots(&self, _host: &mut dyn ServerHost, player: u128) -> Option<Vec<Option<Held>>> {
        self.store.lock().unwrap().slots.get(&player).cloned()
    }

    fn set_slot(&self, host: &mut dyn ServerHost, tx: &TransactionContext, player: u128, slot: u32, stack: Option<(&str, u32)>) -> Result<(), ()> {
        self.enlist(host, tx)?;
        if self.fail_slot_write.get() == Some(self.slot_writes.get() + 1) {
            return Err(());
        }
        self.slot_writes.set(self.slot_writes.get() + 1);
        let held = stack.map(|(item, count)| Held { item: item.into(), count, plain: true });
        self.store.lock().unwrap().slots.get_mut(&player).ok_or(())?[slot as usize] = held;
        Ok(())
    }

    fn max_stack(&self, _host: &dyn ServerHost, _item: &str) -> Option<u32> {
        Some(64)
    }

    fn tell(&self, _host: &mut dyn ServerHost, player: u128, line: &Line) {
        self.told.lock().unwrap().push((player, line.clone()));
    }
}

/// Players `base` and `base + 1`, mobs `base + 100` and `base + 101`, each mob with 8 iron for sale.
struct Rig {
    host: FakeHost,
    till: TestTill,
    player: u128,
    mob: u128,
}

fn rig(base: u128) -> Rig {
    let mut host = FakeHost::new();
    let id = base as u32;
    let (player, mob) = (base, base + 100);
    let store = Arc::new(Mutex::new(Store::default()));
    let till = TestTill {
        journal: Arc::new(Journal(store.clone())),
        store,
        entities: HashMap::from([(mob, id + 100), (mob + 1, id + 101)]),
        gone: Mutex::new(HashSet::new()),
        def: None,
        fail_slot_write: Cell::new(None),
        fail_data_write: Cell::new(false),
        slot_writes: Cell::new(0),
        data_writes: Cell::new(0),
        told: Mutex::new(Vec::new()),
    };
    for who in [player, player + 1, mob, mob + 1] {
        host.join(who, who as u32);
    }
    let data = SellerData {
        kind: "minecraft:witch".into(),
        currency: EMERALD.into(),
        buys: vec![IRON.into()],
        stock: vec![Offer { item: IRON.into(), lot: 8, left: 1 }],
        purse: 50,
        ..Default::default()
    };
    for m in [mob, mob + 1] {
        till.put(m, &data);
    }
    for p in [player, player + 1] {
        till.inventory(p, &[(EMERALD, 30)]);
    }
    Rig { host, till, player, mob }
}

impl Rig {
    fn show(&mut self, player: u128, mob: u128, in_place: bool) {
        let (_, targets, session) = view(&self.till, &mut self.host, player, mob, in_place, 0).unwrap();
        let shown = Shown::Seller(targets, session);
        with_state(|s| s.screens.insert(player, Open { camp: no_camp(), screen: Screen::Seller { mob }, shown, window: Some(3) }));
    }

    fn press(&mut self, player: u128, mob: u128, act: Deal) -> Option<Line> {
        press(&self.till, &mut self.host, player, mob, &act, 0)
    }

    fn buy(&mut self, player: u128, mob: u128, n: i32) {
        assert_eq!(self.press(player, mob, Deal::AdjustItem { item: IRON.into(), delta: n }), None);
    }

    fn cart(&self, player: u128) -> Option<BTreeMap<String, i32>> {
        with_state(|s| match &s.screens.get(&player)?.shown {
            Shown::Seller(_, session) => Some(session.cart.clone()),
            _ => None,
        })
    }

    fn redraws(&self, player: u128) -> usize {
        with_state(|s| s.redraw.iter().filter(|r| r.0 == player).count())
    }
}

fn changed() -> Option<Line> {
    Some(line!("message.foundry_settlements.seller_changed", "The offer changed."))
}

fn empty() -> Option<Line> {
    Some(Refusal::Empty.line())
}

#[test]
fn accept_moves_money_goods_and_stock_once() {
    let mut r = rig(36_700);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    assert_eq!(r.press(p, m, Deal::Accept), None);
    let data = r.till.data(m);
    assert_eq!((r.till.count(p, IRON), r.till.count(p, EMERALD), data.purse, data.stock_count(IRON), data.rev), (2, 25, 55, 6, 1));
    assert_eq!(r.press(p, m, Deal::Accept), empty(), "the double click");
    assert_eq!((r.till.count(p, EMERALD), r.till.data(m).rev), (25, 1));
}

#[test]
fn a_stale_rev_and_an_accept_across_a_redraw_charge_nothing() {
    let mut r = rig(36_800);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    let mut data = r.till.data(m);
    data.restock(vec![Offer { item: IRON.into(), lot: 1, left: 3 }], 50, 3);
    r.till.put(m, &data);
    assert_eq!(r.press(p, m, Deal::Accept), changed());
    r.show(p, m, true);
    assert_eq!(r.cart(p), Some(BTreeMap::new()), "a new rev starts an empty cart");
    assert_eq!(r.press(p, m, Deal::Accept), empty());
    assert_eq!((r.till.count(p, EMERALD), r.till.slot_writes.get()), (30, 0));
}

#[test]
fn an_in_place_redraw_keeps_the_cart_and_a_reopen_does_not() {
    let mut r = rig(36_900);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    r.show(p, m, true);
    assert_eq!(r.cart(p), Some(BTreeMap::from([(IRON.to_owned(), 2)])));
    assert!(closed_core(p, Some(3)));
    assert_eq!(r.cart(p), None);
    r.show(p, m, false);
    assert_eq!(r.cart(p), Some(BTreeMap::new()));
}

#[test]
fn two_sellers_stay_separate_and_one_last_lot_sells_once() {
    let mut r = rig(37_000);
    let (a, b, m) = (r.player, r.player + 1, r.mob);
    r.show(a, m, false);
    r.show(b, m, false);
    r.buy(a, m, 8);
    r.buy(b, m, 8);
    assert_eq!(r.press(a, m, Deal::Accept), None);
    assert_eq!(r.press(b, m, Deal::Accept), changed());
    assert_eq!((r.till.count(a, IRON), r.till.count(b, IRON), r.till.count(b, EMERALD)), (8, 0, 30));
    r.show(b, m, true);
    r.buy(b, m, 1);
    assert_eq!(r.press(b, m, Deal::Accept), empty(), "sold out clamps the cart to nothing");
    assert_eq!((r.till.data(m + 1).stock_count(IRON), r.till.data(m + 1).rev), (8, 0));
}

#[test]
fn a_failed_second_slot_write_rolls_back_slots_and_data() {
    let mut r = rig(37_100);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    r.till.fail_slot_write.set(Some(2));
    assert!(r.press(p, m, Deal::Accept).is_some());
    assert_eq!(r.till.slot_writes.get(), 1, "the first write happened");
    assert_eq!((r.till.count(p, EMERALD), r.till.count(p, IRON), r.till.data(m).rev), (30, 0, 0));
    assert_eq!(r.cart(p), Some(BTreeMap::from([(IRON.to_owned(), 2)])));
}

#[test]
fn a_failed_attachment_write_rolls_back_the_inventory() {
    let mut r = rig(37_200);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    r.till.fail_data_write.set(true);
    assert!(r.press(p, m, Deal::Accept).is_some());
    assert_eq!(r.till.slot_writes.get(), 2, "both slot writes happened before the failure");
    assert_eq!((r.till.count(p, EMERALD), r.till.count(p, IRON), r.till.data(m).rev), (30, 0, 0));
}

#[test]
fn unavailable_and_commit_refused_keep_the_cart_and_rev() {
    let mut r = rig(37_300);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    for e in [TransactionError::Unavailable, TransactionError::CommitRefused] {
        let before = r.redraws(p);
        assert!(finish(&r.till, &mut r.host, p, m, 0, Err(e)).is_some());
        assert_eq!(r.cart(p), Some(BTreeMap::from([(IRON.to_owned(), 2)])));
        assert_eq!((r.till.data(m).rev, r.redraws(p)), (0, before + 1));
    }
}

#[test]
fn a_full_inventory_refuses_and_writes_nothing() {
    let mut r = rig(37_400);
    let (p, m) = (r.player, r.mob);
    let mut stacks = vec![("minecraft:dirt", 64); trade::SLOTS as usize];
    stacks[0] = (EMERALD, 30);
    r.till.inventory(p, &stacks);
    r.show(p, m, false);
    r.buy(p, m, 2);
    assert_eq!(r.press(p, m, Deal::Accept), Some(Refusal::Full.line()));
    assert_eq!((r.till.slot_writes.get(), r.till.data_writes.get()), (0, 0));
}

#[test]
fn a_gone_mob_closes_the_window_and_charges_nothing() {
    let mut r = rig(37_500);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.buy(p, m, 2);
    r.till.gone.lock().unwrap().insert(m);
    assert_eq!(r.press(p, m, Deal::Accept), Some(gone()));
    assert_eq!(r.till.told.lock().unwrap().as_slice(), [(p, gone())]);
    assert_eq!(r.cart(p), None);
    assert!(view(&r.till, &mut r.host, p, m, false, 0).is_none());
    assert_eq!(r.till.count(p, EMERALD), 30);
}

#[test]
fn logout_and_another_screen_drop_the_session() {
    let mut r = rig(37_600);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    forget(p);
    assert_eq!(r.cart(p), None);
    assert_eq!(r.press(p, m, Deal::Accept), None, "no session: nothing happens");

    r.show(p, m, false);
    r.buy(p, m, 2);
    r.show(p, m + 1, true);
    assert_eq!(r.press(p, m, Deal::Accept), None, "the other mob's screen is open");
    assert_eq!(r.cart(p), Some(BTreeMap::new()));
    assert_eq!(r.till.count(p, EMERALD), 30);
}

#[test]
fn restock_bumps_rev_and_removes_the_viewers() {
    let mut r = rig(37_700);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    let entity = r.host.entity(r.till.entities[&m]).unwrap();
    let mut state = State::default();
    let open = with_state(|s| s.screens.remove(&p)).unwrap();
    state.screens.insert(p, open);
    assert!(restock(&r.till, &mut r.host, &mut state, entity, m, Vec::new(), 9, 3));
    assert!(state.screens.is_empty());
    let data = r.till.data(m);
    assert_eq!((data.rev, data.purse, data.stock_count(IRON)), (1, 9, 0));
}

#[test]
fn a_saved_seller_survives_the_codec_and_bad_data_is_never_reseeded() {
    let mut r = rig(37_800);
    let m = r.mob;
    let data = r.till.data(m);
    let mut bad = Compound::new();
    bad.insert(JavaString::from(SAVE_KEY), Tag::ByteArray(b"nonsense".to_vec()));
    assert_eq!(from_saved(&to_saved(&data).unwrap()), Some(data));
    assert_eq!(from_saved(&bad), None);
    assert_eq!(from_saved(&Compound::new()), None);

    r.till.def = Some(SellerDef { currency: EMERALD.into(), purse: [5, 5], ..Default::default() });
    let entity = r.host.entity(r.till.entities[&m]).unwrap();
    for saved in [bad, to_saved(&SellerData::default()).unwrap()] {
        r.till.store.lock().unwrap().mobs.insert(entity.id(), saved.clone());
        assert!(!ensure(&r.till, &mut r.host, entity, "minecraft:witch", m));
        assert_eq!(r.till.store.lock().unwrap().mobs[&entity.id()], saved);
    }
    r.till.store.lock().unwrap().mobs.clear();
    assert!(ensure(&r.till, &mut r.host, entity, "minecraft:witch", m));
    assert_eq!((r.till.data(m).purse, r.till.data(m).kind.as_str()), (5, "minecraft:witch"));
    r.till.def = None;
    r.till.store.lock().unwrap().mobs.clear();
    assert!(!ensure(&r.till, &mut r.host, entity, "minecraft:cow", m));
}

#[test]
fn the_tick_close_under_the_held_state_defers_its_close_hook() {
    let _queue = QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = rig(37_900);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.till.gone.lock().unwrap().insert(m);
    let _ = take_deferred();
    let open = with_state(|s| s.screens.remove(&p)).unwrap();
    let mut state = State::default();
    state.screens.insert(p, open);
    let deferred = with_state(|_| {
        recheck(&r.till, &mut r.host, &mut state);
        closed_core(p, Some(3))
    });
    assert!(!deferred, "the close hook defers while the state is held");
    assert!(state.screens.is_empty());
    let work: Vec<_> = take_deferred().into_iter().filter(|d| matches!(d, Deferred::ScreenClosed { player, .. } if *player == p)).collect();
    assert_eq!(work.len(), 1);
    assert!(closed_core(p, Some(3)), "running it later is harmless");
}

#[test]
fn a_changed_rev_queues_a_redraw_at_the_tick() {
    let mut r = rig(38_000);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    let open = with_state(|s| s.screens.remove(&p)).unwrap();
    let mut state = State::default();
    state.screens.insert(p, open);
    recheck(&r.till, &mut r.host, &mut state);
    assert!(state.redraw.is_empty());
    let mut data = r.till.data(m);
    data.rev = 4;
    r.till.put(m, &data);
    recheck(&r.till, &mut r.host, &mut state);
    assert_eq!(state.redraw.len(), 1);
}
