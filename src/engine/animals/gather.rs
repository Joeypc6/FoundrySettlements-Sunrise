//! Taking products from animals (spec 1.2, 5.3). H2.

use crate::core::animals::data::ProductType;
use crate::core::animals::gather as core_gather;
use crate::core::{ColonistId, Reason};
use crate::engine::world::SunriseWorld;
use mod_api::*;

fn reusable_tool(item: &str) -> bool {
    item == "minecraft:brush"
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

    let roll = super::tame::next_roll(now ^ u64::from(animal.id()) ^ (u64::from(product_idx) << 32));
    let wasted = core_gather::is_wasted(skill, roll);

    if !wasted {
        if !need_tool.is_empty() {
            let taken = w
                .cargo
                .get_mut(&colonist_uuid)
                .and_then(|cargo| cargo.take_one(&*host, need_tool));
            let Some(stack) = taken else {
                return Err(Reason::WaitingFor(need_tool.to_owned()));
            };
            if reusable_tool(need_tool) {
                match stack.hurt_and_break(host, w.level, 1, None) {
                    Ok(Some(worn)) => w.cargo.entry(colonist_uuid).or_default().add(worn),
                    Ok(None) => {}
                    Err(_) => {
                        w.cargo.entry(colonist_uuid).or_default().add(stack);
                        return Err(Reason::Refused("brush wear failed".into()));
                    }
                }
            }
        }
        let main_stack = make_stack(&*host, &product.result, product.count);
        let extras: Vec<ItemStack> = product
            .extra
            .iter()
            .filter_map(|e| make_stack(&*host, &e.item, e.count))
            .collect();
        let cargo = w.cargo.entry(colonist_uuid).or_default();
        if let Some(s) = main_stack {
            cargo.add(s);
        }
        for s in extras {
            cargo.add(s);
        }
    }

    let next_due = core_gather::next_due_at(now, &product, &data, &def, flags.baby, settings.hunger);
    if data.next_product.len() <= idx {
        data.next_product.resize(idx + 1, 0);
    }
    data.next_product[idx] = next_due;
    let _ = super::write(host, animal, &data);
    Ok(())
}

/// Player right-click on a tamed animal to take a due `interact` product (e.g. milk, stew, empty-hand sac) (spec 1.2, 5.3, 9B). H2.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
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
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true) || player.entity().is_crouching(&*host) == Some(true);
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
        if let (Some(living), Some(stack)) = (host.living(player.entity()), event.stack) {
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
mod tests {
    #[test]
    fn brushing_preserves_the_tool_but_other_inputs_are_consumed() {
        assert!(super::reusable_tool("minecraft:brush"));
        assert!(!super::reusable_tool("minecraft:bucket"));
        assert!(!super::reusable_tool("minecraft:bowl"));
    }
}
