use crate::core::body::Body;
use crate::core::hand_use::{working_hands, Requirement};
use mod_api::{AttributeOperation, ComponentId, EquipmentSlot, Host, ItemResource, ItemStack, JavaString, LivingRef, Tag};
use crate::core::attack_speed::{self, Modifier, Operation};
use std::ops::ControlFlow;

const BURN_ATTACK: &str = "foundry_settlements:burn_attack";

fn modifiers_for(component: Option<Tag>, wanted: &str) -> Result<(Vec<Modifier>, bool), ()> {
    let Some(component) = component else { return Ok((Vec::new(), false)) };
    let Tag::List(rows) = component else { return Err(()) };
    let mut result = Vec::new();
    let mut has_burn = false;
    for row in rows {
        let Tag::Compound(row) = row else { return Err(()) };
        let get = |key: &str| row.get(&JavaString::from(key));
        let text = |key: &str| match get(key) { Some(Tag::String(s)) => Some(s.to_string_lossy()), _ => None };
        let attribute = text("type").ok_or(())?;
        if attribute != wanted && attribute.strip_prefix("minecraft:") != Some(wanted) { continue; }
        let slot = text("slot").unwrap_or_else(|| "any".into());
        if !matches!(slot.as_str(), "mainhand" | "hand" | "any") { continue; }
        let id = text("id").ok_or(())?;
        let operation = match text("operation").as_deref() {
            Some("add_value") => Operation::AddValue,
            Some("add_multiplied_base") => Operation::AddMultipliedBase,
            Some("add_multiplied_total") => Operation::AddMultipliedTotal,
            _ => return Err(()),
        };
        let amount = match get("amount") {
            Some(Tag::Double(v)) => f64::from_bits(*v),
            Some(Tag::Float(v)) => f32::from_bits(*v) as f64,
            Some(Tag::Int(v)) => *v as f64,
            Some(Tag::Long(v)) => *v as f64,
            _ => return Err(()),
        };
        if !amount.is_finite() { return Err(()); }
        has_burn |= id == BURN_ATTACK;
        result.push(Modifier { operation, amount });
    }
    Ok((result, has_burn))
}

fn modifiers(component: Option<Tag>) -> Result<(Vec<Modifier>, bool), ()> {
    modifiers_for(component, "attack_speed")
}

fn effective(base: f64, modifiers: &[Modifier]) -> Option<f64> {
    let base = base + modifiers.iter().filter(|m| m.operation == Operation::AddValue).map(|m| m.amount).sum::<f64>();
    let mut result = base + modifiers.iter().filter(|m| m.operation == Operation::AddMultipliedBase).map(|m| base * m.amount).sum::<f64>();
    for modifier in modifiers.iter().filter(|m| m.operation == Operation::AddMultipliedTotal) { result *= 1.0 + modifier.amount; }
    (result.is_finite() && result > 0.0).then_some(result)
}

pub(super) fn registered_melee_rank(host: &dyn Host, stack: &ItemStack) -> Option<u32> {
    let (profile, _) = super::weapon_profiles::resolved_equipment_stats_for_stack(host, stack)?;
    rank_profiled_stack(host, stack, &profile)
}

fn rank_profiled_stack(host: &dyn Host, stack: &ItemStack, profile: &crate::core::weapon_profiles::Profile) -> Option<u32> {
    if !profile.accuracy.is_empty() { return None; }
    let component = ItemResource::of(stack).value(host, &ComponentId::new("minecraft:attribute_modifiers")?);
    let (damage, _) = modifiers_for(component.clone(), "attack_damage").ok()?;
    let (speed, _) = modifiers_for(component, "attack_speed").ok()?;
    if damage.is_empty() || speed.is_empty() { return None; }
    let score = effective(1.0, &damage)? * effective(4.0, &speed)?;
    Some((score * 4.0 / 9.6).round().clamp(1.0, u32::MAX as f64) as u32)
}

/// The damage of one blow with `stack`: its attack damage modifiers on a hand's 1.
pub(super) fn attack_damage(host: &dyn Host, stack: Option<&ItemStack>) -> f32 {
    let component = stack.and_then(|s| ItemResource::of(s).value(host, &ComponentId::new("minecraft:attribute_modifiers")?));
    modifiers_for(component, "attack_damage").ok().and_then(|(m, _)| effective(1.0, &m)).unwrap_or(1.0) as f32
}

/// #238: empty hands, or something that is no weapon (a severed or prosthetic arm): the body's fist strikes.
pub(super) fn is_unarmed(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack else { return true };
    let component = ComponentId::new("minecraft:attribute_modifiers").and_then(|id| ItemResource::of(stack).value(host, &id));
    matches!(modifiers_for(component, "attack_damage"), Ok((rows, _)) if rows.is_empty())
        && super::weapon_profiles::resolved_equipment_stats_for_stack(host, stack).is_none()
}

pub(super) fn melee_pace(host: &dyn Host, living: LivingRef, stack: Option<&ItemStack>) -> Result<u64, ()> {
    let component = stack.and_then(|stack| ItemResource::of(stack).value(host, &ComponentId::new("minecraft:attribute_modifiers").unwrap()));
    let (mut modifiers, has_burn) = modifiers(component)?;
    if !has_burn {
        let mut burn = None;
        living.visit_attribute_modifiers(host, "minecraft:attack_speed", &mut |m| {
            if m.id == BURN_ATTACK {
                burn = Some((m.amount, m.operation));
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        }).map_err(|_| ())?;
        if let Some((amount, operation)) = burn {
            let operation = match operation {
                AttributeOperation::AddValue => Operation::AddValue,
                AttributeOperation::AddMultipliedBase => Operation::AddMultipliedBase,
                AttributeOperation::AddMultipliedTotal => Operation::AddMultipliedTotal,
                _ => return Err(()),
            };
            if !amount.is_finite() { return Err(()); }
            modifiers.push(Modifier { operation, amount });
        }
    }
    Ok(attack_speed::pace(&modifiers))
}

pub(super) fn equipped_melee_stack(host: &dyn Host, living: LivingRef, body: &Body, min_efficiency: f32) -> Result<Option<ItemStack>, ()> {
    melee_stack(body, read_main_hand(host, living)?, min_efficiency)
}

pub(super) fn read_main_hand(host: &dyn Host, living: LivingRef) -> Result<Option<ItemStack>, ()> {
    main_hand_read(host.living(living.entity()).is_some(), living.with_equipment(host, EquipmentSlot::MainHand, |view| view.project()))
}

fn main_hand_read(valid: bool, equipped: Option<Option<ItemStack>>) -> Result<Option<ItemStack>, ()> {
    if !valid { return Err(()); }
    match equipped { None => Ok(None), Some(stack) => stack.map(Some).ok_or(()) }
}

pub(super) fn melee_stack(body: &Body, equipped: Option<ItemStack>, min_efficiency: f32) -> Result<Option<ItemStack>, ()> {
    if working_hands(body, min_efficiency).supports(Requirement::Single) {
        Ok(equipped)
    } else {
        Err(())
    }
}

pub(super) fn shield_hand_available(body: &Body, min_efficiency: f32) -> bool {
    working_hands(body, min_efficiency).supports(Requirement::WeaponAndShield)
}

pub(super) fn returned_melee_stack(original: Option<ItemStack>, result: Result<Option<ItemStack>, ()>) -> Option<ItemStack> {
    result.unwrap_or(original).filter(|stack| stack.count() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Kind, Side, State};
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;
    use mod_api::{ComponentId, Compound, Identifier, ItemResource, JavaString, Tag};

    fn speed_row(id: &str, amount: f64, slot: &str) -> Tag {
        Tag::Compound(Compound::from([
            (JavaString::from("type"), Tag::String(JavaString::from("minecraft:attack_speed"))),
            (JavaString::from("id"), Tag::String(JavaString::from(id))),
            (JavaString::from("amount"), Tag::Double(amount.to_bits())),
            (JavaString::from("operation"), Tag::String(JavaString::from("add_value"))),
            (JavaString::from("slot"), Tag::String(JavaString::from(slot))),
        ]))
    }

    #[test]
    fn arbitrary_profile_uses_registered_item_attributes() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("example:halberd").unwrap();
        assert!(host.item_key(&id).is_none());
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let damage = Tag::Compound(Compound::from([
            (JavaString::from("type"), Tag::String(JavaString::from("minecraft:attack_damage"))),
            (JavaString::from("id"), Tag::String(JavaString::from("example:damage"))),
            (JavaString::from("amount"), Tag::Double(7.0_f64.to_bits())),
            (JavaString::from("operation"), Tag::String(JavaString::from("add_value"))),
            (JavaString::from("slot"), Tag::String(JavaString::from("mainhand"))),
        ]));
        host.registries.item_component("example:halberd", "minecraft:attribute_modifiers", Tag::List(vec![damage, speed_row("example:speed", -2.0, "mainhand")]));
        let stack = ItemStack::of(host.item_key(&id).unwrap());
        let mut profiles = crate::core::weapon_profiles::Registry::default();
        profiles.insert_json("example:halberd", r#"{"damage":8,"damage_type":"example:cut","penetration":0,"cooldown_ticks":10,"range":2,"accuracy":[]}"#, |_| true).unwrap();
        let profile = profiles.get("example:halberd").unwrap();
        assert_eq!(rank_profiled_stack(&host, &stack, profile), Some(7));
        let mut ranged = profile.clone();
        ranged.accuracy.push(crate::core::weapon_profiles::AccuracyPoint { distance: 1.0, chance: 1.0 });
        assert_eq!(rank_profiled_stack(&host, &stack, &ranged), None);
    }

    #[test]
    fn a_held_arm_item_is_a_bare_fist_and_a_weapon_is_not() {
        let mut host = FakeHost::new();
        let arm = Identifier::parse("foundry_settlements:bionic_arm").unwrap();
        let sword = Identifier::parse("example:sword").unwrap();
        host.registries.resolve_items(vec![arm.clone(), sword.clone()]).unwrap();
        let damage = Tag::Compound(Compound::from([
            (JavaString::from("type"), Tag::String(JavaString::from("minecraft:attack_damage"))),
            (JavaString::from("id"), Tag::String(JavaString::from("example:damage"))),
            (JavaString::from("amount"), Tag::Double(5.0_f64.to_bits())),
            (JavaString::from("operation"), Tag::String(JavaString::from("add_value"))),
            (JavaString::from("slot"), Tag::String(JavaString::from("mainhand"))),
        ]));
        host.registries.item_component("example:sword", "minecraft:attribute_modifiers", Tag::List(vec![damage]));
        let arm = ItemStack::of(host.item_key(&arm).unwrap());
        let sword = ItemStack::of(host.item_key(&sword).unwrap());
        assert!(is_unarmed(&host, None));
        assert!(is_unarmed(&host, Some(&arm)));
        assert!(!is_unarmed(&host, Some(&sword)));
    }

    #[test]
    fn pinned_weapon_speeds_and_slot_groups() {
        for (amount, expected) in [(-2.4, 13), (-3.0, 20)] {
            let (rows, _) = modifiers(Some(Tag::List(vec![speed_row("minecraft:base_attack_speed", amount, "mainhand")]))).unwrap();
            assert_eq!(attack_speed::pace(&rows), expected);
        }
        let (rows, _) = modifiers(Some(Tag::List(vec![speed_row("a:a", -1.0, "offhand"), speed_row("a:b", -1.0, "hand"), speed_row("a:c", -1.0, "any")]))).unwrap();
        assert_eq!(attack_speed::pace(&rows), 10);
        assert!(modifiers(Some(Tag::Int(1))).is_err());
    }

    #[test]
    fn effective_component_respects_override_and_removal() {
        let mut host = FakeHost::new();
        let item = Identifier::parse("minecraft:iron_sword").unwrap();
        host.registries.resolve_items(vec![item.clone()]).unwrap();
        let default = Tag::List(vec![speed_row("minecraft:base_attack_speed", -2.4, "mainhand")]);
        host.registries.item_component("minecraft:iron_sword", "minecraft:attribute_modifiers", default.clone());
        let id = ComponentId::new("minecraft:attribute_modifiers").unwrap();
        let resource = ItemResource::of(&ItemStack::of(host.item_key(&item).unwrap()));
        assert_eq!(resource.value(&host, &id), Some(default));
        let override_value = Tag::List(vec![speed_row(BURN_ATTACK, -1.0, "hand")]);
        let overridden = resource.with_component(&host, &id, override_value.clone()).unwrap();
        assert_eq!(overridden.value(&host, &id), Some(override_value.clone()));
        assert!(modifiers(Some(override_value)).unwrap().1);
        assert_eq!(resource.without_component(&host, &id).value(&host, &id), None);
    }

    #[test]
    fn the_swing_keeps_the_weapons_enchantments_and_paces_by_its_speed() {
        let mut host = FakeHost::new();
        let item = Identifier::parse("example:war_axe").unwrap();
        host.registries.resolve_items(vec![item.clone()]).unwrap();
        host.registries.item_component("example:war_axe", "minecraft:attribute_modifiers", Tag::List(vec![speed_row("example:speed", -3.0, "mainhand")]));
        let enchantments = ComponentId::new("minecraft:enchantments").unwrap();
        let levels = Tag::Compound(Compound::from([
            (JavaString::from("minecraft:sharpness"), Tag::Int(5)),
            (JavaString::from("minecraft:knockback"), Tag::Int(2)),
        ]));
        let base = ItemStack::of(host.item_key(&item).unwrap());
        let enchanted = ItemResource::of(&base).with_component(&host, &enchantments, levels.clone()).unwrap().to_stack(1).unwrap();
        let swung = melee_stack(&Body::new(), Some(enchanted), 0.25).unwrap().unwrap();
        assert_eq!(ItemResource::of(&swung).component(&enchantments), Some(levels));
        let id = ComponentId::new("minecraft:attribute_modifiers").unwrap();
        let (rows, _) = modifiers(ItemResource::of(&swung).value(&host, &id)).unwrap();
        assert_eq!(attack_speed::pace(&rows), 20);
    }

    #[test]
    fn melee_uses_equipped_stack_with_its_components() {
        let mut host = FakeHost::new();
        let item = Identifier::parse("example:modded_sword").unwrap();
        host.registries.resolve_items(vec![item.clone()]).unwrap();
        let stack = ItemStack::of(host.item_key(&item).unwrap());
        let component = ComponentId::new("minecraft:damage").unwrap();
        let resource = ItemResource::of(&stack).with_component(&host, &component, Tag::Int(7)).unwrap();
        let stack = resource.to_stack(1).unwrap();
        let selected = melee_stack(&Body::new(), Some(stack), 0.25).unwrap().unwrap();
        assert!(resource.matches(&selected));
        assert_eq!(ItemResource::of(&selected).component(&component), Some(Tag::Int(7)));
    }

    #[test]
    fn equipment_read_distinguishes_empty_stale_and_failed_projection() {
        let body = Body::new();
        assert!(matches!(melee_stack(&body, main_hand_read(true, None).unwrap(), 0.25), Ok(None)));
        assert!(main_hand_read(false, None).is_err());
        assert!(main_hand_read(true, Some(None)).is_err());
        let mut handless = Body::new();
        for side in [Side::Left, Side::Right] {
            let hand = handless.find(Kind::Hand, side).unwrap();
            handless.force_state(hand, State::Missing);
        }
        assert!(melee_stack(&handless, main_hand_read(true, None).unwrap(), 0.25).is_err());
    }

    #[test]
    fn melee_requires_one_working_hand_and_allows_unarmed() {
        let mut body = Body::new();
        assert!(matches!(melee_stack(&body, None, 0.25), Ok(None)));
        for side in [Side::Left, Side::Right] {
            let hand = body.find(Kind::Hand, side).unwrap();
            body.force_state(hand, State::Missing);
        }
        assert!(melee_stack(&body, None, 0.25).is_err());
    }

    #[test]
    fn melee_return_keeps_action_damage_and_restores_original_on_refusal() {
        let mut host = FakeHost::new();
        let item = Identifier::parse("example:modded_sword").unwrap();
        host.registries.resolve_items(vec![item.clone()]).unwrap();
        let base = ItemStack::of(host.item_key(&item).unwrap());
        let component = ComponentId::new("minecraft:damage").unwrap();
        let original = ItemResource::of(&base).with_component(&host, &component, Tag::Int(7)).unwrap();
        let damaged = original.with_component(&host, &component, Tag::Int(8)).unwrap();
        let selected = original.to_stack(1).unwrap();
        let returned = returned_melee_stack(Some(selected.clone()), Ok(damaged.to_stack(1))).unwrap();
        assert!(damaged.matches(&returned));
        let refused = returned_melee_stack(Some(selected.clone()), Err(())).unwrap();
        assert!(original.matches(&refused));
        assert!(returned_melee_stack(Some(selected), Ok(None)).is_none());
    }

    #[test]
    fn shield_requires_both_hands() {
        let mut body = Body::new();
        assert!(shield_hand_available(&body, 0.25));
        let hand = body.find(Kind::Hand, Side::Left).unwrap();
        body.force_state(hand, State::Missing);
        assert!(!shield_hand_available(&body, 0.25));
        assert!(melee_stack(&body, None, 0.25).is_ok());
    }

    #[test]
    fn melee_and_shield_follow_configured_threshold() {
        let mut body = Body::new();
        for side in [Side::Left, Side::Right] {
            let hand = body.find(Kind::Hand, side).unwrap();
            body.force_state(hand, State::Fitted { item: "test:hand".into(), efficiency: 0.4 });
        }
        assert!(melee_stack(&body, None, 0.4).is_ok());
        assert!(shield_hand_available(&body, 0.4));
        assert!(melee_stack(&body, None, 0.5).is_err());
        assert!(!shield_hand_available(&body, 0.5));
    }
}
