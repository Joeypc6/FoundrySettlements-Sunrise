//! KIDNAP K10: engine side of `foundry_settlements:turned_raider` — spawning with colonist name,
//! faction-coloured gear, body-scaled stats, raider AI, and colonist look/body_look rendering.

use super::citizens::{self, Look};
use super::raiders;
use crate::core::camp::Camp;
use crate::core::raiders::{Loadout, kind_of};
use crate::core::raids::Role;
use crate::core::recreation::Pose;
use crate::core::turned::{self, TurnedSpawn};
use mod_api::*;
use std::collections::BTreeSet;

/// Spawns a turned captive as `foundry_settlements:turned_raider` with their name always shown,
/// body-scaled stats, culture/tier loadout (with faction-coloured leather tunic when chest is
/// unarmoured), raider AI goals, and `RAID_TAG`.
pub fn spawn(host: &mut dyn ServerHost, level: LevelRef, turned: &TurnedSpawn) -> Option<u128> {
    spawn_entity(host, level, turned, super::raid_world::RAID_TAG, None)
}

/// Spawns a betrayed sleeper as `foundry_settlements:turned_raider` keeping their colonist gear.
pub fn spawn_betrayed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    turned: &TurnedSpawn,
    keep_from: Option<EntityRef>,
) -> Option<u128> {
    spawn_entity(host, level, turned, super::rumour_world::BETRAYED_TAG, keep_from)
}

fn spawn_entity(
    host: &mut dyn ServerHost,
    level: LevelRef,
    turned: &TurnedSpawn,
    tag: &str,
    keep_from: Option<EntityRef>,
) -> Option<u128> {
    let kept = keep_from.and_then(|src| host.living(src)).map(|living| {
        [
            EquipmentSlot::MainHand,
            EquipmentSlot::OffHand,
            EquipmentSlot::Head,
            EquipmentSlot::Chest,
            EquipmentSlot::Legs,
            EquipmentSlot::Feet,
        ]
        .map(|slot| (slot, living.with_equipment(&*host, slot, |v| v.project()).flatten()))
    });
    let entity = level.spawn_mob(host, turned::ENTITY, turned.at, SpawnReason::Event)?;
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_persistence_required(host);
    }
    let _ = entity.add_tag(host, tag);
    let _ = entity.set_custom_name(host, Some(Text::literal(turned.name.clone())));
    let _ = entity.set_custom_name_visible(host, true);
    equip(host, entity, turned);
    if let (Some(living), Some(kept)) = (host.living(entity), kept) {
        for (slot, stack) in kept {
            if let Some(stack) = stack {
                let _ = living.set_equipment(host, slot, Some(stack));
            }
        }
    }
    raiders::behave(host, entity, turned::ENTITY);
    entity.uuid(host)
}

fn equip(host: &mut dyn ServerHost, entity: EntityRef, turned: &TurnedSpawn) {
    let Some(living) = host.living(entity) else { return };
    let stats = turned::stats(turned.culture, turned.level, turned.diff_mod, turned.ranged, turned.moving, turned.manipulation);
    for (attribute, value) in [
        ("minecraft:max_health", stats.health),
        ("minecraft:armor", stats.armour),
        ("minecraft:attack_damage", stats.damage),
        ("minecraft:movement_speed", stats.speed),
        ("minecraft:follow_range", stats.follow_range),
    ] {
        if !living.set_attribute_base(host, attribute, value) {
            log::warn!("foundry: {} has no {attribute}", turned::ENTITY);
        }
    }
    let _ = living.set_health(host, stats.health as f32);
    let role = if turned.ranged { Role::Archer } else { Role::Melee };
    let base_kind = kind_of(turned.culture, role);
    let second = (turned.at[0].floor() as i64 ^ turned.at[2].floor() as i64) & 1 == 1;
    let Loadout { hand, armour } = crate::core::raiders::loadout(base_kind, turned.tier, second);
    let held = hand.and_then(|h| raiders::hand_stack(&*host, h));
    let mut pieces = armour.map(|p| p.and_then(|p| raiders::armour_stack(&*host, p)));
    // Faction colour: dyed leather tunic when the tier loadout leaves the chest open.
    if pieces[1].is_none() {
        pieces[1] = dyed_tunic(&*host, turned::faction_rgb(turned.faction));
    }
    let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
    for (slot, stack) in std::iter::once((EquipmentSlot::MainHand, held)).chain(slots.into_iter().zip(pieces)) {
        if let Err(e) = living.set_equipment(host, slot, stack) {
            log::warn!("foundry: {} could not wear {slot:?}: {e:?}", turned::ENTITY);
        }
    }
    if let Some(key) = host.effect_key("minecraft:resistance") {
        let _ = living.add_effect(host, &ActiveEffect::new(key, crate::core::raiders::SPAWN_PROTECTION, 4, false, false, false));
    }
}

fn dyed_tunic(host: &dyn Host, rgb: u32) -> Option<ItemStack> {
    let stack = raiders::stack(host, "minecraft:leather_chestplate")?;
    Some(raiders::with(host, stack, "minecraft:dyed_color", Tag::Int(rgb as i32)))
}

/// Appends citizen-style `Look` entries for active and downed turned raiders in `camp` so
/// `citizens::CitizenLayer` draws them with their saved `look`, `body_look` (missing limbs and
/// prosthetics), held weapon, and faction-coloured armour.
pub fn looks(host: &dyn ServerHost, level: LevelRef, camp: &Camp, out: &mut Vec<Look>) {
    let mut seen = BTreeSet::new();
    let active_iter = camp
        .raids
        .active
        .iter()
        .flat_map(|r| r.points.iter())
        .flat_map(|p| p.members.iter())
        .filter_map(|m| Some((m.uuid, m.turned_record?)));
    let downed_iter = camp
        .raid_ai
        .fates
        .downed
        .iter()
        .filter_map(|d| Some((d.uuid, d.turned_record?)));
    let betrayed_iter = camp.kidnapped.iter().filter_map(|r| match r.state {
        crate::core::kidnap::CaptiveState::Betrayed { entity } => Some((entity, r.info.record_id)),
        _ => None,
    });
    for (uuid, rec_id) in active_iter.chain(downed_iter).chain(betrayed_iter) {
        if !seen.insert(uuid) {
            continue;
        }
        let Some(rec) = camp.kidnapped.iter().find(|r| r.info.record_id == rec_id) else { continue };
        let Some(e) = level.entity_by_uuid(host, EntityUuid(uuid)) else { continue };
        let living = host.living(e);
        let armour = living.map(|l| citizens::worn(host, l)).unwrap_or_default();
        let hand = living
            .and_then(|l| l.with_equipment(host, EquipmentSlot::MainHand, |v| v.project()).flatten())
            .and_then(|st| st.item().id(host).map(str::to_owned))
            .unwrap_or_default();
        let (female, variant, suffix) = citizens::look_traits(&rec.info.name, rec.look);
        let pose = if camp.raid_ai.fates.is_down(uuid) { Pose::Lie as u8 } else { 0 };
        out.push(Look {
            id: e.id().get(),
            job: "none".to_owned(),
            female,
            variant,
            suffix,
            hand,
            main_stack: None,
            off_stack: None,
            head_stack: None,
            armour,
            working: false,
            meta: Vec::new(),
            pose,
            act: 0,
            action: 0,
            action_ticks: 0,
            outfit: citizens::job_outfit(&rec.colonist.apparel),
            brk: 0,
            garments: citizens::worn_garments(rec.colonist.apparel.worn()),
            limbs: citizens::limbs_of(&rec.colonist.body),
            limp: citizens::encode_limp(&rec.colonist.body),
            wounds: super::wound_wire::of_person(super::wound_wire::encode_body(&rec.colonist.body), rec.colonist.uuid),
            bleed: super::citizens::encode_bleed(&rec.colonist.body),
            bed: 0,
            mark: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_raider_data_files_match_template_and_loot_table() {
        let entity_path = format!("{}/data/foundry_settlements/sunrise/entity_type/turned_raider.json", env!("CARGO_MANIFEST_DIR"));
        let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&entity_path).unwrap()).unwrap();
        assert_eq!(file["template"], "minecraft:skeleton");
        assert_eq!(file["allowed_in_peaceful"], false);
        assert!(file.get("attributes").is_none());
        let loot_path = format!("{}/data/foundry_settlements/loot_table/entities/turned_raider.json", env!("CARGO_MANIFEST_DIR"));
        assert!(std::path::Path::new(&loot_path).is_file(), "{loot_path}");
    }
}
