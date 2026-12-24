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
