//! A sculpture keeps its material from stack to placed block (its `material` slot) and back to the drop.

use super::sculpture_stack::{material_stack, name_material_stack, resource_material};
use crate::core::sculpture::Size;
use crate::core::sculpture_materials::{self, SculptureMaterial};
use mod_api::*;

const SLOT: &str = "material";

/// The material a slot stands for; `None` when materials past the last slot share it.
fn material_at(list: &[SculptureMaterial], slot: usize) -> Option<&SculptureMaterial> {
    let mut found = list.iter().filter(|m| m.slot == slot);
    found.next().filter(|_| found.next().is_none())
}

fn keep_on_drops(
    host: &dyn Host,
    block: &str,
    material_id: &str,
    drops: &mut [ItemStack],
    mut name: impl FnMut(&mut ItemStack),
) -> bool {
    let mut changed = false;
    for drop in drops {
        if drop.item().id(host) != Some(block)
            || resource_material(host, &ItemResource::of(drop)) != Ok(None)
        {
            continue;
        }
        let Some(mut tagged) = material_stack(host, drop, material_id) else {
            continue;
        };
        name(&mut tagged);
        *drop = tagged;
        changed = true;
    }
    changed
}

/// The material the placed sculpture `state` was made of; `None` for other blocks and shared slots.
fn placed_material(host: &dyn Host, state: BlockState) -> Option<SculptureMaterial> {
    Size::of_block(state.block().id(host)?)?;
    let slot = host.block_states().metadata().and_then(|metadata| {
        state
            .property(&*metadata, SLOT)
            .ok()
            .flatten()?
            .to_string()
            .parse::<usize>()
            .ok()
    })?;
    material_at(&sculpture_materials::all(), slot).cloned()
}

/// How many times its usual hardness the block `state` has: its sculpture material's, else 1.
pub fn hit_points(host: &dyn Host, state: BlockState) -> f32 {
    sculpture_materials::hit_point_factor(placed_material(host, state).as_ref(), &super::materials::data())
}

/// A player's dig, answered alike on both sides so the client predicts it.
pub fn break_speed(host: HostSide<'_>, event: &mut PlayerBreakSpeedEvent) {
    match host {
        HostSide::Server(host) => {
            let level = host.entity(event.player).and_then(|e| e.level(&*host));
            slow(&*host, level, event);
        }
        HostSide::Client(host) => {
            let level = host.local_player().and_then(|p| p.level(&*host));
            slow(&*host, level, event);
        }
    }
}

fn slow(host: &dyn Host, level: Option<LevelRef>, event: &mut PlayerBreakSpeedEvent) {
    if let Some(state) = level.and_then(|level| level.block_state(host, event.pos)) {
        event.new_speed /= hit_points(host, state);
    }
}

pub fn loot_drops(host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_, '_>) {
    let Some((_, state)) = event.context.block else {
        return;
    };
    let Some(material) = placed_material(&*host, state) else {
        return;
    };
    let Some(block) = state.block().id(&*host).map(str::to_owned) else {
        return;
    };
    for index in 0..event.drops.len() {
        if let Some(mut drop) = event.drops.get(index) {
            if keep_on_drops(
                &*host,
                &block,
                &material.id,
                std::slice::from_mut(&mut drop),
                |tagged| {
                    let _ = name_material_stack(&*host, tagged, &material.id);
                },
            ) {
                let _ = event.drops.set(index, drop);
            }
        }
    }
}

struct SculptureItem;

#[mod_api::sunrise_part]
impl ItemPart for SculptureItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(id) = resource_material(&*host, &ItemResource::of(event.stack))
            .ok()
            .flatten()
        else {
            return;
        };
        let Some(material) = sculpture_materials::resolve(&id) else {
            return;
        };
        let _ = event.level.set_block_property(
            host,
            event.pos,
            SLOT,
            &material.slot.to_string(),
            BlockUpdateFlags::CLIENTS,
        );
    }
}

pub fn register(r: &mut dyn Registrar) {
    for size in Size::ALL {
        let key = r.item_key(size.block());
        r.item_part(key, SculptureItem);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    #[test]
    fn every_shipped_material_survives_its_block_slot() {
        let materials = sculpture_materials::all();
        for material in &materials {
            assert_eq!(
                material_at(&materials, material.slot).map(|m| &m.id),
                Some(&material.id)
            );
        }
        let mut shared = materials.clone();
        shared.push(materials[0].clone());
        assert!(material_at(&shared, materials[0].slot).is_none());
    }

    #[test]
    fn only_the_broken_sculpture_drop_takes_the_material() {
        let mut host = FakeHost::new();
        let sculpture = Identifier::parse("foundry_settlements:sculpture_small").unwrap();
        let other = Identifier::parse("minecraft:stick").unwrap();
        host.registries
            .resolve_items(vec![sculpture.clone(), other.clone()])
            .unwrap();
        let stack = |id| ItemStack::of(host.item_key(id).unwrap());
        let mut drops = vec![stack(&sculpture), stack(&other)];
        // FakeHost cannot encode text, so record what would be named instead.
        let mut named = Vec::new();
        assert!(keep_on_drops(
            &host,
            "foundry_settlements:sculpture_small",
            "granite",
            &mut drops,
            |tagged| named.push(resource_material(&host, &ItemResource::of(tagged))),
        ));
        assert_eq!(named, [Ok(Some("granite".into()))]);
        assert_eq!(
            resource_material(&host, &ItemResource::of(&drops[0])),
            Ok(Some("granite".into()))
        );
        assert_eq!(
            resource_material(&host, &ItemResource::of(&drops[1])),
            Ok(None)
        );
    }
}
