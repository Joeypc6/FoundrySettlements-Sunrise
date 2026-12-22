//! #525: the anvil repair and the netherite upgrade on real stacks.
use super::state::{Cargo, logical_item_id};
use crate::core::smith_orders::repair_material;
use crate::core::{Reason, Recipe};
use mod_api::*;

fn index(host: &dyn Host, cargo: &Cargo, item: &str, worn: bool) -> Result<usize, Reason> {
    cargo
        .stacks
        .iter()
        .position(|s| {
            (!worn || s.is_damaged())
                && logical_item_id(host, &ItemResource::of(s)).as_deref() == Some(item)
        })
        .ok_or_else(|| Reason::WaitingFor(item.to_owned()))
}

fn max_damage(host: &dyn Host, stack: &ItemStack) -> Result<u32, Reason> {
    let id = ComponentId::new("minecraft:max_damage").expect("valid component id");
    match ItemResource::of(stack).value(host, &id) {
        Some(Tag::Int(n)) if n > 0 => Ok(n as u32),
        _ => Err(Reason::Refused("no durability".into())),
    }
}

/// Restores a quarter of the durability per material unit, using no more units than needed.
pub(super) fn repair(host: &dyn Host, staged: &mut Cargo, recipe: &Recipe) -> Result<(), Reason> {
    let item = recipe.output.as_str();
    let material =
        repair_material(item).ok_or_else(|| Reason::Refused("cannot repair that".into()))?;
    let offered = recipe
        .inputs
        .iter()
        .find(|(i, _)| i == material)
        .map_or(0, |(_, n)| *n);
    let mut work = Cargo {
        stacks: staged.stacks.clone(),
        ..Default::default()
    };
    let k = index(host, &work, item, true)?;
    let step = (max_damage(host, &work.stacks[k])? / 4).max(1);
    let damage = work.stacks[k].damage();
    let units = damage.div_ceil(step).min(offered);
    if units == 0 {
        return Err(Reason::WaitingFor(material.to_owned()));
    }
    work.stacks[k].set_damage(damage.saturating_sub(units * step));
    for _ in 0..units {
        work.take_one(host, material)
            .ok_or_else(|| Reason::WaitingFor(material.to_owned()))?;
    }
    staged.stacks = work.stacks;
    Ok(())
}

/// Turns the gear into `recipe.output` with the same components and damage.
pub(super) fn upgrade(host: &dyn Host, staged: &mut Cargo, recipe: &Recipe) -> Result<(), Reason> {
    let (base, _) = recipe
        .inputs
        .first()
        .ok_or_else(|| Reason::Refused("no gear".into()))?;
    let mut work = Cargo {
        stacks: staged.stacks.clone(),
        ..Default::default()
    };
    let k = index(host, &work, base, false)?;
    let old = work.stacks.remove(k);
    let key = Identifier::parse(&recipe.output)
        .ok()
        .and_then(|id| host.item_key(&id))
        .ok_or_else(|| Reason::Refused("unknown output".into()))?;
    let mut out = ItemStack::of(key);
    if let Some(patch) = old.components() {
        out.apply_components(patch.as_nbt())
            .map_err(|_| Reason::Refused("components refused".into()))?;
    }
    if let Some(damage) = old.damage_component() {
        out.set_damage(damage);
    }
    for (item, n) in recipe.inputs.iter().skip(1) {
        for _ in 0..*n {
            work.take_one(host, item)
                .ok_or_else(|| Reason::WaitingFor(item.clone()))?;
        }
    }
    if work.inv_add(host, &out) != 1 {
        return Err(Reason::NoStorageSpace);
    }
    staged.stacks = work.stacks;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::smith_orders::{NETHERITE, TEMPLATE};
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    const SWORD: &str = "minecraft:diamond_sword";
    const UPGRADED: &str = "minecraft:netherite_sword";
    const DIAMOND: &str = "minecraft:diamond";

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = [SWORD, UPGRADED, DIAMOND, NETHERITE, TEMPLATE];
        host.registries
            .resolve_items(
                ids.iter()
                    .map(|i| Identifier::parse(i).unwrap())
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, n: u32) -> ItemStack {
        ItemStack::new(host.item_key(&Identifier::parse(id).unwrap()).unwrap(), n).unwrap()
    }

    fn enchanted(host: &FakeHost, damage: u32) -> ItemStack {
        let mut s = stack(host, SWORD, 1);
        let levels = Tag::Compound(Compound::from([(
            JavaString::from("minecraft:sharpness"),
            Tag::Int(2),
        )]));
        s.apply_components(&Compound::from([(
            JavaString::from("minecraft:enchantments"),
            levels,
        )]))
        .unwrap();
        s.set_damage(damage);
        s
    }

    #[test]
    fn an_upgrade_keeps_enchantments_and_damage() {
        let host = host();
        let old = enchanted(&host, 40);
        let mut c = Cargo {
            stacks: vec![
                old.clone(),
                stack(&host, NETHERITE, 1),
                stack(&host, TEMPLATE, 1),
            ],
            ..Default::default()
        };
        let recipe = Recipe {
            inputs: vec![
                (SWORD.into(), 1),
                (NETHERITE.into(), 1),
                (TEMPLATE.into(), 1),
            ],
            output: UPGRADED.into(),
            count: 1,
            execution: None,
        };
        upgrade(&host, &mut c, &recipe).unwrap();
        assert_eq!(c.stacks.len(), 1);
        assert_eq!(c.counts(&host).get(UPGRADED), Some(&1));
        assert_eq!(c.stacks[0].damage(), 40);
        assert_eq!(
            c.stacks[0].components().map(|p| p.as_nbt().clone()),
            old.components().map(|p| p.as_nbt().clone())
        );
    }

    #[test]
    fn a_repair_needs_a_worn_piece() {
        let host = host();
        let mut c = Cargo {
            stacks: vec![enchanted(&host, 0), stack(&host, DIAMOND, 4)],
            ..Default::default()
        };
        let recipe = Recipe {
            inputs: vec![(SWORD.into(), 1), (DIAMOND.into(), 4)],
            output: SWORD.into(),
            count: 1,
            execution: None,
        };
        let before = c.stacks.clone();
        assert!(matches!(
            repair(&host, &mut c, &recipe),
            Err(Reason::WaitingFor(_))
        ));
        assert_eq!(c.stacks, before);
    }
}
