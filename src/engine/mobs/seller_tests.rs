//! The trade flow on a journaled stand-in for the mob attachment and the player inventories, inside
//! `FakeHost`'s real transaction.

use super::*;
use crate::core::mobs::piglins::{self, SADDLED_STRIDER};
use crate::core::mobs::witch;
use crate::core::mobs::seller::{PriceRule, plain_count};
use crate::core::traders::{SILVER, Offer};
use crate::engine::screens::closed_core;
use crate::engine::state::{Deferred, QUEUE_TEST_LOCK, take_deferred};
use crate::line;
use mod_api::prelude::{
    DataMapsBackend, EntitiesBackend, EntitiesHost, EntityLifetimeBackend, EntityPositionBackend, LevelEntitiesBackend, LevelTimeBackend, PlayerModesBackend,
    PlayerWorldBackend, PlayersHost,
};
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
    refuses: Cell<bool>,
    hidden: Cell<&'static [&'static str]>,
    fail_strider: Cell<bool>,
    striders: Cell<usize>,
    discarded: Cell<usize>,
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
        match self.store.lock().unwrap().mobs.get(&mob.id().get()) {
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
        self.store.lock().unwrap().mobs.insert(mob.id().get(), to_saved(data).ok_or(())?);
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

    fn may_trade(&self, _host: &mut dyn ServerHost, _player: u128, _mob: EntityRef, _kind: &str) -> bool {
        !self.refuses.get()
    }

    fn hidden(&self, _player: u128, _kind: &str) -> &'static [&'static str] {
        self.hidden.get()
    }

    fn spawn_strider(&self, _host: &mut dyn ServerHost, mob: EntityRef) -> Option<EntityRef> {
        if self.fail_strider.get() {
            return None;
        }
        self.striders.set(self.striders.get() + 1);
        Some(mob)
    }

    fn discard(&self, _host: &mut dyn ServerHost, _entity: EntityRef) {
        self.discarded.set(self.discarded.get() + 1);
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
        refuses: Cell::new(false),
        hidden: Cell::new(&[]),
        fail_strider: Cell::new(false),
        striders: Cell::new(0),
        discarded: Cell::new(0),
    };
    for who in [player, player + 1, mob, mob + 1] {
        host.join(who, who as u32);
    }
    let data = SellerData {
        kind: "minecraft:witch".into(),
        currency: SILVER.into(),
        buys: vec![IRON.into()],
        stock: vec![Offer { item: IRON.into(), lot: 8, left: 1 }],
        purse: 500,
        ..Default::default()
    };
    for m in [mob, mob + 1] {
        till.put(m, &data);
    }
    for p in [player, player + 1] {
        till.inventory(p, &[(SILVER, 300)]);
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
    assert_eq!((r.till.count(p, IRON), r.till.count(p, SILVER), data.purse, data.stock_count(IRON), data.rev), (2, 258, 542, 6, 1));
    assert_eq!(r.press(p, m, Deal::Accept), empty(), "the double click");
    assert_eq!((r.till.count(p, SILVER), r.till.data(m).rev), (258, 1));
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
    assert_eq!((r.till.count(p, SILVER), r.till.slot_writes.get()), (300, 0));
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
    assert_eq!((r.till.count(a, IRON), r.till.count(b, IRON), r.till.count(b, SILVER)), (8, 0, 300));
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
    assert_eq!((r.till.count(p, SILVER), r.till.count(p, IRON), r.till.data(m).rev), (300, 0, 0));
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
    assert_eq!((r.till.count(p, SILVER), r.till.count(p, IRON), r.till.data(m).rev), (300, 0, 0));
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
    stacks[0] = (SILVER, 300);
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
    assert_eq!(r.till.count(p, SILVER), 300);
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
    assert_eq!(r.till.count(p, SILVER), 300);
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

    r.till.def = Some(SellerDef { currency: SILVER.into(), purse: [5, 5], ..Default::default() });
    let entity = r.host.entity(r.till.entities[&m]).unwrap();
    for saved in [bad, to_saved(&SellerData::default()).unwrap()] {
        r.till.store.lock().unwrap().mobs.insert(entity.id().get(), saved.clone());
        assert!(!ensure(&r.till, &mut r.host, entity, "minecraft:witch", m));
        assert_eq!(r.till.store.lock().unwrap().mobs[&entity.id().get()], saved);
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

const GOLD: &str = "minecraft:gold_ingot";
const DEBRIS: &str = "minecraft:ancient_debris";

fn piglin_rig(base: u128) -> Rig {
    let r = rig(base);
    let data = SellerData {
        kind: "minecraft:piglin".into(),
        currency: GOLD.into(),
        stock: vec![Offer { item: DEBRIS.into(), lot: 1, left: 1 }, Offer { item: SADDLED_STRIDER.into(), lot: 1, left: 1 }],
        purse: 20,
        ..Default::default()
    };
    r.till.put(r.mob, &data);
    r.till.inventory(r.player, &[(GOLD, 64)]);
    r
}

impl Rig {
    fn add(&mut self, item: &str) {
        let (p, m) = (self.player, self.mob);
        assert_eq!(self.press(p, m, Deal::AdjustItem { item: item.into(), delta: 1 }), None);
    }
}

#[test]
fn a_piglin_that_stops_liking_the_player_closes_the_window_and_sells_nothing() {
    let mut r = piglin_rig(38_600);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.add(SADDLED_STRIDER);
    r.till.refuses.set(true);
    assert_eq!(r.press(p, m, Deal::Accept).map(|l| l.key), Some("message.foundry_settlements.seller_refuses".into()));
    assert_eq!((r.cart(p), r.till.count(p, GOLD), r.till.striders.get()), (None, 64, 0));
    assert!(view(&r.till, &mut r.host, p, m, false, 0).is_none());
}

#[test]
fn a_bought_strider_is_spawned_once_and_never_delivered() {
    let mut r = piglin_rig(38_100);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.add(SADDLED_STRIDER);
    assert_eq!(r.press(p, m, Deal::Accept), None);
    assert_eq!((r.till.striders.get(), r.till.discarded.get()), (1, 0));
    assert_eq!((r.till.count(p, GOLD), r.till.count(p, SADDLED_STRIDER), r.till.data(m).purse), (54, 0, 30));
    assert_eq!(r.till.data(m).stock_count(SADDLED_STRIDER), 0);
}

#[test]
fn a_strider_that_cannot_spawn_charges_nothing() {
    let mut r = piglin_rig(38_200);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.add(SADDLED_STRIDER);
    r.till.fail_strider.set(true);
    assert!(r.press(p, m, Deal::Accept).is_some());
    assert_eq!((r.till.count(p, GOLD), r.till.slot_writes.get(), r.till.data(m).rev), (64, 0, 0));
}

#[test]
fn a_rolled_back_trade_discards_its_strider() {
    let mut r = piglin_rig(38_300);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.add(SADDLED_STRIDER);
    r.till.fail_data_write.set(true);
    assert!(r.press(p, m, Deal::Accept).is_some());
    assert_eq!((r.till.striders.get(), r.till.discarded.get()), (1, 1));
    assert_eq!((r.till.count(p, GOLD), r.till.data(m).rev), (64, 0));
}

#[test]
fn a_hidden_good_cannot_be_picked_and_stays_in_stock() {
    let mut r = piglin_rig(38_400);
    let (p, m) = (r.player, r.mob);
    r.till.hidden.set(&[DEBRIS]);
    r.show(p, m, false);
    r.add(DEBRIS);
    assert_eq!(r.cart(p), Some(BTreeMap::new()));
    r.add(SADDLED_STRIDER);
    assert_eq!(r.press(p, m, Deal::Accept), None);
    assert_eq!(r.till.data(m).stock_count(DEBRIS), 1);
}

#[test]
fn a_redraw_drops_a_carted_good_that_became_hidden() {
    let mut r = piglin_rig(38_700);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.add(DEBRIS);
    r.add(SADDLED_STRIDER);
    r.till.hidden.set(&[DEBRIS]);
    r.show(p, m, true);
    assert_eq!(r.cart(p), Some(BTreeMap::from([(SADDLED_STRIDER.to_owned(), 1)])));
    assert_eq!(r.press(p, m, Deal::Accept), None);
    assert_eq!((r.till.striders.get(), r.till.data(m).stock_count(DEBRIS)), (1, 1));
}

#[test]
fn a_good_hidden_after_it_was_picked_is_not_sold() {
    let mut r = piglin_rig(38_500);
    let (p, m) = (r.player, r.mob);
    r.show(p, m, false);
    r.add(DEBRIS);
    r.till.hidden.set(&[DEBRIS]);
    assert_eq!(r.press(p, m, Deal::Accept), changed());
    assert_eq!((r.till.count(p, GOLD), r.till.slot_writes.get(), r.till.data(m).stock_count(DEBRIS)), (64, 0, 1));
}

/// The reads of `Game`'s click gate and data map, which `FakeHost` does not model.
#[derive(Default)]
struct GateHost {
    fake: FakeHost,
    dead: HashSet<u32>,
    spectators: HashSet<u128>,
    positions: HashMap<u32, [f64; 3]>,
    mobs: HashMap<u128, u32>,
    time: i64,
    map: HashMap<String, Tag>,
}

fn gate_level() -> LevelRef {
    LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD)
}

impl Host for GateHost {
    fn backend(&self) -> Option<BackendRef<'_>> {
        Some(mod_api::__private::backend_ref(self))
    }
}
impl Backend for GateHost {}
mod_api::impl_host_areas!(GateHost, except(entities, players));
mod_api::impl_backend_areas!(GateHost, except(data_maps, entities, entity_lifetime, entity_position, level_entities, level_time, player_modes, player_world));
impl ServerHost for GateHost {}
mod_api::impl_server_host_areas!(GateHost);

impl EntitiesHost for GateHost {
    fn level(&self, _dimension: &str) -> Option<LevelRef> {
        Some(gate_level())
    }
    fn entity(&self, id: u32) -> Option<EntityRef> {
        self.fake.entity(id)
    }
}
impl PlayersHost for GateHost {
    fn player(&self, uuid: u128) -> Option<PlayerRef> {
        self.fake.player(uuid)
    }
}
impl EntitiesBackend for GateHost {
    fn player_body(&self, player: PlayerRef) -> Option<PlayerBodyRef> {
        EntitiesBackend::player_body(&self.fake, player)
    }
}
impl DataMapsBackend for GateHost {
    fn data_map_value(&self, registry: &str, entry: &str, map: &str) -> Result<Option<&Tag>, DataMapError> {
        assert_eq!((registry, map), ("minecraft:entity_type", DATA_MAP));
        Ok(self.map.get(entry))
    }
}
impl EntityLifetimeBackend for GateHost {
    fn entity_is_alive(&self, entity: EntityRef) -> Option<bool> {
        Some(!self.dead.contains(&entity.id().get()))
    }
}
impl EntityPositionBackend for GateHost {
    fn entity_position(&self, entity: EntityRef) -> Option<[f64; 3]> {
        self.positions.get(&entity.id().get()).copied()
    }
}
impl LevelEntitiesBackend for GateHost {
    fn level_entity_by_uuid(&self, _level: LevelRef, uuid: EntityUuid) -> Option<EntityRef> {
        self.fake.entity(*self.mobs.get(&uuid.0)?)
    }
}
impl LevelTimeBackend for GateHost {
    fn level_game_time(&self, _level: LevelRef) -> Option<i64> {
        Some(self.time)
    }
}
impl PlayerModesBackend for GateHost {
    fn player_is_spectator(&self, player: PlayerRef) -> Option<bool> {
        Some(self.spectators.contains(&player.uuid()))
    }
}
impl PlayerWorldBackend for GateHost {
    fn player_level(&self, _player: PlayerRef) -> Option<LevelRef> {
        Some(gate_level())
    }
}

const PLAYER: u128 = 36_790;
const MOB: u128 = 36_791;

fn gate() -> GateHost {
    let mut host = GateHost::default();
    host.fake.join(PLAYER, 1);
    host.fake.join(MOB, 2);
    host.mobs.insert(MOB, 2);
    host.positions = HashMap::from([(1, [0.0, 64.0, 0.0]), (2, [8.0, 64.0, 0.0])]);
    host
}

#[test]
fn the_click_gate_needs_a_live_player_and_a_live_mob_in_reach() {
    assert!(Game.check(&mut gate(), PLAYER, MOB).is_ok());
    let refused: [fn(&mut GateHost); 5] = [
        |h| _ = h.dead.insert(1),
        |h| _ = h.spectators.insert(PLAYER),
        |h| _ = h.dead.insert(2),
        |h| _ = h.mobs.remove(&MOB),
        |h| _ = h.positions.insert(2, [8.001, 64.0, 0.0]),
    ];
    for (case, break_it) in refused.into_iter().enumerate() {
        let mut host = gate();
        break_it(&mut host);
        assert_eq!(Game.check(&mut host, PLAYER, MOB).err(), Some(gone()), "case {case}");
    }
    assert_eq!(Game.check(&mut gate(), PLAYER + 9, MOB).err(), Some(gone()), "offline player");
}

#[test]
fn a_seller_closed_until_later_refuses_until_that_tick() {
    let r = rig(36_800);
    let data = SellerData { closed_until: 100, ..r.till.data(r.mob) };
    r.till.put(r.mob, &data);
    let mut host = GateHost::default();
    host.fake.join(r.mob, r.till.entities[&r.mob]);
    host.time = 99;
    assert_eq!(revalidate(&r.till, &mut host, r.player, r.mob).err().map(|l| l.key), Some("message.foundry_settlements.seller_refuses".into()));
    host.time = 100;
    assert!(revalidate(&r.till, &mut host, r.player, r.mob).is_ok());
}

fn shipped(kind: &str) -> SellerDef {
    let file: ::serde_json::Value = ::serde_json::from_str(include_str!("../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap();
    ::serde_json::from_value(file["values"][kind].clone()).unwrap()
}

#[test]
fn a_witch_passes_the_piglin_gate_but_still_refuses_while_provoked() {
    let r = rig(39_700);
    let data = SellerData { closed_until: 100, ..r.till.data(r.mob) };
    assert_eq!(data.kind, witch::KIND);
    r.till.put(r.mob, &data);
    let mut host = GateHost::default();
    host.fake.join(r.mob, r.till.entities[&r.mob]);
    let entity = host.fake.entity(r.till.entities[&r.mob]).unwrap();
    assert!(Game.may_trade(&mut host, r.player, entity, witch::KIND));
    assert!(Game.hidden(r.player, witch::KIND).is_empty());
    host.time = 99;
    assert_eq!(revalidate(&r.till, &mut host, r.player, r.mob).err().map(|l| l.key), Some("message.foundry_settlements.seller_refuses".into()));
    host.time = 100;
    assert!(revalidate(&r.till, &mut host, r.player, r.mob).is_ok());
}

#[test]
fn witch_and_piglin_restocks_each_roll_their_own_stock() {
    let mut r = rig(39_500);
    let (a, b) = (r.mob, r.mob + 1);
    let (hag, pig) = (shipped(witch::KIND), shipped(piglins::PIGLIN));
    let (witch_stock, witch_purse) = witch::roll(&hag.stock, hag.purse, a, 0);
    let piglin_stock = piglins::offers(b, piglins::restock_day(0), &pig.stock);
    let items = |stock: &[Offer]| stock.iter().map(|o| o.item.clone()).collect::<Vec<_>>();
    assert_eq!((items(&witch_stock), items(&piglin_stock)), (items(&hag.stock), items(&pig.stock)));

    let mut state = State::default();
    let entity = r.host.entity(r.till.entities[&a]).unwrap();
    assert!(restock(&r.till, &mut r.host, &mut state, entity, a, witch_stock.clone(), witch_purse, witch::stamp(0)));
    assert_eq!(r.till.data(b).rev, 0, "the other seller is untouched");
    let entity = r.host.entity(r.till.entities[&b]).unwrap();
    assert!(restock(&r.till, &mut r.host, &mut state, entity, b, piglin_stock.clone(), 30, piglins::restock_day(0)));
    assert_eq!((r.till.data(a).stock, r.till.data(b).stock), (witch_stock, piglin_stock));
}

fn tag(value: &::serde_json::Value) -> Tag {
    use ::serde_json::Value;
    match value {
        Value::Number(n) => Tag::Int(n.as_i64().and_then(|n| i32::try_from(n).ok()).unwrap()),
        Value::String(s) => Tag::String(JavaString::from(s.as_str())),
        Value::Array(list) => Tag::List(list.iter().map(tag).collect()),
        Value::Object(map) => {
            let mut out = Compound::new();
            for (k, v) in map {
                out.insert(JavaString::from(k.as_str()), tag(v));
            }
            Tag::Compound(out)
        }
        other => panic!("no tag for {other}"),
    }
}

#[test]
fn a_data_map_row_is_the_seller_def_and_a_missing_or_invalid_one_is_no_seller() {
    let shipped: ::serde_json::Value = ::serde_json::from_str(include_str!("../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap();
    let mut host = GateHost::default();
    host.map.insert("minecraft:witch".into(), tag(&shipped["values"]["minecraft:witch"]));
    host.map.insert("minecraft:piglin".into(), Tag::Int(3));
    host.map.insert("minecraft:cow".into(), tag(&::serde_json::json!({ "purse": "lots" })));
    let def = Game.def(&mut host, "minecraft:witch").unwrap();
    let offer = |item: &str| Offer { item: item.into(), lot: 8, left: 4 };
    assert_eq!(def.currency, SILVER);
    assert_eq!(def.buys.len(), 4);
    assert_eq!(def.price, PriceRule::default());
    assert_eq!(def.stock[..2], [offer("minecraft:redstone"), offer("minecraft:glowstone_dust")]);
    assert_eq!(def.stock.len(), 5);
    assert_eq!(def.purse, [600, 1500]);
    for kind in ["minecraft:piglin", "minecraft:cow", "minecraft:pig"] {
        assert!(Game.def(&mut host, kind).is_none(), "{kind}");
    }
}

#[test]
fn every_item_a_seller_names_exists() {
    for kind in ["minecraft:witch", "minecraft:piglin"] {
        let def = ::serde_json::from_str::<::serde_json::Value>(include_str!("../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap()["values"][kind].clone();
        let stock = def["stock"].as_array().into_iter().flatten().filter_map(|o| o["item"].as_str());
        let buys = def["buys"].as_array().into_iter().flatten().filter_map(|b| b.as_str());
        for item in stock.chain(buys) {
            // The saddled strider is a mount the trade window draws by itself.
            let Some(name) = item.strip_prefix("foundry_settlements:").filter(|n| *n != "saddled_strider") else { continue };
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/foundry_settlements/items/{name}.json"));
            assert!(file.is_file(), "{kind} names {item}, which is no item");
        }
    }
}
