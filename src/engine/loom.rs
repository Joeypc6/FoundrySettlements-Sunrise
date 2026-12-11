//! Loom orders: a banner with one more pattern layer, built on the stack's own `minecraft:banner_patterns`.
use super::state::{Cargo, logical_item_id};
use crate::core::Reason;
use mod_api::*;

/// Vanilla's loom refuses a banner that already carries this many layers.
pub(super) const MAX_LAYERS: usize = 6;

fn patterns_component() -> ComponentId {
    ComponentId::new("minecraft:banner_patterns").expect("valid component id")
}

fn layers_of(resource: &ItemResource) -> Vec<Tag> {
    match resource.component(&patterns_component()) {
        Some(Tag::List(list)) => list,
        _ => Vec::new(),
    }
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
    let item = format!("{}:{}_banner_pattern", id.namespace(), id.path());
    host.item_key(&Identifier::parse(&item).ok()?)?;
    Some(Some(item))
}

/// Every banner pattern of the registry, in registry order.
pub(super) fn pattern_ids(host: &dyn Host) -> Vec<String> {
    let mut out = Vec::new();
    let _ = host.visit_registry_entries("minecraft:banner_pattern", &mut |id| {
        out.push(id.to_owned());
        core::ops::ControlFlow::Continue(())
    });
    out
}

/// One loom step on `staged`: a banner with room for a layer and one dye are used up, the pattern item
/// stays (vanilla keeps it), and the banner comes back with the layer appended and its other components kept.
/// On any failure `staged` is left as it was.
pub(super) fn apply(
    host: &dyn Host,
    staged: &mut Cargo,
    banner: &str,
    pattern: &str,
    color: &str,
    pattern_item: Option<&str>,
) -> Result<(), Reason> {
    let mut work = Cargo {
        stacks: staged.stacks.clone(),
        ..Default::default()
    };
    let resource = work
        .stacks
        .iter()
        .map(ItemResource::of)
        .filter(|r| {
            logical_item_id(host, r).as_deref() == Some(banner) && layers_of(r).len() < MAX_LAYERS
        })
        .min_by_key(|r| r.component(&patterns_component()).is_some())
        .ok_or_else(|| Reason::WaitingFor(banner.to_owned()))?;
    if work.inv_take(&resource, 1) != 1 {
        return Err(Reason::WaitingFor(banner.to_owned()));
    }
    let dye = format!("minecraft:{color}_dye");
    work.take_one(host, &dye)
        .ok_or_else(|| Reason::WaitingFor(dye))?;
    if let Some(item) = pattern_item {
        let kept = work
            .take_one(host, item)
            .ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        work.inv_add(host, &kept);
    }
    let mut layers = layers_of(&resource);
    layers.push(Tag::Compound(Compound::from([
        (JavaString::from("pattern"), Tag::String(pattern.into())),
        (JavaString::from("color"), Tag::String(color.into())),
    ])));
    let patch = Compound::from([(
        JavaString::from("minecraft:banner_patterns"),
        Tag::List(layers),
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
        apply(
            &host,
            &mut c,
            BANNER,
            "minecraft:stripe_bottom",
            "red",
            None,
        )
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

    #[test]
    fn layers_stack_up_and_other_components_stay() {
        let host = host();
        let mut c = Cargo::default();
        c.inv_add(&host, &named(&host, BANNER));
        c.inv_add(&host, &stack(&host, "minecraft:red_dye", 2));
        apply(
            &host,
            &mut c,
            BANNER,
            "minecraft:stripe_bottom",
            "red",
            None,
        )
        .unwrap();
        apply(&host, &mut c, BANNER, "minecraft:circle", "red", None).unwrap();
        let banner = c
            .stacks
            .iter()
            .find(|s| s.item().id(&host) == Some(BANNER))
            .unwrap();
        assert_eq!(layers_of(&ItemResource::of(banner)).len(), 2);
        assert!(
            ItemResource::of(banner)
                .component(&ComponentId::new("minecraft:custom_name").unwrap())
                .is_some(),
            "custom name kept"
        );
    }

    #[test]
    fn a_banner_with_six_layers_takes_no_more_and_nothing_is_lost() {
        let host = host();
        let mut c = Cargo::default();
        c.inv_add(&host, &named(&host, BANNER));
        c.inv_add(&host, &stack(&host, "minecraft:red_dye", 8));
        for _ in 0..MAX_LAYERS {
            apply(
                &host,
                &mut c,
                BANNER,
                "minecraft:stripe_bottom",
                "red",
                None,
            )
            .unwrap();
        }
        let before = (c.counts(&host), banner_layers(&host, &c));
        let err = apply(&host, &mut c, BANNER, "minecraft:circle", "red", None);
        assert!(matches!(err, Err(Reason::WaitingFor(_))));
        assert_eq!(
            (c.counts(&host), banner_layers(&host, &c)),
            before,
            "a refused step changes nothing"
        );
        assert_eq!(count(&host, &c, "minecraft:red_dye"), 2);
    }

    #[test]
    fn a_plain_banner_is_used_before_a_patterned_one_with_room() {
        let host = host();
        let mut c = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 2)]);
        apply(
            &host,
            &mut c,
            BANNER,
            "minecraft:stripe_bottom",
            "red",
            None,
        )
        .unwrap();
        c.inv_add(&host, &stack(&host, BANNER, 1));
        apply(&host, &mut c, BANNER, "minecraft:circle", "red", None).unwrap();
        let mut sizes: Vec<usize> = banner_layers(&host, &c).iter().map(Vec::len).collect();
        sizes.sort();
        assert_eq!(sizes, vec![1, 1]);
    }

    #[test]
    fn the_pattern_item_is_kept() {
        let host = host();
        let item = "minecraft:flower_banner_pattern";
        let mut c = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 1), (item, 1)]);
        apply(&host, &mut c, BANNER, "minecraft:flower", "red", Some(item)).unwrap();
        assert_eq!(count(&host, &c, item), 1);
        assert_eq!(count(&host, &c, "minecraft:red_dye"), 0);
    }

    #[test]
    fn a_missing_dye_or_pattern_item_changes_nothing() {
        let host = host();
        let item = "minecraft:flower_banner_pattern";
        let mut no_dye = cargo(&host, &[(BANNER, 1), (item, 1)]);
        assert!(matches!(
            apply(
                &host,
                &mut no_dye,
                BANNER,
                "minecraft:flower",
                "red",
                Some(item)
            ),
            Err(Reason::WaitingFor(_))
        ));
        assert_eq!(count(&host, &no_dye, BANNER), 1);
        assert!(banner_layers(&host, &no_dye)[0].is_empty());
        let mut no_item = cargo(&host, &[(BANNER, 1), ("minecraft:red_dye", 1)]);
        assert!(matches!(
            apply(
                &host,
                &mut no_item,
                BANNER,
                "minecraft:flower",
                "red",
                Some(item)
            ),
            Err(Reason::WaitingFor(_))
        ));
        assert_eq!(count(&host, &no_item, "minecraft:red_dye"), 1);
    }
}
