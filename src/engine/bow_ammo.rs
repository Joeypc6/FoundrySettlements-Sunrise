use mod_api::*;

use super::state::Cargo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Offhand,
    Inventory(usize),
}

/// What the off hand holds. The engine reads an empty slot as no view at all, which is no failure.
pub(super) fn off_hand(host: &dyn Host, living: LivingRef) -> Option<ItemStack> {
    living.with_equipment(host, EquipmentSlot::OffHand, |v| v.project()).flatten()
}

pub struct AmmoPlan {
    source: Source,
    ammo: ItemResource,
    weapon: ItemResource,
    count: u32,
}

impl AmmoPlan {
    pub fn is_offhand(&self) -> bool { self.source == Source::Offhand }

    pub fn item_id<'a>(&self, host: &'a dyn Host) -> Option<&'a str> { self.ammo.item().id(host) }
    pub fn stack(&self) -> &ItemStack { self.ammo.as_stack() }

    pub fn new(host: &dyn Host, cargo: &Cargo, offhand: Option<&ItemStack>, weapon: &ItemStack) -> Option<Self> {
        let eligible = |stack: &ItemStack| stack.count() > 0 && stack.item().id(host).is_some_and(crate::core::ranged::is_ammo);
        let (source, stack) = if let Some(stack) = offhand.filter(|s| eligible(s)) {
            (Source::Offhand, stack)
        } else {
            let (slot, stack) = cargo.stacks.iter().take(Cargo::SLOTS).enumerate().find(|(_, s)| eligible(s))?;
            (Source::Inventory(slot), stack)
        };
        Some(Self { source, ammo: ItemResource::of(stack), weapon: ItemResource::of(weapon), count: stack.count() })
    }

    pub fn take(self, cargo: &mut Cargo, offhand: &mut Option<ItemStack>, weapon: &ItemStack) -> Option<ItemStack> {
        if weapon.count() != 1 || !self.weapon.matches(weapon) { return None; }
        let stack = match self.source {
            Source::Offhand => offhand.as_ref()?,
            Source::Inventory(slot) => cargo.stacks.get(slot)?,
        };
        if stack.count() != self.count || !self.ammo.matches(stack) { return None; }
        let one = self.ammo.to_stack(1)?;
        match self.source {
            Source::Offhand => {
                if self.count == 1 { *offhand = None; }
                else { offhand.as_mut()?.set_count(self.count - 1).ok()?; }
            }
            Source::Inventory(slot) => {
                if self.count == 1 { cargo.stacks.remove(slot); }
                else { cargo.stacks[slot].set_count(self.count - 1).ok()?; }
            }
        }
        Some(one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    #[test]
    fn selects_real_slots_and_preserves_components_and_weapon_identity() {
        let mut host = FakeHost::new();
        let ids: Vec<_> = ["minecraft:bow", "minecraft:stone", "minecraft:tipped_arrow"].into_iter().map(|s| Identifier::parse(s).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let resource = |i| ItemResource::of(&ItemStack::of(host.item_key(&ids[i]).unwrap()));
        let bow = resource(0).to_stack(1).unwrap();
        let damaged = resource(0).with_component(&host, &ComponentId::new("minecraft:damage").unwrap(), Tag::Int(3)).unwrap().to_stack(1).unwrap();
        let arrow = resource(2).with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("marked".into())).unwrap();
        let mut cargo = Cargo { stacks: vec![resource(1).to_stack(1).unwrap(); 15], ..Default::default() };
        cargo.stacks.push(arrow.to_stack(2).unwrap());
        assert!(AmmoPlan::new(&host, &cargo, None, &bow).is_none());
        cargo.stacks[14] = arrow.to_stack(2).unwrap();
        let plan = AmmoPlan::new(&host, &cargo, None, &bow).unwrap();
        assert!(plan.take(&mut cargo, &mut None, &damaged).is_none());
        assert_eq!(cargo.stacks[14].count(), 2);
        let plan = AmmoPlan::new(&host, &cargo, None, &bow).unwrap();
        let shot = plan.take(&mut cargo, &mut None, &bow).unwrap();
        assert!(arrow.matches(&shot));
        assert_eq!(cargo.stacks[14].count(), 1);
        assert_eq!(cargo.stacks[15].count(), 2);
    }

    #[test]
    fn an_empty_off_hand_is_no_reason_to_hold_fire() {
        let mut host = FakeHost::new();
        let ids: Vec<_> = ["minecraft:bow", "minecraft:crossbow", "minecraft:arrow"].into_iter().map(|s| Identifier::parse(s).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let of = |i: usize| ItemStack::of(host.item_key(&ids[i]).unwrap());
        let cargo = Cargo { stacks: vec![of(2)], ..Default::default() };
        assert!(AmmoPlan::new(&host, &cargo, None, &of(0)).is_some() && AmmoPlan::new(&host, &cargo, None, &of(1)).is_some());
        // The fake engine models no equipment, so pin that every ammunition read goes through `off_hand`.
        for (source, reads) in [(include_str!("world.rs"), 3), (include_str!("crossbow.rs"), 1)] {
            assert_eq!(source.matches("bow_ammo::off_hand(").count(), reads);
            assert!(!source.contains("offhand unavailable"));
        }
    }

    #[test]
    fn offhand_is_preferred_and_stale_plans_do_not_consume() {
        let mut host = FakeHost::new();
        let ids: Vec<_> = ["minecraft:bow", "minecraft:arrow"].into_iter().map(|s| Identifier::parse(s).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let bow = ItemStack::of(host.item_key(&ids[0]).unwrap());
        let arrow = ItemResource::of(&ItemStack::of(host.item_key(&ids[1]).unwrap()));
        let mut cargo = Cargo { stacks: vec![arrow.to_stack(2).unwrap()], ..Default::default() };
        let mut offhand = Some(arrow.to_stack(2).unwrap());
        let plan = AmmoPlan::new(&host, &cargo, offhand.as_ref(), &bow).unwrap();
        offhand.as_mut().unwrap().set_count(1).unwrap();
        assert!(plan.take(&mut cargo, &mut offhand, &bow).is_none());
        let plan = AmmoPlan::new(&host, &cargo, offhand.as_ref(), &bow).unwrap();
        assert!(arrow.matches(&plan.take(&mut cargo, &mut offhand, &bow).unwrap()));
        assert!(offhand.is_none());
        assert_eq!(cargo.stacks[0].count(), 2);
    }

    #[test]
    fn replaced_ammo_components_in_the_same_slot_abort() {
        let mut host = FakeHost::new();
        let ids: Vec<_> = ["minecraft:bow", "minecraft:tipped_arrow"].into_iter().map(|s| Identifier::parse(s).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let bow = ItemStack::of(host.item_key(&ids[0]).unwrap());
        let arrow = ItemResource::of(&ItemStack::of(host.item_key(&ids[1]).unwrap()));
        let named = arrow.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("marked".into())).unwrap();
        let mut cargo = Cargo { stacks: vec![named.to_stack(2).unwrap()], ..Default::default() };
        let plan = AmmoPlan::new(&host, &cargo, None, &bow).unwrap();
        cargo.stacks[0] = arrow.to_stack(2).unwrap();
        assert!(plan.take(&mut cargo, &mut None, &bow).is_none());
        assert!(arrow.matches(&cargo.stacks[0]));
        assert_eq!(cargo.stacks[0].count(), 2);
    }
}
