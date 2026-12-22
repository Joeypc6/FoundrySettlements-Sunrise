//! Loom orders: a plain banner gets its pattern layer in `minecraft:banner_patterns`.
use super::state::{Cargo, logical_item_id};
use crate::core::Reason;
use mod_api::*;

/// A stack nobody has patterned, named or otherwise changed.
pub(super) fn is_plain(stack: &ItemStack) -> bool {
    stack.components().is_none()
}

/// The item a pattern needs; vanilla names two of them after something else.
fn item_for(id: &Identifier) -> String {
    let path = match (id.namespace(), id.path()) {
        ("minecraft", "bricks") => "field_masoned",
        ("minecraft", "curly_border") => "bordure_indented",
        (_, path) => path,
    };
    format!("{}:{path}_banner_pattern", id.namespace())
}

/// None when `pattern` is no banner pattern; Some(None) when it needs no pattern item, else the item it needs.
pub(super) fn pattern_item(host: &dyn Host, pattern: &str) -> Option<Option<String>> {
    let id = Identifier::parse(pattern).ok()?;
    let entry = host.registry_entry("minecraft:banner_pattern", &id.to_string())?;
    if host
        .registry_entry_in_tag(&entry, "minecraft:no_item_required")
        .unwrap_or(false)
    {
        return Some(None);
    }
    let item = item_for(&id);
    host.item_key(&Identifier::parse(&item).ok()?)?;
    Some(Some(item))
}

/// Every banner pattern a loom order can name, in registry order.
pub(super) fn pattern_ids(host: &dyn Host) -> Vec<String> {
    let mut out = Vec::new();
    let _ = host.visit_registry_entries("minecraft:banner_pattern", &mut |id| {
        out.push(id.to_owned());
        core::ops::ControlFlow::Continue(())
    });
    out.retain(|id| pattern_item(host, id).is_some());
    out
}

/// One loom step: uses a plain banner and one dye per layer, keeps the pattern items; a failure leaves `staged` as it was.
pub(super) fn apply(
    host: &dyn Host,
    staged: &mut Cargo,
    banner: &str,
    layers: &[(&str, &str, Option<&str>)],
) -> Result<(), Reason> {
    let mut work = Cargo {
        stacks: staged.stacks.clone(),
        ..Default::default()
    };
    let resource = work
        .stacks
        .iter()
        .filter(|s| is_plain(s))
        .map(ItemResource::of)
        .find(|r| logical_item_id(host, r).as_deref() == Some(banner))
        .ok_or_else(|| Reason::WaitingFor(banner.to_owned()))?;
    if work.inv_take(&resource, 1) != 1 {
        return Err(Reason::WaitingFor(banner.to_owned()));
    }
    let mut list = Vec::new();
    for (pattern, color, pattern_item) in layers {
        let dye = format!("minecraft:{color}_dye");
        work.take_one(host, &dye)
            .ok_or_else(|| Reason::WaitingFor(dye))?;
        if let Some(item) = pattern_item {
            let kept = work
                .take_one(host, item)
                .ok_or_else(|| Reason::WaitingFor((*item).to_owned()))?;
            work.inv_add(host, &kept);
        }
        list.push(Tag::Compound(Compound::from([
            (JavaString::from("pattern"), Tag::String((*pattern).into())),
            (JavaString::from("color"), Tag::String((*color).into())),
        ])));
    }
    let patch = Compound::from([(
        JavaString::from("minecraft:banner_patterns"),
        Tag::List(list),
    )]);
    let mut out = resource
        .to_stack(1)
        .ok_or_else(|| Reason::Refused("banner vanished".into()))?;
    out.apply_components(&patch)
        .map_err(|_| Reason::Refused("banner pattern refused".into()))?;
    if work.inv_add(host, &out) != 1 {
        return Err(Reason::NoStorageSpace);
    }
    staged.stacks = work.stacks;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    const BANNER: &str = "minecraft:white_banner";

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = [
            "minecraft:white_banner",
            "minecraft:red_dye",
            "minecraft:flower_banner_pattern",
        ];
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
    fn cargo(host: &FakeHost, items: &[(&str, u32)]) -> Cargo {
        let mut c = Cargo::default();
        for (id, n) in items {
            c.inv_add(host, &stack(host, id, *n));
        }
        c
    }
    fn layers_of(resource: &ItemResource) -> Vec<Tag> {
        match resource.component(&ComponentId::new("minecraft:banner_patterns").unwrap()) {
            Some(Tag::List(list)) => list,
            _ => Vec::new(),
        }
    }
    fn banner_layers(host: &FakeHost, c: &Cargo) -> Vec<Vec<Tag>> {
        c.stacks
            .iter()
            .filter(|s| logical_item_id(host, &ItemResource::of(s)).as_deref() == Some(BANNER))
            .map(|s| layers_of(&ItemResource::of(s)))
            .collect()
    }
    fn count(host: &FakeHost, c: &Cargo, id: &str) -> u32 {
        c.counts(host).get(id).copied().unwrap_or(0)
    }
    fn named(host: &FakeHost, id: &str) -> ItemStack {
        ItemResource::of(&stack(host, id, 1))
            .with_component(
                host,
                &ComponentId::new("minecraft:custom_name").unwrap(),
                Tag::String("flag".into()),
            )
            .unwrap()
            .to_stack(1)
            .unwrap()
    }

    #[test]
    fn a_layer_is_appended_and_one_dye_used_once() {
        let host = host();
        let mut c = cargo(&host, &[(BANNER, 2), ("minecraft:red_dye", 3)]);
        apply(&host, &mut c, BANNER, &[("minecraft:stripe_bottom", "red", None)])
        .unwrap();
        assert_eq!(count(&host, &c, "minecraft:red_dye"), 2);
        assert_eq!(count(&host, &c, BANNER), 2);
        let layers = banner_layers(&host, &c);
        assert_eq!(layers.iter().filter(|l| l.len() == 1).count(), 1);
        let Tag::Compound(layer) = &layers.iter().find(|l| l.len() == 1).unwrap()[0] else {
            panic!("layer")
        };
        assert_eq!(
            layer.get(&JavaString::from("pattern")),
            Some(&Tag::String("minecraft:stripe_bottom".into()))
        );
        assert_eq!(
            layer.get(&JavaString::from("color")),
            Some(&Tag::String("red".into()))
        );
    }

    fn refused_and_untouched(host: &FakeHost, c: &mut Cargo) {
        let before = c.stacks.clone();
        let err = apply(host, c, BANNER, &[("minecraft:circle", "red", None)]);
        assert!(matches!(err, Err(Reason::WaitingFor(_))));
        assert_eq!(c.stacks, before, "a refused step changes nothing");
    }

    #[test]
    fn a_named_or_patterned_banner_is_never_modified() {
        let host = host();
        let mut named_only = Cargo::default();
        named_only.inv_add(&host, &named(&host, BANNER));
        named_only.inv_add(&host, &stack(&host, "minecraft:red_dye", 2));
        refused_and_untouched(&host, &mut named_only);
        let mut patterned = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 2)]);
        apply(&host, &mut patterned, BANNER, &[("minecraft:stripe_bottom", "red", None)]).unwrap();
        refused_and_untouched(&host, &mut patterned);
    }

    #[test]
    fn repeated_steps_use_a_new_plain_banner_each_time() {
        let host = host();
        let mut c = cargo(&host, &[(BANNER, 2), ("minecraft:red_dye", 2)]);
        c.inv_add(&host, &named(&host, BANNER));
        for _ in 0..2 {
            apply(&host, &mut c, BANNER, &[("minecraft:circle", "red", None)]).unwrap();
        }
        let mut sizes: Vec<usize> = c
            .stacks
            .iter()
            .filter(|s| logical_item_id(&host, &ItemResource::of(s)).as_deref() == Some(BANNER))
            .flat_map(|s| std::iter::repeat_n(layers_of(&ItemResource::of(s)).len(), s.count() as usize))
            .collect();
        sizes.sort();
        assert_eq!(sizes, vec![0, 1, 1]);
    }

    #[test]
    fn oddly_named_pattern_items_are_mapped() {
        let name = |p: &str| item_for(&Identifier::parse(p).unwrap());
        assert_eq!(name("minecraft:bricks"), "minecraft:field_masoned_banner_pattern");
        assert_eq!(name("minecraft:curly_border"), "minecraft:bordure_indented_banner_pattern");
        assert_eq!(name("minecraft:flower"), "minecraft:flower_banner_pattern");
        assert_eq!(name("other:bricks"), "other:bricks_banner_pattern");
    }

    #[test]
    fn several_layers_stack_in_order_and_fail_together() {
        let host = host();
        let layers = [("minecraft:stripe_bottom", "red", None), ("minecraft:circle", "red", None)];
        let mut short = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 1)]);
        let before = short.stacks.clone();
        assert!(apply(&host, &mut short, BANNER, &layers).is_err());
        assert_eq!(short.stacks, before);
        let mut c = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 2)]);
        apply(&host, &mut c, BANNER, &layers).unwrap();
        assert_eq!(count(&host, &c, "minecraft:red_dye"), 0);
        let made = banner_layers(&host, &c);
        let patterns: Vec<_> = made[0]
            .iter()
            .map(|l| match l {
                Tag::Compound(l) => l.get(&JavaString::from("pattern")).cloned(),
                _ => None,
            })
            .collect();
        assert_eq!(patterns, layers.map(|(p, _, _)| Some(Tag::String(p.into()))));
    }

    #[test]
    fn the_pattern_item_is_kept() {
        let host = host();
        let item = "minecraft:flower_banner_pattern";
        let mut c = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 1), (item, 1)]);
        apply(&host, &mut c, BANNER, &[("minecraft:flower", "red", Some(item))]).unwrap();
        assert_eq!(count(&host, &c, item), 1);
        assert_eq!(count(&host, &c, "minecraft:red_dye"), 0);
    }

    #[test]
    fn a_missing_dye_or_pattern_item_changes_nothing() {
        let host = host();
        let item = "minecraft:flower_banner_pattern";
        let mut no_dye = cargo(&host, &[(BANNER, 1), (item, 1)]);
        assert!(matches!(
            apply(&host, &mut no_dye, BANNER, &[("minecraft:flower", "red", Some(item))]),
            Err(Reason::WaitingFor(_))
        ));
        assert_eq!(count(&host, &no_dye, BANNER), 1);
        assert!(banner_layers(&host, &no_dye)[0].is_empty());
        let mut no_item = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 1)]);
        assert!(matches!(
            apply(&host, &mut no_item, BANNER, &[("minecraft:flower", "red", Some(item))]),
            Err(Reason::WaitingFor(_))
        ));
        assert_eq!(count(&host, &no_item, "minecraft:red_dye"), 1);
    }
}
