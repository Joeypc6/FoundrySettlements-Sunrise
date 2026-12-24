//! #530: a colonist draws, holds and shoots a crossbow as a player does; the charged projectile lives on the stack.

use super::world::SunriseWorld;
use crate::core::{ColonistId, Reason, Vec3};
use mod_api::*;
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const CHARGED: &str = "minecraft:charged_projectiles";
const INTANGIBLE: &str = "minecraft:intangible_projectile";
const ENCHANTMENTS: &str = "minecraft:enchantments";

fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&JavaString::from(id))
}

/// Whether the crossbow stack holds a charged projectile.
pub(super) fn is_charged(stack: &ItemStack) -> bool {
    matches!(component(stack, CHARGED), Some(Tag::List(entries)) if !entries.is_empty())
}

fn enchant_level(stack: &ItemStack, name: &str) -> u32 {
    let Some(Tag::Compound(all)) = component(stack, ENCHANTMENTS) else {
        return 0;
    };
    let levels = match all.get(&JavaString::from("levels")) {
        Some(Tag::Compound(inner)) => inner,
        _ => all,
    };
    match levels.get(&JavaString::from(name)) {
        Some(Tag::Int(n)) => u32::try_from(*n).unwrap_or(0),
        Some(Tag::Short(n)) => u32::try_from(*n).unwrap_or(0),
        Some(Tag::Byte(n)) => u32::try_from(*n).unwrap_or(0),
        _ => 0,
    }
}

pub(super) fn quick_charge(stack: &ItemStack) -> u32 {
    enchant_level(stack, "minecraft:quick_charge")
}

/// Tells one crossbow stack from another by its item and components.
fn stamp(host: &dyn Host, stack: &ItemStack) -> u64 {
    let mut hasher = DefaultHasher::new();
    super::world::overflow_identity(host, stack).hash(&mut hasher);
    hasher.finish()
}

thread_local! {
    static SHOOTER: Cell<Option<(u128, u32)>> = const { Cell::new(None) };
}

/// Runs `f` as colonist `uuid`'s shot; also returns how many projectiles joining meanwhile were claimed.
fn while_shooting<R>(uuid: u128, f: impl FnOnce() -> R) -> (R, u32) {
    struct Reset(Option<(u128, u32)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            SHOOTER.set(self.0);
        }
    }
    let _reset = Reset(SHOOTER.replace(Some((uuid, 0))));
    let out = f();
    (out, SHOOTER.get().map_or(0, |(_, claimed)| claimed))
}

fn claim_joined(set_owner: impl FnOnce(u128) -> bool) {
    let Some((uuid, claimed)) = SHOOTER.get() else {
        return;
    };
    if set_owner(uuid) {
        SHOOTER.set(Some((uuid, claimed + 1)));
    }
}

/// `entity_join_level`: the arrow of a colonist's shot is the colonist's, not the crew hand's, so its kill is too.
pub(crate) fn projectile_joined(host: &mut dyn ServerHost, subject: EntityRef) {
    claim_joined(|uuid| {
        let Some(projectile) = host.projectile(subject) else {
            return false;
        };
        let Some(shooter) = host
            .level(super::DIMENSION)
            .and_then(|level| level.entity_by_uuid(&*host, EntityUuid(uuid)))
        else {
            return false;
        };
        projectile.set_owner(host, Some(shooter))
    });
}

/// Applies research wear as a cap on vanilla's wear, preserving Unbreaking results.
fn damage_after_research(before: u32, after_vanilla: u32, research: i32) -> u32 {
    let vanilla_wear = after_vanilla.saturating_sub(before);
    let research_wear = u32::try_from(research).unwrap_or(0);
    if research_wear < vanilla_wear {
        before.saturating_add(research_wear)
    } else {
        after_vanilla
    }
}

/// A Multishot extra: vanilla marks it so the arrow cannot be picked up.
fn intangible(shot: &Compound) -> Compound {
    let mut extra = shot.clone();
    let mut components = match extra.get(&JavaString::from("components")) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    components.insert(JavaString::from(INTANGIBLE), Tag::Compound(Compound::new()));
    extra.insert(JavaString::from("components"), Tag::Compound(components));
    extra
}

/// The stack with `shot` (one arrow, three under Multishot) loaded; None when it was loaded already.
pub(super) fn charged(stack: &ItemStack, shot: &Compound) -> Option<ItemStack> {
    if is_charged(stack) {
        return None;
    }
    let count = if enchant_level(stack, "minecraft:multishot") > 0 {
        3
    } else {
        1
    };
    let entries = (0..count)
        .map(|n| {
            Tag::Compound(if n == 0 {
                shot.clone()
            } else {
                intangible(shot)
            })
        })
        .collect();
    let patch = Compound::from([(JavaString::from(CHARGED), Tag::List(entries))]);
    let mut loaded = stack.clone();
    loaded.apply_components(&patch).ok()?;
    Some(loaded)
}

/// Whether `item` is in the crossbows tag.
pub(super) fn is_crossbow_item(host: &dyn Host, item: ItemKey) -> bool {
    Identifier::parse(crate::core::ranged::CROSSBOWS)
        .ok()
        .and_then(|id| host.tags().key(&id))
        .is_some_and(|key| host.tags().is_in_tag(item, key.typed::<ItemKey>()) == Some(true))
}

impl SunriseWorld<'_, '_> {
    fn crossbow_in_hand(&self, c: ColonistId) -> Option<ItemStack> {
        let host = self.host.borrow();
        let held = self
            .living(c)?
            .with_equipment(&**host, EquipmentSlot::MainHand, |v| v.project())
            .flatten()?;
        (held.count() == 1 && is_crossbow_item(&**host, held.item())).then_some(held)
    }

    pub(super) fn crossbow_is_loaded(&self, c: ColonistId) -> bool {
        self.crossbow_in_hand(c).is_some_and(|h| is_charged(&h))
    }

    pub(super) fn crossbow_quick(&self, c: ColonistId) -> u32 {
        self.crossbow_in_hand(c).map_or(0, |h| quick_charge(&h))
    }

    pub(super) fn crossbow_mark(&self, c: ColonistId) -> u64 {
        self.crossbow_in_hand(c).map_or(0, |h| stamp(&**self.host.borrow(), &h))
    }

    /// Takes one arrow and writes it onto the held crossbow; nothing is taken when the hand cannot be updated.
    pub(super) fn load_crossbow(&mut self, c: ColonistId) -> Result<(), Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let held = self
            .crossbow_in_hand(c)
            .ok_or_else(|| Reason::NoTool("minecraft:crossbow".into()))?;
        let (offhand, plan, shot) = {
            let host = self.host.borrow();
            let host: &dyn Host = &**host;
            let offhand = living
                .with_equipment(host, EquipmentSlot::OffHand, |v| v.project())
                .ok_or_else(|| Reason::Refused("offhand unavailable".into()))?;
            let empty = super::state::Cargo::default();
            let plan = super::bow_ammo::AmmoPlan::new(
                host,
                self.cargo.get(&uuid).unwrap_or(&empty),
                offhand.as_ref(),
                &held,
            )
            .ok_or_else(|| Reason::WaitingFor("minecraft:arrow".into()))?;
            let shot = plan
                .stack()
                .to_nbt(host)
                .ok_or_else(|| Reason::Refused("cannot encode arrow".into()))?;
            (offhand, plan, shot)
        };
        let loaded =
            charged(&held, &shot).ok_or_else(|| Reason::Refused("already loaded".into()))?;
        let from_offhand = plan.is_offhand();
        let cargo = self.cargo.entry(uuid).or_default();
        let saved = cargo.stacks.clone();
        let mut left = offhand.clone();
        plan.take(cargo, &mut left, &held)
            .ok_or_else(|| Reason::WaitingFor("minecraft:arrow".into()))?;
        if from_offhand
            && !matches!(
                living.set_equipment(&mut **self.host.get_mut(), EquipmentSlot::OffHand, left),
                Ok(true)
            )
        {
            return Err(Reason::Refused("cannot update offhand".into()));
        }
        if !self.set_hand(c, living, Some(loaded)) {
            if from_offhand {
                let _ = living.set_equipment(
                    &mut **self.host.get_mut(),
                    EquipmentSlot::OffHand,
                    offhand,
                );
            } else if let Some(cargo) = self.cargo.get_mut(&uuid) {
                cargo.stacks = saved;
            }
            return Err(Reason::Refused("cannot load the crossbow".into()));
        }
        Ok(())
    }

    /// Fires the held loaded crossbow with the vanilla use action; the stack goes back as the action left it.
    pub(super) fn fire_crossbow(
        &mut self,
        c: ColonistId,
        from: Vec3,
        velocity: Vec3,
        weapon: &str,
        wear: i32,
    ) -> Result<(), Reason> {
        let uuid = *self.uuids.get(&c).ok_or(Reason::Unloaded)?;
        let living = self.living(c).ok_or(Reason::Unloaded)?;
        let held = self
            .crossbow_in_hand(c)
            .filter(|h| is_charged(h))
            .ok_or_else(|| Reason::NoTool(weapon.to_owned()))?;
        if super::state::logical_item_id(&**self.host.borrow(), &ItemResource::of(&held)).as_deref()
            != Some(weapon)
        {
            return Err(Reason::NoTool(weapon.to_owned()));
        }
        let before = held.damage();
        if !self.set_hand(c, living, None) {
            return Err(Reason::Refused("cannot free the hand".into()));
        }
        let point = [
            from[0] + velocity[0] * 8.0,
            from[1] + velocity[1] * 8.0,
            from[2] + velocity[2] * 8.0,
        ];
        let (run, claimed) = while_shooting(uuid, || {
            super::with_acting_colonist(Some(uuid), || {
                self.act_from(
                    from,
                    PlayerAction::UseItem { hand: Hand::Main },
                    Some(held.clone()),
                    point,
                    false,
                    None,
                    false,
                )
            })
        });
        match run {
            Ok(mut result) => {
                if let Some(stack) = result.held.as_mut() {
                    // Research may only lower vanilla's wear (which already counts Unbreaking).
                    stack.set_damage(damage_after_research(before, stack.damage(), wear));
                }
                let fired = result.outcome == ActionOutcome::Consumed
                    && !result.held.as_ref().is_some_and(is_charged);
                self.return_tool(c, result.held.clone(), true);
                for stack in result.other.iter().cloned() {
                    let _ = self.retain_output(c, stack, true);
                }
                if fired && claimed == 0 {
                    log::warn!("foundry: colonist c{} crossbow arrow kept the crew hand as owner", c.0);
                }
                if fired {
                    Ok(())
                } else {
                    Err(Reason::Refused(format!(
                        "crossbow did not fire: {:?}",
                        result.outcome
                    )))
                }
            }
            Err(error) => {
                self.return_tool(c, Some(held), true);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn crossbow(host: &mut FakeHost, enchants: Option<Tag>) -> ItemStack {
        let ids: Vec<_> = ["minecraft:crossbow", "minecraft:arrow"]
            .into_iter()
            .map(|s| Identifier::parse(s).unwrap())
            .collect();
        host.registries.resolve_items(ids.clone()).unwrap();
        let mut stack = ItemStack::of(host.item_key(&ids[0]).unwrap());
        if let Some(tag) = enchants {
            stack
                .apply_components(&Compound::from([(JavaString::from(ENCHANTMENTS), tag)]))
                .unwrap();
        }
        stack
    }

    fn arrow() -> Compound {
        Compound::from([
            (
                JavaString::from("id"),
                Tag::String("minecraft:arrow".into()),
            ),
            (JavaString::from("count"), Tag::Int(1)),
        ])
    }

    #[test]
    fn loading_marks_the_stack_once_and_keeps_it_across_a_save() {
        let mut host = FakeHost::new();
        let bare = crossbow(&mut host, None);
        assert!(!is_charged(&bare));
        let loaded = charged(&bare, &arrow()).unwrap();
        assert!(is_charged(&loaded));
        assert!(
            charged(&loaded, &arrow()).is_none(),
            "a loaded crossbow takes no second arrow"
        );
        assert!(is_charged(
            &loaded.to_nbt(&host).map(|_| loaded.clone()).unwrap()
        ));
        let Some(Tag::List(entries)) = component(&loaded, CHARGED) else {
            panic!("no projectiles")
        };
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn crossbows_that_differ_in_components_have_different_stamps() {
        let mut host = FakeHost::new();
        let bare = crossbow(&mut host, None);
        let loaded = charged(&bare, &arrow()).unwrap();
        assert_eq!(stamp(&host, &loaded), stamp(&host, &loaded.clone()));
        assert_ne!(stamp(&host, &bare), stamp(&host, &loaded));
        let enchants = Tag::Compound(Compound::from([(JavaString::from("minecraft:piercing"), Tag::Int(1))]));
        let other = charged(&crossbow(&mut host, Some(enchants)), &arrow()).unwrap();
        assert_ne!(stamp(&host, &loaded), stamp(&host, &other));
    }

    #[test]
    fn only_projectiles_joining_during_a_shot_are_claimed_for_its_colonist() {
        claim_joined(|_| panic!("no shot under way"));
        let (owners, claimed) = while_shooting(7, || {
            let mut owners = Vec::new();
            for takes in [true, false, true] {
                claim_joined(|uuid| {
                    owners.push(uuid);
                    takes
                });
            }
            owners
        });
        assert_eq!(owners, [7, 7, 7]);
        assert_eq!(claimed, 2, "a refused owner change is not a claim");
        claim_joined(|_| panic!("the shot is over"));
    }

    #[test]
    fn issue_530_crossbow_regression() {
        // Unbreaking can make vanilla's applied damage zero. Research must not turn it back on.
        assert_eq!(damage_after_research(7, 7, 0), 7);
        assert_eq!(damage_after_research(7, 7, 1), 7);

        // Research can lower an actual vanilla damage point, but cannot increase vanilla wear.
        assert_eq!(damage_after_research(7, 8, 0), 7);
        assert_eq!(damage_after_research(7, 8, 1), 8);
        assert_eq!(damage_after_research(7, 8, 2), 8);
        assert_eq!(damage_after_research(7, 8, -1), 7);
    }

    #[test]
    fn multishot_loads_three_and_quick_charge_is_read_from_both_layouts() {
        let mut host = FakeHost::new();
        let flat = Tag::Compound(Compound::from([
            (JavaString::from("minecraft:multishot"), Tag::Int(1)),
            (JavaString::from("minecraft:quick_charge"), Tag::Int(2)),
        ]));
        let nested = Tag::Compound(Compound::from([(JavaString::from("levels"), flat.clone())]));
        for tag in [flat, nested] {
            let stack = crossbow(&mut host, Some(tag));
            assert_eq!(quick_charge(&stack), 2);
            let Some(Tag::List(entries)) =
                component(&charged(&stack, &arrow()).unwrap(), CHARGED).cloned()
            else {
                panic!("no projectiles")
            };
            assert_eq!(entries.len(), 3);
            let marked = |tag: &Tag| matches!(tag, Tag::Compound(e) if matches!(e.get(&JavaString::from("components")), Some(Tag::Compound(c)) if c.get(&JavaString::from(INTANGIBLE)).is_some()));
            assert!(!marked(&entries[0]) && marked(&entries[1]) && marked(&entries[2]));
        }
    }
}
