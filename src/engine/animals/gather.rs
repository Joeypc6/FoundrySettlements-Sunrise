//! Taking products from animals (spec 1.2, 5.3). H2.

use crate::core::animals::data::ProductType;
use crate::core::animals::gather as core_gather;
use crate::core::{ColonistId, Reason};
use crate::engine::world::SunriseWorld;
use crate::engine::state::Cargo;
use crate::tr;
use mod_api::*;

fn reusable_tool(item: &str) -> bool {
    item == "minecraft:brush"
}

/// Whether the entity's saved state says its coat is off (`Sheared`, as a sheep saves it).
pub(crate) fn is_shorn(nbt: &Compound) -> bool {
    matches!(nbt.get(&JavaString::from("Sheared")), Some(Tag::Byte(b)) if *b != 0)
}

#[cfg(test)]
mod shorn_tests {
    use super::*;

    #[test]
    fn only_a_set_sheared_flag_reads_as_shorn() {
        let mut nbt = Compound::new();
        assert!(!is_shorn(&nbt));
        nbt.insert(JavaString::from("Sheared"), Tag::Byte(0));
        assert!(!is_shorn(&nbt));
        nbt.insert(JavaString::from("Sheared"), Tag::Byte(1));
        assert!(is_shorn(&nbt));
    }
}

fn game_time(host: &dyn Host) -> u64 {
    host.level(crate::engine::DIMENSION)
        .and_then(|l| l.game_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

fn make_stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    if item_id.is_empty() || count == 0 {
        return None;
    }
    let id = Identifier::parse(item_id).ok()?;
    let key = host.item_key(&id)?;
    ItemStack::new(key, count)
}

fn stage_products(host: &dyn Host, cargo: Option<&Cargo>, tool: &str, products: &[ItemStack]) -> Result<Cargo, Reason> {
    let mut staged = Cargo { stacks: cargo.map(|c| c.stacks.clone()).unwrap_or_default(), ..Default::default() };
    if !tool.is_empty() {
        staged.take_one(host, tool).ok_or_else(|| Reason::WaitingFor(tool.to_owned()))?;
    }
    for stack in products {
        if staged.inv_add(host, stack) != stack.count() {
            return Err(Reason::NoStorageSpace);
        }
    }
    Ok(staged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    #[test]
    fn products_are_staged_together_and_reuse_the_tool_slot() {
        let mut host = FakeHost::new();
        let stone_id = Identifier::parse("minecraft:stone").unwrap();
        let bucket_id = Identifier::parse("minecraft:bucket").unwrap();
        let milk_id = Identifier::parse("minecraft:milk_bucket").unwrap();
        host.registries.resolve_items(vec![stone_id.clone(), bucket_id.clone(), milk_id.clone()]).unwrap();
        host.registries.item_component("minecraft:bucket", "minecraft:max_stack_size", Tag::Int(1));
        host.registries.item_component("minecraft:milk_bucket", "minecraft:max_stack_size", Tag::Int(1));
        let stone = ItemResource::of(&ItemStack::of(host.item_key(&stone_id).unwrap()));
        let bucket = ItemResource::of(&ItemStack::of(host.item_key(&bucket_id).unwrap()));
        let milk = ItemResource::of(&ItemStack::of(host.item_key(&milk_id).unwrap()));
        let mut cargo = Cargo::default();
        assert_eq!(cargo.inv_add(&host, &stone.to_stack(896).unwrap()), 896);
        assert_eq!(cargo.inv_add(&host, &bucket.to_stack(1).unwrap()), 1);
        let products = [milk.to_stack(1).unwrap(), stone.to_stack(1).unwrap()];
        assert!(matches!(stage_products(&host, Some(&cargo), "minecraft:bucket", &products), Err(Reason::NoStorageSpace)));
        assert_eq!(cargo.inv_count(&bucket), 1);
        assert_eq!(cargo.inv_count(&milk), 0);
        assert_eq!(cargo.inv_count(&stone), 896);
        let staged = stage_products(&host, Some(&cargo), "minecraft:bucket", &products[..1]).unwrap();
        assert_eq!(staged.inv_count(&bucket), 0);
        assert_eq!(staged.inv_count(&milk), 1);
        assert_eq!(cargo.inv_count(&bucket), 1);
    }
}

fn give_or_drop(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, at: [f64; 3], item_id: &str, count: u32) {
    let Some(stack) = make_stack(&*host, item_id, count) else {
        return;
    };
    match player.give_stack(host, stack) {
        Ok(Some(rem)) => {
            let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], rem, 10);
        }
        Ok(None) => {}
        Err(_) => {
            if let Some(s) = make_stack(&*host, item_id, count) {
                let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], s, 10);
            }
        }
    }
}

/// Colonist gathers product `product_idx` from `animal` using `item` ("" for empty hand) (spec 5.3). H2.
pub fn gather(w: &mut SunriseWorld<'_, '_>, c: ColonistId, animal: EntityRef, product_idx: u8, item: &str) -> Result<(), Reason> {
    let colonist_uuid = *w.uuids.get(&c).ok_or(Reason::Unloaded)?;
    let now = w.time;
    let settings = super::tame::snapshot_settings();
    let skill = super::tame::colonist_skill(colonist_uuid);
    let host = &mut **w.host.get_mut();

    if animal.is_alive(&*host) != Some(true) {
        return Err(Reason::Unloaded);
    }
    let flags = super::tame::live_flags(&*host, animal);
    if flags.corpse || flags.downed || flags.baby || !flags.tamed {
        return Err(Reason::Refused("cannot gather from animal".into()));
    }
    let kind = animal
        .kind(&*host)
        .and_then(|k| k.id(&*host))
        .map(|n| n.as_str().to_owned())
        .ok_or_else(|| Reason::Refused("unknown animal".into()))?;
    let def = super::def(&*host, &kind).ok_or_else(|| Reason::Refused("no animal data".into()))?;
    let idx = usize::from(product_idx);
    let product = def
        .products()
        .get(idx)
        .cloned()
        .ok_or_else(|| Reason::Refused("no such product".into()))?;
    if !matches!(product.kind, ProductType::Interact | ProductType::Timed) {
        return Err(Reason::Refused("product not gatherable".into()));
    }

    let mut data = super::read(host, animal).unwrap_or_default();
    if !core_gather::is_due(idx, &product, &data, &def, flags.baby, settings.hunger, now) {
        return Err(Reason::Refused("product not ready".into()));
    }

    let need_tool = match product.kind {
        ProductType::Interact => product.tool.as_deref().unwrap_or(""),
        ProductType::Timed => "",
        ProductType::Shear | ProductType::Lays => "",
    };
    if !need_tool.is_empty() && item != need_tool {
        return Err(Reason::Refused("wrong gather tool".into()));
    }

    let roll = super::tame::next_roll(now ^ u64::from(animal.id().get()) ^ (u64::from(product_idx) << 32));
    let wasted = core_gather::is_wasted(skill, roll);

    let staged = if wasted {
        None
    } else {
        let mut products = Vec::new();
        products.push(make_stack(&*host, &product.result, product.count)
            .ok_or_else(|| Reason::Refused("invalid animal product".into()))?);
        for extra in &product.extra {
            products.push(make_stack(&*host, &extra.item, extra.count)
                .ok_or_else(|| Reason::Refused("invalid animal product".into()))?);
        }
        let mut staged = Cargo { stacks: w.cargo.get(&colonist_uuid).map(|c| c.stacks.clone()).unwrap_or_default(), ..Default::default() };
        if reusable_tool(need_tool) {
            let brush = staged.take_one(&*host, need_tool).ok_or_else(|| Reason::WaitingFor(need_tool.to_owned()))?;
            let worn = brush.hurt_and_break(host, w.level, 1, None)
                .map_err(|_| Reason::Refused("brush wear failed".into()))?;
            if let Some(worn) = worn {
                if staged.inv_add(&*host, &worn) != worn.count() {
                    return Err(Reason::NoStorageSpace);
                }
            }
        }
        Some(stage_products(&*host, Some(&staged), if reusable_tool(need_tool) { "" } else { need_tool }, &products)?)
    };

    let next_due = core_gather::next_due_at(now, &product, &data, &def, flags.baby, settings.hunger);
    if data.next_product.len() <= idx {
        data.next_product.resize(idx + 1, 0);
    }
    data.next_product[idx] = next_due;
    if !super::write(host, animal, &data) {
        return Err(Reason::Refused("could not save animal product cooldown".into()));
    }
    if let Some(staged) = staged {
        w.cargo.entry(colonist_uuid).or_default().stacks = staged.stacks;
    }
    Ok(())
}

/// Milking or shearing a starving colony animal: nothing, in either hand, sneaking too (vanilla would still give).
fn refuse_starving(host: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    let settings = super::tame::snapshot_settings();
    if !settings.animals || !settings.hunger {
        return None;
    }
    let held = event.stack?.item().id(&*host)?.to_owned();
    let entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let def = super::def(&*host, event.kind)?;
    let takes = def.products().iter().any(|p| {
        matches!(p.kind, ProductType::Interact | ProductType::Shear) && p.tool.as_deref() == Some(held.as_str())
    });
    if !takes {
        return None;
    }
    let data = super::read(host, entity)?;
    let flags = super::tame::live_flags(&*host, entity);
    if flags.downed || flags.corpse || !crate::core::animals::hunger::gives_nothing(&data, &def, flags.baby) {
        return None;
    }
    let player = host.players().acting_player()?;
    let _ = player.tell(host, tr!("message.foundry_settlements.animal_starving", "A starving animal gives nothing."));
    // The client has already filled the bucket or worn the shears.
    crate::engine::resync::refused(player.uuid());
    Some(InteractionResult::Fail)
}

/// Player right-click on a tamed animal to take a due `interact` product (e.g. milk, stew, empty-hand sac) (spec 1.2, 5.3, 9B). H2.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if let Some(refused) = refuse_starving(host, event) {
        return Some(refused);
    }
    if event.hand != Hand::Main {
        return None;
    }
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    let settings = super::tame::snapshot_settings();
    if !settings.animals {
        return None;
    }
    let id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(id)?;
    let flags = super::tame::live_flags(&*host, entity);
    if !flags.tamed || flags.downed || flags.corpse || flags.baby {
        return None;
    }
    let player = host.players().acting_player()?;
    let player_entity = player.body(&*host)?.entity();
    let sneaking = player_entity.is_shift_key_down(&*host) == Some(true) || player_entity.is_crouching(&*host) == Some(true);
    if sneaking {
        return None;
    }
    let kind = entity.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned())?;
    let def = super::def(&*host, &kind)?;
    if def.products().is_empty() {
        return None;
    }
    let held_id = event.stack.and_then(|s| s.item().id(&*host).map(str::to_owned));
    let now = game_time(&*host);
    let mut data = super::read(host, entity).unwrap_or_default();

    let (idx, product) = def.products().iter().enumerate().find(|(idx, p)| {
        if p.kind != ProductType::Interact {
            return false;
        }
        let tool_matches = match p.tool.as_deref().filter(|t| !t.is_empty()) {
            Some(tool) => held_id.as_deref() == Some(tool),
            None => held_id.is_none(),
        };
        tool_matches && core_gather::is_due(*idx, p, &data, &def, flags.baby, settings.hunger, now)
    })?;
    let product = product.clone();

    if product.tool.as_deref().is_some_and(|t| !t.is_empty()) && player.game_mode(&*host) != Some(GameMode::Creative) {
        if let (Some(living), Some(stack)) = (host.living(player_entity), event.stack) {
            if product.tool.as_deref().is_some_and(reusable_tool) {
                let level = host.level(crate::engine::DIMENSION)?;
                let worn = stack.hurt_and_break(host, level, 1, Some(player)).ok()?;
                if living.set_hand_item(host, event.hand, worn) != Ok(true) {
                    return None;
                }
            } else {
                let _ = living.set_hand_item(host, event.hand, stack.clone().shrink(1));
            }
        }
    }

    let level = host.level(crate::engine::DIMENSION)?;
    let at = entity.position(&*host).unwrap_or([0.0, 64.0, 0.0]);
    give_or_drop(host, level, player, at, &product.result, product.count);
    for extra in &product.extra {
        give_or_drop(host, level, player, at, &extra.item, extra.count);
    }

    let next_due = core_gather::next_due_at(now, &product, &data, &def, flags.baby, settings.hunger);
    if data.next_product.len() <= idx {
        data.next_product.resize(idx + 1, 0);
    }
    data.next_product[idx] = next_due;
    let _ = super::write(host, entity, &data);
    Some(InteractionResult::Success)
}

/// `/foundry animal product`: resets all product clocks on `animal` so they are due immediately. H2.
pub fn force_product(host: &mut dyn ServerHost, animal: EntityRef) -> bool {
    let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else {
        return false;
    };
    let Some(def) = super::def(&*host, &kind) else {
        return false;
    };
    let count = def.products().len();
    if count == 0 {
        return false;
    }
    let mut data = super::read(host, animal).unwrap_or_default();
    data.next_product.clear();
    data.next_product.resize(count, 0);
    super::write(host, animal, &data)
}

/// Probe for `reentry_tests`: confirms gather hooks only touch `table` and `tame` snapshot, never `with_state`.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::table::get(id);
    let _ = super::tame::snapshot_settings();
    let _ = super::tame::colonist_skill(u128::from(id));
}

#[cfg(test)]
mod brush_tests {
    #[test]
    fn brushing_preserves_the_tool_but_other_inputs_are_consumed() {
        assert!(super::reusable_tool("minecraft:brush"));
        assert!(!super::reusable_tool("minecraft:bucket"));
        assert!(!super::reusable_tool("minecraft:bowl"));
    }
}
