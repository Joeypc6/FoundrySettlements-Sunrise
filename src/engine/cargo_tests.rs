use super::Cargo;
use mod_api::prelude::ItemsHost;
use mod_api::testing::FakeHost;
use mod_api::*;

fn fixture() -> (FakeHost, ItemResource, ItemResource) {
    let mut host = FakeHost::new();
    let ids: Vec<_> = ["minecraft:stone", "minecraft:diamond_sword"]
        .iter().map(|id| Identifier::parse(id).unwrap()).collect();
    host.registries.resolve_items(ids.clone()).unwrap();
    host.registries.item_component("minecraft:diamond_sword", "minecraft:max_stack_size", Tag::Int(1));
    let stone = ItemResource::of(&ItemStack::of(host.item_key(&ids[0]).unwrap()));
    let sword = ItemResource::of(&ItemStack::of(host.item_key(&ids[1]).unwrap()));
    (host, stone, sword)
}

fn patched(host: &FakeHost, resource: &ItemResource, component: &str, value: Tag) -> ItemResource {
    resource.with_component(host, &ComponentId::new(component).unwrap(), value).unwrap()
}

#[test]
fn effective_limits_use_defaults_and_stack_overrides() {
    let (host, stone, sword) = fixture();
    let small = patched(&host, &stone, "minecraft:max_stack_size", Tag::Int(16));
    let large = patched(&host, &stone, "minecraft:max_stack_size", Tag::Int(128));
    let cargo = Cargo::default();
    assert_eq!(cargo.inv_free(&host, &stone), 15 * 64);
    assert_eq!(cargo.inv_free(&host, &sword), 15);
    assert_eq!(cargo.inv_free(&host, &small), 15 * 16);
    assert_eq!(cargo.inv_free(&host, &large), 15 * 128);
}

#[test]
fn additions_separate_named_items_and_respect_capacity() {
    let (host, stone, sword) = fixture();
    let named = patched(&host, &stone, "minecraft:custom_name", Tag::String("Named".into()));
    let mut cargo = Cargo::default();
    assert_eq!(cargo.inv_add(&host, &stone.to_stack(60).unwrap()), 60);
    assert_eq!(cargo.inv_add(&host, &named.to_stack(3).unwrap()), 3);
    assert_eq!(cargo.inv_add(&host, &sword.to_stack(2).unwrap()), 2);
    assert_eq!(cargo.inv_count(&stone), 60);
    assert_eq!(cargo.inv_count(&named), 3);
    assert_eq!(cargo.inv_count(&sword), 2);
    assert_eq!(cargo.stacks.iter().filter(|s| sword.matches(s)).count(), 2);
    assert_eq!(cargo.inv_free(&host, &stone), 4 + 11 * 64);
    assert_eq!(cargo.inv_add(&host, &stone.to_stack(1000).unwrap()), 4 + 11 * 64);
    assert_eq!(cargo.inv_free(&host, &stone), 0);
    assert_eq!(cargo.inv_add(&host, &stone.to_stack(1).unwrap()), 0);
    assert_eq!(cargo.inv_count(&named), 3);
}

#[test]
fn legacy_migration_preserves_components_overflow_and_totals() {
    let (host, stone, _) = fixture();
    let named = patched(&host, &stone, "minecraft:custom_name", Tag::String("Named".into()));
    let mut cargo = Cargo::default();
    cargo.migrate_stack(&host, stone.to_stack(1000).unwrap());
    cargo.migrate_stack(&host, named.to_stack(80).unwrap());
    cargo.migrate_stack(&host, stone.to_stack(100).unwrap());
    assert_eq!(cargo.inv_count(&stone), 1100);
    assert_eq!(cargo.inv_count(&named), 80);
    assert!(cargo.inv_overflow().iter().any(|s| named.matches(s)));
    assert!(cargo.inv_overflow().iter().any(|s| stone.matches(s)));
    assert!(cargo.stacks.iter().all(|s| s.count() <= 64));
    assert_eq!(cargo.inv_take(&named, 80), 80);
    assert_eq!(cargo.inv_count(&stone), 1100);
    assert_eq!(cargo.inv_count(&named), 0);
}

#[test]
fn a_put_aside_bow_that_left_the_pack_is_forgotten() {
    let (host, _, sword) = fixture();
    let used = patched(&host, &sword, "minecraft:damage", Tag::Int(5));
    let mut cargo = Cargo::default();
    cargo.stowed_ranged = Some(used.clone());
    cargo.inv_add(&host, &sword.to_stack(1).unwrap());
    assert!(cargo.stowed_bow().is_none() && cargo.stowed_ranged.is_none());
    cargo.stowed_ranged = Some(used.clone());
    cargo.inv_add(&host, &used.to_stack(1).unwrap());
    assert!(cargo.stowed_bow().is_some() && cargo.stowed_ranged.is_some());
}
