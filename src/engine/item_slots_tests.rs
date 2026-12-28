use super::*;
use mod_api::prelude::ItemsHost;
use mod_api::testing::FakeHost;
use std::cell::RefCell;

/// One slot of a fake handler: what it holds or is locked to, how many, and its limit.
struct Slot {
    held: Option<ItemResource>,
    count: u32,
    locked: bool,
    limit: u32,
}

/// A handler that answers as drawers and mod machines do: whole counts in one slot, locked slots
/// kept for their item, and slots automation may not take from.
struct Slots {
    slots: RefCell<Vec<Slot>>,
    sealed: Vec<usize>,
}

impl Slots {
    fn new(slots: Vec<Slot>) -> Self {
        Self {
            slots: RefCell::new(slots),
            sealed: Vec::new(),
        }
    }
    fn count(&self, i: usize) -> u32 {
        self.slots.borrow()[i].count
    }
}

impl ResourceHandler<ItemResource> for Slots {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.slots.borrow().len()
    }
    fn resource(&self, _host: &mut dyn ServerHost, i: usize) -> Option<ItemResource> {
        let slots = self.slots.borrow();
        slots
            .get(i)
            .filter(|s| s.count > 0)
            .and_then(|s| s.held.clone())
    }
    fn amount(&self, _host: &mut dyn ServerHost, i: usize) -> u32 {
        self.slots.borrow().get(i).map_or(0, |s| s.count)
    }
    fn capacity(
        &self,
        _host: &mut dyn ServerHost,
        i: usize,
        _resource: Option<&ItemResource>,
    ) -> u32 {
        self.slots.borrow().get(i).map_or(0, |s| s.limit)
    }
    fn insert_at(
        &self,
        _host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        i: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        let mut slots = self.slots.borrow_mut();
        let Some(s) = slots.get_mut(i) else {
            return Ok(0);
        };
        let fits = match &s.held {
            Some(held) => held == resource,
            None => !s.locked,
        };
        if !fits {
            return Ok(0);
        }
        let n = amount.min(s.limit.saturating_sub(s.count));
        if n > 0 {
            s.held = Some(resource.clone());
            s.count += n;
        }
        Ok(n)
    }
    fn extract_at(
        &self,
        _host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        i: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if self.sealed.contains(&i) {
            return Ok(0);
        }
        let mut slots = self.slots.borrow_mut();
        let Some(s) = slots.get_mut(i) else {
            return Ok(0);
        };
        if s.held.as_ref() != Some(resource) {
            return Ok(0);
        }
        let n = amount.min(s.count);
        s.count -= n;
        if s.count == 0 && !s.locked {
            s.held = None;
        }
        Ok(n)
    }
}

fn fixture() -> (FakeHost, ItemResource, ItemResource) {
    let mut host = FakeHost::new();
    let ids: Vec<_> = ["minecraft:iron_ingot", "minecraft:gold_ingot"]
        .iter()
        .map(|id| Identifier::parse(id).unwrap())
        .collect();
    host.registries.resolve_items(ids.clone()).unwrap();
    let iron = ItemResource::of(&ItemStack::of(host.item_key(&ids[0]).unwrap()));
    let gold = ItemResource::of(&ItemStack::of(host.item_key(&ids[1]).unwrap()));
    (host, iron, gold)
}

fn slot(held: Option<&ItemResource>, count: u32, locked: bool, limit: u32) -> Slot {
    Slot {
        held: held.cloned(),
        count,
        locked,
        limit,
    }
}

#[test]
fn a_drawers_large_slot_gives_more_than_a_stack_split_into_stacks() {
    let (mut host, iron, _) = fixture();
    let drawer = Slots::new(vec![slot(Some(&iron), 5000, false, 8192)]);
    let mut cargo = Cargo::default();
    let got = take_from(
        &mut host,
        &drawer,
        &mut cargo,
        "minecraft:iron_ingot",
        200,
        false,
        false,
        false,
    );
    assert_eq!(got, 200);
    assert_eq!(drawer.count(0), 4800);
    assert_eq!(cargo.inv_count(&iron), 200);
    assert!(
        cargo.stacks.iter().all(|s| s.count() <= 64),
        "{:?}",
        cargo.stacks
    );
}

#[test]
fn a_locked_empty_drawer_takes_only_its_own_item() {
    let (mut host, iron, gold) = fixture();
    let drawers = Slots::new(vec![
        slot(Some(&gold), 0, true, 8192),
        slot(None, 0, true, 8192),
    ]);
    let mut cargo = Cargo::default();
    cargo.inv_add(&host, &iron.to_stack(64).unwrap());
    assert_eq!(
        put_into(
            &mut host,
            &drawers,
            &mut cargo,
            "minecraft:iron_ingot",
            64,
            false
        ),
        0
    );
    assert_eq!(cargo.inv_count(&iron), 64);
    cargo.inv_add(&host, &gold.to_stack(10).unwrap());
    assert_eq!(
        put_into(
            &mut host,
            &drawers,
            &mut cargo,
            "minecraft:gold_ingot",
            10,
            false
        ),
        10
    );
    assert_eq!((drawers.count(0), drawers.count(1)), (10, 0));
    assert_eq!(cargo.inv_count(&gold), 0);
    assert_eq!(cargo.inv_count(&iron), 64);
}

#[test]
fn a_full_drawer_leaves_the_rest_in_the_hands() {
    let (mut host, iron, _) = fixture();
    let drawer = Slots::new(vec![slot(Some(&iron), 8180, false, 8192)]);
    let mut cargo = Cargo::default();
    cargo.inv_add(&host, &iron.to_stack(64).unwrap());
    assert_eq!(
        put_into(
            &mut host,
            &drawer,
            &mut cargo,
            "minecraft:iron_ingot",
            64,
            false
        ),
        12
    );
    assert_eq!(drawer.count(0), 8192);
    assert_eq!(cargo.inv_count(&iron), 52);
}

#[test]
fn putting_apart_fills_one_item_to_each_empty_slot() {
    let (mut host, iron, _) = fixture();
    let orb = Slots::new((0..4).map(|_| slot(None, 0, false, 1)).collect());
    let mut cargo = Cargo::default();
    cargo.inv_add(&host, &iron.to_stack(5).unwrap());
    assert_eq!(
        put_into(&mut host, &orb, &mut cargo, "minecraft:iron_ingot", 3, true),
        3
    );
    assert_eq!(
        (0..4).map(|i| orb.count(i)).collect::<Vec<_>>(),
        [1, 1, 1, 0]
    );
    assert_eq!(cargo.inv_count(&iron), 2);
}

#[test]
fn a_slot_automation_may_not_empty_gives_nothing() {
    let (mut host, iron, _) = fixture();
    let mut press = Slots::new(vec![slot(Some(&iron), 1, false, 64)]);
    press.sealed = vec![0];
    let mut cargo = Cargo::default();
    assert_eq!(
        take_from(
            &mut host,
            &press,
            &mut cargo,
            "minecraft:iron_ingot",
            1,
            false,
            false,
            false
        ),
        0
    );
    assert_eq!(press.count(0), 1);
    assert_eq!(cargo.inv_count(&iron), 0);
}

/// A compacting drawer: one pool of the smallest item, shown as every tier, highest first.
struct Compacting {
    tiers: Vec<(ItemResource, u32)>,
    pool: RefCell<u32>,
}

impl ResourceHandler<ItemResource> for Compacting {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.tiers.len()
    }
    fn resource(&self, host: &mut dyn ServerHost, i: usize) -> Option<ItemResource> {
        (self.amount(host, i) > 0).then(|| self.tiers[i].0.clone())
    }
    fn amount(&self, _host: &mut dyn ServerHost, i: usize) -> u32 {
        self.tiers.get(i).map_or(0, |(_, rate)| *self.pool.borrow() / rate)
    }
    fn capacity(&self, _: &mut dyn ServerHost, _: usize, _: Option<&ItemResource>) -> u32 {
        u32::MAX
    }
    fn insert_at(
        &self,
        _host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        _i: usize,
        _resource: &ItemResource,
        _amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        i: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        let n = amount.min(self.amount(host, i));
        if n == 0 || self.tiers[i].0 != *resource {
            return Ok(0);
        }
        *self.pool.borrow_mut() -= n * self.tiers[i].1;
        Ok(n)
    }
}

/// The counted items of `drawer` as the container sum adds them: (tier, how many).
fn counted(host: &mut FakeHost, drawer: &Compacting) -> Vec<(usize, u32)> {
    counted_slots(host, drawer, true)
        .into_iter()
        .map(|i| (i, drawer.amount(host, i)))
        .collect()
}

#[test]
fn a_compacting_drawer_counts_its_one_stock_once() {
    let (mut host, iron, gold) = fixture();
    let drawer = Compacting {
        tiers: vec![(gold.clone(), 81), (iron.clone(), 9), (gold, 1)],
        pool: RefCell::new(900),
    };
    assert_eq!(counted_slots(&mut host, &drawer, false), [0, 1, 2]);
    assert_eq!(counted(&mut host, &drawer), [(1, 100)]);
    let mut cargo = Cargo::default();
    let taken = take_from(&mut host, &drawer, &mut cargo, "minecraft:iron_ingot", 100, false, false, false);
    assert_eq!((taken, *drawer.pool.borrow()), (100, 0));
    assert!(counted(&mut host, &drawer).is_empty());
    *drawer.pool.borrow_mut() = 5;
    assert_eq!(counted(&mut host, &drawer), [(2, 5)]);
}

#[test]
fn a_two_tier_compacting_drawer_counts_the_raw_material() {
    let (mut host, iron, gold) = fixture();
    let drawer = Compacting {
        tiers: vec![(gold, 4), (iron, 1)],
        pool: RefCell::new(10),
    };
    assert_eq!(counted(&mut host, &drawer), [(1, 10)]);
}

#[test]
fn a_bow_put_aside_is_stored_after_another_of_its_kind() {
    let (mut host, iron, _) = fixture();
    let used = iron.with_component(&host, &ComponentId::new("minecraft:damage").unwrap(), Tag::Int(5)).unwrap();
    let chest = Slots::new(vec![slot(None, 0, false, 64)]);
    let mut cargo = Cargo::default();
    cargo.inv_add(&host, &used.to_stack(1).unwrap());
    cargo.inv_add(&host, &iron.to_stack(1).unwrap());
    cargo.stowed_ranged = Some(used.clone());
    assert_eq!(put_into(&mut host, &chest, &mut cargo, "minecraft:iron_ingot", 1, false), 1);
    assert_eq!((cargo.inv_count(&used), cargo.inv_count(&iron)), (1, 0));
    assert_eq!(put_into(&mut host, &chest, &mut cargo, "minecraft:iron_ingot", 1, false), 0, "the chest slot now holds the plain one");
}

#[test]
fn a_machine_rows_slots_are_the_only_ones_loaded_and_emptied() {
    let (mut host, iron, _) = fixture();
    let machine = Slots::new(vec![
        slot(Some(&iron), 3, false, 64),
        slot(None, 0, false, 64),
        slot(None, 0, false, 64),
    ]);
    let listed = Listed { inner: &machine, listed: &[2, 7] };
    let mut cargo = Cargo::default();
    cargo.inv_add(&host, &iron.to_stack(5).unwrap());
    assert_eq!(put_into(&mut host, &listed, &mut cargo, "minecraft:iron_ingot", 5, false), 5);
    assert_eq!([0, 1, 2].map(|i| machine.count(i)), [3, 0, 5]);
    let got = take_from(&mut host, &listed, &mut cargo, "minecraft:iron_ingot", 64, false, false, false);
    assert_eq!(got, 5);
    assert_eq!([0, 1, 2].map(|i| machine.count(i)), [3, 0, 0]);
}

#[test]
fn a_slot_the_block_lacks_is_told_once() {
    let mut told = std::collections::HashSet::new();
    assert_eq!(new_bad_slots(&mut told, "test:kiln", &[0, 3, 7], 3), [3, 7]);
    assert_eq!(new_bad_slots(&mut told, "test:kiln", &[0, 3, 7], 3), [] as [u32; 0]);
    assert_eq!(new_bad_slots(&mut told, "test:oven", &[3], 3), [3]);
}

#[test]
fn a_row_listing_a_slot_the_block_lacks_is_not_read() {
    let (mut host, ..) = fixture();
    let machine = Slots::new(vec![slot(None, 0, false, 64), slot(None, 0, false, 64)]);
    assert!(Listed::whole(&mut host, &machine, &[0, 1]).is_some());
    assert!(Listed::whole(&mut host, &machine, &[0, 2]).is_none());
}
