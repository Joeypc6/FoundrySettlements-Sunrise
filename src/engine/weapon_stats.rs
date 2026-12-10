use crate::core::body::Body;
use crate::core::hand_use::{working_hands, Requirement, MIN_HAND_EFFICIENCY};
use mod_api::{EquipmentSlot, Host, ItemStack, LivingRef};

pub(super) fn equipped_melee_stack(host: &dyn Host, living: LivingRef, body: &Body) -> Result<Option<ItemStack>, ()> {
    let equipped = living.with_equipment(host, EquipmentSlot::MainHand, |view| view.project()).ok_or(())?;
    melee_stack(body, equipped)
}

pub(super) fn melee_stack(body: &Body, equipped: Option<ItemStack>) -> Result<Option<ItemStack>, ()> {
    if working_hands(body, MIN_HAND_EFFICIENCY).supports(Requirement::Single) {
        Ok(equipped)
    } else {
        Err(())
    }
}

pub(super) fn shield_hand_available(body: &Body) -> bool {
    working_hands(body, MIN_HAND_EFFICIENCY).supports(Requirement::WeaponAndShield)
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
    use mod_api::{ComponentId, Identifier, ItemResource, Tag};

    #[test]
    fn melee_uses_equipped_stack_with_its_components() {
        let mut host = FakeHost::new();
        let item = Identifier::parse("example:modded_sword").unwrap();
        host.registries.resolve_items(vec![item.clone()]).unwrap();
        let stack = ItemStack::of(host.item_key(&item).unwrap());
        let component = ComponentId::new("minecraft:damage").unwrap();
        let resource = ItemResource::of(&stack).with_component(&host, &component, Tag::Int(7)).unwrap();
        let stack = resource.to_stack(1).unwrap();
        let selected = melee_stack(&Body::new(), Some(stack)).unwrap().unwrap();
        assert!(resource.matches(&selected));
        assert_eq!(ItemResource::of(&selected).component(&component), Some(Tag::Int(7)));
    }

    #[test]
    fn melee_requires_one_working_hand_and_allows_unarmed() {
        let mut body = Body::new();
        assert!(matches!(melee_stack(&body, None), Ok(None)));
        for side in [Side::Left, Side::Right] {
            let hand = body.find(Kind::Hand, side).unwrap();
            body.force_state(hand, State::Missing);
        }
        assert!(melee_stack(&body, None).is_err());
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
        assert!(shield_hand_available(&body));
        let hand = body.find(Kind::Hand, Side::Left).unwrap();
        body.force_state(hand, State::Missing);
        assert!(!shield_hand_available(&body));
        assert!(melee_stack(&body, None).is_ok());
    }
}
