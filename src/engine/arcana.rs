//! #526: the finished potions and enchanted gear, as real stacks with vanilla components.
use super::state::{Cargo, logical_item_id};
use crate::core::arcana_orders::{LAPIS, enchants_for};
use crate::core::{Reason, Recipe};
use mod_api::*;

fn with_component(mut stack: ItemStack, name: &str, value: Tag) -> Result<ItemStack, Reason> {
    let patch = Compound::from([(JavaString::from(name), value)]);
    stack
        .apply_components(&patch)
        .map_err(|_| Reason::Refused(format!("{name} refused")))?;
    Ok(stack)
}

/// Uses up the inputs and adds three potions of `potion`; a failure leaves `staged` as it was.
pub(super) fn brew(
    host: &dyn Host,
    staged: &mut Cargo,
    recipe: &Recipe,
    potion: &str,
) -> Result<(), Reason> {
    let mut work = Cargo {
        stacks: staged.stacks.clone(),
        ..Default::default()
    };
    for (item, n) in &recipe.inputs {
        for _ in 0..*n {
            work.take_one(host, item)
                .ok_or_else(|| Reason::WaitingFor(item.clone()))?;
        }
    }
    let bottle = Identifier::parse(&recipe.output)
        .ok()
        .and_then(|id| host.item_key(&id))
        .ok_or_else(|| Reason::Refused("unknown output".into()))?;
    for _ in 0..recipe.count {
        let contents = Tag::Compound(Compound::from([(
            JavaString::from("potion"),
            Tag::String(potion.into()),
        )]));
        let out = with_component(ItemStack::of(bottle), "minecraft:potion_contents", contents)?;
        if work.inv_add(host, &out) != 1 {
            return Err(Reason::NoStorageSpace);
        }
    }
    staged.stacks = work.stacks;
    Ok(())
}

/// Enchants one unchanged piece of gear for `tier` lapis; a failure leaves `staged` as it was.
pub(super) fn enchant(
    host: &dyn Host,
    staged: &mut Cargo,
    item: &str,
    tier: u8,
) -> Result<(), Reason> {
    let enchants = enchants_for(item, tier);
    if enchants.is_empty() {
        return Err(Reason::Refused("the table cannot enchant that".into()));
    }
    let mut work = Cargo {
        stacks: staged.stacks.clone(),
        ..Default::default()
    };
    let resource = work
        .stacks
        .iter()
        .filter(|s| super::loom::is_plain(s))
        .map(ItemResource::of)
        .find(|r| logical_item_id(host, r).as_deref() == Some(item))
        .ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
    if work.inv_take(&resource, 1) != 1 {
        return Err(Reason::WaitingFor(item.to_owned()));
    }
    for _ in 0..tier {
        work.take_one(host, LAPIS)
            .ok_or_else(|| Reason::WaitingFor(LAPIS.to_owned()))?;
    }
    let levels: Compound = enchants
        .into_iter()
        .map(|(id, level)| (JavaString::from(id), Tag::Int(level)))
        .collect();
    let out = resource
        .to_stack(1)
        .ok_or_else(|| Reason::Refused("gear vanished".into()))?;
    let out = with_component(out, "minecraft:enchantments", Tag::Compound(levels))?;
    if work.inv_add(host, &out) != 1 {
        return Err(Reason::NoStorageSpace);
    }
    staged.stacks = work.stacks;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::arcana_orders::{BOTTLE, POTION, WART};
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    const SWORD: &str = "minecraft:iron_sword";

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = [BOTTLE, WART, POTION, LAPIS, SWORD];
        host.registries
            .resolve_items(
                ids.iter()
                    .map(|i| Identifier::parse(i).unwrap())
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        host
    }

    fn cargo(host: &FakeHost, items: &[(&str, u32)]) -> Cargo {
        let mut c = Cargo::default();
        for (id, n) in items {
            let stack = ItemStack::new(host.item_key(&Identifier::parse(id).unwrap()).unwrap(), *n)
                .unwrap();
            c.inv_add(host, &stack);
        }
        c
    }

    fn count(host: &FakeHost, c: &Cargo, id: &str) -> u32 {
        c.counts(host).get(id).copied().unwrap_or(0)
    }

    #[test]
    fn a_brew_turns_three_bottles_into_three_potions() {
        let host = host();
        let mut c = cargo(&host, &[(BOTTLE, 3), (WART, 1)]);
        let recipe = Recipe {
            inputs: vec![(BOTTLE.into(), 3), (WART.into(), 1)],
            output: POTION.into(),
            count: 3,
            execution: None,
        };
        brew(&host, &mut c, &recipe, "minecraft:healing").unwrap();
        assert_eq!(count(&host, &c, POTION), 3);
        assert_eq!(count(&host, &c, BOTTLE), 0);
        let contents = ComponentId::new("minecraft:potion_contents").unwrap();
        for stack in &c.stacks {
            let Some(Tag::Compound(potion)) = ItemResource::of(stack).component(&contents) else {
                panic!("a brewed potion has contents")
            };
            assert_eq!(potion.get(&JavaString::from("potion")), Some(&Tag::String("minecraft:healing".into())));
        }
    }

    #[test]
    fn enchanting_uses_lapis_once_and_never_redoes_gear() {
        let host = host();
        let mut c = cargo(&host, &[(SWORD, 1), (LAPIS, 5)]);
        enchant(&host, &mut c, SWORD, 2).unwrap();
        assert_eq!(count(&host, &c, LAPIS), 3);
        assert_eq!(count(&host, &c, SWORD), 1);
        let before = c.stacks.clone();
        assert!(matches!(
            enchant(&host, &mut c, SWORD, 1),
            Err(Reason::WaitingFor(_))
        ));
        assert_eq!(c.stacks, before);
    }
}
