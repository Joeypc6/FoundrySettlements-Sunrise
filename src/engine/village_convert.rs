//! VILLAGES V2/V3: conversion of existing/commanded villagers and traders into strays, stray interaction, and colonist lightning protection.

use super::state;
use crate::core::strays::Stray;
use crate::core::village_convert as core;
use crate::tr;
use mod_api::*;

fn villager_data(nbt: &Compound) -> (Option<String>, Option<u32>) {
    let Some(Tag::Compound(vd)) = nbt.get(&JavaString::from("VillagerData")) else {
        return (None, None);
    };
    let profession = match vd.get(&JavaString::from("profession")) {
        Some(Tag::String(s)) => s.to_string().ok(),
        _ => None,
    };
    let level = match vd.get(&JavaString::from("level")) {
        Some(Tag::Int(n)) => u32::try_from(*n).ok(),
        Some(Tag::Short(n)) => u32::try_from(*n).ok(),
        Some(Tag::Byte(n)) => u32::try_from(*n).ok(),
        _ => None,
    };
    (profession, level)
}

fn inventory_compounds(nbt: &Compound) -> Vec<&Compound> {
    let Some(Tag::List(list)) = nbt.get(&JavaString::from("Inventory")) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => Some(c),
            _ => None,
        })
        .collect()
}

fn record_stray(stray: Stray) -> bool {
    state::with_state(|s| {
        s.strays.push(stray);
        s.dirty = true;
        !s.villages_converted
    })
}

pub(super) fn stray_name(uuid: u128) -> Option<String> {
    state::try_with_state(|s| s.strays.iter().find(|st| st.uuid == uuid).map(|st| st.name.clone())).flatten()
}

// V3: swaps a villager or wandering trader for a persistent colonist and records a Stray.
pub fn convert(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, entity: EntityRef, uuid: u128, kind: &str) {
    let Some(pos) = entity.position(&*host) else { return };
    let custom_name = matches!(entity.custom_name(&*host), Ok(Some(_))).then(|| entity.name(&*host)).flatten();
    let nbt = entity.nbt(host);
    let (profession, v_level) = nbt.as_ref().map(villager_data).unwrap_or((None, None));
    let Some(plan) = core::plan(kind, uuid, custom_name.as_deref(), profession.as_deref(), v_level) else { return };
    let inventory: Vec<ItemStack> = nbt
        .as_ref()
        .map(inventory_compounds)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| ItemStack::from_nbt(&*host, c))
        .filter(|s| s.count() > 0)
        .collect();

    let Some(new_entity) = level.spawn_mob(host, super::COLONIST, pos, SpawnReason::Event) else {
        log::warn!("Foundry Settlements: could not spawn colonist to replace {kind}");
        return;
    };
    let Some(new_uuid) = new_entity.uuid(host) else {
        let _ = new_entity.discard(host);
        return;
    };
    super::colonist_joined(host, new_entity);
    let _ = new_entity.set_custom_name(host, Some(Text::literal(plan.name.clone())));

    for stack in inventory {
        let _ = level.spawn_item(host, pos[0], pos[1] + 0.5, pos[2], stack, 10);
    }
    if !entity.discard(host) {
        log::warn!("Foundry Settlements: old {kind} could not be discarded after conversion");
    }

    let needs_notice = record_stray(Stray {
        uuid: new_uuid,
        name: plan.name,
        what: plan.what,
        dimension: dimension.to_owned(),
        named: core::given_name(custom_name.as_deref()).is_some(),
    });
    if needs_notice {
        let mut told = false;
        for p in host.players().server_players() {
            if p.permission_level(&*host).unwrap_or(0) >= 2 {
                let _ = p.tell(
                    host,
                    tr!(
                        "message.foundry_settlements.villagers_converted",
                        "Vanilla villagers become Foundry people; their trades are gone and they stay converted. To stop converting more: /foundry config villages.vanilla true"
                    ),
                );
                told = true;
            }
        }
        if told {
            state::with_state(|s| {
                s.villages_converted = true;
                s.dirty = true;
            });
        }
    }
}

// V3/216: cancels colonist -> witch and colonist -> zombie_villager conversions in every mode.
pub fn conversion(kind: &str, outcome: &str) -> Flow {
    if core::cancel_conversion(kind, outcome) { Flow::Cancel } else { Flow::Continue }
}

// V3: right-clicking a stray colonist tells the player they have no home (uses try_with_state).
pub fn interact(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(id)?;
    let uuid = entity.uuid(host)?;
    let name = stray_name(uuid)?;
    if let Some(player) = host.players().acting_player() {
        let _ = player.tell(host, tr!("message.foundry_settlements.stray_homeless", "%s has no home. Found a colony here and they will join it.", name));
    }
    Some(InteractionResult::Success)
}

// V3: clears any per-world state on server stop.
pub fn reset() {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Work;
    use crate::core::strays::StrayKind;

    #[test]
    fn villager_data_reads_profession_and_level_from_nbt() {
        let mut nbt = Compound::new();
        assert_eq!(villager_data(&nbt), (None, None));
        let mut vd = Compound::new();
        vd.insert(JavaString::from("profession"), Tag::String(JavaString::from("minecraft:librarian")));
        vd.insert(JavaString::from("level"), Tag::Int(3));
        nbt.insert(JavaString::from("VillagerData"), Tag::Compound(vd));
        assert_eq!(villager_data(&nbt), (Some("minecraft:librarian".into()), Some(3)));
    }

    #[test]
    fn inventory_compounds_extracts_all_item_entries_from_nbt() {
        let mut nbt = Compound::new();
        assert!(inventory_compounds(&nbt).is_empty());
        let mut bread = Compound::new();
        bread.insert(JavaString::from("id"), Tag::String(JavaString::from("minecraft:bread")));
        bread.insert(JavaString::from("count"), Tag::Int(4));
        let mut wheat = Compound::new();
        wheat.insert(JavaString::from("id"), Tag::String(JavaString::from("minecraft:wheat")));
        wheat.insert(JavaString::from("count"), Tag::Int(8));
        nbt.insert(JavaString::from("Inventory"), Tag::List(vec![Tag::Compound(bread), Tag::Compound(wheat)]));
        assert_eq!(inventory_compounds(&nbt).len(), 2);
    }

    #[test]
    fn conversion_cancels_colonist_to_witch_and_zombie_villager_and_allows_others() {
        assert!(matches!(conversion(super::super::COLONIST, "minecraft:witch"), Flow::Cancel));
        assert!(matches!(conversion(super::super::COLONIST, "minecraft:zombie_villager"), Flow::Cancel));
        assert!(matches!(conversion("minecraft:villager", "minecraft:witch"), Flow::Continue));
        assert!(matches!(conversion("minecraft:villager", "minecraft:zombie_villager"), Flow::Continue));
    }

    #[test]
    fn stray_name_finds_recorded_stray_and_skips_when_state_is_held() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        state::reset();
        let needs_notice = record_stray(Stray {
            uuid: 0xC0FFEE,
            name: "Bob".into(),
            what: StrayKind::Settler { skill: Work::Research, level: 6 },
            dimension: "minecraft:overworld".into(),
            named: false,
        });
        assert!(needs_notice);
        assert_eq!(stray_name(0xC0FFEE), Some("Bob".into()));
        assert_eq!(stray_name(0xDEAD), None);
        state::with_state(|s| {
            assert!(s.dirty);
            assert_eq!(stray_name(0xC0FFEE), None, "held state never relocks");
        });
        state::reset();
    }
}
